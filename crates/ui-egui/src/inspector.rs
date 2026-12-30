//! The detail panel of the design: what the selected object is, says and looks like and where it
//! stands; or the card's own settings when nothing is selected. It is made of sections that fold
//! (crate::sections), shows only what applies to what is selected, and keeps the rest behind a +.
//! What it is for and what it does are in the panels of the other layers (crate::plan_ui,
//! crate::logic_panel).
//!
//! Edits are buffered and committed as one engine command when the gesture ends (Enter or focus
//! leaving a text box, the mouse button released for pickers and sliders), so a gesture is one
//! undo step rather than one per frame.

use std::collections::BTreeSet;

use egui::{Color32, RichText};
use hs_doc::{AutoLayout, BackgroundId, CardId, CrossAlign, LayoutMode, MainAlign, Owner, Sizing, TransitionKind, Widget, WidgetId, WidgetKind};
use hs_engine::cmd::switch::on_card;
use serde_json::{Value, json};

use crate::app::EditorApp;
use crate::band::Band;
use crate::logic_panel::logic_summary;
use crate::look::Looks;
use crate::paint::{color, doc_color};
use crate::sections::{Title, add_menu, adds, number, row};
use crate::words::left;

pub(crate) const TRANSITIONS: [(Option<TransitionKind>, &str); 8] = [
    (None, "None"),
    (Some(TransitionKind::Cut), "Cut"),
    (Some(TransitionKind::Dissolve), "Dissolve"),
    (Some(TransitionKind::PushLeft), "Push left"),
    (Some(TransitionKind::PushRight), "Push right"),
    (Some(TransitionKind::PushUp), "Push up"),
    (Some(TransitionKind::PushDown), "Push down"),
    (Some(TransitionKind::Morph), "Morph"),
];

/// The panel's buffers, loaded from the session and committed back through commands.
#[derive(Default)]
pub(crate) struct Inspector {
    /// Where a photo plan wants it scrolled to; otherwise it scrolls as the person does.
    pub(crate) scroll: Option<f32>,
    /// What the buffers were loaded from: the selected widget (or none: the card), the card and
    /// the session revision.
    loaded: Option<(Option<WidgetId>, CardId, u64)>,
    /// One of its boxes is being typed into, or one of its values dragged: the buffers wait,
    /// whatever changes meanwhile.
    held: bool,
    /// Where it is in the window.
    pub(crate) place: Option<egui::Rect>,
    /// How big all of it is, and how much of that shows.
    #[cfg(test)]
    pub(crate) tall: (f32, f32),
    /// What a + has opened and nothing is set in yet, for as long as this object is selected.
    asked: BTreeSet<String>,
    /// A colour of a part being picked (crate::words).
    pub(crate) swatch: Option<crate::words::Swatch>,
    name: String,
    /// The prop its own words are in, the words, and whether they go over several lines.
    pub(crate) text_prop: Option<&'static str>,
    pub(crate) text: String,
    pub(crate) many_lines: bool,
    frame: [f64; 4],
    /// Degrees clockwise about its centre.
    rotation: f64,
    /// A polygon's sides or a star's points.
    corners: f64,
    /// A star's inner radius over its outer, as a percentage.
    ratio: f64,
    /// A path's `d`.
    d: String,
    /// The looks being changed (crate::look).
    pub(crate) looks: Option<Looks>,
    layout: Option<AutoLayout>,
    layout_dirty: bool,
    bg_name: String,
    bg_fill: Color32,
    bg_dirty: bool,
    duration: u32,
    /// The stack's tokens being edited (crate::tokens_ui).
    pub(crate) tokens: crate::tokens_ui::TokenPanel,
}

impl Inspector {
    /// Whether one of the panel's boxes is being typed into, or one of its values dragged.
    pub(crate) fn held(&self) -> bool {
        self.held
    }

    /// Whether a + has opened `what` here.
    pub(crate) fn asked(&self, what: &str) -> bool {
        self.asked.contains(what)
    }

    pub(crate) fn ask(&mut self, what: &str) {
        self.asked.insert(what.to_string());
    }

    pub(crate) fn unask(&mut self, what: &str) {
        self.asked.remove(what);
    }
}

fn json_of<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

/// What an object is, in one word: what it works as, or else what it is drawn as.
fn what(w: &Widget) -> &'static str {
    w.role.map_or_else(|| crate::tools::name(w.kind), hs_doc::Role::label)
}

