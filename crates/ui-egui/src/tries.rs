//! Try it: the ▶ beside each rule, action and script handler in the inspector (`logic.try`), and the
//! lights that show what ran.
//!
//! The lights are not only for tries: whatever runs while a stack is used in the editor lights up
//! too, when the inspector shows it. Several actions that ran in one go light up one after another,
//! so that their order can be seen; one that waits stays lit until it goes on; one that failed is red.

use egui::Color32;
use hs_doc::CardId;
use hs_engine::cmd::tries::{Ran, Step, waiting_at};
use hs_runtime::Target;
use serde_json::{Value, json};

use crate::app::EditorApp;

/// How long a light takes to fade, in seconds, and how long a red one stays.
const FADE: f64 = 1.0;
const FAILED: f64 = 5.0;
/// Between the lights of actions that ran in one go.
const APART: f64 = 0.12;
/// The most a light may lag behind what it shows, in a stack that runs rules all the time.
const LAG: f64 = 1.5;

const RED: Color32 = Color32::from_rgb(0xC0, 0x3A, 0x3A);
const ORANGE: Color32 = Color32::from_rgb(0xB8, 0x78, 0x28);

#[derive(Default)]
pub(crate) struct Lights {
    /// What ran, and when its light goes on (egui time).
    lit: Vec<(Ran, f64)>,
    /// What is being tried, and when there is a step to undo, how many steps undo then has: said
    /// when it has ended.
    tried: Option<(String, Option<usize>)>,
    /// Where the ▶ buttons were last drawn, for the tests to press.
    #[cfg(test)]
    pub(crate) buttons: Vec<(String, egui::Rect)>,
}

impl Lights {
    /// How an error after a wait is told: as the end of what was being tried, if it was that.
    pub(crate) fn failed_later(&mut self, error: String) -> String {
        match self.tried.take() {
            Some((what, _)) => format!("Tried {what}: it failed after a wait ({error}). Ctrl+Z puts the stack back."),
            None => error,
        }
    }
}

/// The colours of one object's steps in this frame.
#[derive(Default)]
pub(crate) struct Glow(Vec<(Step, Color32)>);

impl Glow {
    pub(crate) fn of(&self, step: &Step) -> Color32 {
        self.0.iter().rev().find(|(s, _)| s == step).map_or(Color32::TRANSPARENT, |(_, c)| *c)
    }
}

/// Draws `add` over a light of `colour`, which reaches a little past it.
pub(crate) fn lit<R>(ui: &mut egui::Ui, colour: Color32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let under = ui.painter().add(egui::Shape::Noop);
    let drawn = ui.scope(add);
    if colour != Color32::TRANSPARENT {
        ui.painter().set(under, egui::Shape::rect_filled(drawn.response.rect.expand(4.0), 5.0, colour));
    }
    drawn.inner
}

/// The ▶ button; `what` says what it runs.
pub(crate) fn button(ui: &mut egui::Ui, what: &str) -> egui::Response {
    ui.small_button("\u{25b6}").on_hover_text(format!("Try it: run {what} now, also in Edit mode. One Ctrl+Z puts the stack back."))
}

impl EditorApp {
    /// Each frame: lights up what ran since the last one, and says when a try has ended.
    pub(crate) fn lights(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        for ran in std::mem::take(&mut self.session.ran) {
            // A failure is told of a step already noted: it turns that light red.
            if ran.failed {
                self.lights.lit.retain(|(r, _)| (r.of, &r.step) != (ran.of, &ran.step));
            }
            // One after another within an object, whose steps are seen together; another object's
            // do not hold it up.
            let after = self.lights.lit.iter().filter(|(r, _)| r.of == ran.of).map(|(_, from)| from + APART).fold(now, f64::max);
            self.lights.lit.push((ran, if after - now < LAG { after } else { now }));
        }
        self.lights.lit.retain(|(r, from)| now - from < if r.failed { FAILED } else { FADE });
        if !self.lights.lit.is_empty() {
            ctx.request_repaint();
        }
        // Nothing more to say about a try that was put back, from wherever it was undone.
        if let Some((_, Some(steps))) = &self.lights.tried
            && self.session.undo_steps() < *steps
        {
            self.lights.tried = None;
        }
        if !self.session.is_trying()
            && let Some((what, undo)) = self.lights.tried.take()
        {
            let outside = self.session.take_outside();
            let undo = undo.is_some();
            let back = match (undo, outside.is_empty()) {
                (false, _) => String::new(),
                (true, true) => " Ctrl+Z puts the stack back.".into(),
                (true, false) => format!(" Ctrl+Z puts the stack back, but not what it did to {}.", outside.join(" and ")),
            };
            let only = if !undo && !outside.is_empty() {
                format!(" Undo cannot take back what it did to {}.", outside.join(" and "))
            } else {
                String::new()
            };
            self.status = format!("Tried {what}.{back}{only}");
        }
    }

