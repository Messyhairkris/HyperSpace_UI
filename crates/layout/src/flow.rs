//! Auto Layout: the document's frames, [`AutoLayout`] and [`Sizing`] mapped onto the Crew solver
//! ([`crate::solver`]).
//!
//! Sizes resolve bottom-up, positions top-down. [`measure`] gives the size a widget takes before
//! its parent's flow: its frame, except that a `Hug` side of an Auto Layout frame shrinks to its
//! children, each measured the same way, so hugging nests to any depth. [`flow_children`] then
//! places the children inside the frame's resolved rectangle, where `Fill` children share the free
//! space. Hidden children take no space and keep their own frames, as in figcraft.

use hs_doc::{AutoLayout, CrossAlign, LayoutMode, MainAlign, Sizing, Widget};
use hs_geom::{Rect, Size};

use crate::solver::{self, Container, Direction, Item};

/// The size `w` takes in its parent: its frame's size, or on a `Hug` side of an Auto Layout frame
/// the size of its children laid out.
pub fn measure(w: &Widget) -> Size {
    let (fw, fh) = (w.frame.width(), w.frame.height());
    let Some(al) = &w.layout else { return Size::new(fw, fh) };
    let hug_w = w.width_sizing == Sizing::Hug;
    let hug_h = w.height_sizing == Sizing::Hug;
    if !hug_w && !hug_h {
        return Size::new(fw, fh);
    }
    let container = container(al, (!hug_w).then_some(fw), (!hug_h).then_some(fh));
    let items: Vec<Item> = w.children.iter().filter(|c| c.visible).map(item).collect();
    let r = solver::flow(&container, &items);
    Size::new(r.width, r.height)
}

/// Each child's rectangle (card coordinates) inside `container`, the frame's resolved rectangle,
/// in child order.
pub fn flow_children(al: &AutoLayout, container: Rect, children: &[Widget]) -> Vec<Rect> {
    let c = self::container(al, Some(container.width()), Some(container.height()));
    let items: Vec<Item> = children.iter().filter(|c| c.visible).map(item).collect();
    let mut placed = solver::flow(&c, &items).items.into_iter();
    let origin = container.origin().to_vec2();
    children
        .iter()
        .map(|child| match child.visible.then(|| placed.next()).flatten() {
            Some(p) => Rect::new(p.x, p.y, p.x + p.width, p.y + p.height) + origin,
            None => Rect::from_origin_size(child.frame.origin(), measure(child)) + origin,
        })
        .collect()
}

fn container(al: &AutoLayout, width: Option<f64>, height: Option<f64>) -> Container {
    let p = al.padding;
    Container {
        direction: match al.mode {
            LayoutMode::Horizontal => Direction::Row,
            LayoutMode::Vertical => Direction::Column,
        },
        width,
        height,
        padding: [p.top, p.right, p.bottom, p.left],
        gap: al.gap,
        main_align: match al.main_align {
            MainAlign::Min => solver::MainAlign::Start,
            MainAlign::Center => solver::MainAlign::Center,
            MainAlign::Max => solver::MainAlign::End,
            MainAlign::SpaceBetween => solver::MainAlign::SpaceBetween,
        },
        cross_align: match al.cross_align {
            CrossAlign::Min => solver::CrossAlign::Start,
            CrossAlign::Center => solver::CrossAlign::Center,
            CrossAlign::Max => solver::CrossAlign::End,
            CrossAlign::Stretch => solver::CrossAlign::Stretch,
        },
        wrap: al.wrap,
    }
}

fn item(child: &Widget) -> Item {
    let size = measure(child);
    Item { width: size.width, height: size.height, fill_width: child.width_sizing == Sizing::Fill, fill_height: child.height_sizing == Sizing::Fill }
}

#[cfg(test)]
mod tests {
    use hs_doc::{AutoLayout, CrossAlign, Insets, LayoutMode, MainAlign, Sizing, Widget, WidgetId, WidgetKind};
    use hs_geom::{Rect, Size};

    use super::{flow_children, measure};

