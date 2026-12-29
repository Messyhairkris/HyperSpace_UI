//! What the input roles do to their parts (the style guide's step 11). A role is a contract on an
//! ordinary design object: it holds a state in its props and shows it through parts found by
//! name among its children, so every part stays a shape the person drew and can restyle.
//!
//! | Role | State (props) | Parts |
//! |---|---|---|
//! | checkbox, toggle | `checked` | `On` shows when checked, `Off` when not (at any depth) |
//! | slider | `value`, `min` (0), `max` (100), `step` (1) | `Track` the range (else the whole object), `Thumb` centred on the value, `Fill` from the track's start to it |
//! | text input | `text` | `Text` shows it, `Placeholder` shows while it is empty |
//! | list | `items`, `selected` (-1 for none) | `Items` shows one per line, `Highlight` sits behind the selected one |
//!
//! [`apply_all`] runs after every command, so a state set by a click, a script or an agent shows
//! at once. Geometric parts (`Track`, `Thumb`, `Fill`, `Items`, `Highlight`) are the object's
//! direct children, so their frames share its coordinates.

use crate::{Rect, Role, Stack, Value, Widget};

/// The top margin of multi-line text, in points: list rows start this far down their part.
pub const TEXT_TOP: f64 = 2.0;

/// The prop that holds a role's state; `None` for button and link.
pub fn state_prop(role: Role) -> Option<&'static str> {
    match role {
        Role::Checkbox | Role::Toggle => Some("checked"),
        Role::Slider => Some("value"),
        Role::TextInput => Some("text"),
        Role::List => Some("selected"),
        Role::Button | Role::Link => None,
    }
}

/// A direct child named `name` (case ignored).
pub fn part<'a>(w: &'a Widget, name: &str) -> Option<&'a Widget> {
    w.children.iter().find(|c| c.name.eq_ignore_ascii_case(name))
}

fn part_mut<'a>(w: &'a mut Widget, name: &str) -> Option<&'a mut Widget> {
    w.children.iter_mut().find(|c| c.name.eq_ignore_ascii_case(name))
}

fn number(w: &Widget, prop: &str, default: f64) -> f64 {
    w.prop(prop).as_number().filter(|n| n.is_finite()).unwrap_or(default)
}

/// A slider's range along x, in its own coordinates: its `Track` part, or all of it.
pub fn track(w: &Widget) -> (f64, f64) {
    part(w, "track").map_or((0.0, w.frame.width()), |t| (t.frame.x0, t.frame.x1))
}

