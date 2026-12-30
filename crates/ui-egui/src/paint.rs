//! Paints an hs-render display list with egui.

use std::sync::Arc;

use egui::epaint::{CornerRadius, StrokeKind};
use egui::{Color32, FontId, Painter, Pos2, Shape as EShape, Stroke, Vec2};
use hs_doc::TextAlign;
use hs_geom::{Color, Rect};
use hs_render::{DrawCmd, Shape};

/// Maps card coordinates to screen points: `origin + p * zoom`.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub origin: Pos2,
    pub zoom: f32,
}

impl View {
    pub fn rect(&self, r: Rect) -> egui::Rect {
        egui::Rect::from_min_max(self.pos(r.x0, r.y0), self.pos(r.x1, r.y1))
    }

    pub fn pos(&self, x: f64, y: f64) -> Pos2 {
        Pos2::new(self.origin.x + x as f32 * self.zoom, self.origin.y + y as f32 * self.zoom)
    }

    /// Screen point to card coordinates.
    pub fn card_point(&self, p: Pos2) -> hs_geom::Point {
        hs_geom::Point::new(f64::from((p.x - self.origin.x) / self.zoom), f64::from((p.y - self.origin.y) / self.zoom))
    }
}

pub fn color(c: Color) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

fn radius(r: f64, zoom: f32) -> CornerRadius {
    CornerRadius::same((r as f32 * zoom).clamp(0.0, 255.0) as u8)
}

/// Paints `cmds` through `view`.
pub fn paint(painter: &Painter, view: View, cmds: &[DrawCmd]) {
    for cmd in cmds {
        match cmd {
            DrawCmd::Fill { rect, shape, color: c } => {
                let r = view.rect(*rect);
                match shape {
                    Shape::Rect { corner_radius } => {
                        painter.rect_filled(r, radius(*corner_radius, view.zoom), color(*c));
                    }
                    Shape::Ellipse => {
                        painter.add(EShape::ellipse_filled(r.center(), r.size() / 2.0, color(*c)));
                    }
                }
            }
            DrawCmd::Stroke { rect, shape, color: c, width } => {
                let r = view.rect(*rect);
                let stroke = Stroke::new(*width as f32 * view.zoom, color(*c));
                match shape {
                    Shape::Rect { corner_radius } => {
                        painter.rect_stroke(r, radius(*corner_radius, view.zoom), stroke, StrokeKind::Inside);
                    }
                    Shape::Ellipse => {
                        painter.add(EShape::ellipse_stroke(r.center(), r.size() / 2.0, stroke));
                    }
                }
            }
            DrawCmd::Line { from, to, color: c, width } => {
                let stroke = Stroke::new((*width as f32 * view.zoom).max(1.0), color(*c));
                let (a, b) = (view.pos(from.x, from.y), view.pos(to.x, to.y));
                painter.line_segment([a, b], stroke);
                // Round ends, as the display list promises (egui's segments end square).
                for p in [a, b] {
                    painter.circle_filled(p, stroke.width / 2.0, stroke.color);
                }
            }
            DrawCmd::FillPath { path, color: c } => fill_path(painter, view, path, color(*c)),
            DrawCmd::GradientFill { path, from, to, stops } => gradient_fill(painter, view, path, (*from, *to), stops),
            DrawCmd::BoxShadow { rect, corner_radius, color: c, blur } => {
                let shape = egui::epaint::RectShape::filled(view.rect(*rect), radius(*corner_radius, view.zoom), color(*c));
                painter.add(shape.with_blur_width((*blur as f32 * view.zoom).max(0.0)));
            }
            DrawCmd::PathShadow { path, color: c, spread, blur } => path_shadow(painter, view, path, color(*c), (*spread, *blur)),
            DrawCmd::StrokePath { path, color: c, width } => {
                let stroke = Stroke::new((*width as f32 * view.zoom).max(0.5), color(*c));
                stroke_path(painter, view, path, stroke, true);
            }
            DrawCmd::Image { rect, media, crop, fit, focus, opacity, angle } => {
                let r = view.rect(*rect);
                let Some((texture, size)) = crate::images::texture(painter.ctx(), media) else {
                    // A picture the stack does not have (or that would not decode).
                    painter.rect_filled(r, 0.0, Color32::from_gray(225));
                    painter.text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        format!("No picture: {media}"),
                        FontId::proportional(12.0),
                        Color32::from_gray(110),
                    );
                    continue;
                };
                let (dest, uv) = crate::images::place(r, size, [crop.x0, crop.y0, crop.x1, crop.y1], fit, *focus);
                let tint = Color32::from_white_alpha((opacity.clamp(0.0, 1.0) * 255.0).round() as u8);
                let mut mesh = egui::Mesh::with_texture(texture);
                mesh.add_rect_with_uv(dest, uv, tint);
                if angle.abs() < 1e-6 {
                    painter.with_clip_rect(r).add(mesh);
                } else {
                    mesh.rotate(egui::emath::Rot2::from_angle(*angle as f32), r.center());
                    painter.add(mesh);
                }
            }
            // Text too small to read (card sorter thumbnails) is not shaped at all.
            DrawCmd::Text { size, .. } if *size as f32 * view.zoom < 3.0 => {}
            DrawCmd::Text { rect, color: c, angle, .. } => {
                let Some(Laid { galley, again, origin, room }) = lay(painter, view, cmd) else { continue };
                if angle.abs() < 1e-6 {
                    let clip = painter.with_clip_rect(room);
                    clip.galley(origin, galley, color(*c));
                    if let Some((more, aside)) = again {
                        clip.galley(origin + aside, more, color(*c));
                    }
                } else {
                    // Turned text is not clipped (clip rectangles stay upright): laid out upright,
                    // then its origin turned about the box's centre, and the text with it.
                    let r = view.rect(*rect);
                    let (s, k) = (*angle as f32).sin_cos();
                    let turned = |v: Vec2| Vec2::new(v.x * k - v.y * s, v.x * s + v.y * k);
                    let at = r.center() + turned(origin - r.center());
                    painter.add(egui::epaint::TextShape::new(at, galley, color(*c)).with_angle(*angle as f32));
                    if let Some((more, aside)) = again {
                        painter.add(egui::epaint::TextShape::new(at + turned(aside), more, color(*c)).with_angle(*angle as f32));
                    }
                }
            }
        }
    }
}

