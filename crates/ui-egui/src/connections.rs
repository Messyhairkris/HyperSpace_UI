//! File > Connections: the programs a stack may start, what they are given and what becomes of what they say; and
//! listening to those that run (`hs_engine::programs`), in the editor and the player.
//!
//! Before the first one, the stack has to be made one that works with this computer. That is said and done here,
//! by the person, and seen from then on: another ending of the file's name, another icon, a colour in the top bar.

use std::collections::BTreeMap;
use std::time::Duration;

use egui::{RichText, Ui};
use hs_doc::{Manner, Role, Widget, WidgetId, WidgetKind};
use hs_engine::programs::{By, Line, State, Status};
use hs_runtime::calls::{Group, KNOWN, Known};
use serde_json::{Value, json};

use crate::app::EditorApp;
use crate::components_ui::text_row;
use crate::needs::dropdown;

/// How often a running program is listened to, while nothing else draws.
const LISTEN: Duration = Duration::from_millis(50);
/// Set by a block that needs a connection there is none of yet: opens the window.
pub(crate) const WANTED: &str = "connections-wanted";

/// A file of a stack's own calls, to begin with. AutoHotkey takes it for UTF-8 because of the sign it begins with.
const NEW_CALLS: &str = "\u{feff}; This stack's own calls, in AutoHotkey (version 1). Rules and scripts use a function in here by its\r\n\
    ; name: put greet(\"you\") into field \"Name\". One whose name begins with _ is kept for this file.\r\n\
    ; What stands before the first \"return\" is done once, when the first call is made.\r\n\
    #NoEnv\r\n\
    return\r\n\
    \r\n\
    greet(who) {\r\n\
    \x20 return \"Hello \" . who . \"!\"\r\n\
    }\r\n";

/// The window's state.
#[derive(Default)]
pub(crate) struct Connections {
    pub(crate) open: bool,
    name: String,
    command: String,
    /// What is being typed to a program, by connection.
    telling: BTreeMap<String, String>,
}

impl Connections {
    pub(crate) fn another_stack(&mut self) {
        *self = Connections { open: self.open, ..Connections::default() };
    }
}

/// What was asked for in the window in this frame.
#[derive(Default)]
struct Wishes {
    commands: Vec<(&'static str, Value)>,
}

impl Wishes {
    fn set(&mut self, name: &str, key: &str, value: Value) {
        self.commands.push(("connection.set", json!({"name": name, key: value})));
    }
}

const MANNERS: [(Manner, &str, &str); 3] = [
    (Manner::Runs, "does something and ends", "Such as a backup, or a script that counts something"),
    (Manner::Talks, "keeps running, and can be told more", "Such as a player or a server: it hears what you send it, line by line"),
    (Manner::Opens, "opens a window of its own", "Such as Notepad: it is left to you, not listened to, and stays when the stack closes"),
];

/// Whether what a program says can be shown in `w`.
fn shows_words(w: &Widget) -> bool {
    let kinds = [WidgetKind::Text, WidgetKind::Field, WidgetKind::Table, WidgetKind::Chart, WidgetKind::Dropdown];
    w.role.map_or(kinds.contains(&w.kind), |r| matches!(r, Role::TextInput | Role::List))
}

impl EditorApp {
    /// Each frame: listens to the programs that run and for shortcuts, and starts what is due by itself.
    pub(crate) fn listen(&mut self, ctx: &egui::Context) {
        // Not while the person is still being asked what the stack may do at all, nor while a dialog of its waits.
        if self.ask_permissions || self.dialog_waits() {
            return;
        }
        if hs_engine::programs::poll(&mut self.session) {
            // Not through `run`: one that works says nothing, so it must not clear the status bar.
            let failed = match self.session.execute("connection.listen", &Value::Null) {
                Ok(r) => self.said_later(&r),
                Err(e) => Some(e.to_string()),
            };
            if let Some(e) = failed {
                self.status = self.lights.failed_later(e);
            }
        }
        if self.session.programs.any() || self.session.shortcuts.any() {
            ctx.request_repaint_after(LISTEN);
        }
    }

