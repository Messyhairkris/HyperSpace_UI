//! Browse mode in the editor window: using a stack rather than building it.
//!
//! Clicks send `mouseDown` and `mouseUp` along the message path. Fields take typing in place;
//! checkboxes, sliders and dropdowns change their values through `browse.set` (which sends
//! `change`). `answer` shows a dialog. Card changes play the arriving card's transition, and a
//! card with `tick` handlers gets them 60 times a second. Timers and waits run on the session's
//! clock, which stands still while a dialog waits for the person, and keys go to the stack when
//! something on the card listens for them and nobody is typing.

use std::collections::VecDeque;

use egui::{Color32, Key, Pos2, Vec2};
use hs_doc::variants::Interaction;
use hs_doc::{CardId, Role, TransitionKind, Value, WidgetId, WidgetKind};
use hs_engine::{Mode, Output};
use hs_layout::CardLayout;
use hs_render::transition::{self, morph_layout};
use hs_render::{DrawCmd, render_card};
use hs_runtime::FixedStep;
use serde_json::json;

use crate::app::EditorApp;
use crate::paint::{self, View};

/// A field being typed into.
pub(crate) struct Editing {
    id: WidgetId,
    text: String,
    multiline: bool,
    focused: bool,
}

/// A card transition in progress.
struct Transition {
    kind: TransitionKind,
    start: f64,
    seconds: f64,
    from_cmds: Vec<DrawCmd>,
    from_layout: CardLayout,
}

#[derive(Default)]
pub(crate) struct Browse {
    editing: Option<Editing>,
    /// A slider being dragged: its id and the value shown so far.
    slider: Option<(WidgetId, f64)>,
    /// A slider made of shapes being dragged: its value before the drag. Its parts follow the
    /// pointer; the value is put back before the one real, undoable change on release.
    slider_from: Option<Value>,
    /// `answer` dialogs waiting to be shown, oldest first.
    answers: VecDeque<String>,
    /// The question a script or a rule waits with, as it stands in its dialog: which, and what is typed so far.
    asked: Option<(hs_engine::Question, String)>,
    /// Its box is to take the keys as soon as it shows.
    focus_question: bool,
    /// The front dialog has been shown for a frame, so Enter may close it (the Enter that made
    /// it, in a field or the Message Box, must not).
    answer_ready: bool,
    transition: Option<Transition>,
    /// The card last painted, to notice navigation.
    shown: Option<(CardId, Vec<DrawCmd>, CardLayout)>,
    clock: Option<FixedStep>,
    last_time: Option<f64>,
    /// The card whose tick handler failed, in the player: it gets no more ticks until it is left.
    tick_failed: Option<CardId>,
    /// When the session's clock was last moved on (egui time).
    pub(crate) clock_time: Option<f64>,
    /// File > Permissions is showing.
    pub(crate) permissions_open: bool,
    /// An object with a role being pressed (drawn darker until the button is released, or as its
    /// Pressed variant when it has one).
    pressed: Option<WidgetId>,
    /// The enabled object with a role under the pointer (drawn as its Hover variant, if any).
    hovered: Option<WidgetId>,
    /// Hovered and pressed objects given by a photo plan, in place of the pointer's.
    posed: Option<(Option<WidgetId>, Option<WidgetId>)>,
}

impl Browse {
    /// A field is open for typing.
    pub(crate) fn typing_into_field(&self) -> bool {
        self.editing.is_some()
    }
}

impl EditorApp {
    /// Whether a dialog of the stack's waits for the person (keyboard shortcuts pause while one does).
    pub(crate) fn dialog_waits(&self) -> bool {
        !self.browse.answers.is_empty() || hs_engine::question(&self.session).is_some()
    }

    /// Takes what handlers said: `answer` becomes a dialog, `put` a Message Box line, and a card
    /// whose opening or closing failed a word in the status bar (the player's red line).
    pub(crate) fn drain_output(&mut self) {
        for o in std::mem::take(&mut self.session.output) {
            match o {
                Output::Answer(text) => self.browse.answers.push_back(text),
                Output::Message(text) => {
                    self.message_box.log.push(text);
                    self.message_box.open = true;
                }
                Output::Failed(why) => self.status = why,
            }
        }
    }

