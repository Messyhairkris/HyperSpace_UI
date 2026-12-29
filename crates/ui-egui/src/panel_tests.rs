//! The detail panel used as a person uses it (crate::hand): what applies is there, what is typed
//! or clicked is kept, and a section stays as it was left.

use egui::{Event, Key, Modifiers, PointerButton, Pos2};
use hs_doc::{WidgetId, WidgetKind};
use hs_engine::Session;
use serde_json::json;

use crate::hand::Hand;

fn two(kind: &str) -> (Hand, u64, u64) {
    let mut s = Session::untitled();
    let mut ids = [0, 0];
    for (id, (words, y)) in ids.iter_mut().zip([("First", 60), ("Second", 300)]) {
        *id = match kind {
            "text" => s.execute("widget.add", &json!({"kind": kind, "name": words, "x": 60, "y": y, "props": {"text": words}})),
            _ => s.execute("widget.prebuilt", &json!({"kind": kind, "x": 60, "y": y})),
        }
        .unwrap()["id"]
            .as_u64()
            .unwrap();
        if kind != "text" {
            s.execute("widget.set", &json!({"id": *id, "props": {"text": words}})).unwrap();
        }
    }
    s.execute("widget.select", &json!({"ids": [ids[0]]})).unwrap();
    (Hand::new(s), ids[0], ids[1])
}

/// Where the words `text` are on the card.
fn on_card(h: &Hand, text: &str) -> Pos2 {
    let all = h.texts();
    all.iter().find(|(t, r)| t == text && r.left() > 260.0 && r.right() < 1100.0).unwrap_or_else(|| panic!("{text}: {all:?}")).1.center()
}

/// A click so quick that a slow computer sees all of it in one frame.
fn quick_click(h: &mut Hand, pos: Pos2) {
    let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.frame(vec![Event::PointerMoved(pos)]);
    h.frame(vec![button(true), button(false)]);
    h.rest(3);
}

/// What is typed is kept when the next thing done is a click on another object, which is how
/// people leave a box more often than with Enter.
#[test]
fn a_click_on_another_object_keeps_what_was_typed() {
    for quick in [false, true] {
        for (kind, label, prop) in [("text", "Name", ""), ("text", "Words", "text"), ("textInput", "Typed", "text")] {
            let (mut h, a, b) = two(kind);
            h.click_box(label);
            h.key(Key::A, Modifiers::COMMAND);
            h.type_text("Door");
            let at = on_card(&h, "Second");
            if quick {
                quick_click(&mut h, at)
            } else {
                h.click_at(at, 1)
            }
            assert_eq!(h.app.session.selection, vec![WidgetId(b)], "{kind} {label}, quick {quick}: the click selected the other one");
            let now = if prop.is_empty() { h.widget(a).name.clone() } else { h.widget(a).prop(prop).as_text() };
            assert_eq!(now, "Door", "{kind} {label}, quick {quick}");
        }
    }
}

/// An object made by `cmd`, selected, and its id.
fn with(cmd: &str, p: serde_json::Value) -> (Hand, u64) {
    let mut h = Hand::new(Session::untitled());
    let id = h.run(cmd, p)["id"].as_u64().unwrap();
    h.rest(3);
    (h, id)
}

/// A number typed into the panel counts too, once, however the box is left.
#[test]
fn a_number_typed_is_one_change() {
    for quick in [false, true] {
        let (mut h, a, b) = two("text");
        let steps = h.app.session.undo_steps();
        h.press("14");
        h.type_text("32");
        assert_eq!(h.app.session.undo_steps(), steps, "nothing is set while it is being typed");
        let at = on_card(&h, "Second");
        if quick {
            quick_click(&mut h, at)
        } else {
            h.click_at(at, 1)
        }
        h.rest(2);
        assert_eq!((h.widget(a).style.font_size, h.widget(b).style.font_size), (32.0, 14.0), "quick {quick}");
        assert_eq!(h.app.session.undo_steps(), steps + 1);
    }
}

