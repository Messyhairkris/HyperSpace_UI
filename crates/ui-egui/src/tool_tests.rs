//! Drawing one thing after another, Esc a step at a time, and making things bigger in proportion,
//! done by hand (crate::hand).

use egui::{Event, Key, Modifiers, PointerButton, Pos2, vec2};
use hs_doc::{WidgetId, WidgetKind};
use hs_engine::Session;
use serde_json::json;

use crate::hand::Hand;
use crate::tools::Tool;

const NONE: Modifiers = Modifiers::NONE;
const RECTANGLE: Tool = Tool::Draw(WidgetKind::Rectangle);

/// Where the point (`x`, `y`) of the card shows. The card's name is written just over its corner.
fn at(h: &Hand, x: f32, y: f32) -> Pos2 {
    let name = h.texts().into_iter().find(|(t, r)| t.starts_with("Card 1 ·") && r.left() > 200.0).expect("the card's name").1;
    name.left_bottom() + vec2(0.0, 6.0) + vec2(x, y) * h.app.zoom
}

fn drag(h: &mut Hand, from: (f32, f32), to: (f32, f32)) {
    let (from, to) = (at(h, from.0, from.1), at(h, to.0, to.1));
    h.drag(from, to);
}

fn click(h: &mut Hand, x: f32, y: f32) {
    let at = at(h, x, y);
    h.click_at(at, 1);
    h.rest(2);
}

fn card() -> Hand {
    let mut h = Hand::new(Session::untitled());
    h.run("stack.set", json!({"cardWidth": 800, "cardHeight": 600}));
    h.rest(3);
    h
}

/// The kinds of what is on the card, from the back.
fn on_it(h: &Hand) -> Vec<WidgetKind> {
    h.app.session.stack().cards[0].widgets.iter().map(|w| w.kind).collect()
}

#[test]
fn a_drawing_tool_draws_until_it_is_put_down() {
    use WidgetKind::{Ellipse, Rectangle};
    let mut h = card();
    h.key(Key::R, NONE);
    drag(&mut h, (100.0, 100.0), (200.0, 160.0));
    drag(&mut h, (300.0, 100.0), (400.0, 160.0));
    assert_eq!(on_it(&h), [Rectangle, Rectangle]);
    // Over what is there it draws too, and does not move it.
    drag(&mut h, (120.0, 120.0), (180.0, 150.0));
    assert_eq!((on_it(&h).len(), h.app.session.stack().cards[0].widgets[0].frame.x0.round()), (3, 100.0));
    // Another tool by its key.
    h.key(Key::O, NONE);
    drag(&mut h, (500.0, 100.0), (600.0, 160.0));
    assert_eq!(on_it(&h), [Rectangle, Rectangle, Rectangle, Ellipse]);

    // Esc while drawing gives up only what is being drawn.
    h.key(Key::R, NONE);
    h.run("widget.select", json!({"ids": []}));
    let (from, to) = (at(&h, 100.0, 300.0), at(&h, 200.0, 400.0));
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: NONE };
    h.frame(vec![Event::PointerMoved(from)]);
    h.frame(vec![button(from, true)]);
    h.frame(vec![Event::PointerMoved(from + vec2(30.0, 30.0))]);
    h.frame(vec![Event::PointerMoved(to)]);
    assert!(h.app.drawing.is_some());
    h.key(Key::Escape, NONE);
    assert!(h.app.drawing.is_none() && h.app.tool == RECTANGLE);
    h.frame(vec![button(to, false)]);
    h.rest(2);
    assert_eq!(on_it(&h).len(), 4, "nothing came of it");

    // What was drawn is selected: Esc lets it go, and once nothing is selected puts the tool down.
    drag(&mut h, (100.0, 300.0), (200.0, 400.0));
    assert!(h.app.session.selection.len() == 1 && h.app.tool == RECTANGLE);
    h.key(Key::Escape, NONE);
    assert!(h.app.session.selection.is_empty() && h.app.tool == RECTANGLE);
    h.key(Key::Escape, NONE);
    assert!(h.app.tool == Tool::Select);
    assert_eq!(on_it(&h).len(), 5);
}

