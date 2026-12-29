//! What the detail panel is made of: sections that fold and stay as they were left, each with a
//! word on what is in it; rows with a name and a control; and + for what is not there yet.

use egui::{Color32, Rect, Response, Role, Sense, Stroke, StrokeKind, TextStyle, TextWrapMode, Ui, Vec2, WidgetInfo, WidgetText, pos2, vec2};

use crate::app::EditorApp;

/// How wide a row's name is.
const NAME: f32 = 74.0;

/// Text in one line, cut off with … where `rect` ends, from its left or against its right side;
/// `true` when it was cut.
pub(crate) fn line(ui: &Ui, text: impl Into<WidgetText>, rect: Rect, right: bool, colour: Color32) -> bool {
    let galley = text.into().into_galley(ui, Some(TextWrapMode::Truncate), rect.width(), TextStyle::Body);
    let x = if right { rect.right() - galley.size().x } else { rect.left() };
    let (y, cut) = (rect.center().y - galley.size().y / 2.0, galley.elided);
    ui.painter().galley(pos2(x, y), galley, colour);
    cut
}

/// A name of a fixed width at the start of a row.
fn name(ui: &mut Ui, text: &str, hint: &str) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(NAME, ui.spacing().interact_size.y), Sense::hover());
    let cut = line(ui, text, rect, false, ui.visuals().text_color());
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    let hint = match (cut, hint.is_empty()) {
        (true, true) => text.to_string(),
        (true, false) => format!("{text}\n{hint}"),
        (false, _) => hint.to_string(),
    };
    if hint.is_empty() { r } else { r.on_hover_text(hint) }
}

/// One setting: its name, then its controls. `hint` says more when the pointer rests on the name.
pub(crate) fn row<R>(ui: &mut Ui, text: &str, hint: &str, controls: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        name(ui, text, hint);
        controls(ui)
    })
    .inner
}

/// A [`row`] whose control is several lines high.
pub(crate) fn tall_row<R>(ui: &mut Ui, text: &str, hint: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal_top(|ui| {
        name(ui, text, hint);
        ui.vertical(control).inner
    })
    .inner
}

/// `n` with at most `decimals`, and none it does not need: 14, not 14.0.
fn trimmed(n: f64, decimals: usize) -> String {
    let text = format!("{n:.decimals$}");
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { &text };
    if text == "-0" { "0".into() } else { text.to_string() }
}

/// A number to drag or to click and type, `speed` for each point dragged.
pub(crate) fn number(v: &mut f64, speed: f64, decimals: usize) -> egui::DragValue<'_> {
    egui::DragValue::new(v).speed(speed).max_decimals(decimals).custom_formatter(move |n, _| trimmed(n, decimals))
}

/// The × at the end of a row, which takes away what the row sets.
pub(crate) fn take_away(ui: &mut Ui, hint: &str) -> bool {
    ui.small_button("×").on_hover_text(hint).clicked()
}

/// A + that opens a menu of what can be added.
pub(crate) fn add_menu(ui: &mut Ui, thing: &str, hint: &str, menu: impl FnOnce(&mut Ui)) {
    let button = egui::Button::new(format!("+ {thing}")).small();
    egui::containers::menu::MenuButton::from_button(button).ui(ui, menu).0.on_hover_text(hint);
}

