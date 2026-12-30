//! The panel's Words and Look: what an object says and what it looks like. Only what shows on this
//! kind of object is offered, and only what is set is listed; the rest is behind a +.
//!
//! A group made of one shape and some words, as a ready-made button is, looks like that shape: its
//! Look sets the shape's.

use egui::{RichText, Ui};
use hs_doc::{Role, Stack, Style, TextAlign, Widget, WidgetId, WidgetKind};
use serde_json::{Value, json};

use crate::app::EditorApp;
use crate::layers;
use crate::paint::{color, doc_color};
use crate::sections::{adds, number, row, take_away};
use crate::words::left;

/// What of a style shows on an object of one kind.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Applies {
    pub(crate) fill: bool,
    pub(crate) outline: bool,
    pub(crate) corners: bool,
    /// The letters' colour and size, their side, and how far apart they are.
    pub(crate) letters: bool,
}

impl Applies {
    pub(crate) fn to(kind: WidgetKind) -> Applies {
        use WidgetKind as K;
        let letters = matches!(kind, K::Text | K::Button | K::Field | K::Checkbox | K::Dropdown | K::Table | K::Chart);
        match kind {
            K::Line => Applies { outline: true, ..Applies::default() },
            // A group is what it holds.
            K::Group => Applies::default(),
            K::Ellipse | K::Polygon | K::Star | K::Path => Applies { fill: true, outline: true, corners: false, letters },
            _ => Applies { fill: true, outline: true, corners: true, letters },
        }
    }
}

/// A look being changed in the panel, and as it was: only what differs is set, so what somebody
/// else changes meanwhile stays.
#[derive(Clone)]
pub(crate) struct Styled {
    pub(crate) id: WidgetId,
    kind: WidgetKind,
    was: Style,
    pub(crate) now: Style,
    /// Others that get the same, but for the colour of their letters (a text input's example words).
    also: Vec<WidgetId>,
}

impl Styled {
    fn of(w: &Widget) -> Styled {
        Styled { id: w.id, kind: w.kind, was: w.style.clone(), now: w.style.clone(), also: Vec::new() }
    }

    /// What `widget.set` needs to be told, if anything.
    fn commits(&self) -> Vec<Value> {
        let changed = hs_doc::style::changes(&self.was, &self.now);
        if changed.is_empty() {
            return Vec::new();
        }
        let mut shared = changed.clone();
        shared.remove("textColor");
        let mut all = vec![json!({"id": self.id.0, "style": changed})];
        if !shared.is_empty() {
            all.extend(self.also.iter().map(|id| json!({"id": id.0, "style": shared})));
        }
        all
    }
}

/// The looks the panel changes for one object.
#[derive(Clone)]
pub(crate) struct Looks {
    /// The object's own.
    pub(crate) own: Styled,
    /// The one shape it is made of, when it is a group of that and words.
    shape: Option<Styled>,
    /// Whose letters: its own or the one text in it; none when there is no one text.
    letters: Option<Styled>,
}

impl Looks {
    pub(crate) fn of(stack: &Stack, w: &Widget) -> Looks {
        let s = &w.style;
        // A shadow alone does not show: only a fill casts one.
        let own_look = s.has_fill() || !s.stroke_layers().is_empty();
        let get = |id: WidgetId| stack.find_widget(id).map(|(_, w)| Styled::of(w));
        let parts = crate::words::parts(stack, w);
        let shape = match parts.shapes.as_slice() {
            [one] if w.kind == WidgetKind::Group && !own_look => get(*one),
            _ => None,
        };
        let text = |name: &str| w.children.iter().find(|c| c.kind == WidgetKind::Text && c.name.eq_ignore_ascii_case(name)).map(|c| c.id);
        let letters = match (w.role, parts.words.as_slice()) {
            _ if Applies::to(w.kind).letters => Some(Styled::of(w)),
            (Some(Role::TextInput), _) => text("text").and_then(get).map(|t| Styled { also: text("placeholder").into_iter().collect(), ..t }),
            (Some(Role::List), _) => text("items").and_then(get),
            (_, [one]) => get(*one),
            _ => None,
        };
        Looks { own: Styled::of(w), shape, letters }
    }

