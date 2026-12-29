//! The pen and the point editor: the style guide's vector tools (section 8: "Bezier pen, node
//! selection, handle conversion").
//!
//! With the pen (P) a click puts down a corner and a drag pulls out a smooth point's handles
//! (Shift: at 45 degrees). A click on the first point closes the path; Enter or another tool keeps
//! it open. Backspace takes back the last point, Esc throws the path away. The pen stays in hand for
//! the next path.
//!
//! Double-clicking a path edits its points: drag a point, or a picked point's handle (Alt: that
//! handle alone, making a corner); double-click the outline to add a point, or a point to switch it
//! between corner and smooth; Delete removes the picked point; Esc or Enter finishes. Each gesture
//! is one `widget.set` of the path's frame and `d`, so one undo step.

use egui::epaint::StrokeKind;
use egui::{Color32, Painter, Pos2, Response, Stroke};
use hs_doc::{WidgetId, WidgetKind};
use hs_geom::kurbo::BezPath;
use hs_geom::{Affine, Anchor, PathData, Point, SubPath};
use hs_layout::CardLayout;
use serde_json::json;

use crate::app::{EditorApp, Layer};
use crate::paint::{self, View};
use crate::tools::{Tool, octant, snap_point};

/// How close (screen points) the pointer must come to a point or a handle to take it.
const GRIP: f32 = 7.0;

/// A pen drag shorter than this (screen points) leaves a corner.
const PULL: f32 = 3.0;

/// A path being drawn with the pen, in card units.
#[derive(Default)]
pub(crate) struct Pen {
    pub anchors: Vec<Anchor>,
    /// The last point is being pulled out by a drag: its handles follow the pointer.
    pub pulling: bool,
    /// Where a click would put the next point.
    pub next: Option<Point>,
    /// The pointer over the canvas, unsnapped (closing the path is judged from it).
    pub pointer: Option<Pos2>,
    /// The frame the path goes into (the one under its first point), the transform from the card
    /// into its children's space (a turned frame turns it), and that frame's corner there.
    pub parent: Option<(WidgetId, Affine, Point)>,
}

/// What a press in the point editor takes hold of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Grip {
    /// A point: its subpath and its place there.
    Point(usize, usize),
    /// A handle of a point; `true` for its outgoing one.
    Handle(usize, usize, bool),
}

impl Grip {
    fn point(self) -> (usize, usize) {
        match self {
            Grip::Point(s, a) | Grip::Handle(s, a, _) => (s, a),
        }
    }
}

/// A drag in the point editor: what it holds, the path when it began, how far it has gone.
pub(crate) struct NodeDrag {
    grip: Grip,
    from: PathData,
    delta: hs_geom::Vec2,
    /// Alt: the handle moves alone.
    alone: bool,
}

/// Editing the points of one path.
pub(crate) struct Nodes {
    pub id: WidgetId,
    /// The picked point: its handles show, and Delete removes it.
    pub picked: Option<(usize, usize)>,
    pub drag: Option<NodeDrag>,
}

/// `from` with what `grip` holds moved by `delta`: a point carries its handles along; a handle
/// turns a smooth point's other handle to stay in line, unless `alone`, which makes it a corner.
pub(crate) fn moved(from: &PathData, grip: Grip, delta: hs_geom::Vec2, alone: bool) -> PathData {
    let mut p = from.clone();
    match grip {
        Grip::Point(si, ai) => {
            if let Some(a) = p.anchor_mut(si, ai) {
                a.translate(delta);
            }
        }
        Grip::Handle(si, ai, out) => {
            if let Some(a) = p.anchor_mut(si, ai) {
                let at = if out { a.h_out } else { a.h_in };
                a.set_handle(out, at + delta, alone);
            }
        }
    }
    p
}

/// `path` without point `(si, ai)`. A subpath keeps two points at least, so taking one of its
/// last two takes the subpath; `None` when nothing would be left.
pub(crate) fn without(path: &PathData, si: usize, ai: usize) -> Option<PathData> {
    let mut p = path.clone();
    if p.subpaths.get(si)?.anchors.len() > 2 {
        p.subpaths.get_mut(si)?.anchors.try_remove(ai)?;
    } else {
        p.subpaths.remove(si);
    }
    (!p.is_empty()).then_some(p)
}

