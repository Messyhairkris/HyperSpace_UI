//! The editor window: state, toolbar, shortcuts, files, status bar and the Message Box.
//! The canvas, the card sorter and the inspector are in their own modules.

use std::path::PathBuf;

use egui::{Color32, Key, Modifiers, RichText, Vec2};
use hs_doc::{CardId, SectionId, WidgetId, WidgetKind};
use hs_engine::{Mode, Session};
use hs_layout::{CardLayout, layout_card};
use hs_render::DrawCmd;
use serde_json::{Value, json};

use crate::band::Band;
use crate::inspector::Inspector;
use crate::message_box::run_message;
use crate::theme::{self, Palette};
use crate::tools::{Drawing, Tool};

/// Which layer Edit mode works on, as HyperCard's card and background editing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Layer {
    Card,
    Background,
}

/// A corner of the selected widget being dragged to resize it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DragKind {
    Move,
    Resize(Corner),
    /// One end of the selected line (`true`: its first end, as `hs_doc::line_ends` gives them).
    LineEnd(bool),
    /// The selected object's knob, turning it about its centre (crate::turn).
    Rotate,
    /// An area dragged out on empty space: what it touches gets selected (with the `ids` it
    /// started with, when Shift was held).
    Marquee,
}

/// An Edit-mode gesture in progress; committed as one command when the pointer is released.
pub(crate) struct Drag {
    pub kind: DragKind,
    pub ids: Vec<WidgetId>,
    /// Accumulated pointer movement in card coordinates.
    pub delta: Vec2,
    /// What snapping adds to `delta` this frame (zero while Alt is held).
    pub snap: Vec2,
    /// The smart guides to draw this frame.
    pub guides: Vec<hs_layout::snap::Guide>,
    /// When one widget is dragged over a different container than its own: that container
    /// (`Some(None)`: out onto the card). Dropping then moves it there.
    pub into: Option<Option<WidgetId>>,
    /// Shift is held (a dragged line end turns to 45 degrees, a turn goes in steps of 15).
    pub square: bool,
    /// Where the drag began on the card.
    pub start: hs_geom::Point,
}

impl Drag {
    pub(crate) fn new(kind: DragKind, ids: Vec<WidgetId>) -> Self {
        Self { kind, ids, delta: Vec2::ZERO, snap: Vec2::ZERO, guides: Vec::new(), into: None, square: false, start: hs_geom::Point::ZERO }
    }

    /// The movement to apply: the pointer's, snapped.
    pub(crate) fn total(&self) -> Vec2 {
        self.delta + self.snap
    }
}

/// What waits for the user to decide about unsaved changes.
#[derive(Clone, Debug)]
enum Pending {
    New,
    Open(PathBuf),
    /// One of the stacks that come with HyperSpace, as a copy.
    Example(PathBuf),
    Quit,
}

#[derive(Default)]
pub(crate) struct MessageBox {
    pub(crate) open: bool,
    input: String,
    pub(crate) log: Vec<String>,
}

/// The card sorter's own state.
#[derive(Default)]
pub(crate) struct Sorter {
    /// A section being renamed and its text.
    pub renaming: Option<(SectionId, String)>,
    /// What the bands of each card say, as of the pictures ([`Thumbs`]).
    pub marks: Vec<crate::sorter::Marks>,
}

/// Every card's display list, for the sorter's thumbnails, with the session revision it is for.
pub(crate) type Thumbs = (u64, Vec<(CardId, Vec<DrawCmd>)>);

/// The HyperSpace editor.
pub struct EditorApp {
    pub(crate) session: Session,
    pub(crate) palette: Palette,
    layout: Option<(u64, CardId, CardLayout)>,
    pub(crate) thumbs: Option<Thumbs>,
    pub(crate) zoom: f32,
    /// Where the card's top-left corner shows, from the canvas's corner (screen points).
    pub(crate) pan: egui::Vec2,
    /// A change of view to make on the next frame, when the canvas's size is known.
    pub(crate) view_request: Option<crate::viewport::ViewRequest>,
    pub(crate) layer: Layer,
    /// Plan, design or logic (crate::band), and the one to go to next, of a card.
    pub(crate) band: Band,
    pub(crate) going: Option<(Option<CardId>, Band)>,
    /// The logic layer's panel (crate::logic_panel).
    pub(crate) logic: crate::logic_panel::LogicPanel,
    /// The sheet of the plan, and the map (crate::sheet, crate::map_ui).
    pub(crate) sheet: crate::sheet::Sheet,
    /// What was asked of agents, and their answers (crate::asking).
    pub(crate) asking: crate::asking::Asking,
    /// The notes pinned to the card (crate::notes).
    pub(crate) notes: crate::notes::Notes,
    pub(crate) drag: Option<Drag>,
    /// The rail's tool (Select unless one is picked).
    pub(crate) tool: Tool,
    /// The shape the rail's shape button draws: the last one picked from its flyout.
    pub(crate) shape_tool: WidgetKind,
    /// A drag with a drawing tool, until it is released.
    pub(crate) drawing: Option<Drawing>,
    /// A path being drawn with the pen.
    pub(crate) pen: Option<crate::pen::Pen>,
    /// A path whose points are being edited.
    pub(crate) nodes: Option<crate::pen::Nodes>,
    pub(crate) inspector: Inspector,
    /// What is remembered on this computer (crate::settings).
    pub(crate) settings: crate::settings::Settings,
    /// The empty start and the choice of a screen (crate::start).
    pub(crate) start: crate::start::Start,
    /// What on the card will not work on the stack's screen (crate::screens).
    pub(crate) found: Option<crate::screens::Found>,
    /// What `stack.check` finds, and what came of trying everything (crate::check).
    pub(crate) checked: crate::check::Checked,
    /// Taking a table in, and making something of each of its rows.
    pub(crate) intake: crate::intake::Intake,
    pub(crate) each_row: crate::each_row::EachRow,
    pub(crate) sorter: Sorter,
    /// Layers: what is on the card (crate::outline).
    pub(crate) outline: crate::outline::Outline,
    pub(crate) windows: crate::windows_ui::Windows,
    /// What came of File > Make a program (crate::program).
    pub(crate) made: Option<crate::program::Made>,
    pub(crate) message_box: MessageBox,
    pub(crate) browse: crate::browse::Browse,
    pub(crate) status: String,
    title: String,
    confirm: Option<Pending>,
    pub(crate) allow_close: bool,
    /// Runs a stack as an app: Browse mode only, the card fitted to the window, no editing.
    pub(crate) player: bool,
    /// Ask the person about the stack's permission requests (once per opened stack).
    pub(crate) ask_permissions: bool,
    /// Browse mode begins once that is answered.
    pub(crate) then_browse: bool,
    /// When the window last showed a frame, and for how long it has shown none since: it is minimized.
    shown_at: web_time::Instant,
    away: f64,
    pub(crate) permission_asked: crate::permissions::Asked,
    /// Which kind of stack the window's icon shows.
    pub(crate) shown_as_tool: Option<bool>,
    pub(crate) connections: crate::connections::Connections,
    /// File > Media is open.
    pub(crate) media_open: bool,
    /// The fonts words are drawn in, and File > Fonts (crate::fonts).
    pub(crate) fonts: crate::fonts::Fonts,
    /// Live data sources: timers, requests in flight, File > Data sources (crate::sources).
    pub(crate) feeds: crate::sources::Feeds,
    /// What ran, lit up in the inspector (crate::tries).
    pub(crate) lights: crate::tries::Lights,
    /// Values kept in sight on the card (crate::watches).
    pub(crate) watches: crate::watches::Watches,
    /// File > Versions and what it asks (crate::versions).
    pub(crate) versions: crate::versions::Versions,
    /// File > Libraries, and the libraries' files as last read (crate::libraries).
    pub(crate) libraries: crate::libraries::Libraries,
    /// Words being typed on the card (crate::words).
    pub(crate) typing: Option<crate::words::Typing>,
    /// A text box had the keys at the end of the last frame: the Esc that leaves it is its own.
    in_box: bool,
    /// Where a player without files keeps the stack (crate::keep).
    pub(crate) keeper: Option<crate::keep::Keeper>,
    /// When unsaved changes were last copied (crate::autosave).
    pub(crate) autosaved: web_time::Instant,
    /// Look for a recovery copy of the stack just opened.
    pub(crate) check_recovery: bool,
    /// A recovery copy being offered.
    pub(crate) recovery: Option<PathBuf>,
    /// Saving was refused because the file changed on disk: ask what to do.
    overwrite: bool,
    /// A photo session in progress (crate::photos), and the right-click it is making.
    pub(crate) photos: Option<crate::photos::Photos>,
    pub(crate) poke: Option<crate::photos::Poke>,
    /// The stack's pictures as textures (crate::images).
    pub(crate) pictures: crate::images::Pictures,
}

