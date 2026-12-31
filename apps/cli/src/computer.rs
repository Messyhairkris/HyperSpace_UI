//! The example "This computer": a front end for three programs every Windows has, and so a stack that works with
//! this computer. One fills a table, one is watched while it runs and can be stopped, one is only opened. A card of
//! its own asks whether a program is running, which window is in front, and waits until one is closed; another moves
//! windows of other programs, and hears shortcuts while they are used.

use hs_engine::EngineError;
use serde_json::{Value, json};

use crate::examples::Builder;

const INK: &str = "#1f2430";
const FAINT: &str = "#5b6170";

fn style(size: f64, color: &str) -> Value {
    json!({"fontSize": size, "textColor": color})
}

/// A button on the background that leads to a card.
fn tab(b: &mut Builder, name: &str, x: f64) -> Result<(), EngineError> {
    let id = b.add("button", name, "background", [x, 16.0, 150.0, 34.0], json!({"label": name}))?;
    b.run(
        "logic.set",
        json!({"target": id, "rules": [{"event": "mouseUp", "actions": [{"do": "goToCard", "target": {"card": "named", "name": name}}]}]}),
    )
    .map(|_| ())
}

fn does(b: &mut Builder, id: Value, rules: Value) -> Result<(), EngineError> {
    b.run("logic.set", json!({"target": id, "rules": rules})).map(|_| ())
}

fn says(object: &str, text: &str) -> Value {
    json!({"do": "setProperty", "target": {"object": "named", "name": object}, "property": "text", "value": text})
}

