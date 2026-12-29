//! Pictures of the editor for a person to look at, drawn without a window ([`Hand::photo`]). They are made only when asked for:
//! `cargo test -p hs-ui-egui --lib -- --ignored photos`; they go into `target/photos/hand`.

use serde_json::json;

use crate::hand::Hand;

fn example(name: &str) -> Hand {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(name);
    let mut s = hs_engine::Session::untitled();
    s.execute("file.open", &json!({"path": path})).unwrap();
    let mut h = Hand::new(s);
    h.rest(30);
    h
}

#[test]
#[ignore = "makes pictures to look at"]
fn photos_of_fonts() {
    let mut h = Hand::new(hs_engine::Session::untitled());
    let add = |h: &mut Hand, text: &str, y: f64, style: serde_json::Value| {
        h.run("widget.add", json!({"kind": "text", "text": text, "x": 60, "y": y, "width": 680, "height": 70, "style": style}))["id"]
            .as_u64()
            .unwrap()
    };
    let first = add(&mut h, "The Lantern of Gull Point", 60.0, json!({"font": "Georgia", "fontSize": 48, "fontWeight": 700}));
    add(&mut h, "Slanted, in the same font", 150.0, json!({"font": "Georgia", "fontSize": 30, "italic": true}));
    add(&mut h, "Comic Sans MS, underlined", 220.0, json!({"font": "Comic Sans MS", "fontSize": 30, "underline": true}));
    add(&mut h, "Impact has no bold letters of its own", 290.0, json!({"font": "Impact", "fontSize": 30, "fontWeight": 700}));
    add(&mut h, "Consolas 0123456789", 360.0, json!({"font": "Consolas", "fontSize": 30}));
    add(&mut h, "HyperSpace's own letters", 430.0, json!({"fontSize": 30}));
    h.run("widget.select", json!({"ids": [first]}));
    h.rest(12);
    h.photo("fonts-1-card");
    h.press("Georgia");
    h.rest(30);
    h.photo("fonts-2-list");
    h.type_text("com");
    h.rest(12);
    h.photo("fonts-3-typed");
    h.key(egui::Key::Escape, egui::Modifiers::NONE);
    h.run("widget.select", json!({"ids": []}));
    h.app.fonts.open = true;
    h.rest(12);
    h.photo("fonts-4-window");
}

#[test]
#[ignore = "makes pictures to look at"]
fn photos_of_what_is_wrong() {
    let mut h = example("agents/lemonade-summer.stack");
    h.photo("check-1-lemonade");
    let id = h.run("widget.prebuilt", json!({"kind": "button", "name": "Next", "x": 100, "y": 100}))["id"].as_u64().unwrap();
    h.run("logic.set", json!({"target": id, "script": "on mouseUp\n  put 1 into field \"Gone\"\nend mouseUp"}));
    h.run("widget.add", json!({"kind": "text", "name": "Pale", "text": "Hardly to be read", "x": 100, "y": 160, "width": 300, "height": 30, "style": {"textColor": "#e8e8e0", "fontSize": 18}}));
    h.run("widget.select", json!({"ids": [id]}));
    h.rest(30);
    h.photo("check-2-marks");
    h.app.checked.open = true;
    h.rest(4);
    h.press_any("Try everything");
    h.rest(4);
    h.photo("check-3-window");
}

#[test]
#[ignore = "makes pictures to look at"]
fn photos_of_asking() {
    let mut h = example("agents/lantern-of-gull-point.stack");
    h.app.enter(crate::band::Band::Plan);
    h.rest(6);
    h.photo("ask-1-plan");
    let card = h.app.session.stack().cards[0].name.clone();
    h.run("plan.ask", json!({"wish": "build", "words": "Make it a little darker"}));
    h.app.open_ask(1);
    h.rest(20);
    h.photo("ask-2-steps");
    let answer = json!({"ask": 1, "says": "A darker sky, and a word about the wind.", "parts": [
        {"title": "A darker sky", "says": "Night comes earlier in autumn.", "card": card, "run": [
            {"do": "widget.add", "with": {"kind": "text", "name": "Wind", "text": "The wind is rising.", "x": 350, "y": 690, "width": 400, "height": 40, "style": {"fontSize": 24, "textColor": "#ffffff"}}}
        ]},
        {"title": "A question", "says": "Should the keeper have a name?", "card": card}
    ]});
    let answer: hs_doc::ask::Answer = serde_json::from_value(answer).unwrap();
    hs_engine::asks::receive(&mut h.app.session, 1, answer).unwrap();
    h.app.open_ask(1);
    h.rest(20);
    h.photo("ask-3-answer");
}

#[test]
#[ignore = "makes pictures to look at"]
fn photos_of_questions() {
    let mut h = Hand::new(hs_engine::Session::untitled());
    let id = h.run("widget.prebuilt", json!({"kind": "button", "name": "Hello", "words": "Say hello", "x": 100, "y": 100}))["id"].as_u64().unwrap();
    h.run("widget.add", json!({"kind": "text", "name": "Name", "text": "", "x": 100, "y": 200, "width": 300, "height": 40}));
    let ask = json!({"do": "ask", "question": "What is your name?", "given": "Ada", "into": {"object": "named", "name": "Name"}});
    let sure = json!({"do": "script", "code": "answer \"Is that right?\" with \"Yes\" or \"No\""});
    h.run("logic.set", json!({"target": id, "rules": [{"event": "mouseUp", "actions": [ask, sure]}]}));
    h.run("widget.select", json!({"ids": [id]}));
    h.app.enter(crate::band::Band::Logic);
    h.rest(20);
    h.photo("ask-dialog-1-block");
    h.run("mode.set", json!({"mode": "browse"}));
    h.rest(3);
    h.press_any("Say hello");
    h.rest(12);
    h.photo("ask-dialog-2-box");
    h.key(egui::Key::Enter, egui::Modifiers::NONE);
    h.rest(12);
    h.photo("ask-dialog-3-choice");
}

/// Every card of the apps that agents made, as an agent sees them.
#[test]
#[ignore = "makes pictures to look at"]
fn photos_of_cards() {
    let h = example("agents/lantern-of-gull-point.stack");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/photos/hand");
    std::fs::create_dir_all(&dir).unwrap();
    for c in h.app.session.stack().cards.iter().take(3) {
        let png = crate::snapshot::picture(&h.app.session, hs_engine::Show::Card(c.id), 900.0).unwrap();
        std::fs::write(dir.join(format!("card-{}.png", c.id.0)), png).unwrap();
    }
}
