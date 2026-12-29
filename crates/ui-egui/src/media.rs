//! File > Media: the sounds, pictures and archives a stack carries. Import copies a file into the
//! stack; ▶ plays a sound now; scripts play one with `play "name"` (its extension optional).

use serde_json::{Value, json};

use crate::app::EditorApp;

impl EditorApp {
    pub(crate) fn media_window(&mut self, ctx: &egui::Context) {
        if !self.media_open {
            return;
        }
        let mut open = true;
        let list = self.session.execute("media.list", &Value::Null).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
        let mut action: Option<(&str, Value)> = None;
        let mut import = false;
        let muted = self.palette.text_muted;
        egui::Window::new("Media").open(&mut open).collapsible(false).default_width(340.0).show(ctx, |ui| {
            if list.is_empty() {
                ui.label(egui::RichText::new("No media yet. Import a sound (WAV, MP3, Ogg Vorbis, FLAC), a picture or a ZIP.").color(muted));
            }
            egui::Grid::new("media-list").num_columns(4).striped(true).show(ui, |ui| {
                for entry in &list {
                    let name = entry["name"].as_str().unwrap_or_default().to_string();
                    let kind = entry["kind"].as_str().unwrap_or_default();
                    ui.label(&name);
                    ui.label(egui::RichText::new(format!("{kind}, {}", size(entry["bytes"].as_u64().unwrap_or(0)))).color(muted));
                    if kind == "sound" {
                        if ui.small_button("\u{25b6}").on_hover_text(format!("play \"{name}\"")).clicked() {
                            action = Some(("media.play", json!({"name": name})));
                        }
                    } else {
                        ui.label("");
                    }
                    if ui.small_button("Remove").clicked() {
                        action = Some(("media.remove", json!({"name": name})));
                    }
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Import…").clicked() {
                    import = true;
                }
                if ui.button("\u{25a0} Stop sounds").clicked() {
                    action = Some(("media.play", json!({"name": "stop"})));
                }
            });
            ui.label(egui::RichText::new("Scripts play a sound with  play \"name\"  and stop them with  play stop.").small().color(muted));
        });
        if let Some((id, params)) = action {
            self.run(id, params);
        }
        if import {
            let picked = crate::dialogs::pick_many("Import media");
            for path in picked.unwrap_or_default() {
                if let Some(r) = self.run("media.add", json!({"path": path.display().to_string()})) {
                    self.status = format!("Imported {}", r["name"].as_str().unwrap_or_default());
                }
            }
        }
        self.media_open = open;
    }
}

/// A file's size as people say it.
pub(crate) fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / f64::from(1u32 << 20)),
        b if b >= 1 << 10 => format!("{} KB", b >> 10),
        b => format!("{b} bytes"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sizes_read_naturally() {
        assert_eq!(super::size(900), "900 bytes");
        assert_eq!(super::size(4096), "4 KB");
        assert_eq!(super::size(3 << 20), "3.0 MB");
    }
}
