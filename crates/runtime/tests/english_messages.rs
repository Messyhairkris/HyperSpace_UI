//! Keys, timers, the stack's own messages, Send, Wait and Move in plain English: what was added
//! beside the Crew's grammar (tests/english.rs and english_crew.rs hold that to its contract).

#![allow(clippy::unwrap_used)] // in the helpers, which clippy does not count as tests

use hs_runtime::english::{Act, When, parse_when};

fn when(sentence: &str) -> (String, When) {
    let parsed = parse_when(sentence);
    assert!(parsed.is_ok(), "{sentence}: {parsed:?}");
    let (rule, when) = parsed.unwrap();
    assert_eq!(rule.object, None, "{sentence}");
    (rule.event, when)
}

fn acts(actions: &str) -> Vec<Act> {
    let parsed = parse_when(&format!("When the card opens, {actions}"));
    assert!(parsed.is_ok(), "{actions}: {parsed:?}");
    parsed.unwrap().0.actions
}

#[test]
fn keys() {
    for (sentence, event, key) in [
        ("When the space key is pressed, beep", "keyDown", "Space"),
        ("When the Space bar is pressed, beep", "keyDown", "Space"),
        ("When the left arrow key is pressed, beep", "keyDown", "Left"),
        ("When the Right arrow is pressed, beep", "keyDown", "Right"),
        ("When the A key is released, beep", "keyUp", "A"),
        ("When a key is pressed, beep", "keyDown", ""),
        ("When any key is pressed, beep", "keyDown", ""),
        ("When I press the Enter key, beep", "keyDown", "Enter"),
        ("when i press q then beep", "keyDown", "Q"),
        ("When I release Escape, beep", "keyUp", "Escape"),
    ] {
        assert_eq!(when(sentence), (event.to_string(), When { key: key.into(), every: 0.0 }), "{sentence}");
    }
    // Pressing an object is still a click, and a key nobody makes is not understood.
    assert_eq!(parse_when("When the Space button is pressed, beep").unwrap().0.event, "mouseUp");
    assert!(parse_when("When the banana key is pressed, beep").is_err());
}

#[test]
fn timers() {
    for (sentence, every) in [
        ("Every 5 seconds, beep", 5.0),
        ("Every second, beep", 1.0),
        ("Every 0.5 seconds, beep", 0.5),
        ("Every two minutes, beep", 120.0),
        ("On every minute then beep", 60.0),
    ] {
        assert_eq!(when(sentence), ("timer".to_string(), When { key: String::new(), every }), "{sentence}");
    }
    assert_eq!(when("Every tick, beep").0, "tick");
    assert!(parse_when("Every 0 seconds, beep").is_err());
}

#[test]
fn messages_heard_and_sent() {
    for sentence in [
        "When I hear \"Ball kicked\", beep",
        "When I hear Ball kicked, beep",
        "When I receive the message \"Ball kicked\", beep",
        "When I hear message Ball kicked then beep",
    ] {
        assert_eq!(when(sentence), ("Ball kicked".to_string(), When::default()), "{sentence}");
    }
    assert!(parse_when("When I hear , beep").is_err());
    let send = |to: Option<&str>| vec![Act::Send { message: "Ball kicked".into(), to: to.map(str::to_string) }];
    for all in ["send \"Ball kicked\"", "send Ball kicked to everyone", "broadcast the message Ball kicked"] {
        assert_eq!(acts(all), send(None), "{all}");
    }
    assert_eq!(acts("send \"Ball kicked\" to the Cat image"), send(Some("Cat")));
    assert_eq!(acts("send Ball kicked to \"Big Cat\""), send(Some("Big Cat")));
    assert!(parse_when("When the card opens, send").is_err());
}

#[test]
fn waiting_and_moving() {
    assert_eq!(acts("hide the Ball, wait 2 seconds, show the Ball")[1], Act::Wait("2".into()));
    assert_eq!(acts("wait for 0.5 seconds"), vec![Act::Wait("0.5".into())]);
    assert_eq!(acts("wait a minute"), vec![Act::Wait("60".into())]);
    let moved = |object: &str, property: &str, value: &str| vec![Act::Set { object: object.into(), property: property.into(), value: value.into() }];
    assert_eq!(acts("move the Boat right by 10"), moved("Boat", "left", "= the left of widget \"Boat\" + 10"));
    assert_eq!(acts("move me up 5 pixels"), moved("me", "top", "= the top of me - 5"));
    assert_eq!(acts("move \"Left door\" left by 2.5"), moved("Left door", "left", "= the left of widget \"Left door\" - 2.5"));
    for bad in ["wait", "wait for it", "move the Boat", "move the Boat right by lots"] {
        assert!(parse_when(&format!("When the card opens, {bad}")).is_err(), "{bad}");
    }
}
