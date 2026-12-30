//! Rotation in the editor (the style guide's "select, drag, resize, rotate"): a round knob above
//! the one selected object turns it about its centre (Shift: in steps of 15 degrees), its handles
//! sit on its turned corners, and dragging one resizes it along its own sides while the opposite
//! corner stays where it is on the card.

use egui::{Color32, Painter, Pos2, Stroke};
use hs_geom::{Point, Rect, Vec2};
use hs_layout::{CardLayout, Placed, turn};

use crate::app::{Corner, EditorApp};
use crate::paint::{self, View};

/// How far (screen points) the knob sits beyond the top edge.
const KNOB_OFFSET: f32 = 22.0;

/// How close (screen points) the pointer must come to the knob to take it.
const KNOB_REACH: f32 = 8.0;

/// Shift turns in steps of this many degrees.
const STEP_DEGREES: f64 = 15.0;

/// `r` (upright in layout space, turned `own` degrees about its centre and `total` degrees on the
/// card) with `corner` dragged by `delta` card units: the drag is measured along the object's own
/// sides, and the result moved so the opposite corner stays where it is on the card.
pub(crate) fn resized_turned(r: Rect, corner: Corner, delta: Vec2, own: f64, total: f64) -> Rect {
    let along = turn(delta, -total);
    let moved = crate::canvas::resized(r, corner, egui::Vec2::new(along.x as f32, along.y as f32));
    // Turning about the new centre instead of the old shifts everything by (R - 1)(c' - c).
    let shift = moved.center() - r.center();
    moved + (turn(shift, own) - shift)
}

/// The rotation an object turned `own` degrees gets from a drag about `centre` from `from` to
/// `to`: turned by the angle swept, kept between -180 and 180; with `step`, to the nearest 15.
pub(crate) fn turned_to(own: f64, centre: Point, from: Point, to: Point, step: bool) -> f64 {
    let angle = |p: Point| (p.y - centre.y).atan2(p.x - centre.x).to_degrees();
    let r = hs_doc::normal_degrees(own + angle(to) - angle(from));
    if step { hs_doc::normal_degrees((r / STEP_DEGREES).round() * STEP_DEGREES) } else { r }
}

/// Where the knob of `p` shows: beyond the middle of its top edge, turned with it.
pub(crate) fn knob(p: &Placed, view: View) -> (Pos2, Pos2) {
    let top = p.transform * Point::new(p.rect.center().x, p.rect.y0);
    let up = turn(Vec2::new(0.0, -1.0), p.angle());
    let edge = view.pos(top.x, top.y);
    (edge, edge + egui::Vec2::new(up.x as f32, up.y as f32) * KNOB_OFFSET)
}

/// A box's outline through its four corners on the card.
pub(crate) fn paint_quad(painter: &Painter, view: View, corners: [Point; 4], stroke: Stroke) {
    let points: Vec<Pos2> = corners.iter().map(|c| view.pos(c.x, c.y)).collect();
    painter.add(egui::Shape::closed_line(points, stroke));
}

/// The selection of one object: its turned outline, a handle on each corner and, where it can be turned, the knob.
pub(crate) fn paint_selected(painter: &Painter, view: View, p: &Placed, turns: bool, accent: Color32) {
    paint_quad(painter, view, p.corners(), Stroke::new(1.5, accent));
    for c in p.corners() {
        paint::handle(painter, view.pos(c.x, c.y), accent);
    }
    if !turns {
        return;
    }
    let (edge, at) = knob(p, view);
    painter.line_segment([edge, at], Stroke::new(1.0, accent));
    painter.circle_filled(at, 4.5, Color32::WHITE);
    painter.circle_stroke(at, 4.5, Stroke::new(1.5, accent));
}

impl EditorApp {
    /// The one selected object, laid out, when the knob turns it: not a line (its ends turn it), nor a panel along an edge.
    pub(crate) fn turnable<'a>(&self, layout: &'a CardLayout) -> Option<&'a Placed> {
        let [id] = self.session.selection.as_slice() else { return None };
        let side = self.session.stack().find_widget(*id).and_then(|(_, w)| w.window).is_some_and(|win| win.kind == hs_doc::WindowKind::Side);
        layout.placed(*id).filter(|p| p.line.is_none() && !side)
    }

    /// Whether `pos` (screen) is on the selected object's knob.
    pub(crate) fn knob_at(&self, layout: &CardLayout, view: View, pos: Pos2) -> bool {
        self.turnable(layout).is_some_and(|p| knob(p, view).1.distance(pos) <= KNOB_REACH)
    }
}

#[cfg(test)]
mod tests {
    use hs_doc::{Owner, Stack, Widget, WidgetId, WidgetKind};
    use hs_geom::{Point, Rect, Vec2};
    use hs_layout::layout_card;

    use super::{resized_turned, turned_to};
    use crate::app::Corner;

    #[test]
    fn a_turned_object_resizes_along_its_sides_about_its_fixed_corner() {
        for (own, corner) in [(0.0, Corner::BottomRight), (90.0, Corner::BottomRight), (30.0, Corner::TopLeft), (-135.0, Corner::TopRight)] {
            let mut s = Stack::new("S");
            let card = s.cards[0].id;
            let id = WidgetId(s.alloc_id());
            let mut w = Widget::new(id, WidgetKind::Rectangle, "R", Rect::new(100.0, 100.0, 200.0, 150.0));
            w.rotation = own;
            s.widgets_mut(Owner::Card(card)).unwrap().push(w);
            let l = layout_card(&s, card).unwrap();
            let p = l.placed(id).unwrap();
            // The opposite corner, on the card, before and after; the dragged one follows the pointer.
            let (fixed, dragged) = match corner {
                Corner::BottomRight => (0, 2),
                Corner::TopLeft => (2, 0),
                Corner::TopRight => (3, 1),
                Corner::BottomLeft => (1, 3),
            };
            let delta = Vec2::new(17.0, -9.0);
            let r = resized_turned(p.rect, corner, delta, own, p.angle());
            let after = {
                let mut q = p.clone();
                q.transform = p.transform_at(r, own);
                q.rect = r;
                q.corners()
            };
            assert!(after[fixed].distance(p.corners()[fixed]) < 1e-4, "{own}°: the fixed corner moved");
            assert!(after[dragged].distance(p.corners()[dragged] + delta) < 1e-4, "{own}°: the dragged corner is not under the pointer");
        }
    }

    #[test]
    fn the_knob_turns_by_the_angle_swept_and_shift_steps_by_15() {
        let c = Point::new(0.0, 0.0);
        // A quarter turn clockwise (y points down): from straight up to straight right.
        assert!((turned_to(0.0, c, Point::new(0.0, -10.0), Point::new(10.0, 0.0), false) - 90.0).abs() < 1e-9);
        assert!((turned_to(170.0, c, Point::new(0.0, -10.0), Point::new(10.0, 0.0), false) + 100.0).abs() < 1e-9, "past 180 wraps");
        let near_20 = Point::new(20f64.to_radians().sin() * 10.0, -20f64.to_radians().cos() * 10.0);
        assert!((turned_to(0.0, c, Point::new(0.0, -10.0), near_20, true) - 15.0).abs() < 1e-9);
    }
}
