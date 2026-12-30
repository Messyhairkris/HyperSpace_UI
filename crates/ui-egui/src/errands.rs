//! Starting an agent on a request from here: with the command the person has typed for it, once, which is kept on this
//! computer and in no stack. It reads the request beside the stack and writes its answer there, where it is found as
//! any other is (`crate::asking`). Only pressing the button starts it.

use std::time::Duration;

use egui::{RichText, Ui};
use hs_engine::programs::{By, Errand, for_a_request};

use crate::app::EditorApp;

/// How often one that works is listened to.
const LISTEN: Duration = Duration::from_millis(250);
/// How many of its last lines are shown.
const SHOWN: usize = 8;
const EXAMPLE: &str = "claude -p \"Read {{request}} and do what it asks.\" --permission-mode acceptEdits";

/// An agent that works on a request, or did.
pub(crate) struct Sent {
    errand: Errand,
    since: web_time::Instant,
    /// How long it took, once it has ended.
    took: Option<u64>,
}

impl Sent {
    /// It is through with it, one way or the other.
    #[cfg(test)]
    pub(crate) fn ended(&self) -> bool {
        self.took.is_some()
    }
}

/// What was pressed.
pub(crate) enum Send {
    /// Start it, with this command.
    Off(String),
    Stop,
}

impl EditorApp {
    /// Hears what the agents at work say.
    pub(crate) fn hear_errands(&mut self, ctx: &egui::Context) {
        for sent in self.asking.sent.values_mut().filter(|s| s.took.is_none()) {
            sent.errand.listen();
            if sent.errand.ended.is_some() {
                sent.took = Some(sent.since.elapsed().as_secs());
            }
            ctx.request_repaint_after(LISTEN);
        }
    }

    /// In the window of a request that waits for its answer: the command, and how it goes.
    pub(crate) fn errand(&mut self, ui: &mut Ui, n: u32) -> Option<Send> {
        let mut pressed = None;
        ui.add_space(6.0);
        ui.label("Or start it from here:");
        let typed = self.asking.command.get_or_insert_with(|| self.settings.agent().to_string());
        let at_work = self.asking.sent.get(&n).is_some_and(|s| s.took.is_none());
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if at_work {
                    if ui.button("Stop it").clicked() {
                        pressed = Some(Send::Stop);
                    }
                } else if ui.add_enabled(!typed.trim().is_empty(), egui::Button::new("Start it")).clicked() {
                    pressed = Some(Send::Off(typed.clone()));
                }
                let field = egui::TextEdit::singleline(typed).id_salt("agent command").font(egui::TextStyle::Monospace);
                ui.add(field.hint_text(EXAMPLE).desired_width(f32::INFINITY)).on_hover_text(format!("For example: {EXAMPLE}"));
            });
        });
        let words = "The command of your agent, as you would type it in a terminal; {{request}} is where the file with the request goes. It is kept on this computer, not in the stack.";
        ui.label(RichText::new(words).small().color(self.palette.text_muted));
        if let Some(sent) = self.asking.sent.get(&n) {
            let words = match (sent.took, sent.errand.ended.flatten()) {
                (None, _) => format!("It is at work: {} s", sent.since.elapsed().as_secs()),
                (Some(took), None | Some(0)) => format!("It ended after {took} s, and there is no answer yet."),
                (Some(took), Some(number)) => format!("It ended after {took} s with the number {number}, and there is no answer yet."),
            };
            ui.label(RichText::new(words).color(self.palette.plan));
            let lines = &sent.errand.lines;
            egui::Frame::new().fill(self.palette.sunken).inner_margin(6.0).corner_radius(4.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if lines.is_empty() {
                    ui.label(RichText::new("It has said nothing yet. Many say nothing until they are done.").small().color(self.palette.text_muted));
                }
                for l in lines.iter().skip(lines.len().saturating_sub(SHOWN)) {
                    let ink = if l.by == By::Trouble { self.palette.action } else { self.palette.text };
                    ui.label(RichText::new(&l.text).small().monospace().color(ink));
                }
            });
        }
        pressed
    }

    /// Starts the person's agent on the request `n`, or stops it.
    pub(crate) fn send(&mut self, n: u32, what: Send) {
        let Send::Off(command) = what else {
            if let Some(sent) = self.asking.sent.get_mut(&n) {
                sent.errand.stop();
            }
            return;
        };
        self.settings.keep_agent(&command);
        self.asking.sent.remove(&n);
        // The request as it is now, with what was wrong with the answer before.
        let wrong = self.asking.trouble.get(&n).map(String::as_str);
        let begun = hs_engine::asks::post_again(&self.session, n, wrong).and_then(|l| for_a_request(&self.session, &command, &l.request));
        self.status = match begun {
            Ok(errand) => {
                self.asking.sent.insert(n, Sent { errand, since: web_time::Instant::now(), took: None });
                "Your agent is at work. Its answer comes here by itself".into()
            }
            Err(e) => format!("Your agent was not started: {}", e.reason()),
        };
    }
}
#[cfg(test)]
#[cfg(windows)]
mod tests {
    use hs_doc::ask::Wish;
    use serde_json::json;

