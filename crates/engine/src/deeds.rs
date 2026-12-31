//! Everything a rule can do, in the words somebody would look for it by: what *Do something* searches
//! (`logic.can` for agents). First what every stack can do, then what this one can: go to its cards, show and
//! change what is on the card, play its sounds, send its messages.

use hs_doc::{Action, CardRef, ObjectRef, Owner, Stack, WidgetKind};
use hs_runtime::calls::Group;
use hs_runtime::find::{Entry, find};
use serde_json::{Value, json};

use crate::cmd::check::messages;
use crate::cmd::media::kind_of;
use crate::cmd::switch::listed;
use crate::script::own_prop;
use crate::{Result, Session};

/// Something a rule can do.
#[derive(Clone, Debug, PartialEq)]
pub struct Deed {
    /// Its name, its group, and other words for it.
    pub entry: Entry,
    /// What it does, in a sentence.
    pub says: String,
    /// The action that does it, with what it needs still to be chosen.
    pub action: Action,
}

/// The object it is about to begin with, and the action.
type Make = fn(ObjectRef) -> Action;

fn set(of: ObjectRef, property: &str, value: &str) -> Action {
    Action::SetProperty { target: of, property: property.into(), value: value.into() }
}

/// A value that builds on the one there is; for a card, which has no `me`, one that does not.
fn from_here(of: &ObjectRef, now: &str, more: &str, plain: &str) -> String {
    if *of == ObjectRef::Me { format!("= the {now} of me + {more}") } else { plain.into() }
}