    /// The objects what a program says can be shown in: their card and their name.
    fn places_for_words(&self) -> Vec<(WidgetId, String)> {
        let stack = self.session.stack();
        let mut all = Vec::new();
        let several = stack.cards.len() > 1;
        let mut look = |of: &str, widgets: &[Widget]| {
            widgets.iter().for_each(|w| {
                w.walk(&mut |w| {
                    if shows_words(w) && !w.name.trim().is_empty() {
                        all.push((w.id, if several { format!("{} \u{203a} {}", of, w.name) } else { w.name.clone() }));
                    }
                });
            });
        };
        stack.cards.iter().for_each(|c| look(&c.name, &c.widgets));
        stack.backgrounds.iter().for_each(|b| look(&b.name, &b.widgets));
        all
    }

    /// File > Connections.
    pub(crate) fn connections_window(&mut self, ctx: &egui::Context) {
        let wanted = egui::Id::unique(WANTED);
        self.connections.open |= ctx.data_mut(|d| d.remove_temp::<bool>(wanted)).unwrap_or(false);
        if !self.connections.open {
            return;
        }
        let mut open = true;
        let mut wishes = Wishes::default();
        let mut kind = None;
        let height = (ctx.content_rect().height() - 400.0).max(160.0);
        egui::Window::new("Connections").open(&mut open).collapsible(false).default_width(520.0).show(ctx, |ui| {
            let muted = self.palette.text_muted;
            if !self.session.stack().works_with_computer {
                kind = self.only_plays(ui);
                return;
            }
            ui.horizontal(|ui| {
                self.tool_chip(ui, "Works with this computer");
                let back = "Then it starts no program and uses no file, whatever is written in it";
                if ui.small_button("Make it one that only plays").on_hover_text(back).clicked() {
                    kind = Some(false);
                }
            });
            if let Err(e) = self.session.may_reach_out() {
                ui.label(RichText::new(e.reason()).color(self.palette.action));
            }
            let words = "The programs it can start. Whoever opens it is asked about each one, once. A button starts one with \u{201c}Start a program\u{201d}.";
            ui.label(RichText::new(words).color(muted));
            egui::ScrollArea::vertical().max_height(height).show(ui, |ui| {
                let names: Vec<String> = self.session.stack().connections.iter().map(|c| c.name.clone()).collect();
                for name in names {
                    ui.group(|ui| ui.push_id(&name, |ui| self.connection(ui, &name, &mut wishes)));
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                let Connections { name, command, .. } = &mut self.connections;
                ui.add(egui::TextEdit::singleline(name).hint_text("name").desired_width(90.0));
                let r = ui.add(egui::TextEdit::singleline(command).font(egui::TextStyle::Monospace).hint_text("git status --short").desired_width(300.0));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("Add").clicked() || enter {
                    wishes.commands.push(("connection.set", json!({"name": name.trim(), "command": command.trim(), "new": true})));
                }
            });
            let how = "Type it as in a terminal, with quotes round what has spaces. {{Folder}} stands for what is in the object \u{201c}Folder\u{201d} on the card.";
            ui.label(RichText::new(how).small().color(muted));
            ui.separator();
            self.calls_section(ui, &mut wishes);
        });
        self.connections.open = open;
        if let Some(on) = kind {
            self.session.work_with_computer(on);
            let before = self.session.path.as_deref().map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned());
            self.status = before.map_or_else(String::new, |b| {
                format!("Saving puts it into a file that ends in .{}; {b} stays as it is", hs_format::extension_of(self.session.stack()))
            });
        }
        for (id, mut params) in wishes.commands {
            let new = params.as_object_mut().and_then(|p| p.remove("new")).is_some();
            if new && params["name"].as_str().is_some_and(|n| self.session.stack().connection(n).is_some()) {
                self.status = format!("There already is a connection called {}", params["name"]);
                continue;
            }
            if self.run(id, params).is_some() && new {
                (self.connections.name, self.connections.command) = Default::default();
            }
        }
    }

