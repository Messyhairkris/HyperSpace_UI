//! Using a stack before a person does: every card is opened in a copy, what can be pressed is pressed, fields are
//! typed in and some time goes by. What fails is said with the card, what was done, and what the globals in the
//! line held. `stack.check` reads the logic; this runs it, which finds what only shows when it runs.
//!
//! The copy has the stack's own database and nothing else of the world: no file, no address and no sound is reached,
//! and what fails only for that is left out. It begins with the first card and goes where pressing leads, so that a
//! card is met as a person meets it; cards nothing led to are opened at the end.

use std::collections::BTreeSet;
use std::time::Duration;

use hs_doc::{CardId, Role, Value, Widget, WidgetId, WidgetKind};
use hs_format::StackFile;
use hs_runtime::{Permissions, same_message};
use serde_json::{Value as Json, json};

use crate::{Output, Session};

/// So many things are pressed on one card, and so many failures are told.
const PRESSED: usize = 30;
/// So many while not all of its fields are filled in: the rest of the time is for going on from there.
const EARLY: usize = 12;
const TOLD: usize = 8;
/// Questions answered one after the other, at most: a script may ask until it likes the answer.
const ANSWERS: usize = 8;

/// Something that failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub card: String,
    /// What was done: `"Next day" is pressed`.
    pub when: String,
    pub why: String,
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "on the card \"{}\", when {}: {}", self.card, self.when, self.why)
    }
}

/// How it went.
#[derive(Clone, Debug, Default)]
pub struct Went {
    pub cards: usize,
    pub pressed: usize,
    pub faults: Vec<Fault>,
    /// There was no time for all of it.
    pub cut_short: bool,
}

struct Tryout {
    s: Session,
    seen: BTreeSet<CardId>,
    went: Went,
    until: web_time::Instant,
}

/// Uses `file` for at most `most`; `s` lends its way to open a database.
pub fn try_out(s: &Session, file: StackFile, most: Duration) -> Went {
    let mut copy = Session::new(file);
    if let Some(make) = s.host_factory() {
        copy.set_host_factory(make);
    }
    copy.set_permissions(Permissions { database: true, ..Permissions::NONE });
    let until = web_time::Instant::now() + most;
    copy.until = Some(until);
    let mut t = Tryout { s: copy, seen: BTreeSet::new(), went: Went::default(), until };
    t.doing("mode.set", &json!({"mode": "browse"}), "the app starts");
    t.explore(0);
    let cards: Vec<CardId> = t.s.stack().cards.iter().map(|c| c.id).collect();
    for card in cards {
        if !t.seen.contains(&card) && t.has_time() {
            t.doing("card.go", &json!({"to": card.0}), "it is opened");
            t.explore(0);
        }
    }
    t.went.cards = t.seen.len();
    t.went
}

impl Tryout {
    fn has_time(&mut self) -> bool {
        let there_is = web_time::Instant::now() < self.until && self.went.faults.len() < TOLD;
        self.went.cut_short |= !there_is;
        there_is
    }

    /// Runs a command as the person using the app would, answers what is asked, and notes what failed.
    fn doing(&mut self, cmd: &str, p: &Json, when: &str) {
        self.once(cmd, p, when);
        // The first choice, or what stands in the box already, or a number: most of what is reckoned with is one.
        for _ in 0..ANSWERS {
            let Some(q) = crate::question(&self.s) else { break };
            let text = q.choices.first().unwrap_or(&q.given).clone();
            let when = format!("{when} and \"{}\" is answered", q.text);
            self.once("browse.reply", &json!({"text": if text.is_empty() { "12".to_string() } else { text }}), &when);
        }
    }

