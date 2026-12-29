//! File > Keep this version, and File > Versions: the versions of a stack with names
//! (`hs_engine::cmd::versions`), each with its cards to look at and what is different now, and a
//! way back to it.
//!
//! The list is read when the window opens and when its folder changes or becomes another one (Save
//! as, a version kept from the Message Box), not in every frame; a version's file is read when it is
//! picked.

use std::path::PathBuf;
use std::time::SystemTime;

use egui::{RichText, Ui, Vec2};
use hs_doc::CardId;
use hs_engine::cmd::changes::{Change, changes};
use hs_engine::cmd::versions::{Version, folder, list};
use hs_format::StackFile;
use hs_render::DrawCmd;
use serde_json::json;

use crate::app::EditorApp;
use crate::images::Pictures;
use crate::paint::{self, View};

/// How wide a version's card is shown.
const PREVIEW: f32 = 400.0;

/// File > Versions, and the questions it asks.
#[derive(Default)]
pub(crate) struct Versions {
    pub(crate) open: bool,
    /// The versions of the open stack, the newest first.
    list: Vec<Version>,
    /// The list has to be read again.
    stale: bool,
    /// The folder it was read from, and when that had last changed.
    read_from: Option<(PathBuf, Option<SystemTime>)>,
    picked: Option<Picked>,
    /// File > Keep this version is asking for a name and a note.
    keeping: Option<(String, String)>,
    question: Option<Question>,
}

/// The version being looked at.
struct Picked {
    id: String,
    /// What it holds, or why it could not be read.
    file: Result<StackFile, String>,
    cards: Vec<(CardId, Vec<DrawCmd>)>,
    /// Which of its cards is shown.
    card: usize,
    pictures: Pictures,
    /// What is different now, with the session's revision it was worked out at.
    different: Option<(u64, Vec<Change>)>,
}

enum Question {
    GoBack { id: String, keep_data: bool },
    Delete { id: String },
}

/// What the person asked for while the window was drawn.
enum Act {
    Pick(String),
    Card(usize),
    Copy(String),
    Ask(Question),
    Keep,
}

impl Versions {
    /// Shows the window, its list fresh.
    pub(crate) fn show(&mut self) {
        (self.open, self.stale) = (true, true);
    }

    /// Another stack is open: what was picked and asked was the other's.
    pub(crate) fn another_stack(&mut self) {
        *self = Versions { open: self.open, stale: true, ..Versions::default() };
    }
}

impl Picked {
    fn read(v: &Version) -> Picked {
        let file = hs_format::load(&v.path).map_err(|e| e.to_string());
        let cards = file.as_ref().map(|f| crate::sorter::display_lists(&f.stack)).unwrap_or_default();
        Picked { id: v.id.clone(), file, cards, card: 0, pictures: Pictures::default(), different: None }
    }
}

/// A moment as the person's clock and calendar say it: `today 14:32`, `18 Dec 14:32`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn when(at: f64) -> String {
    use chrono::Datelike;
    let Some(then) = chrono::DateTime::from_timestamp(at as i64, 0).map(|t| t.with_timezone(&chrono::Local)) else { return String::new() };
    let now = chrono::Local::now();
    let days = now.date_naive().signed_duration_since(then.date_naive()).num_days();
    let shape = match days {
        0 => "today %H:%M",
        1 => "yesterday %H:%M",
        _ if then.year() == now.year() => "%-d %b %H:%M",
        _ => "%-d %b %Y %H:%M",
    };
    then.format(shape).to_string()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn when(_at: f64) -> String {
    String::new()
}

/// Puts a file in the Recycle Bin.
#[cfg(not(target_arch = "wasm32"))]
fn recycle(path: &std::path::Path) -> Result<(), String> {
    trash::delete(path).map_err(|e| e.to_string())
}

#[cfg(target_arch = "wasm32")]
fn recycle(_path: &std::path::Path) -> Result<(), String> {
    Err("there are no files here".into())
}

fn cards(n: usize) -> String {
    if n == 1 { "1 card".into() } else { format!("{n} cards") }
}

