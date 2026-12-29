//! The stack's pictures (PNG and JPEG media) as textures, and where a picture lands in its box
//! (the style guide's step 12: crop and focal point). Textures are decoded once per picture and
//! kept while the stack has it; painting finds them through egui's memory, so every place that
//! paints a card (canvas, Browse, thumbnails, player) shows the same.

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::{Pos2, Rect, TextureId};

use crate::app::EditorApp;

type Shown = Arc<BTreeMap<String, (TextureId, [usize; 2])>>;

fn key() -> egui::Id {
    egui::Id::unique("hs-pictures")
}

/// Media a picture can come from, by its name.
pub(crate) fn is_picture(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg"].iter().any(|e| lower.ends_with(e))
}

/// Decoded pictures, by media name, with the byte length they were decoded from.
#[derive(Default)]
pub(crate) struct Pictures {
    loaded: BTreeMap<String, (usize, Option<egui::TextureHandle>)>,
}

impl Pictures {
    /// Decodes new or changed pictures of `media` and drops those it no longer has; whether any
    /// changed. `whose` tells the textures of one stack from another's.
    pub(crate) fn sync(&mut self, ctx: &egui::Context, media: &BTreeMap<String, Vec<u8>>, whose: &str) -> bool {
        let mut changed = false;
        for (name, bytes) in media.iter().filter(|(n, _)| is_picture(n)) {
            if self.loaded.get(name).is_some_and(|(n, _)| *n == bytes.len()) {
                continue;
            }
            let handle = image::load_from_memory(bytes).ok().map(|img| {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let pixels = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                ctx.load_texture(format!("picture:{whose}:{name}"), pixels, egui::TextureOptions::LINEAR)
            });
            self.loaded.insert(name.clone(), (bytes.len(), handle));
            changed = true;
        }
        let before = self.loaded.len();
        self.loaded.retain(|n, _| media.contains_key(n));
        changed || before != self.loaded.len()
    }

    fn shown(&self) -> Shown {
        Arc::new(self.loaded.iter().filter_map(|(n, (_, h))| h.as_ref().map(|h| (n.clone(), (h.id(), h.size())))).collect())
    }

    /// Runs `paint` with these pictures in place of the open stack's.
    pub(crate) fn during(&self, ctx: &egui::Context, paint: impl FnOnce()) {
        let others = ctx.data(|d| d.get_temp::<Shown>(key()));
        ctx.data_mut(|d| d.insert_temp(key(), self.shown()));
        paint();
        ctx.data_mut(|d| match others {
            Some(others) => {
                d.insert_temp(key(), others);
            }
            None => d.remove::<Shown>(key()),
        });
    }
}

impl EditorApp {
    /// Decodes new or changed pictures and drops those the stack no longer has.
    pub(crate) fn sync_pictures(&mut self, ctx: &egui::Context) {
        let changed = self.pictures.sync(ctx, &self.session.file.media, "open");
        if changed || ctx.data(|d| d.get_temp::<Shown>(key()).is_none()) {
            ctx.data_mut(|d| d.insert_temp(key(), self.pictures.shown()));
        }
    }
}

impl EditorApp {
    /// Which picture an image object shows, for the title of its section.
    pub(crate) fn picture_of(&self, id: hs_doc::WidgetId) -> String {
        let name = self.session.stack().find_widget(id).map(|(_, w)| w.prop("media").as_text()).unwrap_or_default();
        if name.is_empty() { "none yet".into() } else { name }
    }