    pub(crate) fn answer_dialog(&mut self, ctx: &egui::Context) {
        let Some(text) = self.browse.answers.front().cloned() else { return self.question_dialog(ctx) };
        let ready = self.browse.answer_ready;
        self.browse.answer_ready = true;
        let mut done = false;
        egui::Modal::new(egui::Id::unique("answer")).show(ctx, |ui| {
            ui.set_max_width(360.0);
            ui.label(egui::RichText::new(&text).size(15.0));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("   OK   ").clicked() || (ready && ui.input(|i| i.key_pressed(Key::Enter))) {
                    done = true;
                }
            });
        });
        if done {
            self.browse.answers.pop_front();
            self.browse.answer_ready = false;
        }
    }

    /// The question a script or a rule waits with: a box to type in, or the choices.
    fn question_dialog(&mut self, ctx: &egui::Context) {
        let Some(q) = hs_engine::question(&self.session).cloned() else {
            self.browse.asked = None;
            return;
        };
        let new = self.browse.asked.as_ref().is_none_or(|(of, _)| *of != q);
        let ready = !new && self.browse.answer_ready;
        let mut typed = if new { q.given.clone() } else { self.browse.asked.take().map(|a| a.1).unwrap_or_default() };
        let mut reply = None;
        egui::Modal::new(egui::Id::unique("question")).show(ctx, |ui| {
            ui.set_max_width(360.0);
            ui.label(egui::RichText::new(&q.text).size(15.0));
            ui.add_space(8.0);
            if !q.choices.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for c in &q.choices {
                        if ui.button(format!("  {c}  ")).clicked() {
                            reply = Some(json!({"text": c}));
                        }
                    }
                });
                return;
            }
            let box_id = ui.scope_id().with("typed");
            let out = egui::TextEdit::singleline(&mut typed).id(box_id).desired_width(320.0).show(ui);
            if ready && self.browse.focus_question {
                // What stands there already is taken at once, and typed over.
                self.browse.focus_question = false;
                let mut state = out.state;
                let all = egui::text::CCursorRange::two(egui::text::CCursor::default(), egui::text::CCursor::new(typed.chars().count()));
                state.cursor.set_char_range(Some(all));
                state.store(ui.ctx(), box_id);
                ui.memory_mut(|m| m.request_focus(box_id));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let enter = ready && ui.input(|i| i.key_pressed(Key::Enter));
                if ui.button("   OK   ").clicked() || enter {
                    reply = Some(json!({"text": typed}));
                }
                if ui.button("Cancel").clicked() || (ready && ui.input(|i| i.key_pressed(Key::Escape))) {
                    reply = Some(json!({"cancel": true}));
                }
            });
        });
        self.browse.focus_question |= new;
        self.browse.answer_ready = true;
        self.browse.asked = Some((q, typed));
        ctx.request_repaint_after(std::time::Duration::from_millis(400));
        if let Some(reply) = reply {
            self.browse.asked = None;
            self.browse.answer_ready = false;
            self.browse.clock_time = None;
            let failed = match self.session.execute("browse.reply", &reply) {
                Ok(r) => self.said_later(&r),
                Err(e) => Some(e.to_string()),
            };
            if let Some(e) = failed {
                self.status = self.lights.failed_later(e);
            }
        }
    }

    /// The first failure in what `browse.clock` and `browse.reply` give back.
    fn said_later(&self, r: &serde_json::Value) -> Option<String> {
        let told = r["told"][0].as_str().filter(|_| !self.player).map(|e| self.error_words(e, true));
        r["errors"][0].as_str().map(str::to_string).or(told)
    }

    /// Runs the tick clock while the current card has `tick` handlers (Browse mode only).
    pub(crate) fn tick(&mut self, ctx: &egui::Context) {
        if self.session.mode != Mode::Browse || self.dialog_waits() || !hs_engine::wants_ticks(&self.session) {
            self.browse.last_time = None;
            return;
        }
        if self.browse.tick_failed.is_some_and(|card| card != self.session.current) {
            self.browse.tick_failed = None;
        }
        if self.browse.tick_failed.is_some() {
            return;
        }
        let now = ctx.input(|i| i.time);
        let elapsed = self.browse.last_time.map_or(0.0, |t| now - t);
        self.browse.last_time = Some(now);
        let clock = self.browse.clock.get_or_insert_with(|| FixedStep::new(60.0));
        let (steps, dt) = (clock.advance(elapsed), clock.dt);
        for _ in 0..steps {
            if self.run_quietly("browse.tick", json!({"dt": dt})).is_none() {
                // A failing tick handler would fail sixty times a second. The editor goes back to
                // Edit mode, with the reason in sight; the player, which has no other mode, leaves
                // the card still until the person goes to another.
                if self.player {
                    self.browse.tick_failed = Some(self.session.current);
                } else {
                    let why = std::mem::take(&mut self.status);
                    self.run("mode.set", json!({"mode": "edit"}));
                    self.status = why;
                }
                break;
            }
        }
        ctx.request_repaint();
    }

    /// Moves the stack's clock on, and runs the timers and waits that are due.
    pub(crate) fn clock(&mut self, ctx: &egui::Context) {
        if !self.time_passes() {
            self.browse.clock_time = None;
            return;
        }
        let now = ctx.input(|i| i.time);
        let elapsed = self.browse.clock_time.map_or(0.0, |t| now - t);
        self.browse.clock_time = Some(now);
        self.session.clock += elapsed.max(0.0);
        if hs_engine::next_due(&mut self.session).is_none_or(|t| t > 0.0) {
            return;
        }
        // Not through `run`: one that works says nothing, so it must not clear the status bar.
        let failed = match self.session.execute("browse.clock", &serde_json::Value::Null) {
            Ok(r) => self.said_later(&r),
            Err(e) => Some(e.to_string()),
        };
        if let Some(e) = failed {
            self.status = self.lights.failed_later(e);
        }
    }

    /// Whether the stack's clock runs: in Browse mode, or for something being tried in Edit mode;
    /// never while a dialog waits for the person.
    fn time_passes(&self) -> bool {
        (self.session.mode == Mode::Browse || self.session.is_trying()) && !self.dialog_waits()
    }

    /// Asks for a frame when the next timer or wait is due, so a still window wakes up for it.
    pub(crate) fn wake(&mut self, ctx: &egui::Context) {
        if self.time_passes()
            && let Some(t) = hs_engine::next_due(&mut self.session)
        {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(t.clamp(0.0, 3600.0)));
        }
    }

    /// Gives this frame's keys to the stack when something on the card listens for them; `true`
    /// when one was taken, so it does nothing else. Keys held with Ctrl or Alt stay shortcuts, and
    /// a field being typed into keeps its keys.
    pub(crate) fn stack_keys(&mut self, ctx: &egui::Context) -> bool {
        let typing = self.browse.typing_into_field() || (!self.player && ctx.egui_wants_keyboard_input());
        if self.session.mode != Mode::Browse || typing || self.dialog_waits() {
            self.session.keys.clear();
            return false;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) && self.escape_window() {
            return true;
        }
        self.session.keys = ctx.input(|i| i.keys_down.iter().map(|k| hs_runtime::key_name(k.name())).collect());
        if !hs_engine::wants_keys(&self.session) {
            return false;
        }
        let keys: Vec<(Key, bool)> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key { key, pressed, modifiers, .. } if !(*pressed && (modifiers.command || modifiers.ctrl || modifiers.alt)) => {
                        Some((*key, *pressed))
                    }
                    _ => None,
                })
                .collect()
        });
        let mut taken = false;
        for (key, down) in keys {
            let params = json!({"key": key.name(), "down": down});
            let sent = if down { self.run("browse.key", params) } else { self.run_quietly("browse.key", params) };
            // One that failed was still the stack's.
            taken |= down && sent.is_none_or(|r| r["handled"] == json!(true));
        }
        taken
    }

    /// Paints the current card in Browse mode, through a transition when one is playing.
    pub(crate) fn paint_browse(&mut self, painter: &egui::Painter, view: View, card_rect: egui::Rect, layout: &CardLayout, now: f64) {
        let current = self.session.current;
        // Objects hovered, pressed or disabled show the variant for it, drawn from a copy.
        let states = self.interactions(painter.ctx().input(|i| i.pointer.primary_down()));
        let shown = hs_doc::variants::showing(self.session.stack(), &states);
        let shown_layout = shown.as_ref().and_then(|s| hs_layout::layout_card(s, current));
        let (stack, layout) = match (&shown, &shown_layout) {
            (Some(s), Some(l)) => (s, l),
            _ => (self.session.stack(), layout),
        };
        let Some(cmds) = render_card(stack, current, layout) else { return };
        // Notice navigation: start the new card's transition from what was shown.
        if let Some((prev, prev_cmds, prev_layout)) = self.browse.shown.take()
            && prev != current
            && let Some(t) = stack.card(current).and_then(|c| c.transition)
            && t.kind != TransitionKind::Cut
            && t.duration_ms > 0
        {
            self.browse.transition = Some(Transition {
                kind: t.kind,
                start: now,
                seconds: f64::from(t.duration_ms) / 1000.0,
                from_cmds: prev_cmds,
                from_layout: prev_layout,
            });
        }
        self.browse.shown = Some((current, cmds.clone(), layout.clone()));
        let clip = painter.with_clip_rect(card_rect);
        let Some(tr) = &self.browse.transition else {
            let Some((behind, window, by)) = self.window_comes(stack, layout, now) else { return paint::paint(&clip, view, &cmds) };
            paint::paint(&clip, view, &behind);
            paint::paint(&clip, View { origin: view.origin + by * view.zoom, zoom: view.zoom }, &window);
            painter.ctx().request_repaint();
            return;
        };
        let t = ((now - tr.start) / tr.seconds.max(0.001)).clamp(0.0, 1.0);
        let to = if tr.kind == TransitionKind::Morph {
            let morphed = morph_layout(stack, &tr.from_layout, layout, t);
            render_card(stack, current, &morphed).unwrap_or_else(|| cmds.clone())
        } else {
            cmds.clone()
        };
        let size = stack.card_size;
        for layer in transition::frame(tr.kind, t, size, &tr.from_cmds, &to) {
            let shifted = View { origin: view.origin + Vec2::new(layer.dx as f32, layer.dy as f32) * view.zoom, zoom: view.zoom };
            paint::paint(&clip, shifted, &layer.cmds);
        }
        if t >= 1.0 {
            self.browse.transition = None;
        }
        painter.ctx().request_repaint();
    }

    /// While the window in front is still coming in: what is behind it, the window as faint as it still is, and how far
    /// it has to come.
    fn window_comes(&self, stack: &hs_doc::Stack, layout: &CardLayout, now: f64) -> Option<(Vec<DrawCmd>, Vec<DrawCmd>, Vec2)> {
        let (id, since) = self.windows.came?;
        let front = *layout.windows.last()?;
        let (_, w) = stack.find_widget(front).filter(|_| front == id)?;
        let win = w.window?;
        let (t, by) = crate::windows_ui::coming(win, layout.rect(front)?.size(), now - since)?;
        let mut without = stack.clone();
        without.close_windows(|w| w.id == front);
        let current = self.session.current;
        let mut behind = render_card(&without, current, &hs_layout::layout_card(&without, current)?)?;
        let mut window = render_card(stack, current, layout)?.split_off(behind.len());
        if win.dims && !window.is_empty() {
            // The shade falls where it is; only the window moves.
            let rest = window.split_off(1);
            behind.extend(transition::faded(&window, t));
            window = rest;
        }
        let as_it_comes = if win.kind == hs_doc::WindowKind::Side { window } else { transition::faded(&window, t) };
        Some((behind, as_it_comes, by))
    }

    /// Notes which window has just opened.
    pub(crate) fn watch_windows(&mut self, layout: &CardLayout, now: f64) {
        let front = layout.windows.last().copied();
        if front != self.windows.came.map(|c| c.0) {
            let fewer = layout.windows.len() < self.windows.many;
            // One that shows again because the one before it closed has long been there.
            self.windows.came = front.map(|id| (id, if fewer { f64::NEG_INFINITY } else { now }));
        }
        self.windows.many = layout.windows.len();
    }

    /// What the mark of a chart under the pointer stands for.
    fn chart_hint(&self, ui: &egui::Ui, response: &egui::Response, view: View, layout: &CardLayout) {
        let Some(at) = response.hover_pos() else { return };
        let stack = self.session.stack();
        let over = |p: &&hs_layout::Placed| {
            view.rect(p.rect).contains(at) && stack.find_widget(p.id).is_some_and(|(_, w)| w.kind == WidgetKind::Chart && w.visible)
        };
        let Some(p) = layout.placed.iter().rev().find(over) else { return };
        let marks = hs_render::chart::marks(stack, self.session.current, p.id, p.rect);
        let Some(m) = marks.iter().find(|m| view.rect(m.at).contains(at)).filter(|m| !m.values.is_empty()) else { return };
        let r = view.rect(m.at);
        ui.painter().rect_filled(r.intersect(view.rect(p.rect)), 2.0, Color32::from_black_alpha(12));
        egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), egui::Id::unique("chart mark"), egui::PopupAnchor::Pointer).show(|ui| {
            if !m.label.is_empty() {
                ui.label(egui::RichText::new(&m.label).small());
            }
            for (name, colour, number) in &m.values {
                ui.horizontal(|ui| {
                    if m.values.len() > 1 {
                        let (key, _) = ui.allocate_exact_size(egui::vec2(12.0, 3.0), egui::Sense::hover());
                        ui.painter().rect_filled(key, 1.0, paint::color(*colour));
                    }
                    ui.label(egui::RichText::new(number).strong());
                    ui.label(name);
                });
            }
        });
    }

    /// Browse-mode pointer handling and the controls painted over the card.
    pub(crate) fn browse_interaction(&mut self, ui: &mut egui::Ui, response: &egui::Response, view: View, layout: &CardLayout) {
        self.chart_hint(ui, response, view, layout);
        if self.browse.transition.is_some() {
            return;
        }
        // A click on any shape inside an object with a role belongs to that object.
        let owner = |app: &Self, id: WidgetId| app.role_owner(id).unwrap_or(id);
        // A window that came over a field being typed into has it finished.
        let typed = self.browse.editing.as_ref().and_then(|e| layout.rect(e.id)).map(|r| view.rect(r).center());
        if self.behind_window(layout, view, typed) {
            self.commit_field();
        }
        let spent = self.press_beside(ui, response, view, layout);
        let behind = spent || self.behind_window(layout, view, ui.input(|i| i.pointer.hover_pos()));
        let hit = |app: &Self, pos: Option<Pos2>| pos.and_then(|p| layout.hit(view.card_point(p))).map(|id| owner(app, id));
        let hovered = hit(self, ui.input(|i| i.pointer.hover_pos())).filter(|id| !behind && self.role_owner(*id) == Some(*id) && !self.disabled(*id));
        if hovered.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if hovered != self.browse.hovered {
            self.browse.hovered = hovered;
            ui.ctx().request_repaint();
        }
        if !spent && (response.drag_started() || (response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()))) {
            // A disabled object takes no clicks.
            let pressed = hit(self, ui.input(|i| i.pointer.press_origin())).filter(|id| !self.disabled(*id));
            if let Some(id) = pressed {
                self.commit_field();
                if self.role_owner(id) == Some(id) {
                    self.browse.pressed = Some(id);
                }
                self.run("message.send", json!({"target": id.0, "message": "mouseDown"}));
                if self.kind_of(id) == Some(WidgetKind::Slider) || self.role_of(id) == Some(Role::Slider) {
                    self.browse.slider = Some((id, self.slider_value(id, layout, view, ui)));
                }
            }
        }
        if let Some((id, _)) = self.browse.slider {
            let v = self.slider_value(id, layout, view, ui);
            self.browse.slider = Some((id, v));
            if self.role_of(id) == Some(Role::Slider) {
                self.preview_slider(id, Value::Number(v));
            }
            if !ui.input(|i| i.pointer.primary_down()) {
                self.browse.slider = None;
                if let Some(from) = self.browse.slider_from.take() {
                    self.preview_slider(id, from);
                }
                self.run("browse.set", json!({"id": id.0, "value": v}));
                self.run("message.send", json!({"target": id.0, "message": "mouseUp"}));
            }
        }
        if response.clicked() && !spent {
            match hit(self, response.interact_pointer_pos()) {
                Some(id) if self.disabled(id) => {}
                Some(id) => self.click(ui, id, layout, view),
                None => self.commit_field(),
            }
        }
        // The pressed state: a darker veil over the object while the button is held on it, unless
        // it has a Pressed variant to show instead.
        if let Some(id) = self.browse.pressed {
            if ui.input(|i| i.pointer.primary_down()) {
                let variant = hs_doc::variants::state_variant(self.session.stack(), id, Interaction::Pressed).is_some();
                match layout.placed(id).filter(|_| !variant) {
                    Some(p) if p.turned() => {
                        let corners: Vec<egui::Pos2> = p.corners().iter().map(|c| view.pos(c.x, c.y)).collect();
                        ui.painter().add(egui::Shape::convex_polygon(corners, Color32::from_black_alpha(46), egui::Stroke::NONE));
                    }
                    Some(p) => {
                        ui.painter().rect_filled(view.rect(p.rect), 4.0, Color32::from_black_alpha(46));
                    }
                    None => {}
                }
            } else {
                self.browse.pressed = None;
            }
        }
        self.field_editor(ui, view, layout);
        self.slider_preview(ui, view, layout);
    }

    /// The object with a role that a click on `id` belongs to (`id` itself, or a group around it).
    fn role_owner(&self, id: WidgetId) -> Option<WidgetId> {
        let stack = self.session.stack();
        let card = stack.card(self.session.current)?;
        let bg = stack.background(card.background)?;
        card.widgets.iter().chain(bg.widgets.iter()).find_map(|w| w.role_owner(id))
    }

    /// Shows `hover` hovered and `press` pressed whatever the pointer does (photo plans); both
    /// `None` gives the pointer back.
    pub(crate) fn pose(&mut self, hover: Option<WidgetId>, press: Option<WidgetId>) {
        self.browse.posed = (hover.is_some() || press.is_some()).then_some((hover, press));
    }

    /// Whether `id` has its `enabled` set to false.
    fn disabled(&self, id: WidgetId) -> bool {
        self.session.stack().find_widget(id).is_some_and(|(_, w)| !hs_doc::variants::enabled(w))
    }

    /// What is happening to the objects with a role on this card, for the variants that show it:
    /// the disabled ones, and the one pressed (while the button is down) or else hovered.
    fn interactions(&self, pointer_down: bool) -> Vec<(WidgetId, Interaction)> {
        let stack = self.session.stack();
        let Some(card) = stack.card(self.session.current) else { return Vec::new() };
        let bg = stack.background(card.background).map_or(&[][..], |b| b.widgets.as_slice());
        let mut out: Vec<(WidgetId, Interaction)> = hs_doc::variants::disabled(&card.widgets)
            .into_iter()
            .chain(hs_doc::variants::disabled(bg))
            .map(|id| (id, Interaction::Disabled))
            .collect();
        let (pressed, hovered, pointer_down) = match self.browse.posed {
            Some((hover, press)) => (press, hover, press.is_some()),
            None => (self.browse.pressed, self.browse.hovered, pointer_down),
        };
        match (pressed, hovered) {
            (Some(p), _) if pointer_down => out.push((p, Interaction::Pressed)),
            (_, Some(h)) => out.push((h, Interaction::Hover)),
            _ => {}
        }
        out
    }

    fn kind_of(&self, id: WidgetId) -> Option<WidgetKind> {
        self.session.stack().find_widget(id).map(|(_, w)| w.kind)
    }

    fn value(&self, id: WidgetId, prop: &str) -> Value {
        self.session.stack().widget_value(self.session.current, id, prop)
    }

    /// Shows a shape slider at `v` while it is dragged, outside the undo history (see
    /// `Browse::slider_from`).
    fn preview_slider(&mut self, id: WidgetId, v: Value) {
        let Some(w) = self.session.stack_mut().find_widget_mut(id) else { return };
        if self.browse.slider_from.is_none() && self.browse.slider.is_some() {
            self.browse.slider_from = Some(w.prop("value").clone());
        }
        w.props.insert("value".into(), v);
        hs_doc::roles::apply(w);
        self.invalidate_layout();
    }

    fn role_of(&self, id: WidgetId) -> Option<Role> {
        self.session.stack().find_widget(id).and_then(|(_, w)| w.role)
    }

    /// The pointer in `id`'s own coordinates (its top-left corner at 0, 0, upright).
    fn own_point(&self, id: WidgetId, layout: &CardLayout, view: View, pos: Option<Pos2>) -> Option<hs_geom::Point> {
        let p = layout.placed(id)?;
        let local = p.local(view.card_point(pos?));
        Some(hs_geom::Point::new(local.x - p.rect.x0, local.y - p.rect.y0))
    }

    /// A click on an object with an input role (hs_doc::roles); `false` when it has none.
    fn role_click(&mut self, ui: &egui::Ui, id: WidgetId, layout: &CardLayout, view: View) -> bool {
        match self.role_of(id) {
            Some(Role::Checkbox | Role::Toggle) => {
                let checked = self.value(id, "checked").is_truthy();
                self.run("browse.set", json!({"id": id.0, "value": !checked}));
            }
            Some(Role::TextInput) => {
                if self.browse.editing.as_ref().is_some_and(|e| e.id == id) {
                    return true;
                }
                self.commit_field();
                self.browse.editing = Some(Editing { id, text: self.value(id, "text").as_text(), multiline: false, focused: false });
            }
            Some(Role::List) => {
                let at = self.own_point(id, layout, view, ui.input(|i| i.pointer.interact_pos()));
                let row = at.and_then(|p| self.session.stack().find_widget(id).and_then(|(_, w)| hs_doc::roles::row_at(w, p.y)));
                if let Some(row) = row {
                    self.run("browse.set", json!({"id": id.0, "value": row}));
                }
            }
            Some(Role::Slider) => return true,
            _ => return false,
        }
        self.run("message.send", json!({"target": id.0, "message": "mouseUp"}));
        true
    }

    fn click(&mut self, ui: &egui::Ui, id: WidgetId, layout: &CardLayout, view: View) {
        if self.role_click(ui, id, layout, view) {
            return;
        }
        match self.kind_of(id) {
            Some(WidgetKind::Field) if !self.value(id, "locktext").is_truthy() => {
                if self.browse.editing.as_ref().is_some_and(|e| e.id == id) {
                    return;
                }
                self.commit_field();
                // One line is as high as a finger needs on the screen it is made for.
                let one_line = self.session.stack().screen.as_ref().map_or(40.0, |s| s.least.max(40.0));
                let multiline = layout.rect(id).is_some_and(|r| r.height() > one_line) || self.value(id, "multiline").is_truthy();
                self.browse.editing = Some(Editing { id, text: self.value(id, "text").as_text(), multiline, focused: false });
                self.run("message.send", json!({"target": id.0, "message": "mouseUp"}));
            }
            Some(WidgetKind::Checkbox) => {
                let checked = self.value(id, "checked").is_truthy();
                self.run("browse.set", json!({"id": id.0, "value": !checked}));
                self.run("message.send", json!({"target": id.0, "message": "mouseUp"}));
            }
            Some(WidgetKind::Slider) => {}
            Some(WidgetKind::Dropdown) => {
                let at = layout.rect(id).map(|r| view.rect(r).left_bottom()).unwrap_or_default();
                ui.memory_mut(|m| m.data.insert_temp(egui::Id::unique("dropdown-open"), (id, at)));
            }
            _ => {
                self.run("message.send", json!({"target": id.0, "message": "mouseUp"}));
            }
        }
    }

    /// Commits the field being typed into, if any: its text through `browse.set`.
    pub(crate) fn commit_field(&mut self) {
        if let Some(e) = self.browse.editing.take()
            && self.value(e.id, "text").as_text() != e.text
        {
            self.run("browse.set", json!({"id": e.id.0, "value": e.text}));
        }
    }

    /// The words being typed into a field that the stack has not taken yet, and the field.
    pub(crate) fn typing(&self) -> Option<(WidgetId, String)> {
        let e = self.browse.editing.as_ref()?;
        (self.value(e.id, "text").as_text() != e.text).then(|| (e.id, e.text.clone()))
    }

    #[cfg(test)]
    pub(crate) fn type_into(&mut self, id: WidgetId, text: &str) {
        self.browse.editing = Some(Editing { id, text: text.into(), multiline: false, focused: true });
    }

    #[cfg(test)]
    pub(crate) fn stop_typing(&mut self) {
        self.browse.editing = None;
    }

    fn field_editor(&mut self, ui: &mut egui::Ui, view: View, layout: &CardLayout) {
        if self.session.mode != Mode::Browse {
            self.browse.editing = None;
            return;
        }
        let Some(e) = &mut self.browse.editing else { return };
        // A text input is typed into over its Text part, its own artwork left showing.
        let stack = self.session.stack();
        let part = stack
            .find_widget(e.id)
            .filter(|(_, w)| w.role == Some(Role::TextInput))
            .and_then(|(_, w)| hs_doc::roles::part(w, "text"))
            .map(|p| (p.id, p.style.font_size, p.style.text_color));
        let letters = part.map_or(e.id, |p| p.0);
        let letters = stack.find_widget(letters).map(|(_, w)| hs_doc::fonts::Pick::of(stack, &w.style));
        let Some(r) = layout.rect(part.map_or(e.id, |p| p.0)) else {
            self.browse.editing = None;
            return;
        };
        let (fill, size, color) = match (part, stack.find_widget(e.id)) {
            (Some((_, size, c)), _) => (Color32::TRANSPARENT, size as f32 * view.zoom, paint::color(c)),
            (None, Some((_, w))) => {
                (w.style.fill.map_or(Color32::WHITE, paint::color), w.style.font_size as f32 * view.zoom, paint::color(w.style.text_color))
            }
            (None, None) => (Color32::WHITE, 14.0, Color32::BLACK),
        };
        let rect = view.rect(r);
        // Covers what the part shows, so the words are not drawn twice while typing.
        let under = part.and_then(|_| stack.find_widget(e.id)).and_then(|(_, w)| hs_doc::roles::part(w, "back")).and_then(|b| b.style.fill);
        ui.painter().rect_filled(rect, 2.0, under.map_or(fill, paint::color));
        let edit = if e.multiline { egui::TextEdit::multiline(&mut e.text) } else { egui::TextEdit::singleline(&mut e.text) };
        let font = letters.map_or_else(|| egui::FontId::proportional(size), |pick| crate::fonts::font_id(ui.ctx(), &pick, size));
        let edit = edit.frame(egui::Frame::NONE).font(font).text_color(color).margin(Vec2::new(4.0 * view.zoom, 2.0));
        let resp = ui.put(rect.shrink(1.0), edit);
        if !e.focused {
            resp.request_focus();
            e.focused = true;
        }
        let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        if escape {
            self.browse.editing = None;
        } else if resp.lost_focus() || (enter && !e.multiline) {
            self.commit_field();
        }
    }

    fn slider_value(&self, id: WidgetId, layout: &CardLayout, view: View, ui: &egui::Ui) -> f64 {
        if let Some((_, w)) = self.session.stack().find_widget(id).filter(|(_, w)| w.role == Some(Role::Slider)) {
            let at = self.own_point(id, layout, view, ui.input(|i| i.pointer.latest_pos()));
            return at.map_or_else(|| w.prop("value").as_number().unwrap_or(0.0), |p| hs_doc::roles::slider_value_at(w, p.x));
        }
        let num = |p: &str, d: f64| self.value(id, p).as_number().unwrap_or(d);
        let (min, max) = (num("min", 0.0), num("max", 100.0));
        let (Some(r), Some(pos)) = (layout.rect(id), ui.input(|i| i.pointer.latest_pos())) else { return num("value", min) };
        let x = view.card_point(pos).x;
        let t = if r.width() > 0.0 { ((x - r.x0) / r.width()).clamp(0.0, 1.0) } else { 0.0 };
        let v = min + t * (max - min);
        let step = num("step", 1.0);
        if step > 0.0 { (v / step).round() * step } else { v }
    }

    /// The knob where the slider being dragged will land.
    fn slider_preview(&self, ui: &egui::Ui, view: View, layout: &CardLayout) {
        let Some((id, v)) = self.browse.slider else { return };
        // A slider made of shapes shows where it will land with its own thumb, on release.
        if self.role_of(id) == Some(Role::Slider) {
            if let Some(p) = layout.placed(id) {
                let at = p.transform * hs_geom::Point::new(p.rect.x0, p.rect.y0);
                ui.painter().text(
                    view.pos(at.x, at.y) - Vec2::new(0.0, 4.0),
                    egui::Align2::LEFT_BOTTOM,
                    format!("{v}"),
                    egui::FontId::proportional(12.0),
                    self.palette.text,
                );
            }
            return;
        }
        let Some(r) = layout.rect(id) else { return };
        let num = |p: &str, d: f64| self.value(id, p).as_number().unwrap_or(d);
        let (min, max) = (num("min", 0.0), num("max", 100.0));
        let t = if max > min { ((v - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 };
        let center = view.pos(r.x0 + t * r.width(), r.center().y);
        ui.painter().circle_filled(center, 9.0 * view.zoom, self.palette.accent);
        ui.painter().text(
            center - Vec2::new(0.0, 16.0 * view.zoom),
            egui::Align2::CENTER_BOTTOM,
            format!("{v}"),
            egui::FontId::proportional(12.0),
            self.palette.text,
        );
    }

    /// The open dropdown's option list, if any.
    pub(crate) fn dropdown_popup(&mut self, ctx: &egui::Context) {
        let key = egui::Id::unique("dropdown-open");
        let Some((id, at)) = ctx.memory(|m| m.data.get_temp::<(WidgetId, Pos2)>(key)) else { return };
        let options: Vec<String> = match self.value(id, "options") {
            Value::List(items) => items.iter().map(Value::as_text).collect(),
            other => other.as_text().lines().map(str::to_string).collect(),
        };
        let mut close = false;
        let area = egui::Area::new(egui::Id::unique(("dropdown", id.0))).fixed_pos(at).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_min_width(120.0);
                for (i, o) in options.iter().enumerate() {
                    if ui.selectable_label(false, o).clicked() {
                        self.run("browse.set", json!({"id": id.0, "value": i}));
                        close = true;
                    }
                }
                if options.is_empty() {
                    ui.label("(no options)");
                }
            });
        });
        let clicked_outside = ctx.input(|i| i.pointer.any_click()) && !area.response.contains_pointer() && !close;
        if close || clicked_outside || ctx.input(|i| i.key_pressed(Key::Escape)) {
            ctx.memory_mut(|m| m.data.remove::<(WidgetId, Pos2)>(key));
        }
    }

    /// When a stack opens asking for access it has not been given (`requests` in stack.json),
    /// the person decides once: Allow grants exactly what it asked for, Not now keeps the safe set.
    pub(crate) fn permission_prompt(&mut self, ctx: &egui::Context) {
        if !self.ask_permissions {
            return;
        }
        let granted = self.session.permissions();
        let mut wanted = granted;
        let mut lines: Vec<String> = Vec::new();
        let hosts = &self.session.stack().hosts;
        let web = if hosts.is_empty() {
            "make HTTP requests to any site on the internet".to_string()
        } else {
            format!("make HTTP requests to {}", hosts.join(", "))
        };
        for r in &self.session.stack().requests {
            let (flag, text) = match r.as_str() {
                "files" => (&mut wanted.files, "read, write and copy files, and extract archives"),
                "network" => (&mut wanted.network, web.as_str()),
                "database" => (&mut wanted.database, "use its own database"),
                "audio" => (&mut wanted.audio, "play sounds"),
                _ => continue,
            };
            if !*flag {
                *flag = true;
                lines.push(text.to_string());
            }
        }
        if lines.is_empty() {
            self.ask_permissions = false;
            return;
        }
        let name = self.session.stack().name.clone();
        let mut decided = None;
        egui::Modal::new(egui::Id::unique("permission-request")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading(format!("\u{201c}{name}\u{201d} asks to"));
            for l in &lines {
                ui.label(format!("\u{2022} {l}"));
            }
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Allow only stacks you trust. You can change this later in File \u{203a} Permissions.")
                    .small()
                    .color(self.palette.text_muted),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Allow").clicked() {
                    decided = Some(true);
                }
                if ui.button("Not now").clicked() {
                    decided = Some(false);
                }
            });
        });
        if let Some(allow) = decided {
            if allow {
                self.session.set_permissions(wanted);
            }
            self.ask_permissions = false;
        }
    }

    /// File > Permissions: what this stack may do outside itself. Only a person changes this, here;
    /// no command does, so neither a script nor an agent can grant itself access.
    pub(crate) fn permissions_window(&mut self, ctx: &egui::Context) {
        let mut open = self.browse.permissions_open;
        let mut p = self.session.permissions();
        let before = p;
        egui::Window::new("Permissions").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label("Allow this stack to:");
            ui.checkbox(&mut p.files, "read, write and copy files, and extract archives");
            let hosts = &self.session.stack().hosts;
            let web =
                if hosts.is_empty() { "make HTTP requests (any site)".to_string() } else { format!("make HTTP requests to {}", hosts.join(", ")) };
            ui.checkbox(&mut p.network, web);
            ui.checkbox(&mut p.database, "use its own database (data.sqlite)");
            ui.checkbox(&mut p.audio, "play sounds");
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Granted until the stack is closed. Only allow files and network for stacks you trust.")
                    .small()
                    .color(self.palette.text_muted),
            );
        });
        if p != before {
            self.session.set_permissions(p);
            self.retry_failed();
        }
        self.browse.permissions_open = open;
    }

    /// Forgets Browse-mode state that must not outlive a mode or card change.
    pub(crate) fn browse_housekeeping(&mut self) {
        if self.session.mode != Mode::Browse {
            self.commit_field();
            self.browse.slider = None;
            self.browse.transition = None;
            self.browse.shown = None;
        }
    }
}

