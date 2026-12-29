//! HyperSpace's auto layout solver: a frame lays its children out in a row or a column.
//!
//! Crew module `flow` (wave 1, 2026-12-13): contract, reference and hidden tests by Gordon,
//! written by Qwen from the contract alone, tested by Deepak (`tests/solver.rs`), mutation run
//! 9/10 killed (the survivor, `free > 0.0` -> `>=`, is equivalent: a zero share changes nothing).
//! Landed with the `unwrap` in `build_lines` as a `let ... else` and two closures clippy flagged.
//! [`crate::flow`] adapts the document's Auto Layout to it.

/// The axis along which a container lays its children.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Row,
    Column,
}

/// Alignment of items along the main axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainAlign {
    Start,
    Center,
    End,
    SpaceBetween,
}

/// Alignment of items along the cross axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrossAlign {
    Start,
    Center,
    End,
    Stretch,
}

/// A child of a container: fixed size, or filling the free space along either axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Item {
    pub width: f64,
    pub height: f64,
    pub fill_width: bool,
    pub fill_height: bool,
}

/// A frame that lays its children out in a row or a column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Container {
    pub direction: Direction,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub padding: [f64; 4],
    pub gap: f64,
    pub main_align: MainAlign,
    pub cross_align: CrossAlign,
    pub wrap: bool,
}

/// One resolved child: top-left corner and size, relative to the container's top-left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The resolved layout: one placement per input item, in order, plus the container size.
#[derive(Debug, Clone, PartialEq)]
pub struct FlowResult {
    pub items: Vec<Placement>,
    pub width: f64,
    pub height: f64,
}

/// S1: NaN, infinite or negative values count as 0; finite non-negative values are kept.
fn sanitize(v: f64) -> f64 {
    if v.is_finite() && v >= 0.0 { v } else { 0.0 }
}

/// A2: whether an item fills the given axis of the container (main or cross).
fn fills(item: &Item, direction: Direction, main: bool) -> bool {
    match (direction, main) {
        (Direction::Row, true) => item.fill_width,
        (Direction::Row, false) => item.fill_height,
        (Direction::Column, true) => item.fill_height,
        (Direction::Column, false) => item.fill_width,
    }
}

/// H1: the hugged size of a side: pads plus the item sizes and the gaps between them.
fn hugged_side(pad_start: f64, pad_end: f64, gap: f64, sizes: &[f64]) -> f64 {
    if sizes.is_empty() {
        pad_start + pad_end
    } else {
        let sum: f64 = sizes.iter().sum();
        pad_start + pad_end + sum + gap * (sizes.len() as f64 - 1.0)
    }
}

/// F3: each item's main start offset within its line, from the inner main start.
fn main_offsets(align: MainAlign, gap: f64, free_after: f64, sizes: &[f64]) -> Vec<f64> {
    let n = sizes.len();
    let mut offsets = Vec::with_capacity(n);
    let mut pos = 0.0;
    for (i, &size) in sizes.iter().enumerate() {
        offsets.push(pos);
        if i + 1 < n {
            let step = match align {
                // SpaceBetween spreads the free space over the gaps; n >= 2 here.
                MainAlign::SpaceBetween => gap + free_after / (n as f64 - 1.0),
                _ => gap,
            };
            pos += size + step;
        }
    }
    match align {
        MainAlign::Start | MainAlign::SpaceBetween => {}
        MainAlign::Center => {
            let shift = free_after / 2.0;
            for o in &mut offsets {
                *o += shift;
            }
        }
        MainAlign::End => {
            for o in &mut offsets {
                *o += free_after;
            }
        }
    }
    offsets
}

/// L1/W2: the lines of item indices. Without wrap (or on a hugged main side) the single
/// line holds every item; with wrap, a new line starts when the next item would end past
/// the inner main size.
fn build_lines(items: &[Item], direction: Direction, wrap: bool, inner_main: Option<f64>, gap: f64) -> Vec<Vec<usize>> {
    let main_size = |i: &Item| match direction {
        Direction::Row => i.width,
        Direction::Column => i.height,
    };
    let mut lines: Vec<Vec<usize>> = Vec::new();
    let (true, Some(inner)) = (wrap, inner_main) else {
        lines.push((0..items.len()).collect());
        return lines;
    };
    let mut line: Vec<usize> = Vec::new();
    let mut extent = 0.0;
    for i in 0..items.len() {
        let size = main_size(&items[i]);
        // W2: the first item of a line always goes on it, even if it alone overflows.
        if !line.is_empty() && extent + size > inner {
            lines.push(line);
            line = Vec::new();
            extent = 0.0;
        }
        line.push(i);
        extent += size + gap;
    }
    lines.push(line);
    lines
}