/// Group, name, other words for it, what it does, and the action.
const ALWAYS: &[(&str, &str, &str, &str, Make)] = &[
    ("Cards", "Go to the next card", "forward continue turn page", "Shows the card after this one; after the last comes the first.", |_| {
        Action::GoToCard { target: CardRef::Next }
    }),
    ("Cards", "Go to the previous card", "back backwards before earlier return", "Shows the card before this one.", |_| Action::GoToCard {
        target: CardRef::Previous,
    }),
    ("Cards", "Go to the first card", "home start beginning", "Shows the first card of the stack.", |_| Action::GoToCard { target: CardRef::First }),
    ("Cards", "Go to the last card", "end finish", "Shows the last card of the stack.", |_| Action::GoToCard { target: CardRef::Last }),
    ("Cards", "Go to a card you choose", "open jump link screen page navigate", "Shows the card you pick by its name.", |_| Action::GoToCard {
        target: CardRef::Named { name: String::new() },
    }),
    (
        "Windows",
        "Open a window",
        "popup popover modal menu dropdown drawer panel sidebar show appear",
        "Shows a frame that is a window over the card.",
        |_| Action::OpenWindow { window: ObjectRef::Named { name: String::new() }, toggle: false },
    ),
    ("Windows", "Open or close a window", "toggle switch menu drawer panel sidebar", "Opens it, or closes it when it is open already.", |_| {
        Action::OpenWindow { window: ObjectRef::Named { name: String::new() }, toggle: true }
    }),
    ("Windows", "Close a window", "dismiss cancel done popup menu hide", "The one this is in, or the one in front, or one you name.", |_| {
        Action::CloseWindow { window: None }
    }),
    ("Objects", "Show an object", "appear reveal visible unhide open", "Shows something that was hidden.", |of| Action::SetVisible {
        target: of,
        visible: true,
    }),
    ("Objects", "Hide an object", "disappear vanish invisible close remove", "Hides something until it is shown again.", |of| Action::SetVisible {
        target: of,
        visible: false,
    }),
    ("Objects", "Change what an object says", "text words write label put title", "Puts other words in it, or what a formula gives.", |of| {
        set(of, "text", "")
    }),
    ("Objects", "Move an object", "position place left right sideways slide", "Puts it further left or right.", |of| {
        let to = from_here(&of, "left", "10", "100");
        set(of, "left", &to)
    }),
    ("Objects", "Move an object up or down", "position place top climb fall jump", "Puts it higher or lower.", |of| {
        let to = from_here(&of, "top", "10", "100");
        set(of, "top", &to)
    }),
    ("Objects", "Make an object wider or narrower", "size width resize scale grow shrink larger smaller", "Changes how wide it is.", |of| {
        let to = from_here(&of, "width", "10", "100");
        set(of, "width", &to)
    }),
    ("Objects", "Turn an object", "rotate rotation angle spin degrees", "Turns it about its middle, in degrees.", |of| {
        let to = from_here(&of, "rotation", "15", "45");
        set(of, "rotation", &to)
    }),
    ("Objects", "Tick or untick a checkbox", "check toggle switch on off checked", "true ticks it, false unticks it.", |of| {
        set(of, "checked", "true")
    }),
    ("Objects", "Set a slider", "value number level volume amount", "Puts a slider at a number.", |of| set(of, "value", "50")),
    ("Objects", "Change something else about an object", "property set other any", "For any of its properties, by name.", |of| set(of, "", "")),
    ("Messages", "Show a message", "dialog alert popup say tell answer box notice", "A box with your words and an OK button.", |_| {
        Action::ShowMessage { text: String::new() }
    }),
    (
        "Messages",
        "Ask for a line of text",
        "question dialog prompt input type name number enter popup",
        "A box with a question and a place to type. What is typed goes into an object.",
        |_| Action::Ask { question: String::new(), given: String::new(), into: None },
    ),
    (
        "Messages",
        "Send a message to other objects",
        "broadcast signal event announce tell call",
        "Every object on the card that listens for it hears it, or just one.",
        |_| Action::SendMessage { message: String::new(), to: None },
    ),
    ("Sound", "Play a sound", "music noise audio mp3 wav song", "Plays one of the stack's sounds.", |_| Action::PlaySound { media: String::new() }),
    ("Sound", "Stop the sounds", "silence mute quiet music", "Ends every sound that is playing.", |_| Action::PlaySound { media: "stop".into() }),
    ("Sound", "Beep", "bell ping noise", "The computer's own short sound.", |_| Action::PlaySound { media: "beep".into() }),
    ("Time", "Wait", "pause delay seconds later sleep", "What comes after it happens that many seconds later.", |_| Action::Wait {
        seconds: "1".into(),
    }),
    (
        "Time",
        "Wait until something is so",
        "condition when ready then program window closed gone",
        "What comes after it happens once that holds, such as isRunning(\"notepad.exe\").",
        |_| Action::WaitUntil { condition: String::new() },
    ),
    ("Data", "Add to a number", "count score plus increase sum one more", "Counts something up: a score, a number of clicks.", |of| {
        let what = if of == ObjectRef::Me { "me" } else { "field \"Score\"" };
        Action::Script { code: format!("add 1 to {what}") }
    }),
    ("Data", "Ask the database", "sql query table rows select insert store save keep", "Reads or changes the stack's own tables, in SQL.", |_| {
        Action::RunQuery { sql: "SELECT * FROM items".into(), into: None }
    }),
    ("Data", "Fetch a data source again", "refresh reload update live", "Asks the web address of a data source for what is new.", |_| {
        Action::RefreshData { source: String::new() }
    }),
    ("Data", "Ask a web address", "http request url api download internet get post", "Sends a request and keeps what comes back.", |_| {
        Action::HttpRequest { method: "GET".into(), url: "https://".into(), body: String::new(), into: None }
    }),
    ("Files", "Copy a file", "duplicate save", "Copies a file on the computer, once the person has allowed it.", |_| Action::CopyFile {
        from: String::new(),
        to: String::new(),
    }),
    ("Files", "Unpack an archive", "zip extract unzip install", "Takes the files out of a ZIP file.", |_| Action::ExtractArchive {
        archive: String::new(),
        to: String::new(),
    }),
    (
        "Programs",
        "Start a program",
        "launch open run connection execute application app command",
        "Starts a program on this computer and goes on at once. In a stack that works with this computer, once the person has allowed it.",
        |_| Action::StartProgram { program: String::new(), wait: false },
    ),
    (
        "Programs",
        "Run a program and wait for it",
        "execute command result output connection",
        "Starts a program, and does the rest when it has ended: `the result` is what it said.",
        |_| Action::StartProgram { program: String::new(), wait: true },
    ),
    ("Programs", "Say something to a program", "tell send type input connection", "Tells a program that runs a line, as if it were typed.", |_| {
        Action::TellProgram { program: String::new(), text: String::new() }
    }),
    ("Programs", "Stop a program that runs", "end quit kill close connection", "Ends a program, and what it has started.", |_| Action::StopProgram {
        program: String::new(),
    }),
    ("Code", "Write a script", "code program language if repeat loop variable calculate", "For what nothing else in this list can say.", |_| {
        Action::Script { code: String::new() }
    }),
];

