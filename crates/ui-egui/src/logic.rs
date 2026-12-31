//! The Logic Card's visual rules in the inspector: "When <event>" and a list of action blocks,
//! each with what it needs ([`crate::needs`]). *Do something* finds the next one ([`crate::finder`]),
//! and *Write it instead* shows the same rule in the script language. Every change commits through
//! `logic.set`, so it is one undo step and the same rules an agent writes over MCP.

use egui::{Color32, Id, RichText, TextEdit, Ui};
use hs_doc::{Action, Rule, WidgetId};
#[cfg(test)]
use hs_doc::{CardRef, ObjectRef};
use hs_engine::Session;
use hs_engine::cmd::tries::Step;
use hs_engine::written::{On, read, write};
use hs_runtime::shortcut::Shortcut;
use serde_json::{Value, json};

use crate::app::EditorApp;
use crate::finder::{Finder, Found, Slot};
use crate::logic_panel::Typed;
use crate::needs::{Around, aside, beside, condition, dropdown, fields, message};
use crate::tries::{self, Glow};

/// An event a rule can be for.
struct Event {
    /// Its name in a script.
    name: &'static str,
    /// What it means, and the same in the little room beside "When".
    what: &'static str,
    short: &'static str,
    /// Whether it reaches an object; the others only go to the card, its background and the stack.
    reaches: bool,
}

const fn on(name: &'static str, what: &'static str, short: &'static str, reaches: bool) -> Event {
    Event { name, what, short, reaches }
}

const EVENTS: [Event; 17] = [
    on("mouseUp", "clicked", "clicked", true),
    on("mouseDown", "pressed with the mouse", "mouse down", true),
    on("change", "its value changes", "it changes", true),
    on("keyDown", "a key is pressed", "key pressed", true),
    on("keyUp", "a key is let go", "key let go", true),
    on("shortcut", "a shortcut is pressed, in any program", "shortcut", true),
    on("timer", "every so many seconds", "time passes", true),
    on("openCard", "the card opens", "card opens", false),
    on("closeCard", "the card closes", "card closes", false),
    on("openWindow", "the window opens", "it opens", true),
    on("closeWindow", "the window closes", "it closes", true),
    on("startUp", "the program starts", "it starts", false),
    on("dataChanged", "a data source brought new rows", "new data", false),
    on("programSaid", "a program says something", "program says", false),
    on("programDone", "a program is done", "program done", false),
    on("error", "something fails", "it fails", true),
    on("tick", "60 times a second", "all the time", true),
];

/// The event of `rule`, unless it is a message of the stack's own.
fn event_of(name: &str) -> Option<&'static Event> {
    EVENTS.iter().find(|e| hs_runtime::same_message(e.name, name))
}

/// What the event `name` means, in words: `clicked`, `the card opens`.
pub(crate) fn event_words(name: &str) -> String {
    event_of(name).map_or_else(|| format!("\u{201c}{name}\u{201d}"), |e| e.what.to_string())
}

/// The kinds of action, in the words *Do something* has for them.
const KINDS: [&str; 21] = [
    "Go to card",
    "Change",
    "Show or hide",
    "Show message",
    "Send message",
    "Wait",
    "Play sound",
    "Ask the database",
    "Fetch data",
    "Ask the web",
    "Copy file",
    "Unpack archive",
    "Script",
    "Ask",
    "Open window",
    "Close window",
    "Start program",
    "Tell program",
    "Stop program",
    "Wait until",
    "Call",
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
        Action::Ask { .. } => 13,
        Action::OpenWindow { .. } => 14,
        Action::CloseWindow { .. } => 15,
        Action::StartProgram { .. } => 16,
        Action::TellProgram { .. } => 17,
        Action::StopProgram { .. } => 18,
        Action::WaitUntil { .. } => 19,
        Action::Call { .. } => 20,
    }
}

#[cfg(test)]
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
        13 => Action::Ask { question: String::new(), given: String::new(), into: None },
        14 => Action::OpenWindow { window: ObjectRef::Named { name: String::new() }, toggle: false },
        15 => Action::CloseWindow { window: None },
        16 => Action::StartProgram { program: String::new(), wait: false },
        17 => Action::TellProgram { program: String::new(), text: String::new() },
        18 => Action::StopProgram { program: String::new() },
        19 => Action::WaitUntil { condition: String::new() },
        20 => Action::Call { call: String::new(), give: Vec::new() },
        _ => Action::Script { code: String::new() },
    }
}

