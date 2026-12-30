//! File > Libraries: the stacks this one takes components and tokens from (`hs_engine::library`),
//! what has changed in each since, how a part looks here and there, and which to take. Also this
//! stack's own versions as a library.
//!
//! The libraries' files are read when a stack is opened, and again when one has changed: that is
//! looked for when the window comes back to the front, as after saving the library in another one,
//! and while the list is open. What is new is said in the status bar, and nowhere louder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use egui::{RichText, Ui, Vec2};
use hs_doc::library::Release;
use hs_doc::tokens::Resolved;
use hs_doc::{ComponentId, Stack, TokenId};
use hs_engine::Mode;
use hs_engine::cmd::library::{is_open, name_for, place};
use hs_engine::library::{Comparison, Kind, Own, Part, State, compare, mark};
use hs_format::StackFile;
use hs_geom::Size;
use hs_render::DrawCmd;
use serde_json::json;

use crate::app::EditorApp;
use crate::images::Pictures;
use crate::paint::{self, View};
use crate::versions::when;

/// How wide and high a part is shown.
const PORTRAIT: Vec2 = Vec2::new(205.0, 130.0);
/// The space round a component in its picture, in card units.
const MARGIN: f64 = 14.0;

/// A file's modified time and length.
type Stamp = Option<(Option<SystemTime>, u64)>;

fn stamp(path: &Path) -> Stamp {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok(), m.len()))
}

/// The stack at `path` without its data, which is nobody else's.
fn read_file(path: &Path) -> Result<StackFile, String> {
    let file = hs_format::load(path).map_err(|e| e.to_string())?;
    Ok(StackFile { database: None, ..file })
}

#[derive(Default)]
pub(crate) struct Libraries {
    pub(crate) open: bool,
    /// The libraries' files as last read, by the name each has here.
    read: BTreeMap<String, Read>,
    /// The files have to be looked at again.
    stale: bool,
    /// Whether the editor's window was in front in the last frame.
    in_front: bool,
    /// A stack picked to take from, which this one does not use yet.
    adding: Option<(String, PathBuf)>,
    /// The library being looked at.
    picked: Option<String>,
    look: Option<Look>,
    /// The note of the version being made of this stack.
    publishing: Option<String>,
    /// This stack's own fingerprint as a library, with the revision it was taken at.
    own: Option<(u64, String)>,
}

/// A library's file.
struct Read {
    path: Option<PathBuf>,
    stamp: Stamp,
    /// What it holds, or why it could not be read; `None` when it is not there.
    file: Option<Result<StackFile, String>>,
    mark: String,
}

impl Read {
    fn new(path: Option<PathBuf>) -> Read {
        let stamp = path.as_deref().and_then(stamp);
        let file = path.as_deref().filter(|_| stamp.is_some()).map(read_file);
        let mark = file.as_ref().and_then(|f| f.as_ref().ok()).map(mark).unwrap_or_default();
        Read { path, stamp, file, mark }
    }

    fn version(&self) -> Option<u32> {
        self.file.as_ref()?.as_ref().ok()?.stack.releases.last().map(|r| r.version)
    }
}

/// One library set beside the stack.
struct Look {
    name: String,
    /// The session's revision and the library's file it was worked out from.
    of: (u64, Stamp),
    comparison: Comparison,
    /// What the person has ticked or unticked, by part; the rest is as an update takes it.
    ticks: BTreeMap<String, bool>,
    part: Option<String>,
    pictures: Pictures,
    portraits: Option<(String, [Option<Portrait>; 2])>,
}

impl Look {
    fn is_ticked(&self, p: &Part) -> bool {
        p.can_take() && self.ticks.get(&p.part).copied().unwrap_or_else(|| p.is_update())
    }
}

/// How a part looks.
enum Portrait {
    Component(Size, Vec<DrawCmd>),
    Color(egui::Color32),
    Number(f64),
}

/// The part with the id `id` of `stack`, as a picture.
fn portrait(stack: &Stack, kind: Kind, id: u64) -> Option<Portrait> {
    if kind == Kind::Token {
        return Some(match stack.tokens.resolve(TokenId(id)).ok()? {
            Resolved::Color(c) => Portrait::Color(egui::Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)),
            Resolved::Number(n) => Portrait::Number(n),
        });
    }
    let (_, main) = stack.find_widget(stack.components.get(&ComponentId(id))?.main)?;
    let mut main = main.clone();
    main.visible = true;
    main.frame = main.frame + (hs_geom::Vec2::new(MARGIN, MARGIN) - main.frame.origin().to_vec2());
    let mut alone = Stack::new("");
    alone.card_size = Size::new(main.frame.x1 + MARGIN, main.frame.y1 + MARGIN);
    if let (Some(here), Some(b)) = (alone.backgrounds.first_mut(), stack.backgrounds.first()) {
        here.fill = b.fill;
    }
    alone.cards.first_mut()?.widgets.push(main);
    let size = alone.card_size;
    let (_, cmds) = crate::sorter::display_lists(&alone).pop()?;
    Some(Portrait::Component(size, cmds))
}

