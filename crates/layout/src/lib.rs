//! L2: where every widget of a card is, in card coordinates, and which widget is under a point.
//!
//! [`layout_card`] walks the card's background widgets, then its own (card widgets draw over
//! background widgets, as in HyperCard). A frame with Auto Layout places its children with
//! [`flow`] (on the Crew's [`solver`]); every other child keeps its frame, offset by its parent's
//! origin. A hugging frame takes its measured size wherever it sits. The windows that are open
//! ([`hs_doc::window`]) come last, over everything else.

pub mod flow;
pub mod snap;
pub mod solver;

use std::collections::BTreeMap;

use hs_doc::{CardId, Owner, Stack, Widget, WidgetId, WidgetKind, WindowKind};
use hs_geom::kurbo::Shape;
use hs_geom::{Affine, BezPath, FillRule, Point, Rect, Vec2, hit, rect_contains};

/// How near (card units) a point must come to a line to hit it: a line has no inside.
pub const LINE_REACH: f64 = 5.0;

/// The outline a polygon, star or path is hit by, in card coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    pub path: BezPath,
    /// It has a fill: a point inside counts, not only one near the outline.
    pub filled: bool,
    /// How near the outline counts: [`LINE_REACH`], or half the stroke where that is wider.
    pub reach: f64,
}

/// One laid-out widget.
///
/// `rect` is where the widget is laid out, upright, in its layout space: card coordinates when
/// neither it nor anything round it is rotated. `transform` takes that space to the card, turning
/// the widget about the centre of `rect` by its own rotation and then by every container's round
/// it. Its outline, line and hits are all measured upright in `rect`'s space.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub id: WidgetId,
    pub owner: Owner,
    /// Upright, in layout space (card coordinates unless something is rotated).
    pub rect: Rect,
    /// Its own rotation: degrees clockwise about the centre of `rect`.
    pub rotation: f64,
    /// Layout space to card coordinates (the identity when nothing is rotated).
    pub transform: Affine,
    /// Nesting depth: 0 for a top-level widget.
    pub depth: usize,
    pub visible: bool,
    /// `Some(rising)` for a line: the segment across `rect` ([`hs_doc::line_ends`]), which only
    /// points within [`LINE_REACH`] of it hit.
    pub line: Option<bool>,
    /// For a polygon, star or path: its outline, which hits instead of `rect`.
    pub outline: Option<Outline>,
}

impl Placed {
    /// Whether `point` hits this widget: inside its rectangle, near it for a line, and inside or
    /// near the outline for a polygon, star or path (near it only, when it has no fill).
    pub fn covers(&self, point: Point) -> bool {
        let point = self.local(point);
        if let Some(o) = &self.outline {
            return (o.filled && hit::fill_contains(&o.path, FillRule::NonZero, point)) || hit::distance_to_outline(&o.path, point) <= o.reach;
        }
        match self.line {
            Some(rising) => {
                let (a, b) = hs_doc::line_ends(self.rect, rising);
                let path = hs_geom::kurbo::Line::new(a, b).to_path(0.1);
                hit::distance_to_outline(&path, point) <= LINE_REACH
            }
            None => rect_contains(self.rect, point),
        }
    }

    /// A card point in layout space, upright (where `rect` and the outline are measured).
    pub fn local(&self, point: Point) -> Point {
        self.transform.inverse() * point
    }

    /// Whether `point` (card) is inside its box, turned as it shows.
    pub fn contains(&self, point: Point) -> bool {
        rect_contains(self.rect, self.local(point))
    }

    /// How far it is turned on the card, in degrees: its rotation and its containers'.
    pub fn angle(&self) -> f64 {
        let [a, b, ..] = self.transform.as_coeffs();
        hs_doc::normal_degrees(b.atan2(a).to_degrees())
    }

    /// Whether it shows turned at all.
    pub fn turned(&self) -> bool {
        self.angle().abs() > 1e-6
    }

    /// The corners of its box on the card: top-left, top-right, bottom-right, bottom-left.
    pub fn corners(&self) -> [Point; 4] {
        let r = self.rect;
        [Point::new(r.x0, r.y0), Point::new(r.x1, r.y0), Point::new(r.x1, r.y1), Point::new(r.x0, r.y1)].map(|p| self.transform * p)
    }

