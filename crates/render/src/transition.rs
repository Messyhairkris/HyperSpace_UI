//! Card transitions as display lists: what to draw at time `t` (0 to 1) of a transition, so every
//! front end shows the same dissolve, push and morph.

use hs_doc::{Stack, TransitionKind};
use hs_geom::{Rect, Size};
use hs_layout::CardLayout;

use crate::DrawCmd;

/// One layer of a transition frame: a display list drawn offset by `(dx, dy)` card units.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub dx: f64,
    pub dy: f64,
    pub cmds: Vec<DrawCmd>,
}

/// Slow in, slow out.
pub fn ease(t: f64) -> f64 {
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 1.0 };
    t * t * (3.0 - 2.0 * t)
}

/// The layers (back to front) of a transition from `from` to `to` at eased time `t`. For
/// [`TransitionKind::Morph`] pass the new card rendered with [`morph_layout`] as `to`.
pub fn frame(kind: TransitionKind, t: f64, size: Size, from: &[DrawCmd], to: &[DrawCmd]) -> Vec<Layer> {
    let t = ease(t);
    let (w, h) = (size.width, size.height);
    let layer = |dx: f64, dy: f64, cmds: &[DrawCmd]| Layer { dx, dy, cmds: cmds.to_vec() };
    match kind {
        TransitionKind::Cut => vec![layer(0.0, 0.0, to)],
        TransitionKind::Dissolve | TransitionKind::Morph => vec![layer(0.0, 0.0, to), Layer { dx: 0.0, dy: 0.0, cmds: faded(from, 1.0 - t) }],
        TransitionKind::PushLeft => vec![layer(-t * w, 0.0, from), layer((1.0 - t) * w, 0.0, to)],
        TransitionKind::PushRight => vec![layer(t * w, 0.0, from), layer(-(1.0 - t) * w, 0.0, to)],
        TransitionKind::PushUp => vec![layer(0.0, -t * h, from), layer(0.0, (1.0 - t) * h, to)],
        TransitionKind::PushDown => vec![layer(0.0, t * h, from), layer(0.0, -(1.0 - t) * h, to)],
    }
}

/// `cmds` with every colour's alpha scaled by `opacity` (0 to 1).
pub fn faded(cmds: &[DrawCmd], opacity: f64) -> Vec<DrawCmd> {
    let o = if opacity.is_finite() { opacity.clamp(0.0, 1.0) } else { 1.0 };
    cmds.iter()
        .map(|c| {
            let mut c = c.clone();
            match &mut c {
                DrawCmd::Fill { color, .. }
                | DrawCmd::Stroke { color, .. }
                | DrawCmd::Line { color, .. }
                | DrawCmd::FillPath { color, .. }
                | DrawCmd::StrokePath { color, .. }
                | DrawCmd::BoxShadow { color, .. }
                | DrawCmd::PathShadow { color, .. }
                | DrawCmd::Text { color, .. } => {
                    color.a = (f64::from(color.a) * o).round().clamp(0.0, 255.0) as u8;
                }
                DrawCmd::GradientFill { stops, .. } => {
                    for (_, color) in stops {
                        color.a = (f64::from(color.a) * o).round().clamp(0.0, 255.0) as u8;
                    }
                }
                DrawCmd::Image { opacity, .. } => *opacity *= o,
            }
            c
        })
        .collect()
}

/// The new card's layout with each widget that has a namesake on the old card (same name, any
/// case) moved and sized `t` of the way from where its namesake was: Keynote's Magic Move.
pub fn morph_layout(stack: &Stack, from: &CardLayout, to: &CardLayout, t: f64) -> CardLayout {
    let t = ease(t);
    let name_of = |id| stack.find_widget(id).map(|(_, w)| w.name.to_ascii_lowercase());
    let old: Vec<(String, Rect, f64)> = from.placed.iter().filter_map(|p| Some((name_of(p.id)?, p.rect, p.rotation))).collect();
    let mut out = to.clone();
    for p in &mut out.placed {
        let Some(name) = name_of(p.id) else { continue };
        if let Some((_, a, turn)) = old.iter().find(|(n, ..)| *n == name) {
            let b = p.rect;
            let mix = |x: f64, y: f64| x + (y - x) * t;
            let rect = Rect::new(mix(a.x0, b.x0), mix(a.y0, b.y0), mix(a.x1, b.x1), mix(a.y1, b.y1));
            // It turns the short way round, about where its centre is at the moment.
            let rotation = turn + hs_doc::normal_degrees(p.rotation - turn) * t;
            p.transform = p.parent_transform() * hs_geom::Affine::rotate_about(rotation.to_radians(), rect.center());
            p.rect = rect;
            p.rotation = rotation;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use hs_doc::{Owner, Stack, TransitionKind, Widget, WidgetId, WidgetKind};
    use hs_geom::{Color, Rect, Size};
    use hs_layout::layout_card;

    use super::{ease, faded, frame, morph_layout};
    use crate::{DrawCmd, Shape};

    fn fill(a: u8) -> DrawCmd {
        DrawCmd::Fill { rect: Rect::new(0.0, 0.0, 10.0, 10.0), shape: Shape::Ellipse, color: Color::rgba(1, 2, 3, a) }
    }

    #[test]
    fn pushes_slide_and_dissolves_fade() {
        let size = Size::new(800.0, 600.0);
        assert_eq!(ease(0.5), 0.5);
        let f = frame(TransitionKind::PushLeft, 0.5, size, &[fill(255)], &[fill(255)]);
        assert_eq!((f[0].dx, f[1].dx), (-400.0, 400.0));
        let f = frame(TransitionKind::PushDown, 1.0, size, &[], &[]);
        assert_eq!((f[0].dy, f[1].dy), (600.0, 0.0));
        let f = frame(TransitionKind::Dissolve, 0.5, size, &[fill(200)], &[fill(255)]);
        assert_eq!(f[1].cmds, vec![fill(100)]);
        assert_eq!(faded(&[fill(255)], f64::NAN), vec![fill(255)]);
    }

    #[test]
    fn morph_moves_namesakes_only() {
        let mut s = Stack::new("S");
        let bg = s.backgrounds[0].id;
        let (a, b) = (s.cards[0].id, s.add_card(None, bg).unwrap());
        let ids: Vec<WidgetId> = (0..3).map(|_| WidgetId(s.alloc_id())).collect();
        s.widgets_mut(Owner::Card(a)).unwrap().push(Widget::new(ids[0], WidgetKind::Rectangle, "Hero", Rect::new(0.0, 0.0, 10.0, 10.0)));
        s.widgets_mut(Owner::Card(b)).unwrap().push(Widget::new(ids[1], WidgetKind::Rectangle, "hero", Rect::new(100.0, 0.0, 130.0, 10.0)));
        s.widgets_mut(Owner::Card(b)).unwrap().push(Widget::new(ids[2], WidgetKind::Rectangle, "Other", Rect::new(5.0, 5.0, 6.0, 6.0)));
        let (la, lb) = (layout_card(&s, a).unwrap(), layout_card(&s, b).unwrap());
        let m = morph_layout(&s, &la, &lb, 0.5);
        assert_eq!(m.rect(ids[1]), Some(Rect::new(50.0, 0.0, 70.0, 10.0)));
        assert_eq!(m.rect(ids[2]), lb.rect(ids[2]));
    }
}
