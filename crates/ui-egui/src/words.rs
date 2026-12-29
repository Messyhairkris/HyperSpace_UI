//! The words and colours of an object, where a person looks for them: on the card, by
//! double-clicking the words and typing; and in the inspector, right under its name, also when they
//! are parts of a group, as a button made of shapes is.

use egui::{Align, Color32, Key, Ui, Vec2};
use hs_doc::{Color, Role, Stack, TextAlign, Widget, WidgetId, WidgetKind};
use hs_engine::Mode;
use hs_layout::CardLayout;
use serde_json::{Value, json};

use crate::app::EditorApp;
use crate::paint::{self, View, color, doc_color};
use crate::sections::row;

/// The most parts of one group shown in the inspector; the others are a double-click away.
const PARTS: usize = 8;

/// Words being typed on the card in Edit mode.
pub(crate) struct Typing {
    /// Whose words, and in which of its props.
    id: WidgetId,
    prop: &'static str,
    /// The object that shows them.
    shown: WidgetId,
    text: String,
    /// Enter starts a new line, as in a paragraph; otherwise it is done.
    lines: bool,
    focused: bool,
}

/// A colour being picked in the inspector, taken when the mouse button is let go.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Swatch {
    id: WidgetId,
    style: &'static str,
    value: Color32,
}

/// The prop with the words an object of this kind shows.
fn prop_of(kind: WidgetKind) -> Option<&'static str> {
    match kind {
        WidgetKind::Button | WidgetKind::Checkbox => Some("label"),
        WidgetKind::Text | WidgetKind::Field => Some("text"),
        _ => None,
    }
}

/// Whose words the object `shown` shows, and in which prop: its own, but a text input's Text part
/// shows what its text input holds. `None` for no words, and for a list's, which are its items.
fn words_of(stack: &Stack, shown: WidgetId) -> Option<(WidgetId, &'static str)> {
    let (owner, w) = stack.find_widget(shown)?;
    let path = stack.widget_path(owner, shown)?;
    let parent = path.len().checked_sub(2).and_then(|i| stack.find_widget(path[i])).map(|(_, p)| p);
    match parent.and_then(|p| Some((p, p.role?))) {
        Some((p, Role::TextInput)) if w.name.eq_ignore_ascii_case("text") => Some((p.id, "text")),
        Some((_, Role::List)) if w.name.eq_ignore_ascii_case("items") => None,
        _ => Some((shown, prop_of(w.kind)?)),
    }
}

/// What a group is made of, as far as the panel shows it.
#[derive(Default)]
pub(crate) struct Parts {
    /// Those that show words of their own.
    pub(crate) words: Vec<WidgetId>,
    /// Those that have a colour, at most [`PARTS`] of each.
    pub(crate) shapes: Vec<WidgetId>,
    /// How many there are beyond that.
    more: usize,
}

/// The parts of the group `w`; none for anything else.
pub(crate) fn parts(stack: &Stack, w: &Widget) -> Parts {
    let (mut words, mut shapes) = (Vec::new(), Vec::new());
    if w.kind != WidgetKind::Group {
        return Parts::default();
    }
    for c in &w.children {
        c.walk(&mut |p| {
            if p.kind == WidgetKind::Text {
                if words_of(stack, p.id).is_some_and(|(id, _)| id == p.id) {
                    words.push(p.id);
                }
            } else if p.style.fill.is_some() || p.style.stroke.is_some() {
                shapes.push(p.id);
            }
        });
    }
    let more = words.len().saturating_sub(PARTS) + shapes.len().saturating_sub(PARTS);
    words.truncate(PARTS);
    shapes.truncate(PARTS);
    Parts { words, shapes, more }
}

/// Whether the words of `w` go over several lines, so that Enter starts a new one.
pub(crate) fn many_lines(w: &Widget, text: &str) -> bool {
    w.kind == WidgetKind::Text && (text.contains('\n') || w.frame.height() > w.style.font_size * w.style.line_height * 1.8)
}

