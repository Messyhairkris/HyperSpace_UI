//! A picture of a card without a window: for an agent that works on this computer and wants to see what it made, and
//! beside a request, so that what is asked about can be looked at.
//!
//! The card is drawn by the same code as in the editor, by egui into triangles; here they are filled in by hand, as
//! a graphics card would, so that no graphics card and no window is needed.

use std::collections::BTreeMap;

use egui::epaint::{ClippedPrimitive, ImageData, Primitive, Vertex};
use egui::{Color32, Pos2, TextureId, vec2};
use hs_doc::CardId;
use hs_engine::{Session, Show};

use crate::fonts::Fonts;
use crate::images::Pictures;
use crate::paint::{self, View};

/// The longest side of a picture, when nothing else is asked for.
pub const LONGEST: f64 = 1200.0;

/// Pictures in the drawing library's own form: colours that hold their share of see-through already.
#[derive(Default)]
pub(crate) struct Textures(BTreeMap<TextureId, ([usize; 2], Vec<Color32>)>);

impl Textures {
    pub(crate) fn take(&mut self, delta: &egui::TexturesDelta) {
        for (id, change) in delta.set.iter().flat_map(|(id, all)| all.iter().map(move |c| (id, c))) {
            let ImageData::Color(image) = &change.image;
            match change.pos {
                None => {
                    self.0.insert(*id, (image.size, image.pixels.clone()));
                }
                Some([x, y]) => {
                    let Some((size, pixels)) = self.0.get_mut(id) else { continue };
                    for (row, line) in image.pixels.chunks_exact(image.size[0].max(1)).enumerate() {
                        let from = (y + row) * size[0] + x;
                        if let Some(there) = pixels.get_mut(from..from + line.len()) {
                            there.copy_from_slice(line);
                        }
                    }
                }
            }
        }
    }

    /// The colour at `u`, `v`, mixed from the four nearest, 0 to 255 a part.
    fn at(&self, id: TextureId, u: f32, v: f32) -> [f32; 4] {
        let Some(([w, h], pixels)) = self.0.get(&id) else { return [255.0; 4] };
        let (x, y) = (u * *w as f32 - 0.5, v * *h as f32 - 0.5);
        let (left, top) = (x.floor(), y.floor());
        let (fx, fy) = (x - left, y - top);
        let one = |dx: f32, dy: f32| {
            let cx = ((left + dx).max(0.0) as usize).min(w.saturating_sub(1));
            let cy = ((top + dy).max(0.0) as usize).min(h.saturating_sub(1));
            pixels.get(cy * w + cx).copied().unwrap_or(Color32::TRANSPARENT).to_array().map(f32::from)
        };
        let (a, b, c, d) = (one(0.0, 0.0), one(1.0, 0.0), one(0.0, 1.0), one(1.0, 1.0));
        std::array::from_fn(|i| (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy)
    }
}

/// What the triangles are painted on.
struct Sheet {
    size: [usize; 2],
    pixels: Vec<[f32; 4]>,
}

impl Sheet {
    fn fill(&mut self, textures: &Textures, p: &ClippedPrimitive) {
        let Primitive::Mesh(mesh) = &p.primitive else { return };
        for three in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = three.map(|n| mesh.vertices.get(n as usize));
            if let (Some(a), Some(b), Some(c)) = (a, b, c) {
                self.triangle(textures, mesh.texture_id, p.clip_rect, [a, b, c]);
            }
        }
    }