/// What the person asked for while the window was drawn.
enum Act {
    Add,
    Pick(String),
    Find,
    Look(String),
    Tick(String, bool),
    Take,
    Publish,
}

/// How a library's part stands, in words.
fn in_words(p: &Part) -> &'static str {
    match (p.state, p.own) {
        (State::New, _) => "new",
        (State::Changed, None) => "changed",
        (State::Changed, Some(Own::Changed)) => "changed there and here",
        (State::Changed, Some(Own::Before)) => "you had one of this name",
        (State::Changed, Some(Own::Unknown)) => "differs; perhaps you changed it",
        (State::Yours, _) => "changed only here",
        (State::Deleted, _) => "you deleted it here",
        (State::Gone, _) => "no longer in the library; it stays, as your own",
        (State::Same, _) => "the same",
    }
}

fn count(n: usize, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

/// `3 components and 1 token`, the one there are none of left out.
fn counted(components: usize, tokens: usize) -> String {
    let words: Vec<String> =
        [(components, "component"), (tokens, "token")].into_iter().filter(|(n, _)| *n > 0).map(|(n, one)| count(n, one)).collect();
    words.join(" and ")
}

fn notes(ui: &mut Ui, releases: &[Release], muted: egui::Color32) {
    for r in releases.iter().take(4) {
        let note = if r.note.is_empty() { "no note" } else { r.note.as_str() };
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("Version {}", r.version)).small().strong());
            ui.label(RichText::new(when(r.at)).small().color(muted));
            ui.label(RichText::new(note).small());
        });
    }
    if releases.len() > 4 {
        ui.label(RichText::new(format!("and {} earlier", releases.len() - 4)).small().color(muted));
    }
}

fn part_row(ui: &mut Ui, look: &Look, p: &Part, muted: egui::Color32, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        if p.can_take() {
            let mut on = look.is_ticked(p);
            if ui.checkbox(&mut on, "").on_hover_text("Take it").changed() {
                acts.push(Act::Tick(p.part.clone(), on));
            }
        } else {
            ui.add_space(22.0);
        }
        let name = if p.kind == Kind::Token { RichText::new(&p.name).monospace() } else { RichText::new(&p.name).strong() };
        if ui.selectable_label(look.part.as_deref() == Some(p.part.as_str()), name).clicked() {
            acts.push(Act::Look(p.part.clone()));
        }
        ui.label(RichText::new(in_words(p)).small().color(muted));
    });
}

/// The picked part, here and in the library.
fn sides(ui: &mut Ui, look: &mut Look, here: &Stack, muted: egui::Color32) {
    let Some(p) = look.part.as_ref().and_then(|w| look.comparison.parts.iter().find(|p| p.part == *w)) else {
        ui.label(RichText::new("Pick a part to see it here and in the library.").small().color(muted));
        return;
    };
    if look.portraits.as_ref().is_none_or(|(of, _)| *of != p.part) {
        let now = p.here.and_then(|id| portrait(here, p.kind, id));
        let then = p.after.and_then(|id| portrait(&look.comparison.after.stack, p.kind, id));
        look.portraits = Some((p.part.clone(), [now, then]));
    }
    let Some((_, portraits)) = &look.portraits else { return };
    look.pictures.sync(ui.ctx(), &look.comparison.after.media, "library");
    ui.horizontal_top(|ui| {
        for (i, (portrait, title)) in portraits.iter().zip(["Here now", "In the library"]).enumerate() {
            if portrait.is_none() && (i == 0 || p.state == State::Gone) {
                continue;
            }
            ui.vertical(|ui| {
                ui.label(RichText::new(title).small().color(muted));
                let (rect, _) = ui.allocate_exact_size(PORTRAIT, egui::Sense::hover());
                let painter = ui.painter_at(rect);
                match portrait {
                    Some(Portrait::Component(size, cmds)) => {
                        let zoom = (rect.width() / size.width as f32).min(rect.height() / size.height as f32).min(1.5);
                        let shown = egui::Rect::from_center_size(rect.center(), Vec2::new(size.width as f32 * zoom, size.height as f32 * zoom));
                        let view = View { origin: shown.min, zoom };
                        // The library's pictures may go by the names of this stack's.
                        if i == 1 {
                            look.pictures.during(ui.ctx(), || paint::paint(&painter, view, cmds));
                        } else {
                            paint::paint(&painter, view, cmds);
                        }
                    }
                    Some(Portrait::Color(c)) => {
                        painter.rect_filled(rect.shrink(12.0), 6.0, *c);
                    }
                    Some(Portrait::Number(n)) => {
                        let font = egui::FontId::proportional(26.0);
                        painter.text(rect.center(), egui::Align2::CENTER_CENTER, n.to_string(), font, ui.visuals().text_color());
                    }
                    None => {}
                }
                ui.painter().rect_stroke(rect, 2.0, egui::Stroke::new(1.0, muted.gamma_multiply(0.5)), egui::StrokeKind::Inside);
            });
        }
    });
    for d in &p.details {
        ui.label(RichText::new(d).small());
    }
}

