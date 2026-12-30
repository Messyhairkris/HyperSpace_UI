//! A card as the page of a document ([`hs_render::page`]): the same words, broken in the same places and in the same
//! letters as on the screen, but as letters and shapes, not as a picture. Only shadows are pictures: a page knows no
//! soft edge.
//!
//! The drawing library lays the words out and says where each letter stands. It does not say which sign of the font a
//! letter became (two letters can be one sign), so its shaper is asked for that once more ([`shaped`]).

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::epaint::text::{FontData, PlacedRow};
use egui::{Color32, FontDefinitions, Pos2, Vec2, vec2};
use hs_doc::CardId;
use hs_engine::{Session, Show};
use hs_geom::{Affine, Point, Rect};
use hs_render::page::{Bytes, Face, Item, Letter, Letters, Mark, Page};
use hs_render::{DrawCmd, Shape};
use skrifa::MetadataProvider;

use crate::fonts::Fonts;
use crate::images::{self, Pictures};
use crate::paint::{self, Laid, View};
use crate::snapshot::{FRAMES, Textures, drawn_clear};

/// How finely letters are placed: so many steps to a card's unit.
const FINE: f32 = 4.0;
/// Pixels to a card's unit in the picture of a shadow, and the most along one side.
const SOFT: f64 = 2.0;
const MOST: f64 = 1600.0;

/// The card's own units, where it begins at 0, 0.
const AS_IT_IS: View = View { origin: Pos2::ZERO, zoom: 1.0 };

/// What is to be shown, as a page: what [`Session::pager`] is given.
pub fn page(session: &Session, show: Show) -> Option<Page> {
    match show {
        Show::Card(card) => of_card(session, session.stack(), card),
        Show::Window(card, window) => of_card(session, &hs_engine::cmd::windows::with_open(session.stack(), window), card),
        Show::Planned(..) | Show::Noted(_) => None,
    }
}

fn of_card(session: &Session, stack: &hs_doc::Stack, card: CardId) -> Option<Page> {
    let layout = hs_layout::layout_card(stack, card)?;
    let cmds = hs_render::render_card(stack, card, &layout)?;
    let size = stack.card_size;
    let ctx = egui::Context::default();
    let (mut fonts, mut pictures) = (Fonts::default(), Pictures::default());
    let mut page = Page::default();
    // How big a picture may be is known after a first frame.
    let paper = vec2(size.width as f32, size.height as f32);
    ctx.run_ui(input(paper, FINE), |_| {}).textures_delta.clear();
    // Fonts are asked for in one frame, given in the next and drawn with in the one after.
    for _ in 0..FRAMES {
        fonts.sync(&ctx, &session.file);
        pictures.sync(&ctx, &session.file.media, "page");
        let mut out = ctx.run_ui(input(paper, FINE), |ui| {
            pictures.during(ui.ctx(), || page = laid_out(session, ui.ctx(), &cmds));
        });
        out.textures_delta.clear();
        if fonts.is_settled(&ctx) {
            break;
        }
    }
    page.size = size;
    Some(page)
}

fn input(size: Vec2, pixels: f32) -> egui::RawInput {
    let mut input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, size)), ..egui::RawInput::default() };
    // No graphics card sets a limit here.
    input.max_texture_side = Some(1 << 15);
    input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(pixels);
    input
}

fn laid_out(session: &Session, ctx: &egui::Context, cmds: &[DrawCmd]) -> Page {
    let painter = ctx.layer_painter(egui::LayerId::background());
    let mut faces = Faces { known: ctx.fonts(|f| f.definitions().clone()), taken: BTreeMap::new(), all: Vec::new() };
    let mut items = Vec::new();
    let shape = |cmd: &DrawCmd| Item { mark: Mark::Shape(cmd.clone()), clip: None };
    for cmd in cmds {
        match cmd {
            DrawCmd::Text { .. } => items.extend(paint::lay(&painter, AS_IT_IS, cmd).into_iter().flat_map(|laid| words(&laid, cmd, &mut faces))),
            DrawCmd::Image { rect, media, .. } => {
                let blank = DrawCmd::Fill { rect: *rect, shape: Shape::Rect { corner_radius: 0.0 }, color: hs_geom::Color::rgb(225, 225, 225) };
                items.push(picture(session, ctx, cmd, media).unwrap_or_else(|| shape(&blank)));
            }
            DrawCmd::BoxShadow { .. } | DrawCmd::PathShadow { .. } => items.extend(shadow(cmd)),
            _ => items.push(shape(cmd)),
        }
    }
    Page { items, faces: faces.all, ..Page::default() }
}

