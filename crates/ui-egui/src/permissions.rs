//! What a stack may do outside itself: asked when it opens and when it first wants to start a program, looked at
//! and changed in File > Permissions, and seen all the while in the top bar.
//!
//! Only a person decides any of it, here. No command does, so neither a script nor an agent can grant itself
//! anything, nor make a stack one that works with this computer.

use std::path::Path;

use egui::{Color32, RichText, Ui};
use hs_engine::calls::{self, Kind};
use hs_engine::programs::{State, Wants, wants};
use hs_runtime::Permissions;

use crate::app::EditorApp;

const FILES: &str = "read, write and copy files, and extract archives";
/// What every program can do, said wherever one is allowed.
const ANYTHING: &str = "A program can do whatever you can do yourself on this computer. Allow only what you know, from people you trust.";

/// What it means to be allowed to look, to take windows in hand and to hear shortcuts, said where it is asked.
const LOOKS: &str = "It learns their names, what stands in their titles and where they are, and can change nothing about them.";
const WINDOWS: &str =
    "It presses nothing in them and types nothing. It closes one as the cross in its corner does, so a program can still ask whether to save.";
const SHORTCUTS: &str = "Only these: it never sees what you type. While it is open, other programs do not get them.";

/// One thing a stack asks for.
struct Wish {
    words: String,
    /// The program it is about; else one of the stack's `requests`.
    program: Option<Wants>,
    /// Or the calls it is about.
    calls: Option<Kind>,
    /// It stays ticked unless the person takes the tick away.
    left_out: bool,
}

/// What a stack asks, while the person has not answered.
#[derive(Default)]
pub(crate) struct Asked {
    wishes: Vec<Wish>,
}

/// What `kind` lets the stack do, to finish "asks to".
fn call_words(s: &hs_engine::Session, kind: Kind) -> String {
    match kind {
        Kind::Look => "see which programs run and which windows are open".into(),
        Kind::Windows => "bring windows of other programs to the front, move, size, minimize and close them".into(),
        Kind::Shortcuts => format!("hear {} while you use other programs", shortcuts(s)),
        Kind::Own => "use its own calls, written in AutoHotkey".into(),
    }
}

/// The shortcuts its rules name: `F8, Ctrl+Alt+H and Ctrl+Alt+N`.
fn shortcuts(s: &hs_engine::Session) -> String {
    let all: Vec<String> = hs_engine::shortcuts::named(s.stack()).iter().map(ToString::to_string).collect();
    match all.split_last() {
        Some((last, before)) if !before.is_empty() => format!("{} and {last}", before.join(", ")),
        Some((last, _)) => last.clone(),
        None => "shortcuts".into(),
    }
}

/// What there is to know about that before somebody allows it: what is learned, or which file it is.
fn call_lines(ui: &mut Ui, s: &hs_engine::Session, kind: Kind, muted: Color32) {
    let words = match kind {
        Kind::Look => LOOKS.to_string(),
        Kind::Windows => WINDOWS.to_string(),
        Kind::Shortcuts => SHORTCUTS.to_string(),
        Kind::Own => calls::file(s).unwrap_or_default().display().to_string(),
    };
    ui.label(RichText::new(words).small().color(muted));
}

/// The web hosts a stack may reach, in words.
fn web(hosts: &[String]) -> String {
    if hosts.is_empty() { "make HTTP requests to any site on the internet".into() } else { format!("make HTTP requests to {}", hosts.join(", ")) }
}

/// What a program is and what it is given, for somebody who decides whether it may start.
pub(crate) fn program_lines(ui: &mut Ui, w: &Wants, home: &Path, muted: Color32, warn: Color32) {
    ui.label(RichText::new(&w.command).monospace());
    let small = |text: String| RichText::new(text).small().color(muted);
    match &w.file {
        Some(file) if w.folder == home => ui.label(small(file.display().to_string())),
        Some(file) => ui.label(small(format!("{}, working in {}", file.display(), w.folder.display()))),
        None => ui.label(small("This program is not on this computer.".into()).color(warn)),
    };
    if !w.say.is_empty() {
        ui.label(small(format!("At the start it is told: {}", w.say)));
    }
    if w.takes_orders {
        let words = "It does whatever it is told in words, and what is typed in the app decides part of that.";
        ui.label(small(words.into()).color(warn));
    }
}

