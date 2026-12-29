//! What is wrong with the stack, for the person making it: the same that agents are told by `stack.check`. Marks on
//! the card, words in the panel of the object, and File > Check this stack with all of it, a click from each to where it is.
//! *Try everything* uses the stack in a copy and says what failed.

use egui::{RichText, Ui};
use hs_doc::{CardId, Owner, WidgetId};
use hs_engine::Mode;
use hs_engine::tryout::{Went, try_out};
use serde_json::json;

use crate::app::EditorApp;
use crate::band::Band;

/// How long the stack is left alone before it is looked over again: not at every step of a drag.
const REST: f64 = 0.6;
/// How long everything is tried, at most.
const TRY: std::time::Duration = std::time::Duration::from_secs(4);

/// One thing that was found.
#[derive(Clone, Debug, PartialEq)]
struct Said {
    /// Who it is about, as `stack.check` calls it.
    who: String,
    words: String,
    object: Option<WidgetId>,
    card: Option<CardId>,
    /// It will not work, rather than might not.
    broken: bool,
    /// It is about looks and places, not about what is done.
    design: bool,
}

#[derive(Default)]
pub(crate) struct Checked {
    /// The session's revision that was looked at, and the one seen last with the time it came.
    of: Option<u64>,
    last: Option<(u64, f64)>,
    said: Vec<Said>,
    /// The window is open.
    pub(crate) open: bool,
    /// What came of trying everything, and at which revision.
    went: Option<(u64, Went)>,
}

impl Checked {
    /// The objects something is said of.
    pub(crate) fn said_of_objects(&self) -> impl Iterator<Item = WidgetId> + '_ {
        self.said.iter().filter_map(|s| s.object)
    }
}

/// The message with a capital, as a sentence.
fn sentence(words: &str) -> String {
    let mut c = words.chars();
    c.next().map_or(String::new(), |first| first.to_uppercase().chain(c).collect())
}