    use crate::hand::Hand;

    /// An agent as simple as can be: it answers with what lies ready beside it.
    #[test]
    fn an_agent_is_started_on_a_request_and_its_answer_found() {
        let dir = std::env::temp_dir().join(format!("hs errands {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("agent.cmd"), "@echo off\r\necho I read %~nx1\r\ncopy /y \"%~dp0ready.json\" \"%~dpn1.answer.json\" >nul\r\n")
            .unwrap();
        let mut h = Hand::with_database();
        h.run("file.save", json!({"path": dir.join("App.stack")}));
        h.app.ask(Wish::Look, false);
        h.rest(4);
        assert!(h.sees("Or start it from here:"), "{:?}", h.app.status);
        // Nothing starts without a command that says where the request goes.
        h.press_any(super::EXAMPLE);
        h.type_text("cmd /c echo hello");
        h.press_any("Start it");
        assert!(h.app.status.contains("write {{request}}"), "{}", h.app.status);
        let command = format!("\"{}\" {{{{request}}}}", dir.join("agent.cmd").display());
        let until = |h: &mut Hand, what: &str, done: &dyn Fn(&Hand) -> bool| {
            let begun = std::time::Instant::now();
            while !done(h) {
                assert!(begun.elapsed().as_secs() < 20, "{what}: {}", h.app.status);
                std::thread::sleep(std::time::Duration::from_millis(20));
                h.rest(1);
            }
        };
        let n = h.app.session.stack().asks[0].n;
        // The first answer does not work. The agent is told why when it is started again.
        std::fs::write(dir.join("ready.json"), "{\"ask\": 1, \"parts\": [{\"title\": \"x\", \"run\": [{\"do\": \"card.fly\", \"with\": {}}]}]}")
            .unwrap();
        h.app.asking.command = Some(command.clone());
        h.rest(2);
        h.press_any("Start it");
        until(&mut h, "the end", &|h| h.app.asking.sent.get(&n).is_some_and(|s| s.took.is_some()));
        assert!(h.sees("I read 1.md"), "what it says is seen");
        h.app.look_for_answers();
        assert!(h.app.asking.trouble.contains_key(&n));
        std::fs::write(
            dir.join("ready.json"),
            "{\"ask\": 1, \"says\": \"All clear.\", \"parts\": [{\"title\": \"It has no name yet\", \"says\": \"What is it?\"}]}",
        )
        .unwrap();
        h.rest(2);
        h.press_any("Start it");
        let request = std::fs::read_to_string(dir.join("App.asks").join("1.md")).unwrap();
        assert!(request.contains("# The answer before") && request.contains("card.fly") && request.matches("# The answer before").count() == 1);
        until(&mut h, "the end", &|h| h.app.asking.sent.get(&n).is_some_and(|s| s.took.is_some()));
        h.app.look_for_answers();
        h.rest(3);
        assert!(h.sees("All clear.") && h.sees("It has no name yet"), "{}", h.app.status);
        // It is the person's own, for all their stacks, and in none of them.
        assert_eq!(h.app.settings.agent(), command);
        assert!(!serde_json::to_string(h.app.session.stack()).unwrap().contains("agent.cmd"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
