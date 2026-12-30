//! Notes pinned to what is on the card (`hs_doc::note`): their numbered pins, the box one is written in, the list in
//! the panel, and asking an agent to do what they say.
//!
//! With the note tool (N) a click says what the note is about; Enter keeps it. A note is ticked off by the person, or
//! by taking the part of an agent's answer that does it (crate::asking).

use egui::{Align2, Area, Color32, CornerRadius, FontId, Frame, Id, Key, KeyboardShortcut, Modifiers, Order, Pos2, Rect, RichText, Sense};
use egui::{Stroke, StrokeKind, TextEdit, Ui, vec2};
use hs_doc::ask::Wish;
use hs_doc::{CardId, Note, Stack, WidgetId};
use hs_engine::Mode;
use hs_engine::cmd::note::spot;
use hs_geom::Point;
use hs_layout::CardLayout;
use serde_json::json;

use crate::app::EditorApp;
use crate::band::Band;
use crate::paint::View;
use crate::tools::Tool;

/// The side of a pin, in points.
const PIN: f32 = 22.0;
const FILL: Color32 = Color32::from_rgb(0xFF, 0xD2, 0x4D);
const EDGE: Color32 = Color32::from_rgb(0x8A, 0x67, 0x00);
const INK: Color32 = Color32::from_rgb(0x33, 0x27, 0x00);
/// How wide the box is that a note is written in.
const WIDE: f32 = 270.0;

/// A pin on the card: its lower left corner is the spot it is about.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pin {
    pub n: u32,
    pub rect: Rect,
}

/// The pin at the spot `at`.
fn pin_at(at: Pos2) -> Rect {
    Rect::from_min_size(at - vec2(0.0, PIN), vec2(PIN, PIN))
}

/// The pins of what is still to be done on `card`, as it shows: none for what is in a window that is closed, and no
/// two on top of each other. They stay in `room`, when there is no more than that to be seen.
pub(crate) fn pins(stack: &Stack, card: CardId, layout: &CardLayout, view: View, room: Option<Rect>) -> Vec<Pin> {
    let mut out: Vec<Pin> = Vec::new();
    let shows = |x: &Note| x.on.is_none_or(|id| layout.placed(id).is_some_and(|p| p.visible));
    for x in stack.open_notes(card).filter(|x| shows(x)) {
        let Some(p) = spot(stack, layout, x) else { continue };
        let mut rect = pin_at(view.pos(p.x, p.y));
        if let Some(room) = room {
            rect = rect.translate((room.min - rect.min).max(vec2(0.0, 0.0))).translate((room.max - rect.max).min(vec2(0.0, 0.0)));
        }
        while let Some(under) = out.iter().find(|o| o.rect.center().distance(rect.center()) < PIN * 0.8) {
            rect = under.rect.translate(vec2(PIN, 0.0));
        }
        out.push(Pin { n: x.n, rect });
    }
    out
}

pub(crate) fn paint_pin(painter: &egui::Painter, rect: Rect, n: u32, strength: f32) {
    let round = (rect.height() / 2.0) as u8;
    let corners = CornerRadius { nw: round, ne: round, se: round, sw: 2 };
    let of = |c: Color32| c.gamma_multiply(strength);
    painter.rect(rect, corners, of(FILL), Stroke::new(1.5, of(EDGE)), StrokeKind::Inside);
    let size = if n > 99 { 9.0 } else { rect.height() * 0.55 };
    painter.text(rect.center(), Align2::CENTER_CENTER, n, FontId::proportional(size), of(INK));
}

/// A note while its box is open.
struct Writing {
    /// Its number; none for one that is not pinned yet.
    n: Option<u32>,
    card: CardId,
    on: Option<WidgetId>,
    /// Where it goes, on the card.
    at: Point,
    text: String,
    focused: bool,
}

#[derive(Default)]
pub(crate) struct Notes {
    /// As they were drawn last.
    pins: Vec<Pin>,
    writing: Option<Writing>,
    /// Where the menu on the card was opened.
    pub poked: Option<Point>,
    /// The panel lists those that are done as well.
    done_too: bool,
}

/// What was pressed in the box of a note.
enum Act {
    Keep,
    Tick(u32, bool),
    Remove(u32),
    GiveUp,
}

fn count(n: usize) -> String {
    if n == 1 { "1 note".into() } else { format!("{n} notes") }
}