impl EditorApp {
    /// The colour of a stack that works with this computer, wherever it is seen.
    pub(crate) fn tool_chip(&self, ui: &mut Ui, words: &str) -> egui::Response {
        let text = RichText::new(words).small().color(self.palette.band_text);
        ui.add(egui::Button::new(text).fill(self.palette.tool).corner_radius(8.0))
    }

    /// What the open stack asks for and has not been given.
    fn wishes(&self) -> Vec<Wish> {
        let (stack, granted) = (self.session.stack(), self.session.permissions());
        let plain = |words: String| Wish { words, program: None, calls: None, left_out: false };
        let out = self.session.may_reach_out().is_ok();
        let asks = |what: &str| stack.requests.iter().any(|r| r == what);
        let mut all = Vec::new();
        if out {
            let programs = stack.connections.iter().filter_map(|c| wants(&self.session, &c.name).ok());
            all.extend(programs.filter(|w| !w.allowed && w.file.is_some()).map(|w| Wish {
                words: format!("start {}", w.name),
                program: Some(w),
                calls: None,
                left_out: false,
            }));
            all.extend(self.call_wishes());
            if asks("files") && !granted.files {
                all.push(plain(FILES.into()));
            }
        }
        if asks("network") && !granted.network {
            all.push(plain(web(&stack.hosts)));
        }
        if asks("database") && !granted.database {
            all.push(plain("use its own database".into()));
        }
        if asks("audio") && !granted.audio {
            all.push(plain("play sounds".into()));
        }
        all
    }

    /// The calls it would use and has not been allowed.
    fn call_wishes(&self) -> Vec<Wish> {
        let one = |kind| Wish { words: call_words(&self.session, kind), program: None, calls: Some(kind), left_out: false };
        calls::wishes(&self.session).into_iter().map(one).collect()
    }

    /// The person starts to use the stack. What it asks about other programs is allowed before: a card that asks as soon
    /// as it opens would get no answer.
    pub(crate) fn start_browsing(&mut self) {
        let wishes = self.call_wishes();
        if wishes.is_empty() {
            self.run("mode.set", serde_json::json!({"mode": "browse"}));
        } else {
            self.permission_asked.wishes = wishes;
            (self.ask_permissions, self.then_browse) = (true, true);
        }
    }