/// `path` with point `(si, ai)` switched: a curved point loses its handles, a corner gets smooth
/// ones in line with its neighbours.
pub(crate) fn toggled(path: &PathData, si: usize, ai: usize) -> PathData {
    let mut p = path.clone();
    if let Some(sp) = p.subpaths.get_mut(si) {
        match sp.anchors.get_mut(ai) {
            Some(a) if a.has_in() || a.has_out() => a.retract(),
            Some(_) => {
                sp.smooth_anchor(ai);
            }
            None => {}
        }
    }
    p
}

/// `path` with a point added where its outline passes within `reach` of `at` (not on a point it
/// has), and where that point is.
pub(crate) fn with_point_added(path: &PathData, at: Point, reach: f64) -> Option<(PathData, (usize, usize))> {
    let (si, seg, t, _, distance) = path.nearest(at)?;
    if distance > reach || !(0.001..=0.999).contains(&t) {
        return None;
    }
    let mut p = path.clone();
    let ai = p.subpaths.get_mut(si)?.insert_anchor(seg, t);
    Some((p, (si, ai)))
}

/// What a press at `pos` (screen) takes: the picked point's handles first, then any point.
pub(crate) fn grip_at(path: &PathData, picked: Option<(usize, usize)>, view: View, pos: Pos2) -> Option<Grip> {
    let near = |p: Point| view.pos(p.x, p.y).distance(pos) <= GRIP;
    if let Some((si, ai)) = picked
        && let Some(a) = path.subpaths.get(si).and_then(|s| s.anchors.get(ai))
    {
        if a.has_out() && near(a.h_out) {
            return Some(Grip::Handle(si, ai, true));
        }
        if a.has_in() && near(a.h_in) {
            return Some(Grip::Handle(si, ai, false));
        }
    }
    path.anchors().find(|(_, _, a)| near(a.p)).map(|(si, ai, _)| Grip::Point(si, ai))
}

/// A path point: a small square, filled with the accent when picked.
fn paint_point(painter: &Painter, at: Pos2, accent: Color32, picked: bool) {
    let r = egui::Rect::from_center_size(at, egui::Vec2::splat(6.0));
    painter.rect_filled(r, 0.0, if picked { accent } else { Color32::WHITE });
    painter.rect_stroke(r, 0.0, Stroke::new(1.0, accent), StrokeKind::Inside);
}

/// A point's handles: a line out to each, and a round knob at its end.
fn paint_handles(painter: &Painter, view: View, a: &Anchor, accent: Color32) {
    let at = view.pos(a.p.x, a.p.y);
    for (has, h) in [(a.has_in(), a.h_in), (a.has_out(), a.h_out)] {
        if has {
            let end = view.pos(h.x, h.y);
            painter.line_segment([at, end], Stroke::new(1.0, accent));
            painter.circle_filled(end, 3.5, Color32::WHITE);
            painter.circle_stroke(end, 3.5, Stroke::new(1.0, accent));
        }
    }
}