/// The fonts of a page, each once.
struct Faces {
    known: FontDefinitions,
    /// Which of the page's faces a font is, by its name.
    taken: BTreeMap<String, usize>,
    all: Vec<Face>,
}

impl Faces {
    /// The fonts words of a family are drawn in: its own, and those that stand in for what it has no letter for.
    fn of(&self, family: &egui::FontFamily) -> Vec<(String, Arc<FontData>)> {
        let names = self.known.families.get(family).into_iter().flatten();
        names.filter_map(|n| Some((n.clone(), Arc::clone(self.known.font_data.get(n)?)))).collect()
    }

    fn number(&mut self, name: &str, data: &FontData) -> usize {
        *self.taken.entry(name.to_string()).or_insert_with(|| {
            self.all.push(Face { bytes: Arc::clone(&data.font), index: data.index, weight: weight(data) });
            self.all.len() - 1
        })
    }
}

/// How heavy the letters of a font with more than one weight are drawn.
fn weight(data: &FontData) -> Option<f32> {
    data.tweak.coords.as_ref().iter().find(|(tag, _)| *tag == skrifa::Tag::new(b"wght")).map(|(_, w)| *w)
}

/// A stretch of a line that is in one font and one style.
struct Run {
    section: usize,
    /// Which of the family's fonts.
    font: usize,
    /// Its letters on the line, and its bytes in the whole text.
    from: usize,
    to: usize,
    bytes: std::ops::Range<usize>,
}

/// The words of a text command as they were laid out: a mark for each stretch, and one for each line under words.
fn words(laid: &Laid, cmd: &DrawCmd, faces: &mut Faces) -> Vec<Item> {
    let DrawCmd::Text { rect, angle, .. } = cmd else { return Vec::new() };
    let angle = if angle.abs() < 1e-6 { 0.0 } else { *angle };
    let whole = laid.galley.rect.translate(laid.origin.to_vec2());
    let cut = angle == 0.0 && !laid.room.expand(0.5).contains_rect(whole);
    let clip = cut.then(|| doc_rect(laid.room));
    let mut out = Vec::new();
    let mut byte = 0;
    for row in &laid.galley.rows {
        let from = byte;
        byte += row.glyphs.iter().map(|g| g.chr.len_utf8()).sum::<usize>() + usize::from(row.ends_with_newline);
        // A line there is no room for is not seen, and not to be found either. Letters do not fill all of its height.
        let ink = row.rect().translate(laid.origin.to_vec2()).shrink2(vec2(0.0, 0.2 * row.size.y));
        if cut && !laid.room.intersects(ink) {
            continue;
        }
        for run in runs(laid, row, from, faces) {
            let about = rect.center();
            if let Some(letters) = shaped(laid, row, &run, faces) {
                out.push(Item { mark: Mark::Letters { letters, angle, about }, clip });
            }
            if let Some(line) = underline(laid, row, &run) {
                let line = if angle == 0.0 { line } else { line.turned(Affine::rotate_about(angle, about)) };
                out.push(Item { mark: Mark::Shape(line), clip });
            }
        }
    }
    out
}

fn doc_rect(r: egui::Rect) -> Rect {
    Rect::new(f64::from(r.left()), f64::from(r.top()), f64::from(r.right()), f64::from(r.bottom()))
}