/// The list: each version's name, when it was kept and how big it is.
fn rows(ui: &mut Ui, versions: &[Version], picked: Option<&str>, muted: egui::Color32, acts: &mut Vec<Act>) {
    egui::ScrollArea::vertical().id_salt("versions-list").max_height(430.0).show(ui, |ui| {
        ui.set_width(250.0);
        for v in versions {
            let words = RichText::new(&v.info.name).strong();
            let r = ui.selectable_label(picked == Some(v.id.as_str()), words).on_hover_text(&v.id);
            if r.clicked() {
                acts.push(Act::Pick(v.id.clone()));
            }
            let line = format!("{}  ·  {}  ·  {}", when(v.info.at), cards(v.info.cards), crate::media::size(v.bytes));
            ui.label(RichText::new(line).small().color(muted));
            if !v.info.note.is_empty() {
                ui.label(RichText::new(&v.info.note).small());
            }
            ui.add_space(6.0);
        }
    });
}

/// The picked version: one of its cards, what is different now, and what can be done with it.
fn look(ui: &mut Ui, picked: &mut Picked, info: &Version, muted: egui::Color32, acts: &mut Vec<Act>) {
    let file = match &picked.file {
        Ok(f) => f,
        Err(why) => {
            ui.label(format!("This version could not be read: {why}"));
            return;
        }
    };
    let size = file.stack.card_size;
    let zoom = (PREVIEW / size.width.max(1.0) as f32).min(300.0 / size.height.max(1.0) as f32);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(size.width as f32 * zoom, size.height as f32 * zoom), egui::Sense::hover());
    if let Some((_, cmds)) = picked.cards.get(picked.card) {
        let painter = ui.painter_at(rect);
        picked.pictures.sync(ui.ctx(), &file.media, "version");
        picked.pictures.during(ui.ctx(), || paint::paint(&painter, View { origin: rect.min, zoom }, cmds));
    }
    ui.painter().rect_stroke(rect, 2.0, egui::Stroke::new(1.0, muted), egui::StrokeKind::Outside);
    ui.horizontal(|ui| {
        let last = picked.cards.len().saturating_sub(1);
        if ui.add_enabled(picked.card > 0, egui::Button::new("\u{25c0}").small()).clicked() {
            acts.push(Act::Card(picked.card - 1));
        }
        if ui.add_enabled(picked.card < last, egui::Button::new("\u{25b6}").small()).clicked() {
            acts.push(Act::Card(picked.card + 1));
        }
        let name = file.stack.cards.get(picked.card).map_or("", |c| c.name.as_str());
        ui.label(RichText::new(format!("{name}  ·  card {} of {}", picked.card + 1, picked.cards.len())).small().color(muted));
    });
    ui.horizontal(|ui| {
        if ui.button("Go back to this…").clicked() {
            acts.push(Act::Ask(Question::GoBack { id: info.id.clone(), keep_data: false }));
        }
        if ui.button("Open a copy").on_hover_text("As a stack of its own, with no file yet").clicked() {
            acts.push(Act::Copy(info.id.clone()));
        }
        if ui.button("Delete…").clicked() {
            acts.push(Act::Ask(Question::Delete { id: info.id.clone() }));
        }
    });
    ui.add_space(4.0);
    let Some((_, different)) = &picked.different else { return };
    if different.is_empty() {
        ui.label(RichText::new("The stack is the same now.").color(muted));
        return;
    }
    ui.label(RichText::new("Different now:").strong());
    egui::ScrollArea::vertical().id_salt("versions-different").max_height(150.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        for c in different {
            ui.label(RichText::new(&c.what).small());
            for d in &c.details {
                ui.label(RichText::new(format!("      {d}")).small().color(muted));
            }
        }
    });
}

impl EditorApp {
    /// File > Keep this version: asks for its name. A stack that has no file yet gets one first.
    pub(crate) fn ask_to_keep(&mut self) {
        if self.session.path.is_none() && !self.save_as() {
            return;
        }
        self.versions.keeping = Some((String::new(), String::new()));
    }