/// Numbers in words: `note 3`, `notes 3 and 4`.
pub(crate) fn numbered(all: &[u32]) -> String {
    let words: Vec<String> = all.iter().map(u32::to_string).collect();
    match words.split_last() {
        None => String::new(),
        Some((one, [])) => format!("note {one}"),
        Some((last, rest)) => format!("notes {} and {last}", rest.join(", ")),
    }
}

impl EditorApp {
    /// Whether notes are pinned and read on the canvas now: in the design and the logic, while the stack is made.
    fn notes_show(&self) -> bool {
        !self.player && self.session.mode == Mode::Edit && self.band != Band::Plan
    }

    /// What a note is about, in words.
    fn note_is_on(&self, x: &Note) -> String {
        match x.on.map(|id| self.session.stack().find_widget(id)) {
            None => "on the card".into(),
            Some(Some((_, w))) => format!("on {}", w.name),
            Some(None) => "what it was on is gone".into(),
        }
    }

    /// The pointer on a pin, or the note tool in hand: whether what is pressed there is about a note.
    pub(crate) fn note_interaction(&mut self, ui: &Ui, response: &egui::Response, view: View, layout: &CardLayout) -> bool {
        if response.secondary_clicked() {
            self.notes.poked = response.interact_pointer_pos().map(|p| view.card_point(p));
        }
        let noting = self.tool == Tool::Note;
        // What is being dragged or drawn may end on a pin.
        if !(noting || self.tool == Tool::Select) || self.drag.is_some() || self.nodes.is_some() {
            return false;
        }
        let pin_under = |p: Pos2| self.notes.pins.iter().rev().find(|x| x.rect.contains(p)).map(|x| x.n);
        if let Some(n) = response.hover_pos().and_then(pin_under)
            && self.notes.writing.is_none()
            && let Some(x) = self.session.stack().note(n)
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            response.clone().on_hover_text_at_pointer(&x.text);
        }
        let pressed = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos());
        let slipped = response.drag_started_by(egui::PointerButton::Primary);
        if let Some(n) = pressed.filter(|p| !self.on_a_handle(layout, view, *p)).and_then(pin_under) {
            if response.clicked() || slipped {
                self.open_note(n);
            }
            return true;
        }
        if noting && (response.clicked() || slipped) {
            if let Some(at) = pressed.map(|p| view.card_point(p)) {
                let on = layout.hit(at).map(|hit| self.pick(hit, false));
                self.write_note(on, at);
            }
        } else if noting && response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        noting
    }

    /// Opens a box for a new note about `on`, or the card itself, at the spot `at` of the card.
    pub(crate) fn write_note(&mut self, on: Option<WidgetId>, at: Point) {
        self.end_note();
        let card = self.session.current;
        self.notes.writing = Some(Writing { n: None, card, on, at, text: String::new(), focused: false });
    }

    /// Opens the box of note `n`, and shows what it is about.
    pub(crate) fn open_note(&mut self, n: u32) {
        self.end_note();
        let Some(x) = self.session.stack().note(n).cloned() else { return };
        if x.card != self.session.current {
            self.run("card.go", json!({"to": x.card.0}));
        }
        let writing = Writing { n: Some(n), card: x.card, on: x.on, at: Point::ZERO, text: x.text, focused: false };
        // In a window that is closed it could not be seen: picking something in it opens it.
        let closed = x.on.and_then(|id| self.session.stack().window_of(id)).is_some_and(|w| !w.shows());
        if let Some(id) = x.on.filter(|_| closed) {
            self.run("widget.select", json!({"ids": [id.0]}));
        }
        self.notes.writing = Some(writing);
    }

    /// Closes the box and keeps what was written in it; a note that says nothing is none.
    pub(crate) fn end_note(&mut self) {
        let Some(w) = self.notes.writing.take() else { return };
        let (stack, text) = (self.session.stack(), w.text.trim());
        if text.is_empty() {
            return;
        }
        match w.n {
            None => {
                // Pinned to the card when its object has gone meanwhile: what was typed is not lost.
                let on = w.on.filter(|id| stack.find_widget(*id).is_some()).map(|id| id.0);
                let made = self.run("note.pin", json!({"text": text, "on": on, "x": w.at.x, "y": w.at.y, "card": w.card.0}));
                if let Some(n) = made.and_then(|r| r["note"].as_u64()) {
                    let more = if self.tool == Tool::Note { ": click the next thing, or press V to select" } else { "" };
                    self.status = format!("Note {n} is pinned{more}");
                }
            }
            Some(n) if stack.note(n).is_some_and(|x| x.text != text) => {
                self.run("note.change", json!({"note": n, "text": text}));
            }
            Some(_) => {}
        }
    }

    /// The pins on the card and the box of the one that is open.
    pub(crate) fn notes_on_canvas(&mut self, ui: &mut Ui, view: View, area: Rect, layout: &CardLayout) {
        let here = self.notes_show();
        if self.notes.writing.as_ref().is_some_and(|w| !here || w.card != self.session.current) {
            self.end_note();
        }
        if !here {
            self.notes.pins.clear();
            return;
        }
        self.notes.pins = pins(self.session.stack(), self.session.current, layout, view, None);
        let painter = ui.painter().with_clip_rect(area);
        let open = self.notes.writing.as_ref().and_then(|w| w.n);
        for p in &self.notes.pins {
            paint_pin(&painter, p.rect, p.n, 1.0);
            if open == Some(p.n) {
                painter.rect_stroke(p.rect.expand(2.0), PIN, Stroke::new(2.0, self.palette.accent), StrokeKind::Outside);
            }
        }
        if self.tool == Tool::Note && self.notes.writing.is_none() {
            self.paint_noting(ui, &painter, view, area, layout);
        }
        self.note_box(ui, view, area, layout);
    }

    /// With the note tool in hand: what a click would be about, and the pin it would leave.
    fn paint_noting(&self, ui: &Ui, painter: &egui::Painter, view: View, area: Rect, layout: &CardLayout) {
        let Some(at) = ui.input(|i| i.pointer.hover_pos()).filter(|p| area.contains(*p)) else { return };
        if ui.ctx().layer_id_at(at).is_some_and(|l| l != ui.layer_id()) {
            return;
        }
        if let Some(p) = layout.hit(view.card_point(at)).map(|hit| self.pick(hit, false)).and_then(|id| layout.placed(id)) {
            crate::turn::paint_quad(painter, view, p.corners(), Stroke::new(3.0, FILL));
            crate::turn::paint_quad(painter, view, p.corners(), Stroke::new(1.0, EDGE));
        }
        paint_pin(painter, pin_at(at), self.session.stack().next_note(), 0.6);
    }

    fn note_box(&mut self, ui: &Ui, view: View, area: Rect, layout: &CardLayout) {
        let Some(mut w) = self.notes.writing.take() else { return };
        let stack = self.session.stack();
        let note = w.n.and_then(|n| stack.note(n)).cloned();
        if w.n.is_some() && note.is_none() {
            return;
        }
        let pin = match &note {
            None => pin_at(view.pos(w.at.x, w.at.y)),
            // One that is done has no pin, and is shown where it was.
            Some(x) => self
                .notes
                .pins
                .iter()
                .find(|p| p.n == x.n)
                .map_or_else(|| pin_at(spot(stack, layout, x).map_or(area.center(), |p| view.pos(p.x, p.y))), |p| p.rect),
        };
        let n = w.n.unwrap_or_else(|| stack.next_note());
        if note.is_none() {
            paint_pin(&ui.painter().with_clip_rect(area), pin, n, 1.0);
        }
        let about = note.as_ref().map_or_else(
            || w.on.and_then(|id| stack.find_widget(id)).map_or("on the card".into(), |(_, o)| format!("on {}", o.name)),
            |x| self.note_is_on(x),
        );
        let mut act = None;
        let shown = Area::new(Id::unique("note box")).order(Order::Foreground).fixed_pos(pin.right_top() + vec2(6.0, 0.0)).constrain_to(area).show(
            ui.ctx(),
            |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(WIDE);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("Note {n}")).strong());
                        ui.add(egui::Label::new(RichText::new(about).color(self.palette.text_muted)).truncate());
                    });
                    self.note_text(ui, &mut w, &mut act);
                    if let Some(x) = &note {
                        self.note_foot(ui, x, &mut act);
                    } else {
                        ui.horizontal(|ui| {
                            if ui.button("Pin it").clicked() {
                                act = Some(Act::Keep);
                            }
                            ui.label(RichText::new("Enter pins it, Shift+Enter starts a line").small().color(self.palette.text_muted));
                        });
                    }
                });
            },
        );
        let outside = ui.input(|i| i.pointer.primary_pressed().then(|| i.pointer.press_origin()).flatten());
        if act.is_none() && outside.is_some_and(|p| !shown.response.rect.contains(p)) {
            act = Some(Act::Keep);
        }
        self.notes.writing = Some(w);
        match act {
            None => {}
            Some(Act::Keep) => self.end_note(),
            Some(Act::GiveUp) => self.notes.writing = None,
            Some(Act::Tick(n, done)) => {
                self.end_note();
                self.tick_note(n, done);
            }
            Some(Act::Remove(n)) => {
                self.notes.writing = None;
                if self.run("note.remove", json!({"notes": [n]})).is_some() {
                    self.status = format!("Note {n} is gone. Undo brings it back");
                }
            }
        }
    }

    /// What the note says, to be typed.
    fn note_text(&self, ui: &mut Ui, w: &mut Writing, act: &mut Option<Act>) {
        let id = Id::unique(("note text", w.n, w.at.x.to_bits(), w.at.y.to_bits()));
        let edit = TextEdit::multiline(&mut w.text)
            .id(id)
            .hint_text("What should change here?")
            .desired_rows(2)
            .desired_width(f32::INFINITY)
            .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter));
        let r = ui.add(edit);
        if !w.focused {
            r.request_focus();
            w.focused = true;
            let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            let end = egui::text::CCursor::new(w.text.chars().count());
            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
            state.store(ui.ctx(), id);
            return;
        }
        // With Shift it is a new line, which the box makes itself.
        let ends = |e: &egui::Event| matches!(e, egui::Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if !modifiers.shift);
        let (enter, escape) = ui.input(|i| (i.events.iter().any(ends), i.key_pressed(Key::Escape)));
        if escape {
            *act = Some(Act::GiveUp);
        } else if enter && r.has_focus() {
            *act = Some(Act::Keep);
        }
    }

    /// Under a note that is there: who said what to it, and what can be done with it.
    fn note_foot(&self, ui: &mut Ui, x: &Note, act: &mut Option<Act>) {
        if x.by_agent {
            ui.label(RichText::new("An agent put this here.").small().color(self.palette.accent));
        }
        if !x.reply.is_empty() {
            ui.label(RichText::new("An agent says:").small().color(self.palette.accent));
            ui.label(&x.reply);
        }
        ui.horizontal(|ui| {
            let (word, hint) =
                if x.done { ("Not done yet", "Puts its pin back") } else { ("Tick it off", "It is done: its pin goes, and it stays in the list") };
            if ui.button(word).on_hover_text(hint).clicked() {
                *act = Some(Act::Tick(x.n, !x.done));
            }
            if ui.button("Take it away").clicked() {
                *act = Some(Act::Remove(x.n));
            }
        });
    }

    fn tick_note(&mut self, n: u32, done: bool) {
        if self.run("note.change", json!({"note": n, "done": done})).is_some() {
            self.status = if done { format!("Note {n} is ticked off") } else { format!("Note {n} is to be done again") };
        }
    }

    /// A line for each of `notes`: ticked off or not, its number, what it says.
    fn note_lines(&mut self, ui: &mut Ui, notes: &[Note], with_object: bool) {
        for x in notes {
            ui.push_id(("note line", x.n), |ui| {
                ui.horizontal(|ui| {
                    let mut done = x.done;
                    let hint = if done { "Not done yet" } else { "Tick it off" };
                    if ui.checkbox(&mut done, "").on_hover_text(hint).changed() {
                        self.tick_note(x.n, done);
                    }
                    let (at, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                    paint_pin(ui.painter(), at, x.n, if x.done { 0.4 } else { 1.0 });
                    let first = x.text.lines().next().unwrap_or_default();
                    let ink = if x.done { self.palette.text_muted } else { self.palette.text };
                    let r = ui.add(egui::Button::new(RichText::new(first).color(ink)).frame(false).truncate());
                    if r.on_hover_text(format!("{}\n({})", x.text, self.note_is_on(x))).clicked() {
                        self.open_note(x.n);
                    }
                });
                let gone = x.on.is_some_and(|id| self.session.stack().find_widget(id).is_none());
                if gone && with_object {
                    ui.label(RichText::new("What it was on is gone.").small().color(self.palette.text_muted));
                }
                if !x.reply.is_empty() && !x.done {
                    let says = RichText::new(format!("An agent says: {}", x.reply)).small().color(self.palette.accent);
                    ui.indent("reply", |ui| ui.label(says));
                }
            });
        }
    }

    /// In the panel of an object: what is still to be done about it, and about what is in it.
    pub(crate) fn note_rows(&mut self, ui: &mut Ui, id: WidgetId) {
        let stack = self.session.stack();
        let Some((_, w)) = stack.find_widget(id).filter(|_| !stack.notes.is_empty()) else { return };
        let mine: Vec<Note> =
            stack.open_notes(self.session.current).filter(|x| x.on.is_some_and(|on| on == id || w.find(on).is_some())).cloned().collect();
        self.note_lines(ui, &mine, false);
    }

    /// Pins a note to `id` from its panel: there is no spot that was clicked.
    pub(crate) fn note_about(&mut self, id: WidgetId) {
        let at = self.layout().and_then(|l| l.placed(id)).map(|p| p.transform * p.rect.origin());
        self.write_note(Some(id), at.unwrap_or_default());
    }

    /// In the panel of the card: its notes, and handing them to an agent. A + while there are none.
    pub(crate) fn notes_section(&mut self, ui: &mut Ui) {
        let stack = self.session.stack();
        let here: Vec<Note> = stack.notes.iter().filter(|x| x.card == self.session.current).cloned().collect();
        let open = here.iter().filter(|x| !x.done).count();
        let everywhere = stack.notes.iter().filter(|x| !x.done).count();
        let asked = stack.asks.iter().any(|a| a.wish == Wish::Notes);
        if here.is_empty() && everywhere == 0 && !asked {
            ui.add_space(4.0);
            if ui.small_button("+ Note").on_hover_text("Click something on the card and say what should change about it (N)").clicked() {
                self.take_note_tool();
            }
            return;
        }
        let summary = if open == 0 { "nothing to do".to_string() } else { format!("{open} to do") };
        self.section(ui, "notes", "Notes", &summary, true, |app, ui| app.notes_list(ui, &here, everywhere));
    }

    pub(crate) fn take_note_tool(&mut self) {
        self.tool = Tool::Note;
        self.status = "Click what you want to say something about".into();
    }

    fn notes_list(&mut self, ui: &mut Ui, here: &[Note], everywhere: usize) {
        let (done, open): (Vec<Note>, Vec<Note>) = here.iter().cloned().partition(|x| x.done);
        self.note_lines(ui, &open, true);
        if !done.is_empty() {
            ui.horizontal(|ui| {
                ui.toggle_value(&mut self.notes.done_too, RichText::new(format!("{} done", done.len())).small());
                let gone = "Takes those that are done off the list for good. Undo brings them back";
                if self.notes.done_too && ui.small_button("Take them away").on_hover_text(gone).clicked() {
                    self.run("note.remove", json!({"notes": done.iter().map(|x| x.n).collect::<Vec<_>>()}));
                }
            });
            if self.notes.done_too {
                self.note_lines(ui, &done, false);
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.small_button("+ Note").on_hover_text("Click something on the card and say what should change about it (N)").clicked() {
                self.take_note_tool();
            }
            let hint = "Gives an agent the notes and pictures of the card. Its answer has a part for each note, and does nothing until you take it";
            let label = Wish::Notes.label();
            if !open.is_empty() && ui.button(label).on_hover_text(hint).clicked() {
                self.ask(Wish::Notes, false);
            }
            if everywhere > open.len() {
                let all = if open.is_empty() {
                    format!("{label}: {} on other cards", count(everywhere))
                } else {
                    format!("All cards: {}", count(everywhere))
                };
                if ui.button(all).on_hover_text(hint).clicked() {
                    self.ask(Wish::Notes, true);
                }
            }
        });
        self.asks_list(ui, Some(Wish::Notes));
    }

    /// In the menu on the card: a note about what was clicked.
    pub(crate) fn menu_note(&mut self, ui: &mut Ui) {
        if !ui.button("Pin a note…            N").on_hover_text("Say what should change here").clicked() {
            return;
        }
        let picked = match self.session.selection.as_slice() {
            [one] => Some(*one),
            _ => None,
        };
        let at = self.notes.poked;
        ui.close();
        match (picked, at) {
            (Some(id), None) => self.note_about(id),
            (on, at) => self.write_note(on, at.unwrap_or_default()),
        }
    }
}