/// The words of a text laid out in its box, upright: how they are drawn on the screen, and where they stand on a page.
pub(crate) struct Laid {
    pub(crate) galley: Arc<egui::Galley>,
    /// The same words once more, only the thick ones to be seen, and how far aside: for a font without bold letters.
    pub(crate) again: Option<(Arc<egui::Galley>, Vec2)>,
    pub(crate) origin: Pos2,
    /// What is seen of them.
    pub(crate) room: egui::Rect,
}

/// Lays out a text command; `None` for any other.
pub(crate) fn lay(painter: &Painter, view: View, cmd: &DrawCmd) -> Option<Laid> {
    let DrawCmd::Text { rect, text, color: c, size, align, line_height, spacing, wrap, spans, face, underline, .. } = cmd else { return None };
    let r = view.rect(*rect);
    let inset = 4.0 * view.zoom;
    let (halign, x) = match align {
        TextAlign::Left => (egui::Align::LEFT, r.left() + inset),
        TextAlign::Center => (egui::Align::Center, r.center().x),
        TextAlign::Right => (egui::Align::RIGHT, r.right() - inset),
    };
    let format = |size: f64, color: Color32, how: &crate::fonts::Drawn, underline: bool| egui::TextFormat {
        font_id: FontId::new(size as f32 * view.zoom, how.family.clone()),
        color,
        line_height: Some((size * *line_height) as f32 * view.zoom),
        extra_letter_spacing: *spacing as f32 * view.zoom,
        italics: how.lean,
        // Glyphs sit in the middle of tall lines, as CSS line height has them.
        valign: egui::Align::Center,
        underline: if underline { Stroke::new((size as f32 * view.zoom / 14.0).max(0.5), color) } else { Stroke::NONE },
        ..egui::TextFormat::default()
    };
    let mut job = egui::text::LayoutJob { halign, ..egui::text::LayoutJob::default() };
    job.wrap.max_width = if *wrap { (r.width() - 2.0 * inset).max(1.0) } else { f32::INFINITY };
    // The same words once more, only the thick ones to be seen: for a font without bold letters.
    let (mut again, mut thick) = (job.clone(), false);
    for (piece, span) in hs_doc::pieces(text, spans) {
        let s = span.as_ref();
        let colour = s.and_then(|s| s.color).map_or(color(*c), color);
        let mut pick = if s.is_some_and(|s| s.bold) { face.bold() } else { face.clone() };
        pick.italic |= s.is_some_and(|s| s.italic);
        let how = crate::fonts::drawn(painter.ctx(), &pick);
        let f = format(s.and_then(|s| s.size).unwrap_or(*size), colour, &how, *underline || s.is_some_and(|s| s.underline));
        thick |= how.thicken;
        let seen = if how.thicken { colour } else { Color32::TRANSPARENT };
        again.append(piece, 0.0, egui::TextFormat { color: seen, underline: Stroke::NONE, ..f.clone() });
        job.append(piece, 0.0, f);
    }
    let galley = painter.layout_job(job);
    let again = thick.then(|| (painter.layout_job(again), Vec2::new((*size as f32 * view.zoom * 0.028).max(0.4), 0.0)));
    // A label sits in the middle of its box. Words in a box with room for more lines start at its
    // top, also while there is one: they must not jump when the text grows.
    let top = hs_doc::roles::TEXT_TOP as f32 * view.zoom;
    let roomy = *wrap && hs_doc::words::from_the_top(rect.height(), size * line_height);
    let y = if galley.rows.len() > 1 || roomy { r.top() + top } else { r.center().y - galley.size().y / 2.0 };
    // Lines that have no room are left out. One line is never cut through its letters.
    let room = if galley.rows.len() > 1 { r } else { r.expand2(Vec2::new(0.0, ((galley.size().y - r.height()) / 2.0).max(0.0))) };
    Some(Laid { galley, again, origin: Pos2::new(x, y), room })
}

