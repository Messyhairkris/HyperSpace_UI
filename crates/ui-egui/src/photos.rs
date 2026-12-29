//! Photos: screenshots of the real editor, taken from a plan, so work can be checked by eye
//! (`hyperspace --photos plan.json`). Each shot may open a stack, runs engine commands, selects
//! objects by name, sets the view, waits a few frames for layout and textures to settle, and
//! saves the window as a PNG. A `photos.txt` beside the pictures lists what each shot did and
//! any command that failed. The window closes after the last shot and saves nothing.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use web_time::Instant;

use hs_doc::{Owner, Widget, WidgetId};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::app::EditorApp;
use crate::band::Band;
use crate::viewport::ViewRequest;

/// How long one picture may take before it is given up.
const PATIENCE: Duration = Duration::from_secs(15);

/// A plan of shots, read from JSON.
#[derive(Deserialize)]
pub struct Plan {
    /// The window's inner size in points (default 1440 × 900).
    #[serde(default)]
    pub size: Option<[f32; 2]>,
    /// Where the pictures go: relative to the plan's folder (default: that folder).
    #[serde(default)]
    pub out: Option<PathBuf>,
    pub shots: Vec<Shot>,
}

/// One picture and how to get there.
#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Shot {
    /// The PNG's file name.
    pub file: String,
    /// Start with a new, empty stack: `empty`, or `screens` with the choice of a screen open.
    #[serde(default)]
    pub start: Option<String>,
    /// A stack to open first, relative to the plan's folder.
    #[serde(default)]
    pub open: Option<PathBuf>,
    /// Engine commands to run, in order: `["card.go", {"to": "next"}]`.
    #[serde(default)]
    pub run: Vec<(String, Value)>,
    /// Objects to select by name, on the current card and its background.
    #[serde(default)]
    pub select: Vec<String>,
    /// Values to give objects, by name, as a person would in Browse mode (`browse.set`).
    #[serde(default)]
    pub set: Vec<(String, Value)>,
    /// An object to click, by name, after the commands (sends it mouseUp, as Browse mode does).
    #[serde(default)]
    pub click: Option<String>,
    /// An object for the pointer to rest on, by name, in Browse mode (it shows its Hover variant).
    #[serde(default)]
    pub hover: Option<String>,
    /// An object held pressed, by name, in Browse mode (it shows its Pressed variant).
    #[serde(default)]
    pub press: Option<String>,
    /// An object to right-click, by name, so its menu shows (give it about 20 `frames`).
    #[serde(default)]
    pub right_click: Option<String>,
    /// An object whose words are being typed on the card, by name (crate::words).
    #[serde(default)]
    pub words: Option<String>,
    /// Windows to show: `sources` (File > Data sources), `media`, `versions`, `libraries`.
    #[serde(default)]
    pub windows: Vec<String>,
    /// The version to look at in the versions window, by name.
    #[serde(default)]
    pub version: Option<String>,
    /// A stack to look at in the libraries window, relative to the plan's folder.
    #[serde(default)]
    pub library: Option<PathBuf>,
    /// The part of the library to look at, by name.
    #[serde(default)]
    pub part: Option<String>,
    /// What the stack is allowed, as the person would grant it: `network`, `files`. The stack's
    /// own database and sound are always allowed.
    #[serde(default)]
    pub allow: Vec<String>,
    /// Secrets to give, as a person would: server, name, value. Made-up ones: they are in the plan.
    /// A photo session holds them in memory and never touches the computer's own store.
    #[serde(default)]
    pub secrets: Vec<(String, String, String)>,
    /// Data sources whose question for a key is answered "Not now" (after a shot that shows it).
    #[serde(default)]
    pub not_now: Vec<String>,
    /// The layer to show: `plan`, `design` (else) or `logic`.
    #[serde(default)]
    pub band: Option<String>,
    /// Sections of the logic layer to open: `card`, `background`, `stack`.
    #[serde(default)]
    pub logic: Vec<String>,
    /// *Do something* open for the first rule of the object selected, or of the card, with this typed.
    #[serde(default)]
    pub find: Option<String>,
    /// Show that rule as it is written.
    #[serde(default)]
    pub written: bool,
    /// The map of all cards, in the plan; and the thing on the sheet to work on, by its number.
    #[serde(default)]
    pub map: bool,
    #[serde(default)]
    pub item: Option<u32>,
    /// The request to an agent whose window is open, by its number.
    #[serde(default)]
    pub ask: Option<u32>,
    /// `card`, `all`, `selection` or `actual`.
    #[serde(default)]
    pub view: Option<String>,
    /// Sections of the panel to open (true) or fold, by the name they are remembered by, from this
    /// shot on: `{"place": true}`.
    #[serde(default)]
    pub sections: std::collections::BTreeMap<String, bool>,
    /// How far down to scroll the inspector, in points (its Logic is far down).
    #[serde(default)]
    pub scroll: Option<f32>,
    /// Show the stack as the player does.
    #[serde(default)]
    pub player: bool,
    /// Frames to wait before the picture (default 8).
    #[serde(default)]
    pub frames: Option<u32>,
}