    /// Other programs and their windows, the shortcuts heard in them, and the file with the stack's own calls.
    fn calls_section(&mut self, ui: &mut Ui, wishes: &mut Wishes) {
        let (muted, warn) = (self.palette.text_muted, self.palette.action);
        ui.label(RichText::new("Other programs and their windows").strong());
        for (group, words) in [(Group::Look, "ask about them"), (Group::Windows, "take them in hand")] {
            let examples: Vec<String> = KNOWN.iter().filter(|l| l.group == group).map(Known::example).collect();
            ui.label(RichText::new(format!("Rules and scripts can {words}: {}.", examples.join(", "))).color(muted));
        }
        self.heard_shortcuts(ui);
        if !self.session.host.can_call() {
            let words = "This is done by AutoHotkey_H, which is not on this computer. Until it is, all of it fails.";
            ui.label(RichText::new(words).small().color(warn));
        }
        let file = self.session.stack().calls.clone();
        let hint = "A file of functions written in AutoHotkey, version 1. From the stack's own folder, or a whole path; empty: none";
        ui.horizontal(|ui| {
            if let Some(text) = text_row(ui, ("calls", "file"), "Its own calls are in", &file, hint, 260.0) {
                wishes.commands.push(("calls.set", json!({"file": text})));
            }
            if ui.small_button("Choose\u{2026}").clicked()
                && let Some(path) = crate::dialogs::pick("The stack's own calls", "AutoHotkey", &["ahk"])
            {
                wishes.commands.push(("calls.set", json!({"file": self.beside_the_stack(&path)})));
            }
            if file.is_empty() && ui.small_button("New\u{2026}").on_hover_text("Makes a file with one function in it, to go on from").clicked() {
                let picked = crate::dialogs::save("A file for the stack's own calls", "AutoHotkey", &["ahk"], "calls.ahk");
                match picked.map(|p| self.new_calls(&p)) {
                    Some(Ok(name)) => wishes.commands.push(("calls.set", json!({"file": name}))),
                    Some(Err(why)) => self.status = why,
                    None => {}
                }
            }
        });
        if file.is_empty() {
            return;
        }
        match hs_engine::calls::own(&self.session) {
            Err(why) => ui.label(RichText::new(why).small().color(warn)),
            Ok(all) if all.is_empty() => ui.label(RichText::new("There is no function in it yet: name(value) { \u{2026} }").small().color(muted)),
            Ok(all) => {
                let names = all.iter().map(|c| format!("{}({})", c.name, c.takes.join(", "))).collect::<Vec<_>>().join("   ");
                ui.label(RichText::new(names).monospace())
            }
        };
        let words = "Use them by these names, as you use a function of the stack. The file is read again whenever it has changed.";
        ui.label(RichText::new(words).small().color(muted));
    }

    /// The shortcuts its rules name, and how it is with each.
    fn heard_shortcuts(&self, ui: &mut Ui) {
        let (s, muted) = (&self.session, self.palette.text_muted);
        let named = hs_engine::shortcuts::named(s.stack());
        if named.is_empty() {
            let words = "A rule can also begin when a shortcut is pressed, such as Ctrl+Alt+H, whatever program is in front.";
            ui.label(RichText::new(words).color(muted));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Shortcuts it hears in any program:").color(muted));
            for k in named {
                let (how, color) = match s.shortcuts.trouble(k) {
                    Some(why) => (format!("{k} (not heard: {why})"), self.palette.action),
                    None if s.shortcuts.is_heard(k) => (format!("{k} (heard now)"), self.palette.text),
                    None => (k.to_string(), self.palette.text),
                };
                ui.label(RichText::new(how).monospace().color(color)).on_hover_text("It is heard while the card with its rule is used");
            }
        });
    }

    /// `path` from the stack's own folder, when it lies in there: so it goes along with the stack.
    fn beside_the_stack(&self, path: &std::path::Path) -> String {
        path.strip_prefix(self.session.home()).unwrap_or(path).display().to_string()
    }

    /// Makes the file `path` with a function to go on from; what the stack calls it. One that is there is taken as it is.
    pub(crate) fn new_calls(&self, path: &std::path::Path) -> Result<String, String> {
        if !path.exists() {
            std::fs::write(path, NEW_CALLS).map_err(|e| format!("{} is not made: {e}", path.display()))?;
        }
        Ok(self.beside_the_stack(path))
    }

    /// The window for a stack that only plays: what that means, and the way out of it.
    fn only_plays(&self, ui: &mut Ui) -> Option<bool> {
        ui.set_max_width(460.0);
        ui.label("This stack plays inside HyperSpace. It can start no program and use no file of yours, whatever is written in it: whoever you give it to can rely on that.");
        ui.add_space(4.0);
        ui.label("It can also be one that works with this computer: a front end for programs that are here, which starts them, tells them things and shows what they say.");
        let words = format!(
            "Then its file ends in .{}, it has another icon and this colour, and everybody who opens it is asked about each program. You can go back at any time.",
            hs_format::TOOL_EXTENSION
        );
        ui.label(RichText::new(words).color(self.palette.text_muted));
        ui.add_space(6.0);
        self.tool_chip(ui, "Let it work with this computer").clicked().then_some(true)
    }