fn deed(name: String, group: &str, also: &str, says: String, action: Action) -> Deed {
    Deed { entry: Entry { name, group: group.into(), also: also.split(' ').filter(|w| !w.is_empty()).map(String::from).collect() }, says, action }
}

/// Everything a rule can do in this stack, for the logic of an object of its own (`on_object`) or of a card,
/// a background or the stack. What only this stack can do comes last: it is worth finding, not listing.
pub fn deeds(s: &Session, on_object: bool) -> (Vec<Deed>, usize) {
    let me = || if on_object { ObjectRef::Me } else { ObjectRef::Named { name: String::new() } };
    let mut all: Vec<Deed> =
        ALWAYS.iter().map(|(group, name, also, says, make)| deed((*name).into(), group, also, (*says).into(), make(me()))).collect();
    all.extend(hs_runtime::calls::KNOWN.iter().map(|l| {
        let says = match l.group {
            Group::Look => format!("{} `the result` has the answer; in `only if` it is written {}.", l.says, l.example()),
            Group::Windows => format!("{} `the result` is true when it is done.", l.says),
        };
        deed(l.title.into(), "Programs", l.also, says, Action::Call { call: l.name.into(), give: vec![String::new(); l.needs.max(1)] })
    }));
    let everywhere = all.len();
    all.extend(own(s));
    (all, everywhere)
}

