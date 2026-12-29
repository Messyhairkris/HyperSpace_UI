//! Watches on the canvas (`hs_engine::cmd::watch`): a label for each value kept in sight, over the
//! card in Edit and Browse mode, with a slider when the person gave it one. Only the editor draws
//! them; the player has none of this.
//!
//! A label keeps its size on the screen whatever the zoom, and its place on the card. It is moved
//! by dragging it, and its right-click menu holds the rest. Values to watch are offered by a
//! right-click on an object or on the card, and by the toolbar's Watch menu.

use egui::{Color32, RichText, Sense, Vec2};
use hs_doc::WidgetId;
use hs_engine::cmd::watch;
use serde_json::{Value, json};

use crate::app::EditorApp;
use crate::paint::View;

/// How long a slider is on the screen.
const SLIDER: f32 = 130.0;
/// What a value that cannot be shown is written in.
const TROUBLE: Color32 = Color32::from_rgb(0xE8, 0xA0, 0x50);

#[derive(Default)]
pub(crate) struct Watches {
    /// Not shown for now; they stay in the stack.
    pub(crate) hidden: bool,
    /// The label being dragged, and how far (screen points).
    drag: Option<(usize, Vec2)>,
    /// The watch whose slider is being dragged: the drag is one undo step.
    sliding: Option<usize>,
    /// The object a right-click in Browse mode was on.
    pub(crate) target: Option<WidgetId>,
    /// The expression being typed.
    expression: String,
    /// Where the last slider was drawn, for the tests to take hold of.
    #[cfg(test)]
    slider_at: Option<egui::Rect>,
    /// And the expression's field.
    #[cfg(test)]
    field_at: Option<egui::Rect>,
}

/// A right-click menu on `response` that stays open while a field in it is clicked and typed into
/// (egui's own closes at any click). Its buttons close it themselves.
pub(crate) fn lasting_menu(response: &egui::Response, content: impl FnOnce(&mut egui::Ui)) {
    egui::Popup::context_menu(response).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(content);
}