    /// Fills one triangle. Its corners are rounded to parts of a pixel and reckoned with in whole numbers, so that two
    /// triangles that meet agree on every pixel between them.
    fn triangle(&mut self, textures: &Textures, texture: TextureId, clip: egui::Rect, [a, mut b, mut c]: [&Vertex; 3]) {
        const PARTS: i64 = 256;
        type At = (i64, i64);
        let at = |v: &Vertex| -> At { ((v.pos.x * PARTS as f32).round() as i64, (v.pos.y * PARTS as f32).round() as i64) };
        let cross = |p: At, q: At, r: At| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
        let mut area = cross(at(a), at(b), at(c));
        if area < 0 {
            (b, c, area) = (c, b, -area);
        }
        if area == 0 {
            return;
        }
        let corners = [at(a), at(b), at(c)];
        // A pixel exactly on an edge is this triangle's at its top and left, and its neighbour's at the others.
        let edges = [(1, 2), (2, 0), (0, 1)].map(|(from, to): (usize, usize)| {
            let (p, q) = (corners[from], corners[to]);
            (p, q, i64::from(!(q.1 < p.1 || (q.1 == p.1 && q.0 > p.0))))
        });
        let bound =
            |v: [f32; 3], low: f32, high: f32| (v.into_iter().fold(f32::MAX, f32::min).max(low), v.into_iter().fold(f32::MIN, f32::max).min(high));
        let (x0, x1) = bound([a.pos.x, b.pos.x, c.pos.x], clip.left().max(0.0), clip.right().min(self.size[0] as f32));
        let (y0, y1) = bound([a.pos.y, b.pos.y, c.pos.y], clip.top().max(0.0), clip.bottom().min(self.size[1] as f32));
        for y in y0.floor() as usize..y1.ceil().max(0.0) as usize {
            for x in x0.floor() as usize..x1.ceil().max(0.0) as usize {
                if !clip.contains(Pos2::new(x as f32 + 0.5, y as f32 + 0.5)) {
                    continue;
                }
                let here = (x as i64 * PARTS + PARTS / 2, y as i64 * PARTS + PARTS / 2);
                let inside = edges.map(|(p, q, least)| Some(cross(p, q, here)).filter(|w| *w >= least));
                let [Some(wa), Some(wb), Some(wc)] = inside else { continue };
                let [wa, wb, wc] = [wa, wb, wc].map(|w| (w as f64 / area as f64) as f32);
                let texel = textures.at(texture, a.uv.x * wa + b.uv.x * wb + c.uv.x * wc, a.uv.y * wa + b.uv.y * wb + c.uv.y * wc);
                let (ca, cb, cc) = (a.color.to_array(), b.color.to_array(), c.color.to_array());
                let Some(under) = self.pixels.get_mut(y * self.size[0] + x) else { continue };
                let ink: [f32; 4] =
                    std::array::from_fn(|i| (f32::from(ca[i]) * wa + f32::from(cb[i]) * wb + f32::from(cc[i]) * wc) * texel[i] / 255.0);
                let through = 1.0 - ink[3] / 255.0;
                for (u, i) in under.iter_mut().zip(ink) {
                    *u = i + *u * through;
                }
            }
        }
    }
    fn png(&self) -> Option<Vec<u8>> {
        let bytes: Vec<u8> = self.pixels.iter().flat_map(|p| p[..3].iter().map(|v| v.round().clamp(0.0, 255.0) as u8)).collect();
        let picture = image::RgbImage::from_raw(self.size[0] as u32, self.size[1] as u32, bytes)?;
        let mut out = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut out, image::ImageFormat::Png).ok()?;
        Some(out.into_inner())
    }
}

/// What is to be shown, as a PNG whose longer side is at most `longest`: what [`Session::painter`] is given.
pub fn picture(session: &Session, show: Show, longest: f64) -> Option<Vec<u8>> {
    match show {
        Show::Card(card) => of_card(session, session.stack(), card, false, longest),
        Show::Window(card, window) => of_card(session, &hs_engine::cmd::windows::with_open(session.stack(), window), card, false, longest),
        Show::Noted(card) => of_card(session, session.stack(), card, true, longest),
        Show::Planned(card, item) => planned(session, card, item, longest),
    }
}