/// Cuts a line, whose first letter is at `byte` of the text, where the style or the font changes.
fn runs(laid: &Laid, row: &PlacedRow, mut byte: usize, faces: &Faces) -> Vec<Run> {
    let job = &laid.galley.job;
    let mut out: Vec<Run> = Vec::new();
    let mut chain = (usize::MAX, Vec::new());
    for (i, g) in row.glyphs.iter().enumerate() {
        let next = byte + g.chr.len_utf8();
        let Some(section) = job.sections.iter().position(|s| (s.byte_range.start.0..s.byte_range.end.0).contains(&byte)) else { break };
        if chain.0 != section {
            chain = (section, faces.of(&job.sections[section].format.font_id.family));
        }
        // What belongs to the letter before it, such as an accent of its own, stays with it. A space is in every font.
        let goes_along = g.advance_width == 0.0 && g.uv_rect.is_nothing();
        let last = out.last_mut().filter(|r| r.section == section);
        let font = match &last {
            Some(r) if goes_along || g.chr.is_whitespace() => r.font,
            _ => chain.1.iter().position(|(_, d)| sign_of(d, g.chr).is_some()).unwrap_or(0),
        };
        match last {
            Some(r) if r.font == font => (r.to, r.bytes.end) = (i + 1, next),
            _ => out.push(Run { section, font, from: i, to: i + 1, bytes: byte..next }),
        }
        byte = next;
    }
    out
}

/// The sign a font has for a letter.
fn sign_of(data: &FontData, c: char) -> Option<u32> {
    let c = if c.is_whitespace() { ' ' } else { c };
    let font = skrifa::FontRef::from_index((*data.font).as_ref(), data.index).ok()?;
    font.charmap().map(c).map(|g| g.to_u32()).filter(|g| *g != 0)
}

/// The signs of a stretch, each where the drawing library put the letter it begins with.
fn shaped(laid: &Laid, row: &PlacedRow, run: &Run, faces: &mut Faces) -> Option<Letters> {
    let job = &laid.galley.job;
    let format = &job.sections[run.section].format;
    let (name, data) = faces.of(&format.font_id.family).into_iter().nth(run.font)?;
    let text = job.text.get(run.bytes.clone())?.to_string();
    let size = format.font_id.size * data.tweak.scale;
    let placed: Vec<(usize, f32)> = text.char_indices().map(|(at, _)| at).zip(row.glyphs.get(run.from..run.to)?.iter().map(|g| g.pos.x)).collect();
    let foot = laid.origin.y + row.pos.y + row.glyphs.get(run.from)?.pos.y + size * data.tweak.y_offset_factor + data.tweak.y_offset;
    let left = laid.origin.x + row.pos.x;

    let font = harfrust::FontRef::from_index((*data.font).as_ref(), data.index).ok()?;
    let each = size / f32::from(font.metrics(skrifa::instance::Size::unscaled(), skrifa::instance::LocationRef::default()).units_per_em).max(1.0);
    let shaper = harfrust::ShaperData::new(&font);
    let instance = weight(&data)
        .map(|value| harfrust::ShaperInstance::from_variations(&font, [harfrust::Variation { tag: harfrust::Tag::new(b"wght"), value }]));
    let mut buffer = harfrust::UnicodeBuffer::new();
    buffer.push_str(&text);
    buffer.guess_segment_properties();
    let backwards = buffer.direction() == harfrust::Direction::RightToLeft;
    let signs = shaper.shaper(&font).instance(instance.as_ref()).build().shape(buffer, harfrust::ShapeOptions::new());

    let mut all: Vec<Letter> = Vec::new();
    let mut pen = placed.iter().map(|p| p.1).fold(f32::MAX, f32::min);
    let mut before = None;
    for (info, pos) in signs.glyph_infos().iter().zip(signs.glyph_positions()) {
        let at = info.cluster as usize;
        let c = text.get(at..)?.chars().next()?;
        // Each letter begins where it was put; what else belongs to it follows from there.
        if before != Some(at)
            && !backwards
            && let Ok(i) = placed.binary_search_by_key(&at, |p| p.0)
        {
            pen = placed[i].1;
        }
        before = Some(at);
        let glyph = if c.is_whitespace() { sign_of(&data, ' ').unwrap_or(0) } else { info.glyph_id };
        let x = left + pen + pos.x_offset as f32 * each;
        all.push(Letter { glyph, x: f64::from(x), y: f64::from(foot - pos.y_offset as f32 * each), text: at..at });
        pen += pos.x_advance as f32 * each;
    }
    // A sign stands for all letters up to the next one.
    let mut starts: Vec<usize> = all.iter().map(|l| l.text.start).collect();
    starts.sort_unstable();
    starts.dedup();
    for l in &mut all {
        l.text.end = starts.iter().copied().find(|s| *s > l.text.start).unwrap_or(text.len());
    }
    let thick = laid.again.as_ref().filter(|(g, _)| g.job.sections.get(run.section).is_some_and(|s| s.format.color != Color32::TRANSPARENT));
    let thicker = thick.map_or(0.0, |(_, aside)| f64::from(aside.x));
    let color = paint::doc_color(format.color);
    Some(Letters { face: faces.number(&name, &data), size: f64::from(size), color, text, all, thicker, leans: format.italics })
}

