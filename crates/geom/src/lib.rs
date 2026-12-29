//! L0: geometry and colour primitives shared by every other layer.
//!
//! Points, sizes, rectangles and transforms are kurbo's, re-exported through craft-geom so every
//! Craft app agrees on them. [`Color`] and [`Insets`] are the small value types a stack document
//! stores. Pure data: no I/O, no UI toolkit. [`tess`] fills any outline with triangles, for front
//! ends that fill only convex shapes.

pub mod align;
pub mod arrows;
pub mod detour;
mod color;
mod insets;
pub mod tess;

pub use color::{Color, ParseColorError};
pub use craft_geom::{Affine, Anchor, AnchorKind, BezPath, FillRule, PathData, Point, Rect, Size, SubPath, Vec2, hit, kurbo, shapes};
pub use insets::Insets;

/// Tolerance for geometric comparisons (craft-geom's).
pub const EPS: f64 = craft_geom::EPS;

/// Whether `point` lies inside `rect`, edges included (hit testing on cards).
pub fn rect_contains(rect: Rect, point: Point) -> bool {
    point.x >= rect.x0 && point.x <= rect.x1 && point.y >= rect.y0 && point.y <= rect.y1
}

#[cfg(test)]
mod tests {
    use super::{Point, Rect, rect_contains};

    #[test]
    fn rect_contains_includes_edges() {
        let r = Rect::new(10.0, 10.0, 20.0, 30.0);
        assert!(rect_contains(r, Point::new(10.0, 10.0)));
        assert!(rect_contains(r, Point::new(20.0, 30.0)));
        assert!(!rect_contains(r, Point::new(20.1, 15.0)));
    }
}
