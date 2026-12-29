//! The Logic Card's visual rules in the inspector: "When <event>" and a list of action blocks,
//! each with its own fields. Every change commits through `logic.set`, so it is one undo step and
//! the same rules an agent writes over MCP.

use egui::RichText;
use hs_doc::{Action, CardRef, ObjectRef, Rule, Stack};
use hs_engine::cmd::tries::Step;
use serde_json::{Value, json};

use crate::app::EditorApp;
use crate::logic_panel::Typed;
use crate::tries;

/// The events a rule can be for, what each means, and whether one reaches an object (the others
/// only go to the card, its background and the stack).
const EVENTS: [(&str, &str, bool); 12] = [
    ("mouseUp", "clicked", true),
    ("mouseDown", "pressed with the mouse", true),
    ("change", "its value changes", true),
    ("keyDown", "a key is pressed", true),
    ("keyUp", "a key is let go", true),
    ("timer", "every so many seconds", true),
    ("openCard", "the card opens", false),
    ("closeCard", "the card closes", false),
    ("startUp", "the program starts", false),
    ("dataChanged", "a data source brought new rows", false),
    ("error", "something fails", true),
    ("tick", "60 times a second", true),
];

const KINDS: [&str; 13] = [
    "Go to card",
    "Set property",
    "Show or hide",
    "Show message",
    "Send message",
    "Wait",
    "Play sound",
    "Run SQL",
    "Refresh data",
    "HTTP request",
    "Copy file",
    "Extract archive",
    "Script",
];

fn kind_of(a: &Action) -> usize {
    match a {
        Action::GoToCard { .. } => 0,
        Action::SetProperty { .. } => 1,
        Action::SetVisible { .. } => 2,
        Action::ShowMessage { .. } => 3,
        Action::SendMessage { .. } => 4,
        Action::Wait { .. } => 5,
        Action::PlaySound { .. } => 6,
        Action::RunQuery { .. } => 7,
        Action::RefreshData { .. } => 8,
        Action::HttpRequest { .. } => 9,
        Action::CopyFile { .. } => 10,
        Action::ExtractArchive { .. } => 11,
        Action::Script { .. } => 12,
    }
}

fn new_action(kind: usize) -> Action {
    match kind {
        0 => Action::GoToCard { target: CardRef::Next },
        1 => Action::SetProperty { target: ObjectRef::Me, property: "text".into(), value: String::new() },
        2 => Action::SetVisible { target: ObjectRef::Me, visible: false },
        3 => Action::ShowMessage { text: String::new() },
        4 => Action::SendMessage { message: String::new(), to: None },
        5 => Action::Wait { seconds: "1".into() },
        6 => Action::PlaySound { media: String::new() },
        7 => Action::RunQuery { sql: "SELECT * FROM items".into(), into: None },
        8 => Action::RefreshData { source: String::new() },
        9 => Action::HttpRequest { method: "GET".into(), url: "https://".into(), body: String::new(), into: None },
        10 => Action::CopyFile { from: String::new(), to: String::new() },
        11 => Action::ExtractArchive { archive: String::new(), to: String::new() },
        _ => Action::Script { code: String::new() },
    }
}

/// A rule in a few words, for the title of its section: `clicked: go to card, wait`.
pub(crate) fn in_words(rule: &Rule) -> String {
    let when = if hs_runtime::is_key_message(&rule.event) && !rule.key.is_empty() {
        format!("{} {}", rule.key, if rule.event.eq_ignore_ascii_case("keyUp") { "let go" } else { "pressed" })
    } else if rule.event.eq_ignore_ascii_case("timer") {
        format!("every {} s", rule.every)
    } else {
        let known = EVENTS.iter().find(|(e, ..)| hs_runtime::same_message(e, &rule.event));
        known.map_or_else(|| format!("\u{201c}{}\u{201d}", rule.event), |(_, what, _)| (*what).to_string())
    };
    let does: Vec<String> =
        rule.actions.iter().map(|a| KINDS[kind_of(a)]).map(|k| if k.starts_with("Run SQL") { k.into() } else { k.to_lowercase() }).collect();
    format!("{when}: {}", if does.is_empty() { "nothing yet".into() } else { does.join(", ") })
}

