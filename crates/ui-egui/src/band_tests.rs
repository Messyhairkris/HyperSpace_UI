//! The three layers of a card, used by hand (crate::hand): going between them, what each shows, and
//! switching logic off and on.

use egui::{Key, Modifiers, Pos2, pos2};
use hs_doc::{WidgetId, WidgetKind};
use hs_engine::{Mode, Session};
use serde_json::{Value, json};

use crate::app::Layer;
use crate::band::Band;
use crate::hand::Hand;
use crate::tools::Tool;

const NONE: Modifiers = Modifiers::NONE;

fn says(id: u64, text: &str) -> Value {
    json!({"do": "setProperty", "target": {"object": "widget", "id": id}, "property": "text", "value": text})
}

fn add(s: &mut Session, name: &str, y: f64) -> u64 {
    s.execute("widget.add", &json!({"kind": "text", "name": name, "x": 60, "y": y, "props": {"text": name}})).unwrap()["id"].as_u64().unwrap()
}

/// A card with a Bell that rings when it is clicked, a Lamp, and a Door with nothing to do.
fn house() -> (Hand, u64, u64, u64) {
    let mut s = Session::untitled();
    let (bell, lamp, door) = (add(&mut s, "Bell", 60.0), add(&mut s, "Lamp", 160.0), add(&mut s, "Door", 260.0));
    let rule = |target: u64, text: &str| json!({"target": target, "rules": [{"event": "mouseUp", "actions": [says(target, text)]}]});
    s.execute("logic.set", &rule(bell, "Ding")).unwrap();
    s.execute("logic.set", &rule(lamp, "Lit")).unwrap();
    s.selection.clear();
    (Hand::new(s), bell, lamp, door)
}

/// The middle of a band of the card called `name` in the list, or of its picture.
fn band_at(h: &Hand, name: &str, band: Band) -> Pos2 {
    let all = h.texts();
    let title = all.iter().find(|(t, r)| t == name && r.right() < 200.0).unwrap_or_else(|| panic!("no {name}: {all:?}")).1;
    let x = match band {
        Band::Plan => 15.0,
        Band::Design => 90.0,
        Band::Logic => 169.0,
    };
    pos2(x, title.top() - 30.0)
}

fn go(h: &mut Hand, name: &str, band: Band) {
    let at = band_at(h, name, band);
    h.click_at(at, 1);
    h.rest(3);
}

/// Where a title or a switch of the logic panel was drawn last.
fn button(h: &Hand, what: &str) -> Pos2 {
    h.app.lights.buttons.iter().rfind(|(n, _)| n == what).unwrap_or_else(|| panic!("no {what}")).1.center()
}

fn click(h: &mut Hand, what: &str) {
    let at = button(h, what);
    h.click_at(at, 1);
    h.rest(4);
}

/// Where the words `text` are on the canvas.
fn on_card(h: &Hand, text: &str) -> Pos2 {
    let all = h.texts();
    all.iter().find(|(t, r)| t == text && r.left() > 260.0 && r.right() < 1100.0).unwrap_or_else(|| panic!("{text}: {all:?}")).1.center()
}

