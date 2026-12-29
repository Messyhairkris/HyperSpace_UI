//! Padding around a frame's content, figcraft's `[top, right, bottom, left]` order.

use serde::{Deserialize, Serialize};

use crate::Rect;

/// Space inside a frame's edges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Insets {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl Insets {
    /// The same inset on every side.
    pub const fn uniform(v: f64) -> Insets {
        Insets { top: v, right: v, bottom: v, left: v }
    }

    /// `rect` shrunk by the insets; a side that would cross its opposite stops at the midpoint.
    pub fn shrink(self, rect: Rect) -> Rect {
        let x0 = rect.x0 + self.left;
        let x1 = rect.x1 - self.right;
        let y0 = rect.y0 + self.top;
        let y1 = rect.y1 - self.bottom;
        let (x0, x1) = if x0 <= x1 {
            (x0, x1)
        } else {
            let m = (x0 + x1) / 2.0;
            (m, m)
        };
        let (y0, y1) = if y0 <= y1 {
            (y0, y1)
        } else {
            let m = (y0 + y1) / 2.0;
            (m, m)
        };
        Rect::new(x0, y0, x1, y1)
    }
}

#[cfg(test)]
mod tests {
    use super::Insets;
    use crate::Rect;

    #[test]
    fn shrink_and_collapse() {
        let r = Rect::new(0.0, 0.0, 100.0, 50.0);
        assert_eq!(Insets::uniform(10.0).shrink(r), Rect::new(10.0, 10.0, 90.0, 40.0));
        let tight = Insets { left: 80.0, right: 40.0, ..Insets::default() }.shrink(r);
        assert_eq!((tight.x0, tight.x1), (70.0, 70.0));
    }
}