impl Plan {
    /// Reads a plan file; the pictures' folder is resolved against the plan's own.
    pub fn load(path: &Path) -> Result<(Plan, PathBuf), String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let plan: Plan = serde_json::from_str(&text).map_err(|e| format!("{} is not a photo plan: {e}", path.display()))?;
        let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
        Ok((plan, base))
    }

    pub fn window_size(&self) -> [f32; 2] {
        self.size.unwrap_or([1440.0, 900.0])
    }
}

/// A right-click on its way: on an object, then at a point of the window, moved to, pressed and
/// let go in three frames as a hand would.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Poke {
    Object(WidgetId),
    At(egui::Pos2, u8),
}

impl Poke {
    /// This frame's events, and what is left to do.
    pub(crate) fn events(self) -> (Vec<egui::Event>, Option<Poke>) {
        let Poke::At(pos, step) = self else { return (Vec::new(), Some(self)) };
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
        match step {
            0 => (vec![egui::Event::PointerMoved(pos)], Some(Poke::At(pos, 1))),
            1 => (vec![egui::Event::PointerMoved(pos), button(true)], Some(Poke::At(pos, 2))),
            _ => (vec![button(false)], None),
        }
    }
}

enum Phase {
    /// Set up the next shot.
    Setup,
    /// Frames left before the picture.
    Settle(u32),
    /// Waiting for the picture to be written.
    Saving { result: Arc<Mutex<Option<Result<(), String>>>>, since: Instant },
    /// Every shot is done: close.
    Finished,
}

/// The photo session: the plan and where it has got to.
pub struct Photos {
    plan: Plan,
    base: PathBuf,
    out: PathBuf,
    next: usize,
    phase: Phase,
    log: Vec<String>,
}

impl Photos {
    pub fn new(plan: Plan, base: PathBuf) -> Photos {
        let out = plan.out.as_ref().map_or_else(|| base.clone(), |o| base.join(o));
        // Without its folder nothing is saved, the report that would say so included.
        let _ = std::fs::create_dir_all(&out);
        Photos { plan, base, out, next: 0, phase: Phase::Setup, log: Vec::new() }
    }
}

/// Names of a widget and its descendants that match, with their ids.
fn named(widgets: &[Widget], names: &[String], found: &mut Vec<WidgetId>) {
    for w in widgets {
        w.walk(&mut |w| {
            if names.iter().any(|n| n == &w.name) {
                found.push(w.id);
            }
        });
    }
}

/// The window's pixels as a PNG.
fn save_png(path: &Path, image: &egui::ColorImage) -> Result<(), String> {
    let [w, h] = image.size;
    let mut bytes = Vec::with_capacity(w * h * 4);
    for p in &image.pixels {
        bytes.extend_from_slice(&p.to_srgba_unmultiplied());
    }
    let (w, h) = (u32::try_from(w).map_err(|e| e.to_string())?, u32::try_from(h).map_err(|e| e.to_string())?);
    let file = std::fs::File::create(path).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    craft_png::write_8bit(std::io::BufWriter::new(file), w, h, craft_png::Layout::Rgba, &bytes).map_err(|e| e.to_string())
}