    fn folder_name(&self) -> String {
        let dir = self.session.path.as_deref().map(folder);
        dir.and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default()
    }

    /// The question for a version's name and note.
    pub(crate) fn keep_modal(&mut self, ctx: &egui::Context) {
        let Some((mut name, mut note)) = self.versions.keeping.take() else { return };
        let (muted, dir) = (self.palette.text_muted, self.folder_name());
        let mut decided = None;
        egui::Modal::new(egui::Id::unique("keep-version")).show(ctx, |ui| {
            ui.set_max_width(440.0);
            ui.heading("Keep this version");
            let r = ui.add(egui::TextEdit::singleline(&mut name).hint_text("its name, like Before the redesign").desired_width(f32::INFINITY));
            if ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                decided = Some(true);
            }
            let hint = "a note: what is in it, or what you are about to try";
            ui.add(egui::TextEdit::multiline(&mut note).hint_text(hint).desired_rows(3).desired_width(f32::INFINITY));
            let words = format!("The stack as it is now, saved or not, becomes a file of its own in \u{201c}{dir}\u{201d}, beside the stack. It does not change any more.");
            ui.label(RichText::new(words).small().color(muted));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Keep").clicked() {
                    decided = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    decided = Some(false);
                }
            });
        });
        match decided {
            None => self.versions.keeping = Some((name, note)),
            Some(false) => {}
            Some(true) => {
                self.commit_field();
                if let Some(r) = self.run("version.keep", json!({"name": name, "note": note})) {
                    self.status = format!("Kept as version {}: {}", r["number"], r["version"].as_str().unwrap_or_default());
                    self.versions.stale = true;
                }
            }
        }
    }

    /// Looks at the version `id`, or the one of that name.
    pub(crate) fn pick_version(&mut self, id: &str) {
        self.refresh_versions();
        let found = self.versions.list.iter().find(|v| v.id == id || v.info.name == id);
        if let Some(v) = found {
            self.versions.picked = Some(Picked::read(v));
        }
    }

    /// Reads the list again when it has to be, and what is different when the stack has changed.
    fn refresh_versions(&mut self) {
        let there = self.session.path.as_deref().map(|p| {
            let dir = folder(p);
            let changed = std::fs::metadata(&dir).and_then(|m| m.modified()).ok();
            (dir, changed)
        });
        if std::mem::take(&mut self.versions.stale) || self.versions.read_from != there {
            self.versions.read_from = there;
            self.versions.list = self.session.path.as_deref().map(list).unwrap_or_default();
            let ids = &self.versions.list;
            if self.versions.picked.as_ref().is_some_and(|p| !ids.iter().any(|v| v.id == p.id)) {
                self.versions.picked = None;
            }
        }
        let revision = self.session.revision();
        if let Some(p) = &mut self.versions.picked
            && p.different.as_ref().is_none_or(|(at, _)| *at != revision)
            && let Ok(file) = &p.file
        {
            self.session.sync_database();
            p.different = Some((revision, changes(file, &self.session.file)));
        }
    }

    /// File > Versions.
    pub(crate) fn versions_window(&mut self, ctx: &egui::Context) {
        if !self.versions.open {
            return;
        }
        self.refresh_versions();
        let (mut open, mut acts) = (true, Vec::new());
        let (muted, dir) = (self.palette.text_muted, self.folder_name());
        let saved = self.session.path.is_some();
        let mut state = std::mem::take(&mut self.versions);
        egui::Window::new("Versions").default_pos([240.0, 60.0]).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Keep this version…").clicked() {
                    acts.push(Act::Keep);
                }
                if !dir.is_empty() {
                    ui.label(RichText::new(format!("in the folder {dir}, beside the stack")).small().color(muted));
                }
            });
            ui.separator();
            if state.list.is_empty() {
                let words = if saved {
                    "None yet. Keep one before you try something, and you can come back to it."
                } else {
                    "Save this stack first: its versions are kept beside it."
                };
                ui.label(RichText::new(words).color(muted));
                return;
            }
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| rows(ui, &state.list, state.picked.as_ref().map(|p| p.id.as_str()), muted, &mut acts));
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_width(PREVIEW + 10.0);
                    let info = state.picked.as_ref().and_then(|p| state.list.iter().find(|v| v.id == p.id));
                    match (&mut state.picked, info) {
                        (Some(p), Some(v)) => look(ui, p, v, muted, &mut acts),
                        _ => {
                            ui.label(RichText::new("Pick a version to look at its cards and see what is different now.").color(muted));
                        }
                    }
                });
            });
        });
        state.open = open;
        self.versions = state;
        for act in acts {
            match act {
                Act::Pick(id) => self.pick_version(&id),
                Act::Card(n) => {
                    if let Some(p) = &mut self.versions.picked {
                        p.card = n;
                    }
                }
                Act::Copy(id) => {
                    if let Some(v) = self.versions.list.iter().find(|v| v.id == id) {
                        self.open_path(v.path.clone());
                    }
                }
                Act::Ask(q) => self.versions.question = Some(q),
                Act::Keep => self.ask_to_keep(),
            }
        }
    }

    /// The question before going back or deleting.
    pub(crate) fn versions_question(&mut self, ctx: &egui::Context) {
        let Some(mut q) = self.versions.question.take() else { return };
        let id = match &q {
            Question::GoBack { id, .. } | Question::Delete { id } => id.clone(),
        };
        let Some(v) = self.versions.list.iter().find(|v| v.id == id).cloned() else { return };
        let name = v.info.name.clone();
        // Only where it matters: the data has changed since.
        let held = self.versions.picked.as_ref().filter(|p| p.id == id).and_then(|p| p.file.as_ref().ok());
        let data = held.is_some_and(|f| f.database != self.session.file.database && self.session.file.database.is_some());
        let muted = self.palette.text_muted;
        let mut decided = None;
        egui::Modal::new(egui::Id::unique("version-question")).show(ctx, |ui| {
            ui.set_max_width(440.0);
            let yes = match &mut q {
                Question::GoBack { keep_data, .. } => {
                    ui.heading(format!("Go back to \u{201c}{name}\u{201d}?"));
                    ui.label("The stack as it is now is kept first, as a version of its own, so you can come back to it. Your file changes only when you save.");
                    if data {
                        ui.checkbox(keep_data, "Keep the data in its database as it is now");
                        ui.label(RichText::new("What people have entered since stays; only the cards and what they do go back.").small().color(muted));
                    }
                    "Go back"
                }
                Question::Delete { .. } => {
                    ui.heading(format!("Delete \u{201c}{name}\u{201d}?"));
                    ui.label("Its file goes to the Recycle Bin. The stack itself does not change.");
                    "Delete"
                }
            };
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(yes).clicked() {
                    decided = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    decided = Some(false);
                }
            });
        });
        match (decided, q) {
            (None, q) => self.versions.question = Some(q),
            (Some(false), _) => {}
            (Some(true), Question::GoBack { id, keep_data }) => self.go_back(&id, keep_data),
            (Some(true), Question::Delete { .. }) => {
                self.status = match recycle(&v.path) {
                    Ok(()) => format!("\u{201c}{name}\u{201d} is in the Recycle Bin"),
                    Err(e) => format!("\u{201c}{name}\u{201d} could not be deleted: {e}"),
                };
                self.versions.stale = true;
            }
        }
    }

    fn go_back(&mut self, id: &str, keep_data: bool) {
        self.commit_field();
        let Some(r) = self.run("version.restore", json!({"version": id, "keepData": keep_data})) else { return };
        self.after_replace();
        self.pick_version(id);
        let name = r["name"].as_str().unwrap_or_default();
        self.status = match r["kept"].as_str() {
            Some(kept) => format!("Back to \u{201c}{name}\u{201d}. The stack as it was is kept as {kept}. Save to make this your file."),
            None => format!("Back to \u{201c}{name}\u{201d}. Save to make this your file."),
        };
    }
}

