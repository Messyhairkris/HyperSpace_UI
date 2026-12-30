//! Tables out of a PDF: its letters and drawn lines with their places, page by page, from which [`crate::tables`] finds
//! them. What was scanned has no letters; what is written over a scan without being seen has, and is taken.

use craft_pdf::interpret::font::Glyph;
use craft_pdf::interpret::hayro_cmap::BfString;
use craft_pdf::interpret::{
    BlendMode, ClipPath, Context, Device, GlyphDrawMode, Image, InterpreterCache, InterpreterSettings, Paint, PathDrawMode, RectExt, SoftMask,
    TransformExt,
};
use craft_pdf::syntax::{DecryptionError, LoadPdfError};
use craft_pdf::{OpenError, interpret_page, open_slice};
use hs_geom::kurbo::{PathEl, Shape as _};
use hs_geom::{Affine, BezPath, Point};

use crate::tables::{Letter, Rule, Sheet, lines, over_pages};

/// A table or the whole text: what it is called, and its rows.
pub type Rows = (String, Vec<Vec<String>>);

/// More is not looked at: pages, letters, and drawn lines on a page (a map has more, and no cells).
const PAGES: usize = 2000;
const LETTERS: usize = 3_000_000;
const RULES: usize = 4000;
/// How thin a filled box is to be a line, and how short a line to be none.
const THIN: f64 = 2.5;
const SHORT: f64 = 4.0;

/// Whether these are the bytes of a PDF.
pub fn is_pdf(bytes: &[u8]) -> bool {
    bytes.get(..bytes.len().min(1024)).is_some_and(|b| b.windows(5).any(|w| w == b"%PDF-"))
}

/// The tables in a PDF, the one with most in it first, and last all of its text line by line, for what was not seen to
/// be a table.
pub fn tables(bytes: &[u8]) -> Result<Vec<Rows>, String> {
    let pages = sheets(bytes)?;
    if pages.iter().all(|p| p.letters.is_empty()) {
        return Err("there are no letters in this PDF, only pictures of pages, as when it was scanned".into());
    }
    let found = over_pages(&pages);
    let mut out: Vec<Rows> = Vec::new();
    for (i, (first, last, t)) in found.iter().enumerate() {
        let before = found[..i].iter().filter(|f| f.0 == *first).count();
        let alone = found.iter().filter(|f| f.0 == *first).count() == 1;
        let page = if first == last { format!("Page {first}") } else { format!("Pages {first} to {last}") };
        out.push((if alone { page } else { format!("{page}, table {}", before + 1) }, t.rows.clone()));
    }
    out.sort_by_key(|(_, rows)| std::cmp::Reverse(rows.iter().flatten().filter(|c| !c.is_empty()).count()));
    let text = pages.iter().flat_map(|p| lines(&p.letters, &[])).map(|l| l.pieces.into_iter().map(|p| p.text).collect()).collect();
    out.push(("All its text".into(), text));
    Ok(out)
}

/// What stands on each page.
fn sheets(bytes: &[u8]) -> Result<Vec<Sheet>, String> {
    let pdf = open_slice(bytes, None).map_err(|e| match e {
        OpenError::Load(LoadPdfError::Decryption(DecryptionError::PasswordProtected)) => "it is locked with a password".to_string(),
        OpenError::Load(LoadPdfError::Decryption(_)) => "it is locked in a way that cannot be read here".to_string(),
        e => e.to_string(),
    })?;
    let cache = InterpreterCache::new();
    let mut out = Vec::new();
    let mut letters = 0;
    for page in pdf.pages().iter().take(PAGES) {
        let start = page.initial_transform(true).to_kurbo();
        let mut context = Context::new(start, page.intersected_crop_box().to_kurbo(), &cache, pdf.xref(), InterpreterSettings::default());
        let (width, height) = page.render_dimensions();
        let mut seen = Seen { sheet: Sheet::default(), size: (f64::from(width), f64::from(height)) };
        // A page that cannot be read to its end still has what came before.
        let _ = interpret_page(page, &mut context, &mut seen);
        let mut sheet = seen.sheet;
        if sheet.rules.len() > RULES {
            sheet.rules.clear();
        }
        letters += sheet.letters.len();
        out.push(sheet);
        if letters > LETTERS {
            break;
        }
    }
    Ok(out)
}

