//! Pages into a PDF: letters as letters, with the part of each font that is used, and shapes as shapes. So the words
//! can be searched and copied, and everything is sharp at any size.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use craft_pdf::write::backend::action::Action;
use craft_pdf::write::backend::annotation::{Annotation, LinkAnnotation, Target};
use craft_pdf::write::backend::color::rgb;
use craft_pdf::write::backend::destination::{Destination, XyzDestination};
use craft_pdf::write::backend::geom::{self, PathBuilder, Transform};
use craft_pdf::write::backend::image::Image;
use craft_pdf::write::backend::num::NormalizedF32;
use craft_pdf::write::backend::page::PageSettings;
use craft_pdf::write::backend::paint::{Fill, FillRule, LineCap, LineJoin, LinearGradient, SpreadMethod, Stop, Stroke};
use craft_pdf::write::backend::surface::Surface;
use craft_pdf::write::backend::text::{Font, GlyphId, KrillaGlyph};
use craft_pdf::write::backend::{Data, SerializeSettings};
use craft_pdf::write::{Metadata, WriteError, Writer, font, guard};
use hs_geom::kurbo::{Ellipse, PathEl, RoundedRect, Shape as _};
use hs_geom::{Affine, BezPath, Color, Point, Rect};
use hs_render::page::{Binder, Bytes, Face, Item, Letters, Mark, Page};
use hs_render::{DrawCmd, Shape};

/// A card's unit is a pixel at 96 to the inch; a PDF counts 72 to the inch.
const POINTS: f32 = 0.75;
/// How far leaned letters lean, for each unit up: as on the screen.
const LEANS: f32 = 0.25;

/// A PDF being written.
pub struct Pdf {
    writer: Writer,
    fonts: HashMap<(u64, u32, u32), Font>,
    pictures: HashMap<u64, Image>,
}

/// A new PDF, called `title` by whoever reads it.
pub fn binder(title: &str) -> Box<dyn Binder> {
    let named = Metadata { creator: "HyperSpace".into(), producer: "HyperSpace".into(), title: Some(title.to_string()), ..Metadata::default() };
    let settings = SerializeSettings { enable_tagging: false, ..SerializeSettings::default() };
    Box::new(Pdf { writer: Writer::new(settings, named), fonts: HashMap::new(), pictures: HashMap::new() })
}