impl EditorApp {
    /// The pen on the canvas: a press puts a point down, a drag pulls its handles out.
    pub(crate) fn pen_interaction(&mut self, ui: &egui::Ui, response: &Response, view: View, layout: &CardLayout) {
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        let (shift, free, pressed, down, latest) =
            ui.input(|i| (i.modifiers.shift, i.modifiers.command, i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.latest_pos()));
        let reach = if free { 0.0 } else { f64::from(crate::canvas::SNAP_REACH / view.zoom) };
        let targets = self.snap_targets(layout, |_| false);
        let last = self.pen.as_ref().and_then(|p| p.anchors.last()).map(|a| a.p);
        let pulling = self.pen.as_ref().is_some_and(|p| p.pulling);
        let pointer = latest.filter(|_| response.hovered() || pulling);
        // Snapped, or with Shift at a multiple of 45 degrees from the last point.
        let next = pointer.map(|p| {
            let raw = view.card_point(p);
            match (shift, last) {
                (true, Some(l)) => l + octant(raw - l),
                _ => snap_point(raw, &targets, reach),
            }
        });
        let parent = match (next, last) {
            (Some(at), None) => self.frame_at(layout, at).and_then(|id| layout.placed(id)).map(|p| (p.id, p.transform.inverse(), p.rect.origin())),
            _ => None,
        };
        let pen = self.pen.get_or_insert_with(Pen::default);
        pen.pointer = pointer;
        pen.next = next;
        if pressed
            && response.hovered()
            && let Some(at) = next
        {
            let on_first =
                pen.anchors.len() >= 2 && pointer.zip(pen.anchors.first()).is_some_and(|(p, a)| view.pos(a.p.x, a.p.y).distance(p) <= GRIP);
            if on_first {
                self.finish_pen(true);
                return;
            }
            if pen.anchors.is_empty() {
                pen.parent = parent;
            }
            pen.anchors.push(Anchor::corner(at));
            pen.pulling = true;
        }
        if pen.pulling {
            if !down {
                pen.pulling = false;
            } else if let (Some(p), Some(a)) = (pointer, pen.anchors.last_mut()) {
                let raw = view.card_point(p);
                let handle = if shift { a.p + octant(raw - a.p) } else { raw };
                *a = if (handle - a.p).hypot() * f64::from(view.zoom) > f64::from(PULL) { Anchor::smooth(a.p, handle) } else { Anchor::corner(a.p) };
            }
        }
    }

    /// Adds the pen's path (`closed`: back to its first point) as one `widget.add`, if it has two
    /// points; the pen is put down either way.
    pub(crate) fn finish_pen(&mut self, closed: bool) {
        let Some(pen) = self.pen.take() else { return };
        if pen.anchors.len() < 2 {
            return;
        }
        let mut path = PathData::single(SubPath::new(pen.anchors, closed)).to_bezpath();
        let (parent, into, origin) = pen.parent.map_or((None, Affine::IDENTITY, Point::ZERO), |(id, t, o)| (Some(id), t, o));
        // Inside a turned frame the path is drawn into the frame's own (turned) space.
        path.apply_affine(into);
        let Some((frame, d)) = hs_doc::shape::framed(&path) else { return };
        let layer = if self.layer == Layer::Background { "background" } else { "card" };
        let mut params = json!({
            "kind": "path", "layer": layer,
            "x": frame.x0 - origin.x, "y": frame.y0 - origin.y, "width": frame.width(), "height": frame.height(),
            "props": {"d": d},
        });
        if let Some(p) = parent {
            params["parent"] = json!(p.0);
        }
        self.run("widget.add", params);
    }

    /// Gives up the path being drawn; `false` when there is none. A path of some length is work: it
    /// is added and undone, so that Redo has it.
    pub(crate) fn throw_path_away(&mut self) -> bool {
        let points = self.pen.as_ref().map_or(0, |p| p.anchors.len());
        if points < 2 {
            self.pen = None;
            return points > 0;
        }
        let selected: Vec<u64> = self.session.selection.iter().map(|id| id.0).collect();
        self.finish_pen(false);
        self.run("edit.undo", serde_json::Value::Null);
        self.run("widget.select", json!({"ids": selected}));
        true
    }

    /// Takes back the pen's last point; `false` when there was none.
    pub(crate) fn pen_back(&mut self) -> bool {
        self.pen.as_mut().and_then(|p| p.anchors.pop()).is_some()
    }

