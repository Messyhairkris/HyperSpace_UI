//! Asking an agent about the plan, used by hand (crate::hand), with an agent that is another program: it has the
//! request as a file or as words, and the stack only as a copy.

use std::path::PathBuf;

use egui::Event;
use hs_doc::ask::Fate;
use hs_engine::Session;
use hs_engine::asks::letter;
use serde_json::{Value, json};

use crate::band::Band;
use crate::hand::Hand;

/// A stack with a planned button on its card, in the plan layer; saved in a folder of its own when `saved`.
fn planning(saved: Option<&str>) -> (Hand, PathBuf) {
    let mut s = Session::untitled();
    let mut run = |cmd: &str, p: Value| s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"));
    run("card.rename", json!({"name": "Start"}));
    run("plan.set", json!({"purpose": "The first thing people see"}));
    run(
        "plan.draw",
        json!({"what": "box", "x": 90, "y": 400, "width": 200, "height": 50, "name": "Begin", "is": "button", "behaviour": "The map slides in"}),
    );
    let dir = std::env::temp_dir().join(format!("hyperspace-ask-{}-{}", saved.unwrap_or("not"), std::process::id()));
    let path = dir.join("Lighthouse.stack");
    if saved.is_some() {
        std::fs::create_dir_all(&dir).unwrap();
        run("file.save", json!({"path": path}));
    }
    let mut h = Hand::new(s);
    h.app.enter(Band::Plan);
    h.rest(4);
    (h, path)
}

fn building() -> Value {
    json!({
        "says": "A map to go to, and a button that goes there.",
        "parts": [
            {"title": "The map", "says": "A card of its own.", "run": [
                {"do": "card.new", "as": "map"},
                {"do": "card.rename", "with": {"id": "$map", "name": "Map"}},
                {"do": "widget.add", "with": {"kind": "text", "name": "Heading", "props": {"text": "Where to?"}}}]},
            {"title": "Begin works", "card": "Start", "run": [
                {"do": "plan.make", "with": {"item": 1}, "as": "begin"},
                {"do": "logic.set", "with": {"target": "$begin", "rules": [
                    {"event": "mouseUp", "actions": [{"do": "goToCard", "target": {"card": "named", "name": "Map"}}]}]}}]},
            {"title": "Is it night?", "says": "The plan does not say.", "card": "Start"}
        ]
    })
}

fn fates(h: &Hand) -> Vec<Fate> {
    h.app.session.stack().asks[0].answer.iter().flat_map(|a| &a.parts).map(|p| p.fate).collect()
}

fn paste(h: &mut Hand, text: &str) {
    h.press_any("The whole answer, with any words round it");
    h.frame(vec![Event::Paste(text.into())]);
    h.rest(3);
}

fn sees_part(h: &Hand, text: &str) -> bool {
    h.texts().iter().any(|(t, _)| t.contains(text))
}