pub(crate) fn computer(b: &mut Builder) -> Result<(), EngineError> {
    b.s.work_with_computer(true);
    b.run("stack.set", json!({"name": "This computer", "width": 900, "height": 620}))?;
    b.run("background.set", json!({"name": "Desk", "fill": "#f6f3ee"}))?;
    let bar = b.add("rectangle", "Bar", "background", [0.0, 0.0, 900.0, 66.0], json!({}))?;
    b.set(bar, json!({"style": {"fill": "#33415c", "stroke": null}}))?;

    b.run("card.rename", json!({"name": "What is running"}))?;
    b.text("Heading", "card", [32.0, 84.0, 600.0, 38.0], "What is running", style(26.0, INK))?;
    b.text("Hint", "card", [32.0, 124.0, 640.0, 24.0], "Every program Windows has open, as it says itself.", style(14.0, FAINT))?;
    let table = b.add("table", "Programs", "card", [32.0, 160.0, 836.0, 420.0], json!({}))?;
    let look = b.add("button", "Look again", "card", [738.0, 100.0, 130.0, 36.0], json!({"label": "Look again"}))?;
    b.run("connection.set", json!({"name": "Task list", "command": "tasklist /fo csv", "into": table}))?;
    does(
        b,
        json!(look),
        json!([{"event": "mouseUp", "actions": [
            {"do": "setProperty", "target": {"object": "me"}, "property": "label", "value": "Looking\u{2026}"},
            {"do": "startProgram", "program": "Task list"}
        ]}]),
    )?;
    let again = json!({"do": "setProperty", "target": {"object": "named", "name": "Look again"}, "property": "label", "value": "Look again"});
    does(
        b,
        json!("card"),
        json!([
            {"event": "openCard", "actions": [{"do": "startProgram", "program": "Task list"}]},
            {"event": "programDone", "key": "Task list", "actions": [again]},
            {"event": "error", "actions": [again, says("Hint", "= the errorMessage")]}
        ]),
    )?;

    b.new_card("Is it there?", Some("pushLeft"))?;
    b.text("Heading", "card", [32.0, 84.0, 600.0, 38.0], "Is it there?", style(26.0, INK))?;
    b.text("Hint", "card", [32.0, 124.0, 760.0, 24.0], "Asks another computer for an answer, once a second, until you stop it.", style(14.0, FAINT))?;
    b.add("field", "Address", "card", [32.0, 162.0, 300.0, 34.0], json!({"text": "127.0.0.1"}))?;
    let ask = b.add("button", "Ask", "card", [344.0, 161.0, 100.0, 36.0], json!({"label": "Ask"}))?;
    let stop = b.add("button", "Stop", "card", [456.0, 161.0, 100.0, 36.0], json!({"label": "Stop"}))?;
    b.text("Now", "card", [580.0, 168.0, 288.0, 24.0], "", style(15.0, "#2c7a4b"))?;
    let paper = b.add("rectangle", "Paper", "card", [32.0, 214.0, 836.0, 366.0], json!({}))?;
    b.set(paper, json!({"style": {"fill": "#ffffff", "stroke": "#d8d2c6", "cornerRadius": 8}}))?;
    let answers = b.text("Answers", "card", [48.0, 226.0, 804.0, 342.0], "", style(14.0, INK))?;
    b.run("connection.set", json!({"name": "Ping", "command": "ping -t {{Address}}", "manner": "talks", "into": answers}))?;
    does(b, json!(ask), json!([{"event": "mouseUp", "actions": [says("Now", "Asking\u{2026}"), {"do": "startProgram", "program": "Ping"}]}]))?;
    does(b, json!(stop), json!([{"event": "mouseUp", "actions": [{"do": "stopProgram", "program": "Ping"}]}]))?;
    does(
        b,
        json!("card"),
        json!([
            // How Windows says it differs from language to language; that there is a time to live in an answer does not.
            {"event": "programSaid", "key": "Ping", "condition": "the result contains \"TTL\"", "actions": [says("Now", "It answers.")]},
            {"event": "programDone", "key": "Ping", "actions": [says("Now", "")]},
            {"event": "closeCard", "actions": [{"do": "stopProgram", "program": "Ping"}]}
        ]),
    )?;

    b.new_card("Open something", Some("pushLeft"))?;
    b.text("Heading", "card", [32.0, 84.0, 600.0, 38.0], "Open something", style(26.0, INK))?;
    let hint = "These open windows of their own, and stay when this app is closed.";
    b.text("Hint", "card", [32.0, 124.0, 760.0, 24.0], hint, style(14.0, FAINT))?;
    for (i, (name, command, what)) in
        [("Notepad", "notepad", "To write something down"), ("Calculator", "calc", "To reckon"), ("This folder", "explorer .", "Where this stack is")]
            .into_iter()
            .enumerate()
    {
        let y = 176.0 + 72.0 * i as f64;
        b.run("connection.set", json!({"name": name, "command": command, "manner": "opens"}))?;
        let id = b.add("button", name, "card", [32.0, y, 180.0, 48.0], json!({"label": name}))?;
        does(b, json!(id), json!([{"event": "mouseUp", "actions": [{"do": "startProgram", "program": name}]}]))?;
        b.text(&format!("About {name}"), "card", [232.0, y + 13.0, 500.0, 24.0], what, style(14.0, FAINT))?;
    }

    what_is_open(b)?;
    other_windows(b)?;

    for (i, name) in ["What is running", "Is it there?", "Open something", "What is open", "Other windows"].into_iter().enumerate() {
        tab(b, name, 32.0 + 162.0 * i as f64)?;
    }
    // On every card, so it always finds its way back.
    let back = json!({"do": "call", "call": "windowToFront", "give": []});
    does(b, json!("stack"), json!([{"event": "shortcut", "key": "Ctrl+Alt+H", "actions": [back]}]))
}