    /// The inspector's Picture section for an image object.
    pub(crate) fn picture_section(&mut self, ui: &mut egui::Ui, id: hs_doc::WidgetId) {
        let Some((_, w)) = self.session.stack().find_widget(id) else { return };
        let w = w.clone();
        let num = |k: &str, d: f64| w.prop(k).as_number().unwrap_or(d);
        let current = w.prop("media").as_text();
        let names: Vec<String> = self.session.file.media.keys().filter(|n| is_picture(n)).cloned().collect();
        let mut props: Option<serde_json::Value> = None;
        ui.horizontal(|ui| {
            let shown = if current.is_empty() { "None".to_string() } else { current.clone() };
            egui::ComboBox::from_id_salt(("picture", id)).selected_text(shown).width(150.0).show_ui(ui, |ui| {
                for n in &names {
                    if ui.selectable_label(*n == current, n).clicked() {
                        props = Some(serde_json::json!({"media": n}));
                    }
                }
            });
            if ui.small_button("Add…").on_hover_text("A PNG or JPEG file, kept inside the stack").clicked()
                && let Some(path) = crate::dialogs::pick("Add a picture", "Pictures", &["png", "jpg", "jpeg"])
                && let Some(r) = self.run("media.add", serde_json::json!({"path": path.display().to_string()}))
            {
                let name = r["name"].as_str().map(str::to_string).or_else(|| path.file_name().map(|f| f.to_string_lossy().into_owned()));
                props = name.map(|n| serde_json::json!({"media": n}));
            }
        });
        let mut fit = match w.prop("fit").as_text().as_str() {
            "fit" => "fit",
            "stretch" => "stretch",
            _ => "fill",
        };
        ui.horizontal(|ui| {
            for (f, label, hint) in [
                ("fill", "Fill", "Cover the box, cut about the focus"),
                ("fit", "Fit", "Show all of it"),
                ("stretch", "Stretch", "Fill the box, out of shape"),
            ] {
                if ui.radio_value(&mut fit, f, label).on_hover_text(hint).changed() {
                    props = Some(serde_json::json!({"fit": f}));
                }
            }
        });
        let mut values =
            [num("focusX", 0.5), num("focusY", 0.5), num("cropLeft", 0.0), num("cropTop", 0.0), num("cropRight", 1.0), num("cropBottom", 1.0)];
        let keys = ["focusX", "focusY", "cropLeft", "cropTop", "cropRight", "cropBottom"];
        let mut edited = false;
        if fit != "stretch" {
            let (label, hint) = if fit == "fit" {
                ("Stands", "Where the picture stands in its box, when there is room left")
            } else {
                ("Keeps", "Which part stays in view, when the box is too narrow or too low for all of it")
            };
            crate::sections::tall_row(ui, label, hint, |ui| {
                if let Some((x, y)) = nine(ui, (values[0], values[1])) {
                    (values[0], values[1]) = (x, y);
                    edited = true;
                }
            });
        }
        let place = if fit == "fit" { "Exactly" } else { "Focus" };
        let rows = [(place, [0, 1]), ("Crop from", [2, 3]), ("Crop to", [4, 5])];
        egui::Grid::new(("picture-grid", id)).num_columns(3).spacing([6.0, 4.0]).show(ui, |ui| {
            for (row, (label, at)) in rows.into_iter().enumerate().filter(|(row, _)| *row > 0 || fit != "stretch") {
                ui.label(label).on_hover_text(match row {
                    0 => "The same as numbers: 0 is the left or the top, 1 the right or the bottom",
                    _ => "The part of the picture used, as fractions of its width and height",
                });
                for i in at {
                    let r = ui.add(egui::DragValue::new(&mut values[i]).range(0.0..=1.0).speed(0.005).max_decimals(3));
                    edited |= r.drag_stopped() || r.lost_focus();
                }
                ui.end_row();
            }
        });
        if edited {
            props = Some(serde_json::Value::Object(keys.iter().zip(values).map(|(k, v)| ((*k).to_string(), serde_json::json!(v))).collect()));
        }
        if let Some(p) = props {
            self.run("widget.set", serde_json::json!({"id": id.0, "props": p}));
        }
    }
}