    /// One connection in the window.
    fn connection(&mut self, ui: &mut Ui, name: &str, wishes: &mut Wishes) {
        let Some(c) = self.session.stack().connection(name).cloned() else { return };
        let Ok(w) = hs_engine::programs::wants(&self.session, name) else { return };
        let (muted, warn) = (self.palette.text_muted, self.palette.action);
        let on = self.session.programs.status(name).is_some_and(|s| s.state.is_on());
        ui.horizontal(|ui| {
            ui.label(RichText::new(name).strong());
            if on {
                if ui.small_button("\u{25a0} Stop").clicked() {
                    wishes.commands.push(("connection.stop", json!({"name": name})));
                }
            } else if ui.small_button("\u{25b6} Start").on_hover_text("Start it now, and see here what it says").clicked() {
                wishes.commands.push(("connection.start", json!({"name": name})));
            }
            if ui.small_button("\u{d7}").on_hover_text("Delete the connection; the program itself stays").clicked() {
                wishes.commands.push(("connection.delete", json!({"name": name})));
            }
        });
        if let Some(text) = text_row(ui, ("connection", name, "command"), "Command", &c.command(), "The program, and what it is given", 400.0) {
            wishes.set(name, "command", json!(text));
        }
        match &w.file {
            Some(file) => ui.label(RichText::new(file.display().to_string()).small().color(muted)),
            None => {
                ui.label(RichText::new(format!("There is no program called \u{201c}{}\u{201d} on this computer.", c.program)).small().color(warn))
            }
        };
        if c.takes_orders() {
            let words =
                "It does whatever it is told, and what is typed in the app decides part of that: whoever uses the app can make it do anything.";
            ui.label(RichText::new(words).small().color(warn));
        }
        ui.horizontal(|ui| {
            ui.label("It");
            let now = MANNERS.iter().find(|m| m.0 == c.manner).map_or("", |m| m.1);
            dropdown(ui, ("manner", name), now).show_ui(ui, |ui| {
                for (m, words, more) in MANNERS {
                    if ui.selectable_label(c.manner == m, words).on_hover_text(more).clicked() && c.manner != m {
                        let mut p = json!({"name": name, "manner": m});
                        if m == Manner::Opens {
                            (p["say"], p["into"], p["table"]) = (json!(""), Value::Null, json!(""));
                        }
                        wishes.commands.push(("connection.set", p));
                    }
                }
            });
        });
        if c.manner != Manner::Opens {
            self.what_it_says(ui, &c, wishes);
        }
        egui::CollapsingHeader::new(RichText::new("Where, when, and what it is told first").small())
            .id_salt("more")
            .default_open(!c.folder.is_empty() || !c.say.is_empty() || c.at_start || c.every > 0)
            .show(ui, |ui| more(ui, &c, wishes));
        self.how_it_goes(ui, name, on, c.manner == Manner::Talks, wishes);
    }

    /// Where what it says goes: an object, a table.
    fn what_it_says(&self, ui: &mut Ui, c: &hs_doc::Connection, wishes: &mut Wishes) {
        let name = c.name.as_str();
        ui.horizontal(|ui| {
            ui.label("What it says is shown in");
            let all = self.places_for_words();
            let now = match c.into {
                None => "nothing",
                Some(id) => all.iter().find(|(a, _)| *a == id).map_or("an object that is gone", |(_, n)| n.as_str()),
            };
            dropdown(ui, ("into", name), now).show_ui(ui, |ui| {
                if ui.selectable_label(c.into.is_none(), "nothing").clicked() {
                    wishes.set(name, "into", Value::Null);
                }
                for (id, words) in &all {
                    if ui.selectable_label(c.into == Some(*id), words).clicked() {
                        wishes.set(name, "into", json!(id.0));
                    }
                }
                if all.is_empty() {
                    ui.label("There is no text, field, list or table yet.");
                }
            });
        });
        ui.horizontal(|ui| {
            let mut newest = c.newest;
            if ui.add_enabled(c.into.is_some(), egui::Checkbox::new(&mut newest, "only its newest line")).changed() {
                wishes.set(name, "newest", json!(newest));
            }
            let mut errors = c.errors;
            if ui
                .checkbox(&mut errors, "also what it says about trouble")
                .on_hover_text("Many programs say how far they are on the way for errors")
                .changed()
            {
                wishes.set(name, "errors", json!(errors));
            }
        });
        if let Some(text) = text_row(
            ui,
            ("connection", name, "table"),
            "Keep it in the table",
            &c.table,
            "A table of the stack's own database; empty: it is not kept",
            160.0,
        ) {
            wishes.set(name, "table", json!(text));
        }
        if !c.table.is_empty() {
            ui.horizontal(|ui| {
                for (lines, words, more) in [
                    (false, "it is a table itself", "CSV or JSON, which takes the place of the one before when the program has ended"),
                    (true, "a row for each line", "With the time it came"),
                ] {
                    if ui.radio(c.lines == lines, words).on_hover_text(more).clicked() && c.lines != lines {
                        wishes.set(name, "lines", json!(lines));
                    }
                }
            });
        }
    }