#[test]
fn a_cards_bands_lead_to_its_layers_and_keep_what_was_typed() {
    let (mut h, ..) = house();
    h.run("card.new", json!({}));
    h.run("card.go", json!({"to": "first"}));
    let first = h.app.session.current;
    go(&mut h, "Card 1", Band::Plan);
    assert!(h.app.band == Band::Plan && h.sees("Plan of Card 1") && h.sees("What is this card for?"));
    // Straight from the box to another layer, and to another card's.
    for (to, card) in [(Band::Logic, "Card 1"), (Band::Plan, "Card 2")] {
        go(&mut h, "Card 1", Band::Plan);
        let box_at = h.in_panel("What is this card for?")[0].left_bottom() + egui::vec2(30.0, 20.0);
        h.click_at(box_at, 1);
        h.key(Key::A, Modifiers::COMMAND);
        h.type_text(card);
        go(&mut h, card, to);
        let plan = |h: &Hand, id| h.app.session.stack().card(id).unwrap().plan.purpose.clone();
        assert_eq!((plan(&h, first).as_str(), h.app.band), (card, to));
        assert!(h.sees(&format!("{} of {card}", to.name())), "{:?}", h.panel());
        if card == "Card 2" {
            assert_ne!(h.app.session.current, first);
            assert_eq!(plan(&h, h.app.session.current), "");
        }
    }
    // The picture is the design.
    go(&mut h, "Card 1", Band::Design);
    assert!(h.app.band == Band::Design && h.app.session.current == first && h.sees("Card 1 of 2"));
    // The panel of the design leads on, and the keys go everywhere.
    h.press("Logic");
    assert_eq!(h.app.band, Band::Logic);
    for (key, band) in [(Key::Num1, Band::Plan), (Key::Num2, Band::Design), (Key::Num3, Band::Logic)] {
        h.key(key, Modifiers::ALT);
        h.rest(2);
        assert_eq!(h.app.band, band);
    }
    // A plan is written while editing; logic can be watched while the stack runs.
    h.run("mode.set", json!({"mode": "browse"}));
    go(&mut h, "Card 1", Band::Design);
    go(&mut h, "Card 1", Band::Logic);
    assert_eq!((h.app.session.mode, h.app.band), (Mode::Browse, Band::Logic));
    go(&mut h, "Card 1", Band::Plan);
    assert_eq!(h.app.session.mode, Mode::Edit);
}

/// The cards in the list are clicked, dragged and have a menu, all three.
#[test]
fn the_list_of_cards_is_used_by_hand() {
    let (mut h, ..) = house();
    h.run("card.new", json!({}));
    h.run("card.new", json!({}));
    let ids: Vec<_> = h.app.session.stack().cards.iter().map(|c| c.id).collect();
    for (name, id) in [("Card 1", ids[0]), ("Card 3", ids[2]), ("Card 2", ids[1])] {
        go(&mut h, name, Band::Design);
        assert_eq!(h.app.session.current, id, "{name}");
    }
    let (from, to) = (band_at(&h, "Card 1", Band::Design), band_at(&h, "Card 3", Band::Design));
    h.drag(from, to);
    let now: Vec<_> = h.app.session.stack().cards.iter().map(|c| c.id).collect();
    assert_eq!(now, [ids[1], ids[2], ids[0]]);
    assert_eq!(h.app.session.current, ids[1], "dragging a card does not go to it");
    let at = band_at(&h, "Card 3", Band::Design);
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: NONE };
    h.frame(vec![egui::Event::PointerMoved(at)]);
    h.frame(vec![button(true)]);
    h.frame(vec![button(false)]);
    h.rest(3);
    h.press_any("Duplicate");
    assert_eq!(h.app.session.stack().cards.len(), 4);
}

#[test]
fn nothing_moves_or_goes_in_the_plan_and_the_logic() {
    let (mut h, bell, ..) = house();
    for band in [Band::Plan, Band::Logic] {
        h.app.enter(band);
        h.rest(2);
        let at = on_card(&h, "Bell");
        h.click_at(at, 1);
        h.rest(2);
        assert_eq!(h.app.session.selection, [WidgetId(bell)], "{band:?}");
        let before = h.app.session.stack().clone();
        h.drag(at, at + egui::vec2(120.0, 80.0));
        for (key, m) in [(Key::Delete, NONE), (Key::ArrowRight, NONE), (Key::Enter, NONE), (Key::D, Modifiers::COMMAND), (Key::G, Modifiers::COMMAND)]
        {
            h.key(key, m);
        }
        h.click_at(at, 2);
        assert!(*h.app.session.stack() == before && h.app.typing.is_none(), "{band:?}");
        assert_eq!(h.app.session.selection, [WidgetId(bell)], "{band:?}");
        h.key(Key::Escape, NONE);
        assert!(h.app.session.selection.is_empty());
        // Picking something to draw with goes where drawing is done.
        h.key(Key::R, NONE);
        h.rest(2);
        assert_eq!((h.app.band, h.app.tool), (Band::Design, Tool::Draw(WidgetKind::Rectangle)), "{band:?}");
        h.key(Key::Escape, NONE);
        h.rest(1);
    }
}

