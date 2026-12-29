//! The arrows between cards in the plan: for each a path of upright and level lines from the edge of
//! one box to the edge of the other, several on one side spread out, and a place for its words. `routes`
//! does not go round a box that stands in the way, `routes_round` does. (Crew module: Hoss from Gordon's
//! contract, tests by Gordon and Kimi; landed 2026-12-28 after review, the path and the label in functions
//! of their own; the way round, in `detour`, came after it.)

use std::cmp::Ordering;

use crate::detour::{self, End as Tip};

/// A card's box, given by two opposite corners.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Rect {
    /// The same box from its top left to its bottom right.
    fn upright(self) -> Rect {
        let (x0, x1) = if self.x0 > self.x1 { (self.x1, self.x0) } else { (self.x0, self.x1) };
        let (y0, y1) = if self.y0 > self.y1 { (self.y1, self.y0) } else { (self.y0, self.y1) };
        Rect { x0, y0, x1, y1 }
    }

    fn is_finite(self) -> bool {
        [self.x0, self.y0, self.x1, self.y1].iter().all(|v| v.is_finite())
    }
}

/// A side of a box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// An arrow from one box to another, by their places in the list of boxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrow {
    pub from: usize,
    pub to: usize,
}

/// How an arrow goes.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub leaves: Side,
    pub enters: Side,
    /// Its corners, from its start to its end.
    pub points: Vec<(f64, f64)>,
    /// The middle of its longest line.
    pub label: (f64, f64),
}

/// The sides an arrow leaves `from` and enters `to` by: those that face each other, across before down;
/// the right of both when the two overlap.
pub fn sides(from: Rect, to: Rect) -> (Side, Side) {
    let (f, t) = (from.upright(), to.upright());
    if t.x0 >= f.x1 {
        (Side::Right, Side::Left)
    } else if t.x1 <= f.x0 {
        (Side::Left, Side::Right)
    } else if t.y0 >= f.y1 {
        (Side::Bottom, Side::Top)
    } else if t.y1 <= f.y0 {
        (Side::Top, Side::Bottom)
    } else {
        (Side::Right, Side::Right)
    }
}

/// Where the `k`-th of `n` ends is between `start` and `end`, all as far apart as from the corners.
pub fn spread(n: usize, k: usize, start: f64, end: f64) -> f64 {
    if n == 0 { (start + end) / 2.0 } else { start + (end - start) * (k as f64 + 1.0) / (n as f64 + 1.0) }
}

/// One end of an arrow.
struct End {
    at: usize,
    side: Side,
    /// The middle of the other box, along this side.
    towards: f64,
    arrow: usize,
    /// 0 where the arrow leaves, 1 where it enters.
    which: usize,
}

/// Where each arrow begins and ends: the ends on one side of a box in the order of the boxes they go to
/// or come from, so that the arrows do not cross.
fn ends(boxes: &[Rect], arrows: &[Arrow], drawn: &[Option<(Side, Side)>]) -> Vec<[(f64, f64); 2]> {
    let mut all: Vec<End> = Vec::new();
    for (i, (arrow, sides)) in arrows.iter().zip(drawn).enumerate() {
        let Some((leaves, enters)) = *sides else { continue };
        for (which, (at, side, other)) in [(arrow.from, leaves, arrow.to), (arrow.to, enters, arrow.from)].into_iter().enumerate() {
            let o = boxes[other];
            let towards = if matches!(side, Side::Left | Side::Right) { (o.y0 + o.y1) / 2.0 } else { (o.x0 + o.x1) / 2.0 };
            all.push(End { at, side, towards, arrow: i, which });
        }
    }
    all.sort_by(|a, b| {
        let by_place = (a.at, a.side as u8).cmp(&(b.at, b.side as u8));
        by_place.then(a.towards.partial_cmp(&b.towards).unwrap_or(Ordering::Equal)).then((a.arrow, a.which).cmp(&(b.arrow, b.which)))
    });
    let mut places = vec![[(0.0, 0.0); 2]; arrows.len()];
    for side in all.chunk_by(|a, b| (a.at, a.side) == (b.at, b.side)) {
        for (k, end) in side.iter().enumerate() {
            let b = boxes[end.at];
            let (across, down) = (spread(side.len(), k, b.x0, b.x1), spread(side.len(), k, b.y0, b.y1));
            places[end.arrow][end.which] = match end.side {
                Side::Left => (b.x0, down),
                Side::Right => (b.x1, down),
                Side::Top => (across, b.y0),
                Side::Bottom => (across, b.y1),
            };
        }
    }
    places
}

/// The corners of an arrow from (`sx`, `sy`) on `from` to (`ex`, `ey`) on `to`; `itself`: it goes back to
/// the box it came from.
#[allow(clippy::float_cmp)] // Two ends at exactly one height need no corner; any other two do.
fn path([(sx, sy), (ex, ey)]: [(f64, f64); 2], (leaves, enters): (Side, Side), (from, to): (Rect, Rect), itself: bool, stub: f64) -> Vec<(f64, f64)> {
    let across = |x: f64| vec![(sx, sy), (x, sy), (x, ey), (ex, ey)];
    match (leaves, enters) {
        _ if itself => {
            let (x, y) = (from.x1 + stub, from.y1 + stub);
            vec![(sx, sy), (x, sy), (x, y), (ex, y), (ex, ey)]
        }
        (Side::Right, Side::Right) => across(from.x1.max(to.x1) + stub),
        (Side::Left | Side::Right, _) if sy == ey => vec![(sx, sy), (ex, ey)],
        (Side::Left | Side::Right, _) => across((sx + ex) / 2.0),
        _ if sx == ex => vec![(sx, sy), (ex, ey)],
        _ => {
            let y = (sy + ey) / 2.0;
            vec![(sx, sy), (sx, y), (ex, y), (ex, ey)]
        }
    }
}