/// A text box left with Enter or by going elsewhere, not with Esc, which gives up what was typed.
pub(crate) fn left(r: &egui::Response) -> bool {
    r.lost_focus() && !r.ctx.input(|i| i.key_pressed(Key::Escape))
}

impl EditorApp {
    /// Starts typing the words of `id` on the card: its own, or the first ones in it. `false` when it
    /// has none that can be typed.
    pub(crate) fn type_words(&mut self, id: WidgetId) -> bool {
        let stack = self.session.stack();
        let Some((_, w)) = stack.find_widget(id) else { return false };
        let mut shown = None;
        w.walk(&mut |p| {
            if shown.is_none() && p.visible && words_of(stack, p.id).is_some() {
                shown = Some(p.id);
            }
        });
        let Some((shown, (id, prop))) = shown.and_then(|s| Some((s, words_of(stack, s)?))) else { return false };
        let (Some((_, w)), Some((_, seen))) = (stack.find_widget(id), stack.find_widget(shown)) else { return false };
        if w.logic.formulas.contains_key(prop) {
            self.status = format!("The words of {} come from a formula: change it under Logic", w.name);
            return true;
        }
        let text = w.prop(prop).as_text();
        let lines = id == shown && many_lines(seen, &text);
        self.typing = Some(Typing { id, prop, shown, text, lines, focused: false });
        true
    }

    /// Takes the words being typed on the card, if any.
    pub(crate) fn commit_words(&mut self) {
        let Some(t) = self.typing.take() else { return };
        let was = self.session.stack().find_widget(t.id).map(|(_, w)| w.prop(t.prop).as_text());
        if was.is_some_and(|was| was != t.text) {
            self.run("widget.set", json!({"id": t.id.0, "props": {t.prop: t.text}}));
        }
    }

    /// The stack without the words being typed, which their box shows; `None` when none are.
    pub(crate) fn without_typed(&self) -> Option<Stack> {
        let t = self.typing.as_ref()?;
        let mut stack = self.session.stack().clone();
        stack.find_widget_mut(t.shown)?.props.insert(prop_of(self.session.stack().find_widget(t.shown)?.1.kind)?.into(), "".into());
        Some(stack)
    }