#[test]
fn the_pen_starts_the_next_path_and_esc_throws_one_away() {
    let mut h = card();
    h.key(Key::P, NONE);
    for (x, y) in [(100.0, 100.0), (200.0, 100.0), (200.0, 200.0)] {
        click(&mut h, x, y);
    }
    h.key(Key::Enter, NONE);
    assert!(h.app.tool == Tool::Pen, "the pen stays");
    assert_eq!(on_it(&h), [WidgetKind::Path]);
    for (x, y) in [(400.0, 100.0), (500.0, 100.0), (500.0, 200.0)] {
        click(&mut h, x, y);
    }
    h.key(Key::Escape, NONE);
    h.rest(2);
    assert!(h.app.tool == Tool::Pen, "and stays");
    assert_eq!(on_it(&h).len(), 1);
    // It was work: Redo has it.
    h.key(Key::Y, Modifiers::COMMAND);
    h.rest(2);
    assert_eq!(on_it(&h).len(), 2);
}

#[test]
fn text_is_typed_where_it_is_put_and_changed_where_it_is() {
    let mut h = card();
    h.key(Key::T, NONE);
    click(&mut h, 100.0, 100.0);
    assert!(h.app.typing.is_some(), "its words come first");
    h.type_text("Frost");
    // A click elsewhere only ends the typing; the next one places another.
    click(&mut h, 400.0, 300.0);
    assert!(h.app.typing.is_none() && h.app.tool == Tool::Draw(WidgetKind::Text));
    let words = |h: &Hand| h.app.session.stack().cards[0].widgets.iter().map(|w| w.prop("text").as_text()).collect::<Vec<_>>();
    assert_eq!(words(&h), ["Frost"]);
    click(&mut h, 400.0, 300.0);
    h.type_text("Ro");
    h.key(Key::Escape, NONE);
    h.rest(2);
    assert_eq!(words(&h).len(), 2);
    // On words that are there, it types in them.
    click(&mut h, 105.0, 108.0);
    h.type_text("Snow");
    h.key(Key::Enter, NONE);
    h.rest(2);
    assert_eq!((words(&h).len(), words(&h)[0].as_str()), (2, "Snow"));
}

#[test]
fn in_proportion_words_corners_and_shadows_grow_with_a_shape() {
    let mut h = card();
    let style = json!({"fill": "#336699", "stroke": "#000000", "strokeWidth": 2, "cornerRadius": 10, "fontSize": 20,
        "shadows": [{"color": "#00000066", "x": 0, "y": 4, "blur": 8, "spread": 0}]});
    let button = json!({"kind": "button", "name": "Go", "x": 100, "y": 100, "width": 100, "height": 50});
    let id = h.run("widget.add", button)["id"].as_u64().unwrap();
    h.run("widget.set", json!({"id": id, "style": style}));
    h.run("widget.select", json!({"ids": [id]}));
    let sizes = |h: &Hand| {
        let w = h.widget(id);
        let s = &w.style;
        [w.frame.width(), w.frame.height(), s.stroke_width, s.corner_radius, s.font_size, s.shadows[0].y, s.shadows[0].blur].map(|v| v.round())
    };
    // Off, only the shape changes.
    let corner = |h: &mut Hand, by: (f32, f32)| {
        let f = h.widget(id).frame;
        let (x, y) = (f.x1 as f32, f.y1 as f32);
        drag(h, (x, y), (x + by.0, y + by.1));
    };
    corner(&mut h, (100.0, 50.0));
    assert_eq!(sizes(&h), [200.0, 100.0, 2.0, 10.0, 20.0, 4.0, 8.0]);
    h.key(Key::Z, Modifiers::COMMAND);
    h.rest(2);

    h.press("Place and size");
    h.press("Scale in proportion");
    assert!(h.app.settings.in_proportion());
    corner(&mut h, (100.0, 3.0));
    assert_eq!(sizes(&h), [200.0, 100.0, 4.0, 20.0, 40.0, 8.0, 16.0]);
    // One step back.
    h.key(Key::Z, Modifiers::COMMAND);
    h.rest(2);
    assert_eq!(sizes(&h), [100.0, 50.0, 2.0, 10.0, 20.0, 4.0, 8.0]);
    // Typed in the panel, the other side follows.
    let w = h.texts().into_iter().find(|(t, r)| t.starts_with("w ") && r.left() > h.size.x - 320.0).expect("the width").1;
    h.click_at(w.center(), 1);
    h.rest(2);
    h.retype("300");
    assert_eq!(sizes(&h), [300.0, 150.0, 6.0, 30.0, 60.0, 12.0, 24.0]);
    assert_eq!(h.widget(id).frame.origin().round(), hs_geom::Point::new(100.0, 100.0));
    assert_eq!(h.app.session.selection, [WidgetId(id)]);
}