/// A rule in a few words, for the title of its section: `clicked: go to card, wait`.
pub(crate) fn in_words(rule: &Rule) -> String {
    let when = if hs_runtime::is_key_message(&rule.event) && !rule.key.is_empty() {
        format!("{} {}", rule.key, if rule.event.eq_ignore_ascii_case("keyUp") { "let go" } else { "pressed" })
    } else if rule.event.eq_ignore_ascii_case("timer") {
        format!("every {} s", rule.every)
    } else if hs_runtime::same_message(&rule.event, "shortcut") && !rule.key.is_empty() {
        format!("{} pressed in any program", rule.key)
    } else if hs_runtime::is_program_message(&rule.event) && !rule.key.is_empty() {
        format!("{} {}", rule.key, if hs_runtime::same_message(&rule.event, "programDone") { "is done" } else { "says something" })
    } else {
        event_of(&rule.event).map_or_else(|| format!("\u{201c}{}\u{201d}", rule.event), |e| e.what.to_string())
    };
    let does: Vec<String> = rule.actions.iter().map(|a| KINDS[kind_of(a)].to_lowercase()).collect();
    format!("{when}: {}", if does.is_empty() { "nothing yet".into() } else { does.join(", ") })
}

/// The rule for the first thing an object, a card or the stack is made to do.
fn first_event(target: &Value, window: bool) -> &'static str {
    match target.as_str() {
        None if window => "openWindow",
        None => "mouseUp",
        Some("stack") => "startUp",
        // A card is not clicked as often as it opens.
        Some(_) => "openCard",
    }
}

/// What a rule is for: the event, and the key, the seconds or the message's name it needs. `true`
/// when a change should be committed.
fn event(ui: &mut Ui, name_id: Id, i: usize, rule: &mut Rule, (on_object, window): (bool, bool)) -> bool {
    // Still the stack's own message while its name is being typed, even if it passes through one
    // of the events' names on the way ("tick", "ticket sold").
    let own = !hs_runtime::is_event(&rule.event) || ui.memory(|m| m.has_focus(name_id));
    let mut changed = false;
    let shown = event_of(&rule.event).filter(|_| !own).map_or("a message", |e| e.short);
    dropdown(ui, ("event", i), shown).show_ui(ui, |ui| {
        for Event { name: e, what, reaches, .. } in EVENTS {
            let chosen = !own && hs_runtime::same_message(&rule.event, e);
            let of_window = matches!(e, "openWindow" | "closeWindow");
            if ((reaches && window >= of_window) || chosen || (!on_object && !of_window))
                && ui.selectable_label(chosen, what).on_hover_text(format!("on {e}, in a script")).clicked()
            {
                rule.event = e.to_string();
                rule.key = match e {
                    "shortcut" => FIRST_SHORTCUT.into(),
                    _ if hs_runtime::is_key_message(e) => "Space".into(),
                    _ => String::new(),
                };
                rule.every = if e == "timer" { 1.0 } else { 0.0 };
                changed = true;
            }
        }
        if ui.selectable_label(own, "a message arrives").on_hover_text("One that something in this stack sends").clicked() && !own {
            (rule.event, rule.key, rule.every) = (String::new(), String::new(), 0.0);
            changed = true;
        }
    });
    changed
}