impl EditorApp {
    fn load_inspector(&mut self) {
        let sel = match self.session.selection.as_slice() {
            [one] => Some(*one),
            _ => None,
        };
        let key = (sel, self.session.current, self.session.revision());
        let same = self.inspector.loaded.is_some_and(|old| (old.0, old.1) == (key.0, key.1));
        if self.inspector.loaded == Some(key) || (self.inspector.held && same) {
            return;
        }
        let stack = self.session.stack();
        let asked = if same { std::mem::take(&mut self.inspector.asked) } else { BTreeSet::new() };
        let mut ins = Inspector { loaded: Some(key), scroll: self.inspector.scroll, place: self.inspector.place, asked, ..Inspector::default() };
        match sel.and_then(|id| stack.find_widget(id)) {
            Some((_, w)) => {
                ins.name = w.name.clone();
                ins.text_prop = match w.kind {
                    WidgetKind::Button | WidgetKind::Checkbox => Some("label"),
                    WidgetKind::Text | WidgetKind::Field => Some("text"),
                    _ => None,
                };
                if let Some(p) = ins.text_prop {
                    ins.text = stack.widget_value(self.session.current, w.id, p).as_text();
                    ins.many_lines = crate::words::many_lines(w, &ins.text);
                }
                ins.frame = [w.frame.x0, w.frame.y0, w.frame.width(), w.frame.height()];
                ins.rotation = w.rotation;
                let corners = if w.kind == WidgetKind::Star { "points" } else { "sides" };
                ins.corners = w.prop(corners).as_number().unwrap_or(if w.kind == WidgetKind::Star { 5.0 } else { 6.0 });
                ins.ratio = w.prop("ratio").as_number().unwrap_or(hs_doc::shape::STAR_RATIO) * 100.0;
                ins.d = w.prop("d").as_text();
                ins.looks = Some(Looks::of(stack, w));
                ins.layout = w.layout;
            }
            None => {
                if let Some(c) = stack.card(self.session.current) {
                    ins.name = c.name.clone();
                    ins.duration = c.transition.map_or(300, |t| t.duration_ms);
                    if let Some(bg) = stack.background(c.background) {
                        ins.bg_name = bg.name.clone();
                        ins.bg_fill = color(bg.fill);
                    }
                }
            }
        }
        self.inspector = ins;
    }