    /// The colours of `of`'s steps now.
    pub(crate) fn glow(&self, ctx: &egui::Context, of: Target) -> Glow {
        let now = ctx.input(|i| i.time);
        let accent = self.palette.accent;
        // A wait is lit for as long as it lasts, under anything newer.
        let waiting = waiting_at(&self.session).into_iter().filter(|(o, ..)| *o == of);
        let mut out: Vec<(Step, Color32)> = waiting.map(|(_, rule, action)| (Step::Action { rule, action }, accent.gamma_multiply(0.35))).collect();
        for (ran, from) in self.lights.lit.iter().filter(|(r, from)| r.of == of && *from <= now) {
            let left = 1.0 - ((now - from) / if ran.failed { FAILED } else { FADE }).clamp(0.0, 1.0);
            let (colour, strength) = match (&ran.step, ran.failed) {
                (_, true) => (RED, 0.8),
                (Step::NotNow { .. }, _) => (ORANGE, 0.8),
                _ => (accent, 0.6),
            };
            // Never paler than the wait it is on.
            let shown = colour.gamma_multiply(strength * left as f32);
            if !(left < 0.6 && out.iter().any(|(s, _)| *s == ran.step) && !ran.failed) {
                out.push((ran.step.clone(), shown));
            }
        }
        Glow(out)
    }

    /// The object a Logic card's `target` names, as the engine knows it.
    pub(crate) fn logic_target(&self, target: &Value) -> Target {
        let current = self.session.current;
        let background = self.session.stack().card(current).map(|c| c.background);
        match (target.as_u64(), target.as_str()) {
            (Some(id), _) => Target::Widget(hs_doc::WidgetId(id)),
            (None, Some("stack")) => Target::Stack,
            (None, Some("background")) => background.map_or(Target::Stack, Target::Background),
            _ => Target::Card(CardId(current.0)),
        }
    }

    /// Runs `logic.try` with `params`, saying in the status bar what comes of it.
    pub(crate) fn try_it(&mut self, ctx: &egui::Context, params: Value) {
        let number = |key: &str| params[key].as_u64().map(|n| n + 1);
        let what = match (number("rule"), number("action")) {
            (Some(rule), Some(action)) => format!("action {action} of rule {rule}"),
            (Some(rule), None) => format!("rule {rule}"),
            _ => format!("\"on {}\"", params["handler"].as_str().unwrap_or_default()),
        };
        self.lights.tried = None;
        // Its waits are counted from here, not from the next frame.
        self.browse.clock_time.get_or_insert(ctx.input(|i| i.time));
        match self.run("logic.try", params) {
            Some(r) if r["held"] == json!(false) => {
                self.status = format!("Tried {what}: it did nothing, because its \"only if\" does not hold now.");
            }
            Some(r) => {
                if r["waiting"] == json!(true) {
                    self.status = format!("Trying {what}: it is waiting. Ctrl+Z stops it and puts the stack back.");
                }
                self.lights.tried = Some((what, (r["undo"] == json!(true)).then(|| self.session.undo_steps())));
            }
            None => {
                let outside = self.session.take_outside();
                let left =
                    if outside.is_empty() { String::new() } else { format!(", but not what it had already done to {}", outside.join(" and ")) };
                self.status = format!("Tried {what}: it failed ({}), so the stack is as it was{left}.", self.status);
            }
        }
        ctx.request_repaint();
    }