/// What taking would do, after the number of parts.
fn button_words(look: &Look) -> (usize, String) {
    let ticked = || look.comparison.parts.iter().filter(|p| look.is_ticked(p));
    let of = |kind: Kind| ticked().filter(|p| p.kind == kind).count();
    let (components, tokens) = (of(Kind::Component), of(Kind::Token));
    let over = ticked().filter(|p| p.own.is_some()).count();
    let words = if over == 0 {
        String::new()
    } else {
        format!("{} will replace what you have here.", if over == 1 { "One".into() } else { over.to_string() })
    };
    let n = components + tokens;
    (n, if n == 0 { "Tick what to take.".into() } else { format!("{}. {words}", counted(components, tokens)) })
}

/// The library being looked at.
fn library(ui: &mut Ui, look: &mut Look, here: &Stack, muted: egui::Color32, acts: &mut Vec<Act>) {
    let c = &look.comparison;
    let words = match (c.had, c.now) {
        _ if c.parts.iter().all(|p| p.there.is_none()) => "There is nothing in it to take: no components and no tokens.".to_string(),
        (Some(had), Some(now)) if now > had => format!("You have version {had}; it is at version {now}."),
        (Some(had), _) if c.news => format!("You have version {had}; it has changed since, without a new version."),
        (Some(had), _) => format!("You have version {had}, the newest."),
        (None, Some(now)) if here.libraries.iter().any(|l| l.name == look.name) => format!("It now has versions; this is version {now}."),
        (None, Some(now)) => format!("It is at version {now}."),
        (None, None) => "It has no versions.".to_string(),
    };
    ui.label(words);
    if c.unnamed && c.now > c.had {
        ui.label(RichText::new("With changes made after that version.").small().color(muted));
    }
    notes(ui, &c.releases, muted);
    ui.add_space(4.0);
    let rank = |p: &&Part| match p.state {
        _ if p.is_update() => 0,
        State::Changed => 1,
        State::Yours | State::Deleted => 2,
        _ => 3,
    };
    let mut rows: Vec<&Part> = c.parts.iter().filter(|p| p.state != State::Same).collect();
    rows.sort_by_key(rank);
    let same = c.parts.len() - rows.len();
    egui::ScrollArea::vertical().id_salt("library-parts").max_height(170.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        for p in &rows {
            part_row(ui, look, p, muted, acts);
        }
    });
    if same > 0 {
        let words = if rows.is_empty() { format!("All {same} parts are the same here.") } else { format!("{same} more are the same here.") };
        ui.label(RichText::new(words).small().color(muted));
    }
    if rows.is_empty() {
        return;
    }
    ui.separator();
    let takes = rows.iter().any(|p| p.can_take());
    sides(ui, look, here, muted);
    if takes {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let (n, words) = button_words(look);
            if ui.add_enabled(n > 0, egui::Button::new("Take what is ticked")).on_hover_text("One undo takes it back").clicked() {
                acts.push(Act::Take);
            }
            ui.label(RichText::new(words).small().color(muted));
        });
    }
}

impl EditorApp {
    /// Shows the window, at the library `name` when one is given.
    pub(crate) fn show_libraries(&mut self, name: Option<String>) {
        (self.libraries.open, self.libraries.stale) = (true, true);
        if name.is_some() {
            self.libraries.picked = name;
        }
    }

    /// Each frame: reads the libraries' files again when they have changed.
    pub(crate) fn watch_libraries(&mut self, ctx: &egui::Context) {
        let in_front = ctx.input(|i| i.focused);
        let back = in_front && !self.libraries.in_front;
        self.libraries.in_front = in_front;
        if std::mem::take(&mut self.libraries.stale) || back {
            self.read_libraries();
        }
    }