    fn once(&mut self, cmd: &str, p: &Json, when: &str) {
        let card = self.s.stack().card(self.s.current).map(|c| c.name.clone()).unwrap_or_default();
        self.s.failed_line = None;
        let done = self.s.execute(cmd, p);
        let said = std::mem::take(&mut self.s.output);
        let failed = said.into_iter().filter_map(|o| match o {
            Output::Failed(why) => Some(why),
            _ => None,
        });
        let later = |of: &Json| of["errors"].as_array().into_iter().flatten().filter_map(|e| e.as_str().map(str::to_string)).collect::<Vec<_>>();
        let after = done.as_ref().map(later).unwrap_or_default();
        for why in done.err().map(|e| e.reason()).into_iter().chain(failed).chain(after) {
            // What needs the world outside cannot work here.
            let outside = ["is not allowed", "not available on this platform", "web address", crate::script::STOPPED].iter().any(|w| why.contains(w));
            if outside || self.went.faults.iter().any(|f| f.why.starts_with(&why)) {
                continue;
            }
            let line = self.s.failed_line.take();
            let written = line.as_ref().map(|l| format!(", in `{l}`")).unwrap_or_default();
            let why = format!("{why}{written}{}", self.held(line.as_deref().unwrap_or(&why)));
            self.went.faults.push(Fault { card: card.clone(), when: when.to_string(), why });
        }
    }

    /// What the globals held that the failed line speaks of.
    fn held(&self, why: &str) -> String {
        let words: BTreeSet<String> = why.split(|c: char| !(c.is_alphanumeric() || c == '_')).map(str::to_ascii_lowercase).collect();
        let one = |(name, v): (&String, &Value)| {
            let text = v.as_text();
            let short: String = text.chars().take(40).collect();
            format!("{name} was {}", if text.is_empty() { "empty".to_string() } else { format!("\"{short}\"") })
        };
        let held: Vec<String> = self.s.globals.iter().filter(|(name, _)| words.contains(&name.to_ascii_lowercase())).take(5).map(one).collect();
        if held.is_empty() { String::new() } else { format!(" ({})", held.join(", ")) }
    }

    /// Lets time go by.
    fn wait(&mut self, frames: usize, when: &str) {
        for _ in 0..frames {
            self.doing("browse.tick", &json!({"dt": 0.05}), when);
            self.doing("browse.clock", &json!({"dt": 0.05}), when);
        }
    }

    /// The card shown: waits, types, and presses what there is, going on wherever that leads.
    fn explore(&mut self, deep: usize) {
        let card = self.s.current;
        if !self.seen.insert(card) {
            return;
        }
        self.wait(12, "it is open for a while");
        // What the app itself puts in a field is met by whoever presses before anything is filled in, or fills in only
        // what is empty. Typed over, it would never be seen.
        let (all, empty) = (self.things_to_set(false).len(), self.things_to_set(true).len());
        let first = (all > 0).then_some((false, " before anything is filled in"));
        let second = (1..all).contains(&empty).then_some((true, " after only the empty fields are filled in"));
        if first.is_some() {
            // Each begins with the card as it opens.
            let (stack, globals) = (self.s.file.stack.clone(), self.s.globals.clone());
            for (fill, when) in first.into_iter().chain(second) {
                if fill {
                    self.fill_in(card, true);
                }
                if !self.press_all(card, None, when) {
                    return;
                }
                self.s.file.stack.clone_from(&stack);
                self.s.globals.clone_from(&globals);
            }
        }
        self.fill_in(card, false);
        self.press_all(card, Some(deep), "");
    }

    /// Puts something into every control on `card`, or passes by the fields that hold something already.
    fn fill_in(&mut self, card: CardId, only_empty: bool) {
        for (id, value, when) in self.things_to_set(only_empty) {
            if !self.has_time() || self.s.current != card {
                break;
            }
            self.doing("browse.set", &json!({"id": id.0, "value": value}), &when);
        }
    }

    /// Presses everything on `card` that can be pressed. With `deep`, so many cards in, it looks at the cards that
    /// leads to as well. `false` when there is no time for more.
    fn press_all(&mut self, card: CardId, deep: Option<usize>, early: &str) -> bool {
        let mut done = BTreeSet::new();
        while done.len() < if deep.is_some() { PRESSED } else { EARLY } {
            let Some((id, name)) = self.next_to_press(&done) else {
                // All that is in the window in front has been pressed: on with what is behind it.
                let Some(front) = self.s.stack().open_windows(self.s.current).last().map(|(_, w)| w.name.clone()) else { break };
                self.doing("window.close", &json!({}), &format!("\"{front}\" is closed"));
                if !self.has_time() {
                    return false;
                }
                continue;
            };
            if !self.has_time() {
                return false;
            }
            done.insert(id);
            self.went.pressed += 1;
            let when = format!("\"{name}\" is pressed{early}");
            for message in ["mouseDown", "mouseUp"] {
                self.doing("message.send", &json!({"target": id.0, "message": message}), &when);
            }
            self.wait(3, &when);
            if self.s.current != card {
                if let Some(deep) = deep.filter(|d| *d < 12) {
                    self.explore(deep + 1);
                }
                self.doing("card.go", &json!({"to": card.0}), "it is opened again");
            }
        }
        self.press_shortcuts(card, early)
    }