/// The last of a list can be taken away again, and a spacing put back to what is usual.
#[test]
fn what_was_added_can_be_taken_away() {
    let (mut h, id) = with("widget.add", json!({"kind": "text", "x": 60, "y": 60, "props": {"text": "Hello there"}}));
    let plain = h.widget(id).style.clone();
    h.press("+ Fill");
    for add in ["+ Shadow", "+ Outline", "+ Corners", "+ Style a part"] {
        h.press(add);
    }
    h.run("widget.set", json!({"id": id, "style": {"lineHeight": 2.0, "letterSpacing": 3.0}}));
    let s = &h.widget(id).style;
    assert!(s.has_fill() && s.stroke.is_some() && s.shadows.len() == 1 && s.spans.len() == 1 && s.corner_radius == 8.0, "{s:?}");
    let mut n = 0;
    while let Some(r) = h.in_panel("×").first() {
        let at = r.center();
        h.click_at(at, 1);
        h.rest(2);
        n += 1;
        assert!(n < 8, "a × that does nothing: {:?}", h.widget(id).style);
    }
    assert_eq!((n, &h.widget(id).style), (6, &plain));
}

/// The one ready-made button, changed in every way its panel offers: it looks as it is told.
#[test]
fn a_ready_made_button_can_look_like_anything() {
    let (mut h, id) = with("widget.prebuilt", json!({"kind": "button", "x": 200, "y": 200}));
    h.press("+ Outline");
    h.press("+ Shadow");
    let back = &h.part(id, "Back").style;
    assert!(back.stroke.is_some() && back.shadows.len() == 1, "{back:?}");
    h.press("8");
    h.type_text("20");
    h.key(Key::Enter, Modifiers::NONE);
    h.press("14");
    h.type_text("22");
    h.key(Key::Enter, Modifiers::NONE);
    h.press("Left");
    assert_eq!((h.part(id, "Back").style.corner_radius, h.part(id, "Label").style.font_size), (20.0, 22.0));
    assert_eq!(h.part(id, "Label").style.text_align, hs_doc::TextAlign::Left);
    // A shadow left on the group itself, where the old panel put it and it never showed, is not
    // in the way of the shape's own.
    let old = hs_doc::Shadow { x: 9.0, y: 9.0, ..h.part(id, "Back").style.shadows[0] };
    h.app.session.stack_mut().find_widget_mut(hs_doc::WidgetId(id)).unwrap().style.shadows = vec![old];
    h.rest(2);
    assert_eq!((h.in_panel("Fill").len(), h.in_panel("Shadow").len(), h.in_panel("9").len()), (1, 1, 0), "{:?}", h.panel());
    // Its size, typed: the artwork goes with it.
    h.press("Place and size");
    h.press("120");
    h.type_text("300");
    h.key(Key::Enter, Modifiers::NONE);
    h.rest(2);
    assert_eq!((h.widget(id).frame.width(), h.part(id, "Back").frame.width()), (300.0, 300.0));
    // And it stops being a button when told so.
    h.press_last("Button");
    h.press("Nothing, only artwork");
    assert_eq!(h.widget(id).role, None);
    h.press("+ Make interactive");
    h.press("Link");
    assert_eq!(h.widget(id).role, Some(hs_doc::Role::Link));
}

/// What the older ready-made kinds hold can be changed in the panel too; it could not be at all.
#[test]
fn choices_ranges_and_tables_are_typed_in() {
    let (mut h, id) = with("widget.add", json!({"kind": "dropdown", "x": 60, "y": 60}));
    h.click_box("Choices");
    h.key(Key::A, Modifiers::COMMAND);
    h.type_text("Small");
    h.key(Key::Enter, Modifiers::NONE);
    h.type_text("Big");
    h.press("Look");
    assert_eq!(h.widget(id).prop("options"), &hs_doc::Value::List(vec!["Small".into(), "Big".into()]));

    for (cmd, p) in [("widget.add", json!({"kind": "slider", "x": 60, "y": 60})), ("widget.prebuilt", json!({"kind": "slider", "x": 60, "y": 60}))] {
        let (mut h, id) = with(cmd, p);
        let steps = h.app.session.undo_steps();
        h.press("100");
        h.type_text("10");
        h.key(Key::Enter, Modifiers::NONE);
        h.rest(2);
        assert_eq!(h.widget(id).prop("max").as_number(), Some(10.0), "{cmd}");
        assert_eq!(h.app.session.undo_steps(), steps + 1);
    }

    let (mut h, id) = with("widget.add", json!({"kind": "table", "x": 60, "y": 60}));
    h.click_box("Columns");
    h.retype("Fruit | Price");
    h.click_box("Rows");
    h.type_text("Pears | 2");
    h.press("Look");
    assert_eq!(serde_json::to_value(h.widget(id).prop("rows")).unwrap(), json!([["Pears", 2.0]]));
    assert_eq!(h.widget(id).prop("columns"), &hs_doc::Value::List(vec!["Fruit".into(), "Price".into()]));
    assert!(h.sees("Pears"), "it shows on the card");
}

