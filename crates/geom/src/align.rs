//! Align and distribute tools for HyperSpace's design editor (written by the Crew: Qwen from Gordon's
//! contract, tests by Gordon and Deepak; landed 2026-12-18 after review): given the
//! upright boxes of the selected objects, each function returns one `(dx, dy)`
//! move per input box so the objects line up, or the spaces between them
//! become equal.

use std::cmp::Ordering;

/// An upright box given by its two corners, in either order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// x of the first corner.
    pub x0: f64,
    /// y of the first corner.
    pub y0: f64,
    /// x of the second corner.
    pub x1: f64,
    /// y of the second corner.
    pub y1: f64,
}

/// The six alignment targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    /// Left edges line up with the target's left edge.
    Left,
    /// Horizontal centres line up with the target's centre.
    CenterX,
    /// Right edges line up with the target's right edge.
    Right,
    /// Top edges line up with the target's top edge.
    Top,
    /// Vertical centres line up with the target's centre.
    CenterY,
    /// Bottom edges line up with the target's bottom edge.
    Bottom,
}

/// The axis along which boxes are distributed or spaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// Boxes are ordered and moved along x.
    Horizontal,
    /// Boxes are ordered and moved along y.
    Vertical,
}

// A1: a box is finite when all four coordinates are finite.
fn is_finite(r: Rect) -> bool {
    r.x0.is_finite() && r.y0.is_finite() && r.x1.is_finite() && r.y1.is_finite()
}

// A1: swap each pair so the lower or left coordinate comes first.
fn normalize(r: Rect) -> Rect {
    Rect { x0: r.x0.min(r.x1), x1: r.x0.max(r.x1), y0: r.y0.min(r.y1), y1: r.y0.max(r.y1) }
}

// A2: the boxes that take part, as (input index, normalised box) in input order.
fn considered(boxes: &[Rect]) -> Vec<(usize, Rect)> {
    boxes.iter().enumerate().filter(|&(_, b)| is_finite(*b)).map(|(i, b)| (i, normalize(*b))).collect()
}

// A8: ascending coordinate on the chosen axis; the stable sort keeps equal
// coordinates in ascending input index order.
fn sort_by_axis(items: &mut [(usize, Rect)], axis: Axis) {
    items.sort_by(|a, b| {
        let (ca, cb) = match axis {
            Axis::Horizontal => (a.1.x0, b.1.x0),
            Axis::Vertical => (a.1.y0, b.1.y0),
        };
        // Coordinates are finite, so <, > and == cover every case.
        if ca < cb {
            Ordering::Less
        } else if ca > cb {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    });
}

/// Move every box so it lines up with `within`, or with the union of the
/// non-ignored boxes when `within` is absent.
pub fn align(boxes: &[Rect], to: Align, within: Option<Rect>) -> Vec<(f64, f64)> {
    let mut out = vec![(0.0, 0.0); boxes.len()];
    // A2: a within with any non-finite coordinate counts as absent.
    let within = within.filter(|w| is_finite(*w)).map(normalize);
    // A4: the target is the given within, else the union of the non-ignored boxes.
    let target = match within {
        Some(w) => Some(w),
        None => {
            let finite = considered(boxes);
            if finite.is_empty() {
                None
            } else {
                let mut t = finite[0].1;
                for &(_, b) in &finite[1..] {
                    t.x0 = t.x0.min(b.x0);
                    t.x1 = t.x1.max(b.x1);
                    t.y0 = t.y0.min(b.y0);
                    t.y1 = t.y1.max(b.y1);
                }
                Some(t)
            }
        }
    };
    // A7: no target, no moves.
    let Some(target) = target else {
        return out;
    };
    for (i, b) in boxes.iter().enumerate() {
        if !is_finite(*b) {
            continue; // A2: ignored boxes keep (0.0, 0.0).
        }
        let b = normalize(*b);
        // A5/A6: one component moves, the other stays exactly 0.0.
        out[i] = match to {
            Align::Left => (target.x0 - b.x0, 0.0),
            Align::CenterX => ((target.x0 + target.x1) / 2.0 - (b.x0 + b.x1) / 2.0, 0.0),
            Align::Right => (target.x1 - b.x1, 0.0),
            Align::Top => (0.0, target.y0 - b.y0),
            Align::CenterY => (0.0, (target.y0 + target.y1) / 2.0 - (b.y0 + b.y1) / 2.0),
            Align::Bottom => (0.0, target.y1 - b.y1),
        };
    }
    out
}

/// Move the middle boxes so the gaps between consecutive boxes are equal,
/// leaving the first and last box of the order untouched.
pub fn distribute(boxes: &[Rect], axis: Axis) -> Vec<(f64, f64)> {
    let mut out = vec![(0.0, 0.0); boxes.len()];
    let mut items = considered(boxes);
    let n = items.len();
    // A8: fewer than three boxes cannot be distributed.
    if n < 3 {
        return out;
    }
    sort_by_axis(&mut items, axis);
    // A9: the gap comes from the original normalised boxes.
    let mut w = 0.0;
    for &(_, b) in &items[1..n - 1] {
        w += match axis {
            Axis::Horizontal => b.x1 - b.x0,
            Axis::Vertical => b.y1 - b.y0,
        };
    }
    let (first, last) = (&items[0].1, &items[n - 1].1);
    let gap = match axis {
        Axis::Horizontal => (last.x0 - first.x1 - w) / ((n - 1) as f64),
        Axis::Vertical => (last.y0 - first.y1 - w) / ((n - 1) as f64),
    };
    // A10: place the middle boxes in order; first and last stay put.
    let mut cursor = match axis {
        Axis::Horizontal => first.x1,
        Axis::Vertical => first.y1,
    };
    for &(i, b) in &items[1..n - 1] {
        match axis {
            Axis::Horizontal => {
                let new_x0 = cursor + gap;
                out[i] = (new_x0 - b.x0, 0.0);
                cursor = new_x0 + (b.x1 - b.x0);
            }
            Axis::Vertical => {
                let new_y0 = cursor + gap;
                out[i] = (0.0, new_y0 - b.y0);
                cursor = new_y0 + (b.y1 - b.y0);
            }
        }
    }
    out
}

/// Place every box after the first at exactly `gap` from the previous one.
pub fn space(boxes: &[Rect], axis: Axis, gap: f64) -> Vec<(f64, f64)> {
    let mut out = vec![(0.0, 0.0); boxes.len()];
    let mut items = considered(boxes);
    let n = items.len();
    // A11: fewer than two boxes cannot be spaced.
    if n < 2 {
        return out;
    }
    sort_by_axis(&mut items, axis);
    // A12: a non-finite gap is used as 0.0.
    let g = if gap.is_finite() { gap } else { 0.0 };
    let first = &items[0].1;
    let mut cursor = match axis {
        Axis::Horizontal => first.x1,
        Axis::Vertical => first.y1,
    };
    for &(i, b) in &items[1..n] {
        match axis {
            Axis::Horizontal => {
                let new_x0 = cursor + g;
                out[i] = (new_x0 - b.x0, 0.0);
                cursor = new_x0 + (b.x1 - b.x0);
            }
            Axis::Vertical => {
                let new_y0 = cursor + g;
                out[i] = (0.0, new_y0 - b.y0);
                cursor = new_y0 + (b.y1 - b.y0);
            }
        }
    }
    out
}