/// Writes down where letters and lines are, and draws nothing.
struct Seen {
    sheet: Sheet,
    size: (f64, f64),
}

impl Seen {
    fn rule(&mut self, a: Point, b: Point) {
        let (dx, dy) = ((a.x - b.x).abs(), (a.y - b.y).abs());
        let rule = if dy < 0.5 && dx > SHORT {
            Rule::Across { y: (a.y + b.y) / 2.0, x0: a.x.min(b.x), x1: a.x.max(b.x) }
        } else if dx < 0.5 && dy > SHORT {
            Rule::Down { x: (a.x + b.x) / 2.0, y0: a.y.min(b.y), y1: a.y.max(b.y) }
        } else {
            return;
        };
        if self.sheet.rules.len() <= RULES && !self.sheet.rules.contains(&rule) {
            self.sheet.rules.push(rule);
        }
    }

    /// The straight pieces of an outline.
    fn along(&mut self, path: &BezPath) {
        let (mut from, mut at) = (Point::ZERO, Point::ZERO);
        for el in path.elements() {
            match *el {
                PathEl::MoveTo(p) => (from, at) = (p, p),
                PathEl::LineTo(p) => {
                    self.rule(at, p);
                    at = p;
                }
                PathEl::QuadTo(_, p) | PathEl::CurveTo(_, _, p) => at = p,
                PathEl::ClosePath => {
                    self.rule(at, from);
                    at = from;
                }
            }
        }
    }
}

impl Device<'_> for Seen {
    fn set_soft_mask(&mut self, _: Option<SoftMask<'_>>) {}
    fn set_blend_mode(&mut self, _: BlendMode) {}

    fn draw_path(&mut self, path: &BezPath, transform: Affine, _: &Paint<'_>, mode: &PathDrawMode) {
        let path = transform * path;
        if matches!(mode, PathDrawMode::Stroke(_)) {
            return self.along(&path);
        }
        let b = path.bounding_box();
        if b.width() > 0.95 * self.size.0 && b.height() > 0.95 * self.size.1 {
            return;
        }
        let middle = b.center();
        // Lines are often drawn as thin boxes.
        if b.height() < THIN {
            self.rule(Point::new(b.x0, middle.y), Point::new(b.x1, middle.y));
        } else if b.width() < THIN {
            self.rule(Point::new(middle.x, b.y0), Point::new(middle.x, b.y1));
        } else {
            self.along(&path);
        }
    }

    fn draw_glyph(&mut self, glyph: &Glyph<'_>, transform: Affine, glyph_transform: Affine, _: &Paint<'_>, _: &GlyphDrawMode) {
        let text = match glyph.as_unicode() {
            Some(BfString::Char(c)) => c.to_string(),
            Some(BfString::String(s)) => s,
            None => return,
        };
        let to = transform * glyph_transform;
        let (wide, outline) = match glyph {
            Glyph::Outline(g) => (g.advance_width(), true),
            Glyph::Type3(g) => (g.advance_width(), false),
        };
        // A letter is drawn in a square of a thousand.
        let foot = to * Point::ZERO;
        let end = to * Point::new(f64::from(wide.unwrap_or(500.0)), 0.0);
        let (along, up) = (end - foot, to * Point::new(0.0, 1000.0) - foot);
        // Letters that are small pictures do not say how big they are: about twice as high as wide.
        let size = if outline { up.hypot() } else { 2.0 * along.hypot() };
        // What stands on its side, or upside down, is in no line of these.
        let level = along.x > 0.0 && along.y.abs() < 0.1 * along.x && up.y < 0.0;
        if !level || !size.is_finite() || size <= 0.0 || text.chars().all(char::is_control) {
            return;
        }
        self.sheet.letters.push(Letter { text, x0: foot.x, x1: end.x, y: foot.y, size });
    }

    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'_>>, _: BlendMode) {}
    fn draw_image(&mut self, _: Image<'_, '_>, _: Affine) {}
    fn pop_clip_path(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}