/// Lay `items` out in `container` and return every placement plus the container size.
pub fn flow(container: &Container, items: &[Item]) -> FlowResult {
    // S2: sanitize the container and the items; the fill flags are unchanged.
    let pad = [sanitize(container.padding[0]), sanitize(container.padding[1]), sanitize(container.padding[2]), sanitize(container.padding[3])];
    let gap = sanitize(container.gap);
    let width = container.width.map(sanitize);
    let height = container.height.map(sanitize);
    let items: Vec<Item> = items
        .iter()
        .map(|it| Item { width: sanitize(it.width), height: sanitize(it.height), fill_width: it.fill_width, fill_height: it.fill_height })
        .collect();

    // A1: the main and cross axes, and their pad starts/ends (H1).
    let row = container.direction == Direction::Row;
    let (pad_start_main, pad_end_main) = if row { (pad[3], pad[1]) } else { (pad[0], pad[2]) };
    let (pad_start_cross, pad_end_cross) = if row { (pad[0], pad[2]) } else { (pad[3], pad[1]) };
    let main_size = |i: &Item| if row { i.width } else { i.height };
    let cross_size = |i: &Item| if row { i.height } else { i.width };

    // S3: the inner box on the fixed sides; a hugged axis has none until H1.
    let fixed_main = if row { width } else { height };
    let fixed_cross = if row { height } else { width };
    let inner_main = fixed_main.map(|m| m - pad_start_main - pad_end_main);
    let inner_cross = fixed_cross.map(|c| c - pad_start_cross - pad_end_cross);

    // W1: wrap applies only when requested and the main side is fixed.
    let wrapping = container.wrap && inner_main.is_some();
    let lines = build_lines(&items, container.direction, wrapping, inner_main, gap);

    // C1/C2: each line's cross size.
    let line_cross: Vec<f64> = if wrapping {
        lines.iter().map(|line| line.iter().map(|&i| cross_size(&items[i])).fold(0.0_f64, f64::max)).collect()
    } else {
        vec![inner_cross.unwrap_or_else(|| items.iter().map(cross_size).fold(0.0_f64, f64::max))]
    };

    // H1/H2: the resolved container size.
    let main_sizes: Vec<f64> = items.iter().map(main_size).collect();
    let resolved_main = fixed_main.unwrap_or_else(|| hugged_side(pad_start_main, pad_end_main, gap, &main_sizes));
    let resolved_cross = fixed_cross.unwrap_or_else(|| {
        if line_cross.is_empty() {
            pad_start_cross + pad_end_cross
        } else if wrapping {
            let sum: f64 = line_cross.iter().sum();
            pad_start_cross + pad_end_cross + sum + gap * (line_cross.len() as f64 - 1.0)
        } else {
            pad_start_cross + pad_end_cross + line_cross[0]
        }
    });

    // P1: one placement per input item, in input order.
    let mut placements: Vec<Placement> = Vec::with_capacity(items.len());
    let mut cross_start = pad_start_cross;
    for (line, &line_cross_size) in lines.iter().zip(line_cross.iter()) {
        // F1: the free main space of this line, only on a fixed main side.
        let free = match inner_main {
            Some(im) if !line.is_empty() => {
                let sum: f64 = line.iter().map(|&i| main_size(&items[i])).sum();
                im - sum - gap * (line.len() as f64 - 1.0)
            }
            _ => 0.0,
        };

        // F2: main-axis fill, ignored while wrapping (W1) and when free <= 0.
        let mut sizes: Vec<f64> = line.iter().map(|&i| main_size(&items[i])).collect();
        let n_fill = line.iter().filter(|&&i| fills(&items[i], container.direction, true)).count();
        let mut free_after = free;
        if !wrapping && inner_main.is_some() && free > 0.0 && n_fill > 0 {
            let share = free / n_fill as f64;
            let mut extra = 0.0;
            for (slot, &i) in sizes.iter_mut().zip(line.iter()) {
                if fills(&items[i], container.direction, true) {
                    *slot += share;
                    extra += share;
                }
            }
            free_after = free - extra;
        }

        let offsets = main_offsets(container.main_align, gap, free_after, &sizes);

        for (k, &i) in line.iter().enumerate() {
            let item = &items[i];
            let main_abs = pad_start_main + offsets[k];
            // C4: the item's cross size and offset within the line.
            let cross_fill = fills(item, container.direction, false);
            let (cross_off, cross_res) = if cross_fill || container.cross_align == CrossAlign::Stretch {
                (0.0, line_cross_size)
            } else {
                let own = cross_size(item);
                let off = match container.cross_align {
                    CrossAlign::Start => 0.0,
                    CrossAlign::Center => (line_cross_size - own) / 2.0,
                    CrossAlign::End => line_cross_size - own,
                    CrossAlign::Stretch => 0.0,
                };
                (off, own)
            };
            let cross_abs = cross_start + cross_off;
            let (x, y) = if row { (main_abs, cross_abs) } else { (cross_abs, main_abs) };
            let (w, h) = if row { (sizes[k], cross_res) } else { (cross_res, sizes[k]) };
            placements.push(Placement { x, y, width: w, height: h });
        }
        // C3: the next line starts after this line's cross size and the gap.
        cross_start += line_cross_size + gap;
    }

    FlowResult {
        items: placements,
        width: if row { resolved_main } else { resolved_cross },
        height: if row { resolved_cross } else { resolved_main },
    }
}