    /// The upright box round it on the card.
    pub fn bounds(&self) -> Rect {
        self.transform.transform_rect_bbox(self.rect)
    }

    /// Its centre on the card.
    pub fn centre(&self) -> Point {
        self.transform * self.rect.center()
    }

    /// The transform of the space it is laid out in: its containers' turns, not its own.
    pub fn parent_transform(&self) -> Affine {
        self.transform * Affine::rotate_about(-self.rotation.to_radians(), self.rect.center())
    }

    /// The transform it would have laid out at `rect` with its own rotation `degrees` and its
    /// containers' turns as they are.
    pub fn transform_at(&self, rect: Rect, degrees: f64) -> Affine {
        self.parent_transform() * Affine::rotate_about(degrees.to_radians(), rect.center())
    }
}

/// Where a widget's frame goes, and its rotation, so that it shows exactly as `placed` does when
/// it sits in a container laid out as `parent` (`None`: the top of the card), keeping its size.
/// The frame is measured from the parent's corner, as frames are.
pub fn frame_in(placed: &Placed, parent: Option<&Placed>) -> (Rect, f64) {
    let (to_parent, origin, turn) = match parent {
        Some(p) => (p.transform.inverse(), p.rect.origin(), p.angle()),
        None => (Affine::IDENTITY, Point::ZERO, 0.0),
    };
    let centre = to_parent * placed.centre();
    let rect = Rect::from_center_size(centre - origin.to_vec2(), placed.rect.size());
    (rect, hs_doc::normal_degrees(placed.angle() - turn))
}

/// `v` turned `degrees` clockwise (y down).
pub fn turn(v: Vec2, degrees: f64) -> Vec2 {
    let (s, c) = degrees.to_radians().sin_cos();
    Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c)
}

/// A card's layout: every widget in paint order (back to front).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardLayout {
    pub placed: Vec<Placed>,
    /// The windows that are open, the front-most last.
    pub windows: Vec<WidgetId>,
    index: BTreeMap<WidgetId, usize>,
}

impl CardLayout {
    /// The rectangle of `id` in card coordinates.
    pub fn rect(&self, id: WidgetId) -> Option<Rect> {
        self.placed(id).map(|p| p.rect)
    }

    /// How `id` is laid out.
    pub fn placed(&self, id: WidgetId) -> Option<&Placed> {
        self.index.get(&id).and_then(|&i| self.placed.get(i))
    }

    /// The front-most visible widget under `point`; containers count only where no child is hit.
    pub fn hit(&self, point: Point) -> Option<WidgetId> {
        self.hit_where(point, |_| true)
    }

    /// [`CardLayout::hit`] among the widgets `keep` accepts (e.g. one layer's).
    pub fn hit_where(&self, point: Point, mut keep: impl FnMut(&Placed) -> bool) -> Option<WidgetId> {
        self.placed.iter().rev().find(|p| p.visible && p.covers(point) && keep(p)).map(|p| p.id)
    }

    fn push(&mut self, placed: Placed) {
        self.index.insert(placed.id, self.placed.len());
        self.placed.push(placed);
    }
}

/// Lays out `card` (with its background); `None` when the card or its background is missing.
pub fn layout_card(stack: &Stack, card: CardId) -> Option<CardLayout> {
    let c = stack.card(card)?;
    let bg = stack.background(c.background)?;
    let mut out = CardLayout::default();
    let owners = [(&bg.widgets, Owner::Background(bg.id)), (&c.widgets, Owner::Card(card))];
    for (widgets, owner) in owners {
        for w in widgets.iter().filter(|w| w.open.0.is_none() || !w.is_window()) {
            place(w, own_rect(w), owner, 0, (w.shows(), Affine::IDENTITY), &mut out);
        }
    }
    for (owner, w) in stack.open_windows(card) {
        let own = own_rect(w);
        let by = w.open.0.and_then(|o| o.by).filter(|_| w.window.is_some_and(|win| win.kind == WindowKind::Dropdown));
        let rect = by.and_then(|id| out.placed(id)).map_or(own, |p| hs_doc::window::under(p.bounds(), own.size(), stack.card_size));
        place(w, rect, owner, 0, (true, Affine::IDENTITY), &mut out);
        out.windows.push(w.id);
    }
    Some(out)
}

