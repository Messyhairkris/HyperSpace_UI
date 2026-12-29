//! Snapping and smart guides for the editor: plain geometry in card units, so any front end
//! (egui now, Android later) shows the same guides.
//!
//! A rectangle offers three vertical lines (left, centre, right) and three horizontal ones (top,
//! middle, bottom). A moving rectangle snaps when one of its lines comes within `reach` of a
//! target's line; the guides are the lines it then shares with each target.

use hs_geom::Rect;

/// A guide to draw: a vertical line at `x` from `y0` to `y1`, or a horizontal one at `y`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Guide {
    Vertical { x: f64, y0: f64, y1: f64 },
    Horizontal { y: f64, x0: f64, x1: f64 },
}

/// The vertical lines of `r`: left, centre, right.
pub fn xs(r: Rect) -> [f64; 3] {
    [r.x0, (r.x0 + r.x1) / 2.0, r.x1]
}

/// The horizontal lines of `r`: top, middle, bottom.
pub fn ys(r: Rect) -> [f64; 3] {
    [r.y0, (r.y0 + r.y1) / 2.0, r.y1]
}

/// The shift `(dx, dy)` that brings the nearest of the moving lines onto a target's line, each
/// axis on its own and only within `reach`; 0 on an axis with nothing in reach.
pub fn snap(moving_xs: &[f64], moving_ys: &[f64], targets: &[Rect], reach: f64) -> (f64, f64) {
    let dx = nearest(moving_xs, targets.iter().flat_map(|t| xs(*t)), reach);
    let dy = nearest(moving_ys, targets.iter().flat_map(|t| ys(*t)), reach);
    (dx, dy)
}

fn nearest(moving: &[f64], lines: impl Iterator<Item = f64>, reach: f64) -> f64 {
    let mut best: Option<f64> = None;
    for line in lines {
        for &m in moving {
            let d = line - m;
            if d.abs() <= reach && best.is_none_or(|b| d.abs() < b.abs()) {
                best = Some(d);
            }
        }
    }
    best.unwrap_or(0.0)
}

/// The guides `r` shares with `targets`: one per line in common, long enough to join the two.
pub fn guides(r: Rect, targets: &[Rect]) -> Vec<Guide> {
    const SAME: f64 = 1e-6;
    let mut out: Vec<Guide> = Vec::new();
    for t in targets {
        for x in xs(r) {
            if xs(*t).iter().any(|tx| (tx - x).abs() < SAME) {
                out.push(Guide::Vertical { x, y0: r.y0.min(t.y0), y1: r.y1.max(t.y1) });
            }
        }
        for y in ys(r) {
            if ys(*t).iter().any(|ty| (ty - y).abs() < SAME) {
                out.push(Guide::Horizontal { y, x0: r.x0.min(t.x0), x1: r.x1.max(t.x1) });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use hs_geom::Rect;

    use super::{Guide, guides, snap, xs, ys};

    #[test]
    fn edges_and_centres_snap_within_reach() {
        let target = Rect::new(100.0, 100.0, 200.0, 150.0);
        // Left edge 3 away from the target's right edge; top 2 away from its top.
        let moving = Rect::new(203.0, 102.0, 253.0, 132.0);
        assert_eq!(snap(&xs(moving), &ys(moving), &[target], 5.0), (-3.0, -2.0));
        // Out of reach: nothing moves.
        assert_eq!(snap(&xs(moving), &ys(moving), &[target], 1.0), (0.0, 0.0));
        // Centres: a 20-wide box centred at 151 snaps to the target's centre line at 150.
        let small = Rect::new(141.0, 300.0, 161.0, 320.0);
        assert_eq!(snap(&xs(small), &ys(small), &[target], 4.0), (-1.0, 0.0));
    }

    #[test]
    fn the_nearest_line_wins_and_guides_join_both() {
        let a = Rect::new(0.0, 0.0, 50.0, 50.0);
        let b = Rect::new(0.0, 200.0, 52.0, 250.0);
        let moving = Rect::new(49.0, 100.0, 99.0, 120.0);
        // a's right edge (50) is 1 away, b's right edge (52) is 3 away.
        assert_eq!(snap(&xs(moving), &[], &[a, b], 5.0), (1.0, 0.0));
        let snapped = Rect::new(50.0, 100.0, 100.0, 120.0);
        assert_eq!(guides(snapped, &[a]), vec![Guide::Vertical { x: 50.0, y0: 0.0, y1: 120.0 }]);
        assert!(guides(snapped, &[b]).is_empty());
    }
}