#[test]
fn each_object_that_does_something_has_a_section() {
    let (mut h, bell, lamp, door) = house();
    h.app.enter(Band::Logic);
    h.rest(3);
    // A line each, that says what it does; the door does nothing and is not there.
    for (text, there) in [("Bell", true), ("Lamp", true), ("Door", false), ("clicked: set property", true), ("When", false)] {
        assert_eq!(!h.in_panel(text).is_empty(), there, "{text}: {:?}", h.panel());
    }
    // What is clicked on the card opens; the rest stays folded.
    let at = on_card(&h, "Bell");
    h.click_at(at, 1);
    h.rest(4);
    assert_eq!(h.in_panel("When").len(), 1);
    // A title opens its own, selects its object, and leaves the other where it is.
    let bell_was = button(&h, &format!("title {bell}"));
    click(&mut h, &format!("title {lamp}"));
    assert_eq!(h.app.session.selection, [WidgetId(lamp)]);
    assert_eq!((h.in_panel("When").len(), button(&h, &format!("title {bell}"))), (2, bell_was));
    // What is typed in one is kept when the title of another is clicked, and goes to the right one.
    let row = h.in_panel("only if")[0].center();
    h.click_at(pos2(h.size.x - 60.0, row.y), 1);
    h.type_text("1 = 2");
    click(&mut h, &format!("title {lamp}"));
    assert_eq!((h.widget(bell).logic.rules[0].condition.as_str(), h.widget(lamp).logic.rules[0].condition.as_str()), ("1 = 2", ""));
    assert_eq!(h.in_panel("When").len(), 1, "and that one is folded now");
    // The door, from the menu.
    h.press("+ Object");
    h.press_last("Door");
    assert_eq!(h.app.session.selection, [WidgetId(door)]);
    let add = h.in_panel("+ Rule");
    h.click_at(add.last().unwrap().center(), 1);
    h.rest(3);
    assert_eq!(h.widget(door).logic.rules.len(), 1);
    assert!(h.in_panel("clicked: go to card").len() == 1, "{:?}", h.panel());
}

#[test]
fn a_switch_stops_an_object_and_one_stops_the_card() {
    let (mut h, bell, lamp, _) = house();
    h.app.enter(Band::Logic);
    h.rest(3);
    let ring = |h: &mut Hand, id: u64, name: &str| {
        h.run("mode.set", json!({"mode": "browse"}));
        let at = on_card(h, name);
        h.click_at(at, 1);
        h.rest(2);
        let now = h.widget(id).prop("text").as_text();
        h.run("mode.set", json!({"mode": "edit"}));
        h.run("widget.set", json!({"id": id, "props": {"text": name}}));
        now
    };
    click(&mut h, &format!("switch {bell}"));
    assert!(h.widget(bell).logic.off && !h.in_panel("switched off").is_empty());
    assert!(h.in_panel("When").is_empty(), "the switch does not open it");
    assert_eq!((ring(&mut h, bell, "Bell").as_str(), ring(&mut h, lamp, "Lamp").as_str()), ("Bell", "Lit"));
    click(&mut h, &format!("switch {bell}"));
    assert_eq!(ring(&mut h, bell, "Bell"), "Ding");
    // The whole card, from the panel and from the list.
    click(&mut h, "switch \"card\"");
    assert!(h.sees("Switched off: nothing on this card runs. Its background and the stack go on."));
    assert_eq!((ring(&mut h, bell, "Bell").as_str(), ring(&mut h, lamp, "Lamp").as_str()), ("Bell", "Lamp"));
    h.press_any("logic");
    assert!(!h.app.session.stack().cards[0].logic.off);
    assert_eq!(ring(&mut h, lamp, "Lamp"), "Lit");
    // What was open while editing can be watched while it runs.
    let at = on_card(&h, "Bell");
    h.click_at(at, 1);
    h.rest(3);
    h.run("mode.set", json!({"mode": "browse"}));
    assert!(!h.in_panel("When").is_empty(), "{:?}", h.panel());
}