/// The second line of a rule: the key, the seconds or the message's name.
fn event_detail(ui: &mut Ui, name_id: Id, i: usize, rule: &mut Rule, (s, while_shown): (&Session, &str), warn: Color32) -> bool {
    let mut changed = false;
    let stack = s.stack();
    if !hs_runtime::is_event(&rule.event) || ui.memory(|m| m.has_focus(name_id)) {
        changed = message(ui, name_id, &mut rule.event, s, &mut false);
    } else if hs_runtime::is_key_message(&rule.event) {
        if hs_engine::cmd::screen::has_no_key_for(stack, &rule.event) {
            let on = stack.screen.as_ref().map_or("This screen", |s| s.name.as_str());
            ui.label(RichText::new(format!("{on} has no keyboard to press it on.")).color(warn));
        }
        ui.horizontal(|ui| {
            ui.label("key");
            let shown = if rule.key.is_empty() { "any key" } else { rule.key.as_str() };
            dropdown(ui, ("key", i), shown).show_ui(ui, |ui| {
                changed |= ui.selectable_value(&mut rule.key, String::new(), "any key").changed();
                for k in hs_runtime::message::KEYS {
                    changed |= ui.selectable_value(&mut rule.key, k.to_string(), k).changed();
                }
            });
        });
    } else if hs_runtime::same_message(&rule.event, "shortcut") {
        changed = shortcut(ui, i, &mut rule.key, (s, while_shown), warn);
    } else if rule.event.eq_ignore_ascii_case("timer") {
        ui.horizontal(|ui| {
            ui.label("every");
            let r = ui.add(egui::DragValue::new(&mut rule.every).range(0.1..=86_400.0).speed(0.1).max_decimals(2).suffix(" s"));
            changed = (r.changed() && !r.dragged()) || r.drag_stopped();
        });
    } else if hs_runtime::is_program_message(&rule.event) {
        ui.horizontal(|ui| {
            ui.label("program");
            let shown = if rule.key.is_empty() { "any" } else { rule.key.as_str() };
            dropdown(ui, ("program", i), shown).show_ui(ui, |ui| {
                changed |= ui.selectable_value(&mut rule.key, String::new(), "any").changed();
                for c in &stack.connections {
                    changed |= ui.selectable_value(&mut rule.key, c.name.clone(), &c.name).changed();
                }
            });
        });
        ui.label(RichText::new("In the actions, = the result is what it said.").small().weak());
    } else if rule.event.eq_ignore_ascii_case("error") {
        let words = "of this object, or of anything on it. In the actions, = the errorMessage is what went wrong and = the errorPlace where.";
        ui.label(RichText::new(words).small().weak());
    }
    changed
}

/// What a rule for a shortcut has at first.
const FIRST_SHORTCUT: &str = "Ctrl+Alt+H";

/// The shortcut a rule waits for: which keys are held, and the one that is pressed. What there is to know about it stands
/// below: who else uses it, that it is not heard, or that this stack hears none.
fn shortcut(ui: &mut Ui, i: usize, key: &mut String, (s, while_shown): (&Session, &str), warn: Color32) -> bool {
    let mut now = Shortcut::parse(key).or_else(|_| Shortcut::parse(FIRST_SHORTCUT)).unwrap_or(Shortcut::NONE);
    let before = now;
    ui.horizontal_wrapped(|ui| {
        for (held, name) in [(&mut now.ctrl, "Ctrl"), (&mut now.alt, "Alt"), (&mut now.shift, "Shift"), (&mut now.win, "Win")] {
            ui.toggle_value(held, name);
        }
        dropdown(ui, ("shortcut", i), now.key).show_ui(ui, |ui| {
            for (name, _) in hs_runtime::shortcut::KEYS {
                ui.selectable_value(&mut now.key, name, name);
            }
        });
    });
    let small = |ui: &mut Ui, words: String, color: Option<Color32>| {
        let words = RichText::new(words).small();
        ui.label(if let Some(c) = color { words.color(c) } else { words.weak() });
    };
    // One that somebody types is not taken over: the keys that are held stay as they were.
    let typed = Shortcut::parse(&now.to_string()).err();
    if let Some(why) = &typed {
        ui.data_mut(|d| d.insert_temp(Id::unique("shortcut-why").with(i), why.clone()));
    } else if now != before {
        ui.data_mut(|d| d.remove::<String>(Id::unique("shortcut-why").with(i)));
    }
    if let Some(why) = ui.data(|d| d.get_temp::<String>(Id::unique("shortcut-why").with(i))) {
        small(ui, why, Some(warn));
    }
    if !s.stack().works_with_computer {
        small(ui, "This stack plays inside HyperSpace, and hears no shortcuts. In File \u{203a} Connections it can be made one that does.".into(), Some(warn));
    } else if let Some(why) = s.shortcuts.trouble(before) {
        small(ui, format!("It is not heard: {why}."), Some(warn));
    } else if before.is_everyday() {
        small(ui, format!("Most programs use {before}: while this app is open it does nothing in them."), Some(warn));
    } else {
        small(ui, format!("It works whatever program is in front, {while_shown}."), None);
    }
    let changed = typed.is_none() && (now != before || *key != now.to_string());
    if changed {
        *key = now.to_string();
    }
    changed
}