    fn read_libraries(&mut self) {
        let names: Vec<String> = self.session.stack().libraries.iter().map(|l| l.name.clone()).collect();
        let mut wanted: Vec<(String, Option<PathBuf>)> = names.into_iter().map(|n| (n.clone(), place(&self.session, &n))).collect();
        if let Some((name, path)) = &self.libraries.adding {
            if wanted.iter().any(|(n, _)| n == name) {
                self.libraries.adding = None;
            } else {
                wanted.push((name.clone(), Some(path.clone())));
            }
        }
        self.libraries.read.retain(|n, _| wanted.iter().any(|(w, _)| w == n));
        for (name, path) in wanted {
            let known = self.libraries.read.get(&name);
            if known.is_none_or(|r| r.path != path || r.stamp != path.as_deref().and_then(stamp)) {
                self.libraries.read.insert(name, Read::new(path));
            }
        }
    }

    /// The libraries that have changed since this stack took from them, and what to say of each.
    fn library_news(&self) -> Vec<(String, String)> {
        let used = self.session.stack().libraries.iter();
        used.filter_map(|l| {
            let r = self.libraries.read.get(&l.name).filter(|r| !r.mark.is_empty() && r.mark != l.mark)?;
            let words = match r.version() {
                Some(v) if Some(v) > l.version => format!("version {v} is there"),
                _ => "has changed".into(),
            };
            Some((l.name.clone(), words))
        })
        .collect()
    }

    /// The status bar's word about libraries that have changed.
    pub(crate) fn library_note(&mut self, ui: &mut Ui) {
        for (name, words) in self.library_news() {
            ui.separator();
            let said = RichText::new(format!("{name}: {words}")).small().color(crate::components_ui::COMPONENT);
            if ui.small_button(said).on_hover_text("A library this stack uses: see what is different").clicked() {
                self.show_libraries(Some(name));
            }
        }
    }

    /// Picks a stack to take from.
    fn add_library(&mut self) {
        if let Some(path) = crate::dialogs::pick("Take from a library", "HyperSpace stack", &[hs_format::EXTENSION, hs_format::TOOL_EXTENSION]) {
            self.look_at_library(path);
        }
    }

    /// Looks at the stack at `path` as a library, taking nothing yet.
    pub(crate) fn look_at_library(&mut self, path: PathBuf) {
        let path = std::path::absolute(&path).unwrap_or(path);
        if is_open(&self.session, &path) {
            self.status = "That is this stack itself".into();
            return;
        }
        let name = name_for(&self.session, &path);
        if !self.session.stack().libraries.iter().any(|l| l.name == name) {
            self.libraries.adding = Some((name.clone(), path));
        } else if place(&self.session, &name).is_none_or(|p| !p.is_file()) {
            // One this stack used before, somewhere else now.
            self.run("library.find", json!({"library": name, "path": path.display().to_string()}));
        }
        self.libraries.look = None;
        self.show_libraries(Some(name));
        self.read_libraries();
    }

    /// The library `name` is somewhere else now: asks where.
    fn find_library(&mut self, name: &str) {
        let Some(path) = crate::dialogs::pick(&format!("Where is {name}?"), "HyperSpace stack", &[hs_format::EXTENSION, hs_format::TOOL_EXTENSION])
        else {
            return;
        };
        self.run("library.find", json!({"library": name, "path": path.display().to_string()}));
        self.libraries.stale = true;
    }

    /// Works out what is different, when the stack or the library has changed since.
    fn refresh_look(&mut self) {
        let Some(name) = self.libraries.picked.clone() else {
            self.libraries.look = None;
            return;
        };
        let Some(Read { stamp, file: Some(Ok(lib)), .. }) = self.libraries.read.get(&name) else {
            self.libraries.look = None;
            return;
        };
        let of = (self.session.revision(), *stamp);
        let old = self.libraries.look.take().filter(|l| l.name == name);
        // A running stack changes all the time, its parts do not.
        let running = self.session.mode == Mode::Browse;
        if old.as_ref().is_some_and(|l| l.of == of || (running && l.of.1 == of.1)) {
            self.libraries.look = old;
            return;
        }
        let comparison = compare(&self.session.file, lib, &name);
        let (ticks, part, pictures) = old.map(|l| (l.ticks, l.part, l.pictures)).unwrap_or_default();
        let first = || comparison.parts.iter().find(|p| p.is_update()).map(|p| p.part.clone());
        let part = part.filter(|w| comparison.parts.iter().any(|p| p.part == *w && p.state != State::Same)).or_else(first);
        self.libraries.look = Some(Look { name, of, comparison, ticks, part, pictures, portraits: None });
    }