    /// When a stack opens asking for access it has not been given, the person decides once: Allow grants what is
    /// ticked, Not now keeps the safe set.
    pub(crate) fn permission_prompt(&mut self, ctx: &egui::Context) {
        if !self.ask_permissions {
            return;
        }
        if self.permission_asked.wishes.is_empty() {
            self.permission_asked.wishes = self.wishes();
        }
        if self.permission_asked.wishes.is_empty() {
            self.ask_permissions = false;
            self.say_what_it_may_not();
            return;
        }
        let mut asked = std::mem::take(&mut self.permission_asked);
        let name = self.session.stack().name.clone();
        let tool = self.session.may_reach_out().is_ok();
        let (muted, warn) = (self.palette.text_muted, self.palette.action);
        let several = asked.wishes.len() > 1;
        let home = self.session.home();
        let mut decided = None;
        egui::Modal::new(egui::Id::unique("permission-request")).show(ctx, |ui| {
            ui.set_max_width(480.0);
            if tool {
                self.tool_chip(ui, "Works with this computer");
            }
            ui.heading(format!("\u{201c}{name}\u{201d} asks to"));
            egui::ScrollArea::vertical().max_height((ctx.content_rect().height() - 220.0).max(120.0)).show(ui, |ui| {
                for w in &mut asked.wishes {
                    if several {
                        let mut on = !w.left_out;
                        ui.checkbox(&mut on, &w.words);
                        w.left_out = !on;
                    } else {
                        ui.label(format!("\u{2022} {}", w.words));
                    }
                    if let Some(p) = &w.program {
                        ui.indent(&p.name, |ui| program_lines(ui, p, &home, muted, warn));
                    }
                    if let Some(kind) = w.calls {
                        ui.indent(&w.words, |ui| call_lines(ui, &self.session, kind, muted));
                    }
                }
            });
            let programs = asked.wishes.iter().any(|w| w.program.is_some());
            let own = asked.wishes.iter().any(|w| w.calls == Some(Kind::Own));
            if programs {
                ui.add_space(4.0);
                ui.label(RichText::new(format!("The programs work in the folder {}.", home.display())).small().color(muted));
            }
            ui.add_space(6.0);
            let words = if programs || own { ANYTHING } else { "Allow only stacks you trust." };
            ui.label(RichText::new(words).small().color(muted));
            let kept = if programs { " You are asked again when the program or the stack's file was changed by somebody else." } else { "" };
            ui.label(RichText::new(format!("You can change this later in File \u{203a} Permissions.{kept}")).small().color(muted));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Allow").clicked() {
                    decided = Some(true);
                }
                if ui.button("Not now").clicked() {
                    decided = Some(false);
                }
            });
        });
        let Some(allow) = decided else {
            self.permission_asked = asked;
            return;
        };
        self.ask_permissions = false;
        let ticked = |w: &&Wish| allow && !w.left_out;
        let given = |p: &str| asked.wishes.iter().filter(ticked).any(|w| w.program.is_none() && w.calls.is_none() && w.words.starts_with(p));
        let before = self.session.permissions();
        let p = Permissions {
            files: before.files || given(FILES),
            network: before.network || given("make HTTP"),
            database: before.database || given("use its own"),
            audio: before.audio || given("play sounds"),
            ..before
        };
        if p != before {
            self.session.set_permissions(p);
        }
        for w in &asked.wishes {
            let Some(program) = &w.program else { continue };
            if ticked(&w) {
                self.allow(&program.name);
            } else {
                self.session.decline_program(&program.name);
            }
        }
        let calls: Vec<Kind> = asked.wishes.iter().filter(ticked).filter_map(|w| w.calls).collect();
        // A finished program opens its first card before anybody can be asked.
        let too_early = self.player && calls.iter().any(|k| self.session.programs.calls_asked.contains(k));
        for kind in calls {
            self.allow_calls(kind);
        }
        if too_early {
            self.run("message.send", serde_json::json!({"message": "openCard"}));
        }
        if std::mem::take(&mut self.then_browse) {
            self.run("mode.set", serde_json::json!({"mode": "browse"}));
        }
        for kind in asked.wishes.iter().filter(|w| !ticked(w)).filter_map(|w| w.calls) {
            self.session.decline_calls(kind);
        }
    }

    fn allow_calls(&mut self, kind: Kind) {
        if let Err(e) = self.session.allow_calls(kind) {
            self.status = e.reason();
        }
    }

    /// Something asked about other programs, or used a call of the stack's own, and it was not allowed yet.
    pub(crate) fn calls_question(&mut self, ctx: &egui::Context) {
        if self.ask_permissions {
            return;
        }
        let Some(kind) = self.session.programs.calls_asked.first().copied() else { return };
        let stack = self.session.stack().name.clone();
        let mut decided = None;
        egui::Modal::new(egui::Id::unique("calls-question")).show(ctx, |ui| {
            ui.set_max_width(480.0);
            self.tool_chip(ui, "Works with this computer");
            ui.heading(format!("May \u{201c}{stack}\u{201d} {}?", call_words(&self.session, kind)));
            call_lines(ui, &self.session, kind, self.palette.text_muted);
            if kind == Kind::Own {
                ui.add_space(6.0);
                ui.label(RichText::new(ANYTHING).small().color(self.palette.text_muted));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Allow it for this stack").clicked() {
                    decided = Some(true);
                }
                if ui.button("Not now").clicked() {
                    decided = Some(false);
                }
            });
        });
        match decided {
            Some(true) => {
                self.status = match kind {
                    Kind::Shortcuts => format!("Allowed. From now on {} works in any program.", shortcuts(&self.session)),
                    _ => "Allowed. What asked for it just now was not done: do it once more.".into(),
                };
                self.allow_calls(kind);
            }
            Some(false) => self.session.decline_calls(kind),
            None => {}
        }
    }

    fn allow(&mut self, name: &str) {
        if let Err(e) = self.session.allow_program(name) {
            self.status = e.reason();
        }
    }

    /// A stack that would use files or programs, and is not of the kind that may, says so once: whoever made it before
    /// there were two kinds would wonder.
    fn say_what_it_may_not(&mut self) {
        let stack = self.session.stack();
        let wants = !stack.connections.is_empty() || !stack.calls.is_empty() || stack.requests.iter().any(|r| r == "files");
        if let (true, Err(e)) = (wants && !self.player, self.session.may_reach_out()) {
            self.status = format!("It asks for files or programs: {}", e.reason());
        }
    }

    /// A program that is to start and was not allowed yet: the person is asked, and what wanted it waits.
    pub(crate) fn program_question(&mut self, ctx: &egui::Context) {
        if self.ask_permissions {
            return;
        }
        let Some(name) = self.session.programs.asking().into_iter().next() else { return };
        let Ok(w) = wants(&self.session, &name) else { return };
        let stack = self.session.stack().name.clone();
        let mut decided = None;
        egui::Modal::new(egui::Id::unique("program-question")).show(ctx, |ui| {
            ui.set_max_width(480.0);
            self.tool_chip(ui, "Works with this computer");
            ui.heading(format!("May \u{201c}{stack}\u{201d} start {name}?"));
            // One is asked about: where it works is said with it.
            program_lines(ui, &w, Path::new(""), self.palette.text_muted, self.palette.action);
            ui.add_space(6.0);
            ui.label(RichText::new(ANYTHING).small().color(self.palette.text_muted));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Allow it for this stack").clicked() {
                    decided = Some(true);
                }
                if ui.button("Not now").clicked() {
                    decided = Some(false);
                }
            });
        });
        match decided {
            Some(true) => self.allow(&name),
            Some(false) => self.session.decline_program(&name),
            None => {}
        }
    }

    /// File > Permissions: what this stack may do outside itself.
    pub(crate) fn permissions_window(&mut self, ctx: &egui::Context) {
        let mut open = self.browse.permissions_open;
        if !open {
            return;
        }
        let mut p = self.session.permissions();
        let before = p;
        let out = self.session.may_reach_out();
        let programs: Vec<Wants> = self.session.stack().connections.iter().filter_map(|c| wants(&self.session, &c.name).ok()).collect();
        let hosts = web(&self.session.stack().hosts);
        let (muted, warn) = (self.palette.text_muted, self.palette.action);
        let (mut change, mut connections, home) = (None, false, self.session.home());
        let has = |k: &Kind| match k {
            Kind::Look | Kind::Windows => true,
            Kind::Shortcuts => !hs_engine::shortcuts::named(self.session.stack()).is_empty(),
            Kind::Own => calls::file(&self.session).is_some(),
        };
        let kinds: Vec<_> =
            Kind::ALL.into_iter().filter(has).map(|k| (k, call_words(&self.session, k), calls::allowed(&self.session, k))).collect();
        let mut call = None;
        egui::Window::new("Permissions").open(&mut open).collapsible(false).resizable(false).default_width(420.0).show(ctx, |ui| {
            ui.label("Allow this stack to:");
            ui.checkbox(&mut p.network, hosts);
            ui.checkbox(&mut p.database, "use its own database (data.sqlite)");
            ui.checkbox(&mut p.audio, "play sounds");
            match &out {
                Ok(()) => {
                    ui.checkbox(&mut p.files, FILES);
                    ui.label(RichText::new("Those are granted until the stack is closed.").small().color(muted));
                    ui.separator();
                    self.tool_chip(ui, "Works with this computer");
                    for (kind, words, now) in &kinds {
                        let mut on = *now;
                        if ui.checkbox(&mut on, words).changed() {
                            call = Some((*kind, on));
                        }
                        ui.indent(words, |ui| call_lines(ui, &self.session, *kind, muted));
                    }
                    ui.label(if programs.is_empty() { "It has no programs to start." } else { "Allow it to start:" });
                    for w in &programs {
                        let mut on = w.allowed;
                        if ui.add_enabled(w.file.is_some() || on, egui::Checkbox::new(&mut on, &w.name)).changed() {
                            change = Some((w.name.clone(), on));
                        }
                        ui.indent(&w.name, |ui| program_lines(ui, w, &home, muted, warn));
                    }
                    if !programs.is_empty() || kinds.iter().any(|k| k.2) {
                        let kept = "Each holds for this stack from now on, until you take the tick away, or the program or the stack's file is changed by somebody else.";
                        ui.label(RichText::new(kept).small().color(muted));
                    }
                }
                Err(_) => {
                    ui.label(RichText::new("Granted until the stack is closed.").small().color(muted));
                    ui.separator();
                    ui.label("It plays inside HyperSpace: it can use no files and start no programs.");
                    connections = ui.button("Connections\u{2026}").on_hover_text("Where it can be made one that works with this computer").clicked();
                }
            }
            ui.add_space(6.0);
            ui.label(RichText::new(ANYTHING).small().color(muted));
        });
        if p != before {
            self.session.set_permissions(p);
            self.retry_failed();
        }
        match change {
            Some((name, true)) => self.allow(&name),
            Some((name, false)) => {
                if let Err(e) = self.session.forbid_program(&name) {
                    self.status = e.reason();
                }
            }
            None => {}
        }
        match call {
            Some((kind, true)) => self.allow_calls(kind),
            Some((kind, false)) => self.session.forbid_calls(kind),
            None => {}
        }
        self.connections.open |= connections;
        self.browse.permissions_open = open;
    }

    /// In the top bar, for a stack that works with this computer: which it is, all the while.
    pub(crate) fn kind_chip(&mut self, ui: &mut Ui) {
        if !self.session.stack().works_with_computer {
            return;
        }
        let programs = &self.session.programs;
        let running = self.session.stack().connections.iter().filter_map(|c| programs.status(&c.name)).any(|s| s.state == State::Running);
        let words = if running { "Works with this computer: a program is running" } else { "Works with this computer" };
        let more = if running { " A program is running." } else { "" };
        if self.tool_chip(ui, words).on_hover_text(format!("It may start programs and use files, once you have allowed it.{more}")).clicked() {
            self.connections.open = true;
        }
    }
}

