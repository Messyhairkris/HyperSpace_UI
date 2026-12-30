//! Notes pinned to the card, used by hand (crate::hand): written, read, ticked off, and done by an agent.

use egui::{Event, Key, Modifiers, PointerButton, Pos2};
use hs_doc::WidgetId;
use hs_engine::Session;
use serde_json::json;

use crate::band::Band;
use crate::hand::Hand;
use crate::tools::Tool;

/// A card with a small button at 100, 100 and a title at 100, 300.
fn card() -> (Hand, u64) {
    let mut h = Hand::new(Session::untitled());
    let id =
        h.run("widget.prebuilt", json!({"kind": "button", "name": "Begin", "words": "Begin", "x": 100, "y": 100, "width": 120, "height": 40}))["id"]
            .as_u64()
            .unwrap();
    h.run("widget.add", json!({"kind": "text", "name": "Title", "text": "Lost Lighthouse", "x": 100, "y": 300, "width": 300, "height": 40}));
    h.run("widget.select", json!({"ids": []}));
    (h, id)
}

/// Where a spot of the card is on the screen.
fn at(h: &Hand, x: f32, y: f32) -> Pos2 {
    h.app.windows.card.unwrap().min + egui::vec2(x, y) * h.app.zoom
}

/// The middle of the pin at a spot: it stands on it, to the right.
fn pin(h: &Hand, x: f32, y: f32) -> Pos2 {
    at(h, x, y) + egui::vec2(11.0, -11.0)
}

fn says(h: &Hand) -> Vec<(u32, Option<u64>, String, bool)> {
    h.app.session.stack().notes.iter().map(|x| (x.n, x.on.map(|id| id.0), x.text.clone(), x.done)).collect()
}

fn sees_part(h: &Hand, text: &str) -> bool {
    h.texts().iter().any(|(t, _)| t.contains(text))
}

#[test]
fn a_note_is_written_where_something_is_to_change() {
    let (mut h, id) = card();
    let steps = h.app.session.undo_steps();
    h.key(Key::N, Modifiers::NONE);
    assert!(h.app.tool == Tool::Note);
    let spot = at(&h, 160.0, 120.0);
    h.click_at(spot, 1);
    h.rest(1);
    assert!(h.sees("on Begin"), "the button, and not a part of it");
    // Letters are the note's, and pick no tools.
    h.type_text("Too small for my thumb");
    h.key(Key::Enter, Modifiers::SHIFT);
    h.type_text("or for anybody");
    h.key(Key::Enter, Modifiers::NONE);
    h.rest(2);
    assert_eq!(says(&h), [(1, Some(id), "Too small for my thumb\nor for anybody".into(), false)]);
    assert!(h.app.tool == Tool::Note && !h.sees("on Begin"), "the box is closed and the tool stays");
    assert_eq!(h.app.session.undo_steps(), steps + 1);

    // A click elsewhere keeps the one that is open and begins the next: here one about the card itself.
    let (empty, title) = (at(&h, 600.0, 500.0), at(&h, 150.0, 310.0));
    h.click_at(empty, 1);
    h.type_text("Something is missing");
    h.click_at(title, 1);
    h.type_text("Whose");
    assert_eq!(says(&h)[1..], [(2, None, "Something is missing".into(), false)]);
    // Esc gives up what was typed; a note without words is none.
    h.key(Key::Escape, Modifiers::NONE);
    h.rest(2);
    h.click_at(title, 1);
    h.click_at(empty, 1);
    h.key(Key::Escape, Modifiers::NONE);
    h.rest(2);
    assert_eq!(says(&h).len(), 2);
    // Back to selecting.
    h.key(Key::V, Modifiers::NONE);
    h.click_at(title, 1);
    assert_eq!(h.app.session.selection.len(), 1);
}

#[test]
fn a_pin_goes_with_its_object_and_opens_its_note() {
    let (mut h, id) = card();
    h.run("note.pin", json!({"text": "Too small", "on": id, "x": 160, "y": 120}));
    // Dragging the button takes the pin along.
    let (from, to) = (at(&h, 110.0, 130.0), at(&h, 310.0, 230.0));
    h.drag(from, to);
    assert_ne!(h.widget(id).frame.x0, 100.0);
    let (dx, dy) = ((h.widget(id).frame.x0 - 100.0) as f32, (h.widget(id).frame.y0 - 100.0) as f32);
    let here = pin(&h, 160.0 + dx, 120.0 + dy);
    // A pull on the pin moves nothing under it.
    let before = h.widget(id).frame;
    h.run("widget.select", json!({"ids": []}));
    h.drag(here, here + egui::vec2(60.0, 60.0));
    assert_eq!((h.widget(id).frame, h.app.session.selection.len()), (before, 0));
    assert!(h.sees("on Begin"), "its box is open");
    // What it says is changed there; clicking beside the box keeps it.
    h.key(Key::A, Modifiers::COMMAND);
    h.type_text("Twice as large");
    let away = at(&h, 700.0, 550.0);
    h.click_at(away, 1);
    assert_eq!(says(&h)[0].2, "Twice as large");
    // Ticked off, the pin is gone and the button can be clicked where it was.
    h.click_at(here, 1);
    h.press_any("Tick it off");
    assert!(says(&h)[0].3);
    h.click_at(here, 1);
    assert_eq!(h.app.session.selection, [WidgetId(id)]);
    h.run("widget.select", json!({"ids": []}));
    // It is still in the list, and from there it can be opened and is to be done again.
    h.press("1 done");
    h.press("Twice as large");
    h.press_any("Not done yet");
    assert!(!says(&h)[0].3);
    h.click_at(here, 1);
    h.press_any("Take it away");
    assert!(says(&h).is_empty());
    assert!(h.app.session.undo() && says(&h).len() == 1);
}