/// Formulas have a row each, are added from a menu, and say when they do not work.
#[test]
fn formulas_are_added_changed_and_taken_away() {
    let (mut h, id) = with("widget.add", json!({"kind": "text", "x": 60, "y": 60}));
    h.app.enter(crate::band::Band::Logic);
    h.rest(2);
    h.press("+ Formula");
    h.press_last("Words");
    // The words now come from the formula, so the row above the letters is not typed in.
    let rows = h.in_panel("Words");
    let at = Pos2::new(h.size.x - 90.0, rows.last().unwrap().center().y);
    h.click_at(at, 1);
    h.type_text("2 + 3");
    h.key(Key::Enter, Modifiers::NONE);
    h.rest(2);
    assert_eq!(h.widget(id).logic.formulas.get("text").map(String::as_str), Some("= 2 + 3"));
    assert_eq!(h.widget(id).prop("text").as_text(), "5");
    h.click_at(at, 1);
    h.retype("= 2 +");
    assert!(h.app.status.starts_with("That formula does not work yet"), "{}", h.app.status);
    let gone = h.in_panel("×").last().unwrap().center();
    h.click_at(gone, 1);
    h.rest(2);
    assert!(h.widget(id).logic.formulas.is_empty());

    // From another object, by its name, and again when that changes.
    let price = h.run("widget.add", json!({"kind": "text", "name": "Price", "x": 60, "y": 90, "props": {"text": "4"}}))["id"].as_u64().unwrap();
    h.run("widget.select", json!({"ids": [id]}));
    h.press("+ Formula");
    h.press_last("Words");
    h.click_at(at, 1);
    h.type_text("price * 3");
    h.key(Key::Enter, Modifiers::NONE);
    h.rest(2);
    assert_eq!(h.widget(id).prop("text").as_text(), "12");
    h.run("widget.set", json!({"id": price, "props": {"text": "5"}}));
    assert_eq!(h.widget(id).prop("text").as_text(), "15");
}

/// A section stays as it was left, for the next object as well, and folding one that is being typed
/// into keeps what was typed.
#[test]
fn sections_stay_as_they_were_left() {
    let (mut h, a, b) = two("text");
    assert!(h.sees("Letters") && !h.sees("Turned"));
    h.press("Place and size");
    assert!(h.sees("Turned"));
    h.click_box("Words");
    h.key(Key::A, Modifiers::COMMAND);
    h.type_text("Door");
    let title = h.in_panel("Text")[1].center();
    quick_click(&mut h, title);
    assert!(!h.sees("Letters"), "folded: {:?}", h.panel());
    assert_eq!(h.widget(a).prop("text").as_text(), "Door");
    h.run("widget.select", json!({"ids": [b]}));
    assert!(!h.sees("Letters") && h.sees("Turned"), "the same for the other one");
    // The keyboard opens it as well.
    h.click_at(title, 1);
    h.rest(1);
    assert!(h.sees("Letters"));
}