/// A widget outside any flow: its frame's origin with its measured size (a hugging frame shrinks).
fn own_rect(w: &Widget) -> Rect {
    Rect::from_origin_size(w.frame.origin(), flow::measure(w))
}

/// Places `w` at `rect` (layout space), then its children; `shown` says whether it shows, and its
/// container's transform.
fn place(w: &Widget, rect: Rect, owner: Owner, depth: usize, shown: (bool, Affine), out: &mut CardLayout) {
    let (visible, parent_transform) = shown;
    let transform =
        if w.rotation == 0.0 { parent_transform } else { parent_transform * Affine::rotate_about(w.rotation.to_radians(), rect.center()) };
    let line = (w.kind == WidgetKind::Line).then(|| w.prop("rising").is_truthy());
    let outline = hs_doc::shape::outline(w.kind, rect, |p| w.prop(p).clone()).map(|path| Outline {
        path,
        filled: w.style.has_fill(),
        reach: if w.style.stroke.is_some() { LINE_REACH.max(w.style.stroke_width / 2.0) } else { LINE_REACH },
    });
    out.push(Placed { id: w.id, owner, rect, rotation: w.rotation, transform, depth, visible, line, outline });
    let origin = Point::new(rect.x0, rect.y0);
    let child_rects: Vec<Rect> = match &w.layout {
        Some(al) => flow::flow_children(al, rect, &w.children),
        None => w.children.iter().map(|c| own_rect(c) + origin.to_vec2()).collect(),
    };
    for (child, r) in w.children.iter().zip(child_rects) {
        place(child, r, owner, depth + 1, (visible && child.visible, transform), out);
    }
}

#[cfg(test)]
mod tests {
    use hs_doc::{Owner, Stack, Widget, WidgetId, WidgetKind};
    use hs_geom::{Point, Rect};

    use super::layout_card;

    #[test]
    fn nested_frames_offset_and_card_over_background() {
        let mut s = Stack::new("S");
        let card = s.cards[0].id;
        let bg = s.backgrounds[0].id;
        let (frame, button, back) = (WidgetId(s.alloc_id()), WidgetId(s.alloc_id()), WidgetId(s.alloc_id()));
        let mut f = Widget::new(frame, WidgetKind::Frame, "Panel", Rect::new(100.0, 50.0, 300.0, 150.0));
        f.children.push(Widget::new(button, WidgetKind::Button, "Go", Rect::new(10.0, 10.0, 90.0, 40.0)));
        s.widgets_mut(Owner::Card(card)).unwrap().push(f);
        s.widgets_mut(Owner::Background(bg)).unwrap().push(Widget::new(back, WidgetKind::Rectangle, "Back", Rect::new(0.0, 0.0, 800.0, 600.0)));

        let l = layout_card(&s, card).unwrap();
        assert_eq!(l.rect(button), Some(Rect::new(110.0, 60.0, 190.0, 90.0)));
        assert_eq!(l.placed.iter().map(|p| p.id).collect::<Vec<_>>(), vec![back, frame, button]);
        assert_eq!(l.hit(Point::new(120.0, 70.0)), Some(button));
        assert_eq!(l.hit(Point::new(250.0, 140.0)), Some(frame));
        assert_eq!(l.hit(Point::new(5.0, 5.0)), Some(back));
    }