impl EditorApp {
    pub fn new(ctx: &egui::Context, mut session: Session) -> EditorApp {
        session.seed_from_clock();
        // There is a window, and somebody before it to be asked.
        session.programs.somebody = true;
        session.painter = Some(crate::snapshot::picture);
        let palette = theme::palette(true);
        theme::apply(ctx, &palette, true);
        EditorApp {
            session,
            palette,
            layout: None,
            thumbs: None,
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            view_request: Some(crate::viewport::ViewRequest::FitCard),
            layer: Layer::Card,
            band: Band::Design,
            going: None,
            logic: crate::logic_panel::LogicPanel::default(),
            sheet: crate::sheet::Sheet::default(),
            asking: crate::asking::Asking::default(),
            notes: crate::notes::Notes::default(),
            drag: None,
            tool: Tool::Select,
            shape_tool: WidgetKind::Rectangle,
            drawing: None,
            pen: None,
            nodes: None,
            inspector: Inspector::default(),
            settings: crate::settings::Settings::default(),
            start: crate::start::Start::default(),
            found: None,
            checked: crate::check::Checked::default(),
            intake: crate::intake::Intake::default(),
            each_row: crate::each_row::EachRow::default(),
            sorter: Sorter::default(),
            outline: crate::outline::Outline::default(),
            windows: crate::windows_ui::Windows::default(),
            made: None,
            message_box: MessageBox::default(),
            browse: crate::browse::Browse::default(),
            status: String::new(),
            title: String::new(),
            confirm: None,
            allow_close: false,
            player: false,
            ask_permissions: true,
            then_browse: false,
            shown_at: web_time::Instant::now(),
            away: 0.0,
            permission_asked: crate::permissions::Asked::default(),
            shown_as_tool: None,
            connections: crate::connections::Connections::default(),
            media_open: false,
            fonts: crate::fonts::Fonts::default(),
            feeds: crate::sources::Feeds::default(),
            lights: crate::tries::Lights::default(),
            watches: crate::watches::Watches::default(),
            versions: crate::versions::Versions::default(),
            libraries: crate::libraries::Libraries::default(),
            typing: None,
            in_box: false,
            keeper: None,
            autosaved: web_time::Instant::now(),
            check_recovery: true,
            recovery: None,
            overwrite: false,
            photos: None,
            poke: None,
            pictures: crate::images::Pictures::default(),
        }
    }

    /// Runs an engine command, reporting failures in the status bar.
    pub(crate) fn run(&mut self, id: &str, params: Value) -> Option<Value> {
        let done = match self.adds_to(id, &params) {
            Some(window) => self.session.execute_into(id, &params, window),
            None => self.session.execute(id, &params),
        };
        match done {
            Ok(v) => {
                self.status.clear();
                Some(v)
            }
            Err(e) => {
                self.status = self.error_words(&e.to_string(), e.was_told());
                None
            }
        }
    }

    /// [`EditorApp::run`] for what a running stack is sent all the time (ticks, keys let go): one
    /// that works leaves the status bar alone, or an error would be gone before it could be read.
    pub(crate) fn run_quietly(&mut self, id: &str, params: Value) -> Option<Value> {
        let before = std::mem::take(&mut self.status);
        let result = self.run(id, params);
        if result.is_some() {
            self.status = before;
        }
        result
    }

    /// An error as this window says it. When the stack's own error rule has dealt with it (`told`),
    /// the player says nothing more; the editor still does, for the person who makes the stack.
    pub(crate) fn error_words(&self, why: &str, told: bool) -> String {
        match (told, self.player) {
            (true, true) => String::new(),
            (true, false) => format!("{why} (the stack's own error rule has dealt with it)"),
            (false, _) => why.to_string(),
        }
    }

    /// The current card's layout, recomputed when the session changes.
    pub(crate) fn layout(&mut self) -> Option<&CardLayout> {
        let key = (self.session.revision(), self.session.current);
        if self.layout.as_ref().is_none_or(|(rev, card, _)| (*rev, *card) != key) {
            self.layout = layout_card(self.session.stack(), key.1).map(|l| (key.0, key.1, l));
        }
        self.layout.as_ref().map(|(_, _, l)| l)
    }

    /// Lays the card out again on the next frame (after a change made outside the engine).
    pub(crate) fn invalidate_layout(&mut self) {
        self.layout = None;
        self.thumbs = None;
    }

    /// Align, as design tools key it: Alt and a letter.
    fn align_keys(&mut self, ctx: &egui::Context) {
        let aligned = ctx.input_mut(|i| {
            [(Key::A, "left"), (Key::H, "centerX"), (Key::D, "right"), (Key::W, "top"), (Key::V, "centerY"), (Key::S, "bottom")]
                .into_iter()
                .find(|(k, _)| i.consume_key(Modifiers::ALT, *k))
                .map(|(_, to)| to)
        });
        if let Some(to) = aligned
            && self.designing()
            && !self.session.selection.is_empty()
        {
            self.run("widget.align", json!({"to": to}));
        }
    }

    /// What the keys for a component, for taking apart and for grouping do.
    fn group_keys(&mut self, component: bool, ungroup: bool, group: bool) {
        let all = [(component, "component.create"), (ungroup, "widget.ungroup"), (group, "widget.group")];
        if let Some((_, cmd)) = all.into_iter().find(|(pressed, _)| *pressed)
            && self.designing()
            && !self.session.selection.is_empty()
        {
            self.run(cmd, json!({}));
        }
    }