    /// Everything changed since these were loaded.
    pub(crate) fn commits(&self) -> Vec<Value> {
        [Some(&self.own), self.shape.as_ref(), self.letters.as_ref()].into_iter().flatten().flat_map(Styled::commits).collect()
    }

    pub(crate) fn has_letters(&self) -> bool {
        self.letters.is_some()
    }
}

/// Things in a list as people say them: `Fill, outline`.
fn listed(things: &[(&str, bool)]) -> String {
    let words: Vec<&str> = things.iter().filter(|(_, there)| *there).map(|(w, _)| *w).collect();
    let text = words.join(", ");
    let mut chars = text.chars();
    chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
}

impl EditorApp {
    /// What is in Look, for its title.
    pub(crate) fn look_summary(&self, id: WidgetId) -> String {
        let Some(l) = &self.inspector.looks else { return String::new() };
        let s = &l.shape.as_ref().unwrap_or(&l.own).now;
        let several = self.session.stack().find_widget(id).map_or(0, |(_, w)| crate::words::parts(self.session.stack(), w).shapes.len());
        if several > 1 {
            return format!("{several} parts");
        }
        listed(&[
            ("fill", s.has_fill()),
            ("outline", !s.stroke_layers().is_empty()),
            ("shadow", !s.shadows.is_empty()),
            ("corners", s.corner_radius > 0.0),
            ("opacity", l.own.now.opacity < 1.0),
        ])
    }