    /// The box the words are typed in, over the object that shows them.
    pub(crate) fn words_box(&mut self, ui: &mut Ui, view: View, layout: &CardLayout) {
        if self.session.mode != Mode::Edit {
            return self.commit_words();
        }
        let Some(shown) = self.typing.as_ref().map(|t| t.shown) else { return };
        // Words just put on the card are not in the layout this frame began with.
        let place = layout.rect(shown).or_else(|| self.layout().and_then(|l| l.rect(shown)));
        let Some(t) = &mut self.typing else { return };
        let seen = self.session.stack().find_widget(shown).map(|(_, w)| w);
        let (Some(w), Some(r)) = (seen, place) else {
            self.typing = None;
            return;
        };
        let edit = if t.lines { egui::TextEdit::multiline(&mut t.text) } else { egui::TextEdit::singleline(&mut t.text) };
        let across = match w.style.text_align {
            TextAlign::Left => Align::Min,
            TextAlign::Center => Align::Center,
            TextAlign::Right => Align::Max,
        };
        let down = if w.kind == WidgetKind::Text { Align::Min } else { Align::Center };
        let rect = view.rect(r);
        let edit = edit
            .frame(egui::Frame::NONE)
            .font(crate::fonts::font_id(ui.ctx(), &hs_doc::fonts::Pick::of(self.session.stack(), &w.style), w.style.font_size as f32 * view.zoom))
            .text_color(color(w.style.text_color))
            .margin(Vec2::new(0.0, 2.0 * view.zoom))
            .desired_width(rect.width())
            .align(egui::Align2([across, down]));
        ui.painter().rect_stroke(rect.expand(2.0), 2.0, egui::Stroke::new(1.0, self.palette.accent), egui::StrokeKind::Outside);
        let ink = color(w.style.text_color).to_opaque();
        let r = ui
            .scope(|ui| {
                // Selected words stand out from whatever they are on, as they do themselves.
                let light = u32::from(ink.r()) * 3 + u32::from(ink.g()) * 6 + u32::from(ink.b()) > 1275;
                let v = ui.visuals_mut();
                v.selection.bg_fill = ink;
                v.selection.stroke.color = if light { Color32::BLACK } else { Color32::WHITE };
                v.text_cursor.stroke.color = ink;
                ui.put(rect, edit)
            })
            .inner;
        if !t.focused {
            r.request_focus();
            t.focused = true;
            // All of it is selected, so that typing replaces it.
            let mut state = egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
            let end = egui::text::CCursor::new(t.text.chars().count());
            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)));
            state.store(ui.ctx(), r.id);
            return;
        }
        let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        if escape {
            // Given up, and what showed them is selected: the way into a group's words themselves.
            let shown = t.shown;
            self.typing = None;
            self.run("widget.select", json!({"ids": [shown.0]}));
        } else if r.lost_focus() || (enter && !t.lines) {
            self.commit_words();
        }
    }

    /// A row for the words of each part of the group `id`.
    pub(crate) fn word_rows(&mut self, ui: &mut Ui, id: WidgetId, commit: &mut Vec<Value>) {
        let stack = self.session.stack();
        // An instance has its words among its component's settings.
        let Some((_, w)) = stack.find_widget(id).filter(|(_, w)| w.instance_of.is_none()) else { return };
        let ids = parts(stack, w).words;
        let words: Vec<Widget> = ids.iter().filter_map(|id| stack.find_widget(*id)).map(|(_, w)| w.clone()).collect();
        let alone = words.len() == 1;
        for p in &words {
            row(ui, if alone { "Words" } else { &p.name }, "Or double-click the words on the card and type", |ui| {
                if !alone {
                    self.swatch(ui, p.id, "textColor", Some(p.style.text_color), "The colour of the words", commit);
                }
                if let Some(t) = Self::kept_text(ui, egui::Id::unique(("part-words", p.id)), p.prop("text").as_text(), false) {
                    commit.push(json!({"id": p.id.0, "props": {"text": t}}));
                }
            });
        }
    }

    /// A row for the colours of each part of the group `id`.
    pub(crate) fn colour_rows(&mut self, ui: &mut Ui, id: WidgetId, commit: &mut Vec<Value>) {
        let stack = self.session.stack();
        let Some((_, w)) = stack.find_widget(id) else { return };
        let Parts { shapes, more, .. } = parts(stack, w);
        let shapes: Vec<Widget> = shapes.iter().filter_map(|id| stack.find_widget(*id)).map(|(_, w)| w.clone()).collect();
        for p in &shapes {
            row(ui, &p.name, "", |ui| {
                self.swatch(ui, p.id, "fill", p.style.fill, "What it is filled with", commit);
                self.swatch(ui, p.id, "stroke", p.style.stroke, "Its outline", commit);
            });
        }
        if more > 0 {
            let text = format!("and {more} more parts inside: double-click them on the card");
            ui.label(egui::RichText::new(text).small().color(self.palette.text_muted));
        }
    }
    /// A colour of the part `id`, to click and pick another; nothing when it has none.
    fn swatch(&mut self, ui: &mut Ui, id: WidgetId, style: &'static str, now: Option<Color>, hint: &str, commit: &mut Vec<Value>) {
        let Some(now) = now else { return };
        let held = self.inspector.swatch.filter(|s| s.id == id && s.style == style);
        let mut value = held.map_or(paint::color(now), |s| s.value);
        if ui.color_edit_button_srgba(&mut value).on_hover_text(format!("{hint}: {}", now.to_hex())).changed() {
            self.inspector.swatch = Some(Swatch { id, style, value });
        }
        if let Some(s) = held.filter(|_| !ui.input(|i| i.pointer.any_down())) {
            self.inspector.swatch = None;
            commit.push(json!({"id": id.0, "style": {style: doc_color(s.value).to_hex()}}));
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{Key, Modifiers, Pos2};
    use hs_engine::Session;
    use serde_json::json;

    use crate::hand::Hand;

    fn with(cmd: &str, p: serde_json::Value) -> (Hand, u64) {
        let mut h = Hand::new(Session::untitled());
        let id = h.run(cmd, p)["id"].as_u64().unwrap();
        (h, id)
    }

    #[test]
    fn a_ready_made_button_takes_a_name_words_and_a_colour() {
        let (mut h, id) = with("widget.prebuilt", json!({"kind": "button", "x": 200, "y": 200}));
        let steps = h.app.session.undo_steps();
        h.click_box("Name");
        h.retype("Play");
        assert_eq!(h.widget(id).name, "Play");
        h.click_box("Words");
        h.retype("Start the game");
        assert_eq!(h.part(id, "Label").prop("text").as_text(), "Start the game");
        assert!(h.sees("Start the game"), "it shows on the card");
        assert_eq!(h.app.session.undo_steps(), steps + 2, "one step each, not one a letter");
        // Its colour: the swatch opens, and what is picked there is taken.
        let (blue, steps) = (h.part(id, "Back").style.fill, h.app.session.undo_steps());
        let fill = h.in_panel("Fill")[0];
        let swatch = Pos2::new(fill.left() + 100.0, fill.center().y);
        h.click_at(swatch, 1);
        h.rest(2);
        assert!(h.sees("Blending:"), "the picker is open");
        h.click_at(swatch + egui::vec2(-120.0, 200.0), 1);
        h.rest(2);
        let now = h.part(id, "Back").style.fill;
        assert!(now.is_some() && now != blue, "{now:?}");
        assert_eq!(h.app.session.undo_steps(), steps + 1);
        // The colour of one of several parts, as the picker leaves it.
        let (mut h, id) = with("widget.prebuilt", json!({"kind": "slider", "x": 200, "y": 200}));
        let track = h.part(id, "Track").id;
        h.app.inspector.swatch = Some(super::Swatch { id: track, style: "fill", value: egui::Color32::from_rgb(200, 30, 30) });
        h.rest(2);
        assert_eq!(h.part(id, "Track").style.fill.map(|c| c.to_hex()), Some("#c81e1e".into()));
    }

    #[test]
    fn every_box_of_every_control_keeps_what_is_typed() {
        for kind in ["button", "checkbox", "toggle", "slider", "textInput", "list"] {
            let (mut h, id) = with("widget.prebuilt", json!({"kind": kind, "x": 200, "y": 200}));
            h.click_box("Name");
            h.type_text("My own ");
            h.key(Key::Enter, Modifiers::NONE);
            h.rest(2);
            assert!(h.widget(id).name.contains("My own "), "{kind}: {}", h.widget(id).name);
        }
        for (kind, prop) in [("button", "label"), ("checkbox", "label"), ("field", "text"), ("text", "text")] {
            let (mut h, id) = with("widget.add", json!({"kind": kind, "x": 200, "y": 200}));
            h.click_box("Words");
            h.retype("Hello there");
            assert_eq!(h.widget(id).prop(prop).as_text(), "Hello there", "{kind}");
        }
        // The example words of a text input, which are not what somebody has typed into it.
        let (mut h, id) = with("widget.prebuilt", json!({"kind": "textInput", "x": 200, "y": 200}));
        h.click_box("Words");
        h.retype("Your name");
        assert_eq!((h.part(id, "Placeholder").prop("text").as_text(), h.widget(id).prop("text").as_text()), ("Your name".into(), String::new()));
    }

    /// The middle of the object with the words `text` on the card.
    fn on_card(h: &Hand, text: &str) -> Pos2 {
        let all = h.texts();
        all.iter().find(|(t, r)| t == text && r.left() > 260.0 && r.right() < 1100.0).unwrap_or_else(|| panic!("{text}: {all:?}")).1.center()
    }

    #[test]
    fn words_are_typed_on_the_card() {
        let (mut h, id) = with("widget.prebuilt", json!({"kind": "button", "x": 200, "y": 200}));
        let at = on_card(&h, "Button");
        h.click_at(at, 2);
        assert!(h.app.typing.is_some());
        // All selected: the first letter replaces the old words. Letters pick no tools.
        h.type_text("Roll");
        h.key(Key::Enter, Modifiers::NONE);
        h.rest(2);
        assert_eq!(h.part(id, "Label").prop("text").as_text(), "Roll");
        assert_eq!(h.app.session.selection, [hs_doc::WidgetId(id)], "the button is still what is selected");
        assert!(h.app.tool == crate::tools::Tool::Select && h.app.typing.is_none());
        // Esc gives it up, and leaves the words' own object selected.
        h.click_at(at, 2);
        h.type_text("No");
        h.key(Key::Escape, Modifiers::NONE);
        h.rest(2);
        assert_eq!(h.part(id, "Label").prop("text").as_text(), "Roll");
        assert_eq!(h.app.session.selection, [h.part(id, "Label").id]);
        // Clicking elsewhere takes them, as Enter does; Enter on a selected object starts.
        h.run("widget.select", json!({"ids": [id]}));
        h.key(Key::Enter, Modifiers::NONE);
        h.rest(1);
        h.type_text("Again");
        h.click_at(at + egui::vec2(0.0, 200.0), 1);
        assert_eq!(h.part(id, "Label").prop("text").as_text(), "Again");
    }

    #[test]
    fn typing_is_not_lost_while_the_stack_runs_nor_taken_for_shortcuts() {
        let (mut h, id) = with("widget.add", json!({"kind": "text", "name": "Count", "props": {"text": "0"}}));
        h.run("logic.set", json!({"target": id, "script": "on tick\n  put the ticks into me\nend tick"}));
        h.run("mode.set", json!({"mode": "browse"}));
        h.run("widget.select", json!({"ids": [id]}));
        let before = h.app.session.revision();
        h.click_box("Name");
        h.type_text("vrop");
        assert!(h.app.session.revision() > before + 5, "the stack was running meanwhile");
        h.key(Key::Enter, Modifiers::NONE);
        h.rest(2);
        assert!(h.widget(id).name.contains("vrop"), "{}", h.widget(id).name);

        // Esc puts a box back and leaves the object selected; Ctrl+Z in a box is the box's.
        let (mut h, id) = with("widget.add", json!({"kind": "button", "name": "One"}));
        let steps = h.app.session.undo_steps();
        h.click_box("Name");
        h.type_text("x");
        h.key(Key::Z, Modifiers::COMMAND);
        assert_eq!(h.app.session.undo_steps(), steps);
        h.type_text("y");
        h.key(Key::Escape, Modifiers::NONE);
        h.rest(2);
        assert_eq!((h.widget(id).name.as_str(), h.app.session.selection.len()), ("One", 1));
        assert!(h.sees("One"), "the box shows its name again");
    }

    #[test]
    fn the_editor_at_rest_changes_nothing() {
        let (mut h, id) = with("widget.prebuilt", json!({"kind": "button"}));
        h.run("logic.set", json!({"target": id, "script": "on mouseUp\n  beep\nend mouseUp"}));
        let before = h.app.session.revision();
        h.rest(10);
        assert_eq!(h.app.session.revision(), before, "with an object selected");
        h.run("widget.select", json!({"ids": []}));
        let before = h.app.session.revision();
        h.app.feeds.open = true;
        h.app.media_open = true;
        h.rest(10);
        assert_eq!(h.app.session.revision(), before, "with the card's settings and windows open");
    }
}
