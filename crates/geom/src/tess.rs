//! Filling any outline with triangles. egui fills only convex polygons, and a star, a letter or a
//! pen drawing is rarely one, so a front end asks for the triangles here instead.
//!
//! The outline is cut into straight pieces ([`polylines`]), then swept top to bottom in bands that
//! no edge starts, ends or crosses inside. Within a band the edges keep their order, so the parts
//! between them that the fill rule paints are trapezoids: two triangles each.

use craft_geom::kurbo::{BezPath, PathEl, Point};

use crate::Color;

/// One filled triangle.
pub type Triangle = [Point; 3];

/// The subpaths of `path` as polylines, each curve cut into straight pieces that stay within
/// `tolerance` of it, with whether the subpath was closed. A closing point that repeats the first
/// is dropped.
pub fn polylines(path: &BezPath, tolerance: f64) -> Vec<(Vec<Point>, bool)> {
    let mut out: Vec<(Vec<Point>, bool)> = Vec::new();
    // After a close, a segment without its own move starts again from the subpath's first point.
    let mut restart: Option<Point> = None;
    craft_geom::flatten(path.elements().iter().copied(), tolerance.max(1e-6), |el| match el {
        PathEl::MoveTo(p) => {
            out.push((vec![p], false));
            restart = None;
        }
        PathEl::LineTo(p) => {
            if let Some(start) = restart.take() {
                out.push((vec![start], false));
            }
            match out.last_mut() {
                Some((points, _)) => points.push(p),
                None => out.push((vec![p], false)),
            }
        }
        PathEl::ClosePath => {
            if let Some((points, closed)) = out.last_mut() {
                *closed = true;
                if points.len() > 1 && points.first() == points.last() {
                    points.pop();
                }
                restart = points.first().copied();
            }
        }
        // `flatten` hands on only moves, lines and closes.
        PathEl::QuadTo(..) | PathEl::CurveTo(..) => {}
    });
    out
}

/// An edge of the outline, its ends ordered top to bottom; `wind` says which way it ran.
#[derive(Clone, Copy)]
struct Edge {
    top: Point,
    bottom: Point,
    wind: i32,
}

impl Edge {
    fn x_at(&self, y: f64) -> f64 {
        self.top.x + (self.bottom.x - self.top.x) * (y - self.top.y) / (self.bottom.y - self.top.y)
    }
}

/// Where `a` and `b` cross strictly inside both, as a height.
fn crossing(a: &Edge, b: &Edge) -> Option<f64> {
    let (da, db) = (a.bottom - a.top, b.bottom - b.top);
    let denom = da.cross(db);
    if denom.abs() < 1e-12 {
        return None;
    }
    let w = b.top - a.top;
    let (t, u) = (w.cross(db) / denom, w.cross(da) / denom);
    (t > 0.0 && t < 1.0 && u > 0.0 && u < 1.0).then_some(a.top.y + t * da.y)
}