    #[test]
    fn a_window_is_over_everything_while_it_is_open() {
        let mut s = Stack::new("S");
        let card = s.cards[0].id;
        let ids: Vec<WidgetId> = (0..4).map(|_| WidgetId(s.alloc_id())).collect();
        let [window, inner, over, opener] = ids[..] else { panic!() };
        let mut w = Widget::new(window, WidgetKind::Frame, "Menu", Rect::new(300.0, 300.0, 400.0, 400.0));
        w.window = Some(hs_doc::Window::new(hs_doc::WindowKind::Dropdown));
        w.children.push(Widget::new(inner, WidgetKind::Button, "One", Rect::new(10.0, 10.0, 90.0, 40.0)));
        let all = Widget::new(over, WidgetKind::Rectangle, "Over", Rect::new(0.0, 0.0, 800.0, 600.0));
        let by = Widget::new(opener, WidgetKind::Button, "By", Rect::new(20.0, 20.0, 100.0, 50.0));
        s.widgets_mut(Owner::Card(card)).unwrap().extend([w, all, by]);
        // Closed, it is there for whoever asks, and neither seen nor hit.
        let l = layout_card(&s, card).unwrap();
        assert!(l.windows.is_empty() && !l.placed(window).unwrap().visible && !l.placed(inner).unwrap().visible);
        assert_eq!(l.hit(Point::new(320.0, 320.0)), Some(over));
        // Open where it was drawn, though it is the first in the list; then under what opened it.
        s.open_window(window, None);
        let l = layout_card(&s, card).unwrap();
        assert_eq!((l.windows.clone(), l.hit(Point::new(320.0, 320.0)), l.hit(Point::new(395.0, 395.0))), (vec![window], Some(inner), Some(window)));
        s.open_window(window, Some(opener));
        let l = layout_card(&s, card).unwrap();
        assert_eq!(l.rect(inner), Some(Rect::new(30.0, 64.0, 110.0, 94.0)));
        assert_eq!(l.placed.iter().filter(|p| p.id == window).count(), 1);
    }

    #[test]
    fn hidden_parents_hide_children_from_hits() {
        let mut s = Stack::new("S");
        let card = s.cards[0].id;
        let (g, b) = (WidgetId(s.alloc_id()), WidgetId(s.alloc_id()));
        let mut group = Widget::new(g, WidgetKind::Group, "G", Rect::new(0.0, 0.0, 100.0, 100.0));
        group.visible = false;
        group.children.push(Widget::new(b, WidgetKind::Button, "B", Rect::new(0.0, 0.0, 50.0, 50.0)));
        s.widgets_mut(Owner::Card(card)).unwrap().push(group);
        let l = layout_card(&s, card).unwrap();
        assert_eq!(l.hit(Point::new(10.0, 10.0)), None);
    }

    #[test]
    fn a_line_is_hit_near_its_stroke_not_across_its_box() {
        let mut s = Stack::new("S");
        let card = s.cards[0].id;
        let (diag, flat) = (WidgetId(s.alloc_id()), WidgetId(s.alloc_id()));
        let mut d = Widget::new(diag, WidgetKind::Line, "Diagonal", Rect::new(0.0, 0.0, 100.0, 100.0));
        d.props.insert("rising".into(), hs_doc::Value::Bool(true));
        // A horizontal line: its frame is zero high.
        let f = Widget::new(flat, WidgetKind::Line, "Rule", Rect::new(200.0, 50.0, 400.0, 50.0));
        s.widgets_mut(Owner::Card(card)).unwrap().extend([d, f]);
        let l = layout_card(&s, card).unwrap();
        // Rising: bottom-left (0, 100) to top-right (100, 0).
        assert_eq!(l.hit(Point::new(50.0, 50.0)), Some(diag));
        assert_eq!(l.hit(Point::new(53.0, 50.0)), Some(diag), "within reach");
        assert_eq!(l.hit(Point::new(10.0, 10.0)), None, "inside the box, far from the line");
        assert_eq!(l.hit(Point::new(300.0, 50.0)), Some(flat));
        assert_eq!(l.hit(Point::new(300.0, 54.0)), Some(flat));
        assert_eq!(l.hit(Point::new(300.0, 60.0)), None);
        assert_eq!(l.hit(Point::new(410.0, 50.0)), None, "past its end");
    }