impl EditorApp {
    /// File > Import data: a CSV or JSON file into a table named after it, in the stack's database.
    pub(crate) fn import_data(&mut self) {
        let Some(path) = crate::dialogs::pick("Import data", "CSV, TSV or JSON", &["csv", "tsv", "tab", "txt", "json"]) else { return };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                self.status = format!("Could not read {}: {e}", path.display());
                return;
            }
        };
        let table = path.file_stem().map_or_else(|| "imported".to_string(), |s| s.to_string_lossy().into_owned());
        if let Some(r) = self.run("data.import", serde_json::json!({"text": text, "table": table})) {
            self.status = format!(
                "{} rows into table {} ({} columns); show them with a rule: Run Query SELECT * FROM \"{}\" into a table",
                r["rows"],
                table,
                r["columns"].as_array().map_or(0, Vec::len),
                table
            );
        }
    }

    /// File > Import SVG: the file's shapes as paths in a group on this card; what was left out
    /// goes to the status bar.
    pub(crate) fn import_svg(&mut self) {
        let Some(path) = crate::dialogs::pick("Import SVG", "SVG", &["svg"]) else { return };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                self.status = format!("Could not read {}: {e}", path.display());
                return;
            }
        };
        let name = path.file_stem().map_or_else(|| "Imported SVG".to_string(), |s| s.to_string_lossy().into_owned());
        if let Some(r) = self.run("svg.import", serde_json::json!({"text": text, "name": name})) {
            let left: Vec<&str> = r["skipped"].as_array().map(|a| a.iter().filter_map(serde_json::Value::as_str).collect()).unwrap_or_default();
            self.status = if left.is_empty() {
                format!("Imported {} shapes from {}", r["shapes"], path.display())
            } else {
                format!("Imported {} shapes; left out: {}", r["shapes"], left.join(", "))
            };
        }
    }
}

/// Nine places to choose from, three by three: the one chosen, as fractions of the way across and
/// down. The one at `now` is filled in.
fn nine(ui: &mut egui::Ui, now: (f64, f64)) -> Option<(f64, f64)> {
    const STEP: f32 = 20.0;
    const NAMES: [[&str; 3]; 3] = [["Top left", "Top", "Top right"], ["Left", "Middle", "Right"], ["Bottom left", "Bottom", "Bottom right"]];
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(STEP * 3.0), egui::Sense::hover());
    let v = ui.visuals().clone();
    ui.painter().rect_filled(rect, 3.0, v.extreme_bg_color);
    let mut chosen = None;
    for (row, names) in NAMES.iter().enumerate() {
        for (column, name) in names.iter().enumerate() {
            let cell = Rect::from_min_size(rect.min + egui::vec2(column as f32, row as f32) * STEP, egui::Vec2::splat(STEP));
            let at = (column as f64 / 2.0, row as f64 / 2.0);
            let here = (now.0 - at.0).abs() < 1e-3 && (now.1 - at.1).abs() < 1e-3;
            let r = ui.interact(cell, ui.scope_id().with(("nine", row, column)), egui::Sense::click()).on_hover_text(*name);
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, here, *name));
            let size = if here { 10.0 } else { 5.0 };
            let ink = if here {
                v.selection.stroke.color
            } else if r.hovered() || r.has_focus() {
                v.strong_text_color()
            } else {
                v.weak_text_color()
            };
            ui.painter().rect_filled(Rect::from_center_size(cell.center(), egui::Vec2::splat(size)), 1.5, ink);
            if r.clicked() {
                chosen = Some(at);
            }
        }
    }
    chosen
}

/// A picture's texture and size in pixels, if the stack has it and it decoded.
pub(crate) fn texture(ctx: &egui::Context, name: &str) -> Option<(TextureId, [usize; 2])> {
    ctx.data(|d| d.get_temp::<Shown>(key())).and_then(|m| m.get(name).copied())
}