/// What a rule can do with what this stack has, by name.
fn own(s: &Session) -> Vec<Deed> {
    let stack: &Stack = s.stack();
    let mut all = Vec::new();
    let mut add = |name: String, group: &str, also: &str, says: String, action: Action| all.push(deed(name, group, also, says, action));
    for c in stack.cards.iter().filter(|c| c.id != s.current && !c.name.trim().is_empty()) {
        let target = CardRef::Named { name: c.name.clone() };
        add(
            format!("Go to {}", c.name),
            "Cards",
            "open jump show card",
            format!("Shows the card \u{201c}{}\u{201d}.", c.name),
            Action::GoToCard { target },
        );
    }
    let background = stack.card(s.current).map(|c| c.background);
    let owners = [Some(Owner::Card(s.current)), background.map(Owner::Background)];
    for l in owners.into_iter().flatten().flat_map(|o| listed(stack, o)).filter(|l| !l.name.trim().is_empty()) {
        let (name, of) = (&l.name, || ObjectRef::Named { name: l.name.clone() });
        let of_card = "This card";
        if stack.find_widget(l.id).is_some_and(|(_, w)| w.is_window()) {
            let open = Action::OpenWindow { window: of(), toggle: false };
            add(format!("Open {name}"), of_card, "show appear window", format!("Shows the window \u{201c}{name}\u{201d} over the card."), open);
            add(
                format!("Close {name}"),
                of_card,
                "hide window",
                format!("Closes the window \u{201c}{name}\u{201d}."),
                Action::CloseWindow { window: Some(of()) },
            );
            continue;
        }
        add(
            format!("Show {name}"),
            of_card,
            "appear reveal",
            format!("Shows {name} when it is hidden."),
            Action::SetVisible { target: of(), visible: true },
        );
        add(format!("Hide {name}"), of_card, "disappear", format!("Hides {name}."), Action::SetVisible { target: of(), visible: false });
        let Some((_, w)) = stack.find_widget(l.id) else { continue };
        // What there is to change about it first of all: a picture has no words.
        let kinds = [WidgetKind::Text, WidgetKind::Field, WidgetKind::Button, WidgetKind::Checkbox, WidgetKind::Slider, WidgetKind::Dropdown];
        let holds = w.role.map_or(kinds.contains(&w.kind), |r| hs_doc::roles::state_prop(r).is_some());
        let prop = if holds { own_prop(w) } else { "left" };
        add(format!("Change {name}"), of_card, "set put move", format!("Changes something about {name}."), set(of(), prop, ""));
    }
    for name in s.file.media.keys().filter(|n| kind_of(n) == "sound") {
        let stem = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem);
        add(
            format!("Play {stem}"),
            "Sound",
            "music noise",
            format!("Plays the sound \u{201c}{stem}\u{201d}."),
            Action::PlaySound { media: stem.into() },
        );
    }
    for source in &stack.sources {
        let says = format!("Asks for what is new in \u{201c}{}\u{201d}.", source.name);
        add(format!("Fetch {} again", source.name), "Data", "refresh reload update", says, Action::RefreshData { source: source.name.clone() });
    }
    for c in crate::calls::own(s).unwrap_or_default() {
        let given = if c.takes.is_empty() { "nothing".to_string() } else { c.takes.join(", ") };
        let says = format!("One of the stack's own calls, from {}. It is given {given}; `the result` is what it gives.", stack.calls);
        let action = Action::Call { call: c.name.clone(), give: vec![String::new(); c.takes.len()] };
        add(format!("Call {}", c.name), "Programs", "autohotkey own function ahk", says, action);
    }
    for c in &stack.connections {
        let (name, program) = (&c.name, || c.name.clone());
        add(
            format!("Start {name}"),
            "Programs",
            "run launch program",
            format!("Starts `{}`.", c.command()),
            Action::StartProgram { program: program(), wait: false },
        );
        if c.manner == hs_doc::Manner::Runs {
            let says = format!("Starts `{}`, and does the rest when it has ended.", c.command());
            add(
                format!("Run {name} and wait for it"),
                "Programs",
                "start program result",
                says,
                Action::StartProgram { program: program(), wait: true },
            );
        }
        if c.manner == hs_doc::Manner::Talks {
            let tell = Action::TellProgram { program: program(), text: String::new() };
            add(format!("Say something to {name}"), "Programs", "tell send program", format!("Tells \u{201c}{name}\u{201d} a line."), tell);
        }
        if c.manner != hs_doc::Manner::Opens {
            let says = format!("Ends \u{201c}{name}\u{201d} when it runs.");
            add(format!("Stop {name}"), "Programs", "end quit kill program", says, Action::StopProgram { program: program() });
        }
    }
    for message in messages(stack) {
        let says = format!("Tells every object on the card that listens for \u{201c}{message}\u{201d}.");
        add(format!("Send {message}"), "Messages", "tell broadcast", says, Action::SendMessage { message, to: None });
    }
    all
}