/// A single-line field; `true` when editing it ended (commit then).
fn text(ui: &mut egui::Ui, label: &str, value: &mut String, hint: &str) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(f32::INFINITY)).lost_focus()
    })
    .inner
}

/// `me` or a widget name; an empty name means me.
fn object(ui: &mut egui::Ui, label: &str, r: &mut ObjectRef) -> bool {
    let mut name = match r {
        ObjectRef::Me => String::new(),
        ObjectRef::Named { name } => name.clone(),
        ObjectRef::Widget { id } => format!("#{}", id.0),
    };
    let done = text(ui, label, &mut name, "me, or a widget name");
    if done {
        let n = name.trim();
        *r = if n.is_empty() || n.eq_ignore_ascii_case("me") { ObjectRef::Me } else { ObjectRef::Named { name: n.to_string() } };
    }
    done
}

/// A message's name, with the names the stack already uses to pick from; `true` when to commit.
fn message(ui: &mut egui::Ui, id: egui::Id, name: &mut String, stack: &Stack) -> bool {
    let mut done = false;
    beside(ui, |ui| {
        ui.menu_button("Names", |ui| {
            let names = hs_engine::cmd::check::messages(stack);
            if names.is_empty() {
                ui.label("No messages in this stack yet: type a name of your own.");
            }
            for n in names {
                if ui.button(&n).clicked() {
                    *name = n;
                    done = true;
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text("The messages this stack already sends or listens for");
        done |=
            ui.add(egui::TextEdit::singleline(name).id(id).hint_text("a name, like Ball kicked").desired_width(ui.available_width())).lost_focus();
    });
    done
}

/// A row laid out from the right: a button first, then a field in whatever room is left. (A field
/// given a width that only just does not fit widens the inspector a little on every frame.)
fn beside<R>(ui: &mut egui::Ui, row: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.horizontal(|ui| ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), row).inner).inner
}

/// What a rule is for: the event, and the key, the seconds or the message's name it needs. `true`
/// when a change should be committed.
fn event(ui: &mut egui::Ui, name_id: egui::Id, i: usize, rule: &mut Rule, on_object: bool) -> bool {
    // Still the stack's own message while its name is being typed, even if it passes through one
    // of the events' names on the way ("tick", "ticket sold").
    let own = !hs_runtime::is_event(&rule.event) || ui.memory(|m| m.has_focus(name_id));
    let mut changed = false;
    let shown = if own { "a message" } else { rule.event.as_str() };
    egui::ComboBox::from_id_salt(("event", i)).selected_text(shown).height(320.0).show_ui(ui, |ui| {
        for (e, what, reaches) in EVENTS {
            let chosen = !own && hs_runtime::same_message(&rule.event, e);
            if (reaches || !on_object || chosen) && ui.selectable_label(chosen, format!("{e}  ·  {what}")).clicked() {
                rule.event = e.to_string();
                rule.key = if hs_runtime::is_key_message(e) { "Space".into() } else { String::new() };
                rule.every = if e == "timer" { 1.0 } else { 0.0 };
                changed = true;
            }
        }
        if ui.selectable_label(own, "a message  ·  sent by a Send message block").clicked() && !own {
            (rule.event, rule.key, rule.every) = (String::new(), String::new(), 0.0);
            changed = true;
        }
    });
    changed
}

/// The second line of a rule: the key, the seconds or the message's name.
fn event_detail(ui: &mut egui::Ui, name_id: egui::Id, i: usize, rule: &mut Rule, stack: &Stack, warn: egui::Color32) -> bool {
    let mut changed = false;
    if !hs_runtime::is_event(&rule.event) || ui.memory(|m| m.has_focus(name_id)) {
        changed = message(ui, name_id, &mut rule.event, stack);
    } else if hs_runtime::is_key_message(&rule.event) {
        if hs_engine::cmd::screen::has_no_key_for(stack, &rule.event) {
            let on = stack.screen.as_ref().map_or("This screen", |s| s.name.as_str());
            ui.label(RichText::new(format!("{on} has no keyboard to press it on.")).color(warn));
        }
        ui.horizontal(|ui| {
            ui.label("key");
            let shown = if rule.key.is_empty() { "any key" } else { rule.key.as_str() };
            egui::ComboBox::from_id_salt(("key", i)).selected_text(shown).height(320.0).show_ui(ui, |ui| {
                changed |= ui.selectable_value(&mut rule.key, String::new(), "any key").changed();
                for k in hs_runtime::message::KEYS {
                    changed |= ui.selectable_value(&mut rule.key, k.to_string(), k).changed();
                }
            });
        });
    } else if rule.event.eq_ignore_ascii_case("timer") {
        ui.horizontal(|ui| {
            ui.label("every");
            let r = ui.add(egui::DragValue::new(&mut rule.every).range(0.1..=86_400.0).speed(0.1).max_decimals(2).suffix(" s"));
            changed = (r.changed() && !r.dragged()) || r.drag_stopped();
        });
    } else if rule.event.eq_ignore_ascii_case("error") {
        let words = "of this object, or of anything on it. In the actions, = the errorMessage is what went wrong and = the errorPlace where.";
        ui.label(RichText::new(words).small().weak());
    }
    changed
}

/// An optional widget name (empty: none).
fn optional(ui: &mut egui::Ui, label: &str, hint: &str, r: &mut Option<ObjectRef>) -> bool {
    let mut name = match r {
        Some(ObjectRef::Named { name }) => name.clone(),
        Some(ObjectRef::Me) => "me".into(),
        Some(ObjectRef::Widget { id }) => format!("#{}", id.0),
        None => String::new(),
    };
    let done = text(ui, label, &mut name, hint);
    if done {
        let n = name.trim();
        *r = match n {
            "" => None,
            m if m.eq_ignore_ascii_case("me") => Some(ObjectRef::Me),
            _ => Some(ObjectRef::Named { name: n.to_string() }),
        };
    }
    done
}

fn into(ui: &mut egui::Ui, r: &mut Option<ObjectRef>) -> bool {
    optional(ui, "into", "a widget name (optional)", r)
}

fn card(ui: &mut egui::Ui, salt: (usize, usize), r: &mut CardRef) -> bool {
    let mut changed = false;
    let label = match r {
        CardRef::Next => "next".to_string(),
        CardRef::Previous => "previous".into(),
        CardRef::First => "first".into(),
        CardRef::Last => "last".into(),
        CardRef::Named { .. } => "named…".into(),
        CardRef::Id { id } => format!("#{}", id.0),
    };
    ui.horizontal(|ui| {
        ui.label("card");
        egui::ComboBox::from_id_salt(("card-ref", salt)).selected_text(label).show_ui(ui, |ui| {
            for (choice, text) in [(CardRef::Next, "next"), (CardRef::Previous, "previous"), (CardRef::First, "first"), (CardRef::Last, "last")] {
                if ui.selectable_label(*r == choice, text).clicked() {
                    *r = choice;
                    changed = true;
                }
            }
            if ui.selectable_label(matches!(r, CardRef::Named { .. }), "named…").clicked() && !matches!(r, CardRef::Named { .. }) {
                *r = CardRef::Named { name: String::new() };
                changed = true;
            }
        });
        if let CardRef::Named { name } = r {
            changed |= ui.add(egui::TextEdit::singleline(name).hint_text("card name").desired_width(f32::INFINITY)).lost_focus();
        }
    });
    changed
}

/// The fields of one action; `true` when a change should be committed.
fn fields(ui: &mut egui::Ui, salt: (usize, usize), a: &mut Action, stack: &Stack) -> bool {
    match a {
        Action::GoToCard { target } => card(ui, salt, target),
        Action::SetProperty { target, property, value } => {
            let mut c = object(ui, "of", target);
            c |= text(ui, "set", property, "text, label, visible, x ...");
            c | text(ui, "to", value, "a value, or = the left of me + 10")
        }
        Action::RunQuery { sql, into: dest } => {
            let c = ui.add(egui::TextEdit::multiline(sql).code_editor().desired_rows(2).desired_width(f32::INFINITY)).lost_focus();
            c | into(ui, dest)
        }
        Action::CopyFile { from, to } => text(ui, "from", from, "path") | text(ui, "to", to, "path"),
        Action::ExtractArchive { archive, to } => text(ui, "archive", archive, "file.zip") | text(ui, "to", to, "folder"),
        Action::HttpRequest { method, url, body, into: dest } => {
            let mut c = false;
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("method", salt)).selected_text(method.as_str()).width(70.0).show_ui(ui, |ui| {
                    for m in ["GET", "POST", "PUT", "PATCH", "DELETE"] {
                        if ui.selectable_label(method == m, m).clicked() {
                            *method = m.into();
                            c = true;
                        }
                    }
                });
                c |= ui.add(egui::TextEdit::singleline(url).desired_width(f32::INFINITY)).lost_focus();
            });
            if method != "GET" && method != "DELETE" {
                c |= text(ui, "body", body, "request body");
            }
            c | into(ui, dest)
        }
        Action::SetVisible { target, visible } => {
            let mut c = false;
            ui.horizontal(|ui| {
                c |= ui.selectable_value(visible, true, "Show").changed();
                c |= ui.selectable_value(visible, false, "Hide").changed();
            });
            c | object(ui, "", target)
        }
        Action::ShowMessage { text: said } => text(ui, "say", said, "what the dialog says, or = formula"),
        Action::SendMessage { message: name, to } => {
            let c = message(ui, ui.scope_id().with(("send-name", salt)), name, stack);
            c | optional(ui, "to", "everyone on this card, or a widget name", to)
        }
        Action::Wait { seconds } => text(ui, "seconds", seconds, "a number, or = formula"),
        Action::PlaySound { media } => text(ui, "sound", media, "media name, or stop"),
        Action::RefreshData { source } => text(ui, "source", source, "a data source's name (empty: all)"),
        Action::Script { code } => ui
            .add(egui::TextEdit::multiline(code).code_editor().desired_rows(3).desired_width(f32::INFINITY).hint_text("put 1 into field \"n\""))
            .lost_focus(),
    }
}