/// A picture somebody put on the plan of `card`, cut to the part that is meant.
fn planned(session: &Session, card: CardId, item: u32, longest: f64) -> Option<Vec<u8>> {
    let item = session.stack().card(card)?.plan.sheet.iter().find(|i| i.n == item)?;
    let whole = image::load_from_memory(session.file.media.get(&item.media)?).ok()?;
    let (w, h) = (f64::from(whole.width()), f64::from(whole.height()));
    let [x0, y0, x1, y1] = item.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let part = whole.crop_imm((x0 * w) as u32, (y0 * h) as u32, (((x1 - x0) * w) as u32).max(1), (((y1 - y0) * h) as u32).max(1));
    let most = longest.clamp(16.0, 4096.0) as u32;
    let small = if part.width().max(part.height()) > most { part.thumbnail(most, most) } else { part };
    let mut out = std::io::Cursor::new(Vec::new());
    small.to_rgba8().write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// The card `card` as it is in `stack`, with the fonts and pictures of `session`, and with the pins of its notes when `noted`.
fn of_card(session: &Session, stack: &hs_doc::Stack, card: CardId, noted: bool, longest: f64) -> Option<Vec<u8>> {
    let layout = hs_layout::layout_card(stack, card)?;
    let cmds = hs_render::render_card(stack, card, &layout)?;
    let (w, h) = (stack.card_size.width.max(1.0), stack.card_size.height.max(1.0));
    let zoom = (longest.clamp(16.0, 4096.0) / w.max(h)).min(4.0) as f32;
    let size = [(w as f32 * zoom).round().max(1.0) as usize, (h as f32 * zoom).round().max(1.0) as usize];

    let ctx = egui::Context::default();
    let (mut fonts, mut pictures, mut textures) = (Fonts::default(), Pictures::default(), Textures::default());
    let mut last = Vec::new();
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(size[0] as f32, size[1] as f32))),
        // No graphics card sets a limit here.
        max_texture_side: Some(1 << 15),
        ..egui::RawInput::default()
    };
    // How big a picture may be is known after a first frame.
    let mut first = ctx.run_ui(input(), |_| {});
    textures.take(&first.textures_delta);
    first.textures_delta.clear();
    // Fonts are asked for in one frame, given in the next and drawn with in the one after.
    for _ in 0..FRAMES {
        fonts.sync(&ctx, &session.file);
        pictures.sync(&ctx, &session.file.media, "picture");
        let mut out = ctx.run_ui(input(), |ui| {
            let painter = ui.ctx().layer_painter(egui::LayerId::background());
            let view = View { origin: Pos2::ZERO, zoom };
            pictures.during(ui.ctx(), || paint::paint(&painter, view, &cmds));
            for p in noted.then(|| crate::notes::pins(stack, card, &layout, view, Some(ui.ctx().content_rect()))).iter().flatten() {
                crate::notes::paint_pin(&painter, p.rect, p.n, 1.0);
            }
        });
        textures.take(&out.textures_delta);
        out.textures_delta.clear();
        last = ctx.tessellate(out.shapes, out.pixels_per_point);
        if fonts.is_settled(&ctx) {
            break;
        }
    }
    drawn(&textures, &last, size)
}

/// What was made into triangles, as a PNG on white.
pub(crate) fn drawn(textures: &Textures, all: &[ClippedPrimitive], size: [usize; 2]) -> Option<Vec<u8>> {
    let mut sheet = Sheet { size, pixels: vec![[255.0; 4]; size[0] * size[1]] };
    all.iter().for_each(|p| sheet.fill(textures, p));
    sheet.png()
}