    /// Look: its fills, outlines, shadows, corners and opacity.
    pub(crate) fn look(&mut self, ui: &mut Ui, id: WidgetId, commit: &mut Vec<Value>) {
        let Some(mut l) = self.inspector.looks.take() else { return };
        let shape = l.shape.as_mut().unwrap_or(&mut l.own);
        let applies = Applies::to(shape.kind);
        if !applies.fill && !applies.outline {
            self.colour_rows(ui, id, commit);
        }
        let s = &mut shape.now;
        let mut fills = s.fill_layers();
        let mut strokes = s.stroke_layers();
        // Bottom to top, as they lie. The first plain fill and the first stroke are the style's own
        // `fill` and `stroke`, as files and scripts have them.
        if layers::fills(ui, &mut fills) {
            s.set_fill_layers(fills);
        }
        if layers::strokes(ui, &mut strokes) {
            s.set_stroke_layers(strokes);
        }
        layers::shadows(ui, &mut s.shadows);
        if s.corner_radius > 0.0 || (applies.corners && self.inspector.asked("corners")) {
            row(ui, "Corners", "How round its corners are", |ui| {
                ui.add(number(&mut s.corner_radius, 1.0, 1).range(0.0..=200.0).suffix(" px"));
                if take_away(ui, "Square corners") {
                    s.corner_radius = 0.0;
                    self.inspector.unask("corners");
                }
            });
        }
        let (has_fill, drawn, square) = (s.has_fill(), s.has_fill() || !s.stroke_layers().is_empty(), s.corner_radius == 0.0);
        let clear = l.own.now.opacity < 1.0 || self.inspector.asked("opacity");
        if clear {
            row(ui, "Opacity", "How solid it is, with everything in it", |ui| {
                let mut percent = l.own.now.opacity * 100.0;
                ui.spacing_mut().slider_width = 84.0;
                if ui.add(egui::Slider::new(&mut percent, 0.0..=100.0).max_decimals(0).suffix(" %")).changed() {
                    l.own.now.opacity = percent / 100.0;
                }
                if take_away(ui, "Solid again") {
                    l.own.now.opacity = 1.0;
                    self.inspector.unask("opacity");
                }
            });
        }
        let things = [
            ("Fill", "A colour or a gradient, over the fills it has", applies.fill),
            ("Outline", "A line around it, over the outlines it has", applies.outline),
            ("Shadow", "A shadow under it", applies.fill && has_fill),
            ("Corners", "Rounded corners", applies.corners && drawn && square && !self.inspector.asked("corners")),
            ("Opacity", "Let what is behind it show through", !clear),
        ];
        let things: Vec<(&'static str, &str)> = things.into_iter().filter(|t| t.2).map(|t| (t.0, t.1)).collect();
        let s = &mut l.shape.as_mut().unwrap_or(&mut l.own).now;
        match adds(ui, &things) {
            Some("Fill") => s.set_fill_layers(layers::one_more_fill(s.fill_layers())),
            Some("Outline") => s.set_stroke_layers(layers::one_more_stroke(s.stroke_layers())),
            Some("Shadow") => s.shadows.push(hs_doc::Shadow::default()),
            Some("Corners") => {
                s.corner_radius = 8.0;
                self.inspector.ask("corners");
            }
            Some(_) => self.inspector.ask("opacity"),
            None => {}
        }
        self.inspector.looks = Some(l);
    }

    /// Words: what it says, and its letters.
    pub(crate) fn words_section(&mut self, ui: &mut Ui, id: WidgetId, commit: &mut Vec<Value>) {
        if let Some(prop) = self.inspector.text_prop {
            let several = self.inspector.many_lines;
            let words = &mut self.inspector.text;
            let from_formula = self.session.stack().find_widget(id).is_some_and(|(_, w)| w.logic.formulas.contains_key(prop));
            let show = |ui: &mut Ui| {
                if from_formula {
                    ui.add_enabled(false, egui::TextEdit::singleline(words))
                        .on_disabled_hover_text("They come from a formula: change it under Logic");
                } else if several {
                    if ui.add(egui::TextEdit::multiline(words).desired_rows(2).desired_width(f32::INFINITY)).lost_focus() {
                        commit.push(json!({"id": id.0, "props": {prop: words}}));
                    }
                } else if left(&ui.add(egui::TextEdit::singleline(words).desired_width(f32::INFINITY))) {
                    commit.push(json!({"id": id.0, "props": {prop: words}}));
                }
            };
            let hint = "What it says. Or double-click the words on the card and type";
            if several { crate::sections::tall_row(ui, "Words", hint, show) } else { row(ui, "Words", hint, show) }
        }
        self.word_rows(ui, id, commit);
        self.letters(ui);
    }

    /// The letters of the one text: colour, size, side, how far apart, and words styled apart.
    fn letters(&mut self, ui: &mut Ui) {
        let Some(mut looks) = self.inspector.looks.take() else { return };
        // An object's own letters and its own fill are one look, changed in one place.
        let own = looks.letters.as_ref().is_some_and(|t| t.id == looks.own.id);
        let target = if own { Some(&mut looks.own) } else { looks.letters.as_mut() };
        let Some(t) = target else {
            self.inspector.looks = Some(looks);
            return;
        };
        let (s, kind) = (&mut t.now, t.kind);
        self.font_row(ui, s);
        row(ui, "Letters", "Their colour and size, slanted or underlined", |ui| {
            let mut c = color(s.text_color);
            if ui.color_edit_button_srgba(&mut c).changed() {
                s.text_color = doc_color(c);
            }
            ui.add(number(&mut s.font_size, 0.25, 1).range(6.0..=200.0).suffix(" px")).on_hover_text("Their size");
            ui.toggle_value(&mut s.italic, RichText::new("I").italics()).on_hover_text("Slanted");
            ui.toggle_value(&mut s.underline, RichText::new("U").underline()).on_hover_text("Underlined");
        });
        // A chart puts its words where they belong.
        let placed = kind != WidgetKind::Chart;
        if placed {
            row(ui, "Align", "Where they stand in their box", |ui| {
                for (a, label) in [(TextAlign::Left, "Left"), (TextAlign::Center, "Middle"), (TextAlign::Right, "Right")] {
                    ui.selectable_value(&mut s.text_align, a, label);
                }
            });
        }
        let usual = Style::default();
        let spaced = s.line_height != usual.line_height || s.letter_spacing != 0.0;
        if spaced || self.inspector.asked("spacing") {
            row(ui, "Apart", "How far apart lines and letters are", |ui| {
                let lines = number(&mut s.line_height, 0.01, 2).range(0.6..=4.0).prefix("lines ");
                ui.add(lines).on_hover_text("How far apart lines are, in letter heights");
                let letters = number(&mut s.letter_spacing, 0.1, 1).range(-10.0..=40.0).prefix("letters ");
                ui.add(letters).on_hover_text("Extra space between letters, in px");
                if take_away(ui, "As usual") {
                    (s.line_height, s.letter_spacing) = (usual.line_height, usual.letter_spacing);
                    self.inspector.unask("spacing");
                }
            });
        }
        let runs = own && matches!(kind, WidgetKind::Text | WidgetKind::Button | WidgetKind::Checkbox);
        let length = self.inspector.text.chars().count();
        layers::spans(ui, &mut s.spans, length);
        let things = [
            ("Space between", "Lines or letters further apart, or closer", placed && !spaced && !self.inspector.asked("spacing")),
            ("Style a part", "Some of the words in another colour or size, slanted or underlined", runs),
        ];
        let things: Vec<(&'static str, &str)> = things.into_iter().filter(|t| t.2).map(|t| (t.0, t.1)).collect();
        match adds(ui, &things) {
            Some("Style a part") => s.spans.push(layers::one_more_span(length)),
            Some(_) => self.inspector.ask("spacing"),
            None => {}
        }
        self.inspector.looks = Some(looks);
    }
}

#[cfg(test)]
mod tests {
    use hs_doc::{CardId, Shadow, Stack, Style, TextAlign, Value, Widget, WidgetId, WidgetKind};

    use super::{Applies, listed};

    /// What the panel offers for each kind is what makes a difference on the card, no more and no less.
    #[test]
    fn the_panel_offers_what_shows() {
        for kind in WidgetKind::ALL {
            let mut w = Widget::new(WidgetId(50), kind, "It", hs_doc::Rect::new(20.0, 20.0, 160.0, 120.0));
            for (k, v) in [("text", "Some words"), ("label", "Some words"), ("d", "M0 0 L10 0 L5 8 Z")] {
                w.props.insert(k.into(), Value::from(v));
            }
            w.props.insert("rows".into(), Value::List(vec![Value::List(vec!["1".into(), "2".into()])]));
            for k in ["columns", "options"] {
                w.props.insert(k.into(), Value::List(vec!["A".into(), "B".into()]));
            }
            let drawn = |change: &dyn Fn(&mut Style)| {
                let mut w = w.clone();
                w.style.fill = Some(hs_doc::Color::WHITE);
                change(&mut w.style);
                let mut s = Stack::new("t");
                s.cards[0].widgets.push(w);
                let card: CardId = s.cards[0].id;
                hs_render::render_card(&s, card, &hs_layout::layout_card(&s, card).unwrap()).unwrap()
            };
            let plain = drawn(&|_| {});
            let shows = |change: &dyn Fn(&mut Style)| drawn(change) != plain;
            let red = hs_doc::Color::rgb(200, 0, 0);
            let seen = Applies {
                fill: shows(&|s| s.fill = Some(red)),
                outline: shows(&|s| s.stroke = Some(red)),
                corners: shows(&|s| s.corner_radius = 9.0),
                letters: shows(&|s| s.text_color = red),
            };
            // A group with a fill of its own is drawn, but what a person means is a shape in it.
            if kind != WidgetKind::Group {
                assert_eq!(Applies::to(kind), seen, "{kind:?}");
            }
            assert_eq!(shows(&|s| s.shadows.push(Shadow::default())), seen.fill, "{kind:?}: a shadow is cast by a fill");
            for (what, moves) in [("size", shows(&|s| s.font_size = 30.0)), ("side", shows(&|s| s.text_align = TextAlign::Right))] {
                assert_eq!(
                    moves,
                    seen.letters && (kind != WidgetKind::Chart || what == "size")
                        || matches!(kind, WidgetKind::Image | WidgetKind::Media | WidgetKind::Canvas) && what == "size",
                    "{kind:?}: {what}"
                );
            }
        }
    }

    #[test]
    fn what_is_set_is_said_in_words() {
        assert_eq!(listed(&[("fill", true), ("outline", false), ("shadow", true)]), "Fill, shadow");
        assert_eq!(listed(&[("fill", false)]), "");
    }
}
