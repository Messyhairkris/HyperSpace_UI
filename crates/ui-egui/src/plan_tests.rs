//! The planning layer, used by hand (crate::hand): drawing on a card's sheet, writing about it, making the real
//! thing of a box, and the map of the cards.

use egui::{Key, Modifiers, Pos2, vec2};
use hs_doc::{Item, Role, Sketched, Thing, TransitionKind, WidgetId};
use hs_engine::Session;
use serde_json::{Value, json};

use crate::band::Band;
use crate::hand::Hand;
use crate::sheet::PlanTool;

const NONE: Modifiers = Modifiers::NONE;

/// The plan of Card 1, 800 by 600, with a Lamp on it; and a card called Map.
fn planning() -> (Hand, u64) {
    let mut s = Session::untitled();
    s.execute("stack.set", &json!({"cardWidth": 800, "cardHeight": 600})).unwrap();
    let lamp = s.execute("widget.add", &json!({"kind": "rectangle", "name": "Lamp", "x": 600, "y": 400, "width": 100, "height": 80})).unwrap();
    s.execute("card.new", &json!({})).unwrap();
    s.execute("card.rename", &json!({"name": "Map"})).unwrap();
    s.execute("card.go", &json!({"to": "first"})).unwrap();
    s.execute("widget.select", &json!({"ids": []})).unwrap();
    let mut h = Hand::new(s);
    h.app.enter(Band::Plan);
    h.rest(4);
    (h, lamp["id"].as_u64().unwrap())
}

/// Where the point (`x`, `y`) of the card shows. The card's name is written just over its corner.
fn at(h: &Hand, x: f32, y: f32) -> Pos2 {
    let name = h.texts().into_iter().find(|(t, r)| t.starts_with("Card 1 ·") && r.left() > 200.0).expect("the card's name").1;
    name.left_bottom() + vec2(0.0, 6.0) + vec2(x, y) * h.app.zoom
}

fn drag(h: &mut Hand, from: (f32, f32), to: (f32, f32)) {
    let (from, to) = (at(h, from.0, from.1), at(h, to.0, to.1));
    h.drag(from, to);
}

fn click(h: &mut Hand, (x, y): (f32, f32), times: usize) {
    let at = at(h, x, y);
    h.click_at(at, times);
    h.rest(3);
}

fn sheet(h: &Hand) -> Vec<Item> {
    h.app.session.stack().cards[0].plan.sheet.clone()
}

/// Whether it is about where it was drawn: where the card begins is known from its name, to a few units.
fn near(i: &Item, [x0, y0, x1, y1]: [f64; 4]) -> bool {
    [(i.frame.x0, x0), (i.frame.y0, y0), (i.frame.x1, x1), (i.frame.y1, y1)].iter().all(|(a, b)| (a - b).abs() < 5.0)
}

#[test]
fn a_box_is_drawn_named_and_made() {
    let (mut h, _) = planning();
    h.key(Key::B, NONE);
    drag(&mut h, (100.0, 100.0), (320.0, 150.0));
    let all = sheet(&h);
    assert!(all.len() == 1 && all[0].what == Sketched::Box && near(&all[0], [100.0, 100.0, 320.0, 150.0]), "{all:?}");
    // It asks for its name at once, and shows it as it is typed.
    h.type_text("Begin");
    assert!(h.texts().iter().any(|(t, r)| t == "Begin" && r.right() < 1100.0), "{:?}", h.texts());
    h.key(Key::Enter, NONE);
    h.press("Not sure yet");
    h.press_last("Button");
    let purpose = h.in_panel("What is it for?")[0];
    h.click_at(purpose.left_bottom() + vec2(30.0, 16.0), 1);
    h.type_text("Starts the story");
    h.press("+ Leads to");
    h.press_last("Map");
    let i = &sheet(&h)[0];
    assert_eq!((i.name.as_str(), i.is, i.purpose.as_str(), i.leads.len()), ("Begin", Thing::Button, "Starts the story", 1));
    // Made, it is a button in its place, and what was written is written about the button.
    h.press("Make it");
    h.rest(3);
    assert!(sheet(&h).is_empty() && h.app.band == Band::Plan);
    let made = h.app.session.selection[0];
    let w = h.widget(made.0).clone();
    assert_eq!((w.name.as_str(), w.role, w.plan.purpose.as_str(), w.plan.leads.len()), ("Begin", Some(Role::Button), "Starts the story", 1));
    assert!((w.frame.width() - 220.0).abs() < 4.0 && (w.frame.x0 - 100.0).abs() < 3.0);
    assert!(h.sees("Plan of Begin"), "{:?}", h.panel());
    h.run("edit.undo", json!({}));
    assert_eq!(sheet(&h).len(), 1);
}