#[cfg(test)]
mod tests {
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
    use serde_json::json;

    use super::Question;
    use crate::EditorApp;

    struct Place(std::path::PathBuf);

    impl Drop for Place {
        fn drop(&mut self) {
            for v in super::list(&self.0.join("weather.stack")) {
                let mut p = std::fs::metadata(&v.path).unwrap().permissions();
                #[allow(clippy::permissions_set_readonly_false)]
                p.set_readonly(false);
                let _ = std::fs::set_permissions(&v.path, p);
            }
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn app(name: &str) -> (egui::Context, EditorApp, Place) {
        let dir = std::env::temp_dir().join(format!("hs-versions-ui-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let place = Place(dir);
        let ctx = egui::Context::default();
        let mut s = hs_engine::Session::untitled();
        s.execute("widget.add", &json!({"kind": "text", "name": "Said", "props": {"text": "one"}})).unwrap();
        s.execute("file.save", &json!({"path": place.0.join("weather.stack")})).unwrap();
        let mut app = EditorApp::new(&ctx, s);
        app.ask_permissions = false;
        (ctx, app, place)
    }

    /// A frame of the window and its questions.
    fn frame(ctx: &egui::Context, app: &mut EditorApp, time: f64, events: Vec<Event>) -> egui::FullOutput {
        let screen_rect = Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 900.0)));
        let mut out = ctx.run_ui(RawInput { time: Some(time), events, screen_rect, ..RawInput::default() }, |ui| {
            let ctx = ui.ctx().clone();
            app.versions_window(&ctx);
            app.versions_question(&ctx);
            app.keep_modal(&ctx);
        });
        out.textures_delta.clear();
        out
    }

