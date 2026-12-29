//! The empty start, the first frame, and what a screen says while designing, done by hand
//! (crate::hand).

use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
use hs_doc::screen::Input;
use hs_doc::{Size, WidgetId, WidgetKind};
use serde_json::json;

use crate::hand::Hand;
use crate::settings::MyScreen;
use crate::tools::Tool;

/// The middle of the workspace.
const MIDDLE: Pos2 = Pos2::new(700.0, 500.0);

fn screen(h: &Hand) -> (String, Size) {
    let s = h.app.session.stack();
    (s.screen.as_ref().map_or(String::new(), |s| s.name.clone()), s.card_size)
}

#[test]
fn the_program_begins_empty_with_one_tool() {
    let mut h = Hand::just_started();
    for there in ["Draw a frame to begin", "Cards appear here.", "Nothing here until there is something to look at."] {
        assert!(h.sees(there), "{there}");
    }
    assert!(!h.sees("Card 1 · Card 1") && !h.sees("+ Section") && !h.sees("100 %"));
    // Keys for tools, cards and widgets do nothing yet, and nothing is asked on the way out.
    for key in [Key::R, Key::T, Key::ArrowRight, Key::Delete] {
        h.key(key, Modifiers::NONE);
    }
    h.key(Key::S, Modifiers::COMMAND);
    assert!(h.app.unbegun() && h.app.session.revision() == crate::hand::fresh_revision());
    h.key(Key::Z, Modifiers::COMMAND);
    assert!(h.app.unbegun());
}

#[test]
fn the_first_frame_chooses_the_screen() {
    // Drawn, clicked, or from the rail or the keyboard: each asks what it is for.
    let mut h = Hand::just_started();
    h.key(Key::F, Modifiers::NONE);
    h.rest(2);
    assert!(h.sees("What are you designing for?"));
    // It stands still from the moment it shows, whatever the size of the window.
    for height in [1000.0, 640.0] {
        h.press_any("Cancel");
        h.size.y = height;
        h.rest(2);
        h.key(Key::F, Modifiers::NONE);
        let before = h.texts();
        h.rest(10);
        assert_eq!(before, h.texts(), "{height}");
    }
    h.press_any("Cancel");
    assert!(h.app.unbegun() && !h.sees("What are you designing for?"));
    h.click_at(MIDDLE, 1);
    h.rest(2);
    h.press_any("iPhone 17");
    assert_eq!(screen(&h), ("iPhone 17".into(), Size::new(402.0, 874.0)));
    assert!(!h.app.unbegun() && h.app.tool == Tool::Select);
    assert!(h.sees("iPhone 17  ·  402 × 874") && h.sees("Card 1 · Card 1") && h.sees("+ Section"));
    // The next card is the same.
    h.press_any("+ Card");
    assert_eq!((h.app.session.stack().cards.len(), screen(&h).1.width), (2, 402.0));
    // Undone, it is empty again, and Redo brings it back.
    h.key(Key::Z, Modifiers::COMMAND);
    h.key(Key::Z, Modifiers::COMMAND);
    h.rest(2);
    assert!(h.app.unbegun() && h.sees("Draw a frame to begin"));
    h.key(Key::Y, Modifiers::COMMAND);
    h.rest(2);
    assert_eq!(screen(&h).0, "iPhone 17");
}

#[test]
fn a_size_of_ones_own_is_drawn_named_and_kept() {
    let mut h = Hand::just_started();
    h.drag(pos2(400.0, 200.0), pos2(912.0, 542.0));
    assert!(h.sees("As you drew it") && h.sees("512 × 342"));
    h.press_any("This frame");
    assert_eq!(screen(&h), ("512 × 342".into(), Size::new(512.0, 342.0)));
    // Named and kept, it is offered for the next stack.
    let mut h = Hand::just_started();
    h.drag(pos2(400.0, 200.0), pos2(800.0, 800.0));
    h.press_any("Kiosk in the hall");
    h.type_text("Hall");
    h.press_any("Fingers");
    h.press_any("and keep it for my next projects");
    h.press_any("Use this size");
    assert_eq!(screen(&h), ("Hall".into(), Size::new(400.0, 600.0)));
    assert_eq!(h.app.session.stack().screen.as_ref().unwrap().least, 44.0);
    let hall = MyScreen { name: "Hall".into(), width: 400.0, height: 600.0, input: Input::Touch };
    assert_eq!(h.app.settings.screens(), std::slice::from_ref(&hall));
    let mut h = Hand::just_started();
    h.app.settings.keep_screen(hall);
    h.click_at(MIDDLE, 1);
    h.rest(2);
    h.press_any("Hall");
    assert_eq!(screen(&h).0, "Hall");
}