/// What was asked for in this frame, done when all the rules are drawn.
#[derive(Default)]
struct Asked {
    commit: bool,
    remove_rule: Option<usize>,
    /// What `logic.try` runs.
    attempt: Option<Value>,
    /// Look for something to do, for this place.
    find: Option<Slot>,
    /// Write this rule instead, or show it as blocks again.
    written: Option<(usize, bool)>,
    /// Where the ▶ buttons are, for the tests to press.
    #[cfg(test)]
    buttons: Vec<(String, egui::Rect)>,
}

/// What the rules of one object are drawn with.
struct Rules<'a> {
    around: Around<'a>,
    on: On<'a>,
    target: &'a Value,
    key: &'a str,
    palette: &'a crate::theme::Palette,
    glow: Glow,
}

impl Rules<'_> {
    fn attempt(&self, ui: &mut Ui, what: &str, name: String, params: Value, asked: &mut Asked) {
        let r = tries::button(ui, what);
        #[cfg(test)]
        asked.buttons.push((name, r.rect));
        #[cfg(not(test))]
        let _ = name;
        if r.clicked() {
            asked.attempt = Some(params);
        }
    }

    /// The first lines of a rule: whether it is on, what it waits for, and what goes for all of it.
    fn head(&self, ui: &mut Ui, i: usize, rule: &mut Rule, asked: &mut Asked) {
        let name_id = ui.scope_id().with(("event-name", i));
        ui.horizontal(|ui| {
            if ui.checkbox(&mut rule.enabled, "").on_hover_text("Enabled").changed() {
                // Switching on an agent's proposal is approving it.
                rule.proposed &= !rule.enabled;
                asked.commit = true;
            }
            ui.label("When");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("×").on_hover_text("Delete this rule").clicked() {
                    asked.remove_rule = Some(i);
                }
                self.attempt(ui, "this rule", format!("rule {}", i + 1), json!({"target": self.target, "rule": i}), asked);
                asked.commit |= event(ui, name_id, i, rule, (self.target.is_number(), self.around.on_window()));
            });
        });
        let while_shown = match self.target.as_str() {
            Some("stack") => "on every card",
            Some("background") => "on every card with this background",
            _ => "while this card is shown",
        };
        asked.commit |= event_detail(ui, name_id, i, rule, (self.around.session, while_shown), self.palette.action);
        if rule.proposed {
            // An agent wrote this: it does nothing until the person has read it.
            ui.horizontal_wrapped(|ui| {
                let say = "Proposed by an agent. Read the actions below; it stays off until you approve it.";
                ui.label(RichText::new(say).color(self.palette.accent));
                if ui.button("Approve").clicked() {
                    rule.proposed = false;
                    rule.enabled = true;
                    asked.commit = true;
                }
                if ui.button("Reject").on_hover_text("Delete this proposal").clicked() {
                    asked.remove_rule = Some(i);
                }
            });
        }
        tries::lit(ui, self.glow.of(&Step::NotNow { rule: i }), |ui| {
            asked.commit |= condition(ui, "only if", &mut rule.condition, "always", &self.around, &mut false);
        });
        if !rule.english.is_empty() {
            let muted = self.palette.text_muted;
            ui.label(RichText::new(format!("\u{201c}{}\u{201d}", rule.english)).italics().color(muted));
            if rule.actions.is_empty() {
                let say = "Waiting for an agent to turn this into actions: connect one with `stack-cli mcp` and ask it to fill in the pending rules. Or add actions yourself.";
                aside(ui, say, muted);
            }
        }
    }

    /// The actions of a rule as blocks, each with what it needs; and the search, when it looks for another
    /// for one of them.
    fn blocks(&self, ui: &mut Ui, i: usize, rule: &mut Rule, finder: &mut Option<Finder>, keys: Option<usize>, asked: &mut Asked) {
        let (mut remove, mut up, mut other) = (None, None, None);
        let many = rule.actions.len() > 1;
        for (j, action) in rule.actions.iter_mut().enumerate() {
            ui.separator();
            tries::lit(ui, self.glow.of(&Step::Action { rule: i, action: j }), |ui| {
                ui.horizontal(|ui| {
                    if ui.button(KINDS[kind_of(action)]).on_hover_text("Do something else instead").clicked() {
                        asked.find = Some(Slot { target: self.key.into(), rule: i, instead_of: Some(j) });
                    }
                    let params = json!({"target": self.target, "rule": i, "action": j});
                    self.attempt(ui, "this action alone", format!("rule {}, action {}", i + 1, j + 1), params, asked);
                    if many && j > 0 && ui.small_button("Up").on_hover_text("Run earlier").clicked() {
                        up = Some(j);
                    }
                    if ui.small_button("×").on_hover_text("Remove this action").clicked() {
                        remove = Some(j);
                    }
                });
                if let Some(picked) = self.search(ui, i, Some(j), finder) {
                    other = Some((j, picked));
                }
                asked.commit |= fields(ui, (i, j), action, &self.around, &mut (keys == Some(j)));
            });
        }
        asked.commit |= up.is_some() || remove.is_some();
        if let Some(j) = up {
            rule.actions.swap(j - 1, j);
        }
        if let Some((j, action)) = other {
            rule.actions[j] = action;
            asked.commit = true;
        }
        if let Some(j) = remove {
            rule.actions.remove(j);
        }
    }

    /// The search, when it is open for this place; what was picked.
    fn search(&self, ui: &mut Ui, rule: usize, instead_of: Option<usize>, finder: &mut Option<Finder>) -> Option<Action> {
        let here = Slot { target: self.key.into(), rule, instead_of };
        let open = finder.as_mut().filter(|f| f.slot == here)?;
        match open.show(ui, self.palette) {
            Found::Nothing => None,
            Found::Close => {
                *finder = None;
                None
            }
            Found::Pick(action) => {
                // Its first field takes the keys.
                open.picked = true;
                Some(action)
            }
        }
    }

    /// A rule's actions in the script language, to be read and changed there.
    fn written(&self, ui: &mut Ui, i: usize, rule: &mut Rule, typed: &mut Written, asked: &mut Asked) {
        let lit = (0..rule.actions.len()).map(|j| self.glow.of(&Step::Action { rule: i, action: j })).find(|c| *c != Color32::TRANSPARENT);
        tries::lit(ui, lit.unwrap_or(Color32::TRANSPARENT), |ui| {
            let rows = typed.code.lines().count().max(2);
            let hint = "go to the next card\nwait 2 seconds";
            let edit = TextEdit::multiline(&mut typed.code).code_editor().desired_rows(rows).desired_width(f32::INFINITY).hint_text(hint);
            let r = ui.add(edit);
            let mean = |code: &str| read(self.on, code, &rule.actions);
            if r.changed() {
                typed.wrong = mean(&typed.code).err().map(|e| format!("Line {}: {}", e.line, e.message));
                typed.touched = true;
            }
            if r.lost_focus()
                && std::mem::take(&mut typed.touched)
                && let Ok(actions) = mean(&typed.code)
            {
                asked.commit |= actions != rule.actions;
                rule.actions = actions;
            }
            if let Some(wrong) = &typed.wrong {
                ui.label(RichText::new(format!("{wrong}. Until this is right, the rule stays as it was.")).color(self.palette.action));
            }
        });
    }
}