/// `logic.can`: the same for an agent, with the action to put in a rule.
pub(crate) fn can(s: &mut Session, p: &Value) -> Result<Value> {
    let on_object = p["target"].is_u64();
    let (all, everywhere) = deeds(s, on_object);
    let typed = p["find"].as_str().unwrap_or_default();
    let entries: Vec<Entry> = all.iter().map(|d| d.entry.clone()).collect();
    let hits = find(&entries, typed).into_iter().filter(|h| !typed.trim().is_empty() || h.index < everywhere);
    let list: Vec<Value> =
        hits.map(|h| &all[h.index]).map(|d| json!({"name": d.entry.name, "group": d.entry.group, "says": d.says, "action": d.action})).collect();
    Ok(json!({"can": list}))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use hs_doc::Action;
    use serde_json::json;

    use super::{ALWAYS, deeds};
    use crate::Session;

    fn first(s: &mut Session, find: &str) -> String {
        s.execute("logic.can", &json!({"find": find})).unwrap()["can"][0]["name"].as_str().unwrap_or("nothing").to_string()
    }

    #[test]
    fn every_kind_of_action_is_offered_once_by_a_name_of_its_own() {
        let s = Session::untitled();
        let (all, everywhere) = deeds(&s, true);
        let always = ALWAYS.len() + hs_runtime::calls::KNOWN.len();
        assert_eq!((all.len(), everywhere), (always, always), "an empty stack has nothing of its own");
        let kinds: BTreeSet<String> = all.iter().map(|d| serde_json::to_value(&d.action).unwrap()["do"].as_str().unwrap().to_string()).collect();
        // As many as `Action` has: one that is added there has to be offered here.
        assert_eq!(kinds.len(), 21, "{kinds:?}");
        let names: BTreeSet<&str> = all.iter().map(|d| d.entry.name.as_str()).collect();
        assert_eq!(names.len(), all.len());
        assert!(all.iter().all(|d| d.says.ends_with('.') && !d.entry.also.is_empty()));
    }

    #[test]
    fn it_is_found_by_the_words_people_use() {
        let mut s = Session::untitled();
        for (typed, name) in [
            ("dialog", "Show a message"),
            ("popup", "Open a window"),
            ("drawer", "Open a window"),
            ("dismiss", "Close a window"),
            ("next", "Go to the next card"),
            ("back", "Go to the previous card"),
            ("rotate", "Turn an object"),
            ("music", "Play a sound"),
            ("dleay", "Wait"),
            ("score", "Add to a number"),
            ("sql", "Ask the database"),
            ("zip", "Unpack an archive"),
            ("loop", "Write a script"),
            ("hide", "Hide an object"),
            ("refresh", "Fetch a data source again"),
            ("api", "Ask a web address"),
            ("is running", "Is a program running?"),
            ("window title", "Read the title of a window"),
            ("until", "Wait until something is so"),
        ] {
            assert_eq!(first(&mut s, typed), name, "{typed}");
        }
        assert_eq!(first(&mut s, "zzzz"), "nothing");
    }

    #[test]
    fn what_the_stack_has_is_found_by_its_own_names() {
        let mut s = Session::untitled();
        s.execute("widget.add", &json!({"kind": "text", "name": "Lighthouse"})).unwrap();
        s.execute("widget.add", &json!({"kind": "rectangle", "name": "Sea"})).unwrap();
        s.execute("card.new", &json!({})).unwrap();
        s.execute("card.rename", &json!({"name": "Map"})).unwrap();
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        s.file.media.insert("Fog horn.wav".into(), Vec::new());
        s.file.media.insert("photo.png".into(), Vec::new());
        let rule = json!([{"event": "Ball kicked", "actions": []}]);
        s.execute("logic.set", &json!({"target": "card", "rules": rule})).unwrap();
        for (typed, name) in [
            ("map", "Go to Map"),
            ("light", "Show Lighthouse"),
            ("hide light", "Hide Lighthouse"),
            ("change sea", "Change Sea"),
            ("fog", "Play Fog horn"),
            ("kicked", "Send Ball kicked"),
        ] {
            assert_eq!(first(&mut s, typed), name, "{typed}");
        }
        assert_eq!(first(&mut s, "photo"), "nothing", "a picture is no sound");
        // Unasked, only what every stack can do.
        let list = s.execute("logic.can", &json!({})).unwrap();
        assert_eq!(list["can"].as_array().unwrap().len(), ALWAYS.len() + hs_runtime::calls::KNOWN.len());
        // The words of a text, the place of a shape.
        let (all, _) = deeds(&s, true);
        let prop = |name: &str| match &all.iter().find(|d| d.entry.name == name).unwrap().action {
            Action::SetProperty { property, .. } => property.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!((prop("Change Lighthouse").as_str(), prop("Change Sea").as_str()), ("text", "left"));
    }

    /// What is picked works as it is, or says what is missing: it never does something else.
    #[test]
    fn what_is_picked_can_be_put_in_a_rule() {
        let mut s = Session::untitled();
        let id = s.execute("widget.add", &json!({"kind": "text", "name": "Score", "props": {"text": "1"}})).unwrap()["id"].as_u64().unwrap();
        for target in [json!(id), json!("card")] {
            for d in s.execute("logic.can", &json!({"target": target})).unwrap()["can"].as_array().unwrap() {
                let rules = json!([{"event": "mouseUp", "actions": [d["action"]]}]);
                s.execute("logic.set", &json!({"target": target, "rules": rules})).unwrap_or_else(|e| panic!("{}: {e}", d["name"]));
            }
        }
    }
}