    #[test]
    fn stars_and_paths_are_hit_by_their_outline_not_their_box() {
        let mut s = Stack::new("S");
        let card = s.cards[0].id;
        let (star, arch) = (WidgetId(s.alloc_id()), WidgetId(s.alloc_id()));
        // A filled star: inside counts.
        let st = Widget::new(star, WidgetKind::Star, "Star", Rect::new(0.0, 0.0, 100.0, 100.0));
        // A stroked path with no fill: only near the stroke counts. The arch runs from
        // (200, 60) up to y = 15 at its middle and down to (360, 60).
        let a = Widget::new(arch, WidgetKind::Path, "Arch", Rect::new(200.0, 15.0, 360.0, 60.0));
        s.widgets_mut(Owner::Card(card)).unwrap().extend([st, a]);
        let l = layout_card(&s, card).unwrap();
        assert_eq!(l.hit(Point::new(50.0, 55.0)), Some(star), "the middle of the star");
        assert_eq!(l.hit(Point::new(3.0, 3.0)), None, "its box's corner, outside the star");
        assert_eq!(l.hit(Point::new(280.0, 16.0)), Some(arch), "on the arch");
        assert_eq!(l.hit(Point::new(280.0, 45.0)), None, "under the arch, inside its box");
        assert!(l.placed(arch).is_some_and(|p| p.outline.as_ref().is_some_and(|o| !o.filled)));
    }

    #[test]
    fn rotation_turns_hits_and_children_and_frame_in_keeps_the_look() {
        let mut s = Stack::new("S");
        let card = s.cards[0].id;
        let (bar, group, kid) = (WidgetId(s.alloc_id()), WidgetId(s.alloc_id()), WidgetId(s.alloc_id()));
        // A bar 100 x 20 turned upright: it now covers x 40..60, y -40..60.
        let mut b = Widget::new(bar, WidgetKind::Rectangle, "Bar", Rect::new(0.0, 0.0, 100.0, 20.0));
        b.rotation = 90.0;
        // A group turned 180 degrees with a child in its top-left quarter, turned 30 itself.
        let mut g = Widget::new(group, WidgetKind::Group, "G", Rect::new(200.0, 0.0, 400.0, 200.0));
        g.rotation = 180.0;
        let mut k = Widget::new(kid, WidgetKind::Rectangle, "K", Rect::new(0.0, 0.0, 50.0, 50.0));
        k.rotation = 30.0;
        g.children.push(k);
        s.widgets_mut(Owner::Card(card)).unwrap().extend([b, g]);
        let l = layout_card(&s, card).unwrap();
        assert_eq!(l.hit(Point::new(50.0, 50.0)), Some(bar), "inside the turned bar");
        assert_eq!(l.hit(Point::new(90.0, 10.0)), None, "inside the upright box only");
        let p = l.placed(bar).unwrap();
        assert!((p.angle() - 90.0).abs() < 1e-9 && p.turned());
        let b = p.bounds();
        assert!((b.x0 - 40.0).abs() < 1e-9 && (b.y0 + 40.0).abs() < 1e-9 && (b.x1 - 60.0).abs() < 1e-9 && (b.y1 - 60.0).abs() < 1e-9, "{b:?}");
        // The child shows in the group's bottom-right quarter now, turned 210 (-150) degrees.
        let c = l.placed(kid).unwrap();
        assert!(c.centre().distance(Point::new(375.0, 175.0)) < 1e-9, "{:?}", c.centre());
        assert!((c.angle() + 150.0).abs() < 1e-9, "{}", c.angle());
        assert_eq!(l.hit(Point::new(375.0, 175.0)), Some(kid));
        // Taken out of the group onto the card, it keeps its place and look.
        let (frame, rotation) = super::frame_in(c, None);
        let mut alone = Widget::new(WidgetId(99), WidgetKind::Rectangle, "Alone", frame);
        alone.rotation = rotation;
        let mut s2 = Stack::new("S2");
        let card2 = s2.cards[0].id;
        s2.widgets_mut(Owner::Card(card2)).unwrap().push(alone);
        let l2 = layout_card(&s2, card2).unwrap();
        for (a, b) in l2.placed(WidgetId(99)).unwrap().corners().iter().zip(c.corners()) {
            assert!(a.distance(b) < 1e-9, "{a:?} vs {b:?}");
        }
        // And put back into the group, it gets its own frame and rotation again.
        let (back, turn) = super::frame_in(c, l.placed(group));
        assert!((back.x0).abs() < 1e-9 && (back.y0).abs() < 1e-9 && (turn - 30.0).abs() < 1e-9, "{back:?} {turn}");
    }
}