    /// Looks at the part called `name` of the picked library.
    pub(crate) fn look_at_part(&mut self, name: &str) {
        self.refresh_look();
        if let Some(l) = &mut self.libraries.look {
            l.part = l.comparison.parts.iter().find(|p| p.name == name).map(|p| p.part.clone());
        }
    }

    /// The left side: the libraries this stack uses, and this stack as one.
    fn library_list(&mut self, ui: &mut Ui, muted: egui::Color32, acts: &mut Vec<Act>) {
        ui.set_width(230.0);
        if ui.button("Take from another stack…").on_hover_text("Its components and design tokens; you see them first").clicked() {
            acts.push(Act::Add);
        }
        ui.add_space(6.0);
        let news: BTreeMap<String, String> = self.library_news().into_iter().collect();
        let used: Vec<(String, Option<u32>)> = self.session.stack().libraries.iter().map(|l| (l.name.clone(), l.version)).collect();
        if used.is_empty() && self.libraries.adding.is_none() {
            let words = "None yet. A library is any stack whose components and colours you want in this one as well. What you take follows it: change it there, and bring it up to date here.";
            ui.label(RichText::new(words).small().color(muted));
        }
        let adding = self.libraries.adding.iter().map(|(n, _)| (n.clone(), "nothing taken yet".to_string()));
        let rows = used.into_iter().map(|(name, had)| {
            let there = self.libraries.read.get(&name).and_then(|r| r.file.as_ref());
            let words = match (there, news.get(&name)) {
                (None, _) => "its file is not found".to_string(),
                (Some(Err(_)), _) => "its file cannot be read".to_string(),
                (_, Some(news)) => news.clone(),
                _ => had.map_or_else(|| "up to date".to_string(), |v| format!("version {v}, up to date")),
            };
            (name, words)
        });
        for (name, words) in adding.chain(rows) {
            if ui.selectable_label(self.libraries.picked.as_deref() == Some(name.as_str()), RichText::new(&name).strong()).clicked() {
                acts.push(Act::Pick(name));
            }
            ui.label(RichText::new(words).small().color(muted));
            ui.add_space(6.0);
        }
        ui.separator();
        self.own_library(ui, muted, acts);
    }

    /// This stack as a library for others.
    fn own_library(&mut self, ui: &mut Ui, muted: egui::Color32, acts: &mut Vec<Act>) {
        ui.label(RichText::new("This stack as a library").strong());
        let st = self.session.stack();
        // What it only took from other libraries makes it no library itself.
        let taken: Vec<u64> = st.libraries.iter().flat_map(|l| l.tokens.iter().map(|t| t.here)).collect();
        let components = st.components.values().filter(|c| c.library.is_none()).count();
        let tokens = st.tokens.tokens.keys().filter(|t| !taken.contains(&t.0)).count();
        if components + tokens == 0 && st.releases.is_empty() {
            let words = "It has nothing of its own for others yet: make a component or a design token.";
            ui.label(RichText::new(words).small().color(muted));
            return;
        }
        if components + tokens > 0 {
            ui.label(RichText::new(format!("{} of its own", counted(components, tokens))).small().color(muted));
        }
        let revision = self.session.revision();
        if self.libraries.own.as_ref().is_none_or(|(at, _)| *at != revision) && (self.session.mode == Mode::Edit || self.libraries.own.is_none()) {
            self.libraries.own = Some((revision, mark(&self.session.file)));
        }
        let releases = &self.session.stack().releases;
        let last = releases.last();
        let changed = last.is_none_or(|r| self.libraries.own.as_ref().is_some_and(|(_, m)| *m != r.mark));
        let words = match last {
            None => "No version yet. Others can take from it without one; a version lets you say what is new.".to_string(),
            Some(r) if changed => format!("Changed since version {}", r.version),
            Some(r) => format!("Version {}, {}", r.version, when(r.at)),
        };
        ui.label(RichText::new(words).small().color(muted));
        let next = last.map_or(1, |r| r.version + 1);
        if ui.add_enabled(changed, egui::Button::new(format!("Make version {next}…"))).clicked() {
            acts.push(Act::Publish);
        }
    }