/// What the window's icon shows: two cards one over the other, in the colour of the kind of stack.
pub(crate) fn icon(tool: bool) -> egui::IconData {
    const SIDE: usize = 64;
    let front = if tool { crate::theme::TOOL } else { Color32::from_rgb(0x4D, 0x91, 0xD1) };
    let back = crate::theme::mix(front, Color32::BLACK, 0.45);
    let card = |x: usize, y: usize, left: usize, top: usize| {
        let (w, h, r) = (44usize, 34usize, 6.0f32);
        if !(left..left + w).contains(&x) || !(top..top + h).contains(&y) {
            return false;
        }
        // Round corners: how far beyond the middle of the nearest one.
        let over = |at: usize, from: usize, len: usize| {
            let p = (at - from) as f32 + 0.5;
            (r - p).max(p - (len as f32 - r)).max(0.0)
        };
        over(x, left, w).hypot(over(y, top, h)) <= r
    };
    // A plug on the front card of one that works with the computer: two pins and a round body.
    let plug = |x: usize, y: usize| {
        let (px, py) = (x as f32 - 27.5, y as f32 - 41.5);
        let body = px.hypot(py) < 8.0 && py > -4.0;
        let pins = (2.5..5.5).contains(&px.abs()) && (-12.0..-3.0).contains(&py);
        let cord = px.abs() < 1.6 && (6.0..13.0).contains(&py);
        body || pins || cord
    };
    let mut rgba = Vec::with_capacity(SIDE * SIDE * 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let c = if card(x, y, 6, 24) {
                if tool && plug(x, y) { Color32::from_rgb(0x14, 0x20, 0x2B) } else { front }
            } else if card(x, y, 14, 8) {
                back
            } else {
                Color32::TRANSPARENT
            };
            rgba.extend(c.to_array());
        }
    }
    egui::IconData { rgba, width: SIDE as u32, height: SIDE as u32 }
}

impl EditorApp {
    /// The window's own icon says which kind of stack is open.
    pub(crate) fn follow_kind(&mut self, ctx: &egui::Context) {
        let tool = self.session.stack().works_with_computer;
        if self.shown_as_tool != Some(tool) {
            self.shown_as_tool = Some(tool);
            ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(std::sync::Arc::new(icon(tool)))));
        }
    }

    /// The name a file had, and what became of it, when the kind of the stack gave it another.
    pub(crate) fn saved_under_another_name(before: Option<&Path>, now: Option<&Path>) -> Option<String> {
        let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let (before, now) = (before?, now?);
        (before != now).then(|| format!("Saved as {}. {} stays as it was.", name(now), name(before)))
    }
}