/// A slider's value as a fraction of its range, 0 to 1.
pub fn fraction(w: &Widget) -> f64 {
    let (min, max) = (number(w, "min", 0.0), number(w, "max", 100.0));
    if max > min { ((number(w, "value", min) - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 }
}

/// The value a slider takes for a point `x` in its own coordinates, kept to its steps.
pub fn slider_value_at(w: &Widget, x: f64) -> f64 {
    let (min, max, step) = (number(w, "min", 0.0), number(w, "max", 100.0), number(w, "step", 1.0));
    let (a, b) = track(w);
    let t = if b > a { ((x - a) / (b - a)).clamp(0.0, 1.0) } else { 0.0 };
    let v = min + t * (max - min);
    if step > 0.0 { ((v - min) / step).round() * step + min } else { v }
}

/// A list's items: a list prop, or the lines of a text.
pub fn items(w: &Widget) -> Vec<String> {
    match w.prop("items") {
        Value::List(xs) => xs.iter().map(Value::as_text).collect(),
        Value::Null => Vec::new(),
        other => other.as_text().lines().map(str::to_string).collect(),
    }
}

/// The height of one row of a list's `Items` part.
pub fn row_height(items_part: &Widget) -> f64 {
    (items_part.style.font_size * items_part.style.line_height).max(1.0)
}

/// Which row of a list a point `y` in its own coordinates falls on, if any.
pub fn row_at(w: &Widget, y: f64) -> Option<usize> {
    let p = part(w, "items")?;
    let row = ((y - p.frame.y0 - TEXT_TOP) / row_height(p)).floor();
    let n = items(w).len();
    (row >= 0.0 && (row as usize) < n).then_some(row as usize)
}

fn show(w: &mut Widget, name: &str, visible: bool) {
    w.walk_mut(&mut |c| {
        if c.name.eq_ignore_ascii_case(name) {
            c.visible = visible;
        }
    });
}

/// Brings `w`'s parts in line with its role's state.
pub fn apply(w: &mut Widget) {
    match w.role {
        Some(Role::Checkbox | Role::Toggle) => {
            let on = w.prop("checked").is_truthy();
            for c in &mut w.children {
                show(c, "on", on);
                show(c, "off", !on);
            }
        }
        Some(Role::Slider) => {
            let (a, b) = track(w);
            let at = a + fraction(w) * (b - a);
            if let Some(thumb) = part_mut(w, "thumb") {
                let half = thumb.frame.width() / 2.0;
                thumb.frame = Rect::new(at - half, thumb.frame.y0, at + half, thumb.frame.y1);
            }
            if let Some(fill) = part_mut(w, "fill") {
                fill.frame = Rect::new(a, fill.frame.y0, at.max(a), fill.frame.y1);
            }
        }
        Some(Role::TextInput) => {
            let text = w.prop("text").as_text();
            let empty = text.is_empty();
            if let Some(t) = part_mut(w, "text") {
                t.props.insert("text".into(), Value::from(text));
            }
            if let Some(p) = part_mut(w, "placeholder") {
                p.visible = empty;
            }
        }
        Some(Role::List) => {
            let lines = items(w);
            let selected = w.prop("selected").as_number().filter(|n| *n >= 0.0).map(|n| n as usize).filter(|i| *i < lines.len());
            let Some(items_part) = part_mut(w, "items") else { return };
            items_part.props.insert("text".into(), Value::from(lines.join("\n")));
            let (top, row) = (items_part.frame.y0 + TEXT_TOP, row_height(items_part));
            if let Some(h) = part_mut(w, "highlight") {
                h.visible = selected.is_some();
                if let Some(i) = selected {
                    let y = top + i as f64 * row;
                    h.frame = Rect::new(h.frame.x0, y, h.frame.x1, y + row);
                }
            }
        }
        Some(Role::Button | Role::Link) | None => {}
    }
}

/// [`apply`] for every object with an input role in the stack.
pub fn apply_all(stack: &mut Stack) {
    let lists = stack.backgrounds.iter_mut().map(|b| &mut b.widgets).chain(stack.cards.iter_mut().map(|c| &mut c.widgets));
    for list in lists {
        for w in list {
            w.walk_mut(&mut |w| {
                if w.role.is_some_and(|r| state_prop(r).is_some()) {
                    apply(w);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{apply, row_at, slider_value_at};
    use crate::{Rect, Role, Value, Widget, WidgetId, WidgetKind};

    fn shape(id: u64, kind: WidgetKind, name: &str, r: [f64; 4]) -> Widget {
        Widget::new(WidgetId(id), kind, name, Rect::new(r[0], r[1], r[2], r[3]))
    }

    #[test]
    fn a_checkbox_shows_on_or_off() {
        let mut g = shape(1, WidgetKind::Group, "Box", [0.0, 0.0, 24.0, 24.0]);
        g.role = Some(Role::Checkbox);
        let mut on = shape(2, WidgetKind::Group, "On", [0.0, 0.0, 24.0, 24.0]);
        on.children.push(shape(3, WidgetKind::Path, "Tick", [0.0, 0.0, 24.0, 24.0]));
        g.children = vec![shape(4, WidgetKind::Rectangle, "Off", [0.0, 0.0, 24.0, 24.0]), on];
        apply(&mut g);
        assert!(g.children[0].visible && !g.children[1].visible);
        g.props.insert("checked".into(), Value::Bool(true));
        apply(&mut g);
        assert!(!g.children[0].visible && g.children[1].visible);
    }

    #[test]
    fn a_slider_moves_its_thumb_and_fill() {
        let mut g = shape(1, WidgetKind::Group, "S", [0.0, 0.0, 200.0, 24.0]);
        g.role = Some(Role::Slider);
        g.children = vec![
            shape(2, WidgetKind::Rectangle, "Track", [10.0, 10.0, 190.0, 14.0]),
            shape(3, WidgetKind::Rectangle, "Fill", [10.0, 10.0, 10.0, 14.0]),
            shape(4, WidgetKind::Ellipse, "Thumb", [0.0, 2.0, 20.0, 22.0]),
        ];
        g.props.insert("value".into(), Value::Number(25.0));
        apply(&mut g);
        assert_eq!(g.children[2].frame, Rect::new(45.0, 2.0, 65.0, 22.0), "a quarter along 10..190");
        assert_eq!(g.children[1].frame.x1, 55.0);
        assert_eq!(slider_value_at(&g, 100.0), 50.0);
        assert_eq!(slider_value_at(&g, -5.0), 0.0);
        g.props.insert("step".into(), Value::Number(10.0));
        assert_eq!(slider_value_at(&g, 64.0), 30.0);
    }

    #[test]
    fn a_text_input_and_a_list_show_their_state() {
        let mut t = shape(1, WidgetKind::Group, "T", [0.0, 0.0, 200.0, 32.0]);
        t.role = Some(Role::TextInput);
        t.children =
            vec![shape(2, WidgetKind::Text, "Text", [8.0, 4.0, 192.0, 28.0]), shape(3, WidgetKind::Text, "Placeholder", [8.0, 4.0, 192.0, 28.0])];
        apply(&mut t);
        assert!(t.children[1].visible);
        t.props.insert("text".into(), Value::from("Ada"));
        apply(&mut t);
        assert_eq!(t.children[0].props["text"], Value::from("Ada"));
        assert!(!t.children[1].visible);

        let mut l = shape(1, WidgetKind::Group, "L", [0.0, 0.0, 200.0, 120.0]);
        l.role = Some(Role::List);
        l.children = vec![
            shape(2, WidgetKind::Rectangle, "Highlight", [2.0, 0.0, 198.0, 10.0]),
            shape(3, WidgetKind::Text, "Items", [6.0, 4.0, 194.0, 116.0]),
        ];
        l.props.insert("items".into(), Value::List(vec![Value::from("One"), Value::from("Two"), Value::from("Three")]));
        l.props.insert("selected".into(), Value::Number(1.0));
        apply(&mut l);
        assert_eq!(l.children[1].props["text"], Value::from("One\nTwo\nThree"));
        // Rows 14 x 1.25 = 17.5 high, from 4 + 2 down.
        assert_eq!((l.children[0].frame.y0, l.children[0].frame.y1), (23.5, 41.0));
        assert!(l.children[0].visible);
        assert_eq!(row_at(&l, 30.0), Some(1));
        assert_eq!(row_at(&l, 100.0), None);
    }
}