    /// A ▶ for each handler of the script of `target`, over its box.
    pub(crate) fn handler_buttons(&mut self, ui: &mut egui::Ui, target: &Value) {
        let of = self.logic_target(target);
        let Ok(r) = self.session.execute("logic.get", &json!({"target": target})) else { return };
        let names: Vec<String> = match hs_runtime::script::parse(r["script"].as_str().unwrap_or_default()) {
            Ok(script) => script.handlers.into_iter().filter(|h| h.kind == hs_runtime::script::HandlerKind::On).map(|h| h.name).collect(),
            Err(_) => return,
        };
        if names.is_empty() {
            return;
        }
        let glow = self.glow(ui.ctx(), of);
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            for name in &names {
                let lit = glow.of(&Step::Handler { name: name.clone() });
                let mut button = egui::Button::new(format!("\u{25b6} {name}")).small();
                if lit != Color32::TRANSPARENT {
                    button = button.fill(lit);
                }
                let r = ui.add(button).on_hover_text(format!("Try it: run on {name} now, also in Edit mode. One Ctrl+Z puts the stack back."));
                #[cfg(test)]
                self.lights.buttons.push((name.clone(), r.rect));
                if r.clicked() {
                    chosen = Some(name.clone());
                }
            }
        });
        if let Some(name) = chosen {
            self.try_it(ui.ctx(), json!({"target": target, "handler": name}));
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
    use hs_doc::WidgetId;
    use serde_json::json;

    use crate::EditorApp;

    /// A frame of the inspector's Logic for `id`, with the parts of the editor's frame that matter.
    fn frame(ctx: &egui::Context, app: &mut EditorApp, id: u64, time: f64, events: Vec<Event>) {
        let screen_rect = Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(320.0, 1200.0)));
        app.lights.buttons.clear();
        app.session.selection = vec![WidgetId(id)];
        app.band = crate::band::Band::Logic;
        let mut out = ctx.run_ui(RawInput { time: Some(time), events, screen_rect, ..RawInput::default() }, |ui| {
            app.clock(ctx);
            app.lights(ctx);
            app.inspector(ui);
        });
        out.textures_delta.clear();
    }

    fn press(ctx: &egui::Context, app: &mut EditorApp, id: u64, time: f64, button: &str) {
        let pos = app.lights.buttons.iter().find(|(n, _)| n == button).unwrap_or_else(|| panic!("no {button}")).1.center();
        let click = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        frame(ctx, app, id, time, vec![Event::PointerMoved(pos)]);
        frame(ctx, app, id, time + 0.01, vec![click(true)]);
        frame(ctx, app, id, time + 0.02, vec![click(false)]);
    }

    #[test]
    fn the_buttons_run_a_rule_an_action_and_a_handler() {
        let ctx = egui::Context::default();
        let mut s = hs_engine::Session::untitled();
        let id = s.execute("widget.add", &json!({"kind": "text", "props": {"text": "before"}})).unwrap()["id"].as_u64().unwrap();
        let set = |t: &str| json!({"do": "setProperty", "target": {"object": "me"}, "property": "text", "value": t});
        let rules = json!([{"event": "mouseUp", "actions": [set("one"), {"do": "wait", "seconds": "1"}, set("two")]}]);
        s.execute("logic.set", &json!({"target": id, "rules": rules, "script": "on hello\n  put \"script\" into me\nend hello"})).unwrap();
        let mut app = EditorApp::new(&ctx, s);
        let shows = |app: &EditorApp| app.session.stack().find_widget(WidgetId(id)).unwrap().1.prop("text").as_text();
        frame(&ctx, &mut app, id, 0.0, Vec::new());
        frame(&ctx, &mut app, id, 0.1, Vec::new());

        press(&ctx, &mut app, id, 1.0, "rule 1");
        assert_eq!(shows(&app), "one");
        assert!(app.status.contains("waiting"), "{}", app.status);
        frame(&ctx, &mut app, id, 1.5, Vec::new());
        assert_eq!(shows(&app), "one");
        // The clock runs for it in Edit mode, and it says when it has ended.
        frame(&ctx, &mut app, id, 2.2, Vec::new());
        frame(&ctx, &mut app, id, 2.3, Vec::new());
        assert_eq!(shows(&app), "two");
        assert_eq!(app.status, "Tried rule 1. Ctrl+Z puts the stack back.");
        app.run("edit.undo", serde_json::Value::Null);
        assert_eq!(shows(&app), "before");

        frame(&ctx, &mut app, id, 3.0, Vec::new());
        press(&ctx, &mut app, id, 3.1, "rule 1, action 3");
        assert_eq!(shows(&app), "two");
        frame(&ctx, &mut app, id, 3.5, Vec::new());
        press(&ctx, &mut app, id, 3.6, "hello");
        assert_eq!(shows(&app), "script");
    }

    #[test]
    fn an_object_lights_up_in_order_and_at_once() {
        use hs_engine::cmd::tries::{Ran, Step};
        let ctx = egui::Context::default();
        let mut app = EditorApp::new(&ctx, hs_engine::Session::untitled());
        let of = |id| hs_runtime::Target::Widget(WidgetId(id));
        let step = |action| Step::Action { rule: 0, action };
        // One message that ten objects hear, with two actions each.
        app.session.ran = (1..=10).flat_map(|id| (0..2).map(move |n| Ran { of: of(id), step: step(n), failed: false })).collect();
        let lit = |ctx: &egui::Context, app: &EditorApp, id, n| app.glow(ctx, of(id)).of(&step(n)) != egui::Color32::TRANSPARENT;
        frame(&ctx, &mut app, 99, 1.0, Vec::new());
        assert!(lit(&ctx, &app, 1, 0) && lit(&ctx, &app, 10, 0), "the last to hear it as soon as the first");
        assert!(!lit(&ctx, &app, 10, 1), "its second action a moment later");
        frame(&ctx, &mut app, 99, 1.2, Vec::new());
        assert!(lit(&ctx, &app, 10, 1));
        frame(&ctx, &mut app, 99, 3.0, Vec::new());
        assert!(!lit(&ctx, &app, 10, 1), "and out");
    }

    #[test]
    fn a_failure_is_told_and_marked() {
        let ctx = egui::Context::default();
        let mut s = hs_engine::Session::untitled();
        let id = s.execute("widget.add", &json!({"kind": "text"})).unwrap()["id"].as_u64().unwrap();
        let nowhere = json!({"do": "goToCard", "target": {"card": "named", "name": "Nowhere"}});
        let wait = json!({"do": "wait", "seconds": "1"});
        s.execute("logic.set", &json!({"target": id, "rules": [{"event": "mouseUp", "actions": [wait, nowhere]}]})).unwrap();
        let mut app = EditorApp::new(&ctx, s);
        frame(&ctx, &mut app, id, 0.0, Vec::new());
        app.try_it(&ctx, json!({"target": id, "rule": 0, "action": 1}));
        assert_eq!(app.status, "Tried action 2 of rule 1: it failed (not found: card named `Nowhere`), so the stack is as it was.");
        frame(&ctx, &mut app, id, 1.0, Vec::new());
        frame(&ctx, &mut app, id, 2.0, Vec::new());
        let of = hs_runtime::Target::Widget(WidgetId(id));
        let step = hs_engine::cmd::tries::Step::Action { rule: 0, action: 1 };
        let red = app.glow(&ctx, of).of(&step);
        assert!(red.r() > red.g() && red.r() > red.b(), "{red:?}");
        frame(&ctx, &mut app, id, 9.0, Vec::new());
        assert_eq!(app.glow(&ctx, of).of(&step), egui::Color32::TRANSPARENT);

        app.try_it(&ctx, json!({"target": id, "rule": 0}));
        frame(&ctx, &mut app, id, 10.5, Vec::new());
        assert!(
            app.status.starts_with("Tried rule 1: it failed after a wait (") && app.status.ends_with("). Ctrl+Z puts the stack back."),
            "{}",
            app.status
        );
    }

    #[test]
    fn undo_while_it_waits_says_nothing_more() {
        let ctx = egui::Context::default();
        let mut s = hs_engine::Session::untitled();
        let id = s.execute("widget.add", &json!({"kind": "text"})).unwrap()["id"].as_u64().unwrap();
        let rules = json!([{"event": "mouseUp", "actions": [{"do": "wait", "seconds": "5"}, {"do": "setVisible", "target": {"object": "me"}, "visible": false}]}]);
        s.execute("logic.set", &json!({"target": id, "rules": rules})).unwrap();
        let mut app = EditorApp::new(&ctx, s);
        app.try_it(&ctx, json!({"target": id, "rule": 0}));
        assert!(app.session.is_trying());
        app.run("edit.undo", serde_json::Value::Null);
        frame(&ctx, &mut app, id, 9.0, Vec::new());
        frame(&ctx, &mut app, id, 20.0, Vec::new());
        assert!(app.session.stack().find_widget(WidgetId(id)).unwrap().1.visible);
        assert_eq!(app.status, "");
        // Undone from the Message Box, too.
        app.try_it(&ctx, json!({"target": id, "rule": 0}));
        app.status.clear();
        crate::run_message(&mut app.session, "undo");
        frame(&ctx, &mut app, id, 21.0, Vec::new());
        assert_eq!(app.status, "");
    }
}
