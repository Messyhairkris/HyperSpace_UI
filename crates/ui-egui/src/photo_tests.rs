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

#[test]
#[ignore = "makes pictures to look at"]
fn photos_of_data() {
    let mut h = Hand::with_database();
    h.app.take_data_in(None);
    h.rest(4);
    h.photo("data-1-from");
    h.press_any("Click here and press Ctrl+V");
    let guests = "Guests of the summer party\n\nFirst name\tBorn\tPost code\tCosts\tComing\nAda\t1985-12-10\t01234\t48.50\tyes\nGrace\t1976-12-09\t90210\t1,250\tno\nTove\tin August\t00100\t0.30\tyes\nEdsger\t1980-05-11\t05611\t75\tyes\nHedy\t1984-11-09\t10115\t12\tno\nAlan\t1982-06-23\t70173\t9.99\tyes\nMary\t1987-08-30\t20095\t31\tyes\nIda\t1986-01-01\t80331\t44\tyes\nLin\t1983-02-02\t50667\t18\tno\nBo\t1981-03-03\t04109\t27\tyes\nCy\t1979-04-04\t01067\t5\tyes\n";
    h.frame(vec![egui::Event::Paste(guests.into())]);
    h.rest(6);
    h.photo("data-2-look");
    h.press_any("Take in 11 rows");
    h.rest(4);
    h.photo("data-3-taken");
    h.press_any("Show it on this card");
    h.rest(20);
    h.photo("data-4-shown");
    h.run("card.new", json!({}));
    h.run("card.rename", json!({"name": "Invitation"}));
    h.run("background.set", json!({"fill": "#fff6e8"}));
    h.app.each_row.open = true;
    h.rest(6);
    h.photo("rows-1-no-places");
    h.run("widget.add", json!({"kind": "text", "name": "Hello", "text": "Dear {{First name}},", "x": 80, "y": 80, "width": 640, "height": 70, "style": {"fontSize": 44, "font": "Georgia"}}));
    h.run("widget.add", json!({"kind": "text", "name": "Words", "text": "we would love to see you again.\nYour share is ${{Costs}}.\n{{Table}}", "x": 80, "y": 190, "width": 640, "height": 200, "style": {"fontSize": 26}}));
    h.rest(6);
    h.press_any("Next \u{25B6}");
    h.rest(3);
    h.photo("rows-2-second");
    h.press_any("Make 11 cards");
    h.rest(20);
    h.photo("rows-3-made");
}

#[test]
#[ignore = "makes pictures to look at"]
fn photos_of_charts() {
    let mut h = Hand::with_database();
    h.run("stack.set", json!({"name": "Charts"}));
    h.run("background.set", json!({"fill": "#f4f6fa"}));
    h.run("data.take", json!({"text": "Month,Sold,Left over\nJan,1200,300\nFeb,980,120\nMar,1450,80\nApr,1720,210\nMay,2100,260\nJun,1900,40\n", "table": "Lemonade"}));
    h.run(
        "data.take",
        json!({"text": "What,Spent\nRent,1250\nFood,486.5\nTravel,212\nPresents for the whole family,95\nBooks,48\n", "table": "Money"}),
    );
    let place = |x: f64, y: f64| json!({"x": x, "y": y, "width": 360, "height": 260});
    let show = |h: &mut Hand, table: &str, at: serde_json::Value, props: serde_json::Value| {
        let mut p = json!({"table": table, "as": "chart"});
        p.as_object_mut().unwrap().extend(at.as_object().unwrap().clone());
        let id = h.run("data.show", p)["id"].as_u64().unwrap();
        h.run("widget.set", json!({"id": id, "props": props, "style": {"fill": "#ffffff", "cornerRadius": 12, "fontSize": 13}}));
        id
    };
    show(&mut h, "Money", place(24.0, 24.0), json!({"shows": "bars"}));
    let lines = show(&mut h, "Lemonade", place(408.0, 24.0), json!({"shows": "line"}));
    show(&mut h, "Lemonade", place(24.0, 312.0), json!({"shows": "columns"}));
    let dark = h.run("widget.add", json!({"kind": "chart", "x": 408, "y": 312, "width": 360, "height": 260, "style": {"fill": "#1b2a3c", "textColor": "#e8edf4", "cornerRadius": 12, "fontSize": 13}}))["id"].as_u64().unwrap();
    h.run("widget.select", json!({"ids": [lines]}));
    h.rest(20);
    h.photo("chart-1-four");
    h.run("widget.select", json!({"ids": [dark]}));
    h.run("mode.set", json!({"mode": "browse"}));
    h.rest(10);
    // Over a point of the lines: above the name of its month.
    let mut may: Vec<egui::Rect> = h.texts().into_iter().filter(|(t, _)| t == "May").map(|(_, r)| r).collect();
    may.sort_by(|a, b| a.top().total_cmp(&b.top()));
    let at = may[0].center() - egui::vec2(0.0, 60.0);
    h.frame(vec![egui::Event::PointerMoved(at)]);
    h.rest(6);
    h.photo("chart-2-pointed-at");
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