/// A rule as it is written: the words in the box, whether they were changed, and what is wrong with them.
#[derive(Default)]
pub(crate) struct Written {
    code: String,
    touched: bool,
    wrong: Option<String>,
}

/// Why a rule cannot be written: the action the language has no words for.
fn no_words(actions: &[Action], n: usize) -> String {
    let what = actions.get(n).map_or("one of them", |a| KINDS[kind_of(a)]);
    format!("This stays as blocks: action {} ({what}) is not filled in yet, or the language has no words for it.", n + 1)
}

impl EditorApp {
    /// The rules of the object `target` (a widget id, or "card"), as `typed` has them, and + for one
    /// more, with whatever else can be added (`more`) beside it.
    pub(crate) fn rules_editor(&mut self, ui: &mut Ui, target: Value, typed: &mut Typed, more: impl FnOnce(&mut EditorApp, &mut Ui)) {
        let key = target.to_string();
        let sentence = sentence_box(ui, &mut typed.english);
        let mut asked = Asked::default();
        let mut finder = self.logic.finder.take();
        let keys = self.logic.keys.take_if(|(of, ..)| *of == key).map(|(_, i, j)| (i, j));
        let mut picked = None;
        let mut count = typed.rules.len();
        {
            let s = &self.session;
            let around = Around { session: s, me: target.as_u64().map(WidgetId) };
            let on = On { stack: s.stack(), card: s.current };
            let glow = self.glow(ui.ctx(), self.logic_target(&target));
            let all = Rules { around, on, target: &target, key: &key, palette: &self.palette, glow };
            for (i, rule) in typed.rules.iter_mut().enumerate() {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    all.head(ui, i, rule, &mut asked);
                    if self.logic.written.contains(&(key.clone(), i)) {
                        let anew = || write(all.on, &rule.actions).map(|code| Written { code, ..Written::default() });
                        // Somebody else changed it into what has no words: blocks again.
                        let mut w = match typed.written.remove(&i).map_or_else(anew, Ok) {
                            Ok(w) => w,
                            Err(_) => return asked.written = Some((i, false)),
                        };
                        ui.separator();
                        all.written(ui, i, rule, &mut w, &mut asked);
                        let wrong = w.wrong.is_some();
                        typed.written.insert(i, w);
                        let hint = if wrong { "What is written is not right yet. Esc gives it up" } else { "The same as blocks to pick and fill in" };
                        if ui
                            .add_enabled(!wrong, egui::Button::new("Show as blocks").small())
                            .on_hover_text(hint)
                            .on_disabled_hover_text(hint)
                            .clicked()
                        {
                            asked.written = Some((i, false));
                        }
                        return;
                    }
                    all.blocks(ui, i, rule, &mut finder, keys.filter(|k| k.0 == i).map(|k| k.1), &mut asked);
                    if let Some(action) = all.search(ui, i, None, &mut finder) {
                        picked = Some((i, action));
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("+ Do something").on_hover_text("Search everything it can do").clicked() {
                            asked.find = Some(Slot { target: key.clone(), rule: i, instead_of: None });
                        }
                        let hint = "The same, in HyperSpace's own language: to read it, or to write it faster";
                        if ui.small_button("Write it instead").on_hover_text(hint).clicked() {
                            asked.written = Some((i, true));
                        }
                    });
                });
            }
            // For a rule there is not yet: it is made when something is picked.
            if finder.as_ref().is_some_and(|f| f.slot.target == key && f.slot.rule == count) {
                let what = event_of(first_event(&target, all.around.on_window())).map_or("it happens", |e| e.what);
                aside(ui, &format!("When {what}:"), self.palette.text_muted);
            }
            if let Some(action) = all.search(ui, count, None, &mut finder) {
                picked = Some((count, action));
            }
        }
        if let Some((i, action)) = picked {
            if i == typed.rules.len() {
                let window = Around { session: &self.session, me: target.as_u64().map(WidgetId) }.on_window();
                typed.rules.push(Rule { event: first_event(&target, window).into(), ..Rule::default() });
                count += 1;
            }
            if let Some(rule) = typed.rules.get_mut(i) {
                rule.actions.push(action);
                asked.commit = true;
            }
        }
        // What was picked is there: its first field takes the keys, and the search is done.
        if let Some(f) = finder.take_if(|f| f.picked) {
            let last = typed.rules.get(f.slot.rule).map_or(0, |r| r.actions.len().saturating_sub(1));
            self.logic.keys = Some((f.slot.target.clone(), f.slot.rule, f.slot.instead_of.unwrap_or(last)));
        }
        if let Some(i) = asked.remove_rule {
            typed.rules.remove(i);
            typed.written.clear();
            self.logic.written.retain(|(of, _)| *of != key);
            finder = None;
            asked.commit = true;
        }
        ui.horizontal_wrapped(|ui| {
            let (one, hint) = if count == 0 {
                ("Do something", "Search everything it can do when it is clicked, when a card opens, or when something else happens")
            } else {
                ("Rule", "Something else for it to do, when something else happens")
            };
            if crate::sections::adds(ui, &[(one, hint)]).is_some() {
                asked.find = Some(Slot { target: key.clone(), rule: count, instead_of: None });
            }
            more(self, ui);
        });
        if let Some(slot) = asked.find {
            finder = Some(Finder::new(&self.session, slot, target.is_number(), ""));
        }
        self.logic.finder = finder;
        self.write_instead(&key, asked.written, typed);
        #[cfg(test)]
        self.lights.buttons.append(&mut asked.buttons);
        if asked.commit {
            let rules = serde_json::to_value(&typed.rules).unwrap_or(Value::Null);
            self.run("logic.set", json!({"target": target, "rules": rules}));
        }
        // After any edit above, so that what is tried is what is seen.
        if let Some(params) = asked.attempt {
            self.try_it(ui.ctx(), params);
        }
        if let Some(sentence) = sentence {
            self.add_sentence(&target, &sentence);
        }
    }

    /// Shows a rule in the language, or as blocks again.
    fn write_instead(&mut self, key: &str, wish: Option<(usize, bool)>, typed: &mut Typed) {
        let Some((i, instead)) = wish else { return };
        typed.written.remove(&i);
        if !instead {
            self.logic.written.remove(&(key.to_string(), i));
            return;
        }
        let actions = typed.rules.get(i).map(|r| r.actions.as_slice()).unwrap_or_default();
        match write(On { stack: self.session.stack(), card: self.session.current }, actions) {
            Ok(_) => {
                self.logic.written.insert((key.to_string(), i));
                self.logic.finder = None;
            }
            Err(n) => self.status = no_words(actions, n),
        }
    }

    /// Plain English: `logic.english` makes the rule offline when the sentence is in its
    /// grammar; otherwise it waits for an agent (`logic.pending`, then `logic.set`).
    fn add_sentence(&mut self, target: &Value, sentence: &str) {
        // After any edit, so the new rule is not overwritten; the inspector reloads it.
        let Some(r) = self.run("logic.english", json!({"target": target, "sentence": sentence})) else { return };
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

/// The box for a whole rule in a sentence; the sentence, once it is entered.
fn sentence_box(ui: &mut Ui, sentence: &mut String) -> Option<String> {
    beside(ui, |ui| {
        let add = ui.button("Add").clicked();
        let r = ui.add(TextEdit::singleline(sentence).hint_text("A rule in your own words\u{2026}").desired_width(ui.available_width()));
        let r = r.on_hover_text("For example: When the Next button is clicked, go to the next card");
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ((add || enter) && !sentence.trim().is_empty()).then(|| std::mem::take(sentence).trim().to_string())
    })
}

#[cfg(test)]
mod tests {
    use hs_doc::{Action, Rule};
    use serde_json::json;

    use super::{EVENTS, KINDS, kind_of, new_action};

    #[test]
    fn every_event_and_action_is_offered() {
        for k in 0..KINDS.len() {
            assert_eq!(kind_of(&new_action(k)), k, "{}", KINDS[k]);
        }
        for e in hs_runtime::message::EVENTS {
            assert!(EVENTS.iter().any(|known| known.name == e), "{e} is missing from the menu");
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
        assert_eq!(super::in_words(&rule("keyDown", "Space", &[7])), "Space pressed: ask the database");
        assert_eq!(super::in_words(&rule("timer", "", &[])), "every 2.5 s: nothing yet");
        assert_eq!(super::in_words(&rule("programDone", "Backup", &[16, 18])), "Backup is done: start program, stop program");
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

    /// Nor does the search, whatever is typed, nor a rule as it is written.
    #[test]
    fn the_search_and_what_is_written_fit_too() {
        const WIDTH: f32 = 270.0;
        let ctx = egui::Context::default();
        let mut s = hs_engine::Session::untitled();
        let long = "A name that is a good deal longer than the panel is wide, for once";
        s.execute("widget.add", &json!({"kind": "text", "name": long})).unwrap();
        let mut app = crate::EditorApp::new(&ctx, s);
        let mut typed = crate::logic_panel::Typed::default();
        let wide = |app: &mut crate::EditorApp, typed: &mut crate::logic_panel::Typed| {
            let mut used = 0.0;
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.scope(|ui| {
                    ui.set_max_width(WIDTH);
                    app.rules_editor(ui, json!("card"), typed, |_, _| {});
                    used = ui.min_rect().width();
                });
            });
            out.textures_delta.clear();
            used
        };
        for words in ["", "a", "good deal", "nothing like this"] {
            let slot = crate::finder::Slot { target: json!("card").to_string(), rule: 0, instead_of: None };
            app.logic.finder = Some(crate::finder::Finder::new(&app.session, slot, false, words));
            assert!((0..3).all(|_| wide(&mut app, &mut typed) <= WIDTH + 0.5), "{words:?}: {}", wide(&mut app, &mut typed));
        }
        app.logic.finder = None;
        typed.rules = vec![Rule { event: "openCard".into(), actions: vec![new_action(12)], ..Rule::default() }];
        typed.rules[0].actions[0] = Action::Script { code: format!("answer \"{long}, {long}\"") };
        app.logic.written.insert((json!("card").to_string(), 0));
        assert!((0..3).all(|_| wide(&mut app, &mut typed) <= WIDTH + 0.5), "{}", wide(&mut app, &mut typed));
    }
}