    /// File > Libraries.
    pub(crate) fn libraries_window(&mut self, ctx: &egui::Context) {
        if !self.libraries.open {
            return;
        }
        if self.libraries.picked.is_none() {
            let first = self.library_news().into_iter().map(|(n, _)| n).next();
            self.libraries.picked = first.or_else(|| self.session.stack().libraries.first().map(|l| l.name.clone()));
        }
        self.refresh_look();
        let (mut open, mut acts) = (true, Vec::new());
        let muted = self.palette.text_muted;
        egui::Window::new("Libraries").default_pos([240.0, 60.0]).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| self.library_list(ui, muted, &mut acts));
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_width(PORTRAIT.x * 2.0 + 20.0);
                    let Some(name) = self.libraries.picked.clone() else {
                        ui.label(RichText::new("Pick a library to see what is in it.").color(muted));
                        return;
                    };
                    ui.heading(&name);
                    let read = self.libraries.read.get(&name);
                    let path = read.and_then(|r| r.path.as_ref()).map(|p| p.display().to_string());
                    if let Some(path) = &path {
                        ui.label(RichText::new(path).small().color(muted));
                    }
                    match (read.map(|r| &r.file), &mut self.libraries.look) {
                        (Some(Some(Ok(_))), Some(look)) => library(ui, look, self.session.stack(), muted, &mut acts),
                        (Some(Some(Err(why))), _) => {
                            ui.label(format!("It could not be read: {why}"));
                        }
                        _ => {
                            ui.label("Its file is not there. What you took from it stays and works as before.");
                            if ui.button("Say where it is…").clicked() {
                                acts.push(Act::Find);
                            }
                        }
                    }
                });
            });
        });
        self.libraries.open = open;
        for act in acts {
            self.library_act(act);
        }
    }

    fn library_act(&mut self, act: Act) {
        match act {
            Act::Add => self.add_library(),
            Act::Pick(name) => {
                self.libraries.picked = Some(name);
                self.libraries.stale = true;
            }
            Act::Find => {
                if let Some(name) = self.libraries.picked.clone() {
                    self.find_library(&name);
                }
            }
            Act::Look(part) => {
                if let Some(l) = &mut self.libraries.look {
                    l.part = Some(part);
                }
            }
            Act::Tick(part, on) => {
                if let Some(l) = &mut self.libraries.look {
                    l.ticks.insert(part, on);
                }
            }
            Act::Take => self.take_ticked(),
            Act::Publish => self.libraries.publishing = Some(String::new()),
        }
    }

    fn take_ticked(&mut self) {
        let Some(look) = &self.libraries.look else { return };
        let name = look.name.clone();
        let parts: Vec<String> = look.comparison.parts.iter().filter(|p| look.is_ticked(p)).map(|p| p.part.clone()).collect();
        let Some(path) = self.libraries.read.get(&name).and_then(|r| r.path.clone()) else { return };
        self.commit_field();
        let Some(r) = self.run("library.import", json!({"library": name, "path": path.display().to_string(), "parts": parts})) else { return };
        let n = |key: &str| r[key].as_u64().unwrap_or(0) as usize;
        let mut said = Vec::new();
        for (n, words) in [(n("added"), "new"), (n("updated"), "brought up to date")] {
            if n > 0 {
                said.push(format!("{} {words}", count(n, "component")));
            }
        }
        if n("tokens") > 0 {
            said.push(count(n("tokens"), "token"));
        }
        let own: Vec<&str> = r["ownMedia"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect();
        if !own.is_empty() {
            said.push(format!("your own {} kept", own.join(", ")));
        }
        self.status = format!("From {name}: {}", said.join(", "));
        if let Some(l) = &mut self.libraries.look {
            l.ticks.clear();
        }
        self.libraries.adding = None;
        self.libraries.stale = true;
    }

    /// The question for what is new in this stack's next version as a library.
    pub(crate) fn publish_modal(&mut self, ctx: &egui::Context) {
        let Some(mut note) = self.libraries.publishing.take() else { return };
        let next = self.session.stack().releases.last().map_or(1, |r| r.version + 1);
        let muted = self.palette.text_muted;
        let mut decided = None;
        egui::Modal::new(egui::Id::unique("library-version")).show(ctx, |ui| {
            ui.set_max_width(440.0);
            ui.heading(format!("Make version {next}"));
            let hint = "what is new in it, for the people whose stacks use it";
            let r = ui.add(egui::TextEdit::multiline(&mut note).hint_text(hint).desired_rows(3).desired_width(f32::INFINITY));
            if ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
            let words = "The stack is saved with it. Stacks that use it then show that there is something new; nothing changes in them until somebody takes it.";
            ui.label(RichText::new(words).small().color(muted));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Make it and save").clicked() {
                    decided = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    decided = Some(false);
                }
            });
        });
        match decided {
            None => self.libraries.publishing = Some(note),
            Some(false) => {}
            Some(true) => {
                self.commit_field();
                if self.run("library.publish", json!({"note": note})).is_some() {
                    let saved = self.save();
                    self.status = if saved {
                        format!("Version {next} of this library is made and saved")
                    } else {
                        format!("Version {next} is made; others see it once the stack is saved. {}", self.status)
                    };
                }
            }
        }
    }
}