#[test]
fn notes_go_beside_the_card_and_everything_is_moved_by_hand() {
    let (mut h, lamp) = planning();
    // Beside the card, to its left.
    h.app.pan.x += 200.0;
    h.rest(2);
    h.key(Key::N, NONE);
    drag(&mut h, (-180.0, 40.0), (-20.0, 130.0));
    h.type_text("Colder");
    // A click elsewhere keeps the words; the sheet is not drawn on again.
    click(&mut h, (300.0, 500.0), 1);
    let all = sheet(&h);
    assert!(all.len() == 1 && all[0].text == "Colder" && all[0].frame.x0 < 0.0 && h.app.sheet.picked.is_none(), "{all:?}");
    // Dragged, and pulled at a corner.
    drag(&mut h, (-100.0, 80.0), (-60.0, 180.0));
    assert!(near(&sheet(&h)[0], [-140.0, 140.0, 20.0, 230.0]), "{:?}", sheet(&h));
    drag(&mut h, (20.0, 230.0), (100.0, 260.0));
    assert!(near(&sheet(&h)[0], [-140.0, 140.0, 100.0, 260.0]), "{:?}", sheet(&h));
    // The arrow keys move it a little.
    let x = sheet(&h)[0].frame.x0;
    h.key(Key::ArrowRight, NONE);
    h.key(Key::ArrowRight, NONE);
    assert_eq!(sheet(&h)[0].frame.x0, x + 2.0);
    // What is made is written about here, and stays where it is.
    drag(&mut h, (640.0, 440.0), (500.0, 200.0));
    assert_eq!((h.app.session.selection.as_slice(), h.widget(lamp).frame.x0), ([WidgetId(lamp)].as_slice(), 600.0));
    assert!(h.sees("Plan of Lamp") && h.app.sheet.picked.is_none());
    // One thing at a time: the note, then nothing.
    click(&mut h, (0.0, 200.0), 1);
    assert!(h.app.session.selection.is_empty() && h.app.sheet.picked.is_some() && h.sees("What do you want to remember?"));
    h.key(Key::Escape, NONE);
    h.rest(2);
    assert!(h.app.sheet.picked.is_none() && h.sees("Plan of Card 1"));
    click(&mut h, (0.0, 200.0), 1);
    h.key(Key::Delete, NONE);
    h.rest(2);
    assert!(sheet(&h).is_empty() && h.widget(lamp).name == "Lamp");
    h.run("edit.undo", json!({}));
    assert_eq!(sheet(&h).len(), 1);
}

#[test]
fn a_click_puts_it_as_big_as_it_usually_is_and_esc_puts_the_tool_down() {
    let (mut h, _) = planning();
    h.press("+ Link");
    assert_eq!(h.app.sheet.tool, PlanTool::Put(Sketched::Link));
    h.key(Key::Escape, NONE);
    assert_eq!(h.app.sheet.tool, PlanTool::Pick);
    h.key(Key::L, NONE);
    click(&mut h, (200.0, 200.0), 1);
    h.type_text("example.com/menu");
    h.key(Key::Enter, NONE);
    h.rest(2);
    let i = sheet(&h)[0].clone();
    assert_eq!((i.what, i.address.as_str(), i.frame.width()), (Sketched::Link, "https://example.com/menu", 190.0));
    assert!(h.sees("example.com"), "its site is on the sheet: {:?}", h.texts());
    // A double-click goes on writing about it.
    click(&mut h, (700.0, 100.0), 1);
    click(&mut h, (250.0, 220.0), 2);
    assert!(h.ctx.memory(|m| m.focused()).is_some(), "{:?}", h.panel());
}