/// How far (screen points) a straight piece may stray from the curve it stands for.
const FLATNESS: f64 = 0.25;

/// The inside of `path` (card units), concave or not: triangles from [`hs_geom::tess::fill`], whose
/// edges egui does not smooth, so an opaque fill gets a thin smoothed edge of its own colour.
fn fill_path(painter: &Painter, view: View, path: &hs_geom::BezPath, c: Color32) {
    let tolerance = FLATNESS / f64::from(view.zoom.max(0.01));
    let mut mesh = egui::Mesh::default();
    for [a, b, d] in hs_geom::tess::fill(path, tolerance, false) {
        let i = mesh.vertices.len() as u32;
        for p in [a, b, d] {
            mesh.colored_vertex(view.pos(p.x, p.y), c);
        }
        mesh.add_triangle(i, i + 1, i + 2);
    }
    if mesh.is_empty() {
        return;
    }
    painter.add(EShape::mesh(mesh));
    if c.a() == 255 {
        for (points, _) in hs_geom::tess::polylines(path, tolerance) {
            let points: Vec<Pos2> = points.iter().map(|p| view.pos(p.x, p.y)).collect();
            painter.add(EShape::closed_line(points, Stroke::new(0.75, c)));
        }
    }
}

/// The inside of `path` (card units) in a linear gradient along `line`, `stops` as the display
/// list gives them: the fill's triangles cut at each stop and coloured corner by corner.
fn gradient_fill(painter: &Painter, view: View, path: &hs_geom::BezPath, line: (hs_geom::Point, hs_geom::Point), stops: &[(f64, Color)]) {
    let tolerance = FLATNESS / f64::from(view.zoom.max(0.01));
    let triangles = hs_geom::tess::fill(path, tolerance, false);
    let mut mesh = egui::Mesh::default();
    for tri in hs_geom::tess::graded(&triangles, line.0, line.1, stops) {
        let i = mesh.vertices.len() as u32;
        for (p, c) in tri {
            mesh.colored_vertex(view.pos(p.x, p.y), color(c));
        }
        mesh.add_triangle(i, i + 1, i + 2);
    }
    if !mesh.is_empty() {
        painter.add(EShape::mesh(mesh));
    }
}