impl Libraries {
    /// Another stack is open: what was read and picked was the other's.
    pub(crate) fn another_stack(&mut self) {
        *self = Libraries { open: self.open, in_front: self.in_front, stale: true, ..Libraries::default() };
    }
}

#[cfg(test)]
mod tests {
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
    use hs_doc::WidgetId;
    use hs_engine::Session;
    use serde_json::{Value, json};

    use crate::EditorApp;

    struct Place(std::path::PathBuf);

    impl Place {
        fn path(&self, name: &str) -> String {
            self.0.join(name).display().to_string()
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn run(s: &mut Session, cmd: &str, p: Value) -> Value {
        s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"))
    }

    /// A library with a Chip and a Dot and a token, saved as version 1; and a stack that is open in
    /// the editor and uses neither yet.
    fn set_up(name: &str) -> (egui::Context, EditorApp, Session, Place) {
        let dir = std::env::temp_dir().join(format!("hs-libraries-ui-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let place = Place(dir);
        let mut kit = Session::untitled();
        for name in ["Chip", "Dot"] {
            let id = run(&mut kit, "widget.add", json!({"kind": "rectangle", "name": name}))["id"].as_u64().unwrap();
            run(&mut kit, "component.create", json!({"id": id}));
        }
        run(&mut kit, "token.set", json!({"name": "radius/md", "value": 8}));
        run(&mut kit, "library.publish", json!({}));
        run(&mut kit, "file.save", json!({"path": place.path("kit.stack")}));
        let ctx = egui::Context::default();
        let mut s = Session::untitled();
        run(&mut s, "file.save", json!({"path": place.path("app.stack")}));
        let mut app = EditorApp::new(&ctx, s);
        app.ask_permissions = false;
        (ctx, app, kit, place)
    }

    fn frame(ctx: &egui::Context, app: &mut EditorApp, time: f64, focused: bool, events: Vec<Event>) -> egui::FullOutput {
        let screen_rect = Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 900.0)));
        let mut out = ctx.run_ui(RawInput { time: Some(time), events, focused, screen_rect, ..RawInput::default() }, |ui| {
            let ctx = ui.ctx().clone();
            app.watch_libraries(&ctx);
            app.library_note(ui);
            app.libraries_window(&ctx);
            app.publish_modal(&ctx);
        });
        out.textures_delta.clear();
        out
    }

    fn texts(out: &egui::FullOutput) -> Vec<(String, Pos2)> {
        fn walk(shape: &egui::Shape, all: &mut Vec<(String, Pos2)>) {
            match shape {
                egui::Shape::Text(t) => all.push((t.galley.text().to_string(), t.visual_bounding_rect().center())),
                egui::Shape::Vec(list) => list.iter().for_each(|s| walk(s, all)),
                _ => {}
            }
        }
        let mut all = Vec::new();
        out.shapes.iter().for_each(|s| walk(&s.shape, &mut all));
        all
    }

    /// What is on the screen once the window has grown to what is in it.
    fn shown(ctx: &egui::Context, app: &mut EditorApp, time: f64) -> Vec<(String, Pos2)> {
        (0..3).for_each(|i| drop(frame(ctx, app, time + f64::from(i) * 0.01, true, vec![])));
        texts(&frame(ctx, app, time + 0.05, true, vec![]))
    }

    fn click(ctx: &egui::Context, app: &mut EditorApp, time: f64, text: &str) {
        let all = shown(ctx, app, time);
        let pos = all.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text} is not on the screen: {all:?}")).1;
        let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        frame(ctx, app, time + 0.1, true, vec![Event::PointerMoved(pos)]);
        frame(ctx, app, time + 0.2, true, vec![button(true)]);
        frame(ctx, app, time + 0.3, true, vec![button(false)]);
    }

    fn says(all: &[(String, Pos2)], text: &str) -> bool {
        all.iter().any(|(t, _)| t.contains(text))
    }