    /// The path drawn so far, the segment the next click would add, and the points.
    pub(crate) fn paint_pen(&self, painter: &Painter, view: View) {
        let Some(pen) = &self.pen else { return };
        let accent = self.palette.accent;
        if let Some(last) = pen.anchors.last() {
            let so_far = PathData::single(SubPath::new(pen.anchors.clone(), false)).to_bezpath();
            paint::stroke_path(painter, view, &so_far, Stroke::new(1.5, accent), false);
            if !pen.pulling
                && let Some(next) = pen.next
            {
                let mut seg = BezPath::new();
                seg.move_to(last.p);
                seg.curve_to(last.h_out, next, next);
                paint::stroke_path(painter, view, &seg, Stroke::new(1.0, accent.gamma_multiply(0.6)), false);
            }
            paint_handles(painter, view, last, accent);
        }
        for (i, a) in pen.anchors.iter().enumerate() {
            paint_point(painter, view.pos(a.p.x, a.p.y), accent, i + 1 == pen.anchors.len());
        }
        // Over the first point of a path that can close: a ring says a click closes it.
        if pen.anchors.len() >= 2
            && let (Some(first), Some(p)) = (pen.anchors.first(), pen.pointer)
            && view.pos(first.p.x, first.p.y).distance(p) <= GRIP
        {
            painter.circle_stroke(view.pos(first.p.x, first.p.y), 8.0, Stroke::new(1.5, accent));
        }
    }

    /// Starts editing the points of `id`, if it is a path.
    pub(crate) fn edit_points(&mut self, id: WidgetId) {
        if self.session.stack().find_widget(id).is_some_and(|(_, w)| w.kind == WidgetKind::Path) {
            self.tool = Tool::Select;
            self.run("widget.select", json!({"ids": [id.0]}));
            self.nodes = Some(Nodes { id, picked: None, drag: None });
        }
    }

    /// The points of the path being edited, on the card as it shows (turned with it); `None` once
    /// it is gone or no path.
    fn node_path(&self, layout: &CardLayout) -> Option<PathData> {
        let n = self.nodes.as_ref()?;
        let p = layout.placed(n.id)?;
        let mut shown = p.outline.as_ref()?.path.clone();
        shown.apply_affine(p.transform);
        Some(PathData::from_bezpath(&shown))
    }

    /// Point editing on the canvas.
    pub(crate) fn node_interaction(&mut self, ui: &egui::Ui, response: &Response, view: View, layout: &CardLayout) {
        let Some(path) = self.node_path(layout) else {
            self.nodes = None;
            return;
        };
        let alone = ui.input(|i| i.modifiers.alt);
        let reach = f64::from(GRIP / view.zoom);
        let Some(n) = &mut self.nodes else { return };
        let id = n.id;
        if response.drag_started()
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
            && let Some(grip) = grip_at(&path, n.picked, view, origin)
        {
            n.picked = Some(grip.point());
            n.drag = Some(NodeDrag { grip, from: path.clone(), delta: hs_geom::Vec2::ZERO, alone });
        }
        if response.dragged()
            && let Some(d) = &mut n.drag
        {
            let v = response.drag_delta() / view.zoom;
            d.delta += hs_geom::Vec2::new(f64::from(v.x), f64::from(v.y));
            d.alone = alone;
        }
        if response.drag_stopped()
            && let Some(d) = n.drag.take()
        {
            let edited = moved(&d.from, d.grip, d.delta, d.alone);
            self.commit_points(id, &edited, layout);
            return;
        }
        let Some(pos) = response.interact_pointer_pos() else { return };
        if response.double_clicked() {
            match grip_at(&path, n.picked, view, pos) {
                Some(Grip::Point(si, ai)) => {
                    n.picked = Some((si, ai));
                    self.commit_points(id, &toggled(&path, si, ai), layout);
                }
                Some(Grip::Handle(..)) => {}
                None => {
                    if let Some((added, at)) = with_point_added(&path, view.card_point(pos), reach) {
                        n.picked = Some(at);
                        self.commit_points(id, &added, layout);
                    }
                }
            }
        } else if response.clicked() {
            let at = view.card_point(pos);
            match grip_at(&path, n.picked, view, pos) {
                Some(grip) => n.picked = Some(grip.point()),
                None if path.nearest(at).is_some_and(|(.., d)| d <= reach) => n.picked = None,
                None => {
                    // A click away from the path finishes and selects what is there.
                    self.nodes = None;
                    let hit = layout.hit_where(at, |p| self.on_layer(p));
                    self.run("widget.select", json!({"ids": hit.map(|h| vec![h.0]).unwrap_or_default()}));
                }
            }
        }
    }