/// Where a picture of `size` pixels lands in the box `r`, and which part of it (texture
/// coordinates) shows: `crop` (fractions) is the part used; `fill` covers the box, cut about
/// `focus`; `fit` shows all of it, standing where `focus` says (as CSS's object-position: 0 at the
/// left or top, 1 at the right or bottom); anything else stretches it.
pub(crate) fn place(r: Rect, size: [usize; 2], crop: [f64; 4], fit: &str, focus: (f64, f64)) -> (Rect, Rect) {
    let [l, t, rr, b] = crop;
    let (sw, sh) = ((rr - l) * size[0] as f64, (b - t) * size[1] as f64);
    let uv = Rect::from_min_max(Pos2::new(l as f32, t as f32), Pos2::new(rr as f32, b as f32));
    if sw <= 0.0 || sh <= 0.0 || r.width() <= 0.0 || r.height() <= 0.0 {
        return (r, uv);
    }
    let (w, h) = (f64::from(r.width()), f64::from(r.height()));
    match fit {
        "fit" => {
            let scale = (w / sw).min(h / sh);
            let (dw, dh) = ((sw * scale) as f32, (sh * scale) as f32);
            let left = egui::vec2((r.width() - dw) * focus.0 as f32, (r.height() - dh) * focus.1 as f32);
            (Rect::from_min_size(r.min + left, egui::vec2(dw, dh)), uv)
        }
        "fill" => {
            let scale = (w / sw).max(h / sh);
            // The part of the crop that shows, as fractions of the whole picture.
            let (vw, vh) = (w / scale / size[0] as f64, h / scale / size[1] as f64);
            let u0 = l + (rr - l - vw).max(0.0) * focus.0;
            let v0 = t + (b - t - vh).max(0.0) * focus.1;
            (r, Rect::from_min_max(Pos2::new(u0 as f32, v0 as f32), Pos2::new((u0 + vw) as f32, (v0 + vh) as f32)))
        }
        _ => (r, uv),
    }
}

#[cfg(test)]
mod tests {
    use egui::{Pos2, Rect};

    use super::{is_picture, place};

    fn r(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1))
    }

    #[test]
    fn a_picture_fills_fits_or_stretches_and_keeps_its_focus() {
        let full = [0.0, 0.0, 1.0, 1.0];
        // A 400 x 200 picture in a 100 x 100 box.
        let (dest, uv) = place(r(0.0, 0.0, 100.0, 100.0), [400, 200], full, "fill", (0.5, 0.5));
        assert_eq!(dest, r(0.0, 0.0, 100.0, 100.0));
        assert_eq!(uv, r(0.25, 0.0, 0.75, 1.0), "the middle half shows");
        let (_, uv) = place(r(0.0, 0.0, 100.0, 100.0), [400, 200], full, "fill", (0.0, 0.5));
        assert_eq!(uv, r(0.0, 0.0, 0.5, 1.0), "focus on the left edge");
        let (_, uv) = place(r(0.0, 0.0, 100.0, 100.0), [400, 200], full, "fill", (1.0, 0.5));
        assert_eq!(uv, r(0.5, 0.0, 1.0, 1.0));
        let (dest, uv) = place(r(0.0, 0.0, 100.0, 100.0), [400, 200], full, "fit", (0.5, 0.5));
        assert_eq!(dest, r(0.0, 25.0, 100.0, 75.0), "all of it, letterboxed");
        assert_eq!(uv, r(0.0, 0.0, 1.0, 1.0));
        // At the top, and at the bottom; there is no room to the sides.
        assert_eq!(place(r(0.0, 0.0, 100.0, 100.0), [400, 200], full, "fit", (0.0, 0.0)).0, r(0.0, 0.0, 100.0, 50.0));
        assert_eq!(place(r(0.0, 0.0, 100.0, 100.0), [400, 200], full, "fit", (0.5, 1.0)).0, r(0.0, 50.0, 100.0, 100.0));
        let (dest, uv) = place(r(0.0, 0.0, 100.0, 100.0), [400, 200], [0.5, 0.0, 1.0, 1.0], "stretch", (0.5, 0.5));
        assert_eq!((dest, uv), (r(0.0, 0.0, 100.0, 100.0), r(0.5, 0.0, 1.0, 1.0)));
        // Cropped to its right half (200 x 200 pixels): it fills the square box exactly.
        let (_, uv) = place(r(0.0, 0.0, 100.0, 100.0), [400, 200], [0.5, 0.0, 1.0, 1.0], "fill", (0.0, 0.0));
        assert_eq!(uv, r(0.5, 0.0, 1.0, 1.0));
        assert!(is_picture("Photo.JPG") && !is_picture("beep.wav"));
    }
}
