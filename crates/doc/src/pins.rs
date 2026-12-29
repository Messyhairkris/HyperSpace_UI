//! Pins: how an object follows its container when the container changes size (Figma calls them
//! constraints). Each axis pins to the start (left or top, the default), the end, both (it
//! stretches), the centre, or scales with the container. They apply to the children of a frame
//! without Auto Layout when the frame is resized, and to everything on a card when the stack's
//! card size changes, so a card can be made wider or taller and keep its design. A group is one
//! picture: what is in it scales with it, but for parts with pins of their own.

use serde::{Deserialize, Serialize};

use crate::{Rect, Size, Widget, WidgetKind};

/// What one axis keeps when its container grows or shrinks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Pin {
    /// The distance to the left or top edge stays.
    #[default]
    Start,
    /// The distance to the right or bottom edge stays.
    End,
    /// Both distances stay: the object stretches.
    Both,
    /// The distance between the centres stays.
    Center,
    /// Position and size scale with the container.
    Scale,
}

/// An object's pins on both axes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pins {
    #[serde(default)]
    pub horizontal: Pin,
    #[serde(default)]
    pub vertical: Pin,
}

impl Pins {
    pub fn is_default(&self) -> bool {
        *self == Pins::default()
    }
}

/// One axis: the span `a..b` inside a container that was `old` long and is now `new` long.
fn axis(a: f64, b: f64, old: f64, new: f64, pin: Pin) -> (f64, f64) {
    let len = b - a;
    match pin {
        Pin::Start => (a, b),
        Pin::End => {
            let right = old - b;
            (new - right - len, new - right)
        }
        Pin::Both => (a, (new - (old - b)).max(a)),
        Pin::Center => {
            let c = (a + b) / 2.0 - old / 2.0 + new / 2.0;
            (c - len / 2.0, c + len / 2.0)
        }
        Pin::Scale if old > 0.0 => (a * new / old, b * new / old),
        Pin::Scale => (a, b),
    }
}

/// Where `frame` (relative to its container) goes when the container changes from `old` to `new`.
pub fn reflow(frame: Rect, pins: Pins, old: Size, new: Size) -> Rect {
    let (x0, x1) = axis(frame.x0, frame.x1, old.width, new.width, pins.horizontal);
    let (y0, y1) = axis(frame.y0, frame.y1, old.height, new.height, pins.vertical);
    Rect::new(x0, y0, x1, y1)
}

/// Where a part of a group goes when the group changes from `old` to `new`: it scales with it. Words
/// keep their height, about the same centre, as letters do not grow; a part turned on its side
/// takes the other scale along each of its own.
fn scaled(part: &Widget, old: Size, new: Size) -> Rect {
    let by = |new: f64, old: f64| if old > 0.0 { new / old } else { 1.0 };
    let (sx, sy) = (by(new.width, old.width), by(new.height, old.height));
    let on_its_side = part.rotation.to_radians().sin().abs() > std::f64::consts::FRAC_1_SQRT_2;
    let (along, down) = if on_its_side { (sy, sx) } else { (sx, sy) };
    let (c, r) = (part.frame.center(), part.frame);
    let (w, h) = (r.width() * along, if part.kind == WidgetKind::Text { r.height() } else { r.height() * down });
    Rect::new(c.x * sx - w / 2.0, c.y * sy - h / 2.0, c.x * sx + w / 2.0, c.y * sy + h / 2.0)
}

/// Takes what `w` holds along after its size changed from `old`: a frame's children by their pins
/// (Auto Layout places its own), a group's parts by scaling, or by their pins when they have any.
pub fn follow(w: &mut Widget, old: Size) {
    follow_where(w, old, &|_| true);
}

/// [`follow`] for the parts `moves` says, and what is in them.
pub(crate) fn follow_where(w: &mut Widget, old: Size, moves: &impl Fn(&Widget) -> bool) {
    let new = Size::new(w.frame.width(), w.frame.height());
    if new == old || w.layout.is_some() {
        return;
    }
    let group = w.kind == WidgetKind::Group;
    for c in w.children.iter_mut().filter(|c| moves(c)) {
        let was = Size::new(c.frame.width(), c.frame.height());
        c.frame = if group && c.pins.is_default() { scaled(c, old, new) } else { reflow(c.frame, c.pins, old, new) };
        follow_where(c, was, moves);
    }
}

/// `v` times `by`, to a hundredth: a size somebody will read.
fn times(v: f64, by: f64) -> f64 {
    (v * by * 100.0).round() / 100.0
}

/// Makes `w` `by` times as big with everything about it: what it holds, its letters, corners, outlines
/// and shadows. Its top left corner stays where it is.
pub fn enlarge(w: &mut Widget, by: f64) {
    let (at, size) = (w.frame.origin(), w.frame.size());
    w.frame = Rect::new(at.x, at.y, at.x + size.width * by, at.y + size.height * by);
    let s = &mut w.style;
    s.font_size = times(s.font_size, by);
    s.corner_radius = times(s.corner_radius, by);
    s.letter_spacing = times(s.letter_spacing, by);
    if s.stroke.is_some() {
        s.stroke_width = times(s.stroke_width, by);
    }
    for line in &mut s.strokes {
        line.width = times(line.width, by);
    }
    for shadow in &mut s.shadows {
        for v in [&mut shadow.x, &mut shadow.y, &mut shadow.blur, &mut shadow.spread] {
            *v = times(*v, by);
        }
    }
    for size in s.spans.iter_mut().filter_map(|run| run.size.as_mut()) {
        *size = times(*size, by);
    }
    if let Some(l) = &mut w.layout {
        l.gap = times(l.gap, by);
        for v in [&mut l.padding.top, &mut l.padding.right, &mut l.padding.bottom, &mut l.padding.left] {
            *v = times(*v, by);
        }
    }
    for c in &mut w.children {
        enlarge(c, by);
        let at = c.frame.origin();
        c.frame = c.frame + (crate::Point::new(at.x * by, at.y * by) - at);
    }
}