impl EditorApp {
    /// One frame of the photo session, before anything is drawn.
    pub(crate) fn photos_frame(&mut self, ctx: &egui::Context) {
        let Some(mut photos) = self.photos.take() else { return };
        ctx.request_repaint();
        photos.phase = match std::mem::replace(&mut photos.phase, Phase::Finished) {
            Phase::Setup => match photos.plan.shots.get(photos.next).cloned() {
                Some(shot) => {
                    // A menu left from the picture before would take this one's right-click.
                    egui::Popup::close_all(ctx);
                    self.set_up_shot(ctx, &mut photos, &shot);
                    Phase::Settle(shot.frames.unwrap_or(8))
                }
                None => {
                    let report = photos.out.join("photos.txt");
                    let _ = std::fs::write(&report, photos.log.join("\n") + "\n");
                    Phase::Finished
                }
            },
            // A picture waits for data sources still being fetched (a request ends within 30 s).
            Phase::Settle(n) if self.feeds.busy() => Phase::Settle(n),
            Phase::Settle(0) => {
                let file = photos.plan.shots.get(photos.next).map(|s| s.file.clone()).unwrap_or_default();
                let path = photos.out.join(file);
                let result = Arc::new(Mutex::new(None));
                let slot = Arc::clone(&result);
                ctx.request_screenshot(move |image| {
                    let r = save_png(&path, &image);
                    if let Ok(mut s) = slot.lock() {
                        *s = Some(r);
                    }
                });
                Phase::Saving { result, since: Instant::now() }
            }
            Phase::Settle(n) => Phase::Settle(n - 1),
            Phase::Saving { result, since } => {
                let done = result.lock().ok().and_then(|mut r| r.take());
                let file = photos.plan.shots.get(photos.next).map(|s| s.file.clone()).unwrap_or_default();
                match done {
                    Some(r) => {
                        photos.log.push(match r {
                            Ok(()) => format!("{file}: saved"),
                            Err(e) => format!("{file}: NOT SAVED: {e}"),
                        });
                        photos.next += 1;
                        Phase::Setup
                    }
                    None if since.elapsed() > PATIENCE => {
                        photos.log.push(format!("{file}: NOT SAVED: no picture after {} s", PATIENCE.as_secs()));
                        photos.next += 1;
                        Phase::Setup
                    }
                    None => Phase::Saving { result, since },
                }
            }
            Phase::Finished => {
                // Nothing of a photo session is kept: close without asking or saving.
                self.session.dirty = false;
                self.allow_close = true;
                self.player = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                Phase::Finished
            }
        };
        self.photos = Some(photos);
    }

    /// Objects with these names on the current card and its background.
    fn find_named(&self, names: &[String]) -> Vec<WidgetId> {
        let st = self.session.stack();
        let mut found = Vec::new();
        if let Some(card) = st.card(self.session.current) {
            if let Some(ws) = st.widgets(Owner::Background(card.background)) {
                named(ws, names, &mut found);
            }
            named(&card.widgets, names, &mut found);
        }
        found
    }

    /// Goes to the shot's layer, with the sections of its logic open.
    fn show_layer(&mut self, shot: &Shot) {
        self.enter(match shot.band.as_deref() {
            Some("plan") => Band::Plan,
            Some("logic") => Band::Logic,
            _ => Band::Design,
        });
        for section in &shot.logic {
            self.show_logic_of(&json!(section));
        }
        let target = self.session.selection.first().map_or(json!("card"), |id| json!(id.0));
        self.logic.finder = shot.find.as_ref().map(|typed| {
            let slot = crate::finder::Slot { target: target.to_string(), rule: 0, instead_of: None };
            crate::finder::Finder::new(&self.session, slot, target.is_number(), typed)
        });
        if shot.map != self.sheet.map {
            self.show_map(shot.map);
        }
        self.pick_item(shot.item);
        self.logic.written.clear();
        if shot.written {
            self.logic.written.insert((target.to_string(), 0));
        }
    }

