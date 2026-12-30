//! The panel in the logic layer: a folding section for each group or object of the card that does
//! something, then the card's own logic, its background's and the stack's; with a switch for each
//! and one for the whole card. What is selected on the card is open; the rest is a line each, which
//! says what is in it.

use std::collections::{BTreeMap, BTreeSet};

use egui::{Align, Color32, FontId, Rect, RichText, Stroke, Ui, vec2};
use hs_doc::{CardId, Logic, Owner, Rule, Silence, WidgetId};
use hs_engine::Mode;
use hs_engine::cmd::browse::logic_of;
use hs_engine::cmd::switch::{Holds, Listed, listed, silence_words};
use hs_layout::CardLayout;
use serde_json::{Value, json};

use crate::app::{EditorApp, Layer};
use crate::paint::View;
use crate::sections::{Title, add_menu, adds};

/// How much of a title's right end its switch takes.
const SWITCH: f32 = 24.0;

/// What is typed about one object: its rules, its script, and a sentence to make a rule of.
#[derive(Default)]
pub(crate) struct Typed {
    pub rules: Vec<Rule>,
    pub script: String,
    pub english: String,
    /// The rules shown in the language, by their place.
    pub written: BTreeMap<usize, crate::logic::Written>,
}

/// A section whose title was clicked: open it or fold it, and the object it is about.
struct Turn {
    key: String,
    open: bool,
    object: Option<WidgetId>,
}

#[derive(Default)]
pub(crate) struct LogicPanel {
    /// The card and the session revision `typed` is of.
    loaded: Option<(CardId, u64)>,
    typed: BTreeMap<String, Typed>,
    /// Sentences not added yet.
    sentences: BTreeMap<String, String>,
    /// Sections opened (true) or folded by hand; any other is open while its object is selected.
    open: BTreeMap<String, bool>,
    /// The selection the sections were last brought in line with.
    followed: Vec<WidgetId>,
    /// The section to bring into sight.
    bring: Option<String>,
    turn: Option<Turn>,
    /// What a + has opened and nothing is set in yet.
    pub(crate) asked: BTreeSet<String>,
    /// The object whose section the pointer is on.
    pointed: Option<WidgetId>,
    /// The search for something to do, while it is open.
    pub(crate) finder: Option<crate::finder::Finder>,
    /// The object, rule and action whose first field takes the keys next.
    pub(crate) keys: Option<(String, usize, usize)>,
    /// The rules of this card that are shown in the language: the object and the rule's place.
    pub(crate) written: BTreeSet<(String, usize)>,
}

