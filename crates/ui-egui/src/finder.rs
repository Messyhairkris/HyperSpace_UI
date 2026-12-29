//! *Do something*: the search in the logic list. A word or two finds what a rule can do
//! ([`hs_engine::deeds`]), also by the names of this stack's cards, objects and sounds; the arrow keys and
//! Enter pick, or a click; Esc closes it.

use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Key, Modifiers, Response, RichText, Role, Sense, Stroke, TextStyle, Ui, WidgetInfo, vec2};
use hs_doc::Action;
use hs_engine::Session;
use hs_engine::deeds::{Deed, deeds};
use hs_runtime::find::{Entry, Hit, find};

use crate::sections::line;
use crate::theme::Palette;

/// Where what is picked goes: the object, as `logic.set` names it; which of its rules, one more than there are
/// for a new one; and the action it takes the place of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Slot {
    pub target: String,
    pub rule: usize,
    pub instead_of: Option<usize>,
}

pub(crate) struct Finder {
    pub slot: Slot,
    all: Vec<Deed>,
    /// Their names and other words, as the search takes them.
    entries: Vec<Entry>,
    /// How many of them every stack has: what is listed before anything is typed.
    everywhere: usize,
    typed: String,
    hits: Vec<Hit>,
    /// Which of the hits Enter picks.
    at: usize,
    /// Not drawn yet: it takes the keys, and the click that opened it does not close it.
    fresh: bool,
    /// Whether it was drawn since the panel last asked.
    pub seen: bool,
    /// Something was picked: there is nothing more to look for.
    pub picked: bool,
}

/// What came of drawing it.
pub(crate) enum Found {
    Nothing,
    Close,
    Pick(Action),
}

impl Finder {
    pub(crate) fn new(session: &Session, slot: Slot, on_object: bool, typed: &str) -> Finder {
        let (all, everywhere) = deeds(session, on_object);
        let entries = all.iter().map(|d| d.entry.clone()).collect();
        let mut f = Finder { slot, all, entries, everywhere, typed: typed.into(), hits: Vec::new(), at: 0, fresh: true, seen: true, picked: false };
        f.search();
        f
    }

    fn searching(&self) -> bool {
        !self.typed.trim().is_empty()
    }

    fn search(&mut self) {
        let all = self.searching();
        self.hits = find(&self.entries, &self.typed).into_iter().filter(|h| all || h.index < self.everywhere).collect();
        self.at = 0;
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, p: &Palette) -> Found {
        self.seen = true;
        let id = egui::Id::unique("what a rule can do");
        // Before the box sees them: an arrow would move its cursor, and Enter leave it.
        let (mut down, mut up, mut enter) = (false, false, false);
        if ui.memory(|m| m.has_focus(id)) {
            ui.input_mut(|i| {
                down = i.consume_key(Modifiers::NONE, Key::ArrowDown);
                up = i.consume_key(Modifiers::NONE, Key::ArrowUp);
                enter = i.consume_key(Modifiers::NONE, Key::Enter);
            });
        }
        let last = self.hits.len().saturating_sub(1);
        if down {
            self.at = (self.at + 1).min(last);
        }
        if up {
            self.at = self.at.saturating_sub(1);
        }
        let mut picked = enter.then_some(self.at);
        let mut close = false;
        let frame = egui::Frame::new().fill(p.sunken).stroke(Stroke::new(1.0, p.border)).corner_radius(4.0).inner_margin(6.0);
        let shown = frame.show(ui, |ui| {
            let search = egui::TextEdit::singleline(&mut self.typed).id(id).hint_text("Search: show, wait, sound, a name ...");
            let r = ui.add(search.desired_width(f32::INFINITY));
            if self.fresh {
                r.request_focus();
            }
            if r.changed() {
                self.search();
            }
            close = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape));
            if self.hits.is_empty() {
                let say = "Nothing by those words. Say the whole rule in the box at the top, or write a script.";
                ui.label(RichText::new(say).color(p.text_muted));
                return;
            }
            picked = picked.or_else(|| self.list(ui, p, down || up));
            if let Some(d) = self.hits.get(self.at).map(|h| &self.all[h.index]) {
                ui.label(RichText::new(&d.says).color(p.text_muted));
            }
        });
        let rect = shown.response.rect;
        let elsewhere = ui.input(|i| i.pointer.any_click() && i.pointer.interact_pos().is_some_and(|at| !rect.contains(at)));
        if std::mem::take(&mut self.fresh) {
            // Under a long list of actions it would open out of sight.
            shown.response.scroll_to_me(None);
        } else if elsewhere {
            close = true;
        }
        match picked.and_then(|n| self.hits.get(n)) {
            Some(hit) => Found::Pick(self.all[hit.index].action.clone()),
            None if close => Found::Close,
            None => Found::Nothing,
        }
    }

    /// The hits, a line each; the one clicked. `follow`: the keys have moved, so the line they are at comes
    /// into sight.
    fn list(&mut self, ui: &mut Ui, p: &Palette, follow: bool) -> Option<usize> {
        let mut picked = None;
        let searching = self.searching();
        let moved = ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
        let mut at = self.at;
        egui::ScrollArea::vertical().id_salt("found").max_height(236.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut group = "";
            for (n, hit) in self.hits.iter().enumerate() {
                let entry = &self.all[hit.index].entry;
                if !searching && entry.group != group {
                    group = &entry.group;
                    ui.add_space(4.0);
                    ui.label(RichText::new(group).small().color(p.text_muted));
                }
                let r = choice(ui, entry, hit, n == self.at, searching, p);
                if r.clicked() {
                    picked = Some(n);
                }
                // The pointer points only when it moves: the list may scroll under it.
                if r.hovered() && moved {
                    at = n;
                }
                if follow && n == self.at {
                    r.scroll_to_me(None);
                }
            }
        });
        self.at = at;
        picked
    }
}

/// One line of the list, with the letters that were typed underlined; and its group, when they are mixed.
fn choice(ui: &mut Ui, entry: &Entry, hit: &Hit, on: bool, mixed: bool, p: &Palette) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::MenuItem, true, on, &entry.name));
    if on || r.hovered() {
        ui.painter().rect_filled(rect, 3.0, if on { p.selected } else { p.hover });
    }
    let font = TextStyle::Body.resolve(ui.style());
    let mut job = LayoutJob::default();
    let mut from = 0;
    let mut put = |from: usize, to: usize, marked: bool| {
        if let Some(text) = entry.name.get(from..to).filter(|t| !t.is_empty()) {
            let underline = if marked { Stroke::new(1.5, p.accent) } else { Stroke::NONE };
            job.append(text, 0.0, TextFormat { font_id: font.clone(), color: p.text, underline, valign: Align::Center, ..TextFormat::default() });
        }
    };
    for (start, end) in &hit.marks {
        put(from, *start, false);
        put(*start, *end, true);
        from = *end;
    }
    put(from, entry.name.len(), false);
    let inside = rect.shrink2(vec2(6.0, 0.0));
    let group = if mixed { 64.0 } else { 0.0 };
    line(ui, job, inside.with_max_x(inside.right() - group), false, p.text);
    if mixed {
        line(ui, RichText::new(&entry.group).small(), inside.with_min_x(inside.right() - group + 6.0), true, p.text_muted);
    }
    r
}
