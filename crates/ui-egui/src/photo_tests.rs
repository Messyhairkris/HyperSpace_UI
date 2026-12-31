//! Pictures of the editor for a person to look at, drawn without a window ([`Hand::photo`]). They are made only when asked for:
//! `cargo test -p hs-ui-egui --lib -- --ignored photos`; they go into `target/photos/hand`.

use hs_doc::WidgetId;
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
fn photos_of_notes() {
    let mut h = example("agents/lemonade-summer.stack");
    let card = h.app.windows.card.unwrap();
    let zoom = h.app.zoom;
    let ids: Vec<(u64, String, hs_geom::Rect)> =
        h.app.session.stack().cards[0].widgets.iter().map(|w| (w.id.0, w.name.clone(), w.frame)).filter(|w| w.2.height() < 200.0).collect();
    h.key(egui::Key::N, egui::Modifiers::NONE);
    let to = |r: hs_geom::Rect| card.min + egui::vec2(r.center().x as f32, r.center().y as f32) * zoom;
    h.frame(vec![egui::Event::PointerMoved(to(ids[0].2))]);
    h.rest(3);
    h.photo("notes-1-tool");
    for ((_, _, r), words) in ids.iter().zip(["Larger, and a bit more fun", "Say it in fewer words"]) {
        h.click_at(to(*r), 1);
        h.type_text(words);
        h.rest(3);
        h.photo("notes-2-writing");
        h.key(egui::Key::Enter, egui::Modifiers::NONE);
    }
    h.key(egui::Key::V, egui::Modifiers::NONE);
    h.run("note.pin", json!({"text": "The sun could be up here", "x": 700, "y": 60}));
    h.run("note.change", json!({"note": 2, "reply": "Shall the price go as well?"}));
    h.rest(3);
    h.photo("notes-3-pinned");
    let at = h.app.session.current;
    let png = crate::snapshot::picture(&h.app.session, hs_engine::Show::Noted(at), 900.0).unwrap();
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/photos/hand/notes-6-for-an-agent.png"), png).unwrap();
    // Without a file it is not put beside the example.
    h.app.session.path = None;
    h.press("Do what my notes say");
    // The example has requests of its own from when it was made.
    let n = h.app.session.stack().asks.last().unwrap().n;
    let answer = json!({"ask": n, "says": "A larger title and a sun.", "parts": [
        {"title": "A larger title", "says": "Half as large again, and yellow.", "notes": [1], "run": [
            {"do": "widget.scale", "with": {"id": ids[0].0, "by": 1.2}}]},
        {"title": "Fewer words", "says": "Which part of it matters most to you?", "notes": [2]},
        {"title": "A sun", "notes": [3], "run": [
            {"do": "widget.add", "with": {"kind": "ellipse", "name": "Sun", "x": 680, "y": 30, "width": 80, "height": 80, "style": {"fill": "#ffd24d"}}}]}
    ]});
    let answer: hs_doc::ask::Answer = serde_json::from_value(answer).unwrap();
    hs_engine::asks::receive(&mut h.app.session, n, answer).unwrap();
    h.app.open_ask(n);
    h.rest(20);
    h.photo("notes-4-answer");
    h.press_any("Take it");
    h.rest(6);
    h.photo("notes-5-taken");
    // Notes as a person writes them, as an agent sees them.
    let mut h = example("agents/split-the-bill.stack");
    h.run("note.pin", json!({"text": "I want buttons for 10, 15 and 20 percent as well", "on": "TipSlider", "x": 250, "y": 326}));
    h.run("note.pin", json!({"text": "When it is 1 it should say Only you", "on": "PeopleCount", "x": 215, "y": 418}));
    h.run("note.pin", json!({"text": "Which currency is this?", "on": "PerPersonAmount", "x": 125, "y": 100}));
    h.run("note.pin", json!({"text": "A button that clears everything", "x": 187, "y": 620}));
    let at = h.app.session.current;
    let png = crate::snapshot::picture(&h.app.session, hs_engine::Show::Noted(at), 1000.0).unwrap();
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/photos/hand/notes-7-bill.png"), png).unwrap();
}

