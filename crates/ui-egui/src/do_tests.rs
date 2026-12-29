//! *Do something* and *Write it instead*, used by hand (crate::hand): what is typed, picked and written is
//! what the object then does.

use egui::{Key, Modifiers, pos2};
use hs_doc::{Action, CardRef, ObjectRef, Rule};
use hs_engine::Session;
use serde_json::{Value, json};

use crate::band::Band;
use crate::hand::Hand;

const NONE: Modifiers = Modifiers::NONE;

/// The logic of a card with a Lighthouse, a Score and a Bell, the Bell selected; and a card called Map.
fn harbour() -> (Hand, u64) {
    let mut s = Session::untitled();
    let add = |s: &mut Session, name: &str, y: f64| {
        s.execute("widget.add", &json!({"kind": "text", "name": name, "x": 60, "y": y, "props": {"text": name}})).unwrap()["id"].as_u64().unwrap()
    };
    add(&mut s, "Lighthouse", 60.0);
    add(&mut s, "Score", 160.0);
    let bell = add(&mut s, "Bell", 260.0);
    s.execute("card.new", &json!({})).unwrap();
    s.execute("card.rename", &json!({"name": "Map"})).unwrap();
    s.execute("card.go", &json!({"to": "first"})).unwrap();
    s.file.media.insert("Fog horn.wav".into(), Vec::new());
    s.execute("widget.select", &json!({"ids": [bell]})).unwrap();
    let mut h = Hand::new(s);
    h.app.enter(Band::Logic);
    h.rest(4);
    (h, bell)
}

fn rules(h: &Hand, id: u64) -> Vec<Rule> {
    h.widget(id).logic.rules.clone()
}

fn actions(h: &Hand, id: u64) -> Vec<Action> {
    rules(h, id).into_iter().flat_map(|r| r.actions).collect()
}

fn give(h: &mut Hand, id: u64, actions: Value) {
    h.run("logic.set", json!({"target": id, "rules": [{"event": "mouseUp", "actions": actions}]}));
    h.rest(3);
}

fn named(name: &str) -> ObjectRef {
    ObjectRef::Named { name: name.into() }
}

#[test]
fn a_word_or_two_and_enter_make_a_rule() {
    let (mut h, bell) = harbour();
    let before = h.app.session.stack().clone();
    h.press("+ Do something");
    // Everything a rule can do, in groups, before anything is typed; what only this stack has is not listed.
    for (text, there) in [("Cards", true), ("Go to the next card", true), ("When clicked:", true), ("Hide Lighthouse", false)] {
        assert_eq!(!h.in_panel(text).is_empty(), there, "{text}: {:?}", h.panel());
    }
    // The box has the keys already.
    h.type_text("hide light");
    assert!(!h.in_panel("Hide Lighthouse").is_empty() && h.in_panel("Go to the next card").is_empty(), "{:?}", h.panel());
    h.key(Key::Enter, NONE);
    h.rest(4);
    let made = rules(&h, bell);
    assert_eq!((made.len(), made[0].event.as_str(), made[0].enabled), (1, "mouseUp", true));
    assert_eq!(made[0].actions, [Action::SetVisible { target: named("Lighthouse"), visible: false }]);
    // The search is done, the rule is there, and there is room for more.
    assert!(h.in_panel("Hide Lighthouse").is_empty() && h.in_panel("+ Rule").len() == 1 && h.in_panel("+ Do something").len() == 1);
    h.run("edit.undo", json!({}));
    assert!(*h.app.session.stack() == before, "one step back is all of it");
}

#[test]
fn what_is_picked_asks_at_once_for_what_it_needs() {
    let (mut h, bell) = harbour();
    h.press("+ Do something");
    h.type_text("dialog");
    h.key(Key::Enter, NONE);
    h.rest(3);
    // Straight on typing: the words go where they belong.
    h.type_text("Hello there");
    h.key(Key::Enter, NONE);
    h.rest(3);
    assert_eq!(actions(&h, bell), [Action::ShowMessage { text: "Hello there".into() }]);
    // One more for the same rule, after it.
    h.press("+ Do something");
    h.type_text("wait");
    h.key(Key::Enter, NONE);
    h.rest(3);
    h.retype("2.5");
    assert_eq!(actions(&h, bell)[1..], [Action::Wait { seconds: "2.5".into() }]);
    assert_eq!(rules(&h, bell).len(), 1);
    // And another rule.
    h.press("+ Rule");
    h.type_text("go to map");
    h.key(Key::Enter, NONE);
    h.rest(3);
    assert_eq!(rules(&h, bell)[1].actions, [Action::GoToCard { target: CardRef::Named { name: "Map".into() } }]);
}

