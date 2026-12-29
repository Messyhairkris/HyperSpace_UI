//! The outlines of the drawn shapes that are not boxes (the style guide's geometry): polygons,
//! stars and paths, each fitted to the frame it is laid out in, and the paths any shape becomes.
//!
//! A path's `d` is SVG path data in any units. It is drawn scaled and moved so its outline fills
//! the frame, so resizing a path never rewrites `d`, and an icon's path copied from an SVG file
//! (in its own 24-unit box, say) works as it is. Editors that move a path's points write `d`
//! again measured from the new frame's corner ([`framed`]).

use hs_geom::kurbo::{Affine, BezPath, PathEl, Vec2};
use hs_geom::{PathData, Point, Rect, shapes};

use crate::{Value, Widget, WidgetKind, line_ends};

/// The fewest and the most sides a polygon, or points a star, may have.
pub const CORNERS: (u32, u32) = (3, 60);

/// A star's inner radius over its outer unless it says otherwise: the five-pointed star whose
/// shoulders line up.
pub const STAR_RATIO: f64 = 0.382;

/// The outline of a polygon, star or path laid out in `rect`, reading its properties through
/// `prop`. `None` for every other kind, and for a path whose `d` does not parse or draws nothing.
pub fn outline(kind: WidgetKind, rect: Rect, prop: impl Fn(&str) -> Value) -> Option<BezPath> {
    let count = |name: &str, usual: f64| {
        let n = prop(name).as_number().filter(|n| n.is_finite()).unwrap_or(usual).round();
        n.clamp(f64::from(CORNERS.0), f64::from(CORNERS.1)) as u32
    };
    let natural = match kind {
        WidgetKind::Polygon => shapes::polygon(Point::ZERO, 1.0, count("sides", 6.0), 0.0).to_bezpath(),
        WidgetKind::Star => {
            let ratio = prop("ratio").as_number().filter(|r| r.is_finite()).unwrap_or(STAR_RATIO).clamp(0.05, 1.0);
            shapes::star(Point::ZERO, 1.0, ratio, count("points", 5.0), 0.0).to_bezpath()
        }
        WidgetKind::Path => BezPath::from_svg(&prop("d").as_text()).ok()?,
        _ => return None,
    };
    fitted(&natural, rect)
}

/// The outline of `w` drawn in a frame of its size with its corner at the origin, for the kinds
/// that can become a path: a rectangle (rounded corners as curves), an ellipse, a line, a
/// polygon, a star or a path. `None` for any other kind.
pub fn as_path(w: &Widget) -> Option<BezPath> {
    let rect = Rect::from_origin_size(Point::ZERO, w.frame.size());
    match w.kind {
        WidgetKind::Rectangle if w.style.corner_radius > 0.0 => Some(shapes::rounded_rectangle(rect, w.style.corner_radius).to_bezpath()),
        WidgetKind::Rectangle => Some(shapes::rectangle(rect).to_bezpath()),
        WidgetKind::Ellipse => Some(shapes::ellipse(rect).to_bezpath()),
        WidgetKind::Line => {
            let (a, b) = line_ends(rect, w.prop("rising").is_truthy());
            Some(shapes::line(a, b).to_bezpath())
        }
        kind => outline(kind, rect, |name| w.prop(name).clone()),
    }
}

/// The tight box round `path` (curves measured at their extremes, not their handles); `None`
/// when it draws nothing or reaches no finite point.
pub fn bounds(path: &BezPath) -> Option<Rect> {
    PathData::from_bezpath(path).bounds().filter(|b| b.is_finite())
}

/// `path` scaled and moved so its bounds fill `rect`. Along an axis it has no extent in (a level
/// or upright line) it is only moved, to the middle of `rect`.
pub fn fitted(path: &BezPath, rect: Rect) -> Option<BezPath> {
    let b = bounds(path)?;
    let axis = |want: f64, have: f64, at: f64, mid: f64| if have > 1e-9 { (want / have, at) } else { (1.0, mid) };
    let (sx, x) = axis(rect.width(), b.width(), rect.x0, rect.center().x);
    let (sy, y) = axis(rect.height(), b.height(), rect.y0, rect.center().y);
    let a = Affine::translate(Vec2::new(x, y)) * Affine::scale_non_uniform(sx, sy) * Affine::translate(-b.origin().to_vec2());
    let mut out = path.clone();
    out.apply_affine(a);
    Some(out)
}