    /// Those that rules here name, as if they were pressed in another program.
    fn press_shortcuts(&mut self, card: CardId, early: &str) -> bool {
        for k in crate::shortcuts::here(&self.s) {
            if !self.has_time() {
                return false;
            }
            self.went.pressed += 1;
            let when = format!("{k} is pressed{early}");
            self.doing("browse.shortcut", &json!({"shortcut": k.to_string()}), &when);
            self.wait(3, &when);
            if self.s.current != card {
                self.doing("card.go", &json!({"to": card.0}), "it is opened again");
            }
        }
        true
    }

    /// Everything on the card that can be seen and used now, with what is in it: while a window is open, what is in
    /// the one in front.
    fn shown(&self) -> Vec<Widget> {
        fn walk(widgets: &[Widget], out: &mut Vec<Widget>) {
            for w in widgets.iter().filter(|w| w.shows() && *w.prop("enabled") != Value::Bool(false)) {
                out.push(w.clone());
                walk(&w.children, out);
            }
        }
        let mut out = Vec::new();
        let stack = self.s.stack();
        if let Some((_, w)) = stack.open_windows(self.s.current).last() {
            walk(std::slice::from_ref(*w), &mut out);
        } else if let Some(c) = stack.card(self.s.current) {
            walk(&c.widgets, &mut out);
            walk(stack.background(c.background).map_or(&[], |b| &b.widgets), &mut out);
        }
        out
    }

    /// The controls that hold something, and what somebody could put in: a number where words are typed, since most
    /// of what is reckoned with is one.
    fn things_to_set(&self, only_empty: bool) -> Vec<(WidgetId, Json, String)> {
        let one = |w: Widget| {
            let (value, how) = match (w.kind, w.role) {
                (WidgetKind::Field, _) | (_, Some(Role::TextInput)) if only_empty && !w.prop("text").as_text().is_empty() => return None,
                (WidgetKind::Field, _) | (_, Some(Role::TextInput)) => (json!("12"), "12 is typed in"),
                (WidgetKind::Slider, _) | (_, Some(Role::Slider)) => (json!(w.prop("max").as_number().unwrap_or(1.0)), "everything is given by"),
                (WidgetKind::Checkbox, _) | (_, Some(Role::Checkbox | Role::Toggle)) => (json!(true), "a tick is put in"),
                (WidgetKind::Dropdown, _) | (_, Some(Role::List)) => (json!(0), "the first is chosen in"),
                _ => return None,
            };
            Some((w.id, value, format!("{how} \"{}\"", w.name)))
        };
        self.shown().into_iter().filter_map(one).collect()
    }