    #[test]
    fn a_library_is_looked_at_taken_and_brought_up_to_date_by_hand() {
        let (ctx, mut app, mut kit, place) = set_up("hand");
        app.look_at_library(place.0.join("kit.stack"));
        let all = shown(&ctx, &mut app, 0.0);
        assert!(says(&all, "It is at version 1.") && says(&all, "2 components and 1 token"), "{all:?}");
        assert!(app.session.stack().components.is_empty(), "nothing is taken by looking");
        click(&ctx, &mut app, 1.0, "Take what is ticked");
        assert_eq!(app.session.stack().components.len(), 2);
        assert_eq!(app.status, "From kit: 2 components new, 1 token");
        let all = shown(&ctx, &mut app, 2.0);
        assert!(says(&all, "You have version 1, the newest.") && says(&all, "All 3 parts are the same here."), "{all:?}");
        assert!(says(&all, "nothing of its own"), "what it took is not its own: {all:?}");
        app.libraries.open = false;

        // The library gets a new version in another window; this one hears of it when it is back in
        // front, and not before.
        let dot = kit.stack().components.values().find(|c| c.name == "Dot").unwrap().main;
        run(&mut kit, "widget.set", json!({"id": dot.0, "style": {"opacity": 0.5}}));
        run(&mut kit, "library.publish", json!({"note": "A lighter dot"}));
        run(&mut kit, "file.save", json!({}));
        assert!(app.library_news().is_empty());
        frame(&ctx, &mut app, 3.0, false, vec![]);
        assert!(app.library_news().is_empty());
        click(&ctx, &mut app, 4.0, "kit: version 2 is there");
        let all = shown(&ctx, &mut app, 5.0);
        for words in ["You have version 1; it is at version 2.", "A lighter dot", "2 more are the same here.", "Here now", "In the library", "look"] {
            assert!(says(&all, words), "{words}: {all:?}");
        }
        // Unticked, it is not taken; ticked again, it is.
        app.library_act(super::Act::Tick("component:Dot".into(), false));
        assert!(says(&shown(&ctx, &mut app, 6.0), "Tick what to take."));
        app.library_act(super::Act::Tick("component:Dot".into(), true));
        click(&ctx, &mut app, 7.0, "Take what is ticked");
        assert_eq!(app.status, "From kit: 1 component brought up to date");
        let dot = app.session.stack().components.values().find(|c| c.name == "Dot").unwrap().main;
        assert_eq!(app.session.stack().find_widget(dot).unwrap().1.style.opacity, 0.5);
        shown(&ctx, &mut app, 8.0);
        assert!(app.library_news().is_empty());
    }

    #[test]
    fn what_is_yours_is_not_ticked_and_a_lost_file_is_said() {
        let (ctx, mut app, mut kit, place) = set_up("yours");
        app.look_at_library(place.0.join("kit.stack"));
        click(&ctx, &mut app, 0.0, "Take what is ticked");
        let chip = app.session.stack().components.values().find(|c| c.name == "Chip").unwrap().main;
        run(&mut app.session, "widget.set", json!({"id": chip.0, "style": {"opacity": 0.2}}));
        let there: WidgetId = kit.stack().components.values().find(|c| c.name == "Chip").unwrap().main;
        run(&mut kit, "widget.set", json!({"id": there.0, "style": {"opacity": 0.9}}));
        run(&mut kit, "file.save", json!({}));
        app.libraries.stale = true;
        let all = shown(&ctx, &mut app, 1.0);
        assert!(says(&all, "it has changed since, without a new version") && says(&all, "changed there and here"), "{all:?}");
        assert!(says(&all, "Tick what to take."));
        app.library_act(super::Act::Tick("component:Chip".into(), true));
        assert!(says(&shown(&ctx, &mut app, 2.0), "1 component. One will replace what you have here."));

        std::fs::remove_file(place.0.join("kit.stack")).unwrap();
        app.libraries.stale = true;
        let all = shown(&ctx, &mut app, 3.0);
        assert!(says(&all, "its file is not found") && says(&all, "What you took from it stays"), "{all:?}");
        assert!(app.library_news().is_empty(), "no news of a library that is not there");
    }

    #[test]
    fn a_version_of_this_stack_is_made_and_saved() {
        let (ctx, mut app, _kit, place) = set_up("own");
        app.show_libraries(None);
        assert!(says(&shown(&ctx, &mut app, 0.0), "It has nothing of its own for others yet"));
        run(&mut app.session, "token.set", json!({"name": "gap", "value": 4}));
        click(&ctx, &mut app, 1.0, "Make version 1…");
        app.libraries.publishing = Some("First".into());
        click(&ctx, &mut app, 2.0, "Make it and save");
        assert_eq!(app.status, "Version 1 of this library is made and saved");
        let saved = hs_format::load(&place.0.join("app.stack")).unwrap();
        assert_eq!((saved.stack.releases.len(), saved.stack.releases[0].note.as_str()), (1, "First"));
        let all = shown(&ctx, &mut app, 3.0);
        assert!(says(&all, "Version 1, today") && says(&all, "Make version 2…"), "{all:?}");
        let id = app.session.stack().tokens.by_name("gap").unwrap().0;
        run(&mut app.session, "token.set", json!({"id": id.0, "value": 6}));
        assert!(says(&shown(&ctx, &mut app, 4.0), "Changed since version 1"));
    }
}