#[test]
fn a_groups_parts_are_in_its_section() {
    let (mut h, bell, lamp, _) = house();
    let group = h.run("widget.group", json!({"ids": [bell, lamp]}))["id"].as_u64().unwrap();
    h.app.enter(Band::Logic);
    h.rest(3);
    assert!(!h.in_panel("Group").is_empty() && !h.in_panel("2 rules").is_empty() && !h.in_panel("Bell").is_empty(), "{:?}", h.panel());
    // The group is selected, so it is open, with a line for each part.
    let open = h.in_panel("When").len();
    let at = on_card(&h, "Bell");
    h.click_at(at, 2);
    h.rest(4);
    assert_eq!((h.app.session.selection.as_slice(), open, h.in_panel("When").len()), ([WidgetId(bell)].as_slice(), 0, 1));
    // Its switch is for all of it.
    click(&mut h, &format!("switch {group}"));
    assert!(h.sees("Switched off together with \u{201c}Group\u{201d}."), "{:?}", h.panel());
}

#[test]
fn a_copy_of_a_component_says_where_its_logic_is() {
    let (mut h, bell, ..) = house();
    let c = h.run("component.create", json!({"id": bell}))["component"].clone();
    let copy = h.run("component.instance", json!({"component": c}))["id"].as_u64().unwrap();
    h.run("widget.set", json!({"id": copy, "x": 300, "y": 400}));
    h.run("widget.select", json!({"ids": [copy]}));
    h.app.enter(Band::Logic);
    h.rest(3);
    assert!(h.in_panel("When").is_empty() && h.in_panel("+ Rule").is_empty(), "{:?}", h.panel());
    h.press("Go to the component");
    assert_eq!(h.app.session.selection, [WidgetId(bell)]);
    assert_eq!(h.in_panel("When").len(), 1);
}

#[test]
fn the_backgrounds_objects_are_a_click_away() {
    let mut s = Session::untitled();
    let next = s.execute("widget.add", &json!({"kind": "text", "name": "Next", "layer": "background", "props": {"text": "Next"}})).unwrap()["id"]
        .as_u64()
        .unwrap();
    s.execute("logic.set", &json!({"target": next, "rules": [{"event": "mouseUp", "actions": [says(next, "Gone")]}]})).unwrap();
    s.selection.clear();
    let mut h = Hand::new(s);
    h.app.enter(Band::Logic);
    h.rest(3);
    assert!(h.sees("Draw something in the design first; then say here what it does.") && !h.in_panel("1 object").is_empty(), "{:?}", h.panel());
    click(&mut h, "title \"background\"");
    h.press("Show");
    assert!(h.app.layer == Layer::Background && h.sees("Logic of Background 1") && !h.in_panel("Next").is_empty(), "{:?}", h.panel());
    click(&mut h, "switch \"background\"");
    assert!(h.app.session.stack().backgrounds[0].logic.off);
}