    /// The next thing that does something when it is pressed.
    fn next_to_press(&self, done: &BTreeSet<WidgetId>) -> Option<(WidgetId, String)> {
        let listens = |w: &Widget| {
            let says =
                |m: &str| crate::script::has_handler(&w.logic.script, m) || w.logic.rules.iter().any(|r| !r.proposed && same_message(&r.event, m));
            w.kind == WidgetKind::Button || matches!(w.role, Some(Role::Button | Role::Link)) || says("mouseUp") || says("mouseDown")
        };
        self.shown().into_iter().find(|w| !done.contains(&w.id) && listens(w)).map(|w| (w.id, w.name))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use super::{Went, try_out};
    use crate::Session;

    fn went(s: &Session) -> Went {
        try_out(s, s.file.clone(), Duration::from_secs(20))
    }

    #[test]
    fn what_only_fails_when_it_is_used_is_found() {
        let mut s = Session::untitled();
        let run = |s: &mut Session, cmd: &str, p| s.execute(cmd, &p).unwrap();
        run(&mut s, "card.rename", json!({"name": "Start"}));
        run(
            &mut s,
            "logic.set",
            json!({"target": "stack", "script": "on startUp\n  global day, names\n  put 1 into day\n  put \"Ann,Bo\" into names\nend startUp"}),
        );
        let next = run(&mut s, "widget.prebuilt", json!({"kind": "button", "name": "Next day", "words": "Next day"}))["id"].clone();
        run(
            &mut s,
            "logic.set",
            json!({"target": next, "script": "on mouseUp\n  global day\n  add 1 to day\n  go to card \"Evening\"\nend mouseUp"}),
        );
        run(&mut s, "card.new", json!({}));
        run(&mut s, "card.rename", json!({"name": "Evening"}));
        run(&mut s, "widget.add", json!({"kind": "text", "name": "Sum"}));
        let fine = went(&s);
        assert!(fine.faults.is_empty() && fine.cards == 2 && fine.pressed == 1 && !fine.cut_short, "{fine:?}");

        run(
            &mut s,
            "logic.set",
            json!({"target": "card", "script": "on openCard\n  global day, names\n  put item day of names * 2 into text \"Sum\"\nend openCard"}),
        );
        assert_eq!(run(&mut s, "stack.check", json!({}))["problems"], json!([]), "reading it finds nothing");
        let bad = went(&s);
        assert_eq!(bad.faults.len(), 1, "{bad:?}");
        let said = bad.faults[0].to_string();
        assert!(said.starts_with("on the card \"Start\", when \"Next day\" is pressed:") && said.contains("not a number: \"Bo\""), "{said}");
        assert!(said.ends_with("in `put item day of names * 2 into text \"Sum\"` (day was \"2\", names was \"Ann,Bo\")"), "{said}");
        assert!(s.globals.is_empty() && s.output.is_empty(), "the stack itself is not touched");
        let told = run(&mut s, "stack.try", json!({}));
        assert_eq!((&told["cards"], told["failed"].as_array().unwrap().len()), (&json!(2), 1));
    }

    /// An agent let a counter say "Only you" for 1, and the button beside it could not add to that. With 12 typed in
    /// first nothing is wrong.
    #[test]
    fn things_are_pressed_before_the_fields_are_filled_in_too() {
        let mut s = Session::untitled();
        let run = |s: &mut Session, cmd: &str, p| s.execute(cmd, &p).unwrap();
        run(&mut s, "widget.add", json!({"kind": "field", "name": "People", "text": "Only you"}));
        let more = run(&mut s, "widget.prebuilt", json!({"kind": "button", "name": "More", "words": "More"}))["id"].clone();
        let script = "on mouseUp\n  put field \"People\" + 1 into field \"People\"\nend mouseUp";
        run(&mut s, "logic.set", json!({"target": more, "script": script}));
        let found = went(&s);
        assert_eq!((found.faults.len(), found.pressed), (1, 2), "{found:?}");
        let said = found.faults[0].to_string();
        assert!(said.contains("when \"More\" is pressed before anything is filled in: ") && said.contains("not a number: \"Only you\""), "{said}");

        // It says so only once another field has something in it.
        let people = s.stack().cards[0].widgets[0].id.0;
        run(&mut s, "widget.set", json!({"id": people, "text": "1"}));
        run(&mut s, "widget.add", json!({"kind": "field", "name": "Bill"}));
        let change = "on change\n  if field \"People\" = 1 then put \"Only you\" into field \"People\"\nend change";
        run(&mut s, "logic.set", json!({"target": "card", "script": change}));
        let found = went(&s);
        assert_eq!(found.faults.len(), 1, "{found:?}");
        assert!(found.faults[0].when.contains("after only the empty fields are filled in"), "{found:?}");
    }

    #[test]
    fn what_cannot_work_in_a_copy_is_no_fault() {
        let mut s = Session::untitled();
        let script =
            "on openCard\n  play \"Horn\"\n  get url \"https://example.com\"\nend openCard\non tick dt\n  repeat 3\n    beep\n  end repeat\nend tick";
        s.execute("logic.set", &json!({"target": "card", "script": script})).unwrap();
        assert_eq!(went(&s).faults, vec![]);
        // One that goes round and round ends too.
        s.execute("logic.set", &json!({"target": "card", "script": "on tick dt\n  repeat while true\n    put 1 into x\n  end repeat\nend tick"}))
            .unwrap();
        assert!(try_out(&s, s.file.clone(), Duration::from_millis(200)).faults.len() <= 1);
    }
}