/// The card that takes windows of other programs in hand.
fn other_windows(b: &mut Builder) -> Result<(), EngineError> {
    b.new_card("Other windows", Some("pushLeft"))?;
    b.text("Heading", "card", [32.0, 84.0, 600.0, 38.0], "Other windows", style(26.0, INK))?;
    let hint = "Moves the window of another program, through AutoHotkey. It presses nothing in it.";
    b.text("Hint", "card", [32.0, 124.0, 836.0, 24.0], hint, style(14.0, FAINT))?;
    b.text("Which", "card", [32.0, 176.0, 90.0, 24.0], "Window", style(15.0, INK))?;
    b.add("field", "Window", "card", [128.0, 170.0, 220.0, 34.0], json!({"text": "Notepad"}))?;
    let open = b.add("button", "Open Notepad", "card", [368.0, 167.0, 150.0, 40.0], json!({"label": "Open Notepad"}))?;
    does(b, json!(open), json!([{"event": "mouseUp", "actions": [{"do": "startProgram", "program": "Notepad"}]}]))?;
    b.text("Told", "card", [538.0, 176.0, 330.0, 24.0], "", style(15.0, "#2c7a4b"))?;
    let buttons: [(&str, &str, &[&str]); 8] = [
        ("Left half", "windowSnap", &["left"]),
        ("Right half", "windowSnap", &["right"]),
        ("Whole screen", "windowSnap", &["whole"]),
        ("To the front", "windowToFront", &[]),
        ("Small", "windowMinimize", &[]),
        ("Keep on top", "windowOnTop", &["true"]),
        ("Not on top", "windowOnTop", &["false"]),
        ("Close it", "windowClose", &[]),
    ];
    for (i, (name, call, more)) in buttons.into_iter().enumerate() {
        let (x, y) = (32.0 + 162.0 * (i % 4) as f64, 232.0 + 56.0 * (i / 4) as f64);
        let id = b.add("button", name, "card", [x, y, 150.0, 40.0], json!({"label": name}))?;
        let give: Vec<&str> = std::iter::once("= field \"Window\"").chain(more.iter().copied()).collect();
        let no = if call == "windowClose" { "It is still open, or was not there." } else { "There is no such window." };
        let told = says("Told", &format!("= if(the result, \"Done.\", \"{no}\")"));
        does(b, json!(id), json!([{"event": "mouseUp", "actions": [{"do": "call", "call": call, "give": give}, told]}]))?;
    }
    b.text("Shortcuts", "card", [32.0, 376.0, 600.0, 26.0], "While you work in another program", style(18.0, INK))?;
    let keys = [
        ("Ctrl+Alt+Left", "The window you are working in goes to the left half of the screen."),
        ("Ctrl+Alt+Right", "It goes to the right half."),
        ("Ctrl+Alt+H", "This app comes back to the front, from any of its cards."),
    ];
    for (i, (key, what)) in keys.into_iter().enumerate() {
        let y = 414.0 + 30.0 * i as f64;
        b.text(key, "card", [32.0, y, 150.0, 24.0], key, style(15.0, INK))?;
        b.text(&format!("About {key}"), "card", [190.0, y, 678.0, 24.0], what, style(14.0, FAINT))?;
    }
    let half = |key: &str, place: &str| {
        let give = ["= windowTitle()", place];
        json!({"event": "shortcut", "key": key, "actions": [{"do": "call", "call": "windowSnap", "give": give}]})
    };
    does(
        b,
        json!("card"),
        json!([
            half("Ctrl+Alt+Left", "left"),
            half("Ctrl+Alt+Right", "right"),
            {"event": "openCard", "actions": [says("Told", ""), says("Hint", hint)]},
            {"event": "error", "actions": [says("Hint", "= the errorMessage")]}
        ]),
    )
}