/// The same on nothing: what is not covered can be seen through.
pub(crate) fn drawn_clear(textures: &Textures, all: &[ClippedPrimitive], size: [usize; 2]) -> Option<Vec<u8>> {
    let mut sheet = Sheet { size, pixels: vec![[0.0; 4]; size[0] * size[1]] };
    all.iter().for_each(|p| sheet.fill(textures, p));
    let of = |p: &[f32; 4]| {
        // Colours hold their share of see-through already; a file keeps them apart.
        let part = |v: f32| if p[3] > 0.0 { (v * 255.0 / p[3]).round().clamp(0.0, 255.0) as u8 } else { 0 };
        [part(p[0]), part(p[1]), part(p[2]), p[3].round().clamp(0.0, 255.0) as u8]
    };
    let picture = image::RgbaImage::from_raw(size[0] as u32, size[1] as u32, sheet.pixels.iter().flat_map(of).collect())?;
    let mut out = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// Frames drawn at most until every font is there.
pub(crate) const FRAMES: usize = 24;

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::picture;
    use hs_engine::{Session, Show};

    fn pixels(s: &Session, longest: f64) -> image::RgbImage {
        image::load_from_memory(&picture(s, Show::Card(s.current), longest).unwrap()).unwrap().to_rgb8()
    }

    #[test]
    fn a_card_is_pictured_without_a_window() {
        let mut s = Session::untitled();
        let run = |s: &mut Session, cmd: &str, p| s.execute(cmd, &p).unwrap();
        run(&mut s, "background.set", json!({"fill": "#fff6e8"}));
        run(&mut s, "widget.add", json!({"kind": "rectangle", "x": 100, "y": 100, "width": 200, "height": 100, "style": {"fill": "#1b2a5c"}}));
        run(
            &mut s,
            "widget.add",
            json!({"kind": "rectangle", "x": 200, "y": 100, "width": 200, "height": 100, "style": {"fill": "#ff0000", "opacity": 0.5}}),
        );
        let full = pixels(&s, 800.0);
        assert_eq!(full.dimensions(), (800, 600));
        assert_eq!((full.get_pixel(5, 5).0, full.get_pixel(150, 150).0), ([0xff, 0xf6, 0xe8], [0x1b, 0x2a, 0x5c]));
        let mixed = full.get_pixel(250, 150).0;
        assert!((mixed[0] as i32 - 141).abs() < 4 && (mixed[1] as i32 - 21).abs() < 4, "{mixed:?}");
        // Smaller, and with words: there is ink where they are.
        run(
            &mut s,
            "widget.add",
            json!({"kind": "text", "text": "Lighthouse", "x": 100, "y": 300, "width": 400, "height": 80, "style": {"fontSize": 60}}),
        );
        let small = pixels(&s, 400.0);
        assert_eq!(small.dimensions(), (400, 300));
        let dark = small.enumerate_pixels().filter(|(x, y, p)| (50..250).contains(x) && (150..190).contains(y) && p.0[0] < 100).count();
        assert!((200..4000).contains(&dark), "{dark} dark pixels");
    }

    /// A font of the computer, and a picture on a plan, of which only a part is meant.
    #[test]
    fn fonts_and_planned_pictures_are_shown() {
        let mut s = Session::untitled();
        let add = |s: &mut Session, font: &str| {
            s.execute(
                "widget.add",
                &json!({"kind": "text", "text": "Mmmmmm", "x": 20, "y": 20, "width": 700, "height": 120, "style": {"fontSize": 80, "font": font}}),
            )
            .unwrap()["id"]
                .clone()
        };
        let id = add(&mut s, "");
        let usual = pixels(&s, 800.0);
        if hs_engine::fonts::installed().iter().any(|i| i.face.family == "Georgia") {
            s.execute("widget.set", &json!({"id": id, "style": {"font": "Georgia"}})).unwrap();
            assert!(pixels(&s, 800.0) != usual, "drawn in its own font");
        }
        // Left half red, right half blue; the right half is meant.
        let made = image::RgbImage::from_fn(200, 100, |x, _| image::Rgb(if x < 100 { [255, 0, 0] } else { [0, 0, 255] }));
        let mut png = std::io::Cursor::new(Vec::new());
        made.write_to(&mut png, image::ImageFormat::Png).unwrap();
        s.file.media.insert("Two.png".into(), png.into_inner());
        let made = s.execute("plan.draw", &json!({"what": "picture", "media": "Two.png", "x": 0, "y": 0, "width": 200, "height": 100})).unwrap();
        let n = made["item"].as_u64().unwrap() as u32;
        let card = s.current;
        s.execute("plan.change", &json!({"item": n, "crop": [0.5, 0.0, 1.0, 1.0]})).unwrap();
        let seen = image::load_from_memory(&picture(&s, Show::Planned(card, n), 50.0).unwrap()).unwrap().to_rgb8();
        assert_eq!((seen.dimensions(), seen.get_pixel(3, 3).0), ((50, 50), [0, 0, 255]));
        assert!(picture(&s, Show::Planned(card, 99), 50.0).is_none());
    }

    /// Where triangles meet nothing is painted twice, and nothing is left out: seen where all is half see-through.
    #[test]
    fn triangles_that_meet_leave_no_seam() {
        let mut s = Session::untitled();
        s.execute(
            "widget.add",
            &json!({"kind": "ellipse", "x": 100, "y": 100, "width": 400, "height": 400, "style": {"fill": "#000000", "opacity": 0.5}}),
        )
        .unwrap();
        let p = pixels(&s, 800.0);
        for y in 150..450 {
            for x in 250..350 {
                let v = p.get_pixel(x, y).0[0];
                assert!((120..=135).contains(&v), "{x}, {y}: {v}");
            }
        }
    }
}