/// The triangles that fill `path`, every subpath closed (a fill closes an open path, as SVG's
/// does), by the non-zero winding rule or with `even_odd` the even-odd rule. Curves are cut into
/// straight pieces within `tolerance`. The triangles do not overlap.
pub fn fill(path: &BezPath, tolerance: f64, even_odd: bool) -> Vec<Triangle> {
    let mut edges: Vec<Edge> = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    for (points, _) in polylines(path, tolerance) {
        if points.len() < 3 {
            continue;
        }
        for (i, &a) in points.iter().enumerate() {
            let b = points[(i + 1) % points.len()];
            if !(a.is_finite() && b.is_finite()) {
                continue;
            }
            ys.push(a.y);
            // A level edge bounds no band.
            if a.y != b.y {
                let (top, bottom, wind) = if a.y < b.y { (a, b, 1) } else { (b, a, -1) };
                edges.push(Edge { top, bottom, wind });
            }
        }
    }
    edges.sort_by(|a, b| a.top.y.total_cmp(&b.top.y));
    // Edges swap places where they cross: a band must end there too.
    for (i, a) in edges.iter().enumerate() {
        for b in edges[i + 1..].iter().take_while(|b| b.top.y < a.bottom.y) {
            if let Some(y) = crossing(a, b) {
                ys.push(y);
            }
        }
    }
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let inside = |w: i32| if even_odd { w % 2 != 0 } else { w != 0 };
    let mut out = Vec::new();
    let (mut next, mut live, mut row) = (0, Vec::new(), Vec::new());
    for band in ys.windows(2) {
        let (y0, y1) = (band[0], band[1]);
        let mid = (y0 + y1) / 2.0;
        while next < edges.len() && edges[next].top.y <= mid {
            live.push(next);
            next += 1;
        }
        live.retain(|&i| edges[i].bottom.y > mid);
        row.clear();
        row.extend(live.iter().map(|&i| {
            let e = &edges[i];
            (e.x_at(mid), e.x_at(y0), e.x_at(y1), e.wind)
        }));
        row.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut winding = 0;
        let mut left = None;
        for &(_, x0, x1, wind) in &row {
            let was = inside(winding);
            winding += wind;
            match (was, inside(winding), left) {
                (false, true, _) => left = Some((x0, x1)),
                (true, false, Some((l0, l1))) => {
                    let (a, b, c, d) = (Point::new(l0, y0), Point::new(x0, y0), Point::new(x1, y1), Point::new(l1, y1));
                    out.push([a, b, c]);
                    out.push([a, c, d]);
                    left = None;
                }
                _ => {}
            }
        }
    }
    out
}

/// A triangle with a colour at each corner.
pub type Shaded = [(Point, Color); 3];

/// `a` mixed `k` (0 to 1) of the way to `b`, channel by channel.
fn mix(a: Color, b: Color, k: f64) -> Color {
    let ch = |x: u8, y: u8| (f64::from(x) + (f64::from(y) - f64::from(x)) * k.clamp(0.0, 1.0)).round().clamp(0.0, 255.0) as u8;
    Color::rgba(ch(a.r, b.r), ch(a.g, b.g), ch(a.b, b.b), ch(a.a, b.a))
}