fn number_of(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

fn share(v: f64) -> NormalizedF32 {
    NormalizedF32::new(v.clamp(0.0, 1.0) as f32).unwrap_or(NormalizedF32::ONE)
}

fn ink(c: Color) -> (rgb::Color, NormalizedF32) {
    (rgb::Color::new(c.r, c.g, c.b), share(f64::from(c.a) / 255.0))
}

fn fill(c: Color) -> Fill {
    let (color, opacity) = ink(c);
    Fill { paint: color.into(), opacity, rule: FillRule::NonZero }
}

fn stroke(c: Color, width: f64) -> Stroke {
    let (color, opacity) = ink(c);
    let round = (LineCap::Round, LineJoin::Round);
    Stroke { paint: color.into(), opacity, width: width.max(0.01) as f32, line_cap: round.0, line_join: round.1, ..Stroke::default() }
}

/// The outline as the writer has it; none when there is nothing to it.
fn path(p: &BezPath) -> Option<geom::Path> {
    let mut b = PathBuilder::new();
    let xy = |p: Point| (p.x as f32, p.y as f32);
    for el in p.elements() {
        match *el {
            PathEl::MoveTo(p) => b.move_to(xy(p).0, xy(p).1),
            PathEl::LineTo(p) => b.line_to(xy(p).0, xy(p).1),
            PathEl::QuadTo(a, p) => b.quad_to(xy(a).0, xy(a).1, xy(p).0, xy(p).1),
            PathEl::CurveTo(a, c, p) => b.cubic_to(xy(a).0, xy(a).1, xy(c).0, xy(c).1, xy(p).0, xy(p).1),
            PathEl::ClosePath => b.close(),
        }
    }
    b.finish()
}

fn outline(rect: Rect, shape: Shape) -> BezPath {
    match shape {
        Shape::Rect { corner_radius } if corner_radius > 0.0 => RoundedRect::from_rect(rect, corner_radius).to_path(0.05),
        Shape::Rect { .. } => rect.to_path(0.1),
        Shape::Ellipse => Ellipse::from_rect(rect).to_path(0.05),
    }
}

fn moved(t: Affine) -> Transform {
    let [a, b, c, d, e, f] = t.as_coeffs().map(|v| v as f32);
    Transform::from_row(a, b, c, d, e, f)
}

fn filled(s: &mut Surface<'_>, p: &BezPath, how: Fill) {
    let Some(p) = path(p) else { return };
    s.set_stroke(None);
    s.set_fill(Some(how));
    s.draw_path(&p);
}

fn stroked(s: &mut Surface<'_>, p: &BezPath, how: Stroke) {
    let Some(p) = path(p) else { return };
    s.set_fill(None);
    s.set_stroke(Some(how));
    s.draw_path(&p);
}

/// A gradient between two points, its first and last colours held beyond them.
fn gradient(from: Point, to: Point, stops: &[(f64, Color)]) -> Fill {
    let one = |(at, c): &(f64, Color)| {
        let (color, opacity) = ink(*c);
        Stop { offset: share(*at), color: color.into(), opacity }
    };
    let across = LinearGradient {
        x1: from.x as f32,
        y1: from.y as f32,
        x2: to.x as f32,
        y2: to.y as f32,
        transform: Transform::identity(),
        spread_method: SpreadMethod::Pad,
        stops: stops.iter().map(one).collect(),
        anti_alias: false,
    };
    Fill { paint: across.into(), opacity: NormalizedF32::ONE, rule: FillRule::NonZero }
}

fn shape(s: &mut Surface<'_>, cmd: &DrawCmd) {
    match cmd {
        DrawCmd::Fill { rect, shape, color } => filled(s, &outline(*rect, *shape), fill(*color)),
        // Inside its box, as on the screen.
        DrawCmd::Stroke { rect, shape, color, width } => {
            let inner = rect.inset(-width / 2.0);
            if inner.width() <= 0.0 || inner.height() <= 0.0 {
                return filled(s, &outline(*rect, *shape), fill(*color));
            }
            let shape = match shape {
                Shape::Rect { corner_radius } => Shape::Rect { corner_radius: (corner_radius - width / 2.0).max(0.0) },
                Shape::Ellipse => Shape::Ellipse,
            };
            // A box without round corners has sharp ones all round.
            let join = if matches!(shape, Shape::Rect { corner_radius } if corner_radius <= 0.0) { LineJoin::Miter } else { LineJoin::Round };
            stroked(s, &outline(inner, shape), Stroke { line_join: join, ..stroke(*color, *width) });
        }
        DrawCmd::Line { from, to, color, width } => {
            let mut line = BezPath::new();
            line.move_to(*from);
            line.line_to(*to);
            stroked(s, &line, stroke(*color, *width));
        }
        DrawCmd::FillPath { path, color } => filled(s, path, fill(*color)),
        // Points are sharp, as on the screen.
        DrawCmd::StrokePath { path, color, width } => {
            stroked(s, path, Stroke { line_join: LineJoin::Miter, miter_limit: 6.0, ..stroke(*color, *width) })
        }
        DrawCmd::GradientFill { path, from, to, stops } => match stops.as_slice() {
            [] => {}
            [(_, only)] => filled(s, path, fill(*only)),
            _ => filled(s, path, gradient(*from, *to, stops)),
        },
        // These come as pictures and letters.
        DrawCmd::Text { .. } | DrawCmd::Image { .. } | DrawCmd::BoxShadow { .. } | DrawCmd::PathShadow { .. } => {}
    }
}

/// The letters, each at its place: the writer goes from one to the next by how far it is.
fn letters(s: &mut Surface<'_>, l: &Letters, font: &Font) {
    let (Some(first), size) = (l.all.first(), l.size as f32) else { return };
    if size <= 0.0 {
        return;
    }
    let glyphs: Vec<KrillaGlyph> = l
        .all
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let next = l.all.get(i + 1).map_or(0.0, |n| n.x - g.x) as f32 / size;
            let up = (first.y - g.y) as f32 / size;
            KrillaGlyph::new(GlyphId::new(g.glyph), next, 0.0, up, 0.0, g.text.clone(), None)
        })
        .collect();
    let at = geom::Point::from_xy(first.x as f32, first.y as f32);
    s.set_fill(Some(fill(l.color)));
    s.set_stroke((l.thicker > 0.0).then(|| stroke(l.color, l.thicker)));
    if l.leans {
        // About the line the letters stand on.
        s.push_transform(&Transform::from_row(1.0, 0.0, -LEANS, 1.0, LEANS * first.y as f32, 0.0));
    }
    s.draw_glyphs(at, &glyphs, font.clone(), &l.text, size, false);
    if l.leans {
        s.pop();
    }
}