/// The line under a stretch, where it has one.
fn underline(laid: &Laid, row: &PlacedRow, run: &Run) -> Option<DrawCmd> {
    let stroke = laid.galley.job.sections[run.section].format.underline;
    let (first, last) = (row.glyphs.get(run.from)?, row.glyphs.get(run.to.checked_sub(1)?)?);
    if stroke.width <= 0.0 {
        return None;
    }
    let at = laid.origin + row.pos.to_vec2();
    let (y, half) = (at.y + first.logical_rect().bottom(), stroke.width / 2.0);
    let rect = egui::Rect::from_min_max(Pos2::new(at.x + first.pos.x, y - half), Pos2::new(at.x + last.max_x(), y + half));
    Some(DrawCmd::Fill { rect: doc_rect(rect), shape: Shape::Rect { corner_radius: 0.0 }, color: paint::doc_color(stroke.color) })
}

/// A picture as the file it is, placed so that the part of it that is meant lies in its box.
fn picture(session: &Session, ctx: &egui::Context, cmd: &DrawCmd, media: &str) -> Option<Item> {
    let DrawCmd::Image { rect, crop, fit, focus, opacity, angle, .. } = cmd else { return None };
    let (_, size) = images::texture(ctx, media)?;
    let whole = session.file.media.get(media)?;
    let r = AS_IT_IS.rect(*rect);
    let (dest, uv) = images::place(r, size, [crop.x0, crop.y0, crop.x1, crop.y1], fit, *focus);
    let part = uv.min.x > 1e-4 || uv.min.y > 1e-4 || uv.max.x < 1.0 - 1e-4 || uv.max.y < 1.0 - 1e-4;
    let turned = angle.abs() > 1e-6;
    // A box to look through stays upright: of a turned picture only the part that is seen goes along.
    let (bytes, dest, clip) = if part && turned {
        let all = image::load_from_memory(whole).ok()?;
        let of = |v: f32, side: usize| (v.clamp(0.0, 1.0) * side as f32).round() as u32;
        let (x, y) = (of(uv.min.x, size[0]), of(uv.min.y, size[1]));
        let some = all.crop_imm(x, y, (of(uv.max.x, size[0]) - x).max(1), (of(uv.max.y, size[1]) - y).max(1));
        let mut out = std::io::Cursor::new(Vec::new());
        some.to_rgba8().write_to(&mut out, image::ImageFormat::Png).ok()?;
        (out.into_inner(), dest, None)
    } else if part {
        let (w, h) = (dest.width() / uv.width().max(1e-6), dest.height() / uv.height().max(1e-6));
        let from = Pos2::new(dest.left() - uv.left() * w, dest.top() - uv.top() * h);
        (whole.clone(), egui::Rect::from_min_size(from, vec2(w, h)), Some(doc_rect(dest.intersect(r))))
    } else {
        (whole.clone(), dest, (!turned && !r.expand(0.01).contains_rect(dest)).then(|| doc_rect(r)))
    };
    let d = doc_rect(dest);
    let place = Affine::translate((d.x0, d.y0)) * Affine::scale_non_uniform(d.width(), d.height());
    let place = if turned { Affine::rotate_about(*angle, rect.center()) * place } else { place };
    let bytes: Bytes = Arc::new(bytes);
    Some(Item { mark: Mark::Picture { bytes, place, opacity: opacity.clamp(0.0, 1.0) }, clip })
}