    /// Removes the picked point (Delete while editing points); a path keeps two points at least.
    pub(crate) fn delete_point(&mut self) {
        let Some(layout) = self.layout().cloned() else { return };
        let Some((id, Some((si, ai)))) = self.nodes.as_ref().map(|n| (n.id, n.picked)) else { return };
        let Some(path) = self.node_path(&layout) else { return };
        match without(&path, si, ai) {
            Some(p) => {
                self.commit_points(id, &p, &layout);
                if let Some(n) = &mut self.nodes {
                    n.picked = None;
                }
            }
            None => self.status = "A path keeps two points at least: press Esc, then Delete, to remove the whole path.".into(),
        }
    }

    /// Stores `path` (on the card) as the edited path's frame and `d`, keeping its rotation: one
    /// undo step.
    fn commit_points(&mut self, id: WidgetId, path: &PathData, layout: &CardLayout) {
        let Some(p) = layout.placed(id) else { return };
        // Back into the parent's space, then upright: stored upright, it shows turned as before.
        let mut there = path.to_bezpath();
        there.apply_affine(p.parent_transform().inverse());
        let Some(upright) = hs_doc::shape::unturned(&there, p.rotation) else { return };
        let Some((frame, d)) = hs_doc::shape::framed(&upright) else { return };
        let Some((_, w)) = self.session.stack().find_widget(id) else { return };
        // The frame is measured from the parent's corner: where it is laid out, less where it is.
        let parent = p.rect.origin() - w.frame.origin();
        self.run(
            "widget.set",
            json!({"id": id.0, "x": frame.x0 - parent.x, "y": frame.y0 - parent.y, "width": frame.width(), "height": frame.height(), "props": {"d": d}}),
        );
    }

    /// The edited path's outline, its points, the picked point's handles, and how to use them.
    pub(crate) fn paint_nodes(&self, painter: &Painter, view: View, layout: &CardLayout, card_rect: egui::Rect) {
        let Some(n) = &self.nodes else { return };
        let Some(path) = self.node_path(layout) else { return };
        let shown = match &n.drag {
            Some(d) => moved(&d.from, d.grip, d.delta, d.alone),
            None => path,
        };
        let accent = self.palette.accent;
        paint::stroke_path(painter, view, &shown.to_bezpath(), Stroke::new(1.0, accent), false);
        if let Some((si, ai)) = n.picked
            && let Some(a) = shown.subpaths.get(si).and_then(|s| s.anchors.get(ai))
        {
            paint_handles(painter, view, a, accent);
        }
        for (si, ai, a) in shown.anchors() {
            paint_point(painter, view.pos(a.p.x, a.p.y), accent, n.picked == Some((si, ai)));
        }
        painter.text(
            card_rect.left_bottom() + egui::Vec2::new(0.0, 8.0),
            egui::Align2::LEFT_TOP,
            "Editing points: drag a point or a handle (Alt: one handle) · double-click the outline to add a point, a point to switch corner/smooth · Delete removes · Esc when done",
            egui::FontId::proportional(12.0),
            accent,
        );
    }
}

#[cfg(test)]
mod tests {
    use egui::Pos2;
    use hs_geom::kurbo::BezPath;
    use hs_geom::{Anchor, PathData, Point, SubPath, Vec2};

    use super::{Grip, grip_at, moved, toggled, with_point_added, without};
    use crate::paint::View;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    /// A triangle (corners) and an open curve whose middle point is smooth.
    fn shapes() -> PathData {
        let tri = SubPath::new(vec![Anchor::corner(p(0.0, 0.0)), Anchor::corner(p(100.0, 0.0)), Anchor::corner(p(50.0, 80.0))], true);
        let curve =
            SubPath::new(vec![Anchor::corner(p(200.0, 0.0)), Anchor::smooth(p(250.0, 50.0), p(270.0, 50.0)), Anchor::corner(p(300.0, 0.0))], false);
        PathData::new(vec![tri, curve])
    }