impl Pdf {
    fn font(&mut self, face: &Face) -> Result<Font, WriteError> {
        let bytes = (*face.bytes).as_ref();
        let key = (number_of(bytes), face.index, face.weight.unwrap_or(0.0).to_bits());
        if let Some(f) = self.fonts.get(&key) {
            return Ok(f.clone());
        }
        let heavy = face.weight.map(|w| [(*b"wght", w)]);
        let made = font(bytes, face.index, heavy.as_ref().map(|w| w.as_slice()))?;
        self.fonts.insert(key, made.clone());
        Ok(made)
    }

    /// The picture in `bytes`, if it can be read.
    fn picture(&mut self, bytes: &Bytes) -> Option<Image> {
        let data = (**bytes).as_ref();
        let key = number_of(data);
        if let Some(p) = self.pictures.get(&key) {
            return Some(p.clone());
        }
        let shared = Data::from(Bytes::clone(bytes));
        let made = if data.starts_with(b"\x89PNG") { Image::from_png(shared, true) } else { Image::from_jpeg(shared, true) }.ok()?;
        self.pictures.insert(key, made.clone());
        Some(made)
    }

    fn page(&mut self, page: &Page) -> Result<(), WriteError> {
        let mut fonts = Vec::new();
        for face in &page.faces {
            fonts.push(self.font(face)?);
        }
        let pictures: Vec<Option<Image>> =
            page.items.iter().map(|i| if let Mark::Picture { bytes, .. } = &i.mark { self.picture(bytes) } else { None }).collect();
        let (w, h) = ((page.size.width as f32 * POINTS).max(3.0), (page.size.height as f32 * POINTS).max(3.0));
        let settings = PageSettings::from_wh(w, h).unwrap_or_default();
        let mut out = self.writer.document_mut().start_page_with(settings);
        let mut s = out.surface();
        s.push_transform(&Transform::from_scale(POINTS, POINTS));
        for (item, picture) in page.items.iter().zip(pictures) {
            put(&mut s, item, picture, &fonts);
        }
        s.pop();
        s.finish();
        for (rect, to) in &page.links {
            let r = rect.scale_from_origin(f64::from(POINTS));
            let there = Destination::Xyz(XyzDestination::new(*to, geom::Point::from_xy(0.0, 0.0)));
            if let Some(r) = geom::Rect::from_ltrb(r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32) {
                out.add_annotation(Annotation::new_link(LinkAnnotation::new(r, Target::Action(Action::Goto(there))), None));
            }
        }
        out.finish();
        Ok(())
    }
}

/// Draws one thing of a page.
fn put(s: &mut Surface<'_>, item: &Item, picture: Option<Image>, fonts: &[Font]) {
    let clip = item.clip.and_then(|r| path(&r.to_path(0.1)));
    if let Some(clip) = &clip {
        s.push_clip_path(clip, &FillRule::NonZero);
    }
    match &item.mark {
        Mark::Shape(cmd) => shape(s, cmd),
        Mark::Letters { letters: l, angle, about } => {
            let turned = angle.abs() > 1e-9;
            if turned {
                s.push_transform(&moved(Affine::rotate_about(*angle, *about)));
            }
            if let Some(font) = fonts.get(l.face) {
                letters(s, l, font);
            }
            if turned {
                s.pop();
            }
        }
        Mark::Picture { place, opacity, .. } => {
            if let (Some(p), Some(one)) = (picture, geom::Size::from_wh(1.0, 1.0)) {
                s.push_opacity(share(*opacity));
                s.push_transform(&moved(*place));
                s.draw_image(p, one);
                s.pop();
                s.pop();
            }
        }
    }
    if clip.is_some() {
        s.pop();
    }
}

impl Binder for Pdf {
    fn add(&mut self, page: &Page) -> Result<(), String> {
        guard(|| self.page(page)).map_err(|e: WriteError| e.to_string())
    }

    fn finish(self: Box<Self>) -> Result<Vec<u8>, String> {
        self.writer.finish().map_err(|e| e.to_string())
    }
}