/// A shadow, drawn as on the screen into a picture that can be seen through.
fn shadow(cmd: &DrawCmd) -> Option<Item> {
    use hs_geom::kurbo::Shape as _;
    let around = match cmd {
        DrawCmd::BoxShadow { rect, blur, .. } => rect.inflate(blur + 2.0, blur + 2.0),
        DrawCmd::PathShadow { path, spread, blur, .. } => path.bounding_box().inflate(spread + blur + 2.0, spread + blur + 2.0),
        _ => return None,
    };
    let zoom = SOFT.min(MOST / around.width().max(around.height()).max(1.0));
    let size = [(around.width() * zoom).ceil().max(1.0) as usize, (around.height() * zoom).ceil().max(1.0) as usize];
    let ctx = egui::Context::default();
    let view = View { origin: Pos2::new((-around.x0 * zoom) as f32, (-around.y0 * zoom) as f32), zoom: zoom as f32 };
    let mut textures = Textures::default();
    let mut out = ctx.run_ui(input(vec2(size[0] as f32, size[1] as f32), 1.0), |ui| {
        paint::paint(&ui.ctx().layer_painter(egui::LayerId::background()), view, std::slice::from_ref(cmd));
    });
    textures.take(&out.textures_delta);
    out.textures_delta.clear();
    let bytes: Bytes = Arc::new(drawn_clear(&textures, &ctx.tessellate(out.shapes, out.pixels_per_point), size)?);
    let corner = Point::new(around.x0, around.y0);
    let place = Affine::translate(corner.to_vec2()) * Affine::scale_non_uniform(size[0] as f64 / zoom, size[1] as f64 / zoom);
    Some(Item { mark: Mark::Picture { bytes, place, opacity: 1.0 }, clip: None })
}

#[cfg(test)]
mod tests {
    use hs_engine::{Session, Show};
    use hs_render::DrawCmd;
    use hs_render::page::Mark;
    use serde_json::{Value, json};

    use super::page;