/// `triangles` coloured by a linear gradient from `from` to `to`: `stops` are (place 0 to 1,
/// colour) in order, at least one; before the first and past the last their colours hold. Each
/// triangle is cut where it crosses a stop, so the colours between stops mix exactly as a
/// gradient's do when a GPU blends each piece's corners.
pub fn graded(triangles: &[Triangle], from: Point, to: Point, stops: &[(f64, Color)]) -> Vec<Shaded> {
    let Some((&(first_at, first), &(_, last))) = stops.first().zip(stops.last()) else { return Vec::new() };
    let axis = to - from;
    let length = axis.hypot2();
    let t_of = |p: Point| if length > 0.0 { (p - from).dot(axis) / length } else { 0.0 };
    let color_at = |t: f64| {
        if t <= first_at {
            return first;
        }
        for pair in stops.windows(2) {
            let ((a_at, a), (b_at, b)) = (pair[0], pair[1]);
            if t <= b_at {
                return if b_at > a_at { mix(a, b, (t - a_at) / (b_at - a_at)) } else { b };
            }
        }
        last
    };
    // The bands: before the first stop, between each pair, past the last.
    let mut edges = vec![f64::NEG_INFINITY];
    edges.extend(stops.iter().map(|s| s.0));
    edges.push(f64::INFINITY);
    let mut out = Vec::new();
    for tri in triangles {
        let ts = tri.map(t_of);
        let (lo_t, hi_t) = (ts.iter().copied().fold(f64::INFINITY, f64::min), ts.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        for band in edges.windows(2) {
            let (lo, hi) = (band[0], band[1]);
            // A band the triangle does not reach (a triangle with no extent along the line has
            // no area either).
            if hi <= lo_t || lo >= hi_t {
                continue;
            }
            // The triangle clipped to lo <= t <= hi: a convex polygon, fanned out.
            let mut poly: Vec<(Point, f64)> = tri.iter().copied().zip(ts).collect();
            poly = clip(&poly, lo, true);
            poly = clip(&poly, hi, false);
            if let Some(&(p0, t0)) = poly.first() {
                for w in poly[1..].windows(2) {
                    let ((p1, t1), (p2, t2)) = (w[0], w[1]);
                    out.push([(p0, color_at(t0)), (p1, color_at(t1)), (p2, color_at(t2))]);
                }
            }
        }
    }
    out
}

/// The part of convex `poly` (points with their place along a gradient) where the place is at
/// least `edge` (`keep_above`) or at most `edge`.
fn clip(poly: &[(Point, f64)], edge: f64, keep_above: bool) -> Vec<(Point, f64)> {
    if !edge.is_finite() {
        return poly.to_vec();
    }
    let inside = |t: f64| if keep_above { t >= edge } else { t <= edge };
    let mut out = Vec::new();
    for (i, &(p, t)) in poly.iter().enumerate() {
        let (q, u) = poly[(i + 1) % poly.len()];
        if inside(t) {
            out.push((p, t));
        }
        if inside(t) != inside(u) && (u - t).abs() > 1e-12 {
            let k = (edge - t) / (u - t);
            out.push((p + (q - p) * k, edge));
        }
    }
    out
}

/// A soft edge round `path`'s outline, for shadows: triangles whose corners carry a weight, 1
/// from the outline out to `spread` and then falling to 0 at `spread + blur`. Each subpath is
/// taken as closed and as solid, its edge pushed away from its own inside. Outward corners are
/// rounded, as a blurred shadow is, so a star's points do not throw long rays; inward corners
/// meet at a mitre.
pub fn halo(path: &BezPath, tolerance: f64, spread: f64, blur: f64) -> Vec<[(Point, f64); 3]> {
    use craft_geom::kurbo::Vec2;
    let (spread, blur) = (spread.max(0.0), blur.max(0.0));
    let mut out = Vec::new();
    for (mut points, _) in polylines(path, tolerance) {
        points.dedup_by(|a, b| (*a - *b).hypot() < 1e-9);
        while points.len() > 1 && points.first().zip(points.last()).is_some_and(|(a, b)| (*a - *b).hypot() < 1e-9) {
            points.pop();
        }
        let n = points.len();
        if n < 3 {
            continue;
        }
        // Outward for a positive (clockwise on screen) area is to the left of each edge's
        // direction turned a quarter: (dy, -dx).
        let area: f64 = (0..n).map(|i| points[i].to_vec2().cross(points[(i + 1) % n].to_vec2())).sum();
        let side = if area >= 0.0 { 1.0 } else { -1.0 };
        let normal = |a: Point, b: Point| {
            let d = b - a;
            Vec2::new(d.y, -d.x) * (side / d.hypot())
        };
        let edge_normals: Vec<Vec2> = (0..n).map(|i| normal(points[i], points[(i + 1) % n])).collect();
        // A corner turns outward when the outline bends the same way as its area winds.
        let outward: Vec<bool> = (0..n)
            .map(|i| {
                let (before, at, after) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n]);
                (at - before).cross(after - at) * side > 1e-12
            })
            .collect();
        // At an inward corner both edges' offsets end on the mean normal, lengthened so they stay
        // parallel (at most twice).
        let mitre = |i: usize| {
            let (a, b) = (edge_normals[(i + n - 1) % n], edge_normals[i]);
            let m = a + b;
            let len = m.hypot();
            if len < 1e-9 {
                return b;
            }
            let m = m / len;
            m / m.dot(b).max(0.5)
        };
        let mut band = |p: Point, q: Point, np: Vec2, nq: Vec2| {
            let (p_in, q_in) = (p + np * spread, q + nq * spread);
            let (p_out, q_out) = (p + np * (spread + blur), q + nq * (spread + blur));
            if spread > 0.0 {
                out.push([(p, 1.0), (q, 1.0), (q_in, 1.0)]);
                out.push([(p, 1.0), (q_in, 1.0), (p_in, 1.0)]);
            }
            if blur > 0.0 {
                out.push([(p_in, 1.0), (q_in, 1.0), (q_out, 0.0)]);
                out.push([(p_in, 1.0), (q_out, 0.0), (p_out, 0.0)]);
            }
        };
        for i in 0..n {
            let j = (i + 1) % n;
            let e = edge_normals[i];
            let np = if outward[i] { e } else { mitre(i) };
            let nq = if outward[j] { e } else { mitre(j) };
            band(points[i], points[j], np, nq);
        }
        // Round outward corners: a fan from the edge before's normal to the edge after's.
        for i in (0..n).filter(|&i| outward[i]) {
            let (a, b) = (edge_normals[(i + n - 1) % n], edge_normals[i]);
            let turn = a.cross(b).atan2(a.dot(b));
            let steps = (turn.abs() / (std::f64::consts::PI / 12.0)).ceil().max(1.0);
            let rotate = |v: Vec2, t: f64| {
                let (s, c) = t.sin_cos();
                Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c)
            };
            let p = points[i];
            let count = steps as usize;
            for k in 0..count {
                let (u, v) = (rotate(a, turn * k as f64 / steps), rotate(a, turn * (k + 1) as f64 / steps));
                if spread > 0.0 {
                    out.push([(p, 1.0), (p + u * spread, 1.0), (p + v * spread, 1.0)]);
                }
                if blur > 0.0 {
                    let (u_in, v_in) = (p + u * spread, p + v * spread);
                    let (u_out, v_out) = (p + u * (spread + blur), p + v * (spread + blur));
                    out.push([(u_in, 1.0), (v_in, 1.0), (v_out, 0.0)]);
                    out.push([(u_in, 1.0), (v_out, 0.0), (u_out, 0.0)]);
                }
            }
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use craft_geom::kurbo::{BezPath, Circle, Point, Shape};

    use super::{Triangle, fill, graded, halo, polylines};
    use crate::Color;

    fn area(tris: &[Triangle]) -> f64 {
        tris.iter().map(|[a, b, c]| ((*b - *a).cross(*c - *a) / 2.0).abs()).sum()
    }

    fn path(svg: &str) -> BezPath {
        BezPath::from_svg(svg).unwrap_or_default()
    }

    #[test]
    fn convex_and_concave_outlines_fill_their_area() {
        assert!((area(&fill(&path("M0 0H10V10H0Z"), 0.1, false)) - 100.0).abs() < 1e-9, "a square");
        // An L: concave, 100 - 25.
        assert!((area(&fill(&path("M0 0H10V5H5V10H0Z"), 0.1, false)) - 75.0).abs() < 1e-9, "an L");
        // A five-pointed star: its own area, measured by kurbo.
        let star = path("M50 0L61 35H98L68 57L79 91L50 70L21 91L32 57L2 35H39Z");
        assert!((area(&fill(&star, 0.1, false)) - star.area().abs()).abs() < 1e-6, "a star");
        // An open path fills as if closed: a triangle.
        assert!((area(&fill(&path("M0 0L10 0L0 10"), 0.1, false)) - 50.0).abs() < 1e-9, "open");
        // A circle, curves cut within the tolerance: close to pi r squared.
        let circle = Circle::new((0.0, 0.0), 10.0).to_path(0.01);
        assert!((area(&fill(&circle, 0.01, false)) - std::f64::consts::PI * 100.0).abs() < 0.5, "a circle");
    }

    #[test]
    fn the_fill_rule_decides_overlaps_and_holes() {
        // Two squares drawn the same way round, overlapping by 5 x 10.
        let both = path("M0 0H10V10H0Z M5 0H15V10H5Z");
        assert!((area(&fill(&both, 0.1, false)) - 150.0).abs() < 1e-9, "non-zero: the union");
        assert!((area(&fill(&both, 0.1, true)) - 100.0).abs() < 1e-9, "even-odd: the overlap is a hole");
        // A square with a smaller one drawn the other way round inside: a hole either way.
        let ring = path("M0 0H10V10H0Z M3 3V7H7V3Z");
        assert!((area(&fill(&ring, 0.1, false)) - 84.0).abs() < 1e-9, "a hole");
        // A pentagram drawn as one crossing line: the middle is wound twice.
        let pentagram = path("M50 0L79 91L2 35H98L21 91Z");
        let (nonzero, evenodd) = (area(&fill(&pentagram, 0.1, false)), area(&fill(&pentagram, 0.1, true)));
        assert!(nonzero > evenodd + 100.0, "non-zero fills the centre that even-odd leaves: {nonzero} vs {evenodd}");
    }

    #[test]
    fn nothing_to_fill_gives_no_triangles() {
        assert!(fill(&path("M0 0L10 10"), 0.1, false).is_empty(), "a line has no inside");
        assert!(fill(&BezPath::new(), 0.1, false).is_empty());
    }

    #[test]
    fn a_gradient_colours_every_corner_by_where_it_lies() {
        let (red, blue, white) = (Color::rgb(255, 0, 0), Color::rgb(0, 0, 255), Color::WHITE);
        let square = fill(&path("M0 0H100V100H0Z"), 0.1, false);
        // Left to right: red at 20, white at 50, blue at 80; held outside them.
        let stops = [(0.2, red), (0.5, white), (0.8, blue)];
        let shaded = graded(&square, Point::new(0.0, 50.0), Point::new(100.0, 50.0), &stops);
        let area: f64 = shaded.iter().map(|[a, b, c]| ((b.0 - a.0).cross(c.0 - a.0) / 2.0).abs()).sum();
        assert!((area - 10_000.0).abs() < 1e-6, "the pieces still cover the square: {area}");
        let want = |x: f64| -> Color {
            let k = |t: f64| (t * 255.0f64).round() as u8;
            match x {
                x if x <= 20.0 => red,
                x if x <= 50.0 => Color::rgb(255, k((x - 20.0) / 30.0), k((x - 20.0) / 30.0)),
                x if x <= 80.0 => Color::rgb(k(1.0 - (x - 50.0) / 30.0), k(1.0 - (x - 50.0) / 30.0), 255),
                _ => blue,
            }
        };
        for (p, c) in shaded.iter().flatten() {
            let w = want(p.x);
            let near = |a: u8, b: u8| a.abs_diff(b) <= 1;
            assert!(near(c.r, w.r) && near(c.g, w.g) && near(c.b, w.b), "at x {}: {c:?}, want {w:?}", p.x);
        }
        // Every piece lies within one band, so no corner of a piece crosses a stop.
        assert!(shaded.len() > square.len(), "cut at the stops");
    }

    #[test]
    fn a_halo_rings_the_outline() {
        // A 10 x 10 square, 1 of spread and 2 of blur: the ring out to 3, its corners rounded,
        // covers four 10 x 3 sides and a circle of radius 3 (cut into 24 straight pieces).
        let ring = halo(&path("M0 0H10V10H0Z"), 0.1, 1.0, 2.0);
        let area: f64 = ring.iter().map(|[a, b, c]| ((b.0 - a.0).cross(c.0 - a.0) / 2.0).abs()).sum();
        let polygon = 24.0 / 2.0 * 9.0 * (std::f64::consts::TAU / 24.0).sin();
        assert!((area - (120.0 + polygon)).abs() < 1e-6, "{area}");
        // The same drawn the other way round rings outwards too.
        let back = halo(&path("M0 0V10H10V0Z"), 0.1, 1.0, 2.0);
        assert!(back.iter().flatten().all(|(p, _)| p.x <= 0.0 || p.x >= 10.0 || p.y <= 0.0 || p.y >= 10.0), "nothing inside");
        // Weights: 1 on the outline and out to the spread, 0 at the far edge.
        let outside = |p: Point| {
            let (dx, dy) = ((-p.x).max(p.x - 10.0).max(0.0), (-p.y).max(p.y - 10.0).max(0.0));
            dx.hypot(dy)
        };
        assert!(ring.iter().flatten().all(|(p, w)| (*w == 1.0) == (outside(*p) <= 1.0 + 1e-9)));
        // A sharp star's shadow reaches no further than spread and blur beyond its points.
        let star = path("M50 0L61 35H98L68 57L79 91L50 70L21 91L32 57L2 35H39Z");
        let far = halo(&star, 0.1, 0.0, 10.0).iter().flatten().map(|(p, _)| p.y).fold(f64::INFINITY, f64::min);
        assert!((far - -10.0).abs() < 1e-6, "{far}");
    }

    #[test]
    fn polylines_keep_subpaths_and_whether_they_close() {
        let lines = polylines(&path("M0 0H10V10Z M20 0L30 0"), 0.1);
        assert_eq!(lines.len(), 2);
        assert_eq!((lines[0].0.len(), lines[0].1), (3, true));
        assert_eq!((lines[1].0.len(), lines[1].1), (2, false));
    }
}