    /// The editor's keys. `taken`: the running stack took one this frame, so the bare keys (the
    /// view's, and the arrows that turn cards) do nothing.
    fn shortcuts(&mut self, ctx: &egui::Context, taken: bool) {
        let cmd = Modifiers::COMMAND;
        let shift = Modifiers::COMMAND | Modifiers::SHIFT;
        // A text box undoes its own typing.
        let typing = ctx.egui_wants_keyboard_input();
        // Shifted chords first, so their unshifted forms cannot take them.
        let (redo, save_as, ungroup) =
            ctx.input_mut(|i| (!typing && i.consume_key(shift, Key::Z), i.consume_key(shift, Key::S), i.consume_key(shift, Key::G)));
        let component = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::ALT, Key::K));
        self.band_keys(ctx);
        if !typing {
            self.align_keys(ctx);
        }
        let group = ctx.input_mut(|i| i.consume_key(cmd, Key::G));
        self.group_keys(component, ungroup, group);
        let (undo, redo_y, toggle, msg, save, open, new, dup) = ctx.input_mut(|i| {
            (
                !typing && i.consume_key(cmd, Key::Z),
                !typing && i.consume_key(cmd, Key::Y),
                i.consume_key(cmd, Key::E),
                i.consume_key(cmd, Key::M),
                i.consume_key(cmd, Key::S),
                i.consume_key(cmd, Key::O),
                i.consume_key(cmd, Key::N),
                i.consume_key(cmd, Key::D),
            )
        });
        if undo {
            self.run("edit.undo", Value::Null);
        }
        if redo || redo_y {
            self.run("edit.redo", Value::Null);
        }
        if toggle {
            if self.session.mode == Mode::Edit {
                self.start_browsing();
            } else {
                self.run("mode.set", json!({"mode": "edit"}));
            }
        }
        if msg {
            self.message_box.open = !self.message_box.open;
        }
        if save_as {
            self.save_as();
        } else if save {
            self.save();
        }
        if open {
            self.open_dialog();
        }
        if new {
            self.request(Pending::New);
        }
        if dup && self.designing() && !self.session.selection.is_empty() {
            self.run("widget.duplicate", json!({}));
        }
        let leaving = std::mem::take(&mut self.in_box) && ctx.input(|i| i.key_pressed(Key::Escape));
        if ctx.egui_wants_keyboard_input() || taken || leaving {
            return;
        }
        self.view_keys(ctx);
        let (left, right, up, down, del, esc, big, enter) = ctx.input(|i| {
            (
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
                i.key_pressed(Key::Escape),
                i.modifiers.shift,
                i.key_pressed(Key::Enter),
            )
        });
        if self.session.mode == Mode::Browse {
            // A window that has to be closed first is not left by an arrow key either.
            let waits = self.card_waits();
            if left && !waits {
                self.run("card.go", json!({"to": "previous"}));
            }
            if right && !waits {
                self.run("card.go", json!({"to": "next"}));
            }
            return;
        }
        if self.band == Band::Plan {
            let step = if big { 10.0 } else { 1.0 };
            let way = |back: bool, on: bool| f64::from(i8::from(on) - i8::from(back)) * step;
            if self.plan_keys(ctx, esc, del, hs_geom::Vec2::new(way(left, right), way(up, down))) {
                return;
            }
        }
        if !self.designing() {
            // Nothing on the card is moved or deleted from the plan or the logic.
            return self.tool_keys(ctx, esc, false);
        }
        // Backspace takes back the pen's last point.
        if del && self.tool == Tool::Pen && self.pen_back() {
            return;
        }
        self.tool_keys(ctx, esc, enter);
        self.clipboard(ctx);
        if self.session.selection.is_empty() {
            return;
        }
        let step = if big { 10.0 } else { 1.0 };
        let (dx, dy) = (
            if left {
                -step
            } else if right {
                step
            } else {
                0.0
            },
            if up {
                -step
            } else if down {
                step
            } else {
                0.0
            },
        );
        if dx != 0.0 || dy != 0.0 {
            self.run("widget.nudge", json!({"dx": dx, "dy": dy}));
        }
        if del && self.nodes.is_some() {
            self.delete_point();
        } else if del {
            self.run("widget.delete", json!({}));
        }
    }

    /// Esc, Enter and the tool letters in Edit mode. Esc goes back one step at a time: it ends
    /// editing points, throws away what is being drawn, clears the selection, and with nothing
    /// selected puts a drawing tool down. Enter keeps the pen's path, open, and on one path edits its
    /// points. A letter alone picks a rail tool: V, R, O, L, P, T, K, F, N; it stays until another is
    /// picked.
    fn tool_keys(&mut self, ctx: &egui::Context, esc: bool, enter: bool) {
        let single = match self.session.selection.as_slice() {
            [one] => Some(*one),
            _ => None,
        };
        if (esc || enter) && self.nodes.is_some() {
            self.nodes = None;
        } else if esc && self.drawing.is_some() {
            self.drawing = None;
        } else if esc && self.throw_path_away() {
            self.status = "The path is thrown away; Ctrl+Y brings it back".into();
        } else if enter && self.tool == Tool::Pen {
            self.finish_pen(false);
        } else if esc && !self.session.selection.is_empty() {
            self.run("widget.select", json!({"ids": []}));
        } else if esc {
            self.tool = Tool::Select;
        } else if enter
            && self.tool == Tool::Select
            && let Some(one) = single
            && !self.type_words(one)
        {
            self.edit_points(one);
        }
        let picked =
            ctx.input(|i| if i.modifiers.is_none() { Tool::KEYS.into_iter().find(|k| i.key_pressed(*k)).and_then(Tool::for_key) } else { None });
        if let Some(tool) = picked {
            self.tool = tool;
            self.drawing = None;
            if let Tool::Draw(kind) = tool
                && crate::tools::SHAPES.contains(&kind)
            {
                self.shape_tool = kind;
            }
        }
    }

    /// Ctrl+C / Ctrl+X / Ctrl+V in Edit mode (egui turns them into events). Copied widgets go to
    /// the system clipboard as JSON, so they paste into another card, layer or HyperSpace window;
    /// plain text pastes as a new text widget.
    fn clipboard(&mut self, ctx: &egui::Context) {
        let (copy, cut, paste) = ctx.input(|i| {
            let mut out = (false, false, None);
            for e in &i.events {
                match e {
                    egui::Event::Copy => out.0 = true,
                    egui::Event::Cut => out.1 = true,
                    egui::Event::Paste(text) => out.2 = Some(text.clone()),
                    _ => {}
                }
            }
            out
        });
        if (copy || cut)
            && !self.session.selection.is_empty()
            && let Some(clip) = self.run("widget.copy", json!({}))
        {
            ctx.copy_text(clip.to_string());
            if cut {
                self.run("widget.delete", json!({}));
            }
        }
        let Some(text) = paste else { return };
        let layer = if self.layer == Layer::Background { "background" } else { "card" };
        match serde_json::from_str::<Value>(&text) {
            Ok(clip) if clip["kind"] == hs_engine::CLIPBOARD_TAG => {
                self.run("widget.paste", json!({"widgets": clip["widgets"], "layer": layer}));
            }
            _ if !text.trim().is_empty() => {
                self.run("widget.add", json!({"kind": "text", "layer": layer, "props": {"text": text}}));
            }
            _ => {}
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New stack        Ctrl+N").clicked() {
                    self.request(Pending::New);
                    ui.close();
                }
                if ui.button("Open…            Ctrl+O").clicked() {
                    ui.close();
                    self.open_dialog();
                }
                ui.menu_button("Open an example", |ui| {
                    let all = crate::examples::all();
                    if all.is_empty() {
                        ui.label("There is no folder with examples beside this program.");
                    }
                    for (title, path) in all {
                        if ui.button(title).clicked() {
                            ui.close();
                            self.request(Pending::Example(path));
                        }
                    }
                });
                if ui.button("Save             Ctrl+S").clicked() {
                    ui.close();
                    self.save();
                }
                if ui.button("Save as…   Ctrl+Shift+S").clicked() {
                    ui.close();
                    self.save_as();
                }
                ui.separator();
                if ui.button("Keep this version…").on_hover_text("The stack as it is now, under a name, to come back to").clicked() {
                    ui.close();
                    self.ask_to_keep();
                }
                if ui.button("Versions…").on_hover_text("Look at the versions you kept, and go back to one").clicked() {
                    ui.close();
                    self.versions.show();
                }
                ui.separator();
                if ui.button("Make a program…").on_hover_text("The stack as a Windows program of its own, for people without HyperSpace").clicked()
                {
                    ui.close();
                    self.make_program();
                }
                if ui
                    .button("Cards as a PDF…")
                    .on_hover_text("Every card as a page: words that can be searched, and buttons that lead to the pages of their cards")
                    .clicked()
                {
                    ui.close();
                    self.cards_as_pdf();
                }
                ui.separator();
                if ui
                    .button("Check this stack…")
                    .on_hover_text("What is wrong with this stack, or looks as if it were, and a try of everything in it")
                    .clicked()
                {
                    ui.close();
                    self.checked.open = true;
                }
                if ui.button("Permissions…").on_hover_text("What this stack may do outside itself").clicked() {
                    ui.close();
                    self.browse.permissions_open = true;
                }
                if ui.button("Media…").on_hover_text("Sounds, pictures and archives inside this stack").clicked() {
                    ui.close();
                    self.media_open = true;
                }
                if ui
                    .button("Fonts…")
                    .on_hover_text("Which fonts this stack uses, whether they are here, and what they say about their use")
                    .clicked()
                {
                    ui.close();
                    self.fonts.open = true;
                }
                ui.separator();
                if ui
                    .button("Take in data…")
                    .on_hover_text("A table from Excel, LibreOffice, PDF, CSV, TSV or JSON, or copied cells, looked at first")
                    .clicked()
                {
                    ui.close();
                    self.take_data_in(None);
                }
                if ui
                    .button("One for each row…")
                    .on_hover_text("A card, a picture or a page of a PDF for each row of a table, with its words filled in")
                    .clicked()
                {
                    ui.close();
                    self.each_row.open = true;
                }
                if ui.button("Connections…").on_hover_text("Programs on this computer that the stack starts, tells things and listens to").clicked()
                {
                    ui.close();
                    self.connections.open = true;
                }
                if ui.button("Data sources…").on_hover_text("Web addresses whose JSON or CSV fills tables, kept up to date").clicked() {
                    ui.close();
                    self.feeds.open = true;
                }
                if ui
                    .button("Libraries…")
                    .on_hover_text("Components and tokens shared between stacks: take them from another, see what has changed, share this one's")
                    .clicked()
                {
                    ui.close();
                    self.show_libraries(None);
                }
                if ui.button("Import SVG…").on_hover_text("Its shapes as editable paths, in one group").clicked() {
                    ui.close();
                    self.import_svg();
                }
                if ui.button("Import tokens…").on_hover_text("Design tokens from a DTCG JSON file").clicked() {
                    ui.close();
                    self.import_tokens();
                }
                if ui.button("Export tokens…").on_hover_text("This stack's design tokens as DTCG JSON").clicked() {
                    ui.close();
                    self.export_tokens();
                }
            });
            ui.separator();
            // Nothing here does anything before there is a card, but for the Message Box.
            let begun = !self.unbegun();
            ui.add_enabled_ui(begun, |ui| self.card_bar(ui));
            ui.toggle_value(&mut self.message_box.open, "Message Box").on_hover_text("Ctrl+M");
            if begun {
                ui.separator();
                self.zoom_menu(ui);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.screen_chip(ui);
                    self.kind_chip(ui);
                });
            }
        });
    }

    /// The top bar's part about the card: the mode, the layer, undo, going from card to card.
    fn card_bar(&mut self, ui: &mut egui::Ui) {
        let edit = self.session.mode == Mode::Edit;
        if ui.selectable_label(edit, "Edit").on_hover_text("Move and style widgets (Ctrl+E)").clicked() {
            self.run("mode.set", json!({"mode": "edit"}));
        }
        if ui.selectable_label(!edit, "\u{261d} Browse").on_hover_text("Use the stack (Ctrl+E)").clicked() && edit {
            self.start_browsing();
        }
        if edit {
            ui.separator();
            ui.selectable_value(&mut self.layer, Layer::Card, "Card").on_hover_text("Edit the card's own widgets");
            ui.selectable_value(&mut self.layer, Layer::Background, "Background")
                .on_hover_text("Edit the widgets every card on this background shares");
        }
        ui.separator();
        if ui.add_enabled(self.session.can_undo(), egui::Button::new("Undo")).clicked() {
            self.run("edit.undo", Value::Null);
        }
        if ui.add_enabled(self.session.can_redo(), egui::Button::new("Redo")).clicked() {
            self.run("edit.redo", Value::Null);
        }
        ui.separator();
        if ui.button("\u{25c0}").on_hover_text("Previous card").clicked() {
            self.run("card.go", json!({"to": "previous"}));
        }
        if ui.button("\u{25b6}").on_hover_text("Next card").clicked() {
            self.run("card.go", json!({"to": "next"}));
        }
        if ui.button("+ Card").clicked() {
            self.run("card.new", json!({}));
        }
        // Drawing and the prebuilt controls are on the tool rail (crate::tools).
        ui.separator();
        let selected = match self.session.selection.as_slice() {
            [one] => Some(*one),
            _ => None,
        };
        let lasting = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        let (button, _) = egui::containers::menu::MenuButton::new("Watch").config(lasting).ui(ui, |ui| self.watch_menu(ui, selected));
        button.on_hover_text("Keep a value in sight on the card while the stack runs");
    }

    /// The panel before there is a card.
    fn nothing_yet(&self, ui: &mut egui::Ui) {
        ui.take_available_width();
        ui.add_space(6.0);
        ui.label(RichText::new("Nothing here until there is something to look at.").color(self.palette.text_muted));
    }

    /// Runs `p` now, or asks first when there are unsaved changes.
    fn request(&mut self, p: Pending) {
        if self.session.dirty && !self.unbegun() {
            self.confirm = Some(p);
        } else {
            self.perform(p);
        }
    }

    fn perform(&mut self, p: Pending) {
        match p {
            Pending::New => {
                self.session.replace_file(Session::untitled().file, None);
                self.after_replace();
            }
            Pending::Open(path) => {
                let path = path.display().to_string();
                if let Some(r) = self.run("file.open", json!({"path": path})) {
                    self.after_replace();
                    if let Some(name) = r["copyOf"].as_str() {
                        self.status = format!("A copy of the version \u{201c}{name}\u{201d}. Save asks where to put it.");
                    }
                    if let Some(problems) = r["problems"].as_array().filter(|p| !p.is_empty()) {
                        self.status = format!("Opened with {} problem(s): {}", problems.len(), problems[0]);
                    }
                }
            }
            Pending::Example(path) => self.open_example(&path),
            Pending::Quit => {
                self.allow_close = true;
            }
        }
    }

    pub(crate) fn after_replace(&mut self) {
        (self.ask_permissions, self.then_browse) = (true, false);
        self.check_recovery = true;
        self.autosaved = web_time::Instant::now();
        self.layout = None;
        self.thumbs = None;
        self.drag = None;
        self.tool = Tool::Select;
        self.drawing = None;
        self.pen = None;
        self.nodes = None;
        self.typing = None;
        self.watches = crate::watches::Watches::default();
        self.feeds.another_stack();
        self.permission_asked = crate::permissions::Asked::default();
        self.connections.another_stack();
        self.versions.another_stack();
        self.libraries.another_stack();
        self.fonts_of_another_stack();
        self.asking = crate::asking::Asking::default();
        self.notes = crate::notes::Notes::default();
        self.inspector = Inspector::default();
        self.start.picker = None;
        self.found = None;
        self.checked = crate::check::Checked::default();
        self.layer = Layer::Card;
        self.band = Band::Design;
        self.going = None;
        self.logic = crate::logic_panel::LogicPanel::default();
        self.view_request = Some(crate::viewport::ViewRequest::FitCard);
    }

    /// Opens the stack at `path`, asking first when there are unsaved changes.
    pub(crate) fn open_path(&mut self, path: PathBuf) {
        self.request(Pending::Open(path));
    }

    pub(crate) fn open_dialog(&mut self) {
        let picked = crate::dialogs::pick("Open stack", "HyperSpace stack", &[hs_format::EXTENSION, hs_format::TOOL_EXTENSION]);
        if let Some(path) = picked {
            self.request(Pending::Open(path));
        }
    }

    /// Saves where the stack came from, or asks where; `false` when nothing was saved.
    pub(crate) fn save(&mut self) -> bool {
        if self.nothing_to_save() {
            return false;
        }
        if self.session.path.is_none() {
            return self.save_as();
        }
        let before = self.session.path.clone();
        match self.session.execute("file.save", &json!({})) {
            Ok(_) => {
                self.status = Self::saved_under_another_name(before.as_deref(), self.session.path.as_deref()).unwrap_or_default();
                Self::drop_autosave(before.as_deref());
                Self::drop_autosave(self.session.path.as_deref());
                true
            }
            // Its kind gives it another name, which another file has already.
            Err(e) if e.to_string().contains("there already is") => {
                let saved = self.save_as();
                if !saved {
                    self.status = e.reason();
                }
                saved
            }
            // Someone else saved the file since: ask, never overwrite silently.
            Err(e) if e.to_string().contains("changed on disk") => {
                self.overwrite = true;
                false
            }
            Err(e) => {
                self.status = e.to_string();
                false
            }
        }
    }

    /// The file changed on disk since it was opened: replace it, save elsewhere, or leave it.
    fn overwrite_modal(&mut self, ctx: &egui::Context) {
        if !self.overwrite {
            return;
        }
        let shown = self.session.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("changed-on-disk")).show(ctx, |ui| {
            ui.set_max_width(440.0);
            ui.heading("Changed on disk");
            ui.label(format!(
                "{shown} was saved by another program (another editor, or an agent) since you opened it. Replace it with your version?"
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Replace it").clicked() {
                    choice = Some(1);
                }
                if ui.button("Save as…").clicked() {
                    choice = Some(2);
                }
                if ui.button("Cancel").clicked() {
                    choice = Some(0);
                }
            });
        });
        match choice {
            Some(1) => {
                self.overwrite = false;
                if self.run("file.save", json!({"force": true})).is_some() {
                    Self::drop_autosave(self.session.path.as_deref());
                }
            }
            Some(2) => {
                self.overwrite = false;
                self.save_as();
            }
            Some(_) => self.overwrite = false,
            None => {}
        }
    }

    /// Says so when there is no card yet.
    pub(crate) fn nothing_to_save(&mut self) -> bool {
        let nothing = self.unbegun();
        if nothing {
            self.status = "Nothing to save yet: draw a frame first".into();
        }
        nothing
    }

    pub(crate) fn save_as(&mut self) -> bool {
        if self.nothing_to_save() {
            return false;
        }
        let ending = hs_format::extension_of(self.session.stack());
        let name = format!("{}.{ending}", self.session.stack().name);
        let picked = crate::dialogs::save("Save stack", "HyperSpace stack", &[ending], &name);
        let Some(mut path) = picked else { return false };
        if hs_format::is_stack_file(&path) {
            path = hs_format::rightly_named(&path, self.session.stack());
        } else {
            path.set_extension(ending);
        }
        let before = self.session.path.clone();
        let saved = self.run("file.save", json!({"path": path.display().to_string()})).is_some();
        if saved {
            self.status = format!("Saved {}", path.display());
            // The copy kept under the old name (or for the untitled stack) is no longer needed.
            Self::drop_autosave(before.as_deref());
            Self::drop_autosave(Some(&path));
        }
        saved
    }

    fn confirm_modal(&mut self, ctx: &egui::Context) {
        let Some(p) = self.confirm.clone() else { return };
        let what = match &p {
            Pending::New => "starting a new stack",
            Pending::Open(_) | Pending::Example(_) => "opening another stack",
            Pending::Quit => "quitting",
        };
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("unsaved-changes")).show(ctx, |ui| {
            ui.heading("Unsaved changes");
            ui.label(format!("“{}” has changes that are not saved. Save them before {what}?", self.session.stack().name));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    choice = Some("save");
                }
                if ui.button("Don't save").clicked() {
                    choice = Some("discard");
                }
                if ui.button("Cancel").clicked() {
                    choice = Some("cancel");
                }
            });
        });
        match choice {
            Some("save") => {
                if self.save() {
                    self.confirm = None;
                    self.perform(p);
                }
            }
            Some("discard") => {
                // The person chose to lose these changes: their autosaved copy goes too.
                Self::drop_autosave(self.session.path.as_deref());
                self.confirm = None;
                self.perform(p);
            }
            Some(_) => self.confirm = None,
            None => {}
        }
        if self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        if self.unbegun() {
            ui.label(if self.status.is_empty() { "Draw a frame to begin" } else { &self.status });
            return;
        }
        ui.horizontal(|ui| {
            let s = &self.session;
            let index = s.stack().card_index(s.current).map_or(0, |i| i + 1);
            let mode = match (s.mode, self.band, self.layer) {
                (Mode::Browse, ..) => "Browse",
                (_, Band::Plan, _) => "Plan",
                (_, Band::Logic, _) => "Logic",
                (_, Band::Design, Layer::Card) => "Edit card",
                (_, Band::Design, Layer::Background) => "Edit background",
            };
            let selected = if s.selection.is_empty() { String::new() } else { format!("   ·   {} selected", s.selection.len()) };
            ui.label(format!(
                "{mode}   ·   card {index} / {}   ·   {}{}{selected}",
                s.stack().cards.len(),
                s.stack().name,
                if s.dirty { " •" } else { "" }
            ));
            if !self.status.is_empty() {
                ui.separator();
                ui.label(RichText::new(&self.status).color(self.palette.text_muted));
            }
            self.library_note(ui);
        });
    }

    fn message_box(&mut self, ctx: &egui::Context) {
        let mut open = self.message_box.open;
        egui::Window::new("Message Box").open(&mut open).default_width(520.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().max_height(180.0).stick_to_bottom(true).show(ui, |ui| {
                for line in &self.message_box.log {
                    ui.monospace(line);
                }
            });
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.message_box.input)
                    .font(egui::TextStyle::Monospace)
                    .desired_width(f32::INFINITY)
                    .hint_text("go next  ·  widget.add {\"kind\": \"button\"}  ·  help"),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let line = std::mem::take(&mut self.message_box.input);
                let out = run_message(&mut self.session, &line);
                self.message_box.log.push(format!("> {line}"));
                if !out.is_empty() {
                    self.message_box.log.push(out);
                }
                r.request_focus();
            }
            ui.separator();
            // The trace: what ran, so a person can see which rule or handler did what.
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.session.tracing, "Trace")
                    .on_hover_text("Record which messages, handlers, rules and actions run (tick is left out)");
                if ui.small_button("Clear").clicked() {
                    self.session.trace.clear();
                }
                ui.label(egui::RichText::new(format!("{} lines", self.session.trace.len())).small().color(self.palette.text_muted));
            });
            if self.session.tracing || !self.session.trace.is_empty() {
                egui::ScrollArea::vertical().id_salt("trace").max_height(220.0).stick_to_bottom(true).show(ui, |ui| {
                    for line in &self.session.trace {
                        let text = format!("{}{}", "  ".repeat(line.depth), line.text);
                        let rich = egui::RichText::new(text).monospace();
                        ui.label(if line.text.starts_with("error:") { rich.color(egui::Color32::from_rgb(0xe0, 0x60, 0x60)) } else { rich });
                    }
                });
            }
        });
        self.message_box.open = open;
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let s = &self.session;
        let kind = if s.stack().works_with_computer { " (works with this computer)" } else { "" };
        let title = format!("{}{}{kind} — HyperSpace", s.stack().name, if s.dirty { " •" } else { "" });
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    /// Keeps the window open while there are unsaved changes, and asks.
    fn guard_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && self.session.dirty && !self.allow_close && !self.unbegun() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm = Some(Pending::Quit);
        }
    }
}