    fn run(s: &mut Session, cmd: &str, p: Value) -> Value {
        s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd}: {e}"))
    }

    fn text(s: &mut Session, words: &str, y: f64, more: Value) {
        let mut p = json!({"kind": "text", "text": words, "x": 40, "y": y, "width": 500, "height": 40, "style": {"fontSize": 20}});
        for (k, v) in more.as_object().into_iter().flatten() {
            p[k] = v.clone();
        }
        run(s, "widget.add", p);
    }

    /// Written into a PDF and read out of it again, by somebody who knows nothing of the card.
    fn read_back(s: &Session) -> Vec<Vec<String>> {
        let mut book = hs_pdf::write::binder("A card");
        book.add(&page(s, Show::Card(s.current)).unwrap()).unwrap();
        hs_pdf::read::tables(&book.finish().unwrap()).unwrap().pop().unwrap().1
    }

    #[test]
    fn words_of_a_card_are_words_in_the_pdf() {
        let mut s = Session::untitled();
        text(&mut s, "Coffee, a fine office and a waffle", 20.0, json!({}));
        text(&mut s, "Wide apart", 70.0, json!({"style": {"fontSize": 20, "letterSpacing": 3}}));
        text(
            &mut s,
            "Gr\u{fc}\u{df}e, \u{201c}sch\u{f6}n\u{201d} \u{2014} 100 \u{20ac}",
            120.0,
            json!({"style": {"fontSize": 20, "italic": true, "underline": true}}),
        );
        text(&mut s, "Bold and plain", 170.0, json!({"style": {"fontSize": 20, "spans": [{"start": 0, "end": 4, "bold": true}]}}));
        text(&mut s, "These words need more than one line, for their box is narrow", 220.0, json!({"width": 260, "height": 90}));
        text(&mut s, "Line one\nLine two\nNo room for this", 330.0, json!({"height": 56}));
        text(&mut s, "On its side", 450.0, json!({"rotation": 90}));
        run(&mut s, "widget.prebuilt", json!({"kind": "button", "words": "Press me", "x": 600, "y": 400}));
        let said: Vec<String> = read_back(&s).into_iter().map(|l| l.join(" | ")).collect();
        assert_eq!(
            said,
            [
                "Coffee, a fine office and a waffle",
                "Wide apart",
                "Gr\u{fc}\u{df}e, \u{201c}sch\u{f6}n\u{201d} \u{2014} 100 \u{20ac}",
                "Bold and plain",
                "These words need more",
                "than one line, for their box",
                "is narrow",
                "Line one",
                "Line two",
                "Press me"
            ]
        );
    }

    #[test]
    fn letters_stand_where_the_screen_has_them() {
        let mut s = Session::untitled();
        text(&mut s, "Tall AVAWA", 100.0, json!({"style": {"fontSize": 40}}));
        let p = page(&s, Show::Card(s.current)).unwrap();
        let Some(letters) = p.items.iter().find_map(|i| if let Mark::Letters { letters, .. } = &i.mark { Some(letters) } else { None }) else {
            panic!("no letters")
        };
        // The very places of the editor's own layout, drawn four times as fine.
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(super::input(egui::vec2(800.0, 600.0), super::FINE), |ui| {
            let g = ui.painter().layout_no_wrap("Tall AVAWA".into(), egui::FontId::proportional(40.0), egui::Color32::BLACK);
            let xs: Vec<f64> = g.rows[0].glyphs.iter().map(|g| f64::from(g.pos.x) + 44.0).collect();
            for (l, x) in letters.all.iter().zip(&xs) {
                assert!((l.x - x).abs() < 0.3, "{} at {}, on the screen at {x}", &letters.text[l.text.clone()], l.x);
            }
            assert_eq!(letters.all.len(), xs.len());
        });
        out.textures_delta.clear();
        assert!(letters.all.iter().all(|l| l.y > 110.0 && l.y < 150.0), "{:?}", letters.all[0]);
        assert_eq!((letters.size, letters.leans, letters.thicker), (40.0, false, 0.0));
    }

    /// A PNG, half as high as wide.
    fn picture() -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_fn(40, 20, |x, _| image::Rgb([(x * 6) as u8, 0, 90])).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn pictures_shadows_and_shapes_go_along() {
        let mut s = Session::untitled();
        s.file.media.insert("Dot.png".into(), picture());
        // Larger than a graphics card in its first frame takes them.
        let mut large = std::io::Cursor::new(Vec::new());
        image::GrayImage::new(2100, 30).write_to(&mut large, image::ImageFormat::Png).unwrap();
        s.file.media.insert("Large.png".into(), large.into_inner());
        assert!(crate::snapshot::picture(&s, Show::Card(s.current), 200.0).is_some());
        let add = |s: &mut Session, p: Value| run(s, "widget.add", p);
        add(
            &mut s,
            json!({"kind": "rectangle", "x": 50, "y": 50, "width": 100, "height": 60, "style": {"fill": "#ffffff", "shadows": [{"color": "#000000", "x": 0, "y": 4, "blur": 10, "spread": 0}]}}),
        );
        add(&mut s, json!({"kind": "image", "x": 200, "y": 50, "width": 100, "height": 100, "props": {"media": "Dot.png", "fit": "fill"}}));
        add(
            &mut s,
            json!({"kind": "image", "x": 400, "y": 50, "width": 100, "height": 100, "rotation": 30, "props": {"media": "Dot.png", "fit": "fill"}}),
        );
        add(&mut s, json!({"kind": "image", "x": 400, "y": 250, "width": 100, "height": 100, "props": {"media": "Gone.png"}}));
        let p = page(&s, Show::Card(s.current)).unwrap();
        let pictures: Vec<_> =
            p.items.iter().filter_map(|i| if let Mark::Picture { place, .. } = &i.mark { Some((place.as_coeffs(), i.clip)) } else { None }).collect();
        assert_eq!(pictures.len(), 3, "a shadow, and a picture upright and turned");
        // Filling its box, the picture is twice as wide as that, and only what is in the box is seen.
        let (place, clip) = &pictures[1];
        assert_eq!((place[0].round(), place[3].round(), place[4].round()), (200.0, 100.0, 150.0));
        assert_eq!(clip.map(|r| (r.x0, r.x1)), Some((200.0, 300.0)));
        assert!(pictures[2].1.is_none(), "a turned one is cut out beforehand");
        assert!(p.items.iter().any(|i| matches!(&i.mark, Mark::Shape(DrawCmd::Fill { rect, .. }) if rect.x0 == 400.0 && rect.y0 == 250.0)));
        let mut book = hs_pdf::write::binder("Pictures");
        book.add(&p).unwrap();
        assert!(book.finish().unwrap().starts_with(b"%PDF"));
        assert!(page(&s, Show::Planned(s.current, 1)).is_none());
    }
}