/// For everything that can be on a card: nothing that does not apply, nothing wider than the panel
/// (which would grow over the card), and all of it in sight on a small screen while it is new.
#[test]
fn the_panel_fits_and_shows_only_what_applies() {
    let mut all: Vec<(String, serde_json::Value, &str)> = WidgetKind::ALL
        .iter()
        .map(|k| (format!("{k:?}"), json!({"kind": serde_json::to_value(k).unwrap(), "x": 60, "y": 60}), "widget.add"))
        .collect();
    for k in ["button", "checkbox", "toggle", "slider", "textInput", "list"] {
        all.push((format!("ready-made {k}"), json!({"kind": k, "x": 60, "y": 60}), "widget.prebuilt"));
    }
    let width = |h: &Hand| h.app.inspector.place.unwrap().width();
    let (mut tall, mut wide) = (Vec::new(), Vec::new());
    for (name, p, cmd) in all {
        let (mut h, id) = with(cmd, p);
        h.size.y = 800.0;
        h.rest(3);
        let at_first = width(&h);
        let (all, shown) = h.app.inspector.tall;
        if all > shown {
            tall.push(format!("{name}: {all:.0} of {shown:.0}"));
        }
        let kind = h.widget(id).kind;
        let has = |h: &Hand, t: &str| !h.in_panel(t).is_empty();
        assert!(has(&h, "Name") && has(&h, "Place and size") && has(&h, "Logic"), "{name}");
        assert_eq!(
            has(&h, "Letters"),
            crate::look::Applies::to(kind).letters
                || ["ready-made button", "ready-made checkbox", "ready-made textInput", "ready-made list"].contains(&name.as_str()),
            "{name}"
        );
        assert_eq!(has(&h, "+ Layout"), kind == WidgetKind::Frame, "{name}");
        assert_eq!(
            has(&h, "Shape"),
            matches!(
                kind,
                WidgetKind::Rectangle | WidgetKind::Ellipse | WidgetKind::Line | WidgetKind::Polygon | WidgetKind::Star | WidgetKind::Path
            ),
            "{name}"
        );
        assert!(!has(&h, "Tokens") && !has(&h, "+ Token") && !has(&h, "Component"), "{name}: nothing about what this stack has none of");
        // Everything open, everything added.
        h.size.y = 2400.0;
        for key in ["place", "shape", "layout", "control", "component", "tokens"] {
            h.app.settings.set_open(key, true);
        }
        h.run("token.starter", json!({}));
        for add in
            ["+ Fill", "+ Outline", "+ Shadow", "+ Corners", "+ Opacity", "+ Space between", "+ Style a part", "+ Layout", "+ Token", "+ Script"]
        {
            if has(&h, add) {
                h.press(add);
            }
        }
        h.run("widget.set", json!({"id": id, "formulas": {"width": "= 100 + 20 + 3 + 4 + 5 + 6 + 7 + 8 + 9 + 10"}, "name": "A name that is a good deal longer than the panel is wide, for once"}));
        h.rest(8);
        if width(&h) != at_first {
            let left = h.size.x - at_first;
            let far: Vec<String> =
                h.texts().into_iter().filter(|(_, r)| r.left() > left - 60.0 && r.right() > h.size.x - 40.0).map(|(t, _)| t).collect();
            wide.push(format!("{name}: {at_first} became {}: {far:?}", width(&h)));
        }
        let right = h.size.x;
        let over: Vec<String> = h
            .texts()
            .into_iter()
            .filter(|(t, r)| r.right() > right + 1.0 && r.left() > right - 300.0 && !t.starts_with("A name") && !t.starts_with("= 100"))
            .map(|(t, _)| t)
            .collect();
        assert!(over.is_empty(), "{name}: cut off at the edge: {over:?}");
    }
    assert!(wide.is_empty(), "pushed the panel wider: {wide:#?}");
    assert!(tall.is_empty(), "does not fit 800 high: {tall:#?}");
}

/// The card's own panel: its sections, and only those there is something in.
#[test]
fn the_cards_panel_is_short_until_there_is_more() {
    let mut h = Hand::new(Session::untitled());
    h.size.y = 800.0;
    h.rest(3);
    assert!(h.app.inspector.tall.0 <= h.app.inspector.tall.1, "{:?}", h.app.inspector.tall);
    for (text, there) in [("Background", true), ("How it arrives", true), ("Components", false), ("Design tokens", false), ("+ Design tokens", true)]
    {
        assert_eq!(!h.in_panel(text).is_empty(), there, "{text}");
    }
    h.press("+ Design tokens");
    h.press("Starter set");
    assert!(!h.app.session.stack().tokens.tokens.is_empty());
    h.click_box("Its name");
    h.retype("Sky");
    assert_eq!(h.app.session.stack().backgrounds[0].name, "Sky");
}

#[test]
fn several_objects_line_up() {
    let (mut h, a, b) = two("text");
    h.run("widget.set", json!({"id": b, "x": 200}));
    h.run("widget.select", json!({"ids": [a, b]}));
    assert!(h.sees("2 objects") && h.sees("First, Second") && h.in_panel("Evenly").is_empty());
    h.press("Left");
    assert_eq!((h.widget(a).frame.x0, h.widget(b).frame.x0), (60.0, 60.0));
    h.press("Group");
    assert_eq!(h.app.session.selection.len(), 1);
}