/// What some logic holds, in a few words.
fn summary(holds: Holds, only: Option<&Rule>) -> String {
    if holds.waiting > 0 {
        return format!("{} waiting for you", holds.waiting);
    }
    if let (1, Some(rule)) = (holds.things(), only) {
        return crate::logic::in_words(rule);
    }
    let count = |n: usize, one: &str| (n > 0).then(|| if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") });
    let all: Vec<String> =
        [count(holds.rules, "rule"), count(holds.formulas, "formula"), holds.script.then(|| "a script".to_string())].into_iter().flatten().collect();
    if all.is_empty() { "nothing yet".into() } else { all.join(", ") }
}

/// [`summary`] of one object's own.
pub(crate) fn logic_summary(l: &Logic) -> String {
    if l.off { "switched off".into() } else { summary(Holds::of(l), l.rules.first()) }
}

/// Whether there is something to show about `l` that is not selected.
fn busy(l: &Listed) -> bool {
    l.all().things() > 0 || l.off || l.parts.iter().any(|p| p.off)
}

impl EditorApp {
    /// Opens the section of `target`, as `logic.set` names it.
    pub(crate) fn show_logic_of(&mut self, target: &Value) {
        let key = if target.get("card").is_some() { json!("card") } else { target.clone() };
        self.logic.open.insert(key.to_string(), true);
    }

    /// The logic layer's panel.
    pub(crate) fn logic_panel(&mut self, ui: &mut Ui) {
        let stack = self.session.stack();
        let Some(card) = stack.card(self.session.current) else { return };
        let (id, background) = (card.id, card.background);
        let on_background = self.layer == Layer::Background;
        let owner = if on_background { Owner::Background(background) } else { Owner::Card(id) };
        let (name, off) = if on_background {
            stack.background(background).map_or((String::new(), false), |b| (b.name.clone(), b.logic.off))
        } else {
            (card.name.clone(), card.logic.off)
        };
        let all = listed(stack, owner);
        self.load_logic(id);
        self.follow_selection(&all);
        self.logic.pointed = None;
        // Its section was folded, or is gone.
        if self.logic.finder.as_mut().is_some_and(|f| !std::mem::take(&mut f.seen)) {
            self.logic.finder = None;
        }

        let page = if on_background { "background" } else { "card" };
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let what = if on_background { "everything on this background, on every card that has it" } else { "everything on this card" };
                self.switch(ui, &json!(page), off, what, if off { "off" } else { "on" });
                ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| self.band_heading(ui, &format!("Logic of {name}")));
            });
        });
        if off {
            let say = if on_background {
                "Switched off: nothing on this background runs. The cards on it and the stack go on."
            } else {
                "Switched off: nothing on this card runs. Its background and the stack go on."
            };
            ui.label(RichText::new(say).color(self.palette.action));
        }
        let shown = |app: &EditorApp, l: &Listed| {
            busy(l) || app.session.selection.iter().any(|s| l.has(*s)) || app.logic.open.get(&json!(l.id.0).to_string()) == Some(&true)
        };
        let (here, rest): (Vec<&Listed>, Vec<&Listed>) = all.iter().partition(|l| shown(self, l));
        if here.is_empty() {
            let say = if all.is_empty() {
                "Draw something in the design first; then say here what it does."
            } else {
                "Click an object on the card to say here what it does."
            };
            ui.label(RichText::new(say).color(self.palette.text_muted));
        }
        for l in here {
            self.object_logic(ui, l);
        }
        if !rest.is_empty() {
            ui.add_space(4.0);
            add_menu(ui, "Object", "Say what another object does. Or click it on the card", |ui| {
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for l in rest {
                        if ui.button(&l.name).clicked() {
                            self.logic.turn = Some(Turn { key: json!(l.id.0).to_string(), open: true, object: Some(l.id) });
                            ui.close();
                        }
                    }
                });
            });
        }
        ui.add_space(8.0);
        if !on_background {
            self.page_logic(ui, "card", "The card itself", "on openCard\n  put 0 into field \"Score\"\nend openCard", 0);
        }
        let objects = if on_background { 0 } else { listed(self.session.stack(), Owner::Background(background)).iter().filter(|l| busy(l)).count() };
        let title = if on_background { "The background itself" } else { "Its background" };
        self.page_logic(ui, "background", title, "on nextStep\n  go to the next card\nend nextStep", objects);
        self.page_logic(ui, "stack", "The whole stack", "on startUp\n  go to the first card\nend startUp", 0);
        ui.add_space(8.0);
        let n = self.session.stack().connections.len();
        if n > 0 {
            let words = if n == 1 { "It can start 1 program.".to_string() } else { format!("It can start {n} programs.") };
            ui.label(RichText::new(words).color(self.palette.text_muted));
        }
        // The same window as in the File menu: here is where somebody thinks of it.
        if adds(ui, &[("Connection", "A program on this computer: start it, tell it things, hear what it says")]).is_some() {
            self.connections.open = true;
        }
    }

    /// Takes what is typed anew from the stack when it has changed, but not from under the hands of
    /// somebody who is typing.
    fn load_logic(&mut self, card: CardId) {
        let now = (card, self.session.revision());
        let same_card = self.logic.loaded.is_some_and(|(c, _)| c == card);
        if self.logic.loaded == Some(now) || (self.inspector.held() && same_card) {
            return;
        }
        if !same_card {
            self.logic.asked.clear();
            self.logic.sentences.clear();
            self.logic.written.clear();
            self.logic.finder = None;
        }
        self.logic.typed.clear();
        self.logic.loaded = Some(now);
    }

    /// Forgets what is typed and not kept (Esc).
    pub(crate) fn forget_typed_logic(&mut self) {
        self.logic.loaded = None;
    }

    /// What has just been selected on the card opens, and comes into sight.
    fn follow_selection(&mut self, all: &[Listed]) {
        let now = &self.session.selection;
        if *now == self.logic.followed {
            return;
        }
        if now.is_empty() && self.session.mode == Mode::Browse {
            // Using the stack selects nothing: what was being worked on stays open, to be seen at work.
            for l in all.iter().filter(|l| self.logic.followed.iter().any(|id| l.has(*id))) {
                self.logic.open.entry(json!(l.id.0).to_string()).or_insert(true);
            }
        }
        for l in all.iter().filter(|l| now.iter().any(|id| l.has(*id))) {
            for id in std::iter::once(l.id).chain(l.parts.iter().map(|p| p.id).filter(|p| now.contains(p))) {
                let key = json!(id.0).to_string();
                if self.logic.open.get(&key) == Some(&false) {
                    self.logic.open.remove(&key);
                }
            }
        }
        self.logic.bring = now.first().map(|id| json!(id.0).to_string());
        self.logic.followed.clone_from(now);
    }

    /// Opens or folds the section whose title was clicked, once nothing is being typed. Opening one
    /// selects its object; the others stay as they are, so that nothing moves under the pointer.
    pub(crate) fn turn_logic(&mut self, ctx: &egui::Context, typing: bool) {
        if self.logic.turn.is_none() {
            return;
        }
        ctx.request_repaint();
        if typing {
            return;
        }
        let Some(turn) = self.logic.turn.take() else { return };
        if let Some(id) = turn.object.filter(|_| turn.open) {
            let stack = self.session.stack();
            let all: Vec<Listed> = stack.find_widget(id).map(|(owner, _)| listed(stack, owner)).unwrap_or_default();
            for l in all.iter().filter(|l| self.session.selection.iter().any(|s| l.has(*s))) {
                self.logic.open.entry(json!(l.id.0).to_string()).or_insert(true);
            }
            if self.session.mode == Mode::Edit {
                self.run("widget.select", json!({"ids": [id.0]}));
                self.logic.followed.clone_from(&self.session.selection);
            }
        }
        self.logic.open.insert(turn.key, turn.open);
    }

    /// The switch of `target`; `what` says what it covers, `word` stands beside it.
    fn switch(&mut self, ui: &mut Ui, target: &Value, off: bool, what: &str, word: &str) {
        let mut on = !off;
        let hint = if on { format!("Switch off {what}. Nothing is lost") } else { format!("Switch {what} on again") };
        let r = ui.add(egui::Checkbox::new(&mut on, word)).on_hover_text(hint);
        #[cfg(test)]
        self.lights.buttons.push((format!("switch {target}"), r.rect));
        if r.changed() {
            self.run("logic.switch", json!({"target": target, "on": on}));
        }
    }

    /// The bar of one section, with its switch when it has one; whether the section is open.
    fn logic_title(&mut self, ui: &mut Ui, target: &Value, title: &Title<'_>, off: Option<bool>, object: Option<WidgetId>) -> bool {
        let key = target.to_string();
        let r = title.show(ui, &self.palette);
        #[cfg(test)]
        self.lights.buttons.push((format!("title {target}"), r.rect));
        if r.hovered() {
            self.logic.pointed = object;
        }
        if self.logic.bring.as_ref() == Some(&key) {
            self.logic.bring = None;
            r.scroll_to_me(Some(Align::TOP));
        }
        let open = title.open.unwrap_or(false);
        if r.clicked() {
            self.logic.turn = Some(Turn { key, open: !open, object });
        }
        if let Some(off) = off {
            let at = Rect::from_center_size(r.rect.right_center() - vec2(SWITCH / 2.0 + 2.0, 0.0), vec2(18.0, 18.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(at), |ui| {
                self.switch(ui, target, off, if object.is_some() { "it and everything in it" } else { "this" }, "")
            });
        }
        open
    }

    /// The section of one object, or of a part of one.
    fn object_logic(&mut self, ui: &mut Ui, l: &Listed) {
        let target = json!(l.id.0);
        let selected = self.session.selection.iter().any(|id| l.has(*id));
        let open = self.logic.open.get(&target.to_string()).copied().unwrap_or(selected);
        let stack = self.session.stack();
        let silent = silence_words(stack, l.id);
        let whole = matches!(stack.switched_off_by(l.id), Some(Silence::Page(_)));
        let own = stack.find_widget(l.id).map(|(_, w)| w.logic.clone()).unwrap_or_default();
        let should = stack.find_widget(l.id).map(|(_, w)| w.plan.behaviour.clone()).unwrap_or_default();
        let all = l.all();
        let said = if l.off {
            "switched off".into()
        } else if all.things() == l.holds.things() {
            logic_summary(&own)
        } else {
            summary(all, None)
        };
        let title = Title { text: &l.name, summary: &said, open: Some(open), dim: silent.is_some(), room: SWITCH, colour: Some(self.palette.logic) };
        if !self.logic_title(ui, &target, &title, Some(l.off), Some(l.id)) {
            return;
        }
        self.body(ui, &target, |app, ui| {
            if !should.is_empty() {
                let text = RichText::new(format!("The plan: {should}")).color(app.palette.plan);
                ui.label(text).on_hover_text("What was written about it in the planning layer");
            }
            // A whole card that is off says so at the top.
            if let Some(by) = silent.filter(|_| !l.off && !whole) {
                ui.label(RichText::new(format!("Switched off together with {by}.")).color(app.palette.text_muted));
            }
            let picked = |p: &Listed| app.session.selection.contains(&p.id) || app.logic.open.get(&json!(p.id.0).to_string()) == Some(&true);
            let parts: Vec<&Listed> = l.parts.iter().filter(|p| (busy(p) && !p.follows) || picked(p)).collect();
            if l.follows {
                app.follows_note(ui, l.id);
            } else if l.holds.things() > 0 || !parts.iter().any(|p| app.session.selection.contains(&p.id)) {
                // Its own, unless there is none and it is a part that was picked.
                app.formula_rows(ui, l.id);
                app.logic_body(ui, &target, Some(l.id), "on mouseUp\n  go next card\nend mouseUp");
            }
            for p in parts {
                app.object_logic(ui, p);
            }
        });
    }

    /// What a section holds, set in a little beside a line in the layer's colour.
    fn body(&mut self, ui: &mut Ui, target: &Value, add: impl FnOnce(&mut EditorApp, &mut Ui)) {
        let inner = egui::Frame::new()
            .inner_margin(egui::Margin { left: 10, right: 0, top: 4, bottom: 8 })
            .show(ui, |ui| ui.push_id(("logic", target.to_string()), |ui| add(self, ui)));
        let r = inner.response.rect;
        let x = r.left() + 2.0;
        ui.painter()
            .line_segment([egui::pos2(x, r.top()), egui::pos2(x, r.bottom() - 4.0)], Stroke::new(1.0, self.palette.logic.gamma_multiply(0.5)));
    }

    /// Where the logic of a copy of a component is.
    fn follows_note(&mut self, ui: &mut Ui, id: WidgetId) {
        let stack = self.session.stack();
        let of = stack.find_widget(id).and_then(|(_, w)| w.instance_of).and_then(|c| stack.components.get(&c)).map(|c| (c.name.clone(), c.main));
        let (name, main) = match of {
            Some((name, main)) => (format!("\u{201c}{name}\u{201d}"), Some(main)),
            None => ("the component it is part of".into(), None),
        };
        ui.label(RichText::new(format!("A copy of {name}: it does what the component does. The switch is its own.")).color(self.palette.text_muted));
        if let Some(main) = main
            && ui.small_button("Go to the component").on_hover_text("What is changed there changes for every copy").clicked()
        {
            self.go_to_widget(main);
        }
    }

    /// The section of the card, its background or the stack: its own logic, not that of its objects.
    fn page_logic(&mut self, ui: &mut Ui, page: &str, text: &str, hint: &str, objects: usize) {
        let target = json!(page);
        let logic = logic_of(self.session.stack(), self.logic_target(&target)).cloned().unwrap_or_default();
        // With nothing selected, what there is to see here is the card's.
        let at_first = page == "card" && self.session.selection.is_empty() && !logic.says_nothing();
        let open = self.logic.open.get(&target.to_string()).copied().unwrap_or(at_first);
        // The card's switch is at the top: it is for everything on the card.
        let own = (page == "stack" || (page == "background" && self.layer == Layer::Card)).then_some(logic.off);
        let mut said = if logic.off && own.is_none() { "switched off".into() } else { logic_summary(&logic) };
        // "The card itself: opens", rather than the card twice.
        if let Some(rest) = said.strip_prefix("the card ").filter(|_| page == "card") {
            said = rest.to_string();
        }
        if objects > 0 && !logic.off {
            let n = if objects == 1 { "1 object".to_string() } else { format!("{objects} objects") };
            said = if logic.says_nothing() { n } else { format!("{said}, {n}") };
        }
        let room = if own.is_some() { SWITCH } else { 0.0 };
        let title = Title { text, summary: &said, open: Some(open), dim: logic.off, room, colour: None };
        if !self.logic_title(ui, &target, &title, own, None) {
            return;
        }
        self.body(ui, &target, |app, ui| {
            if objects > 0 {
                let n = if objects == 1 { "1 object on it does".to_string() } else { format!("{objects} objects on it do") };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{n} something.")).color(app.palette.text_muted));
                    if ui.small_button("Show").on_hover_text("Work on the background, which every card that has it shares").clicked() {
                        app.layer = Layer::Background;
                        app.logic.open.clear();
                    }
                });
            }
            app.logic_body(ui, &target, None, hint);
        });
    }

    /// The rules of `target` and, when it has one or it was asked for, its script.
    fn logic_body(&mut self, ui: &mut Ui, target: &Value, object: Option<WidgetId>, hint: &str) {
        let key = target.to_string();
        let mut typed = self.logic.typed.remove(&key).unwrap_or_else(|| {
            let logic = logic_of(self.session.stack(), self.logic_target(target)).cloned().unwrap_or_default();
            Typed {
                rules: logic.rules,
                script: logic.script,
                english: self.logic.sentences.get(&key).cloned().unwrap_or_default(),
                written: BTreeMap::new(),
            }
        });
        let asked = format!("script of {target}");
        let unwritten = typed.script.trim().is_empty() && !self.logic.asked.contains(&asked);
        self.rules_editor(ui, target.clone(), &mut typed, |app, ui| {
            if let Some(id) = object {
                app.add_formula(ui, id);
            }
            let say = "The same in HyperSpace's own language, for what rules cannot say";
            if unwritten && adds(ui, &[("Script", say)]).is_some() {
                app.logic.asked.insert(asked);
            }
        });
        if !unwritten {
            ui.label("Script");
            // Above the box, where a long script does not push them out of sight.
            self.handler_buttons(ui, target);
            let edit = egui::TextEdit::multiline(&mut typed.script).code_editor().desired_rows(6).desired_width(f32::INFINITY).hint_text(hint);
            if ui.add(edit).lost_focus() {
                // Through logic.set, which refuses a script that does not parse (shown in the status bar).
                self.run("logic.set", json!({"target": target, "script": typed.script}));
            }
        }
        if typed.english.is_empty() {
            self.logic.sentences.remove(&key);
        } else {
            self.logic.sentences.insert(key.clone(), typed.english.clone());
        }
        self.logic.typed.insert(key, typed);
    }

    /// On the card: how much each object does, at its corner, and which one the panel points at.
    pub(crate) fn paint_logic(&self, painter: &egui::Painter, view: View, layout: &CardLayout) {
        let stack = self.session.stack();
        let Some(card) = stack.card(self.session.current) else { return };
        let owner = if self.layer == Layer::Background { Owner::Background(card.background) } else { Owner::Card(card.id) };
        for l in listed(stack, owner).iter().filter(|l| busy(l)) {
            let Some(p) = layout.placed(l.id).filter(|p| p.visible) else { continue };
            let (all, b) = (l.all(), p.bounds());
            let silent = stack.switched_off_by(l.id).is_some();
            tag(painter, view.pos(b.x0, b.y0), all, silent, &self.palette);
        }
        if let Some(p) = self.logic.pointed.and_then(|id| layout.placed(id)) {
            crate::turn::paint_quad(painter, view, p.corners(), Stroke::new(2.5, self.palette.logic));
        }
    }
}

/// How many things something does, on the logic layer's colour; grey when it is switched off, with
/// a ring when an agent's proposal waits in it.
fn tag(painter: &egui::Painter, at: egui::Pos2, holds: Holds, silent: bool, p: &crate::theme::Palette) {
    let fill = if silent { Color32::from_rgb(0x8A, 0x94, 0xA0) } else { p.logic };
    let ring = if holds.waiting > 0 { Stroke::new(2.5, p.accent) } else { Stroke::new(1.0, Color32::WHITE) };
    painter.circle(at, 9.0, fill, ring);
    let text = if silent { "off".to_string() } else { holds.things().to_string() };
    let size = if text.len() > 2 { 8.5 } else { 11.0 };
    painter.text(at, egui::Align2::CENTER_CENTER, text, FontId::proportional(size), p.band_text);
}