/// The middle of the longest line of a path, the first of equals.
fn label(points: &[(f64, f64)]) -> (f64, f64) {
    let mut longest = (-1.0, (0.0, 0.0));
    for line in points.windows(2) {
        let ((ax, ay), (bx, by)) = (line[0], line[1]);
        let long = (ax - bx).abs() + (ay - by).abs();
        if long > longest.0 {
            longest = (long, ((ax + bx) / 2.0, (ay + by) / 2.0));
        }
    }
    longest.1
}

/// The sides every arrow leaves and enters by, left to itself.
fn drawn(boxes: &[Rect], arrows: &[Arrow]) -> Vec<Option<(Side, Side)>> {
    let there = |i: usize| boxes.get(i).copied().filter(|b| b.is_finite());
    let of = |a: &Arrow| {
        let (from, to) = (there(a.from)?, there(a.to)?);
        Some(if a.from == a.to { (Side::Right, Side::Bottom) } else { sides(from, to) })
    };
    arrows.iter().map(of).collect()
}

/// The end of an arrow in the middle of each side of a box.
fn tips(b: Rect, room: Rect) -> [Tip; 4] {
    let (x, y) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
    [(Side::Right, (b.x1, y)), (Side::Left, (b.x0, y)), (Side::Bottom, (x, b.y1)), (Side::Top, (x, b.y0))].map(|(side, at)| Tip { at, side, room })
}

/// The same as `routes`, and round every box that stands in the way. `rooms`: the room each box keeps free,
/// itself and what is written by it, in the order of the boxes.
pub fn routes_round(boxes: &[Rect], rooms: &[Rect], arrows: &[Arrow], stub: f64) -> Vec<Option<Route>> {
    let boxes: Vec<Rect> = boxes.iter().map(|b| b.upright()).collect();
    let rooms: Vec<Rect> = boxes.iter().enumerate().map(|(i, b)| rooms.get(i).map_or(*b, |r| r.upright())).collect();
    let stub = if stub.is_finite() { stub.max(1.0) } else { 1.0 };
    let clear: Vec<Rect> = rooms.iter().copied().filter(|r| r.is_finite()).collect();
    // Those that go round the same box keep beside each other.
    let gap = |lane: usize| stub * (lane % 5 + 1) as f64 / 5.0;
    let in_the_way = |a: Arrow, points: &[(f64, f64)]| {
        let others = || rooms.iter().enumerate().filter(|(i, r)| *i != a.from && *i != a.to && r.is_finite());
        a.from != a.to && points.windows(2).any(|l| others().any(|(_, r)| detour::hits(l[0], l[1], *r)))
    };
    let simple = |a: Arrow, places: [(f64, f64); 2], by: (Side, Side)| path(places, by, (boxes[a.from], boxes[a.to]), a.from == a.to, stub);

    // First which sides are best, from the middle of each; then where on that side, beside the others.
    let mut drawn = drawn(&boxes, arrows);
    let places = ends(&boxes, arrows, &drawn);
    let mut lanes: Vec<Option<usize>> = vec![None; arrows.len()];
    let mut taken = 0;
    for (i, a) in arrows.iter().enumerate() {
        let Some(by) = drawn[i] else { continue };
        if in_the_way(*a, &simple(*a, places[i], by))
            && let (starts, ends) = (tips(boxes[a.from], rooms[a.from]), tips(boxes[a.to], rooms[a.to]))
            && let Some((s, e, _)) = detour::way(&starts, &ends, &clear, gap(taken))
        {
            drawn[i] = Some((starts[s].side, ends[e].side));
            lanes[i] = Some(taken);
            taken += 1;
        }
    }
    let places = ends(&boxes, arrows, &drawn);
    let route = |i: usize| {
        let (a, (leaves, enters)) = (arrows[i], drawn[i]?);
        let way = || {
            let start = Tip { at: places[i][0], side: leaves, room: rooms[a.from] };
            let end = Tip { at: places[i][1], side: enters, room: rooms[a.to] };
            detour::way(&[start], &[end], &clear, gap(lanes[i].unwrap_or(taken))).map(|(.., points)| points)
        };
        let plain = simple(a, places[i], (leaves, enters));
        let points = if lanes[i].is_some() || in_the_way(a, &plain) { way().unwrap_or(plain) } else { plain };
        Some(Route { leaves, enters, label: label(&points), points })
    };
    (0..arrows.len()).map(route).collect()
}

/// How each arrow goes, in their order; `None` for one from or to a box that is not there. `stub`: how
/// far an arrow stands out that goes round a corner.
pub fn routes(boxes: &[Rect], arrows: &[Arrow], stub: f64) -> Vec<Option<Route>> {
    let boxes: Vec<Rect> = boxes.iter().map(|b| b.upright()).collect();
    let stub = if stub.is_finite() { stub.max(0.0) } else { 0.0 };
    let drawn = drawn(&boxes, arrows);
    let places = ends(&boxes, arrows, &drawn);
    let route = |i: usize| {
        let (a, (leaves, enters)) = (arrows[i], drawn[i]?);
        let points = path(places[i], (leaves, enters), (boxes[a.from], boxes[a.to]), a.from == a.to, stub);
        Some(Route { leaves, enters, label: label(&points), points })
    };
    (0..arrows.len()).map(route).collect()
}