#[test]
fn the_choice_can_be_given_up_and_a_kept_size_forgotten() {
    let mut h = Hand::just_started();
    h.app.settings.keep_screen(MyScreen { name: "Hall".into(), width: 400.0, height: 600.0, input: Input::Touch });
    for close in 0..2 {
        h.click_at(MIDDLE, 1);
        h.rest(2);
        assert!(h.sees("Hall"));
        if close == 0 {
            h.key(Key::Escape, Modifiers::NONE)
        } else {
            h.click_at(pos2(300.0, 60.0), 1)
        }
        h.rest(2);
        assert!(!h.sees("Hall") && h.app.unbegun(), "{close}");
    }
    h.click_at(MIDDLE, 1);
    h.rest(2);
    let at = h.texts().into_iter().find(|(t, _)| t == "Hall").unwrap().1.center();
    for pressed in [true, false] {
        h.frame(vec![
            Event::PointerMoved(at),
            Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE },
        ]);
    }
    h.rest(2);
    h.press_any("Forget this size");
    h.rest(2);
    assert!(h.app.settings.screens().is_empty() && !h.sees("Hall") && h.sees("iPad"), "gone, and the choice is still open");
}

#[test]
fn a_phone_on_its_side_and_another_screen_later() {
    let mut h = Hand::just_started();
    h.click_at(MIDDLE, 1);
    h.rest(2);
    h.press_any("On its side");
    h.press_any("iPhone 17");
    assert_eq!(screen(&h).1, Size::new(874.0, 402.0));
    // A stack that has begun changes its screen from its name in the top bar, as one step.
    h.run("widget.add", json!({"kind": "text", "x": 100, "y": 100}));
    let steps = h.app.session.undo_steps();
    h.press_any("iPhone 17  ·  874 × 402");
    h.press_any("Another screen…");
    h.press_any("Laptop");
    assert_eq!((screen(&h), h.app.session.undo_steps()), (("Laptop".into(), Size::new(1366.0, 768.0)), steps + 1));
    // The top bar still has room for all of it, on the smallest window too.
    h.size = egui::vec2(1024.0, 640.0);
    h.rest(3);
    let bar: Vec<_> = h.texts().into_iter().filter(|(_, r)| r.bottom() < 26.0).collect();
    let chip = bar.iter().find(|(t, _)| t.starts_with("Laptop")).unwrap_or_else(|| panic!("{bar:?}")).1;
    assert!(chip.right() < 1024.0 && bar.iter().all(|(t, r)| t.starts_with("Laptop") || r.right() < chip.left()), "{bar:?}");
}

#[test]
fn what_will_not_work_is_marked_said_and_put_right() {
    let mut h = Hand::just_started();
    h.app.run("stack.screen", json!({"name": "iPhone 17"}));
    let title = h.run("widget.add", json!({"kind": "text", "name": "Title", "x": 20, "y": 10, "props": {"text": "Hello"}}))["id"].as_u64().unwrap();
    let look = |h: &mut Hand| h.rest(30);
    let dot = h.run("widget.add", json!({"kind": "ellipse", "name": "Dot", "x": 100, "y": 200, "width": 20, "height": 20}))["id"].as_u64().unwrap();
    look(&mut h);
    assert!(h.sees("1 to look at") && h.sees("its clock and camera"));
    h.run("widget.role", json!({"ids": [dot], "role": "button"}));
    look(&mut h);
    assert!(h.sees("2 to look at"));
    h.press("Make it big enough");
    let f = h.widget(dot).frame;
    assert_eq!((f.center().x, f.center().y, f.width(), f.height()), (110.0, 210.0, 44.0, 44.0));
    // From the list to the object, and clear of the clock.
    look(&mut h);
    h.press_any("1 to look at");
    let line = h.texts().into_iter().map(|(t, _)| t).find(|t| t.starts_with("Title: ")).unwrap();
    h.press_any(&line);
    h.app.checked.open = false;
    assert_eq!(h.app.session.selection, [WidgetId(title)]);
    h.press("Move it clear");
    assert_eq!(h.widget(title).frame.y0, 62.0);
    look(&mut h);
    assert!(!h.sees("1 to look at") && !h.sees("Move it clear"));
    // The strip can be put away, and nothing of it is there in Browse mode.
    h.run("mode.set", json!({"mode": "browse"}));
    assert!(!h.sees("its clock and camera"));
    h.run("mode.set", json!({"mode": "edit"}));
    h.press_any("iPhone 17  ·  402 × 874");
    h.press_any("Show the edges it keeps for itself");
    h.rest(2);
    assert!(!h.sees("its clock and camera"));
    // A rule for a key says that there is none.
    h.run("logic.set", json!({"target": dot, "rules": [{"event": "keyDown", "key": "Space", "actions": []}]}));
    h.run("widget.select", json!({"ids": [dot]}));
    h.app.enter(crate::band::Band::Logic);
    h.rest(3);
    assert!(h.sees("iPhone 17 has no keyboard to press it on."), "{:?}", h.panel());
}

#[test]
fn drawing_snaps_to_what_the_screen_leaves_free() {
    let mut h = Hand::just_started();
    h.app.run("stack.screen", json!({"name": "iPhone 17"}));
    h.rest(3);
    let card = h.app.layout().unwrap().clone();
    let free = hs_geom::Rect::new(0.0, 62.0, 402.0, 840.0);
    assert!(h.app.snap_targets(&card, |_| false).contains(&free));
    h.key(Key::F, Modifiers::NONE);
    assert!(h.app.tool == Tool::Draw(WidgetKind::Frame), "after the first one the frame tool draws frames");
}