/// The card that asks about other programs and their windows.
fn what_is_open(b: &mut Builder) -> Result<(), EngineError> {
    b.new_card("What is open", Some("pushLeft"))?;
    b.text("Heading", "card", [32.0, 84.0, 600.0, 38.0], "What is open", style(26.0, INK))?;
    let hint = "Asks Windows once a second, through AutoHotkey. It only looks.";
    b.text("Hint", "card", [32.0, 124.0, 836.0, 24.0], hint, style(14.0, FAINT))?;
    b.text("Which", "card", [32.0, 176.0, 90.0, 24.0], "Program", style(15.0, INK))?;
    b.add("field", "Program", "card", [128.0, 170.0, 220.0, 34.0], json!({"text": "notepad.exe"}))?;
    let lamp = b.add("ellipse", "Lamp", "card", [368.0, 176.0, 22.0, 22.0], json!({}))?;
    b.set(lamp, json!({"style": {"fill": "#c9c2b4", "stroke": null}}))?;
    b.text("State", "card", [402.0, 176.0, 300.0, 24.0], "", style(15.0, INK))?;
    b.text("In front is", "card", [32.0, 236.0, 90.0, 24.0], "In front", style(15.0, INK))?;
    b.text("Front", "card", [128.0, 236.0, 740.0, 24.0], "", style(15.0, FAINT))?;
    let open = b.add("button", "Open Notepad", "card", [32.0, 296.0, 180.0, 40.0], json!({"label": "Open Notepad"}))?;
    does(b, json!(open), json!([{"event": "mouseUp", "actions": [{"do": "startProgram", "program": "Notepad"}]}]))?;
    let tell = b.add("button", "Tell me", "card", [228.0, 296.0, 240.0, 40.0], json!({"label": "Tell me when it is closed"}))?;
    b.text("Told", "card", [488.0, 304.0, 380.0, 24.0], "", style(15.0, "#2c7a4b"))?;
    does(
        b,
        json!(tell),
        json!([
            {"event": "mouseUp", "condition": "not isRunning(field \"Program\")", "actions": [says("Told", "It is not running.")]},
            {"event": "mouseUp", "condition": "isRunning(field \"Program\")", "actions": [
                says("Told", "Waiting until it is closed\u{2026}"),
                {"do": "waitUntil", "condition": "not isRunning(field \"Program\")"},
                says("Told", "Now it is closed."),
                {"do": "playSound", "media": "beep"}
            ]}
        ]),
    )?;
    let fill = json!({"do": "setProperty", "target": {"object": "named", "name": "Lamp"}, "property": "fill",
        "value": "= if(isRunning(field \"Program\"), \"#3fa66b\", \"#c9c2b4\")"});
    let look = json!([
        says("State", "= if(isRunning(field \"Program\"), \"It is running.\", \"It is not running.\")"),
        fill,
        says("Front", "= windowTitle()"),
        says("Hint", hint)
    ]);
    does(
        b,
        json!("card"),
        json!([
            {"event": "openCard", "actions": look},
            {"event": "timer", "every": 1, "actions": look},
            {"event": "error", "actions": [says("Hint", "= the errorMessage")]}
        ]),
    )
}

#[cfg(test)]
#[cfg(windows)]
mod tests {
    use std::time::{Duration, Instant};

    use hs_doc::Value;
    use hs_engine::Session;
    use hs_engine::programs::{State, poll};
    use serde_json::json;

    use crate::examples::Example;
    use crate::examples::tests::{named, scratch, session};