#[test]
fn a_part_of_a_picture_is_framed() {
    let (mut h, _) = planning();
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(200, 100, image::Rgba([200, 80, 40, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    h.app.session.file.media.insert("sea.png".into(), png.into_inner());
    h.key(Key::K, NONE);
    drag(&mut h, (100.0, 100.0), (300.0, 200.0));
    h.key(Key::Escape, NONE);
    h.press("Which picture?");
    h.press_last("sea.png");
    h.rest(3);
    assert_eq!(sheet(&h)[0].media, "sea.png");
    // The whole picture is under the choice, as wide as the panel lets it be.
    let hint = h.in_panel("Drag on it to frame the part you mean.")[0];
    let (left, bottom) = (hint.left(), hint.top() - 6.0);
    let wide = (h.size.x - left - 12.0).min(360.0);
    h.drag(Pos2::new(left + wide * 0.25, bottom - wide * 0.4), Pos2::new(left + wide * 0.75, bottom - wide * 0.1));
    let crop = sheet(&h)[0].crop.unwrap_or_else(|| panic!("not framed: {:?}", sheet(&h)));
    assert!((crop[0] - 0.25).abs() < 0.08 && (crop[2] - 0.75).abs() < 0.08 && crop[1] < crop[3], "{crop:?}");
    h.press("All of it");
    assert_eq!(sheet(&h)[0].crop, None);
}

/// Where a card stands on the map: under its name.
fn on_map(h: &Hand, name: &str) -> Pos2 {
    let all = h.texts();
    all.iter()
        .find(|(t, r)| t.ends_with(name) && t.contains("  ") && r.left() > 200.0)
        .unwrap_or_else(|| panic!("no {name}: {all:?}"))
        .1
        .left_bottom()
        + vec2(40.0, 40.0)
}

#[test]
fn the_map_shows_what_leads_where() {
    let (mut h, lamp) = planning();
    let cards: Vec<u64> = h.app.session.stack().cards.iter().map(|c| c.id.0).collect();
    h.press("All cards");
    h.rest(3);
    assert!(h.app.sheet.map && h.sees("Plan layer: all cards"));
    // A click goes to a card; drawn from one to the other, an arrow is planned.
    let at = on_map(&h, "Map");
    h.click_at(at, 1);
    h.rest(2);
    assert_eq!(h.app.session.current.0, cards[1]);
    h.key(Key::A, NONE);
    let (from, to) = (on_map(&h, "Card 1"), on_map(&h, "Map"));
    h.drag(from, to);
    h.rest(2);
    let leads = &h.app.session.stack().cards[0].plan.leads;
    assert_eq!((leads.len(), leads[0].to.0, h.app.session.current.0, h.app.sheet.tool), (1, cards[1], cards[0], PlanTool::Pick));
    // How the card comes in is said in the panel, and stands on the arrow.
    h.press("comes in\u{2026}");
    h.press_last("slides left");
    assert_eq!(h.app.session.stack().cards[0].plan.leads[0].transition.map(|t| t.kind), Some(TransitionKind::PushLeft));
    assert!(h.texts().iter().any(|(t, r)| t == "slides left" && r.right() < 1100.0), "{:?}", h.texts());
    // A rule that does it makes the plan come true.
    h.run(
        "logic.set",
        json!({"target": lamp, "rules": [{"event": "mouseUp", "actions": [{"do": "goToCard", "target": {"card": "named", "name": "Map"}}]}]}),
    );
    assert!(h.sees("done") && h.sees("to Map: Lamp, clicked"), "{:?}", h.panel());
    // Moved, it stays where it was put.
    let before = on_map(&h, "Map");
    h.drag(before, before + vec2(60.0, 90.0));
    h.rest(2);
    let after = on_map(&h, "Map");
    assert!((after - before - vec2(60.0, 90.0)).length() < 3.0, "{before:?} {after:?}");
    // A double-click opens its sheet.
    h.click_at(after, 2);
    h.rest(3);
    assert!(!h.app.sheet.map && h.app.session.current.0 == cards[1] && h.sees("Plan of Map"), "{:?}", h.panel());
    // And the map is left behind with the plan.
    h.key(Key::M, NONE);
    h.rest(2);
    assert!(h.app.sheet.map);
    h.key(Key::Num2, Modifiers::ALT);
    h.rest(3);
    assert!(!h.app.sheet.map && h.app.band == Band::Design);
}

#[test]
fn a_new_card_can_be_led_to_before_there_is_one() {
    let (mut h, _) = planning();
    h.press("+ Leads to");
    h.press_last("A new card");
    h.rest(2);
    let stack = h.app.session.stack();
    assert_eq!((stack.cards.len(), h.app.session.current, stack.cards[0].plan.leads[0].to), (3, stack.cards[0].id, stack.cards[1].id));
}

/// Nothing in the panel is wider than it is, whatever is planned.
#[test]
fn the_panel_keeps_its_width() {
    let long = "A name that is a good deal longer than the panel is wide, for once";
    let (mut h, _) = planning();
    h.run("card.rename", json!({"id": h.app.session.stack().cards[1].id.0, "name": long}));
    h.app.session.file.media.insert(format!("{long}.png"), vec![0]);
    let wide = |h: &Hand| h.app.inspector.place.unwrap().width();
    let at_first = wide(&h);
    for what in ["box", "note", "link", "picture"] {
        let p = json!({"what": what, "x": 10, "y": 10, "name": long, "text": long, "purpose": long, "address": format!("https://{}.com", "long".repeat(20))});
        let n = h.run("plan.draw", p)["item"].as_u64().unwrap() as u32;
        if what == "picture" {
            h.run("plan.change", json!({"item": n, "media": format!("{long}.png")}));
        }
        h.run("plan.lead", json!({"item": n, "to": long, "when": long, "transition": {"kind": "pushRight"}}));
        for picked in [Some(n), None] {
            h.app.pick_item(picked);
            h.rest(4);
            assert!(wide(&h) - at_first < 1.0, "{what} {picked:?}: {at_first} became {}", wide(&h));
        }
    }
    h.app.show_map(true);
    h.rest(4);
    assert!(wide(&h) - at_first < 1.0, "the map: {at_first} became {}", wide(&h));
}

/// What an agent put there says so.
#[test]
fn what_an_agent_drew_is_marked() {
    let (mut h, _) = planning();
    h.app.session.set_agent(true);
    let n: Value = h.run("plan.draw", json!({"what": "note", "x": 50, "y": 50, "text": "A thought"}));
    h.app.session.set_agent(false);
    h.app.pick_item(n["item"].as_u64().map(|n| n as u32));
    h.rest(3);
    assert!(h.sees("from an agent") && h.sees("An agent put this here."), "{:?}", h.panel());
}