#[test]
fn the_plan_shows_what_each_thing_is_for() {
    let (mut h, bell, ..) = house();
    h.app.enter(Band::Plan);
    h.rest(3);
    assert!(h.sees("On this card") && h.sees("Bell: nothing written yet") && !h.sees("Calls the people in"));
    h.press("Bell: nothing written yet");
    assert_eq!(h.app.session.selection, [WidgetId(bell)]);
    for (question, text) in [("What is it for?", "Calls the people in"), ("What should happen when it is used?", "It rings once")] {
        let at = h.in_panel(question)[0].left_bottom() + egui::vec2(30.0, 20.0);
        h.click_at(at, 1);
        h.type_text(text);
    }
    // On the card itself, in the design's panel, and as what the logic should do.
    h.key(Key::Num2, Modifiers::ALT);
    h.rest(3);
    assert!(!h.in_panel("Calls the people in").is_empty(), "{:?}", h.panel());
    h.key(Key::Num3, Modifiers::ALT);
    h.rest(3);
    assert!(h.sees("The plan: It rings once"), "{:?}", h.panel());
    h.key(Key::Num1, Modifiers::ALT);
    h.rest(3);
    on_card(&h, "Calls the people in");
}

/// For everything that can be on a card: nothing wider than the panel, which would grow over the
/// card, nor cut off at its edge; and the list keeps its width too.
#[test]
fn the_plan_and_the_logic_fit_in_their_panel() {
    let mut all: Vec<(String, Value, &str)> =
        WidgetKind::ALL.iter().map(|k| (format!("{k:?}"), json!({"kind": serde_json::to_value(k).unwrap()}), "widget.add")).collect();
    for k in ["button", "slider", "list"] {
        all.push((format!("ready-made {k}"), json!({"kind": k}), "widget.prebuilt"));
    }
    let long = "A name that is a good deal longer than the panel is wide, for once";
    for (name, p, cmd) in all {
        let mut s = Session::untitled();
        let id = s.execute(cmd, &p).unwrap()["id"].as_u64().unwrap();
        s.execute("widget.set", &json!({"id": id, "name": long, "formulas": {"width": "= 100 + 20 + 3 + 4 + 5 + 6 + 7 + 8 + 9 + 10 + 11 + 12"}}))
            .unwrap();
        s.execute("card.rename", &json!({"name": long})).unwrap();
        s.execute("plan.set", &json!({"target": id, "purpose": long, "behaviour": format!("{long}. {long}")})).unwrap();
        let rules = json!([{"event": "keyDown", "key": "Space", "actions": [{"do": "wait", "seconds": "1"}, {"do": "goToCard", "target": {"card": "named", "name": long}}]}]);
        s.execute("logic.set", &json!({"target": id, "rules": rules, "script": "on hello\n  beep\nend hello"})).unwrap();
        s.execute("logic.set", &json!({"target": "card", "rules": rules})).unwrap();
        s.execute("widget.select", &json!({"ids": [id]})).unwrap();
        let mut h = Hand::new(s);
        h.size.y = 1600.0;
        h.rest(3);
        let wide = |h: &Hand| h.app.inspector.place.unwrap().width();
        let at_first = wide(&h);
        let list = h.texts().into_iter().find(|(t, _)| t == "+ Section").unwrap().1;
        for band in [Band::Plan, Band::Logic] {
            h.app.enter(band);
            h.app.show_logic_of(&json!("card"));
            h.rest(8);
            assert!(wide(&h) - at_first < 1.0, "{name}: {band:?} pushed the panel wider: {at_first} became {}", wide(&h));
            let right = h.size.x;
            let over: Vec<String> = h
                .texts()
                .into_iter()
                .filter(|(t, r)| r.right() > right + 1.0 && r.left() > right - 300.0 && !t.starts_with("= 100") && t != long)
                .map(|(t, _)| t)
                .collect();
            assert!(over.is_empty(), "{name}: {band:?}: cut off at the edge: {over:?}");
        }
        // Nor a little more each time round.
        for band in [Band::Design, Band::Logic, Band::Plan, Band::Logic, Band::Design] {
            h.app.enter(band);
            h.rest(3);
        }
        assert!(wide(&h) - at_first < 1.0, "{name}: {at_first} became {}", wide(&h));
        assert_eq!(h.texts().into_iter().find(|(t, _)| t == "+ Section").unwrap().1, list, "{name}: the list of cards changed its width");
    }
}