#[cfg(windows)]
#[test]
#[ignore = "makes pictures to look at, and starts programs of Windows"]
fn photos_of_connections() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/computer.toolstack");
    let mut s = hs_engine::Session::untitled();
    s.set_host_factory(hs_host_desktop::factory);
    s.execute("file.open", &json!({"path": path})).unwrap();
    s.path = None;
    let mut h = Hand::new(s);
    let listens = |h: &mut Hand, seconds: f64| {
        let begun = std::time::Instant::now();
        while begun.elapsed().as_secs_f64() < seconds {
            std::thread::sleep(std::time::Duration::from_millis(20));
            h.rest(1);
        }
    };
    h.app.ask_permissions = true;
    h.rest(4);
    h.photo("con-1-asked");
    h.press_any("Allow");
    h.run("mode.set", json!({"mode": "browse"}));
    listens(&mut h, 3.0);
    h.photo("con-2-table");
    h.run("card.go", json!({"to": "Is it there?"}));
    h.run("connection.start", json!({"name": "Ping"}));
    listens(&mut h, 3.5);
    h.photo("con-3-ping");
    h.app.connections.open = true;
    h.rest(4);
    h.photo("con-4-window");
    h.app.connections.open = false;
    h.run("mode.set", json!({"mode": "edit"}));
    let ask = h.app.session.stack().cards[1].widgets.iter().find(|w| w.name == "Ask").unwrap().id;
    h.app.session.selection = vec![ask];
    h.app.band = crate::band::Band::Logic;
    h.rest(4);
    h.photo("con-5-logic");
    h.press("+ Do something");
    h.type_text("program");
    h.rest(3);
    h.photo("con-6-search");
    h.key(egui::Key::Escape, egui::Modifiers::NONE);
    h.app.browse.permissions_open = true;
    h.rest(4);
    h.photo("con-7-permissions");
    // What is open: asked while the program this is runs, and the question for one of the two things there are.
    if h.app.session.host.can_call() {
        h.app.browse.permissions_open = false;
        h.run("card.go", json!({"to": "What is open"}));
        h.run("mode.set", json!({"mode": "browse"}));
        let field = h.app.session.stack().cards[3].widgets.iter().find(|w| w.name == "Program").unwrap().id;
        let me = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned();
        h.run("browse.set", json!({"id": field.0, "value": me}));
        listens(&mut h, 1.3);
        // Not the title of whatever the person has in front.
        let front = h.app.session.stack().cards[3].widgets.iter().find(|w| w.name == "Front").unwrap().id;
        h.run("browse.set", json!({"id": front.0, "value": "Letter to Ada - Notepad"}));
        h.rest(2);
        h.photo("con-11-open");
        h.run("mode.set", json!({"mode": "edit"}));
        let tell = h.app.session.stack().cards[3].widgets.iter().find(|w| w.name == "Tell me").unwrap().id;
        h.app.session.selection = vec![tell];
        h.app.band = crate::band::Band::Logic;
        h.rest(4);
        h.photo("con-12-wait-until");
        h.press("+ Do something");
        h.type_text("other programs");
        h.rest(3);
        h.photo("con-13-search");
        h.key(egui::Key::Escape, egui::Modifiers::NONE);
        let dir = std::env::temp_dir().join(format!("hs-photo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let name = h.app.new_calls(&dir.join("calls.ahk")).unwrap();
        h.run("calls.set", json!({"file": name}));
        h.app.connections.open = true;
        h.rest(4);
        h.photo("con-14-own-calls");
        h.app.connections.open = false;
        h.app.session.forbid_calls(hs_engine::calls::Kind::Look);
        h.app.start_browsing();
        h.rest(3);
        h.photo("con-15-asked-before");
        std::fs::remove_dir_all(&dir).unwrap();
        h.press_any("Not now");
        // Other windows: the card, a rule for a shortcut, and what is looked for by its words.
        h.run("card.go", json!({"to": "Other windows"}));
        h.app.enter(crate::band::Band::Design);
        h.rest(12);
        h.photo("con-16-other-windows");
        h.run("widget.select", json!({"ids": []}));
        h.app.enter(crate::band::Band::Logic);
        h.rest(12);
        h.photo("con-17-shortcut");
        let left = h.app.session.stack().cards[4].widgets.iter().find(|w| w.name == "Left half").unwrap().id;
        h.run("widget.select", json!({"ids": [left]}));
        h.rest(12);
        h.photo("con-18-part-of-the-screen");
        h.press("+ Do something");
        h.type_text("window");
        h.rest(3);
        h.photo("con-19-search");
        h.key(egui::Key::Escape, egui::Modifiers::NONE);
    }
    // One that only plays, and one program asked about when it is first wanted.
    let mut h = Hand::with_database();
    h.app.connections.open = true;
    h.rest(4);
    h.photo("con-8-only-plays");
    h.app.session.work_with_computer(true);
    h.run("connection.set", json!({"name": "Count", "command": "python \"tools\\count words.py\" {{Folder}}"}));
    h.run("connection.set", json!({"name": "Shell", "command": "powershell -Command {{Line}}"}));
    h.run("widget.add", json!({"kind": "field", "name": "Line", "x": 40, "y": 40, "props": {"text": "Get-Date"}}));
    h.press_any("\u{25b6} Start");
    h.rest(3);
    h.photo("con-9-window-of-two");
    h.run("connection.start", json!({"name": "Shell"}));
    h.rest(3);
    h.photo("con-10-question");
    for tool in [false, true] {
        let icon = crate::permissions::icon(tool);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/photos/hand");
        let file = std::fs::File::create(dir.join(format!("con-icon-{tool}.png"))).unwrap();
        craft_png::write_8bit(file, icon.width, icon.height, craft_png::Layout::Rgba, &icon.rgba).unwrap();
    }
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
fn photos_of_a_pdf() {
    let mut h = Hand::with_database();
    h.app.session.reader = Some(hs_pdf::read::tables);
    let path = crate::hand::price_list("Price list May", 34);
    h.app.take_data_in(Some(path.clone()));
    h.rest(6);
    h.photo("pdf-1-look");
    std::fs::remove_file(path).unwrap();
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
fn photos_of_windows() {
    let mut h = Hand::new(hs_engine::Session::untitled());
    h.run("background.set", json!({"fill": "#eef3f7"}));
    let text = |name: &str, words: &str, x: f64, y: f64, w: f64, size: f64| json!({"kind": "text", "name": name, "text": words, "x": x, "y": y, "width": w, "height": size * 1.6, "style": {"fontSize": size, "textColor": "#20303f"}});
    h.run("widget.add", text("Title", "The bakery round the corner", 40.0, 90.0, 600.0, 34.0));
    h.run("widget.add", text("Words", "Fresh bread every morning from seven.", 40.0, 150.0, 600.0, 18.0));
    let button = |h: &mut Hand, name: &str, x: f64, opens: Option<&str>| {
        let rules =
            opens.map_or(json!([]), |w| json!([{"event": "mouseUp", "actions": [{"do": "openWindow", "window": {"object": "named", "name": w}}]}]));
        h.run("widget.prebuilt", json!({"kind": "button", "name": name, "words": name, "x": x, "y": 24, "width": 110, "height": 36, "style": {"fill": "#1f5f8b", "textColor": "#ffffff", "cornerRadius": 8}, "rules": rules}))["id"].as_u64().unwrap()
    };
    button(&mut h, "Menu", 40.0, Some("Main menu"));
    button(&mut h, "Bread", 170.0, Some("Kinds"));
    button(&mut h, "Order", 300.0, None);
    // Drawn by hand, and asked about.
    h.key(egui::Key::F, egui::Modifiers::NONE);
    let card = h.app.windows.card.unwrap().min;
    h.drag(card + egui::vec2(250.0, 220.0), card + egui::vec2(570.0, 420.0));
    h.rest(3);
    h.photo("window-1-question");
    h.press_any("Pop-up");
    h.rest(3);
    let pop = h.app.session.selection[0].0;
    h.run("widget.set", json!({"id": pop, "name": "Sure", "style": {"fill": "#ffffff", "cornerRadius": 14, "shadows": [{"color": "#00000040", "x": 0, "y": 6, "blur": 24, "spread": 0}]}}));
    let inside = |h: &mut Hand, parent: u64, mut p: serde_json::Value| {
        p["parent"] = json!(parent);
        h.run("widget.add", p);
    };
    inside(&mut h, pop, text("Ask", "Shall we keep two loaves for you?", 24.0, 40.0, 280.0, 18.0));
    h.run("widget.select", json!({"ids": [pop]}));
    h.rest(4);
    h.photo("window-2-working-on-it");
    let kinds = h.run("widget.add", json!({"kind": "frame", "name": "Kinds", "x": 400, "y": 300, "width": 170, "height": 130, "window": "dropdown", "style": {"fill": "#ffffff", "stroke": "#c3ccd6", "cornerRadius": 8}}))["id"].as_u64().unwrap();
    for (i, words) in ["Rye", "Wheat", "Seeds"].iter().enumerate() {
        inside(&mut h, kinds, text(words, words, 14.0, 12.0 + 36.0 * i as f64, 140.0, 17.0));
    }
    let side = h.run(
        "widget.add",
        json!({"kind": "frame", "name": "Main menu", "x": 0, "y": 0, "width": 220, "height": 300, "window": "side", "style": {"fill": "#1f3447"}}),
    )["id"]
        .as_u64()
        .unwrap();
    for (i, words) in ["Home", "Our bread", "Find us"].iter().enumerate() {
        inside(
            &mut h,
            side,
            json!({"kind": "text", "name": words, "text": words, "x": 24, "y": 40 + 44 * i, "width": 170, "height": 30, "style": {"fontSize": 20, "textColor": "#ffffff"}}),
        );
    }
    h.run("widget.select", json!({"ids": [side]}));
    h.rest(4);
    h.photo("window-3-side-panel");
    h.run("widget.select", json!({"ids": []}));
    h.run("mode.set", json!({"mode": "browse"}));
    h.rest(3);
    h.press_any("Bread");
    h.rest(6);
    h.photo("window-4-dropdown-in-use");
    h.key(egui::Key::Escape, egui::Modifiers::NONE);
    h.rest(2);
    let at = h.texts().into_iter().find(|(t, _)| t == "Menu").unwrap().1.center();
    h.click_at(at, 1);
    h.photo("window-5-coming-in");
    h.rest(6);
    h.photo("window-6-side-in-use");
    // What an agent sees of it.
    let png = crate::snapshot::picture(&h.app.session, hs_engine::Show::Window(h.app.session.current, WidgetId(pop)), 800.0).unwrap();
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/photos/hand/window-7-for-an-agent.png"), png).unwrap();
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

/// An agent of one's own is started on a request, and works a program into a card. `HS_AGENT` is its command, as somebody
/// types it into the window; without it there is nothing to try.
#[cfg(windows)]
#[test]
#[ignore = "starts the agent in HS_AGENT, which costs something"]
fn an_agent_of_ones_own_builds_a_front_end() {
    let Ok(command) = std::env::var("HS_AGENT") else { return };
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/agent-try");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = std::path::PathBuf::from(dir.canonicalize().unwrap().to_string_lossy().trim_start_matches(r"\\?\").to_string());
    std::fs::write(dir.join("story.txt"), "one two three\nfour five\n").unwrap();
    let script = "import collections, sys\nwords = open(sys.argv[1], encoding='utf-8').read().split()\nprint(len(words), 'words')\nfor w, n in collections.Counter(w.lower() for w in words).most_common(5):\n    print(w, n)\n";
    std::fs::write(dir.join("count_words.py"), script).unwrap();
    let mut h = Hand::with_database();
    h.app.session.work_with_computer(true);
    h.run("stack.set", json!({"name": "Word counter", "width": 700, "height": 500}));
    h.run("file.save", json!({"path": dir.join("Word counter.toolstack")}));
    h.run("connection.set", json!({"name": "Count words", "command": "python count_words.py {{File}}"}));
    h.run("card.rename", json!({"name": "Count"}));
    let plan = json!({"target": "card", "purpose": "Counts the words of a text file", "behaviour":
        "You type the name of a file into a field called File (story.txt is in it at first) and press a button called Count. The program Count words does the counting. While it works the button says Counting. What it says is shown in a text called Result. When it goes wrong, Result says why in red, and the button can be pressed again."});
    h.run("plan.set", plan);
    h.app.ask(hs_doc::ask::Wish::Build, false);
    h.rest(4);
    let n = h.app.session.stack().asks.last().unwrap().n;
    h.app.asking.command = Some(command);
    h.rest(2);
    let mut tries = 0;
    let begun = std::time::Instant::now();
    while h.app.session.stack().asks.last().unwrap().answer.is_none() {
        let idle = h.app.asking.sent.get(&n).is_none_or(|s| s.ended());
        if idle && tries < 3 {
            h.app.look_for_answers();
            h.rest(3);
            if h.app.session.stack().asks.last().unwrap().answer.is_some() {
                break;
            }
            println!("start {tries}: {:?}", h.app.asking.trouble.get(&n));
            h.press_any("Start it");
            tries += 1;
        }
        assert!(begun.elapsed().as_secs() < 900 && (tries < 3 || !idle), "{}: {:?}", h.app.status, h.app.asking.trouble);
        std::thread::sleep(std::time::Duration::from_millis(250));
        h.rest(1);
        if tries == 1 && (3..4).contains(&begun.elapsed().as_secs()) {
            h.photo("agent-1-at-work");
        }
    }
    println!("answered after {} s, {tries} started", begun.elapsed().as_secs());
    h.rest(20);
    h.photo("agent-2-answer");
    let parts = h.app.session.stack().asks.last().unwrap().answer.as_ref().unwrap().parts.len();
    for i in 0..parts {
        println!("part {i}: {:?}", h.app.session.execute("plan.take", &json!({"ask": n, "part": i})).map_err(|e| e.to_string()));
    }
    h.app.asking.open = None;
    let check = h.run("stack.check", json!({}));
    println!("problems {}, warnings {}", check["problems"], check["warnings"]);
    // Used as a person would, with the real program.
    h.app.session.allow_program("Count words").unwrap();
    h.run("mode.set", json!({"mode": "browse"}));
    let of = |h: &Hand, name: &str| hs_engine::cmd::browse::object_named(&h.app.session, name).unwrap_or_else(|| panic!("no {name}"));
    let value = |h: &Hand, name: &str| {
        let s = &h.app.session;
        s.stack().widget_value(s.current, of(h, name), "text").as_text()
    };
    for (file, expected) in [("story.txt", "5 words"), ("nowhere.txt", "nowhere.txt")] {
        let (field, button) = (of(&h, "File"), of(&h, "Count"));
        h.run("browse.set", json!({"id": field.0, "value": file}));
        h.run("message.send", json!({"target": button.0, "message": "mouseUp"}));
        let t = std::time::Instant::now();
        while !value(&h, "Result").contains(expected) && t.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(30));
            h.rest(1);
        }
        h.rest(3);
        println!("{file}: {:?}; status {:?}", value(&h, "Result"), h.app.status);
        h.photo(&format!("agent-3-{}", file.trim_end_matches(".txt")));
        assert!(value(&h, "Result").contains(expected), "{file}");
    }
    h.run("mode.set", json!({"mode": "edit"}));
    h.run("file.save", json!({}));
}