impl EditorApp {
    /// Draws the labels of the watches on this card, and takes what is done to them.
    pub(crate) fn watches(&mut self, ui: &mut egui::Ui, view: View, area: egui::Rect) {
        if self.watches.hidden || self.session.stack().watches.is_empty() {
            return;
        }
        let stack = self.session.stack();
        let here: Vec<(usize, hs_doc::watch::Watch)> =
            stack.watches.iter().enumerate().filter(|(_, w)| w.is_on(stack, self.session.current)).map(|(i, w)| (i, w.clone())).collect();
        let mut commands: Vec<(&str, Value)> = Vec::new();
        for (i, w) in &here {
            let dragged = self.watches.drag.filter(|(d, _)| d == i).map_or(Vec2::ZERO, |(_, by)| by);
            let at = view.pos(w.x, w.y) + dragged;
            // Beside the card is fine; under the panels it could not be reached.
            let at = at.clamp(area.min, (area.max - Vec2::new(60.0, 24.0)).max(area.min));
            self.watch_label(ui, (*i, w), at, view, &mut commands);
        }
        for (id, params) in commands {
            self.run(id, params);
        }
        // How long ago a source was fetched goes on counting.
        if here.iter().any(|(_, w)| matches!(w.what, hs_doc::watch::Watched::Source { .. })) {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    fn watch_label(
        &mut self,
        ui: &mut egui::Ui,
        (i, w): (usize, &hs_doc::watch::Watch),
        at: egui::Pos2,
        view: View,
        commands: &mut Vec<(&'static str, Value)>,
    ) {
        let reading = watch::read(&self.session, w);
        let (fill, border, muted, text) = (self.palette.raised, self.palette.border, self.palette.text_muted, self.palette.text);
        let builder = egui::UiBuilder::new().id_salt(("watch", i)).max_rect(egui::Rect::from_min_size(at, Vec2::new(520.0, 26.0)));
        ui.scope_builder(builder, |ui| {
            egui::Frame::new().fill(fill).stroke(egui::Stroke::new(1.0, border)).corner_radius(5).inner_margin(egui::Margin::symmetric(7, 3)).show(
                ui,
                |ui| {
                    ui.horizontal(|ui| {
                        let mut line = egui::text::LayoutJob::default();
                        let font = egui::FontId::proportional(13.0);
                        line.append(&reading.label, 0.0, egui::TextFormat::simple(font.clone(), muted));
                        line.append(&reading.text, 8.0, egui::TextFormat::simple(font, if reading.failed { TROUBLE } else { text }));
                        let r = ui.add(egui::Label::new(line).selectable(false).extend().sense(Sense::click_and_drag()));
                        let r = r
                            .on_hover_cursor(egui::CursorIcon::Grab)
                            .on_hover_text("Watched here, not in the app you build. Drag to move; right-click for a slider or to remove it.");
                        if r.dragged() {
                            let by = self.watches.drag.filter(|(d, _)| *d == i).map_or(Vec2::ZERO, |(_, by)| by);
                            self.watches.drag = Some((i, by + r.drag_delta()));
                        }
                        if r.drag_stopped()
                            && let Some((_, by)) = self.watches.drag.take()
                        {
                            let (x, y) = (w.x + f64::from(by.x / view.zoom), w.y + f64::from(by.y / view.zoom));
                            commands.push(("watch.set", json!({"index": i, "x": x.round(), "y": y.round()})));
                        }
                        lasting_menu(&r, |ui| self.watch_options(ui, i, w, &reading, commands));
                        // Beside the value, so that a label is one row high and those below stay clear.
                        if let (Some([low, high]), Some(n), true) = (w.slider, reading.number, reading.settable) {
                            self.watch_slider(ui, i, [low, high], n, commands);
                        }
                    })
                },
            );
        });
    }

    fn watch_slider(&mut self, ui: &mut egui::Ui, i: usize, [low, high]: [f64; 2], n: f64, commands: &mut Vec<(&'static str, Value)>) {
        let mut v = n;
        ui.spacing_mut().slider_width = SLIDER;
        let mut slider = egui::Slider::new(&mut v, low..=high).show_value(false).clamping(egui::SliderClamping::Edits);
        // Whole numbers stay whole where that leaves enough steps.
        if n.fract() == 0.0 && low.fract() == 0.0 && high.fract() == 0.0 && high - low >= 10.0 {
            slider = slider.step_by(1.0);
        }
        let r = ui.add(slider);
        #[cfg(test)]
        {
            self.watches.slider_at = Some(r.rect);
        }
        if r.changed() && v != n {
            let step = self.watches.sliding != Some(i);
            self.watches.sliding = Some(i);
            commands.push(("watch.put", json!({"index": i, "value": v, "step": step})));
        }
        if !ui.input(|input| input.pointer.any_down()) {
            self.watches.sliding = None;
        }
        // The stack's keys stay the stack's after a drag.
        if r.has_focus() {
            r.surrender_focus();
        }
    }

    /// A label's menu: its slider, and stopping.
    fn watch_options(
        &self,
        ui: &mut egui::Ui,
        i: usize,
        w: &hs_doc::watch::Watch,
        reading: &watch::Reading,
        commands: &mut Vec<(&'static str, Value)>,
    ) {
        match (w.slider, reading.number.filter(|_| reading.settable)) {
            (None, Some(n)) => {
                if ui.button("Set it with a slider").clicked() {
                    commands.push(("watch.set", json!({"index": i, "slider": watch::range(&self.session, w, n)})));
                    ui.close();
                }
            }
            (Some([mut low, mut high]), _) => {
                ui.horizontal(|ui| {
                    ui.label("Slider from");
                    let a = ui.add(egui::DragValue::new(&mut low).speed(1.0).max_decimals(2));
                    ui.label("to");
                    let b = ui.add(egui::DragValue::new(&mut high).speed(1.0).max_decimals(2));
                    if (a.changed() || b.changed()) && low < high {
                        commands.push(("watch.set", json!({"index": i, "slider": [low, high]})));
                    }
                });
                if ui.button("No slider").clicked() {
                    commands.push(("watch.set", json!({"index": i, "slider": null})));
                    ui.close();
                }
            }
            (None, None) => {}
        }
        if ui.button("Stop watching").clicked() {
            commands.push(("watch.remove", json!({"index": i})));
            ui.close();
        }
    }

    /// Adds a watch, showing the labels again if they were hidden.
    fn watch(&mut self, what: Value) {
        self.watches.hidden = false;
        self.run("watch.add", what);
    }

    /// The properties of `id` to choose from, each with its value now.
    pub(crate) fn watch_properties(&mut self, ui: &mut egui::Ui, id: WidgetId) {
        let mut chosen = None;
        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
            for (property, value) in watch::properties(&self.session, id) {
                let short: String = value.chars().take(24).collect();
                if ui.button(format!("{property}   {short}")).clicked() {
                    chosen = Some(property);
                    ui.close();
                }
            }
        });
        if let Some(property) = chosen {
            self.watch(json!({"object": id.0, "property": property}));
        }
    }

    /// Everything that can be watched: `object`'s properties, the globals, the data sources, and an
    /// expression of the person's own.
    pub(crate) fn watch_menu(&mut self, ui: &mut egui::Ui, object: Option<WidgetId>) {
        let muted = self.palette.text_muted;
        let name = object.and_then(|id| self.session.stack().find_widget(id).map(|(_, w)| (id, w.name.clone())));
        match name {
            Some((id, name)) => {
                let title = if name.is_empty() { id.to_string() } else { name };
                ui.menu_button(format!("Watch {title}"), |ui| self.watch_properties(ui, id));
            }
            None => {
                ui.label(RichText::new("Right-click an object to watch one of its properties.").color(muted));
            }
        }
        let globals = watch::globals(&self.session);
        ui.menu_button("Watch a global", |ui| {
            if globals.is_empty() {
                ui.label(RichText::new("No script declares one (global score).").color(muted));
            }
            for g in &globals {
                if ui.button(g).clicked() {
                    self.watch(json!({"global": g}));
                    ui.close();
                }
            }
        });
        let sources: Vec<String> = self.session.stack().sources.iter().map(|d| d.name.clone()).collect();
        if !sources.is_empty() {
            ui.menu_button("Watch a data source", |ui| {
                for s in &sources {
                    if ui.button(s).clicked() {
                        self.watch(json!({"source": s}));
                        ui.close();
                    }
                }
            });
        }
        ui.separator();
        ui.label("Watch an expression");
        let field = egui::TextEdit::singleline(&mut self.watches.expression).hint_text("the left of group \"Boat\" + 10").desired_width(220.0);
        let r = ui.add(field);
        #[cfg(test)]
        {
            self.watches.field_at = Some(r.rect);
        }
        let entered = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if entered && !self.watches.expression.trim().is_empty() {
            let text = self.watches.expression.trim().to_string();
            self.watches.hidden = false;
            // One that does not read stays in the box to be put right; the status bar says why.
            if self.run("watch.add", json!({"expression": text})).is_some() {
                self.watches.expression.clear();
                ui.close();
            }
        }
        if !self.session.stack().watches.is_empty() {
            ui.separator();
            let label = if self.watches.hidden { "Show watches" } else { "Hide watches" };
            if ui.button(label).clicked() {
                self.watches.hidden = !self.watches.hidden;
                ui.close();
            }
            if ui.button("Stop watching everything").clicked() {
                self.run("watch.remove", json!({}));
                ui.close();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
    use hs_doc::WidgetId;
    use serde_json::json;

    use crate::EditorApp;

    const SIZE: egui::Vec2 = egui::vec2(1000.0, 700.0);

    /// A frame of the canvas alone with these events.
    fn frame(ctx: &egui::Context, app: &mut EditorApp, time: f64, events: Vec<Event>) {
        let screen_rect = Some(egui::Rect::from_min_size(Pos2::ZERO, SIZE));
        let mut out = ctx.run_ui(RawInput { time: Some(time), events, screen_rect, ..RawInput::default() }, |ui| app.canvas(ui));
        out.textures_delta.clear();
    }

    /// Presses at `from`, moves to `to` in steps and lets go.
    fn drag(ctx: &egui::Context, app: &mut EditorApp, start: f64, from: Pos2, to: Pos2) {
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        frame(ctx, app, start, vec![Event::PointerMoved(from)]);
        frame(ctx, app, start + 0.1, vec![button(from, true)]);
        for step in 1..=5 {
            let at = from + (to - from) * (step as f32 / 5.0);
            frame(ctx, app, start + 0.1 + f64::from(step) * 0.05, vec![Event::PointerMoved(at)]);
        }
        frame(ctx, app, start + 0.5, vec![button(to, false)]);
        frame(ctx, app, start + 0.6, Vec::new());
    }

    fn app(ctx: &egui::Context) -> (EditorApp, WidgetId) {
        let mut s = hs_engine::Session::untitled();
        let id = s.execute("widget.add", &json!({"kind": "rectangle", "name": "Boat", "x": 300.0, "y": 300.0})).unwrap()["id"].as_u64().unwrap();
        s.execute("watch.add", &json!({"object": id, "property": "left", "x": 20.0, "y": 20.0})).unwrap();
        s.execute("watch.set", &json!({"index": 0, "slider": [0, 800]})).unwrap();
        let mut app = EditorApp::new(ctx, s);
        app.view_request = None;
        (app, WidgetId(id))
    }

    #[test]
    fn a_label_is_moved_and_its_slider_sets_the_value() {
        let ctx = egui::Context::default();
        let (mut app, id) = app(&ctx);
        frame(&ctx, &mut app, 0.0, Vec::new());
        // The view is at 100 % with the card's corner at the pan: the label is drawn 20 in from it.
        let corner = crate::viewport::origin(egui::Rect::from_min_size(Pos2::ZERO, SIZE), app.pan);
        let label = corner + egui::vec2(20.0 + 20.0, 20.0 + 12.0);
        let left = |app: &EditorApp| app.session.stack().find_widget(id).unwrap().1.frame.x0;
        drag(&ctx, &mut app, 1.0, label, label + egui::vec2(50.0, 30.0));
        let w = app.session.stack().watches[0].clone();
        assert_eq!((w.x, w.y, left(&app)), (70.0, 50.0, 300.0), "the label moved, not the object");
        // Its slider, beside the value, dragged past its right end.
        let slider = app.watches.slider_at.unwrap();
        assert!(slider.height() < 24.0 && slider.left() > label.x, "{slider:?}");
        drag(&ctx, &mut app, 2.0, slider.center(), slider.center() + egui::vec2(200.0, 0.0));
        assert_eq!(left(&app), 800.0);
        assert!(ctx.memory(|m| m.focused()).is_none(), "keys are free for the stack");
        assert!(app.session.undo());
        assert_eq!(left(&app), 300.0, "one undo step");
    }

    #[test]
    fn a_right_click_offers_watches_in_both_modes() {
        for mode in ["edit", "browse"] {
            let ctx = egui::Context::default();
            let (mut app, id) = app(&ctx);
            app.session.execute("mode.set", &json!({"mode": mode})).unwrap();
            frame(&ctx, &mut app, 0.0, Vec::new());
            let corner = crate::viewport::origin(egui::Rect::from_min_size(Pos2::ZERO, SIZE), app.pan);
            let pos = corner + egui::vec2(320.0, 320.0);
            let button = |pressed| Event::PointerButton { pos, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
            frame(&ctx, &mut app, 0.1, vec![Event::PointerMoved(pos)]);
            frame(&ctx, &mut app, 0.2, vec![button(true)]);
            frame(&ctx, &mut app, 0.3, vec![button(false)]);
            frame(&ctx, &mut app, 0.4, Vec::new());
            assert!(egui::Popup::is_any_open(&ctx), "{mode}");
            let on = if mode == "edit" { app.session.selection.first().copied() } else { app.watches.target };
            assert_eq!(on, Some(id), "{mode}");
        }
    }

    #[test]
    fn an_expression_is_typed_in_the_menu() {
        let ctx = egui::Context::default();
        let (mut app, _) = app(&ctx);
        app.session.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        frame(&ctx, &mut app, 0.0, Vec::new());
        let corner = crate::viewport::origin(egui::Rect::from_min_size(Pos2::ZERO, SIZE), app.pan);
        let click = |pos, button| {
            [true, false].map(|pressed| vec![Event::PointerMoved(pos), Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }])
        };
        let mut time = 0.0;
        let mut frames = |app: &mut EditorApp, events: Vec<Vec<Event>>| {
            for e in events {
                time += 0.1;
                frame(&ctx, app, time, e);
            }
        };
        frames(&mut app, click(corner + egui::vec2(320.0, 320.0), PointerButton::Secondary).to_vec());
        frames(&mut app, vec![Vec::new(), Vec::new()]);
        let field = app.watches.field_at.unwrap().center();
        frames(&mut app, click(field, PointerButton::Primary).to_vec());
        frames(&mut app, vec![Vec::new()]);
        assert!(egui::Popup::is_any_open(&ctx), "a click in the field leaves the menu open");
        let enter = Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
        frames(&mut app, vec![vec![Event::Text("1 + (".into())], vec![enter.clone()], Vec::new()]);
        assert_eq!(app.session.stack().watches.len(), 1, "one that does not read is not added");
        assert!(app.status.contains("does not read"), "{}", app.status);
        frames(&mut app, click(field, PointerButton::Primary).to_vec());
        frames(&mut app, vec![vec![Event::Text("2)".into())], vec![enter], Vec::new()]);
        let w = app.session.stack().watches.last().unwrap();
        assert_eq!(hs_engine::cmd::watch::read(&app.session, w).text, "3");
    }

    #[test]
    fn the_player_and_hidden_labels_take_nothing() {
        let ctx = egui::Context::default();
        let (mut app, _) = app(&ctx);
        app.watches.hidden = true;
        frame(&ctx, &mut app, 0.0, Vec::new());
        let corner = crate::viewport::origin(egui::Rect::from_min_size(Pos2::ZERO, SIZE), app.pan);
        let label = corner + egui::vec2(40.0, 32.0);
        let before = app.session.stack().watches.clone();
        drag(&ctx, &mut app, 1.0, label, label + egui::vec2(50.0, 30.0));
        app.watches.hidden = false;
        app.player = true;
        drag(&ctx, &mut app, 2.0, label, label + egui::vec2(50.0, 30.0));
        assert_eq!(app.session.stack().watches, before);
    }
}