impl EditorApp {
    /// The time in seconds, which goes on while the window is minimized and no frame is shown.
    pub(crate) fn now(&self, ctx: &egui::Context) -> f64 {
        ctx.input(|i| i.time) + self.away
    }

    /// Brings the window back and to the front, whatever the person is working in.
    pub(crate) fn to_the_front(ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    /// The player closes.
    fn save_at_the_end(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        // A field still being typed into is finished by closing, not lost.
        self.commit_field();
        // Nor does it leave a rule half done, such as one that hid something for a moment.
        hs_engine::finish_waits(&mut self.session);
        if self.session.dirty && self.session.path.is_some() {
            self.run("file.save", json!({}));
        }
    }

    /// While the window is minimized nothing is drawn, and time goes on: timers and waits, what programs say, shortcuts
    /// and data sources. Only `tick`, which moves what is seen, stands still. A window closed meanwhile saves, or asks, as
    /// it does when it is seen.
    fn unseen(&mut self, ctx: &egui::Context) {
        if self.photos.is_some() || ctx.input(|i| i.viewport().visible()) != Some(false) {
            return;
        }
        self.away = self.shown_at.elapsed().as_secs_f64();
        if self.player {
            self.save_at_the_end(ctx);
        } else {
            self.guard_close(ctx);
            if matches!(self.confirm, Some(Pending::Quit)) {
                Self::to_the_front(ctx);
            }
        }
        let waited = self.dialog_waits();
        self.clock(ctx);
        self.feeds(ctx);
        self.listen(ctx);
        self.drain_output(ctx);
        if self.dialog_waits() && !waited {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
        }
        self.wake(ctx);
        self.keep(ctx);
        self.autosave(ctx);
    }

    /// A frame of the player: the card alone, in Browse mode. Closing saves the stack back to
    /// its file when it changed (a running app keeps its data, as HyperCard did).
    fn player_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.save_at_the_end(&ctx);
        if self.session.mode != Mode::Browse {
            self.run("mode.set", json!({"mode": "browse"}));
        }
        // The clock first: a wait that a key starts counts from now, not from the last frame.
        self.clock(&ctx);
        let taken = self.stack_keys(&ctx);
        self.tick(&ctx);
        self.feeds(&ctx);
        self.listen(&ctx);
        self.drain_output(&ctx);
        // A field just opened has no keyboard focus for a frame, but its keys are its own already.
        if !taken && !self.dialog_waits() && !self.card_waits() && !self.browse.typing_into_field() && !ctx.egui_wants_keyboard_input() {
            let (left, right) = ctx.input(|i| (i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::ArrowRight)));
            if left {
                self.run("card.go", json!({"to": "previous"}));
            }
            if right {
                self.run("card.go", json!({"to": "next"}));
            }
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(Color32::BLACK)).show(ui, |ui| self.canvas(ui));
        self.dropdown_popup(&ctx);
        self.permission_prompt(&ctx);
        self.program_question(&ctx);
        self.calls_question(&ctx);
        self.secrets_question(&ctx);
        self.sources_notice(&ctx);
        self.drain_output(&ctx);
        self.answer_dialog(&ctx);
        self.wake(&ctx);
        self.keep(&ctx);
        if !self.status.is_empty() {
            // Errors from handlers: a small line over the bottom of the card.
            egui::Area::new(egui::Id::unique("player-status")).anchor(egui::Align2::LEFT_BOTTOM, Vec2::new(8.0, -8.0)).show(&ctx, |ui| {
                ui.label(RichText::new(&self.status).color(Color32::from_rgb(0xff, 0x9b, 0x9b)).background_color(Color32::from_black_alpha(200)));
            });
        }
        self.follow_kind(&ctx);
        let title = self.session.stack().name.clone();
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }
}