    /// Where the words `text` are on the screen.
    fn find(out: &egui::FullOutput, text: &str) -> Option<Pos2> {
        fn walk(shape: &egui::Shape, text: &str) -> Option<Pos2> {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == text => Some(t.visual_bounding_rect().center()),
                egui::Shape::Vec(list) => list.iter().find_map(|s| walk(s, text)),
                _ => None,
            }
        }
        out.shapes.iter().rev().find_map(|s| walk(&s.shape, text))
    }

    /// Every text on the screen, for a test that does not find what it looks for.
    fn texts(out: &egui::FullOutput) -> Vec<String> {
        fn walk(shape: &egui::Shape, all: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => all.push(t.galley.text().to_string()),
                egui::Shape::Vec(list) => list.iter().for_each(|s| walk(s, all)),
                _ => {}
            }
        }
        let mut all = Vec::new();
        out.shapes.iter().for_each(|s| walk(&s.shape, &mut all));
        all
    }

    fn click(ctx: &egui::Context, app: &mut EditorApp, time: f64, text: &str) {
        let out = frame(ctx, app, time, vec![]);
        let out = if find(&out, text).is_some() { out } else { frame(ctx, app, time + 0.1, vec![]) };
        let pos = find(&out, text).unwrap_or_else(|| panic!("{text} is not on the screen"));
        let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        frame(ctx, app, time + 0.2, vec![Event::PointerMoved(pos)]);
        frame(ctx, app, time + 0.3, vec![button(true)]);
        frame(ctx, app, time + 0.4, vec![button(false)]);
    }

    fn said(app: &EditorApp) -> String {
        app.session.stack().cards[0].widgets[0].prop("text").as_text()
    }

    #[test]
    fn a_version_is_kept_looked_at_and_gone_back_to_by_hand() {
        let (ctx, mut app, _place) = app("hand");
        app.versions.show();
        click(&ctx, &mut app, 0.0, "Keep this version…");
        assert!(app.versions.keeping.is_some());
        app.versions.keeping = Some(("First".into(), "as it was".into()));
        click(&ctx, &mut app, 1.0, "Keep");
        assert!(app.status.contains("001 First.stack"), "{}", app.status);
        let id = app.session.stack().cards[0].widgets[0].id.0;
        app.session.execute("widget.set", &json!({"id": id, "props": {"text": "two"}})).unwrap();
        click(&ctx, &mut app, 2.0, "First");
        // The window grows to what is new in it on the frame after.
        frame(&ctx, &mut app, 3.0, vec![]);
        let out = frame(&ctx, &mut app, 3.1, vec![]);
        assert!(find(&out, "      Said: text").is_some(), "what is different now: {:?}", texts(&out));
        click(&ctx, &mut app, 4.0, "Go back to this…");
        assert!(matches!(app.versions.question, Some(Question::GoBack { .. })));
        assert_eq!(said(&app), "two", "not before it is asked");
        click(&ctx, &mut app, 5.0, "Go back");
        assert_eq!((said(&app).as_str(), app.versions.list.len()), ("one", 2));
        assert!(app.status.starts_with("Back to \u{201c}First\u{201d}"), "{}", app.status);
        // The window grows to what is new in it on the frame after.
        frame(&ctx, &mut app, 6.0, vec![]);
        let out = frame(&ctx, &mut app, 6.1, vec![]);
        assert!(find(&out, "The stack is the same now.").is_some());
        assert!(find(&out, "Before going back to version 1").is_some());
    }

    #[test]
    fn the_list_follows_its_folder() {
        let (ctx, mut app, place) = app("folder");
        app.versions.show();
        let names = |app: &EditorApp| app.versions.list.iter().map(|v| v.info.name.clone()).collect::<Vec<_>>();
        frame(&ctx, &mut app, 0.0, vec![]);
        assert_eq!(names(&app), [""; 0]);
        // Kept by a command, not in the window.
        app.session.execute("version.keep", &json!({"name": "First"})).unwrap();
        frame(&ctx, &mut app, 1.0, vec![]);
        assert_eq!(names(&app), ["First"]);
        app.pick_version("First");
        // Saved under another name, the stack has none of the old one's.
        app.session.execute("file.save", &json!({"path": place.0.join("other.stack")})).unwrap();
        frame(&ctx, &mut app, 2.0, vec![]);
        assert_eq!(names(&app), [""; 0]);
        assert!(app.versions.picked.is_none());
    }

    #[test]
    fn the_data_is_asked_about_only_when_it_has_changed() {
        let (ctx, mut app, _place) = app("data");
        app.session.file.database = Some(b"old".to_vec());
        app.session.execute("version.keep", &json!({"name": "First"})).unwrap();
        app.versions.show();
        app.pick_version("First");
        let ask = |app: &mut EditorApp, time: f64| {
            let id = app.versions.list[0].id.clone();
            app.versions.question = Some(Question::GoBack { id, keep_data: false });
            frame(&ctx, app, time, vec![]);
            let out = frame(&ctx, app, time + 0.1, vec![]);
            app.versions.question = None;
            find(&out, "Keep the data in its database as it is now").is_some()
        };
        assert!(!ask(&mut app, 0.0));
        app.session.file.database = Some(b"new".to_vec());
        assert!(ask(&mut app, 1.0));
    }

    /// Puts a file of its own in this account's Recycle Bin and takes it out again for good, so it
    /// runs only when asked: `cargo test -p hs-ui-egui -- --ignored recycle`.
    #[test]
    #[ignore = "uses this account's real Recycle Bin"]
    fn a_deleted_version_goes_to_the_recycle_bin() {
        let (_ctx, mut app, _place) = app("recycle");
        app.session.execute("version.keep", &json!({"name": "HyperSpace's own test"})).unwrap();
        app.versions.show();
        app.refresh_versions();
        let v = app.versions.list[0].clone();
        super::recycle(&v.path).unwrap();
        assert!(!v.path.exists());
        let mine: Vec<_> = trash::os_limited::list().unwrap().into_iter().filter(|i| i.name.to_string_lossy() == v.id).collect();
        assert_eq!(mine.len(), 1, "it is there");
        trash::os_limited::purge_all(mine).unwrap();
    }

    #[test]
    fn moments_are_said_as_people_say_them() {
        let now = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).unwrap().as_secs_f64();
        assert!(super::when(now).starts_with("today "));
        assert!(super::when(now - 86_400.0).starts_with("yesterday "));
        assert!(super::when(1_000_000_000.0).contains(" 2001 "), "{}", super::when(1_000_000_000.0));
    }
}