impl EditorApp {
    /// The rules of the object `target` (a widget id, or "card"), as `typed` has them, and + for one
    /// more, with whatever else can be added (`more`) beside it.
    pub(crate) fn rules_editor(&mut self, ui: &mut egui::Ui, target: Value, typed: &mut Typed, more: impl FnOnce(&mut EditorApp, &mut egui::Ui)) {
        let rules = &mut typed.rules;
        let sentence = &mut typed.english;
        let muted = self.palette.text_muted;
        let accent = self.palette.accent;
        let warn = self.palette.action;
        let mut commit = false;
        let mut remove_rule = None;
        let mut add_sentence = None;
        let on_object = target.is_number();
        let mut attempt: Option<Value> = None;
        let glow = self.glow(ui.ctx(), self.logic_target(&target));
        #[cfg(test)]
        let buttons = &mut self.lights.buttons;
        let stack = self.session.stack();
        // Plain English: `logic.english` makes the rule offline when the sentence is in its
        // grammar; otherwise it waits for an agent (`logic.pending`, then `logic.set`).
        beside(ui, |ui| {
            let add = ui.button("Add").clicked();
            let r = ui.add(
                egui::TextEdit::singleline(sentence)
                    .hint_text("When the Next button is clicked, go to the next card")
                    .desired_width(ui.available_width()),
            );
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (add || enter) && !sentence.trim().is_empty() {
                add_sentence = Some(std::mem::take(sentence).trim().to_string());
            }
        });
        for (i, rule) in rules.iter_mut().enumerate() {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                let name_id = ui.scope_id().with(("event-name", i));
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut rule.enabled, "").on_hover_text("Enabled").changed() {
                        // Switching on an agent's proposal is approving it.
                        rule.proposed &= !rule.enabled;
                        commit = true;
                    }
                    ui.label("When");
                    commit |= event(ui, name_id, i, rule, on_object);
                    let r = tries::button(ui, "this rule");
                    #[cfg(test)]
                    buttons.push((format!("rule {}", i + 1), r.rect));
                    if r.clicked() {
                        attempt = Some(json!({"target": target, "rule": i}));
                    }
                    if ui.small_button("×").on_hover_text("Delete this rule").clicked() {
                        remove_rule = Some(i);
                    }
                });
                commit |= event_detail(ui, name_id, i, rule, stack, warn);
                if rule.proposed {
                    // An agent wrote this: it does nothing until the person has read it.
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Proposed by an agent. Read the actions below; it stays off until you approve it.").color(accent));
                        if ui.button("Approve").clicked() {
                            rule.proposed = false;
                            rule.enabled = true;
                            commit = true;
                        }
                        if ui.button("Reject").on_hover_text("Delete this proposal").clicked() {
                            remove_rule = Some(i);
                        }
                    });
                }
                tries::lit(ui, glow.of(&Step::NotNow { rule: i }), |ui| {
                    commit |= text(ui, "only if", &mut rule.condition, "always; or field \"Name\" is not empty; or = total > 0");
                });
                if !rule.english.is_empty() {
                    ui.label(RichText::new(format!("\u{201c}{}\u{201d}", rule.english)).italics().color(muted));
                    if rule.actions.is_empty() {
                        ui.label(
                            RichText::new("Waiting for an agent to turn this into actions: connect one with `stack-cli mcp` and ask it to fill in the pending rules. Or add actions yourself.")
                                .small()
                                .color(muted),
                        );
                    }
                }
                let (mut remove, mut up) = (None, None);
                for (j, action) in rule.actions.iter_mut().enumerate() {
                    ui.separator();
                    let colour = glow.of(&Step::Action { rule: i, action: j });
                    tries::lit(ui, colour, |ui| {
                    ui.horizontal(|ui| {
                        let mut kind = kind_of(action);
                        egui::ComboBox::from_id_salt(("kind", i, j)).selected_text(KINDS[kind]).show_ui(ui, |ui| {
                            for (k, label) in KINDS.iter().enumerate() {
                                ui.selectable_value(&mut kind, k, *label);
                            }
                        });
                        if kind != kind_of(action) {
                            *action = new_action(kind);
                            commit = true;
                        }
                        let r = tries::button(ui, "this action alone");
                        #[cfg(test)]
                        buttons.push((format!("rule {}, action {}", i + 1, j + 1), r.rect));
                        if r.clicked() {
                            attempt = Some(json!({"target": target, "rule": i, "action": j}));
                        }
                        if j > 0 && ui.small_button("Up").on_hover_text("Run earlier").clicked() {
                            up = Some(j);
                        }
                        if ui.small_button("×").on_hover_text("Remove this action").clicked() {
                            remove = Some(j);
                        }
                    });
                    commit |= fields(ui, (i, j), action, stack);
                    });
                }
                if let Some(j) = up {
                    rule.actions.swap(j - 1, j);
                    commit = true;
                }
                if let Some(j) = remove {
                    rule.actions.remove(j);
                    commit = true;
                }
                ui.menu_button("+ Action", |ui| {
                    for (k, label) in KINDS.iter().enumerate() {
                        if ui.button(*label).clicked() {
                            rule.actions.push(new_action(k));
                            commit = true;
                            ui.close();
                        }
                    }
                });
            });
        }
        if let Some(i) = remove_rule {
            rules.remove(i);
            commit = true;
        }
        let mut one_more = false;
        ui.horizontal_wrapped(|ui| {
            one_more = crate::sections::adds(ui, &[("Rule", "When something happens, do these actions")]).is_some();
            more(self, ui);
        });
        if one_more {
            // A card is not clicked as often as it opens.
            let event = if on_object { "mouseUp" } else { "openCard" };
            rules.push(Rule { event: event.into(), actions: vec![new_action(0)], ..Rule::default() });
            commit = true;
        }
        if commit {
            let rules = serde_json::to_value(&typed.rules).unwrap_or(Value::Null);
            self.run("logic.set", json!({"target": target, "rules": rules}));
        }
        // After any edit above, so that what is tried is what is seen.
        if let Some(params) = attempt {
            self.try_it(ui.ctx(), params);
        }
        // After any edit above, so the new rule is not overwritten; the inspector reloads it.
        if let Some(sentence) = add_sentence
            && let Some(r) = self.run("logic.english", json!({"target": target, "sentence": sentence}))
        {
            // It may be on another object, whose section then shows it.
            self.show_logic_of(&r["target"]);
            self.status = if r["understood"] == json!(true) {
                r["note"].as_str().map_or_else(|| "Understood: the rule is on the object the sentence names".to_string(), str::to_string)
            } else {
                format!(
                    "Not understood at character {}: {}. Kept for an agent to fill in, or add its actions yourself.",
                    r["at"],
                    r["message"].as_str().unwrap_or_default()
                )
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use hs_doc::Rule;
    use serde_json::json;

    use super::{EVENTS, KINDS, kind_of, new_action};

    #[test]
    fn every_event_and_action_is_offered() {
        for k in 0..KINDS.len() {
            assert_eq!(kind_of(&new_action(k)), k, "{}", KINDS[k]);
        }
        for e in hs_runtime::message::EVENTS {
            assert!(EVENTS.iter().any(|(name, ..)| *name == e), "{e} is missing from the menu");
        }
        assert_eq!(EVENTS.len(), hs_runtime::message::EVENTS.len());
    }

    #[test]
    fn a_rule_is_said_in_a_few_words() {
        let rule = |event: &str, key: &str, kinds: &[usize]| Rule {
            event: event.into(),
            key: key.into(),
            every: 2.5,
            actions: kinds.iter().map(|k| new_action(*k)).collect(),
            ..Rule::default()
        };
        assert_eq!(super::in_words(&rule("mouseUp", "", &[0, 5])), "clicked: go to card, wait");
        assert_eq!(super::in_words(&rule("keyDown", "Space", &[7])), "Space pressed: Run SQL");
        assert_eq!(super::in_words(&rule("timer", "", &[])), "every 2.5 s: nothing yet");
        assert_eq!(super::in_words(&rule("Ball kicked", "", &[2])), "\u{201c}Ball kicked\u{201d}: show or hide");
    }

    /// A row wider than the inspector widens it a little on every frame, until it hides the card.
    #[test]
    fn rules_fit_in_the_inspector() {
        const WIDTH: f32 = 300.0;
        let ctx = egui::Context::default();
        let mut app = crate::EditorApp::new(&ctx, hs_engine::Session::untitled());
        for (event, key, every) in [("mouseUp", "", 0.0), ("keyDown", "Space", 0.0), ("timer", "", 2.0), ("Ball kicked", "", 0.0), ("", "", 0.0)] {
            for kind in 0..KINDS.len() {
                let actions = vec![new_action(0), new_action(kind)];
                let english = "When I hear \"Ball kicked\", go to the next card, and then a good deal more than fits on a line".into();
                let rules = vec![Rule { event: event.into(), key: key.into(), every, english, actions, ..Rule::default() }];
                let mut typed = crate::logic_panel::Typed { rules, ..crate::logic_panel::Typed::default() };
                let mut used = 0.0;
                let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                    ui.scope(|ui| {
                        ui.set_max_width(WIDTH);
                        app.rules_editor(ui, json!("card"), &mut typed, |_, _| {});
                        used = ui.min_rect().width();
                    });
                });
                out.textures_delta.clear();
                assert!(used <= WIDTH + 0.5, "{event:?} with {}: {used} wide", KINDS[kind]);
            }
        }
    }
}
