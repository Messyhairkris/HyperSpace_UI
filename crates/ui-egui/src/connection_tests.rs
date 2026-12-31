//! Connections used by hand, with programs every Windows has.

use egui::{Key, Modifiers};
use hs_doc::WidgetId;
use serde_json::{Value, json};

use crate::hand::Hand;

fn text(h: &mut Hand, name: &str) -> u64 {
    h.run("widget.add", json!({"kind": "text", "name": name, "x": 40, "y": 40, "width": 300, "height": 120, "props": {"text": ""}}))["id"]
        .as_u64()
        .unwrap()
}

fn button(h: &mut Hand, name: &str, rules: Value) -> u64 {
    let id = h.run("widget.add", json!({"kind": "button", "name": name, "x": 40, "y": 200, "props": {"label": name}}))["id"].as_u64().unwrap();
    h.run("logic.set", json!({"target": id, "rules": rules}));
    id
}

fn shown(h: &Hand, id: u64) -> String {
    let s = &h.app.session;
    s.stack().widget_value(s.current, WidgetId(id), "text").as_text()
}

/// Draws until `done`, for a minute at most: a program takes the time it takes, on a busy computer too.
fn until(h: &mut Hand, what: &str, done: impl Fn(&Hand) -> bool) {
    let begun = std::time::Instant::now();
    while !done(h) {
        assert!(begun.elapsed().as_secs() < 60, "{what}: {:?}, {}", h.texts().into_iter().map(|(t, _)| t).collect::<Vec<_>>(), h.app.status);
        std::thread::sleep(std::time::Duration::from_millis(10));
        h.rest(1);
    }
}

/// Clicks in the box that says `hint` while it is empty, and types.
fn fill(h: &mut Hand, hint: &str, words: &str) {
    h.press_any(hint);
    h.type_text(words);
}

#[test]
fn a_program_is_named_allowed_and_heard() {
    let mut h = Hand::with_database();
    let said = text(&mut h, "Said");
    h.press_any("File");
    h.press_any("Connections\u{2026}");
    // What the two kinds are is said before there is anything to fill in.
    assert!(h.texts().iter().any(|(t, _)| t.contains("can start no program")) && !h.sees("Add"));
    assert!(!h.sees("Works with this computer"));
    h.press_any("Let it work with this computer");
    assert!(h.app.session.stack().works_with_computer && h.sees("Works with this computer") && h.sees("Add"));
    fill(&mut h, "name", "Greet");
    fill(&mut h, "git status --short", "cmd /c echo hello");
    h.key(Key::Enter, Modifiers::NONE);
    h.rest(3);
    let c = h.app.session.stack().connection("greet").cloned().unwrap();
    assert_eq!((c.program.as_str(), c.give.join("|").as_str()), ("cmd", "/c|echo|hello"));
    assert!(h.texts().iter().any(|(t, _)| t.to_lowercase().ends_with("cmd.exe")), "the file it is");
    // Started from here: the person is asked, though it is they who wrote it.
    h.press_any("\u{25b6} Start");
    assert!(h.sees("May \u{201c}Untitled\u{201d} start Greet?") && h.sees("cmd /c echo hello"));
    h.press_any("Not now");
    until(&mut h, "it says so", |h| h.texts().iter().any(|(t, _)| t.contains("you have not allowed it")));
    h.press_any("\u{25b6} Start");
    h.press_any("Allow it for this stack");
    until(&mut h, "it has said hello", |h| h.sees("hello") && h.texts().iter().any(|(t, _)| t.starts_with("Ended")));
    assert_eq!(shown(&h, said), "", "while the stack is edited, nothing on the card changes");
    // Where what it says is shown is picked from what there is.
    let list = h.texts().into_iter().find(|(t, _)| t == "nothing").unwrap().1;
    h.press_any("nothing");
    // The one in the list just opened: the panels have its name too.
    let there = h.texts().into_iter().filter(|(t, r)| t == "Said" && r.left() >= list.left() - 20.0).map(|(_, r)| r);
    let near = there.min_by(|a, b| a.center().distance(list.center()).total_cmp(&b.center().distance(list.center()))).unwrap();
    h.click_at(near.center(), 1);
    h.rest(2);
    assert_eq!(h.app.session.stack().connection("Greet").unwrap().into, Some(WidgetId(said)));
    let go = button(&mut h, "Go", json!([{"event": "mouseUp", "actions": [{"do": "startProgram", "program": "Greet"}]}]));
    h.run("mode.set", json!({"mode": "browse"}));
    h.run("message.send", json!({"target": go, "message": "mouseUp"}));
    assert!(!h.sees("Not now"), "it was allowed, and is not asked again");
    until(&mut h, "it is on the card", |h| shown(h, said) == "hello");
    // A step like any other, that the person can take back.
    h.run("mode.set", json!({"mode": "edit"}));
    h.press_any("Make it one that only plays");
    assert!(!h.app.session.stack().works_with_computer && !h.sees("Add"));
    h.app.session.undo();
    h.rest(2);
    assert!(h.sees("Add"));
}

