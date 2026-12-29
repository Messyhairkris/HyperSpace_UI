//! What tells the plan, the design, the logic and a running stack apart at a glance: the colour and
//! the pattern of the workspace round the card, an edge in the layer's colour, its panel in a breath
//! of the same, and a label with its name. Another layer needs a [`Place`] here and nothing else.

use egui::{Align2, Color32, FontId, Mesh, Painter, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};
use hs_engine::Mode;

use crate::app::{EditorApp, Layer};
use crate::band::Band;
use crate::theme::{Palette, mix};

/// How far apart the lines of squared paper are, and the dots.
const STEP: f32 = 24.0;

/// Where in a card's making the person is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Plan,
    Design,
    Logic,
    Running,
}

/// What the workspace is drawn with, for those who do not see the colours apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pattern {
    None,
    Squares,
    Dots,
}

impl Place {
    fn name(self) -> &'static str {
        match self {
            Place::Plan => "Plan layer",
            Place::Design => "Design layer",
            Place::Logic => "Logic layer",
            Place::Running => "Running",
        }
    }

    fn colour(self, p: &Palette) -> Color32 {
        match self {
            Place::Plan => p.plan,
            Place::Design => p.accent,
            Place::Logic => p.logic,
            Place::Running => p.text,
        }
    }

    /// The workspace round the card.
    pub(crate) fn canvas(self, p: &Palette) -> Color32 {
        let dark = p.canvas.r() < 128;
        match self {
            Place::Plan => mix(p.canvas, p.plan, if dark { 0.16 } else { 0.45 }),
            Place::Design => p.canvas,
            Place::Logic => mix(p.canvas, p.logic, if dark { 0.14 } else { 0.30 }),
            Place::Running => mix(p.canvas, Color32::BLACK, if dark { 0.55 } else { 0.12 }),
        }
    }

    /// The panel beside it.
    pub(crate) fn panel(self, p: &Palette) -> Color32 {
        match self {
            Place::Plan => mix(p.panel, p.plan, 0.09),
            Place::Logic => mix(p.panel, p.logic, 0.08),
            Place::Design | Place::Running => p.panel,
        }
    }

    fn pattern(self) -> Pattern {
        match self {
            Place::Plan => Pattern::Squares,
            Place::Logic => Pattern::Dots,
            Place::Design | Place::Running => Pattern::None,
        }
    }
}

impl From<Band> for Place {
    fn from(band: Band) -> Place {
        match band {
            Band::Plan => Place::Plan,
            Band::Design => Place::Design,
            Band::Logic => Place::Logic,
        }
    }
}

impl EditorApp {
    /// Where the person is, by what the canvas shows.
    pub(crate) fn place_now(&self) -> Place {
        if self.session.mode == Mode::Browse { Place::Running } else { self.band.into() }
    }

    /// The workspace's colour and pattern. The pattern moves with the card.
    pub(crate) fn paint_surroundings(&self, painter: &Painter, area: Rect, card_rect: Rect) {
        let place = self.place_now();
        painter.rect_filled(area, 0.0, place.canvas(&self.palette));
        let ink = place.colour(&self.palette).gamma_multiply(0.16);
        let first = |from: f32, card: f32| from + (card - from).rem_euclid(STEP);
        let along = |from: f32, to: f32, card: f32| {
            let start = first(from, card);
            (0..).map(move |i| start + i as f32 * STEP).take_while(move |x| *x < to)
        };
        let (left, top) = (card_rect.left(), card_rect.top());
        match place.pattern() {
            Pattern::None => {}
            Pattern::Squares => {
                for x in along(area.left(), area.right(), left) {
                    painter.vline(x, area.y_range(), Stroke::new(1.0, ink));
                }
                for y in along(area.top(), area.bottom(), top) {
                    painter.hline(area.x_range(), y, Stroke::new(1.0, ink));
                }
            }
            Pattern::Dots => {
                let mut dots = Mesh::default();
                for y in along(area.top(), area.bottom(), top) {
                    for x in along(area.left(), area.right(), left) {
                        dots.add_colored_rect(Rect::from_center_size(pos2(x, y), Vec2::splat(2.5)), ink.gamma_multiply(2.0));
                    }
                }
                painter.add(Shape::mesh(dots));
            }
        }
    }

    /// The edge round the workspace and the label in its corner, over everything on it.
    pub(crate) fn paint_place(&self, painter: &Painter, area: Rect) {
        let place = self.place_now();
        let colour = place.colour(&self.palette);
        if place != Place::Design {
            painter.rect_stroke(area, 0.0, Stroke::new(3.0, colour), StrokeKind::Inside);
        }
        let name = match place {
            Place::Design if self.layer == Layer::Background => "Design layer: background",
            Place::Plan if self.sheet.map => "Plan layer: all cards",
            _ => place.name(),
        };
        let ink = if place == Place::Running { self.palette.panel } else { self.palette.band_text };
        let galley = painter.layout_no_wrap(name.to_string(), FontId::proportional(13.0), ink);
        let label = Align2::LEFT_TOP.anchor_size(area.min + vec2(10.0, 10.0), galley.size() + vec2(18.0, 8.0));
        painter.rect_filled(label, 5.0, colour);
        painter.galley(label.min + vec2(9.0, 4.0), galley, ink);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::Place;
    use crate::band::Band;
    use crate::hand::Hand;
    use crate::theme::{contrast, palette};

    const ALL: [Place; 4] = [Place::Plan, Place::Design, Place::Logic, Place::Running];

    #[test]
    fn every_place_looks_different_and_can_be_read() {
        for dark in [true, false] {
            let p = palette(dark);
            for (i, a) in ALL.iter().enumerate() {
                for (surface, what) in [(a.canvas(&p), "canvas"), (a.panel(&p), "panel")] {
                    assert!(contrast(p.text, surface) >= 4.5, "{a:?} {what}, dark {dark}");
                    let quiet = contrast(p.text_muted, surface);
                    assert!(quiet >= if what == "panel" { 4.4 } else { 3.0 }, "{a:?} {what}, dark {dark}: {quiet:.2}");
                }
                let ink = if *a == Place::Running { p.panel } else { p.band_text };
                assert!(contrast(ink, a.colour(&p)) >= 4.5, "{a:?}'s label, dark {dark}: {:.2}", contrast(ink, a.colour(&p)));
                for b in &ALL[i + 1..] {
                    assert_ne!(a.canvas(&p), b.canvas(&p));
                    assert!(a.colour(&p) != b.colour(&p) && a.name() != b.name());
                }
            }
        }
    }

    #[test]
    fn the_canvas_says_where_you_are() {
        let mut s = hs_engine::Session::untitled();
        s.execute("widget.add", &json!({"kind": "button"})).unwrap();
        let mut h = Hand::new(s);
        assert!(h.sees("Design layer"));
        for (band, name) in [(Band::Plan, "Plan layer"), (Band::Logic, "Logic layer"), (Band::Design, "Design layer")] {
            h.app.go_to(None, band);
            h.rest(3);
            assert!(h.sees(name), "{name}");
            assert_eq!(h.texts().iter().filter(|(t, _)| t.ends_with(" layer")).count(), 1);
        }
        h.run("mode.set", json!({"mode": "browse"}));
        assert!(h.sees("Running") && !h.sees("Design layer"));
    }
}