/// A soft shadow of any outline: the outline filled, then a ring round it fading out over
/// `blur` past `spread` ([`hs_geom::tess::halo`]).
fn path_shadow(painter: &Painter, view: View, path: &hs_geom::BezPath, c: Color32, (spread, blur): (f64, f64)) {
    fill_path(painter, view, path, c);
    let tolerance = FLATNESS / f64::from(view.zoom.max(0.01));
    let mut mesh = egui::Mesh::default();
    for tri in hs_geom::tess::halo(path, tolerance, spread, blur) {
        let i = mesh.vertices.len() as u32;
        for (p, weight) in tri {
            mesh.colored_vertex(view.pos(p.x, p.y), c.gamma_multiply(weight as f32));
        }
        mesh.add_triangle(i, i + 1, i + 2);
    }
    if !mesh.is_empty() {
        painter.add(EShape::mesh(mesh));
    }
}

/// `stroke` along `path` (card units); with `round_ends` an open subpath ends in round caps.
pub fn stroke_path(painter: &Painter, view: View, path: &hs_geom::BezPath, stroke: Stroke, round_ends: bool) {
    let tolerance = FLATNESS / f64::from(view.zoom.max(0.01));
    for (points, closed) in hs_geom::tess::polylines(path, tolerance) {
        let points: Vec<Pos2> = points.iter().map(|p| view.pos(p.x, p.y)).collect();
        if round_ends && !closed && stroke.width > 1.5 {
            for p in [points.first(), points.last()].into_iter().flatten() {
                painter.circle_filled(*p, stroke.width / 2.0, stroke.color);
            }
        }
        if closed && points.len() > 2 {
            painter.add(EShape::closed_line(points, stroke));
        } else {
            painter.add(EShape::line(points, stroke));
        }
    }
}

/// The document colour of an egui colour.
pub fn doc_color(c: Color32) -> Color {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    Color::rgba(r, g, b, a)
}

/// A square handle centred on `at` (selection outlines are crate::turn's, turned or not).
pub fn handle(painter: &Painter, at: Pos2, accent: Color32) {
    let h = egui::Rect::from_center_size(at, Vec2::splat(7.0));
    painter.rect_filled(h, CornerRadius::ZERO, Color32::WHITE);
    painter.rect_stroke(h, CornerRadius::ZERO, Stroke::new(1.0, accent), StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use egui::{Color32, FontId};
    use hs_doc::Style;

    /// `stack.check` counts the lines of a text without a window: what it goes by has to be this font.
    #[test]
    fn words_take_the_room_the_check_says_they_take() {
        let story =
            "The path climbs past the sheep fields to Gull Point. A wooden gate, with a brass keyhole, blocks the way: 15 hours left (or 16)!";
        let mut hand = crate::hand::Hand::new(hs_engine::Session::untitled());
        hand.rest(1);
        let style = Style { font_size: 20.0, ..Style::default() };
        let laid = |text: &str, room: f32| {
            let mut size = (0.0, 0);
            let mut out = hand.ctx.run_ui(egui::RawInput::default(), |ui| {
                let g = ui.painter().layout(text.to_string(), FontId::proportional(20.0), Color32::WHITE, room);
                size = (f64::from(g.size().x), g.rows.len());
            });
            out.textures_delta.clear();
            size
        };
        for text in ["Walk back to the Harbour", "TOTAL $1,234.50", story] {
            let (real, told) = (laid(text, f32::INFINITY).0, hs_doc::words::Letters::default().width(text, &style));
            assert!((real - told).abs() < 0.02 * real, "{text}: {told}, and really {real}");
        }
        for room in [150.0_f32, 240.0, 333.0, 610.0] {
            assert_eq!(hs_doc::words::Letters::default().wrapped(story, &style, f64::from(room)).1, laid(story, room).1, "in {room}");
        }
    }
}