    fn kid(id: u64, w: f64, h: f64) -> Widget {
        Widget::new(WidgetId(id), WidgetKind::Button, "b", Rect::new(0.0, 0.0, w, h))
    }

    #[test]
    fn column_with_padding_gap_and_centre() {
        let al = AutoLayout {
            mode: LayoutMode::Vertical,
            gap: 10.0,
            padding: Insets::uniform(5.0),
            cross_align: CrossAlign::Center,
            ..AutoLayout::default()
        };
        let got = flow_children(&al, Rect::new(0.0, 0.0, 100.0, 200.0), &[kid(1, 50.0, 20.0), kid(2, 90.0, 30.0)]);
        assert_eq!(got, vec![Rect::new(25.0, 5.0, 75.0, 25.0), Rect::new(5.0, 35.0, 95.0, 65.0)]);
    }

    #[test]
    fn row_stretch() {
        let al = AutoLayout { cross_align: CrossAlign::Stretch, ..AutoLayout::default() };
        let got = flow_children(&al, Rect::new(10.0, 10.0, 110.0, 50.0), &[kid(1, 30.0, 5.0)]);
        assert_eq!(got, vec![Rect::new(10.0, 10.0, 40.0, 50.0)]);
    }

    #[test]
    fn fill_takes_the_free_space_and_space_between_spreads() {
        let al = AutoLayout { gap: 10.0, ..AutoLayout::default() };
        let mut grow = kid(2, 20.0, 10.0);
        grow.width_sizing = Sizing::Fill;
        let got = flow_children(&al, Rect::new(0.0, 0.0, 200.0, 10.0), &[kid(1, 50.0, 10.0), grow]);
        assert_eq!(got[1], Rect::new(60.0, 0.0, 200.0, 10.0));

        let al = AutoLayout { main_align: MainAlign::SpaceBetween, ..AutoLayout::default() };
        let got = flow_children(&al, Rect::new(0.0, 0.0, 100.0, 10.0), &[kid(1, 20.0, 10.0), kid(2, 20.0, 10.0)]);
        assert_eq!(got[1], Rect::new(80.0, 0.0, 100.0, 10.0));
    }

    #[test]
    fn hugging_nests() {
        // A hugging column of two buttons inside a hugging row, beside a third button.
        let col = AutoLayout { mode: LayoutMode::Vertical, gap: 4.0, padding: Insets::uniform(2.0), ..AutoLayout::default() };
        let mut inner = Widget::new(WidgetId(10), WidgetKind::Frame, "col", Rect::new(0.0, 0.0, 999.0, 999.0));
        inner.layout = Some(col);
        inner.width_sizing = Sizing::Hug;
        inner.height_sizing = Sizing::Hug;
        inner.children = vec![kid(11, 30.0, 10.0), kid(12, 40.0, 20.0)];
        assert_eq!(measure(&inner), Size::new(44.0, 38.0));

        let mut outer = Widget::new(WidgetId(1), WidgetKind::Frame, "row", Rect::new(0.0, 0.0, 999.0, 999.0));
        outer.layout = Some(AutoLayout { gap: 6.0, ..AutoLayout::default() });
        outer.width_sizing = Sizing::Hug;
        outer.height_sizing = Sizing::Hug;
        outer.children = vec![inner, kid(2, 10.0, 50.0)];
        assert_eq!(measure(&outer), Size::new(60.0, 50.0));
    }

    #[test]
    fn hidden_children_take_no_space() {
        let al = AutoLayout { gap: 10.0, ..AutoLayout::default() };
        let mut hidden = kid(2, 50.0, 10.0);
        hidden.visible = false;
        hidden.frame = Rect::new(5.0, 5.0, 55.0, 15.0);
        let got = flow_children(&al, Rect::new(100.0, 0.0, 300.0, 10.0), &[kid(1, 20.0, 10.0), hidden, kid(3, 20.0, 10.0)]);
        assert_eq!(got, vec![Rect::new(100.0, 0.0, 120.0, 10.0), Rect::new(105.0, 5.0, 155.0, 15.0), Rect::new(130.0, 0.0, 150.0, 10.0)]);
    }
}