impl eframe::App for EditorApp {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(poke) = self.poke {
            let (events, left) = poke.events();
            // A picture is not disturbed by where the person's own pointer happens to be.
            raw.events.retain(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::PointerGone | egui::Event::PointerButton { .. }));
            raw.events.extend(events);
            self.poke = left;
        }
    }

    /// Called before each frame, and in place of one while the window is minimized.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.unseen(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.whole(ui);
    }

    /// No program that was started outlives the window, but for those with a window of their own.
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.session.programs.end_all();
        self.asking.sent.clear();
    }
}

impl EditorApp {
    /// Everything in the window, for one frame.
    pub(crate) fn whole(&mut self, ui: &mut egui::Ui) {
        (self.shown_at, self.away) = (web_time::Instant::now(), 0.0);
        if self.photos.is_some() {
            self.photos_frame(&ui.ctx().clone());
        }
        self.sync_pictures(&ui.ctx().clone());
        self.sync_fonts(&ui.ctx().clone());
        if self.player {
            return self.player_ui(ui);
        }
        let ctx = ui.ctx().clone();
        self.guard_close(&ctx);
        self.browse_housekeeping();
        self.clock(&ctx);
        self.follow_windows();
        let taken = self.confirm.is_none() && self.stack_keys(&ctx);
        self.tick(&ctx);
        self.lights(&ctx);
        self.feeds(&ctx);
        self.listen(&ctx);
        self.drain_output(&ctx);
        let unbegun = self.unbegun();
        if self.confirm.is_none() && !self.dialog_waits() && self.start.picker.is_none() {
            if unbegun {
                self.start_keys(&ctx);
            } else {
                self.shortcuts(&ctx, taken);
            }
        }
        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("cards").resizable(true).default_size(190.0).show(ui, |ui| {
            if !unbegun {
                self.outline_panel(ui);
            }
            self.card_sorter(ui);
        });
        egui::Panel::left("tools").resizable(false).exact_size(44.0).show(ui, |ui| self.tool_rail(ui));
        self.follow_tool();
        let beside = crate::surroundings::Place::from(self.band).panel(&self.palette);
        egui::Panel::right("inspector")
            .frame(egui::Frame::side_top_panel(ui.style()).fill(beside))
            .resizable(true)
            .default_size(300.0)
            .show(ui, |ui| if unbegun { self.nothing_yet(ui) } else { self.inspector(ui) });
        let canvas_fill = self.palette.canvas;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(canvas_fill))
            .show(ui, |ui| if unbegun { self.empty_canvas(ui) } else { self.canvas(ui) });
        self.screen_picker(&ctx);
        self.message_box(&ctx);
        self.dropdown_popup(&ctx);
        self.permissions_window(&ctx);
        self.media_window(&ctx);
        self.fonts_window(&ctx);
        self.look_over(&ctx);
        self.check_window(&ctx);
        self.take_dropped(&ctx);
        self.intake_window(&ctx);
        self.rows_window(&ctx);
        self.program_window(&ctx);
        self.sources_window(&ctx);
        self.connections_window(&ctx);
        self.versions_window(&ctx);
        self.versions_question(&ctx);
        self.keep_modal(&ctx);
        self.watch_libraries(&ctx);
        self.libraries_window(&ctx);
        self.watch_asks(&ctx);
        self.asking_window(&ctx);
        self.publish_modal(&ctx);
        self.permission_prompt(&ctx);
        self.program_question(&ctx);
        self.calls_question(&ctx);
        self.secrets_question(&ctx);
        self.drain_output(&ctx);
        self.answer_dialog(&ctx);
        self.wake(&ctx);
        self.autosave(&ctx);
        self.recovery_prompt(&ctx);
        self.overwrite_modal(&ctx);
        self.confirm_modal(&ctx);
        self.update_title(&ctx);
        self.follow_kind(&ctx);
        self.in_box = ctx.egui_wants_keyboard_input();
    }
}