    /// Whether it runs, what it has said, and a line to tell it.
    fn how_it_goes(&mut self, ui: &mut Ui, name: &str, on: bool, talks: bool, wishes: &mut Wishes) {
        let Some(st) = self.session.programs.status(name) else { return };
        let (words, bad) = state_words(st);
        ui.label(RichText::new(words).small().color(if bad { self.palette.action } else { self.palette.text_muted }));
        if !st.lines.is_empty() {
            egui::Frame::new().fill(self.palette.sunken).inner_margin(6.0).corner_radius(4.0).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("said").max_height(140.0).stick_to_bottom(true).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    for l in &st.lines {
                        ui.label(line(l, &self.palette));
                    }
                });
            });
        }
        if on && talks {
            ui.horizontal(|ui| {
                // Its own id: what the program says comes in above it, and must not take the keys away.
                let id = egui::Id::unique(("tell-program", name));
                let typed = self.connections.telling.entry(name.to_string()).or_default();
                let r = ui.add(egui::TextEdit::singleline(typed).id(id).hint_text("tell it something").desired_width(320.0));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("Tell it").clicked() || enter {
                    wishes.commands.push(("connection.tell", json!({"name": name, "text": std::mem::take(typed)})));
                    r.request_focus();
                }
            });
        }
    }
}

fn line(l: &Line, palette: &crate::theme::Palette) -> RichText {
    let (text, colour) = match l.by {
        By::Program => (l.text.clone(), palette.text),
        By::Trouble => (l.text.clone(), palette.action),
        By::Us => (format!("\u{203a} {}", l.text), palette.text_muted),
    };
    RichText::new(text).monospace().color(colour)
}

/// How it is with a program, and whether that is bad.
fn state_words(st: &Status) -> (String, bool) {
    let now = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let ago = (now - st.at).max(0.0).round();
    match &st.state {
        State::Asking => ("Waits until you have allowed it".into(), false),
        State::Running => (format!("Running for {ago} s"), false),
        State::Done(None | Some(0)) => (format!("Ended {ago} s ago"), false),
        State::Done(Some(n)) => (format!("Ended {ago} s ago, with the number {n}"), false),
        State::Opened => (format!("Opened {ago} s ago, and left to you"), false),
        State::Stopped => (format!("Stopped {ago} s ago"), false),
        State::Failed(why) => (format!("Failed {ago} s ago: {why}"), true),
    }
}

/// The settings most connections do without.
fn more(ui: &mut Ui, c: &hs_doc::Connection, wishes: &mut Wishes) {
    let name = c.name.as_str();
    let salt = |key: &'static str| ("connection", c.name.clone(), key);
    if let Some(text) = text_row(ui, salt("folder"), "It works in the folder", &c.folder, "From the stack's own folder; empty: that one", 280.0) {
        wishes.set(name, "folder", json!(text));
    }
    if c.manner != Manner::Opens
        && let Some(text) = text_row(ui, salt("say"), "It is told at the start", &c.say, "As if you typed it; it may have {{places}} too", 280.0)
    {
        wishes.set(name, "say", json!(text));
    }
    ui.horizontal(|ui| {
        let mut at_start = c.at_start;
        if ui.checkbox(&mut at_start, "It starts with the app").changed() {
            wishes.set(name, "atStart", json!(at_start));
        }
        ui.label("and again after");
        let mut every = c.every;
        let r = ui.add(egui::DragValue::new(&mut every).range(0..=86_400).suffix(" s"));
        if (r.changed() && !r.dragged()) || r.drag_stopped() {
            wishes.set(name, "every", json!(every));
        }
        ui.label(if c.every == 0 { "(0: only when asked)" } else { "" });
    });
}