#[test]
fn the_arrow_keys_the_pointer_and_esc() {
    let (mut h, bell) = harbour();
    h.press("+ Do something");
    h.key(Key::ArrowDown, NONE);
    h.key(Key::ArrowDown, NONE);
    h.key(Key::ArrowDown, NONE);
    h.key(Key::ArrowUp, NONE);
    h.key(Key::Enter, NONE);
    h.rest(3);
    assert_eq!(actions(&h, bell), [Action::GoToCard { target: CardRef::First }]);
    // Esc closes the search, and only that.
    h.press("+ Do something");
    h.type_text("beep");
    h.key(Key::Escape, NONE);
    h.rest(3);
    assert!(h.in_panel("Beep").is_empty() && h.app.session.selection.len() == 1, "{:?}", h.panel());
    assert_eq!(actions(&h, bell).len(), 1);
    // A click picks as well.
    h.press("+ Do something");
    h.type_text("fog");
    h.press("Play Fog horn");
    assert_eq!(actions(&h, bell)[1..], [Action::PlaySound { media: "Fog horn".into() }]);
    // A click somewhere else closes it, and does what it is a click on.
    h.press("+ Do something");
    h.type_text("wai");
    h.press("+ Script");
    assert!(h.in_panel("Wait").is_empty() && !h.in_panel("Script").is_empty(), "{:?}", h.panel());
    assert_eq!(actions(&h, bell).len(), 2);
}

#[test]
fn an_action_can_become_another() {
    let (mut h, bell) = harbour();
    give(&mut h, bell, json!([{"do": "goToCard", "target": {"card": "next"}}, {"do": "wait", "seconds": "3"}]));
    h.press("Go to card");
    h.type_text("beep");
    h.key(Key::Enter, NONE);
    h.rest(3);
    assert_eq!(actions(&h, bell), [Action::PlaySound { media: "beep".into() }, Action::Wait { seconds: "3".into() }]);
}

#[test]
fn what_the_stack_has_is_picked_from_a_list() {
    let (mut h, bell) = harbour();
    h.press("+ Do something");
    h.type_text("change score");
    h.key(Key::Enter, NONE);
    h.rest(3);
    h.type_text("10");
    h.key(Key::Enter, NONE);
    h.rest(3);
    let set = |of: ObjectRef, property: &str| Action::SetProperty { target: of, property: property.into(), value: "10".into() };
    assert_eq!(actions(&h, bell), [set(named("Score"), "text")]);
    // Another object, and another property of it, both by name.
    h.press("Pick");
    h.press_last("Lighthouse");
    assert_eq!(actions(&h, bell), [set(named("Lighthouse"), "text")]);
    h.press("Words");
    h.press_last("From the left");
    assert_eq!(actions(&h, bell), [set(named("Lighthouse"), "left")]);
    h.press("Pick");
    h.press_last("me");
    assert_eq!(actions(&h, bell), [set(ObjectRef::Me, "left")]);
    // One that is no property of every object is asked for by its name.
    h.press("From the left");
    h.press_last("another\u{2026}");
    assert_eq!(actions(&h, bell), [set(ObjectRef::Me, "")]);
    // A card, beside the ones next to this.
    give(&mut h, bell, json!([{"do": "goToCard", "target": {"card": "next"}}]));
    h.press("next");
    h.press_last("Map");
    assert_eq!(actions(&h, bell), [Action::GoToCard { target: CardRef::Named { name: "Map".into() } }]);
}

/// Puts `code` in the box where a rule is written.
fn write(h: &mut Hand, code: &str) {
    let above = h.in_panel("only if")[0];
    h.click_at(pos2(above.left() + 60.0, above.bottom() + 26.0), 1);
    h.key(Key::A, Modifiers::COMMAND);
    for (i, line) in code.lines().enumerate() {
        if i > 0 {
            h.key(Key::Enter, NONE);
        }
        h.type_text(line);
    }
    h.rest(2);
}

/// Somewhere in the panel where nothing is.
fn leave(h: &mut Hand) {
    h.click_at(pos2(h.size.x - 40.0, h.size.y - 60.0), 1);
    h.rest(3);
}