    /// The panel on the right, for the layer being worked on.
    pub(crate) fn inspector(&mut self, ui: &mut egui::Ui) {
        self.load_inspector();
        self.inspector.place = Some(ui.max_rect());
        let mut area = egui::ScrollArea::vertical().id_salt(("inspector", self.band));
        if let Some(y) = self.inspector.scroll {
            area = area.vertical_scroll_offset(y);
        }
        let _shown = area.show(ui, |ui| match (self.band, self.inspector.loaded.and_then(|(w, _, _)| w)) {
            (Band::Plan, _) => self.plan_panel(ui),
            (Band::Logic, _) => self.logic_panel(ui),
            (Band::Design, Some(id)) => self.widget_inspector(ui, id),
            (Band::Design, None) if self.session.selection.len() > 1 => self.several_inspector(ui),
            (Band::Design, None) => self.card_inspector(ui),
        });
        #[cfg(test)]
        {
            self.inspector.tall = (_shown.content_size.y, _shown.inner_rect.height());
        }
        let in_use = self.in_use(ui.ctx());
        let was_typing = std::mem::replace(&mut self.inspector.held, in_use);
        if was_typing && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            // What was typed is given up: show what there is.
            self.inspector.loaded = None;
            self.forget_typed_logic();
        }
        let (ctx, typing) = (ui.ctx().clone(), was_typing || self.inspector.held);
        self.fold(&ctx, typing);
        self.turn_logic(&ctx, typing);
        self.go_now(&ctx, typing);
    }

    /// A bar at the end of the panel that leads to another layer, with what is there.
    fn leads_to(&mut self, ui: &mut egui::Ui, band: Band, says: &str) {
        let colour = Some(band.colour(&self.palette));
        let bar = Title { text: band.name(), summary: says, open: None, dim: false, room: 0.0, colour };
        if bar.show(ui, &self.palette).on_hover_text(format!("Go to the {} layer ({})", band.name().to_lowercase(), band.key())).clicked() {
            self.go_to(None, band);
        }
    }

    /// Whether one of the panel's boxes is being typed into.
    fn typing_here(&self, ctx: &egui::Context) -> bool {
        let focused = ctx.memory(|m| m.focused()).filter(|_| ctx.egui_wants_keyboard_input());
        let place = self.inspector.place;
        focused.and_then(|id| ctx.read_response(id)).is_some_and(|r| place.is_some_and(|p| p.contains(r.rect.center())))
    }

    /// [`EditorApp::typing_here`], or something in the panel is being dragged.
    fn in_use(&self, ctx: &egui::Context) -> bool {
        let pressed = ctx.input(|i| i.pointer.any_down().then(|| i.pointer.press_origin()).flatten());
        self.typing_here(ctx) || pressed.is_some_and(|at| self.inspector.place.is_some_and(|p| p.contains(at)))
    }

    fn widget_inspector(&mut self, ui: &mut egui::Ui, id: WidgetId) {
        let Some((owner, w)) = self.session.stack().find_widget(id) else { return };
        let (kind, role, on_card) = (w.kind, w.role, matches!(owner, Owner::Card(_)));
        let bound: Vec<&str> = w.tokens.keys().map(|p| crate::tokens_ui::label(p)).collect();
        let bound = bound.join(", ");
        let (word, tokens) = (what(w), !self.session.stack().tokens.tokens.is_empty());
        let control = self.control_summary(w);
        let (logic, purpose) = (logic_summary(&w.logic), w.plan.purpose.clone());
        let muted = self.palette.text_muted;
        ui.horizontal(|ui| {
            ui.heading(word).on_hover_text(format!("{id}, as scripts and agents may call it"));
            if !on_card {
                ui.label(RichText::new("on the background, so on every card that has it").small().color(muted));
            }
        });
        if !purpose.is_empty() {
            ui.label(RichText::new(purpose).color(self.palette.plan)).on_hover_text("What it is for, from the planning layer");
        }
        let mut commit: Vec<Value> = Vec::new();
        row(ui, "Name", "What scripts, rules and agents call it", |ui| {
            if left(&ui.add(egui::TextEdit::singleline(&mut self.inspector.name).desired_width(f32::INFINITY))) {
                commit.push(json!({"id": id.0, "name": self.inspector.name}));
            }
        });

        self.remark_rows(ui, id);
        self.note_rows(ui, id);
        if let Some(window) = self.session.stack().find_widget(id).and_then(|(_, w)| w.window) {
            self.section(ui, "window", "Window", window.kind.label(), true, |app, ui| app.window_section(ui, id));
        }
        if kind == WidgetKind::Media {
            let say = "It cannot show or play anything yet. For a picture use Image (K); for a sound, a rule that plays it.";
            ui.label(RichText::new(say).color(muted));
        }
        if kind == WidgetKind::Image {
            let which = self.picture_of(id);
            self.section(ui, "picture", "Picture", &which, true, |app, ui| app.picture_section(ui, id));
        }
        // What it says, then what it works as; for a list or a table, which hold what they show, the
        // other way round.
        let (says, letters) = self.has_words(id);
        for text in [says, !says] {
            if text && (says || letters) {
                self.section(ui, "words", "Text", "", true, |app, ui| app.words_section(ui, id, &mut commit));
            }
            if let Some(control) = control.as_ref().filter(|_| !text) {
                self.section(ui, "control", "Control", control, true, |app, ui| app.control_section(ui, id));
            }
        }
        let look = self.look_summary(id);
        self.section(ui, "look", "Look", &look, true, |app, ui| app.look(ui, id, &mut commit));
        let [x, y, wide, high] = self.inspector.frame.map(f64::round);
        let place = format!("{wide} × {high} at {x}, {y}");
        self.section(ui, "place", "Place and size", &place, false, |app, ui| app.place_section(ui, id, &mut commit));
        if let Some(shape) = self.shape_summary(kind) {
            self.section(ui, "shape", "Shape", &shape, false, |app, ui| app.shape_section(ui, id, kind, &mut commit));
        }
        if let Some(l) = self.inspector.layout {
            let way = if l.mode == LayoutMode::Horizontal { "in a row" } else { "in a column" };
            self.section(ui, "layout", "Layout", way, true, |app, ui| app.layout_section(ui));
        }
        let component = self.component_summary(id);
        if let Some(c) = &component {
            self.section(ui, "component", "Component", c, true, |app, ui| app.component_section(ui, id));
        }
        let show_tokens = !bound.is_empty() || self.inspector.asked("tokens");
        if show_tokens {
            self.section(ui, "tokens", "Tokens", &bound, true, |app, ui| app.bindings_section(ui, id));
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            // A control of the older kinds is one already.
            if role.is_none() && self.control_kind(kind).is_none() {
                add_menu(ui, "Make interactive", "It keeps its look and works as a button, a slider, a list …", |ui| {
                    for r in hs_doc::Role::ALL {
                        if ui.button(r.label()).clicked() {
                            self.run("widget.role", json!({"ids": [id.0], "role": json_of(&r)}));
                            ui.close();
                        }
                    }
                });
            }
            let stack = self.session.stack();
            let could = stack.find_widget(id).is_some_and(|(o, w)| {
                w.window.is_none() && w.instance_of.is_none() && stack.widgets(o).is_some_and(|all| all.iter().any(|w| w.id == id))
            });
            let things = [
                ("Window", "It opens over the card and closes again: a pop-up, a dropdown or a side panel", kind == WidgetKind::Frame && could),
                ("Layout", "Places what is in it in a row or a column", kind == WidgetKind::Frame && self.inspector.layout.is_none()),
                ("Component", "Make it reusable: copies follow it (Ctrl+Alt+K)", self.may_be_component(id)),
                ("Token", "Take a colour or a size from the stack's design tokens", tokens && !show_tokens),
                ("Note", "Say what should change about it: for an agent, or for later (N)", true),
            ];
            let things: Vec<(&'static str, &str)> = things.into_iter().filter(|t| t.2).map(|t| (t.0, t.1)).collect();
            match adds(ui, &things) {
                Some("Layout") => {
                    self.inspector.layout = Some(AutoLayout { gap: 8.0, padding: hs_geom::Insets::uniform(8.0), ..AutoLayout::default() });
                    self.inspector.layout_dirty = true;
                }
                Some("Window") => self.becomes_window(id, hs_doc::WindowKind::PopUp),
                Some("Note") => self.note_about(id),
                Some("Component") => {
                    self.run("component.create", json!({"id": id.0}));
                }
                Some(_) => self.inspector.ask("tokens"),
                None => {}
            }
        });
        ui.add_space(4.0);
        self.leads_to(ui, Band::Logic, &logic);

        if !ui.input(|i| i.pointer.any_down()) && !self.typing_here(ui.ctx()) {
            if let Some(l) = &self.inspector.looks {
                commit.extend(l.commits());
            }
            if self.inspector.layout_dirty {
                self.inspector.layout_dirty = false;
                let layout = self.inspector.layout.map_or(Value::Null, |l| json_of(&l));
                commit.push(json!({"id": id.0, "layout": layout}));
            }
        }
        for params in commit {
            match (params.get("arrange"), params.get("scale")) {
                (Some(to), _) => self.run("widget.arrange", json!({"id": id.0, "to": to})),
                (_, Some(by)) => self.run("widget.scale", json!({"id": id.0, "by": by, "x": params["x"], "y": params["y"]})),
                _ => self.run("widget.set", params),
            };
        }
    }

    /// Whether the object has words of its own, or its parts have; and whether it has letters.
    fn has_words(&self, id: WidgetId) -> (bool, bool) {
        let stack = self.session.stack();
        let parts = |w: &Widget| w.instance_of.is_none() && !crate::words::parts(stack, w).words.is_empty();
        let says = self.inspector.text_prop.is_some() || stack.find_widget(id).is_some_and(|(_, w)| parts(w));
        (says, self.inspector.looks.as_ref().is_some_and(Looks::has_letters))
    }
    /// Place and size: where it is, how big, how it is turned, what it keeps to, what is in front.
    fn place_section(&mut self, ui: &mut egui::Ui, id: WidgetId, commit: &mut Vec<Value>) {
        let stack = self.session.stack();
        let Some((owner, w)) = stack.find_widget(id) else { return };
        let parent =
            stack.widget_path(owner, id).and_then(|p| p.len().checked_sub(2).map(|i| p[i])).and_then(|p| stack.find_widget(p)).map(|(_, p)| p);
        let flows = parent.filter(|p| p.layout.is_some()).map(|p| p.name.clone());
        let in_group = parent.is_some_and(|p| p.kind == WidgetKind::Group);
        let (current, lays_out, was) = (w.pins, w.layout.is_some(), w.frame);
        let mut sizing = [w.width_sizing, w.height_sizing];
        let mut moved = false;
        let mut side = |ui: &mut egui::Ui, v: &mut f64, name: &str, hint: &str| {
            let r = ui.add(number(v, 1.0, 1).prefix(name)).on_hover_text(hint);
            moved |= r.drag_stopped() || r.lost_focus();
        };
        let [x, y, wide, high] = &mut self.inspector.frame;
        row(ui, "Place", "Its top left corner. Or drag it on the card", |ui| match &flows {
            Some(parent) => {
                ui.label(RichText::new(format!("the layout of {parent} says")).color(self.palette.text_muted));
            }
            None => {
                side(ui, x, "x ", "From the left");
                side(ui, y, "y ", "From the top");
            }
        });
        row(ui, "Size", "Or drag its corners on the card", |ui| {
            side(ui, wide, "w ", "Width");
            side(ui, high, "h ", "Height");
        });
        let mut even = self.settings.in_proportion();
        row(ui, "", "", |ui| {
            let hint = "Its shape stays the same, and its words, corners, outlines and shadows grow with it. For the sizes here and for pulling a corner on the card";
            if ui.checkbox(&mut even, "Scale in proportion").on_hover_text(hint).changed() {
                self.settings.keep_proportion(even);
            }
        });
        if moved {
            let [x, y, wide, high] = self.inspector.frame;
            // The side that was changed says how much; the other follows.
            let by = |now: f64, was: f64| if was > 0.0 { now / was } else { 1.0 };
            let (across, down) = (by(wide, was.width()), by(high, was.height()));
            let by = if (across - 1.0).abs() >= (down - 1.0).abs() { across } else { down };
            commit.push(if even && (by - 1.0).abs() > 1e-9 {
                json!({"scale": by, "x": x, "y": y})
            } else {
                json!({"id": id.0, "x": x, "y": y, "width": wide, "height": high})
            });
        }
        // Hug: an Auto Layout frame shrinks to its children. Fill: share an Auto Layout parent's
        // free space. Fixed: its own size.
        if lays_out || flows.is_some() {
            for (i, (label, key)) in [("Width", "widthSizing"), ("Height", "heightSizing")].into_iter().enumerate() {
                let name = |s: Sizing| match s {
                    Sizing::Fixed => "Its own size",
                    Sizing::Hug => "Fits what is in it",
                    Sizing::Fill => "All the room there is",
                };
                row(ui, label, "", |ui| {
                    egui::ComboBox::from_id_salt(("sizing", i)).width(150.0).selected_text(name(sizing[i])).show_ui(ui, |ui| {
                        for (s, applies) in [(Sizing::Fixed, true), (Sizing::Hug, lays_out), (Sizing::Fill, flows.is_some())] {
                            if applies && ui.selectable_value(&mut sizing[i], s, name(s)).changed() {
                                commit.push(json!({"id": id.0, key: json_of(&s)}));
                            }
                        }
                    });
                });
            }
        }
        let side = self.session.stack().find_widget(id).and_then(|(_, w)| w.window).is_some_and(|win| win.kind == hs_doc::WindowKind::Side);
        if !side {
            row(ui, "Turned", "Or drag the round knob above it on the card (Shift: steps of 15°)", |ui| {
                let turn = number(&mut self.inspector.rotation, 0.5, 1).range(-180.0..=180.0).suffix("°");
                let r = ui.add(turn).on_hover_text("Degrees clockwise about its middle");
                if r.drag_stopped() || r.lost_focus() {
                    commit.push(json!({"id": id.0, "rotation": self.inspector.rotation}));
                }
            });
        }
        if flows.is_none() {
            let mut pins = current;
            row(ui, "Keeps to", "What it holds on to when the card, or what it is in, changes size", |ui| {
                use hs_doc::pins::Pin;
                let (start_h, start_v) = if in_group { ("The group", "The group") } else { ("Left", "Top") };
                let across = [(Pin::Start, start_h), (Pin::End, "Right"), (Pin::Both, "Both sides"), (Pin::Center, "Middle"), (Pin::Scale, "Scales")];
                let down = [(Pin::Start, start_v), (Pin::End, "Bottom"), (Pin::Both, "Both ends"), (Pin::Center, "Middle"), (Pin::Scale, "Scales")];
                for (salt, value, choices) in [("pin-h", &mut pins.horizontal, across), ("pin-v", &mut pins.vertical, down)] {
                    let shown = choices.iter().find(|(p, _)| p == value).map_or("?", |(_, l)| *l);
                    egui::ComboBox::from_id_salt((salt, id)).selected_text(shown).width(78.0).show_ui(ui, |ui| {
                        for (p, label) in choices {
                            ui.selectable_value(value, p, label);
                        }
                    });
                }
            });
            if pins != current {
                commit.push(json!({"id": id.0, "pins": json_of(&pins)}));
            }
        }
        row(ui, "In front", "Which is over which, where objects overlap", |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (label, to, hint) in [
                ("First", "front", "In front of all the others"),
                ("Up", "forward", "One further to the front"),
                ("Down", "backward", "One further to the back"),
                ("Last", "back", "Behind all the others"),
            ] {
                if ui.small_button(label).on_hover_text(hint).clicked() {
                    commit.push(json!({"arrange": to}));
                }
            }
        });
    }

    /// What is in Shape, for the shapes that have it.
    fn shape_summary(&self, kind: WidgetKind) -> Option<String> {
        let n = self.inspector.corners;
        Some(match kind {
            WidgetKind::Polygon => format!("{n:.0} sides"),
            WidgetKind::Star => format!("{n:.0} points"),
            WidgetKind::Path | WidgetKind::Rectangle | WidgetKind::Ellipse | WidgetKind::Line => String::new(),
            _ => return None,
        })
    }

    /// Shape: a polygon's sides, a star's points and inner radius, a path's points and data.
    fn shape_section(&mut self, ui: &mut egui::Ui, id: WidgetId, kind: WidgetKind, commit: &mut Vec<Value>) {
        let ins = &mut self.inspector;
        match kind {
            WidgetKind::Polygon | WidgetKind::Star => {
                let (label, prop) = if kind == WidgetKind::Star { ("Points", "points") } else { ("Sides", "sides") };
                let (lo, hi) = hs_doc::shape::CORNERS;
                row(ui, label, "", |ui| {
                    let r = ui.add(number(&mut ins.corners, 0.1, 0).range(f64::from(lo)..=f64::from(hi)));
                    if r.drag_stopped() || r.lost_focus() {
                        commit.push(json!({"id": id.0, "props": {prop: ins.corners.round()}}));
                    }
                });
                if kind == WidgetKind::Star {
                    row(ui, "Inside", "How far in it goes between its points", |ui| {
                        let r = ui.add(number(&mut ins.ratio, 0.5, 1).range(5.0..=100.0).suffix(" %"));
                        if r.drag_stopped() || r.lost_focus() {
                            commit.push(json!({"id": id.0, "props": {"ratio": ins.ratio / 100.0}}));
                        }
                    });
                }
            }
            WidgetKind::Path => {
                let r = crate::sections::tall_row(ui, "Outline", "Its points as SVG path data", |ui| {
                    ui.add(egui::TextEdit::multiline(&mut ins.d).code_editor().desired_rows(3).desired_width(f32::INFINITY))
                });
                if r.lost_focus() {
                    match hs_geom::BezPath::from_svg(&ins.d) {
                        Ok(_) => commit.push(json!({"id": id.0, "props": {"d": ins.d}})),
                        Err(e) => self.status = format!("That path data does not read as SVG ({e}); nothing changed."),
                    }
                }
            }
            _ => {}
        }
        if kind == WidgetKind::Path {
            if ui.small_button("Edit its points").on_hover_text("Or double-click it on the card, or press Enter").clicked() {
                self.edit_points(id);
            }
        } else if ui.small_button("Turn into a path").on_hover_text("The same outline, with points you can move").clicked() {
            self.run("widget.path", json!({"ids": [id.0]}));
        }
    }

    /// Layout: how a frame places what is in it.
    fn layout_section(&mut self, ui: &mut egui::Ui) {
        let Some(mut al) = self.inspector.layout else { return };
        let was = al;
        row(ui, "In a", "Which way what is in it goes", |ui| {
            ui.selectable_value(&mut al.mode, LayoutMode::Horizontal, "Row");
            ui.selectable_value(&mut al.mode, LayoutMode::Vertical, "Column");
        });
        row(ui, "Between", "The space between one and the next", |ui| {
            ui.add(number(&mut al.gap, 1.0, 1).range(0.0..=400.0).suffix(" px"));
        });
        row(ui, "Around", "The space between them and the frame's edges", |ui| {
            let mut pad = al.padding.top;
            if ui.add(number(&mut pad, 1.0, 1).range(0.0..=400.0).suffix(" px")).changed() {
                al.padding = hs_geom::Insets::uniform(pad);
            }
        });
        let along = |m: MainAlign| match m {
            MainAlign::Min => "From the start",
            MainAlign::Center => "In the middle",
            MainAlign::Max => "At the end",
            MainAlign::SpaceBetween => "Spread out",
        };
        row(ui, "Along", "Where they stand along the row or column", |ui| {
            egui::ComboBox::from_id_salt("main-align").width(120.0).selected_text(along(al.main_align)).show_ui(ui, |ui| {
                for m in [MainAlign::Min, MainAlign::Center, MainAlign::Max, MainAlign::SpaceBetween] {
                    ui.selectable_value(&mut al.main_align, m, along(m));
                }
            });
        });
        let across = |c: CrossAlign| match c {
            CrossAlign::Min => "From the start",
            CrossAlign::Center => "In the middle",
            CrossAlign::Max => "At the end",
            CrossAlign::Stretch => "Stretched",
        };
        row(ui, "Across", "Where they stand across it", |ui| {
            egui::ComboBox::from_id_salt("cross-align").width(120.0).selected_text(across(al.cross_align)).show_ui(ui, |ui| {
                for c in [CrossAlign::Min, CrossAlign::Center, CrossAlign::Max, CrossAlign::Stretch] {
                    ui.selectable_value(&mut al.cross_align, c, across(c));
                }
            });
        });
        row(ui, "Wrap", "", |ui| ui.checkbox(&mut al.wrap, "onto more lines").on_hover_text("When they do not fit on one"));
        self.inspector.layout = Some(al);
        if ui.small_button("Take the layout away").on_hover_text("What is in it stays where it is, and can be dragged again").clicked() {
            self.inspector.layout = None;
        }
        self.inspector.layout_dirty |= self.inspector.layout != Some(was);
    }

    /// Several objects: how many, lined up and spaced out, and made one.
    fn several_inspector(&mut self, ui: &mut egui::Ui) {
        let stack = self.session.stack();
        let names: Vec<&str> = self.session.selection.iter().filter_map(|id| stack.find_widget(*id)).map(|(_, w)| w.name.as_str()).collect();
        let n = names.len();
        ui.heading(format!("{n} objects"));
        ui.label(RichText::new(names.join(", ")).color(self.palette.text_muted));
        let mut run: Option<(&str, Value)> = None;
        self.section(ui, "together", "Line up", "", true, |_, ui| {
            for (label, hint, to) in [
                ("Across", "Their left edges, middles or right edges in one line", [("Left", "left"), ("Middle", "centerX"), ("Right", "right")]),
                ("Down", "Their tops, middles or bottoms in one line", [("Top", "top"), ("Middle", "centerY"), ("Bottom", "bottom")]),
            ] {
                row(ui, label, hint, |ui| {
                    for (word, to) in to {
                        if ui.small_button(word).clicked() {
                            run = Some(("widget.align", json!({"to": to})));
                        }
                    }
                });
            }
            if n > 2 {
                row(ui, "Evenly", "The same space between each and the next; the first and last stay", |ui| {
                    for (word, axis) in [("Across", "horizontal"), ("Down", "vertical")] {
                        if ui.small_button(word).clicked() {
                            run = Some(("widget.distribute", json!({"axis": axis})));
                        }
                    }
                });
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("Group").on_hover_text("Make them one object (Ctrl+G)").clicked() {
                run = Some(("widget.group", json!({})));
            }
            if ui.button("Duplicate").on_hover_text("Ctrl+D").clicked() {
                run = Some(("widget.duplicate", json!({})));
            }
        });
        ui.label(RichText::new("Drag one to move them together; the arrow keys nudge them (Shift: 10).").small().color(self.palette.text_muted));
        if let Some((cmd, p)) = run {
            self.run(cmd, p);
        }
    }

    fn card_inspector(&mut self, ui: &mut egui::Ui) {
        let current = self.session.current;
        let stack = self.session.stack();
        let Some(card) = stack.card(current) else { return };
        let index = stack.card_index(current).map_or(0, |i| i + 1);
        let total = stack.cards.len();
        let (marked, transition) = (card.marked, card.transition.map(|t| t.kind));
        let background = stack.background(card.background).map(|b| b.name.clone()).unwrap_or_default();
        let shared = stack.cards.iter().filter(|c| c.background == card.background).count();
        let background = if shared > 1 { format!("{background}, on {shared} cards") } else { background };
        let (components, tokens) = (stack.components.len(), stack.tokens.tokens.len());
        let plan = if card.plan.purpose.is_empty() { &card.plan.behaviour } else { &card.plan.purpose };
        let plan = if plan.is_empty() { "nothing written yet".to_string() } else { plan.lines().next().unwrap_or_default().to_string() };
        let logic = match on_card(stack, current).things() {
            _ if card.logic.off => "switched off".to_string(),
            0 => "nothing yet".into(),
            1 => "1 thing on this card".into(),
            n => format!("{n} things on this card"),
        };

        ui.heading(format!("Card {index} of {total}"));
        row(ui, "Name", "What scripts, rules and agents call it", |ui| {
            if left(&ui.add(egui::TextEdit::singleline(&mut self.inspector.name).desired_width(f32::INFINITY))) {
                let name = self.inspector.name.clone();
                self.run("card.rename", json!({"name": name}));
            }
        });
        row(ui, "", "", |ui| {
            if ui.small_button("Duplicate card").clicked() {
                self.run("card.duplicate", json!({}));
            }
            if ui.add_enabled(total > 1, egui::Button::new("Delete card").small()).clicked() {
                self.run("card.delete", json!({}));
            }
        });
        self.notes_section(ui);
        self.section(ui, "background", "Background", &background, true, |app, ui| app.background_section(ui));
        let way = TRANSITIONS.iter().find(|(k, _)| *k == transition).map_or("?", |(_, l)| *l);
        let how = if transition.is_some() { format!("{way}, {} ms", self.inspector.duration) } else { way.to_string() };
        self.section(ui, "transition", "How it arrives", &how, false, |app, ui| app.transition_section(ui, transition, marked));
        self.app_font_row(ui);
        if components > 0 {
            self.section(ui, "components", "Components", &components.to_string(), true, |app, ui| app.components_section(ui));
        }
        if tokens > 0 || self.inspector.asked("tokens") {
            self.section(ui, "stackTokens", "Design tokens", &tokens.to_string(), tokens == 0, |app, ui| app.tokens_section(ui));
        } else {
            ui.add_space(4.0);
            if ui.small_button("+ Design tokens").on_hover_text("Named colours and sizes that the looks of objects take their values from").clicked()
            {
                self.inspector.ask("tokens");
            }
        }
        ui.add_space(4.0);
        self.leads_to(ui, Band::Plan, &plan);
        self.leads_to(ui, Band::Logic, &logic);
        ui.add_space(8.0);
        ui.label(RichText::new("Click an object on the card to see what can be changed about it.").color(self.palette.text_muted));
    }

    /// Which background the card has, its name and its colour.
    fn background_section(&mut self, ui: &mut egui::Ui) {
        let stack = self.session.stack();
        let Some(card_bg) = stack.card(self.session.current).map(|c| c.background) else { return };
        let backgrounds: Vec<(BackgroundId, String)> = stack.backgrounds.iter().map(|b| (b.id, b.name.clone())).collect();
        let label = backgrounds.iter().find(|(id, _)| *id == card_bg).map_or("?".to_string(), |(_, n)| n.clone());
        row(ui, "Which", "What is on it shows on every card that has it", |ui| {
            let mut chosen = card_bg;
            egui::ComboBox::from_id_salt("card-bg").width(120.0).truncate().selected_text(label).show_ui(ui, |ui| {
                for (id, name) in &backgrounds {
                    ui.selectable_value(&mut chosen, *id, name);
                }
            });
            if chosen != card_bg {
                self.run("card.setBackground", json!({"background": chosen.0}));
            }
            if ui.small_button("New").on_hover_text("A new empty background for this card").clicked() {
                self.run("background.new", json!({"assign": true}));
            }
        });
        row(ui, "Its name", "", |ui| {
            if left(&ui.add(egui::TextEdit::singleline(&mut self.inspector.bg_name).desired_width(f32::INFINITY))) {
                let name = self.inspector.bg_name.clone();
                self.run("background.set", json!({"name": name}));
            }
        });
        row(ui, "Fill", "", |ui| {
            if ui.color_edit_button_srgba(&mut self.inspector.bg_fill).changed() {
                self.inspector.bg_dirty = true;
            }
        });
        if self.inspector.bg_dirty && !ui.input(|i| i.pointer.any_down()) {
            self.inspector.bg_dirty = false;
            let fill = doc_color(self.inspector.bg_fill).to_hex();
            self.run("background.set", json!({"fill": fill}));
        }
    }

    /// How the card comes in, and whether it is marked.
    fn transition_section(&mut self, ui: &mut egui::Ui, now: Option<TransitionKind>, marked: bool) {
        row(ui, "By", "What going to this card looks like", |ui| {
            let mut kind = now;
            let label = TRANSITIONS.iter().find(|(k, _)| *k == kind).map_or("?", |(_, l)| *l);
            egui::ComboBox::from_id_salt("transition").width(100.0).selected_text(label).show_ui(ui, |ui| {
                for (k, l) in TRANSITIONS {
                    ui.selectable_value(&mut kind, k, l);
                }
            });
            let taken = kind.is_some().then(|| ui.add(egui::DragValue::new(&mut self.inspector.duration).range(0..=5000).suffix(" ms")));
            if kind != now || taken.is_some_and(|r| r.drag_stopped() || r.lost_focus()) {
                self.run("card.transition", json!({"kind": kind.map(|k| json_of(&k)), "durationMs": self.inspector.duration}));
            }
        });
        row(ui, "Marked", "A mark of your own, for scripts: go to the next marked card", |ui| {
            let mut m = marked;
            if ui.checkbox(&mut m, "").changed() {
                self.run("card.mark", json!({"marked": m}));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
    use serde_json::json;

    use crate::EditorApp;

    /// A frame of the card's inspector, tall enough for all of it.
    fn frame(ctx: &egui::Context, app: &mut EditorApp, time: f64, events: Vec<Event>) {
        let screen_rect = Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(320.0, 3000.0)));
        app.lights.buttons.clear();
        let mut out = ctx.run_ui(RawInput { time: Some(time), events, screen_rect, ..RawInput::default() }, |ui| app.inspector(ui));
        out.textures_delta.clear();
    }

    /// The card, its background and the stack each have their rules in the inspector, and a button
    /// beside one runs that one.
    #[test]
    fn the_stacks_rules_are_edited_where_the_cards_are() {
        let ctx = egui::Context::default();
        let mut s = hs_engine::Session::untitled();
        let said = s.execute("widget.add", &json!({"kind": "text", "name": "Said"})).unwrap()["id"].as_u64().unwrap();
        for (target, event) in [("card", "openCard"), ("background", "openCard"), ("stack", "error")] {
            let says = json!({"do": "setProperty", "target": {"object": "widget", "id": said}, "property": "text", "value": target});
            s.execute("logic.set", &json!({"target": target, "rules": [{"event": event, "actions": [says]}]})).unwrap();
        }
        s.selection.clear();
        let mut app = EditorApp::new(&ctx, s);
        app.band = crate::band::Band::Logic;
        frame(&ctx, &mut app, -1.0, vec![]);
        for target in ["card", "background", "stack"] {
            app.show_logic_of(&json!(target));
        }
        let text = |app: &EditorApp| app.session.stack().find_widget(hs_doc::WidgetId(said)).unwrap().1.prop("text").as_text();
        for (n, target) in ["card", "background", "stack"].into_iter().enumerate() {
            let t = n as f64;
            frame(&ctx, &mut app, t, vec![]);
            // Sections open with a short animation: the place is read once they are still.
            frame(&ctx, &mut app, t + 0.5, vec![]);
            frame(&ctx, &mut app, t + 0.6, vec![]);
            let rules: Vec<_> = app.lights.buttons.iter().filter(|(what, _)| what == "rule 1").map(|(_, r)| r.center()).collect();
            assert_eq!(rules.len(), 3, "one of each: {:?}", app.lights.buttons);
            let button = |pressed| Event::PointerButton { pos: rules[n], button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            frame(&ctx, &mut app, t + 0.7, vec![Event::PointerMoved(rules[n]), button(true)]);
            frame(&ctx, &mut app, t + 0.8, vec![button(false)]);
            assert_eq!(text(&app), target);
        }
        // Each kept its own: lending the editor the buffers mixed nothing up.
        let st = app.session.stack();
        assert_eq!((st.logic.rules.len(), st.backgrounds[0].logic.rules.len(), st.cards[0].logic.rules.len()), (1, 1, 1));
        assert_eq!(st.logic.rules[0].event, "error");
    }
}
