//! The way of an arrow round the boxes between its ends: upright and level lines that keep clear of all of
//! them, short and with few corners.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::arrows::{Rect, Side};

type Spot = (f64, f64);

/// What a corner costs, as much as a detour of this length.
const CORNER: f64 = 60.0;

/// One end of an arrow: where it touches its box and on which side, and the room that box keeps free.
#[derive(Debug, Clone, Copy)]
pub struct End {
    pub at: Spot,
    pub side: Side,
    pub room: Rect,
}

impl End {
    /// Where the arrow is clear of the box's room.
    fn clear(&self, gap: f64) -> Spot {
        match self.side {
            Side::Left => (self.room.x0 - gap, self.at.1),
            Side::Right => (self.room.x1 + gap, self.at.1),
            Side::Top => (self.at.0, self.room.y0 - gap),
            Side::Bottom => (self.at.0, self.room.y1 + gap),
        }
    }

    /// 0 for an end that goes across, 1 for one that goes up or down.
    fn axis(&self) -> usize {
        usize::from(matches!(self.side, Side::Top | Side::Bottom))
    }
}

/// Whether the line from `a` to `b`, level or upright, goes through a box.
pub fn hits(a: Spot, b: Spot, r: Rect) -> bool {
    a.0.min(b.0) < r.x1 && a.0.max(b.0) > r.x0 && a.1.min(b.1) < r.y1 && a.1.max(b.1) > r.y0
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Lines to go along: beside every room, and through every end.
struct Lines {
    x: Vec<f64>,
    y: Vec<f64>,
    /// For each crossing, whether the line on to the next one across and the next one down is shut.
    shut: [Vec<bool>; 2],
}

impl Lines {
    fn new(rooms: &[Rect], through: &[Spot], gap: f64) -> Lines {
        let sorted = |mut v: Vec<f64>| {
            v.retain(|n| n.is_finite());
            v.sort_by(f64::total_cmp);
            v.dedup_by(|a, b| same(*a, *b));
            v
        };
        let x = sorted(rooms.iter().flat_map(|r| [r.x0 - gap, r.x1 + gap]).chain(through.iter().map(|p| p.0)).collect());
        let y = sorted(rooms.iter().flat_map(|r| [r.y0 - gap, r.y1 + gap]).chain(through.iter().map(|p| p.1)).collect());
        let mut lines = Lines { shut: [vec![false; x.len() * y.len()], vec![false; x.len() * y.len()]], x, y };
        for r in rooms {
            lines.close(*r);
        }
        lines
    }

    /// Shut every line that goes through a room.
    fn close(&mut self, r: Rect) {
        let from = |v: &[f64], low: f64| v.partition_point(|n| *n <= low).saturating_sub(1);
        let to = |v: &[f64], high: f64| v.partition_point(|n| *n < high);
        for iy in from(&self.y, r.y0)..to(&self.y, r.y1) {
            for ix in from(&self.x, r.x0)..to(&self.x, r.x1) {
                let (at, here) = (iy * self.x.len() + ix, (self.x[ix], self.y[iy]));
                if let Some(x) = self.x.get(ix + 1) {
                    self.shut[0][at] |= hits(here, (*x, here.1), r);
                }
                if let Some(y) = self.y.get(iy + 1) {
                    self.shut[1][at] |= hits(here, (here.0, *y), r);
                }
            }
        }
    }

    fn crossing(&self, p: Spot) -> Option<usize> {
        let ix = self.x.iter().position(|x| same(*x, p.0))?;
        let iy = self.y.iter().position(|y| same(*y, p.1))?;
        Some(iy * self.x.len() + ix)
    }

    fn spot(&self, at: usize) -> Spot {
        (self.x[at % self.x.len()], self.y[at / self.x.len()])
    }

    /// The crossings next to one, each with the axis that leads there.
    fn next(&self, at: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        let wide = self.x.len();
        let (ix, iy) = (at % wide, at / wide);
        let right = (ix + 1 < wide && !self.shut[0][at]).then(|| (at + 1, 0));
        let left = (ix > 0 && !self.shut[0][at - 1]).then(|| (at - 1, 0));
        let down = (iy + 1 < self.y.len() && !self.shut[1][at]).then(|| (at + wide, 1));
        let up = (iy > 0 && !self.shut[1][at - wide]).then(|| (at - wide, 1));
        [right, left, down, up].into_iter().flatten()
    }
}

/// Whole numbers to compare ways by.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Lengths on a map: small, never negative.
fn cost(length: f64) -> u64 {
    (length * 16.0).round() as u64
}

/// The shortest way from one of `starts` to one of `ends` that keeps `gap` from every room: which start,
/// which end, and its corners. `None` when there is none.
pub fn way(starts: &[End], ends: &[End], rooms: &[Rect], gap: f64) -> Option<(usize, usize, Vec<Spot>)> {
    let through: Vec<Spot> = starts.iter().chain(ends).map(|e| e.clear(gap)).collect();
    let lines = Lines::new(rooms, &through, gap);
    // A place to be: a crossing, and whether one came to it across or up and down.
    let mut best = vec![u64::MAX; lines.x.len() * lines.y.len() * 2];
    let mut came = vec![usize::MAX; best.len()];
    let mut open = BinaryHeap::new();
    let mut begins = Vec::new();
    for (i, e) in starts.iter().enumerate() {
        let Some(at) = lines.crossing(e.clear(gap)) else { continue };
        let state = at * 2 + e.axis();
        let c = cost((e.at.0 - through[i].0).abs() + (e.at.1 - through[i].1).abs());
        if c < best[state] {
            best[state] = c;
            begins.push((state, i));
            open.push(Reverse((c, state)));
        }
    }
    while let Some(Reverse((c, state))) = open.pop() {
        if c > best[state] {
            continue;
        }
        let (at, axis) = (state / 2, state % 2);
        let here = lines.spot(at);
        for (to, by) in lines.next(at) {
            let there = lines.spot(to);
            let corner = if by == axis { 0.0 } else { CORNER };
            let (c, to) = (c + cost((here.0 - there.0).abs() + (here.1 - there.1).abs() + corner), to * 2 + by);
            if c < best[to] {
                best[to] = c;
                came[to] = state;
                open.push(Reverse((c, to)));
            }
        }
    }
    // The end that is nearest, a corner more where the arrow would come in from the side.
    let mut found: Option<(u64, usize, usize)> = None;
    for (i, e) in ends.iter().enumerate() {
        let clear = e.clear(gap);
        let Some(at) = lines.crossing(clear) else { continue };
        for axis in 0..2 {
            let state = at * 2 + axis;
            if best[state] == u64::MAX {
                continue;
            }
            let corner = if axis == e.axis() { 0.0 } else { CORNER };
            let c = best[state] + cost((e.at.0 - clear.0).abs() + (e.at.1 - clear.1).abs() + corner);
            if found.is_none_or(|(least, ..)| c < least) {
                found = Some((c, state, i));
            }
        }
    }
    let (_, mut state, end) = found?;
    let mut spots = vec![ends[end].at, lines.spot(state / 2)];
    while came[state] != usize::MAX {
        state = came[state];
        spots.push(lines.spot(state / 2));
    }
    let start = begins.iter().rev().find(|(s, _)| *s == state)?.1;
    spots.push(starts[start].at);
    spots.reverse();
    Some((start, end, corners(spots)))
}

/// Without the spots in the middle of a line.
fn corners(spots: Vec<Spot>) -> Vec<Spot> {
    let mut out: Vec<Spot> = Vec::new();
    for p in spots {
        if let [.., a, b] = out.as_slice()
            && ((same(a.0, b.0) && same(b.0, p.0)) || (same(a.1, b.1) && same(b.1, p.1)))
        {
            out.pop();
        }
        if out.last().is_none_or(|l| !same(l.0, p.0) || !same(l.1, p.1)) {
            out.push(p);
        }
    }
    out
}