/// The upright path that, fitted to its own bounds and turned `degrees` clockwise about their
/// centre, lies exactly where `path` is: what a point editor stores for a turned path, whose
/// frame is then [`framed`] of the result. `None` when `path` draws nothing.
pub fn unturned(path: &BezPath, degrees: f64) -> Option<BezPath> {
    let turn = Affine::rotate(degrees.to_radians());
    let mut upright = path.clone();
    upright.apply_affine(turn.inverse());
    // Turned about the origin it lies right; turned about its own centre it is off by this much.
    let c = bounds(&upright)?.center();
    upright.apply_affine(Affine::translate((turn * c) - c));
    Some(upright)
}

/// The frame a path drawn at these coordinates sits in (its bounds), and its `d` measured from
/// that frame's corner: what the pen and the point editor store.
pub fn framed(path: &BezPath) -> Option<(Rect, String)> {
    let b = bounds(path)?;
    let mut local = path.clone();
    local.apply_affine(Affine::translate(-b.origin().to_vec2()));
    Some((b, svg(&local)))
}

/// `path` as SVG path data, every number rounded to a thousandth (short, stable files).
pub fn svg(path: &BezPath) -> String {
    let num = |v: f64| {
        let r = (v * 1000.0).round() / 1000.0;
        // No "-0".
        if r == 0.0 { "0".to_string() } else { r.to_string() }
    };
    let pt = |p: Point| format!("{} {}", num(p.x), num(p.y));
    let words: Vec<String> = path
        .elements()
        .iter()
        .map(|el| match *el {
            PathEl::MoveTo(p) => format!("M{}", pt(p)),
            PathEl::LineTo(p) => format!("L{}", pt(p)),
            PathEl::QuadTo(a, b) => format!("Q{} {}", pt(a), pt(b)),
            PathEl::CurveTo(a, b, c) => format!("C{} {} {}", pt(a), pt(b), pt(c)),
            PathEl::ClosePath => "Z".to_string(),
        })
        .collect();
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use hs_geom::kurbo::BezPath;
    use hs_geom::{Point, Rect};

    use super::{as_path, bounds, fitted, framed, outline, svg};
    use crate::{Value, Widget, WidgetId, WidgetKind};

    fn near(a: Rect, b: Rect) -> bool {
        [(a.x0, b.x0), (a.y0, b.y0), (a.x1, b.x1), (a.y1, b.y1)].iter().all(|(p, q)| (p - q).abs() < 1e-6)
    }

    #[test]
    fn polygons_and_stars_fill_their_frame_whatever_its_shape() {
        let rect = Rect::new(10.0, 20.0, 210.0, 120.0);
        for (kind, prop, n, corners) in
            [(WidgetKind::Polygon, "sides", 6.0, 6), (WidgetKind::Polygon, "sides", 3.0, 3), (WidgetKind::Star, "points", 5.0, 10)]
        {
            let path = outline(kind, rect, |p| if p == prop { Value::Number(n) } else { Value::Null });
            let path = path.unwrap_or_default();
            assert!(bounds(&path).is_some_and(|b| near(b, rect)), "{kind:?} {n}: {:?}", bounds(&path));
            // A move, a line to each corner (the last back to the first), a close.
            assert_eq!(path.elements().len(), corners + 2, "{kind:?} {n}");
        }
        // Out-of-range counts are held to 3..60.
        let few = outline(WidgetKind::Polygon, rect, |p| if p == "sides" { Value::Number(1.0) } else { Value::Null });
        assert_eq!(few.map(|p| p.elements().len()), Some(5));
        let many = outline(WidgetKind::Star, rect, |p| if p == "points" { Value::Number(500.0) } else { Value::Null });
        assert_eq!(many.map(|p| p.elements().len()), Some(122));
        assert!(outline(WidgetKind::Rectangle, rect, |_| Value::Null).is_none(), "a box has no outline here");
    }

    #[test]
    fn a_path_is_scaled_to_its_frame_and_a_bad_one_draws_nothing() {
        fn d(s: &'static str) -> impl Fn(&str) -> Value {
            move |p| if p == "d" { Value::from(s) } else { Value::Null }
        }
        // A 24-unit icon square drawn in a 48 x 96 frame at (100, 100).
        let rect = Rect::new(100.0, 100.0, 148.0, 196.0);
        let icon = outline(WidgetKind::Path, rect, d("M2 2H22V22H2Z"));
        assert!(icon.as_ref().and_then(bounds).is_some_and(|b| near(b, rect)));
        // A level line in a frame 10 high sits across its middle.
        let level = outline(WidgetKind::Path, Rect::new(0.0, 0.0, 100.0, 10.0), d("M0 0H50"));
        assert!(level.as_ref().and_then(bounds).is_some_and(|b| near(b, Rect::new(0.0, 5.0, 100.0, 5.0))), "{level:?}");
        assert!(outline(WidgetKind::Path, rect, d("M0 0 L 10")).is_none(), "does not parse");
        assert!(outline(WidgetKind::Path, rect, d("")).is_none(), "draws nothing");
        // A curve's box is its extremes, not its handles: this arch peaks at y = 15, not 0.
        let arch = BezPath::from_svg("M0 60 C40 0 120 0 160 60").unwrap_or_default();
        assert!(bounds(&arch).is_some_and(|b| (b.y0 - 15.0).abs() < 1e-6), "{:?}", bounds(&arch));
    }

    #[test]
    fn framed_paths_come_back_where_they_were_drawn() {
        let drawn = BezPath::from_svg("M110 40 L150 80 C160 90 170 60 130 50 Z").unwrap_or_default();
        let framed = framed(&drawn);
        assert!(framed.is_some());
        let (frame, d) = framed.unwrap_or_default();
        assert!(d.starts_with("M0 0 L40 40"), "{d}");
        let back = outline(WidgetKind::Path, frame, |p| if p == "d" { Value::from(d.as_str()) } else { Value::Null });
        let back = back.unwrap_or_default();
        for (a, b) in back.elements().iter().zip(drawn.elements()) {
            let pts = |e: &hs_geom::kurbo::PathEl| match *e {
                hs_geom::kurbo::PathEl::MoveTo(p) | hs_geom::kurbo::PathEl::LineTo(p) => vec![p],
                hs_geom::kurbo::PathEl::CurveTo(a, b, c) => vec![a, b, c],
                _ => vec![],
            };
            for (p, q) in pts(a).into_iter().zip(pts(b)) {
                assert!(p.distance(q) < 1e-2, "{p:?} vs {q:?}");
            }
        }
        assert_eq!(svg(&BezPath::from_svg("M0.1234 -0.0001 L1e-9 2").unwrap_or_default()), "M0.123 0 L0 2");
    }

    #[test]
    fn a_turned_path_comes_back_upright_where_it_was() {
        let drawn = BezPath::from_svg("M100 100 L180 100 L180 140 C150 170 120 170 100 140 Z").unwrap_or_default();
        for degrees in [0.0, 30.0, -90.0, 180.0] {
            // What a path stored upright and turned about its frame's centre shows.
            let frame = bounds(&drawn).unwrap_or_default();
            let mut shown = drawn.clone();
            shown.apply_affine(hs_geom::kurbo::Affine::rotate_about(f64::to_radians(degrees), frame.center()));
            let back = super::unturned(&shown, degrees).unwrap_or_default();
            for (a, b) in back.elements().iter().zip(drawn.elements()) {
                let (p, q) = (a.end_point().unwrap_or_default(), b.end_point().unwrap_or_default());
                assert!(p.distance(q) < 1e-6, "{degrees}°: {p:?} vs {q:?}");
            }
        }
    }

    #[test]
    fn shapes_become_paths_with_the_same_outline() {
        let w = |kind| Widget::new(WidgetId(1), kind, "W", Rect::new(50.0, 50.0, 210.0, 170.0));
        let whole = Rect::new(0.0, 0.0, 160.0, 120.0);
        for kind in [WidgetKind::Rectangle, WidgetKind::Ellipse, WidgetKind::Polygon, WidgetKind::Star, WidgetKind::Path] {
            let path = as_path(&w(kind));
            assert!(path.as_ref().and_then(bounds).is_some_and(|b| near(b, whole)), "{kind:?}: {:?}", path.as_ref().and_then(bounds));
        }
        let mut rounded = w(WidgetKind::Rectangle);
        rounded.style.corner_radius = 12.0;
        let curves = as_path(&rounded).map_or(0, |p| p.elements().iter().filter(|e| matches!(e, hs_geom::kurbo::PathEl::CurveTo(..))).count());
        assert_eq!(curves, 4, "a curve round each corner");
        let mut line = w(WidgetKind::Line);
        line.props.insert("rising".into(), Value::Bool(true));
        let ends: Vec<Point> = as_path(&line).map(|p| p.elements().iter().filter_map(|e| e.end_point()).collect()).unwrap_or_default();
        assert_eq!(ends, vec![Point::new(0.0, 120.0), Point::new(160.0, 0.0)]);
        assert!(as_path(&w(WidgetKind::Button)).is_none());
        let fit = fitted(&BezPath::from_svg("M0 0H1V1Z").unwrap_or_default(), whole);
        assert!(fit.as_ref().and_then(bounds).is_some_and(|b| near(b, whole)));
    }
}