#[test]
fn the_same_rule_as_blocks_and_in_words() {
    let (mut h, bell) = harbour();
    give(&mut h, bell, json!([{"do": "goToCard", "target": {"card": "next"}}, {"do": "wait", "seconds": "2"}]));
    let mine = rules(&h, bell);
    h.press("Write it instead");
    assert!(h.panel().iter().any(|t| t == "go to the next card\nwait 2 seconds"), "{:?}", h.panel());
    assert!(h.in_panel("Go to card").is_empty() && h.in_panel("+ Do something").is_empty());
    assert_eq!(rules(&h, bell), mine, "looking at it changes nothing");
    // What is written becomes blocks, when blocks can say it.
    write(&mut h, "put \"Ding\" into field \"Score\"\nwait 1 seconds\nhide me");
    assert_eq!(rules(&h, bell), mine, "not while it is being typed");
    leave(&mut h);
    let ding = Action::SetProperty { target: named("Score"), property: "text".into(), value: "Ding".into() };
    let wait = Action::Wait { seconds: "1".into() };
    assert_eq!(actions(&h, bell), [ding, wait, Action::SetVisible { target: ObjectRef::Me, visible: false }]);
    h.press("Show as blocks");
    assert!(h.in_panel("Change").len() == 1 && h.in_panel("Wait").len() == 1 && h.in_panel("Show or hide").len() == 1, "{:?}", h.panel());
    // And stays a script when they cannot.
    h.press("Write it instead");
    let code = "repeat 3 times\nadd 1 to field \"Score\"\nend repeat";
    write(&mut h, code);
    leave(&mut h);
    assert_eq!(actions(&h, bell), [Action::Script { code: code.into() }]);
    h.press("Show as blocks");
    assert!(h.in_panel("Script").len() == 1 && h.panel().iter().any(|t| t == code), "{:?}", h.panel());
}

#[test]
fn what_is_written_wrongly_says_so_and_changes_nothing() {
    let (mut h, bell) = harbour();
    give(&mut h, bell, json!([{"do": "wait", "seconds": "2"}]));
    let mine = rules(&h, bell);
    h.press("Write it instead");
    write(&mut h, "wait 2 seconds\nput into");
    leave(&mut h);
    let wrong = |h: &Hand| h.panel().iter().any(|t| t.starts_with("Line 2: ") && t.contains("stays as it was"));
    assert!(wrong(&h), "{:?}", h.panel());
    assert_eq!(rules(&h, bell), mine);
    // The way back is closed until it is right, so that nothing typed is lost.
    h.press("Show as blocks");
    assert!(h.in_panel("+ Do something").is_empty() && wrong(&h));
    write(&mut h, "wait 3 seconds");
    assert!(!wrong(&h));
    leave(&mut h);
    assert_eq!(actions(&h, bell), [Action::Wait { seconds: "3".into() }]);
    // What somebody else makes of it, that the language has no words for, is shown as blocks; and stays that.
    give(&mut h, bell, json!([{"do": "httpRequest", "method": "POST", "url": "https://example.com", "body": "a"}]));
    h.press("Write it instead");
    assert!(h.in_panel("Show as blocks").is_empty() && h.app.status.contains("action 1 (Ask the web)"), "{}", h.app.status);
}

/// What an agent finds with `logic.can` is what the list has.
#[test]
fn a_card_and_the_stack_start_where_they_do() {
    let (mut h, _) = harbour();
    h.run("widget.select", json!({"ids": []}));
    for (title, event, opens) in [("The card itself", "openCard", "When the card opens:"), ("The whole stack", "startUp", "When the program starts:")]
    {
        h.press(title);
        h.rest(2);
        h.press_last("+ Do something");
        assert!(!h.in_panel(opens).is_empty(), "{:?}", h.panel());
        h.type_text("beep");
        h.key(Key::Enter, NONE);
        h.rest(4);
        let stack = h.app.session.stack();
        let logic = if event == "startUp" { &stack.logic } else { &stack.card(h.app.session.current).unwrap().logic };
        assert_eq!((logic.rules.len(), logic.rules[0].event.as_str()), (1, event), "{title}");
        assert_eq!(logic.rules[0].actions, [Action::PlaySound { media: "beep".into() }]);
        h.press(title);
    }
}