#[cfg(test)]
mod question_tests {
    use egui::{Key, Modifiers};
    use serde_json::json;

    use crate::hand::Hand;

    #[test]
    fn a_question_is_answered_by_typing() {
        let mut h = Hand::new(hs_engine::Session::untitled());
        let script = "on mouseUp\n  ask \"Who are you?\" with \"Nobody\"\n  put it into me\n  answer \"Sure?\" with \"Yes\" or \"No\"\n  put it after me\nend mouseUp";
        let id =
            h.run("widget.add", json!({"kind": "text", "text": "Press", "x": 100, "y": 300, "width": 200, "height": 40}))["id"].as_u64().unwrap();
        h.run("logic.set", json!({"target": id, "script": script}));
        h.run("mode.set", json!({"mode": "browse"}));
        let says = |h: &Hand| h.widget(id).prop("text").as_text();
        h.press_any("Press");
        h.rest(4);
        assert!(h.sees("Who are you?") && h.sees("Cancel"));
        // What stands there is typed over.
        h.type_text("ada");
        h.key(Key::Enter, Modifiers::NONE);
        h.rest(3);
        assert!(h.sees("Sure?") && says(&h) == "ada", "{}", says(&h));
        h.press_any("  No  ");
        h.rest(2);
        assert_eq!((says(&h), h.app.dialog_waits()), ("adaNo".to_string(), false));
        h.press_any("adaNo");
        h.rest(4);
        h.key(Key::Escape, Modifiers::NONE);
        h.rest(2);
        assert_eq!((says(&h), h.app.dialog_waits()), ("adaNo".to_string(), false));
    }
}