#[cfg(test)]
mod tests {
    use egui::{Event, Key, Modifiers, RawInput};
    use hs_doc::WidgetId;
    use serde_json::{Value, json};

    use super::EditorApp;

    /// A frame of the player at `time` seconds, with `keys` pressed in it.
    fn frame(ctx: &egui::Context, app: &mut EditorApp, time: f64, keys: &[(Key, Modifiers)]) -> std::time::Duration {
        let events = keys
            .iter()
            .flat_map(|&(key, modifiers)| [true, false].map(|pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }))
            .collect();
        let size = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let input = RawInput { time: Some(time), events, screen_rect: Some(size), ..RawInput::default() };
        let mut out = ctx.run_ui(input, |ui| app.whole(ui));
        // Nothing is painted here, so the textures go nowhere.
        out.textures_delta.clear();
        out.viewport_output.get(&egui::ViewportId::ROOT).map_or(std::time::Duration::MAX, |v| v.repaint_delay)
    }

    fn text(s: &mut hs_engine::Session, rules: Value) -> WidgetId {
        let id = s.execute("widget.add", &json!({"kind": "text", "props": {"text": ""}})).unwrap()["id"].as_u64().unwrap();
        s.execute("logic.set", &json!({"target": id, "rules": rules})).unwrap();
        WidgetId(id)
    }

    /// What is asked of the window while it is minimized, `seconds` after it was last seen.
    fn minimized(ctx: &egui::Context, app: &mut EditorApp, seconds: u64, close: bool) -> Vec<egui::ViewportCommand> {
        let events = if close { vec![egui::ViewportEvent::Close] } else { Vec::new() };
        let info = egui::ViewportInfo { minimized: Some(true), events, ..Default::default() };
        let input = RawInput { viewports: [(egui::ViewportId::ROOT, info)].into_iter().collect(), ..RawInput::default() };
        app.shown_at = web_time::Instant::now().checked_sub(std::time::Duration::from_secs(seconds)).unwrap();
        let mut out = ctx.run_logic(&input, |ctx| app.unseen(ctx));
        out.viewport_commands.remove(&egui::ViewportId::ROOT).unwrap_or_default()
    }

    #[test]
    fn a_minimized_window_goes_on_and_does_not_lose_anything() {
        let ctx = egui::Context::default();
        let says = |v: &str| json!([{"do": "setProperty", "target": {"object": "me"}, "property": "text", "value": v}]);
        let mut s = hs_engine::Session::untitled();
        let id = text(&mut s, json!([{"event": "timer", "every": 1, "actions": says("= me & \"x\"")}]));
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        s.dirty = false;
        let mut app = crate::player_app(&ctx, s);
        let said = |app: &EditorApp| app.session.stack().widget_value(app.session.current, id, "text").as_text();
        frame(&ctx, &mut app, 0.0, &[]);
        minimized(&ctx, &mut app, 3, false);
        assert_eq!(said(&app).len(), 1, "a timer runs, and does not catch up on what was missed");
        minimized(&ctx, &mut app, 5, false);
        assert_eq!(said(&app).len(), 2);
        // Seen again, time has not stood still nor run twice.
        frame(&ctx, &mut app, 5.1, &[]);
        assert_eq!(said(&app).len(), 2);
        // Brought back by the stack itself; what it says in a dialog is worth a blink in the taskbar.
        app.session.work_with_computer(true);
        app.session.execute("script.run", &json!({"code": "windowToFront"})).unwrap();
        let asked = minimized(&ctx, &mut app, 1, false);
        assert_eq!(asked, [egui::ViewportCommand::Minimized(false), egui::ViewportCommand::Focus]);
        app.session.execute("script.run", &json!({"code": "answer \"There\""})).unwrap();
        assert!(matches!(minimized(&ctx, &mut app, 1, false)[..], [egui::ViewportCommand::RequestUserAttention(_)]));
        assert!(minimized(&ctx, &mut app, 1, false).is_empty(), "once");
        app.browse = crate::browse::Browse::default();
        // Closed from the taskbar, a finished program keeps what it holds.
        let path = std::env::temp_dir().join(format!("hs-minimized-{}.stack", std::process::id()));
        app.session.path = Some(path.clone());
        app.session.work_with_computer(false);
        app.session.dirty = true;
        minimized(&ctx, &mut app, 1, true);
        assert!(!app.session.dirty && path.is_file(), "{}", app.status);
        std::fs::remove_file(&path).unwrap();
        // And the editor asks about what is not saved, where that can be seen.
        app.player = false;
        app.session.dirty = true;
        let asked = minimized(&ctx, &mut app, 1, true);
        assert!(asked.contains(&egui::ViewportCommand::CancelClose) && asked.contains(&egui::ViewportCommand::Minimized(false)), "{asked:?}");
        app.session.dirty = false;
        app.confirm = None;
        assert!(minimized(&ctx, &mut app, 1, true).is_empty());
    }

    #[test]
    fn the_player_is_silent_when_the_app_says_it_itself() {
        let ctx = egui::Context::default();
        let mut s = hs_engine::Session::untitled();
        let nowhere = json!({"do": "goToCard", "target": {"card": "named", "name": "Nowhere"}});
        let said = text(&mut s, json!([{"event": "keyDown", "key": "A", "actions": [nowhere]}]));
        let mut app = crate::player_app(&ctx, s);
        frame(&ctx, &mut app, 0.0, &[]);
        frame(&ctx, &mut app, 0.1, &[(Key::A, Modifiers::NONE)]);
        assert!(app.status.contains("Nowhere"), "nobody took it: {}", app.status);
        let says = json!({"do": "setProperty", "target": {"object": "widget", "id": said.0}, "property": "text", "value": "= the errorPlace"});
        app.session.execute("logic.set", &json!({"target": "card", "rules": [{"event": "error", "actions": [says]}]})).unwrap();
        frame(&ctx, &mut app, 0.2, &[(Key::A, Modifiers::NONE)]);
        assert_eq!(app.status, "");
        assert!(app.session.stack().find_widget(said).unwrap().1.prop("text").as_text().starts_with("text \""));
        // The editor still tells the person who is making the stack.
        app.player = false;
        assert!(app.error_words("why", true).starts_with("why (the stack"));
    }

    #[test]
    fn a_tick_that_fails_in_the_player_stops_and_the_card_is_not_opened_again_and_again() {
        let ctx = egui::Context::default();
        let mut s = hs_engine::Session::untitled();
        let script = "on openCard\n  global opened\n  add 1 to opened\nend openCard\n\non tick dt\n  global ticked\n  add 1 to ticked\n  go to card \"Nowhere\"\nend tick";
        s.execute("logic.set", &json!({"target": "card", "script": script})).unwrap();
        let mut app = crate::player_app(&ctx, s);
        for n in 0..10 {
            frame(&ctx, &mut app, f64::from(n) * 0.05, &[]);
        }
        let global = |app: &EditorApp, name: &str| app.session.globals.get(name).and_then(hs_doc::Value::as_number);
        assert_eq!((global(&app, "opened"), global(&app, "ticked")), (Some(1.0), Some(1.0)));
        assert!(app.status.contains("Nowhere"), "{}", app.status);
        assert_eq!(app.session.mode, hs_engine::Mode::Browse);
    }

    fn add(letter: &str) -> Value {
        json!({"do": "setProperty", "target": {"object": "me"}, "property": "text", "value": format!("= the text of me & \"{letter}\"")})
    }

    #[test]
    fn the_player_runs_keys_timers_and_waits() {
        let ctx = egui::Context::default();
        let mut s = hs_engine::Session::untitled();
        let first = s.current;
        let keys = text(
            &mut s,
            json!([{"event": "keyDown", "key": "Right", "actions": [add("r")]}, {"event": "keyDown", "key": "S", "actions": [add("s"), {"do": "wait", "seconds": "1"}, add("w")]}]),
        );
        let timer = text(&mut s, json!([{"event": "timer", "every": 2.0, "actions": [add("t")]}]));
        s.execute("card.new", &json!({})).unwrap();
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        let mut app = crate::player_app(&ctx, s);
        let shows = |app: &EditorApp, id: WidgetId| app.session.stack().widget_value(first, id, "text").as_text();
        let none = Modifiers::NONE;
        frame(&ctx, &mut app, 0.0, &[]);
        // A key the stack wants is the stack's: the card does not turn. With Ctrl it is a shortcut.
        frame(&ctx, &mut app, 0.1, &[(Key::ArrowRight, none), (Key::S, Modifiers::CTRL)]);
        assert_eq!((app.session.current, shows(&app, keys).as_str()), (first, "r"));
        // Timers and waits come due as the clock goes, and a still window is woken for them.
        let sleep = frame(&ctx, &mut app, 0.5, &[(Key::S, none)]);
        assert_eq!(shows(&app, keys), "rs");
        assert!(sleep <= std::time::Duration::from_secs(1), "{sleep:?}");
        frame(&ctx, &mut app, 1.4, &[]);
        assert_eq!(shows(&app, keys), "rs");
        frame(&ctx, &mut app, 1.6, &[]);
        assert_eq!((shows(&app, keys).as_str(), shows(&app, timer).as_str()), ("rsw", ""));
        frame(&ctx, &mut app, 2.1, &[]);
        assert_eq!(shows(&app, timer), "t");
        // Keys typed into a field are the field's, and the clock stands still for a dialog.
        app.type_into(keys, "x");
        frame(&ctx, &mut app, 2.2, &[(Key::ArrowRight, none)]);
        app.stop_typing();
        assert_eq!((app.session.current, shows(&app, keys).as_str()), (first, "rsw"));
        app.session.execute("script.run", &json!({"code": "answer \"hello\""})).unwrap();
        frame(&ctx, &mut app, 2.3, &[]);
        frame(&ctx, &mut app, 30.0, &[]);
        assert_eq!(shows(&app, timer), "t");
        // A key nobody wants still turns the card.
        app.browse = crate::browse::Browse::default();
        frame(&ctx, &mut app, 30.1, &[]);
        frame(&ctx, &mut app, 30.2, &[(Key::ArrowLeft, none)]);
        assert_ne!(app.session.current, first);
    }
}