#[test]
fn who_opens_a_stack_is_asked_about_each_program() {
    let mut h = Hand::with_database();
    h.app.session.work_with_computer(true);
    for (name, command) in [("Look", "where cmd"), ("Shell", "cmd /c {{Said}}"), ("Gone", "no-such-program-here")] {
        h.run("connection.set", json!({"name": name, "command": command}));
    }
    text(&mut h, "Said");
    h.run("stack.set", json!({"requests": ["files"]}));
    h.app.ask_permissions = true;
    h.rest(3);
    assert!(h.sees("\u{201c}Untitled\u{201d} asks to") && h.sees("start Look") && h.sees("start Shell") && h.sees("where cmd"));
    assert!(!h.sees("start Gone"), "one that is not there cannot be allowed");
    assert!(h.texts().iter().any(|(t, _)| t.contains("whatever it is told in words")), "the shell is pointed out");
    // The tick of one is taken away.
    h.press_any("start Shell");
    h.press_any("Allow");
    let allowed = |h: &Hand, n: &str| hs_engine::programs::wants(&h.app.session, n).unwrap().allowed;
    assert!(allowed(&h, "Look") && !allowed(&h, "Shell") && h.app.session.permissions().files && !h.app.session.permissions().network);
    // File > Permissions says the same, and takes it back.
    h.app.browse.permissions_open = true;
    h.rest(3);
    // The panel on the right has a part of that name too.
    let left = h.size.x - 320.0;
    let at = h.texts().into_iter().find(|(t, r)| t == "Look" && r.left() < left).unwrap().1;
    h.click_at(at.center(), 1);
    h.rest(2);
    assert!(!allowed(&h, "Look"));
}

#[test]
fn a_stack_from_before_that_wants_files_says_why_it_has_none() {
    let mut h = Hand::with_database();
    h.run("stack.set", json!({"requests": ["files"]}));
    h.app.ask_permissions = true;
    h.rest(3);
    assert!(!h.sees("Allow") && h.app.status.contains("plays inside HyperSpace"), "{}", h.app.status);
    // Granted all the same, it is of no use to it.
    h.app.session.set_permissions(hs_runtime::Permissions { files: true, ..hs_runtime::Permissions::SAFE });
    assert!(!h.app.session.host.permissions().files);
}

#[test]
fn a_program_that_goes_on_is_told_more_and_stopped() {
    let mut h = Hand::with_database();
    h.app.session.work_with_computer(true);
    h.run("connection.set", json!({"name": "Shell", "command": "cmd /q /k prompt $H", "manner": "talks"}));
    h.app.connections.open = true;
    h.rest(2);
    h.press_any("\u{25b6} Start");
    h.press_any("Allow it for this stack");
    fill(&mut h, "tell it something", "echo one and two");
    h.key(Key::Enter, Modifiers::NONE);
    until(&mut h, "it has answered", |h| h.texts().iter().any(|(t, _)| t.trim() == "one and two"));
    assert!(h.sees("\u{203a} echo one and two") && h.app.session.programs.any());
    h.press_any("\u{25a0} Stop");
    until(&mut h, "it has stopped", |h| h.texts().iter().any(|(t, _)| t.starts_with("Stopped")));
    assert!(!h.app.session.programs.any());
}