    #[test]
    fn dragging_moves_a_point_with_its_handles_or_one_handle() {
        let d = Vec2::new(10.0, -5.0);
        let a = moved(&shapes(), Grip::Point(1, 1), d, false).subpaths[1].anchors[1];
        assert_eq!((a.p, a.h_in, a.h_out), (p(260.0, 45.0), p(240.0, 45.0), p(280.0, 45.0)), "the handles come along");
        // The out handle pulled up: the smooth point's in handle turns to stay in line, at its length.
        let a = moved(&shapes(), Grip::Handle(1, 1, true), Vec2::new(-20.0, -20.0), false).subpaths[1].anchors[1];
        assert_eq!(a.h_out, p(250.0, 30.0));
        assert!((a.h_in.x - 250.0).abs() < 1e-9 && (a.h_in.y - 70.0).abs() < 1e-9, "{:?}", a.h_in);
        // With Alt the other handle stays where it was.
        let a = moved(&shapes(), Grip::Handle(1, 1, true), Vec2::new(-20.0, -20.0), true).subpaths[1].anchors[1];
        assert_eq!((a.h_out, a.h_in), (p(250.0, 30.0), p(230.0, 50.0)));
    }

    #[test]
    fn points_come_and_go_but_a_path_keeps_two() {
        let less = without(&shapes(), 0, 2);
        assert_eq!(less.as_ref().map(|p| p.subpaths[0].anchors.len()), Some(2), "a triangle loses a corner");
        // Taking one of a subpath's last two takes the subpath.
        let two = PathData::single(SubPath::new(vec![Anchor::corner(p(0.0, 0.0)), Anchor::corner(p(10.0, 0.0))], false));
        let both = PathData::new(vec![two.subpaths[0].clone(), shapes().subpaths[1].clone()]);
        assert_eq!(without(&both, 0, 0).map(|p| p.subpaths.len()), Some(1));
        assert!(without(&two, 0, 1).is_none(), "nothing would be left");
        // A point added on the triangle's bottom edge, half way along.
        let added = with_point_added(&shapes(), p(50.0, 1.0), 3.0);
        assert!(added.as_ref().is_some_and(|(path, at)| *at == (0, 1) && path.subpaths[0].anchors[1].p.distance(p(50.0, 0.0)) < 0.5));
        assert!(with_point_added(&shapes(), p(50.0, 40.0), 3.0).is_none(), "inside, far from the outline");
    }

    #[test]
    fn a_double_click_switches_corner_and_smooth() {
        let smooth = toggled(&shapes(), 0, 2).subpaths[0].anchors[2];
        assert!(smooth.has_in() && smooth.has_out(), "the corner got handles");
        let corner = toggled(&shapes(), 1, 1).subpaths[1].anchors[1];
        assert!(!corner.has_in() && !corner.has_out(), "the curve's point lost them");
    }

    #[test]
    fn a_press_takes_the_picked_points_handles_before_any_point() {
        let view = View { origin: Pos2::ZERO, zoom: 1.0 };
        let at = |x: f32, y: f32| Pos2::new(x, y);
        assert_eq!(grip_at(&shapes(), None, view, at(102.0, 1.0)), Some(Grip::Point(0, 1)));
        assert_eq!(grip_at(&shapes(), None, view, at(270.0, 50.0)), None, "handles show only on the picked point");
        assert_eq!(grip_at(&shapes(), Some((1, 1)), view, at(270.0, 50.0)), Some(Grip::Handle(1, 1, true)));
        assert_eq!(grip_at(&shapes(), Some((1, 1)), view, at(231.0, 51.0)), Some(Grip::Handle(1, 1, false)));
        assert_eq!(grip_at(&shapes(), None, view, at(150.0, 150.0)), None);
        // What the pen draws comes back as the same points.
        let drawn = shapes().to_bezpath();
        let back = PathData::from_bezpath(&BezPath::from_svg(&hs_doc::shape::svg(&drawn)).unwrap_or_default());
        assert_eq!(back.anchor_count(), 6);
    }
}