impl EditorApp {
    /// Looks the stack over once nothing has changed for a moment, while it is being made.
    pub(crate) fn look_over(&mut self, ctx: &egui::Context) {
        // What is being typed or picked is not moved under somebody's hands.
        if self.session.mode != Mode::Edit || ctx.egui_wants_keyboard_input() || self.fonts.is_listed() {
            return;
        }
        let (now, revision) = (ctx.input(|i| i.time), self.session.revision());
        if self.checked.of == Some(revision) {
            return;
        }
        match self.checked.last {
            Some((r, since)) if r == revision => {
                if now - since < REST || ctx.input(|i| i.pointer.any_down()) {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(REST));
                    return;
                }
            }
            _ => {
                self.checked.last = Some((revision, now));
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(REST));
                return;
            }
        }
        self.checked.of = Some(revision);
        self.checked.said = self.findings();
    }

    fn findings(&self) -> Vec<Said> {
        let report = hs_engine::cmd::check::check_stack(&self.session);
        let stack = self.session.stack();
        let list = |key: &str, broken: bool| {
            let one = |v: &serde_json::Value| {
                let object = v["id"].as_u64().map(WidgetId);
                let on = object.and_then(|id| stack.find_widget(id)).and_then(|(owner, _)| match owner {
                    Owner::Card(c) => Some(c),
                    Owner::Background(b) => stack.cards.iter().find(|c| c.background == b).map(|c| c.id),
                });
                let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
                Said {
                    who: text("object"),
                    words: text("message"),
                    object,
                    card: v["card"].as_u64().map(CardId).or(on),
                    broken,
                    design: v["layer"] == "design",
                }
            };
            report[key].as_array().into_iter().flatten().map(one).collect::<Vec<_>>()
        };
        let mut all = list("problems", true);
        all.extend(list("warnings", false));
        all
    }

    /// Beside the screen's name: how much there is to look at, which opens all of it.
    pub(crate) fn check_chip(&mut self, ui: &mut Ui) {
        let n = self.checked.said.len();
        if n == 0 {
            return;
        }
        let text = RichText::new(format!("{n} to look at")).color(self.palette.action);
        if ui.add(egui::Button::new(text).frame(false)).on_hover_text("Things that will not work, or may not, in the whole stack").clicked() {
            self.checked.open = !self.checked.open;
        }
    }

    /// In the panel: what is said of the object `id`. What the screen's own remarks say is left to them, which have a
    /// button that puts it right.
    pub(crate) fn checked_rows(&mut self, ui: &mut Ui, id: WidgetId) {
        let known: Vec<String> = self.remarks().iter().filter(|r| r.id == id).map(|r| r.words.clone()).collect();
        // In a part of its own, also when it is empty: a box further down stays the box it is when words come or go.
        ui.scope(|ui| {
            for s in self.checked.said.iter().filter(|s| s.object == Some(id) && !known.contains(&s.words)) {
                ui.add(egui::Label::new(RichText::new(sentence(&s.words)).color(self.palette.action)).wrap());
            }
        });
    }

    /// Everything that was found, by card; and a try of everything.
    pub(crate) fn check_window(&mut self, ctx: &egui::Context) {
        if !self.checked.open {
            return;
        }
        let (mut open, mut go, mut attempt) = (true, None, false);
        egui::Window::new("To look at").open(&mut open).collapsible(false).default_width(420.0).default_pos([560.0, 60.0]).show(ctx, |ui| {
            let (p, stack) = (&self.palette, self.session.stack());
            ui.set_min_width(380.0);
            if self.checked.said.is_empty() {
                ui.label("Nothing found: every name in a rule or a script is there, and all words can be read.");
            }
            egui::ScrollArea::vertical().id_salt("said").max_height(330.0).show(ui, |ui| {
                let mut last = None;
                let mut said: Vec<&Said> = self.checked.said.iter().collect();
                said.sort_by_key(|s| s.card.and_then(|c| stack.card_index(c)).map_or(0, |i| i + 1));
                for (i, s) in said.into_iter().enumerate() {
                    if last != Some(s.card) {
                        last = Some(s.card);
                        let name = s.card.and_then(|c| stack.card(c)).map_or("The whole stack", |c| c.name.as_str());
                        ui.add_space(4.0);
                        ui.label(RichText::new(name).strong());
                    }
                    ui.push_id(i, |ui| {
                        let who = s.object.and_then(|id| stack.find_widget(id)).map_or(s.who.as_str(), |(_, w)| w.name.as_str());
                        let rule = s.who.split_once(", rule ").map(|(_, n)| format!(", rule {n}")).unwrap_or_default();
                        let words = format!("{who}{rule}: {}", s.words);
                        let colour = if s.broken { p.action } else { p.text };
                        let label = egui::Label::new(RichText::new(words).color(colour)).wrap().sense(egui::Sense::click());
                        if ui.add(label).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Go there").clicked() {
                            go = Some(s.clone());
                        }
                    });
                }
            });
            ui.separator();
            let hint = "Uses the stack in a copy as somebody would: opens every card, types, presses everything. Your stack and its database stay as they are";
            attempt = ui.button("Try everything").on_hover_text(hint).clicked();
            if let Some((of, went)) = &self.checked.went {
                self.went_words(ui, went, *of == self.session.revision());
            }
        });
        self.checked.open = open;
        if attempt {
            let went = try_out(&self.session, self.session.file.clone(), TRY);
            self.checked.went = Some((self.session.revision(), went));
        }
        if let Some(s) = go {
            self.go_to_said(&s);
        }
    }

    fn went_words(&self, ui: &mut Ui, went: &Went, fresh: bool) {
        let muted = self.palette.text_muted;
        let cards = if went.cards == 1 { "1 card".to_string() } else { format!("{} cards", went.cards) };
        let mut words = format!("Tried {cards} and pressed {} things: ", went.pressed);
        words.push_str(match went.faults.len() {
            0 => "nothing failed.",
            1 => "this failed.",
            _ => "these failed.",
        });
        if went.cut_short {
            words.push_str(" There was no time for all of it.");
        }
        if !fresh {
            words.push_str(" That was before the last change.");
        }
        ui.label(RichText::new(words).color(muted));
        egui::ScrollArea::vertical().id_salt("went").max_height(180.0).show(ui, |ui| {
            for f in &went.faults {
                ui.add(egui::Label::new(RichText::new(sentence(&f.to_string())).color(self.palette.action)).wrap().selectable(true));
            }
        });
    }

    /// To the card and the object, in the layer where it can be put right.
    fn go_to_said(&mut self, s: &Said) {
        let band = if s.design { Band::Design } else { Band::Logic };
        if let Some(card) = s.card.filter(|c| *c != self.session.current) {
            self.run("card.go", json!({"to": card.0}));
        }
        if let Some(id) = s.object {
            self.go_to_widget(id);
        }
        self.go_to(None, band);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::band::Band;
    use crate::hand::Hand;

    #[test]
    fn what_agents_are_told_a_person_sees_too() {
        let mut h = Hand::new(hs_engine::Session::untitled());
        h.run("widget.add", json!({"kind": "text", "name": "Title", "text": "Hello", "x": 40, "y": 40, "width": 200, "height": 40}));
        h.rest(30);
        assert!(!h.texts().iter().any(|(t, _)| t.contains("to look at")), "{:?}", h.app.checked.said);
        h.run("card.new", json!({}));
        let id = h.run("widget.prebuilt", json!({"kind": "button", "name": "Next", "x": 100, "y": 100}))["id"].as_u64().unwrap();
        h.run("logic.set", json!({"target": id, "script": "on mouseUp\n  put 1 into field \"Gone\"\nend mouseUp"}));
        h.run("card.go", json!({"to": "first"}));
        // Not at once, and not at every change: after a moment.
        assert!(!h.sees("2 to look at"));
        h.rest(30);
        h.press_any("2 to look at");
        let line = h.texts().into_iter().map(|(t, _)| t).find(|t| t.starts_with("Next: ") && t.contains("gone")).unwrap();
        h.press_any(&line);
        assert_eq!((h.app.session.current, h.app.band), (h.app.session.stack().cards[1].id, Band::Logic));
        h.app.go_to(None, Band::Design);
        h.run("widget.select", json!({"ids": [id]}));
        h.rest(2);
        assert!(h.panel().iter().any(|t| t.contains("Its words are still")), "{:?}", h.panel());

        h.press_any("Try everything");
        h.rest(2);
        let texts: Vec<String> = h.texts().into_iter().map(|(t, _)| t).collect();
        assert!(texts.iter().any(|t| t.contains("this failed")) && texts.iter().any(|t| t.contains("when \"Next\" is pressed")), "{texts:?}");
    }
}