/// A + button for each thing that can still be added, with what it does; the one pressed, if any.
pub(crate) fn adds(ui: &mut Ui, things: &[(&'static str, &str)]) -> Option<&'static str> {
    if things.is_empty() {
        return None;
    }
    let mut pressed = None;
    ui.horizontal_wrapped(|ui| {
        for (thing, hint) in things {
            if ui.small_button(format!("+ {thing}")).on_hover_text(*hint).clicked() {
                pressed = Some(*thing);
            }
        }
    });
    pressed
}

/// The bar with a section's name.
pub(crate) struct Title<'a> {
    pub text: &'a str,
    /// What is in it, in a few words.
    pub summary: &'a str,
    /// Open or folded; none for a bar that leads somewhere else.
    pub open: Option<bool>,
    /// What it holds does nothing now.
    pub dim: bool,
    /// Kept free at its right end, for a switch.
    pub room: f32,
    /// A layer's colour down its left edge.
    pub colour: Option<Color32>,
}

impl Title<'_> {
    pub(crate) fn show(&self, ui: &mut Ui, p: &crate::theme::Palette) -> Response {
        ui.add_space(2.0);
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
        let (text, summary) = (self.text, self.summary);
        r.widget_info(|| match self.open {
            Some(open) => WidgetInfo::selected(Role::DisclosureTriangle, true, open, format!("{text} {summary}")),
            None => WidgetInfo::labeled(Role::Button, true, format!("{text} {summary}")),
        });
        ui.painter().rect_filled(rect, 4.0, if r.hovered() { p.hover } else { p.raised });
        if let Some(colour) = self.colour {
            ui.painter().rect_filled(rect.with_max_x(rect.left() + 4.0), 2.0, if self.dim { colour.gamma_multiply(0.35) } else { colour });
        }
        if r.has_focus() {
            ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, p.focus), StrokeKind::Inside);
        }
        // Folded or open; or, for a bar that leads elsewhere, an arrow at its end.
        let (at, turned, end) = match self.open {
            Some(open) => (rect.left_center() + vec2(12.0, 0.0), open, 8.0),
            None => (rect.right_center() - vec2(12.0, 0.0), false, 24.0),
        };
        let arrow = Rect::from_center_size(at, Vec2::splat(9.0));
        egui::collapsing_header::paint_default_icon(ui, if turned { 1.0 } else { 0.0 }, &r.clone().with_new_rect(arrow));
        let start = if self.open.is_some() { 22.0 } else { 12.0 };
        let words = Rect::from_min_max(rect.min + vec2(start, 0.0), rect.max - vec2(end + self.room, 0.0));
        let title_width = WidgetText::from(text).into_galley(ui, None, f32::INFINITY, TextStyle::Body).size().x;
        let cut = line(ui, text, words, false, if self.dim { p.text_muted } else { p.text });
        let left = words.left() + title_width + 12.0;
        let mut short = cut || (!summary.is_empty() && left >= words.right());
        if !summary.is_empty() && left < words.right() {
            short |= line(ui, summary, words.with_min_x(left), true, p.text_muted);
        }
        if short { r.on_hover_text(if summary.is_empty() { text.to_string() } else { format!("{text}: {summary}") }) } else { r }
    }
}

impl EditorApp {
    /// A section of the panel. `key` is what its being open is remembered by; `summary` says in a
    /// few words what is in it, so that it need not be opened to see; `open`: at first.
    pub(crate) fn section<R>(
        &mut self,
        ui: &mut Ui,
        key: &'static str,
        title: &str,
        summary: &str,
        open: bool,
        body: impl FnOnce(&mut EditorApp, &mut Ui) -> R,
    ) -> Option<R> {
        let open = self.settings.is_open(key, open);
        let r = Title { text: title, summary, open: Some(open), dim: false, room: 0.0, colour: None }.show(ui, &self.palette);
        if r.clicked() {
            self.settings.folding = Some((key, !open));
        }
        open.then(|| {
            egui::Frame::new()
                .inner_margin(egui::Margin { left: 4, right: 0, top: 2, bottom: 6 })
                .show(ui, |ui| ui.push_id(key, |ui| body(self, ui)).inner)
                .inner
        })
    }

    /// Opens or folds the section whose title was clicked. A box in it that was being typed into has
    /// one more frame to say what was typed (`typing`).
    pub(crate) fn fold(&mut self, ctx: &egui::Context, typing: bool) {
        match self.settings.folding {
            Some((key, open)) if !typing => {
                self.settings.folding = None;
                self.settings.set_open(key, open);
                ctx.request_repaint();
            }
            Some(_) => ctx.request_repaint(),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::trimmed;

    #[test]
    fn numbers_are_written_short() {
        let all = [(14.0, 1), (14.25, 1), (0.0, 0), (-0.04, 1), (100.0, 0), (1.255, 2), (-3.5, 1)];
        assert_eq!(all.map(|(n, d)| trimmed(n, d)), ["14", "14.2", "0", "0", "100", "1.25", "-3.5"].map(String::from));
    }
}