#[cfg(test)]
mod tests {
    use super::{Pin, Pins, enlarge, follow, reflow};
    use crate::{Rect, Size, Widget, WidgetId, WidgetKind};

    #[test]
    fn everything_grows_in_proportion() {
        let mut g = Widget::new(WidgetId(1), WidgetKind::Group, "G", Rect::new(50.0, 50.0, 170.0, 86.0));
        let mut words = Widget::new(WidgetId(2), WidgetKind::Text, "T", Rect::new(10.0, 8.0, 110.0, 28.0));
        words.style.font_size = 14.0;
        words.style.corner_radius = 6.0;
        words.style.shadows = vec![crate::Shadow { color: crate::Color::BLACK, x: 0.0, y: 4.0, blur: 12.0, spread: 1.0 }];
        g.children.push(words);
        enlarge(&mut g, 1.5);
        assert_eq!(g.frame, Rect::new(50.0, 50.0, 230.0, 104.0));
        let t = &g.children[0];
        assert_eq!((t.frame, t.style.font_size, t.style.corner_radius), (Rect::new(15.0, 12.0, 165.0, 42.0), 21.0, 9.0));
        assert_eq!((t.style.shadows[0].y, t.style.shadows[0].blur), (6.0, 18.0));
        assert_eq!(t.style.stroke_width, 1.0, "a line it does not have stays as it is");
    }

    #[test]
    fn a_groups_parts_go_with_it() {
        let part = |id, kind, r: [f64; 4]| Widget::new(WidgetId(id), kind, "P", Rect::new(r[0], r[1], r[2], r[3]));
        let mut g = part(1, WidgetKind::Group, [50.0, 50.0, 170.0, 86.0]);
        let mut inner = part(4, WidgetKind::Group, [100.0, 0.0, 120.0, 36.0]);
        inner.children = vec![part(5, WidgetKind::Ellipse, [0.0, 18.0, 20.0, 36.0])];
        let mut mark = part(6, WidgetKind::Rectangle, [0.0, 8.0, 20.0, 28.0]);
        mark.pins = pins(Pin::Start, Pin::Center);
        let mut post = part(7, WidgetKind::Rectangle, [20.0, 16.0, 40.0, 20.0]);
        post.rotation = 90.0;
        g.children =
            vec![part(2, WidgetKind::Rectangle, [0.0, 0.0, 120.0, 36.0]), part(3, WidgetKind::Text, [0.0, 7.0, 120.0, 29.0]), inner, mark, post];
        g.frame = Rect::new(50.0, 50.0, 290.0, 122.0);
        follow(&mut g, Size::new(120.0, 36.0));
        let at = |i: usize| g.children[i].frame;
        assert_eq!(at(0), Rect::new(0.0, 0.0, 240.0, 72.0), "the back fills it as before");
        assert_eq!(at(1), Rect::new(0.0, 25.0, 240.0, 47.0), "words keep their height, in the middle");
        assert_eq!(g.children[2].children[0].frame, Rect::new(0.0, 36.0, 40.0, 72.0), "and what is in a group in it");
        assert_eq!(at(3), Rect::new(0.0, 26.0, 20.0, 46.0), "its own pins win");
        assert_eq!(at(4), Rect::new(40.0, 32.0, 80.0, 40.0), "twice as big both ways, turned or not");
    }

    fn pins(h: Pin, v: Pin) -> Pins {
        Pins { horizontal: h, vertical: v }
    }

    #[test]
    fn each_pin_keeps_what_it_says_when_the_container_grows() {
        let f = Rect::new(10.0, 20.0, 60.0, 40.0);
        let (old, new) = (Size::new(100.0, 100.0), Size::new(200.0, 150.0));
        assert_eq!(reflow(f, Pins::default(), old, new), f, "left and top stay");
        assert_eq!(reflow(f, pins(Pin::End, Pin::End), old, new), Rect::new(110.0, 70.0, 160.0, 90.0), "40 from the right, 60 from the bottom");
        assert_eq!(reflow(f, pins(Pin::Both, Pin::Both), old, new), Rect::new(10.0, 20.0, 160.0, 90.0), "stretched");
        assert_eq!(reflow(f, pins(Pin::Center, Pin::Center), old, new), Rect::new(60.0, 45.0, 110.0, 65.0), "centres move by half");
        assert_eq!(reflow(f, pins(Pin::Scale, Pin::Scale), old, new), Rect::new(20.0, 30.0, 120.0, 60.0), "scaled");
        // Shrinking past a stretched object's size keeps it from turning inside out.
        let shrunk = reflow(f, pins(Pin::Both, Pin::Start), old, Size::new(30.0, 100.0));
        assert_eq!((shrunk.x0, shrunk.x1), (10.0, 10.0));
    }
}