    fn set_up_shot(&mut self, ctx: &egui::Context, photos: &mut Photos, shot: &Shot) {
        let mut notes = Vec::new();
        self.start.picker = None;
        if let Some(how) = &shot.start {
            self.start.on = true;
            self.session.replace_file(hs_engine::Session::untitled().file, None);
            self.after_replace();
            if how == "screens" {
                self.pick_screen(None);
            }
        }
        if let Some(open) = &shot.open {
            let path = photos.base.join(open);
            match hs_format::load(&path) {
                Ok(file) => {
                    self.session.replace_file(file, Some(path));
                    self.after_replace();
                    self.status.clear();
                }
                Err(e) => notes.push(format!("cannot open {}: {e}", path.display())),
            }
        }
        self.ask_permissions = false;
        self.check_recovery = false;
        if !shot.allow.is_empty() {
            let has = |c: &str| shot.allow.iter().any(|a| a == c);
            self.session.set_permissions(hs_runtime::Permissions { files: has("files"), network: has("network"), ..hs_runtime::Permissions::SAFE });
        }
        self.feeds.open = shot.windows.iter().any(|w| w == "sources");
        self.media_open = shot.windows.iter().any(|w| w == "media");
        for (cmd, params) in &shot.run {
            if cmd == "logic.try" {
                // As its button does, with what the status bar then says.
                self.try_it(ctx, params.clone());
                continue;
            }
            if let Err(e) = self.session.execute(cmd, params) {
                notes.push(format!("{cmd} failed: {e}"));
            }
        }
        self.feeds.question = None;
        self.feeds.declined.extend(shot.not_now.iter().cloned());
        for (server, name, value) in &shot.secrets {
            if let Err(e) = self.session.keep_secret(server, name, value) {
                notes.push(format!("the secret {name} failed: {e}"));
            }
        }
        for (name, value) in &shot.set {
            match self.find_named(std::slice::from_ref(name)).first() {
                Some(id) => {
                    if let Err(e) = self.session.execute("browse.set", &json!({"id": id.0, "value": value})) {
                        notes.push(format!("setting {name} failed: {e}"));
                    }
                }
                None => notes.push(format!("nothing called {name} to set")),
            }
        }
        if let Some(name) = &shot.click {
            match self.find_named(std::slice::from_ref(name)).first() {
                Some(id) => {
                    if let Err(e) = self.session.execute("message.send", &json!({"target": id.0, "message": "mouseUp"})) {
                        notes.push(format!("clicking {name} failed: {e}"));
                    }
                }
                None => notes.push(format!("nothing called {name} to click")),
            }
        }
        if shot.windows.iter().any(|w| w == "versions") {
            self.versions.show();
            if let Some(name) = &shot.version {
                self.pick_version(name);
            }
        } else {
            self.versions.open = false;
        }
        self.asking.open = shot.ask;
        self.libraries.open = false;
        if shot.windows.iter().any(|w| w == "libraries") {
            match &shot.library {
                Some(path) => self.look_at_library(photos.base.join(path)),
                None => self.show_libraries(None),
            }
            self.watch_libraries(ctx);
            if let Some(name) = &shot.part {
                self.look_at_part(name);
            }
        }
        self.typing = None;
        if let Some(id) = shot.words.as_ref().and_then(|name| self.find_named(std::slice::from_ref(name)).first().copied()) {
            self.type_words(id);
        }
        self.poke = shot.right_click.as_ref().and_then(|name| self.find_named(std::slice::from_ref(name)).first().copied()).map(Poke::Object);
        let posed = |name: &Option<String>, notes: &mut Vec<String>| {
            let name = name.as_ref()?;
            let found = self.find_named(std::slice::from_ref(name)).first().copied();
            if found.is_none() {
                notes.push(format!("nothing called {name} to point at"));
            }
            found
        };
        let (hover, press) = (posed(&shot.hover, &mut notes), posed(&shot.press, &mut notes));
        self.pose(hover, press);
        if !shot.select.is_empty() {
            let found = self.find_named(&shot.select);
            if found.len() < shot.select.len() {
                notes.push(format!("selected {} of {:?}", found.len(), shot.select));
            }
            let ids: Vec<u64> = found.iter().map(|w| w.0).collect();
            if let Err(e) = self.session.execute("widget.select", &json!({"ids": ids})) {
                notes.push(format!("widget.select failed: {e}"));
            }
        }
        self.player = shot.player;
        self.show_layer(shot);
        for (name, open) in &shot.sections {
            self.settings.set_open(name, *open);
        }
        self.inspector.scroll = shot.scroll;
        self.view_request = match shot.view.as_deref() {
            Some("all") => Some(ViewRequest::FitAll),
            Some("selection") => Some(ViewRequest::Selection),
            None if shot.map => Some(ViewRequest::FitAll),
            Some("actual") => Some(ViewRequest::Actual),
            Some("card") | None => Some(ViewRequest::FitCard),
            Some(other) => {
                notes.push(format!("unknown view `{other}`"));
                Some(ViewRequest::FitCard)
            }
        };
        for n in notes {
            photos.log.push(format!("{}: {n}", shot.file));
        }
    }
}