    /// Listens until `done`, as the player does.
    fn until(s: &mut Session, what: &str, done: impl Fn(&Session) -> bool) {
        let begun = Instant::now();
        while !done(s) {
            assert!(begun.elapsed() < Duration::from_secs(60), "{what}: {:?}", s.output);
            if poll(s) {
                let r = s.execute("connection.listen", &json!({})).unwrap();
                assert_eq!(r["errors"], json!([]), "{what}");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn it_shows_what_runs_and_who_answers() {
        let dir = scratch("computer");
        let mut s = session(Example::Computer, &dir);
        assert!(s.path.as_ref().unwrap().extension().unwrap() == "toolstack");
        let r = s.execute("stack.check", &json!({})).unwrap();
        assert_eq!((&r["problems"], &r["warnings"]), (&json!([]), &json!([])));
        assert_eq!(r["programs"].as_array().unwrap().len(), 5);
        // Opened where nobody can be asked, the first card says so itself.
        let hint = named(&s, "Hint");
        assert!(s.stack().widget_value(s.current, hint, "text").as_text().contains("is not allowed"));
        s.programs.somebody = true;
        for name in ["Task list", "Ping"] {
            s.allow_program(name).unwrap();
        }
        let press = |s: &mut Session, name: &str| {
            let id = named(s, name);
            s.execute("message.send", &json!({"target": id.0, "message": "mouseUp"})).unwrap();
        };
        press(&mut s, "Look again");
        let look = named(&s, "Look again");
        assert_eq!(s.stack().widget_value(s.current, look, "label").as_text(), "Looking\u{2026}");
        until(&mut s, "the table", |s| s.stack().widget_value(s.current, look, "label").as_text() == "Look again");
        let table = named(&s, "Programs");
        let Value::List(rows) = s.stack().widget_value(s.current, table, "rows") else { panic!("no rows") };
        let Value::List(columns) = s.stack().widget_value(s.current, table, "columns") else { panic!("no columns") };
        assert!(rows.len() > 5 && columns.len() == 5, "{} rows, {columns:?}", rows.len());

        press(&mut s, "Is it there?");
        press(&mut s, "Ask");
        let now = named(&s, "Now");
        until(&mut s, "an answer", |s| s.stack().widget_value(s.current, now, "text").as_text() == "It answers.");
        press(&mut s, "Stop");
        until(&mut s, "the end", |s| s.programs.status("Ping").is_some_and(|st| st.state == State::Stopped));
        assert_eq!(s.stack().widget_value(s.current, now, "text").as_text(), "");
        assert!(!s.programs.any());

        // Not allowed yet, the card says so; then it tells what is so. Without AutoHotkey there is nobody to ask.
        press(&mut s, "What is open");
        let here = |s: &Session, name: &str| hs_engine::cmd::browse::object_named(s, name).unwrap();
        let text = |s: &Session, name: &str| s.stack().widget_value(s.current, here(s, name), "text").as_text();
        assert!(text(&s, "Hint").contains("is not allowed to look"), "{}", text(&s, "Hint"));
        s.allow_calls(hs_engine::calls::Kind::Look).unwrap();
        if s.host.can_call() {
            let me = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned();
            for (program, says) in [("no such program.exe", "It is not running."), (me.as_str(), "It is running.")] {
                let field = here(&s, "Program");
                s.execute("browse.set", &json!({"id": field.0, "value": program})).unwrap();
                s.execute("browse.clock", &json!({"dt": 1})).unwrap();
                assert_eq!((text(&s, "State").as_str(), text(&s, "Hint").starts_with("Asks Windows")), (says, true), "{program}");
            }
            press(&mut s, "Tell me");
            assert!(text(&s, "Told").starts_with("Waiting"));
            let field = here(&s, "Program");
            s.execute("browse.set", &json!({"id": field.0, "value": "no such program.exe"})).unwrap();
            s.execute("browse.clock", &json!({"dt": 1})).unwrap();
            assert_eq!(text(&s, "Told"), "Now it is closed.");
        } else {
            s.execute("browse.clock", &json!({"dt": 1})).unwrap();
            assert!(text(&s, "Hint").contains("AutoHotkey"), "{}", text(&s, "Hint"));
        }

        // Windows are another thing to allow. None here is called so, and nobody's is touched.
        press(&mut s, "Other windows");
        let field = here(&s, "Window");
        s.execute("browse.set", &json!({"id": field.0, "value": "no window has such a title"})).unwrap();
        let left = named(&s, "Left half");
        assert!(s.execute("message.send", &json!({"target": left.0, "message": "mouseUp"})).unwrap_err().was_told());
        assert!(text(&s, "Hint").contains("is not allowed to move, close or bring forward"), "{}", text(&s, "Hint"));
        s.allow_calls(hs_engine::calls::Kind::Windows).unwrap();
        if s.host.can_call() {
            for name in ["Left half", "To the front", "Close it"] {
                press(&mut s, name);
                assert!(text(&s, "Told").contains("no such window") || text(&s, "Told").contains("was not there"), "{name}: {}", text(&s, "Told"));
            }
        }
        // The way back is heard on every card, and needs nobody's word.
        press(&mut s, "What is open");
        s.output.clear();
        s.execute("browse.shortcut", &json!({"shortcut": "Ctrl+Alt+H"})).unwrap();
        assert_eq!(s.output, [hs_engine::Output::Front]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