#[test]
fn notes_are_begun_from_the_menu_and_from_the_panel() {
    let (mut h, id) = card();
    let spot = at(&h, 150.0, 120.0);
    let press = |pressed| Event::PointerButton { pos: spot, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
    h.frame(vec![Event::PointerMoved(spot)]);
    h.frame(vec![press(true)]);
    h.frame(vec![press(false)]);
    h.rest(2);
    let item = h.texts().into_iter().find(|(t, _)| t.starts_with("Pin a note")).unwrap().1.center();
    h.click_at(item, 1);
    h.rest(2);
    h.type_text("Rounder");
    h.key(Key::Enter, Modifiers::NONE);
    h.rest(2);
    let x = h.app.session.stack().notes[0].clone();
    assert_eq!((x.on, x.text.as_str()), (Some(WidgetId(id)), "Rounder"));
    assert!((x.at[0] - 50.0 / 120.0).abs() < 0.02 && (x.at[1] - 0.5).abs() < 0.04, "{:?}", x.at);
    // The panel of the button has what is to be done about it, and a + for more.
    assert_eq!(h.app.session.selection, [WidgetId(id)]);
    assert_eq!(h.in_panel("Rounder").len(), 1);
    h.press("+ Note");
    h.type_text("And blue");
    h.key(Key::Enter, Modifiers::NONE);
    h.rest(2);
    assert_eq!(h.in_panel("And blue").len(), 1);
    // In the logic a note is pinned as in the design; the plan has notes of its own.
    h.app.enter(Band::Logic);
    h.rest(2);
    h.key(Key::N, Modifiers::NONE);
    h.rest(2);
    assert!(h.app.band == Band::Logic && h.app.tool == Tool::Note);
    let title = at(&h, 150.0, 310.0);
    h.click_at(title, 1);
    h.type_text("Let it fade in");
    h.app.enter(Band::Plan);
    h.rest(2);
    assert_eq!(says(&h).len(), 3, "going elsewhere keeps what was typed");
    h.key(Key::N, Modifiers::NONE);
    assert!(h.app.tool == Tool::Select && h.app.sheet.tool != crate::sheet::PlanTool::Pick);
}

#[test]
fn an_agent_does_what_the_notes_say_and_they_are_ticked_off() {
    let (mut h, id) = card();
    h.size.y = 1500.0;
    h.rest(2);
    assert!(!h.in_panel("+ Note").is_empty() && h.in_panel("Do what my notes say").is_empty(), "there is none yet");
    h.run("note.pin", json!({"text": "Too small", "on": id}));
    h.run("note.pin", json!({"text": "Whose lighthouse?", "on": "Title"}));
    h.run("card.new", json!({"name": "Map"}));
    h.run("note.pin", json!({"text": "Say when you are here"}));
    assert!(!h.in_panel("All cards: 3 notes").is_empty());
    h.run("card.go", json!({"to": "first"}));
    h.press("Do what my notes say");
    assert_eq!(h.app.session.stack().asks[0].notes, [1, 2]);
    assert!(sees_part(&h, "About notes 1 and 2 on Card 1"));
    h.press_any("Copy the request");
    assert!(h.copied.starts_with("# Do what my notes say") && h.copied.contains("Whose lighthouse?"));
    let answer = json!({"ask": 1, "parts": [
        {"title": "A larger button", "says": "Large enough for any thumb.", "notes": [1], "run": [{"do": "widget.set", "with": {"id": id, "width": 180, "height": 60}}]},
        {"title": "Whose?", "says": "The keeper's, or the town's?", "notes": [2]}]});
    h.press_any("The whole answer, with any words round it");
    h.frame(vec![Event::Paste(answer.to_string())]);
    h.rest(4);
    assert!(h.sees("\u{201c}Too small\u{201d}") && h.sees("Large enough for any thumb."), "{:?}", h.texts());
    h.press_any("Take it");
    assert_eq!((h.widget(id).frame.height(), says(&h)[0].3), (60.0, true));
    assert!(h.app.status.contains("note 1 ticked off"), "{}", h.app.status);
    h.press_any("Keep the answer");
    let x = &h.app.session.stack().notes[1];
    assert_eq!((x.done, x.reply.as_str()), (false, "The keeper's, or the town's?"));
    assert!(h.app.session.stack().cards[0].plan.sheet.is_empty());
    // One step each: Undo brings back the button and its note.
    h.press_any("Undo");
    h.press_any("Undo");
    assert_eq!((h.widget(id).frame.height(), says(&h)[0].3), (40.0, false));
}

#[test]
fn a_note_in_a_window_opens_it() {
    let mut h = Hand::new(Session::untitled());
    let frame =
        h.run("widget.add", json!({"kind": "frame", "name": "Sure", "x": 200, "y": 200, "width": 300, "height": 200, "window": "popUp"}))["id"]
            .as_u64()
            .unwrap();
    let words =
        h.run("widget.add", json!({"kind": "text", "name": "Ask", "text": "Sure?", "parent": frame, "x": 20, "y": 20}))["id"].as_u64().unwrap();
    h.run("note.pin", json!({"text": "Friendlier", "on": words}));
    h.run("widget.select", json!({"ids": []}));
    h.run("window.close", json!({"window": frame}));
    let shown = |h: &Hand| h.widget(frame).shows();
    assert!(!shown(&h));
    h.press("Friendlier");
    h.rest(2);
    assert!(shown(&h) && h.sees("on Ask"));
}