#[test]
fn an_agent_reads_the_request_beside_the_stack_and_its_answer_is_taken_part_by_part() {
    let (mut h, path) = planning(Some("folder"));
    h.size.y = 1500.0;
    h.press("Anything it should know, if you like");
    h.type_text("like a picture book");
    h.press("Build it");
    let l = letter(&path, 1);
    let request = std::fs::read_to_string(&l.request).unwrap();
    assert!(request.contains("like a picture book") && request.contains("The map slides in"), "{request}");
    h.press_any("Copy");
    assert_eq!(h.copied, format!("Read \"{}\" and do what it asks.", l.request.display()));

    // The first try does not work, and the agent is told why where it can read it.
    std::fs::write(&l.answer, r#"{"says": "", "parts": [{"title": "Paint", "run": [{"do": "widget.paint"}]}]}"#).unwrap();
    h.app.look_for_answers();
    h.rest(2);
    assert!(h.sees("That answer does not work yet. The agent can put this right:"));
    assert!(std::fs::read_to_string(&l.trouble).unwrap().contains("widget.paint"));
    std::fs::write(&l.answer, building().to_string()).unwrap();
    h.app.look_for_answers();
    h.rest(3);
    assert!(!l.trouble.exists());

    // It is read, and nothing has happened.
    let all = || h.texts().into_iter().map(|(t, _)| t).collect::<Vec<_>>();
    assert!(h.sees("A map to go to, and a button that goes there.") && h.sees("The map") && h.sees("Is it night?"), "{:?}", all());
    assert!(sees_part(&h, "go to card \"Map\"") && h.sees("Map, as it would be"));
    assert!(h.sees("It goes on from \u{201c}The map\u{201d}: take that first.") || fates(&h) == [Fate::Waiting; 3]);
    assert_eq!(h.app.session.stack().cards.len(), 1);

    h.press_any("Take it");
    assert_eq!((fates(&h), h.app.session.stack().cards.len()), (vec![Fate::Taken, Fate::Waiting, Fate::Waiting], 2));
    h.press_any("Take it");
    let start = &h.app.session.stack().cards[0];
    assert!(start.plan.sheet.is_empty() && start.widgets.iter().any(|w| w.name == "Begin" && w.logic.rules[0].enabled));
    // One step each: Undo puts the button back into the plan, and the part back into the answer.
    h.press_any("Undo");
    assert_eq!((fates(&h)[1], h.app.session.stack().cards[0].plan.sheet.len()), (Fate::Waiting, 1));
    h.press_any("Leave it");
    assert_eq!(fates(&h), [Fate::Taken, Fate::Left, Fate::Waiting]);
    h.press_any("Put it back");
    h.press_any("Take it");
    h.press_any("Keep it as a note");
    assert_eq!(
        (fates(&h), h.app.session.stack().cards[0].plan.sheet[0].text.as_str()),
        (vec![Fate::Taken; 3], "Is it night?\nThe plan does not say.")
    );

    h.press_any("Done with it");
    assert!(h.app.session.stack().asks.is_empty() && h.app.asking.open.is_none());
    assert!(!l.request.exists() && !l.request.parent().unwrap().exists());
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn a_request_goes_by_the_clipboard_and_its_answer_comes_back_by_it() {
    let (mut h, _) = planning(None);
    h.press("all cards");
    h.press("Fill in what is missing");
    assert!(h.app.session.stack().asks[0].cards.is_empty() && h.sees("About all cards"));
    h.press_any("Copy the request");
    assert!(h.copied.starts_with("# Fill in what is missing") && h.copied.contains("the person copies it into HyperSpace"));

    paste(&mut h, "I would rather not");
    assert!(sees_part(&h, "there is no answer in it"));
    h.press_any("Copy what is wrong");
    assert!(h.copied.contains("there is no answer in it"));
    h.press_any("I would rather not");
    h.key(egui::Key::A, egui::Modifiers::COMMAND);
    // An agent talks round its answer.
    let answer = json!({"ask": 1, "parts": [{"title": "Begin", "card": "Start", "run": [
        {"do": "plan.change", "with": {"item": 1, "purpose": "Starts the story"}}, {"do": "plan.lead", "with": {"item": 1, "new": "Map"}}]}]});
    h.frame(vec![Event::Paste(format!("Here you are:\n```json\n{answer}\n```\nTell me what you think {{of it}}."))]);
    h.rest(3);
    assert!(sees_part(&h, "What it is for: \u{201c}Starts the story\u{201d}"), "{:?}", h.texts().iter().map(|(t, _)| t).collect::<Vec<_>>());
    h.press_any("Take it");
    let stack = h.app.session.stack();
    assert_eq!((stack.cards[0].plan.item(1).unwrap().purpose.as_str(), stack.cards.len()), ("Starts the story", 2));
}

#[test]
fn a_part_that_does_not_fit_any_more_says_so() {
    let (mut h, _) = planning(None);
    h.press("Build it");
    paste(&mut h, &building().to_string());
    h.run("plan.erase", json!({"items": [1]}));
    assert!(sees_part(&h, "It does not fit any more: step 1 (plan.make)"), "{:?}", h.texts().iter().map(|(t, _)| t).collect::<Vec<_>>());
    // Another stack is opened: the window of this one closes.
    h.app.session.replace_file(Session::untitled().file, None);
    h.app.after_replace();
    h.rest(2);
    assert!(h.app.asking.open.is_none() && !h.sees("Begin works"));
}