#[test]
fn closing_the_window_ends_what_was_started() {
    // Under a name of its own, so that Windows can be asked about this one and no other.
    let own = format!("hs-goes-on-{}.exe", std::process::id());
    let there = std::env::temp_dir().join(&own);
    let windows = std::env::var("SystemRoot").unwrap();
    std::fs::copy(std::path::Path::new(&windows).join("System32\\PING.EXE"), &there).unwrap();
    let runs = || {
        let out = std::process::Command::new("tasklist").args(["/fi", &format!("IMAGENAME eq {own}"), "/fo", "csv", "/nh"]).output().unwrap();
        String::from_utf8_lossy(&out.stdout).contains("hs-goes-on")
    };
    let mut h = Hand::with_database();
    h.app.session.work_with_computer(true);
    let command = format!("\"{}\" -t 127.0.0.1", there.display());
    h.run("connection.set", json!({"name": "Goes on", "command": command, "manner": "talks"}));
    h.app.connections.open = true;
    h.rest(2);
    h.press_any("\u{25b6} Start");
    h.press_any("Allow it for this stack");
    until(&mut h, "Windows has it", |_| runs());
    eframe::App::on_exit(&mut h.app, None);
    let begun = std::time::Instant::now();
    while runs() {
        assert!(begun.elapsed().as_secs() < 60, "it still runs");
    }
    // Windows lets go of the file a moment after the program has ended.
    while std::fs::remove_file(&there).is_err() && begun.elapsed().as_secs() < 60 {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[test]
fn a_block_starts_a_program_that_is_picked() {
    let mut h = Hand::with_database();
    text(&mut h, "Said");
    let go = button(&mut h, "Go", json!([{"event": "mouseUp", "actions": [{"do": "startProgram", "program": ""}]}]));
    h.app.band = crate::band::Band::Logic;
    h.app.session.selection = vec![WidgetId(go)];
    h.rest(4);
    // There is none yet: from here it leads to where one is made.
    assert!(h.sees("This stack has no programs yet."), "{:?}", h.panel());
    h.press("Connections\u{2026}");
    assert!(h.app.connections.open);
    // And so does the end of the panel, for whoever thinks of the program first.
    h.app.connections.open = false;
    h.rest(2);
    h.press("+ Connection");
    assert!(h.app.connections.open);
    h.press_any("Let it work with this computer");
    h.run("connection.set", json!({"name": "Look", "command": "where cmd"}));
    h.app.connections.open = false;
    h.rest(3);
    h.press("Pick");
    h.press_last("Look");
    h.press("do the rest when it has ended");
    let rule = &h.widget(go).logic.rules[0];
    assert_eq!(rule.actions, [hs_doc::Action::StartProgram { program: "Look".into(), wait: true }]);
}

/// The program this test is, by its file: one that certainly runs.
fn me() -> String {
    std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned()
}

/// A stack that asks Windows; none where AutoHotkey is missing, as on the computers that check every change.
fn asks_windows() -> Option<Hand> {
    let mut h = Hand::with_database();
    h.app.session.work_with_computer(true);
    h.app.session.host.can_call().then_some(h)
}

#[test]
fn whoever_uses_it_is_asked_before_it_looks() {
    let Some(mut h) = asks_windows() else { return };
    let said = text(&mut h, "Said");
    let says = |what: &str| json!([{"do": "setProperty", "target": {"object": "named", "name": "Said"}, "property": "text", "value": what}]);
    let runs = format!("isRunning(\"{}\")", me());
    let go = button(&mut h, "Go", json!([{"event": "mouseUp", "condition": runs, "actions": says("it runs")}]));
    let press = |h: &mut Hand| h.run("message.send", json!({"target": go, "message": "mouseUp"}));
    h.rest(2);
    h.press_any("\u{261d} Browse");
    assert!(h.sees("\u{201c}Untitled\u{201d} asks to") && h.texts().iter().any(|(t, _)| t.contains("see which programs run")));
    assert_eq!(h.app.session.mode, hs_engine::Mode::Edit, "it begins once that is answered");
    h.press_any("Allow");
    assert_eq!(h.app.session.mode, hs_engine::Mode::Browse);
    press(&mut h);
    assert_eq!(shown(&h, said), "it runs");
    // Taken back in File > Permissions, it is asked when it is wanted; what wanted it is not done later.
    h.app.browse.permissions_open = true;
    h.rest(3);
    h.press_any("see which programs run and which windows are open");
    h.app.browse.permissions_open = false;
    h.run("browse.set", json!({"id": said, "value": ""}));
    let refused = h.app.session.execute("message.send", &json!({"target": go, "message": "mouseUp"}));
    assert!(refused.unwrap_err().to_string().contains("is not allowed to look"));
    h.rest(3);
    assert!(h.sees("May \u{201c}Untitled\u{201d} see which programs run and which windows are open?"));
    h.press_any("Allow it for this stack");
    assert!(h.app.status.contains("do it once more"), "{}", h.app.status);
    press(&mut h);
    assert_eq!(shown(&h, said), "it runs");
    assert!(!h.sees("Not now"));
}

#[test]
fn a_block_asks_and_only_if_has_a_list_of_questions() {
    let mut h = Hand::with_database();
    text(&mut h, "Said");
    let go = button(&mut h, "Go", json!([{"event": "mouseUp", "actions": [{"do": "wait", "seconds": "1"}]}]));
    h.app.band = crate::band::Band::Logic;
    h.app.session.selection = vec![WidgetId(go)];
    h.rest(4);
    assert!(h.in_panel("Ask").is_empty(), "a stack that only plays has nobody to ask");
    h.app.session.work_with_computer(true);
    h.rest(3);
    h.press("Ask");
    h.press_last("a program is not running");
    assert_eq!(h.widget(go).logic.rules[0].condition, "not isRunning(\"notepad.exe\")");
    h.press("+ Do something");
    h.type_text("program running");
    h.rest(3);
    h.press("Is a program running?");
    h.rest(2);
    h.type_text("calc.exe");
    h.key(Key::Enter, Modifiers::NONE);
    h.rest(3);
    let rule = &h.widget(go).logic.rules[0];
    assert_eq!(rule.actions[1], hs_doc::Action::Call { call: "isRunning".into(), give: vec!["calc.exe".into()] });
    // Written, it is a line like any other.
    h.press("Write it instead");
    h.rest(2);
    assert!(h.texts().iter().any(|(t, _)| t.contains("isRunning \"calc.exe\"")), "{:?}", h.panel());
}

#[test]
fn a_shortcut_is_put_together_from_its_keys() {
    let mut h = Hand::with_database();
    let go = button(&mut h, "Go", json!([{"event": "mouseUp", "actions": [{"do": "wait", "seconds": "1"}]}]));
    h.app.band = crate::band::Band::Logic;
    h.app.session.selection = vec![WidgetId(go)];
    h.rest(4);
    h.press("clicked");
    h.press_last("a shortcut is pressed, in any program");
    h.rest(2);
    let key = |h: &Hand| h.widget(go).logic.rules[0].key.clone();
    let says = |h: &Hand, words: &str| h.panel().iter().any(|t| t.contains(words));
    assert_eq!(key(&h), "Ctrl+Alt+H");
    assert!(says(&h, "hears no shortcuts"), "{:?}", h.panel());
    h.app.session.work_with_computer(true);
    h.rest(2);
    assert!(says(&h, "It works whatever program is in front"), "{:?}", h.panel());
    h.press("Shift");
    assert_eq!(key(&h), "Ctrl+Alt+Shift+H");
    h.press("Shift");
    h.press("Alt");
    assert_eq!(key(&h), "Ctrl+H");
    // Nothing that somebody types: it stays as it was, and says why.
    h.press("Ctrl");
    h.rest(2);
    assert_eq!(key(&h), "Ctrl+H");
    assert!(says(&h, "while somebody types"), "{:?}", h.panel());
    h.press("H");
    h.press_last("C");
    h.rest(2);
    assert_eq!(key(&h), "Ctrl+C");
    assert!(says(&h, "Most programs use Ctrl+C") && !says(&h, "while somebody types"), "{:?}", h.panel());
}

#[test]
fn whoever_uses_it_allows_the_windows_and_the_shortcuts() {
    let Some(mut h) = asks_windows() else { return };
    let said = text(&mut h, "Said");
    let says = |what: &str| json!({"do": "setProperty", "target": {"object": "named", "name": "Said"}, "property": "text", "value": what});
    // Keys no keyboard here has, and a window nobody has open.
    let close = json!({"do": "call", "call": "windowClose", "give": ["no window has such a title"]});
    button(
        &mut h,
        "Go",
        json!([{"event": "shortcut", "key": "^!+F21", "actions": [says("pressed")]}, {"event": "mouseUp", "actions": [close, says("= the result")]}]),
    );
    h.rest(2);
    h.press_any("\u{261d} Browse");
    let sees = |h: &Hand, words: &str| h.texts().iter().any(|(t, _)| t.contains(words));
    assert!(sees(&h, "bring windows of other programs to the front") && sees(&h, "It presses nothing in them"));
    assert!(sees(&h, "hear Ctrl+Alt+Shift+F21 while you use other programs") && sees(&h, "it never sees what you type"));
    h.press_any("Allow");
    let f21 = hs_runtime::shortcut::Shortcut::parse("^!+F21").unwrap();
    until(&mut h, "it is heard", |h| h.app.session.shortcuts.is_heard(f21));
    h.press_any("Go");
    assert_eq!(shown(&h, said), "false");
    h.app.connections.open = true;
    h.rest(3);
    assert!(sees(&h, "Ctrl+Alt+Shift+F21 (heard now)"), "{:?}", h.texts().into_iter().map(|(t, _)| t).collect::<Vec<_>>());
    h.app.connections.open = false;
    // Edited, it hears nothing.
    h.run("mode.set", json!({"mode": "edit"}));
    h.rest(2);
    assert!(!h.app.session.shortcuts.any());
}

#[test]
fn a_file_of_ones_own_calls_is_begun_shown_and_used() {
    let Some(mut h) = asks_windows() else { return };
    let dir = std::env::temp_dir().join(format!("hs-own-calls-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("calls.ahk");
    let said = text(&mut h, "Said");
    let go = button(&mut h, "Go", json!([]));
    h.run("logic.set", json!({"target": go, "script": "on mouseUp\n  put greet(\"you\") into text \"Said\"\nend mouseUp"}));
    let name = h.app.new_calls(&file).unwrap();
    assert_eq!(name, file.display().to_string(), "it is in no folder of the stack's");
    h.run("calls.set", json!({"file": name}));
    h.app.connections.open = true;
    h.rest(3);
    assert!(h.sees("greet(who)"), "{:?}", h.texts().into_iter().map(|(t, _)| t).collect::<Vec<_>>());
    h.app.connections.open = false;
    h.rest(2);
    h.press_any("\u{261d} Browse");
    assert!(h.sees("\u{2022} use its own calls, written in AutoHotkey") && h.sees(&file.display().to_string()));
    h.press_any("Allow");
    h.run("message.send", json!({"target": go, "message": "mouseUp"}));
    assert_eq!(shown(&h, said), "Hello you!");
    // One that is there is not written over.
    std::fs::write(&file, "mine() {\n}\n").unwrap();
    h.app.new_calls(&file).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine() {\n}\n");
    // AutoHotkey works in that folder, and leaves it with the stack.
    drop(h);
    std::fs::remove_dir_all(&dir).unwrap();
}
