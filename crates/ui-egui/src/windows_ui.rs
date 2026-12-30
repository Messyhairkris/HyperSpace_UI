//! Windows in the editor and in use ([`hs_doc::window`]). A frame drawn on the card itself is asked about once, beside
//! it: a box, or a window that opens over the card. The windows of a card stand over it as tabs, for one that is closed
//! cannot be seen. A click beside an open one closes it, while it is worked on and while it is used.

use egui::{
    Align, Align2, FontId, Id, Layout, Painter, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use hs_doc::{Edge, Owner, WidgetId, WidgetKind, Window, WindowKind};
use hs_engine::Mode;
use hs_engine::cmd::switch::listed;
use hs_engine::cmd::windows::{can_close, openers};
use hs_geom::Point;
use hs_layout::CardLayout;
use hs_runtime::Target;
use serde_json::json;

use crate::app::{EditorApp, Layer};
use crate::band::Band;
use crate::paint::View;
use crate::sections::row;
use crate::tools::Tool;

/// The commands that put something new on the card: while a window is worked on, it goes into that.
const ADDS: [&str; 6] = ["widget.add", "widget.paste", "widget.prebuilt", "component.instance", "svg.import", "data.show"];

#[derive(Default)]
pub(crate) struct Windows {
    /// A frame that was just drawn: is it a window?
    pub(crate) ask: Option<WidgetId>,
    /// The press that closed a window is still going on, and does nothing else.
    spent: bool,
    /// The selection the windows were last brought in line with.
    followed: Vec<WidgetId>,
    /// In use: the window that opened last, and when.
    pub(crate) came: Option<(WidgetId, f64)>,
    /// How many there were.
    pub(crate) many: usize,
    /// Where the card is on the screen.
    #[cfg(test)]
    pub(crate) card: Option<Rect>,
}

/// A frame as a box or as one of the windows, drawn small.
fn picture(p: &Painter, r: Rect, kind: Option<WindowKind>, ink: egui::Color32, accent: egui::Color32) {
    let line = Stroke::new(1.2, ink);
    if kind.is_some_and(|k| k != WindowKind::Dropdown) {
        p.rect_filled(r, 2.0, ink.gamma_multiply(0.25));
    }
    p.rect_stroke(r, 2.0, line, StrokeKind::Inside);
    let part = |x0: f32, y0: f32, x1: f32, y1: f32| {
        Rect::from_min_max(r.min + vec2(r.width() * x0, r.height() * y0), r.min + vec2(r.width() * x1, r.height() * y1))
    };
    match kind {
        None => drop(p.rect_stroke(part(0.2, 0.25, 0.8, 0.75), 1.0, Stroke::new(1.6, accent), StrokeKind::Inside)),
        Some(WindowKind::PopUp) => drop(p.rect_filled(part(0.25, 0.25, 0.75, 0.75), 1.5, accent)),
        Some(WindowKind::Dropdown) => {
            p.rect_stroke(part(0.12, 0.14, 0.45, 0.32), 1.0, line, StrokeKind::Inside);
            p.rect_filled(part(0.12, 0.38, 0.62, 0.86), 1.5, accent);
        }
        Some(WindowKind::Side) => drop(p.rect_filled(part(0.0, 0.0, 0.36, 1.0), 1.5, accent)),
    }
}

/// The sign of a window in the list of what is on the card.
pub(crate) fn icon(p: &Painter, r: Rect, ink: egui::Color32) {
    let r = r.shrink2(vec2(0.0, 1.0));
    p.rect_stroke(r, 1.5, Stroke::new(1.2, ink), StrokeKind::Inside);
    p.rect_filled(r.with_max_y(r.top() + 3.5), 1.5, ink);
}

const KINDS: [(Option<WindowKind>, &str, &str); 4] = [
    (None, "Box", "It is always on the card, and holds what is in it together"),
    (Some(WindowKind::PopUp), "Pop-up", "It opens over the card, where you drew it, and closes again: a question, a notice, a picture made large"),
    (Some(WindowKind::Dropdown), "Dropdown", "It opens under what is clicked: a menu, a list of choices"),
    (Some(WindowKind::Side), "Side panel", "It comes along an edge of the card, as long as that is: a menu, tools, a basket"),
];

impl EditorApp {
    /// The window in front that somebody at `at` (card units) would not get past, and what it is.
    fn window_before(&self, layout: &CardLayout, at: Point) -> Option<(WidgetId, Window)> {
        for id in layout.windows.iter().rev() {
            if self.is_in(layout, *id, at) {
                return None;
            }
            let win = self.session.stack().find_widget(*id).and_then(|(_, w)| w.window)?;
            if win.dims || win.click_away {
                return Some((*id, win));
            }
        }
        None
    }

    fn is_in(&self, layout: &CardLayout, window: WidgetId, at: Point) -> bool {
        let stack = self.session.stack();
        layout.placed(window).is_some_and(|p| p.contains(at)) || layout.hit(at).and_then(|hit| stack.window_of(hit)).is_some_and(|w| w.id == window)
    }

    /// Whether a press that was used up is still going on: it ends with the button let go.
    fn still_spent(&mut self, ui: &Ui) -> bool {
        let was = self.windows.spent;
        self.windows.spent &= ui.input(|i| i.pointer.primary_down());
        was
    }

    /// In use: whether a window keeps the pointer from what is at `at`.
    pub(crate) fn behind_window(&self, layout: &CardLayout, view: View, at: Option<Pos2>) -> bool {
        at.is_some_and(|p| self.window_before(layout, view.card_point(p)).is_some())
    }

    /// In use: a press beside a window closes it, where that is how it closes, and never reaches what is behind it.
    /// `true` while this press is used up.
    pub(crate) fn press_beside(&mut self, ui: &Ui, response: &egui::Response, view: View, layout: &CardLayout) -> bool {
        if self.still_spent(ui) {
            return true;
        }
        let pressed = ui.input(|i| i.pointer.primary_pressed().then(|| i.pointer.press_origin()).flatten());
        let Some(at) = pressed.filter(|_| response.is_pointer_button_down_on() || response.clicked()) else { return false };
        let Some((id, win)) = self.window_before(layout, view.card_point(at)) else { return false };
        self.commit_field();
        if win.click_away {
            self.run("window.close", json!({"window": id.0}));
        }
        self.windows.spent = true;
        true
    }

    /// In use: Esc closes the window in front, where that is how it closes.
    pub(crate) fn escape_window(&mut self) -> bool {
        let stack = self.session.stack();
        let front = stack.open_windows(self.session.current).last().map(|(_, w)| (w.id, w.window.is_some_and(|win| win.click_away)));
        let Some((id, true)) = front else { return false };
        self.commit_field();
        self.run("window.close", json!({"window": id.0}));
        true
    }

    /// Whether the card behind waits for a window to be closed.
    pub(crate) fn card_waits(&self) -> bool {
        self.session.stack().open_windows(self.session.current).iter().any(|(_, w)| w.window.is_some_and(|win| win.dims))
    }

    /// While a stack is made: a press beside the window in front puts it away and does nothing else, so what is under
    /// it can be worked on again. `true` while this press is used up.
    pub(crate) fn leaves_window(&mut self, ui: &Ui, response: &egui::Response, view: View, layout: &CardLayout) -> bool {
        if self.still_spent(ui) {
            return true;
        }
        let pressed = ui.input(|i| i.pointer.primary_pressed().then(|| i.pointer.press_origin()).flatten());
        let (Some(at), Some(front)) = (pressed.filter(|_| response.is_pointer_button_down_on() || response.clicked()), layout.windows.last()) else {
            return false;
        };
        if self.is_in(layout, *front, view.card_point(at)) || self.on_a_handle(layout, view, at) {
            return false;
        }
        self.put_away(*front);
        self.windows.spent = true;
        true
    }

    /// Closes the window `id` while the stack is made, and lets go of what is selected in it.
    pub(crate) fn put_away(&mut self, id: WidgetId) {
        let inside = |s: &WidgetId| self.session.stack().window_of(*s).is_some_and(|w| w.id == id);
        if self.session.selection.iter().any(inside) {
            self.run("widget.select", json!({"ids": []}));
        }
        self.run("window.close", json!({"window": id.0}));
    }

    /// While a stack is made, a window is open when something in it was picked, in the list or from a remark, and away
    /// when something else was, on the card or in another window: what is worked on is not covered.
    pub(crate) fn follow_windows(&mut self) {
        if self.session.mode != Mode::Edit || self.session.selection == self.windows.followed {
            return;
        }
        self.windows.followed.clone_from(&self.session.selection);
        let Some(first) = self.session.selection.first() else { return };
        let stack = self.session.stack();
        let this = stack.window_of(*first).map(|w| (w.id, w.shows()));
        let others = stack.open_windows(self.session.current).into_iter().map(|(_, w)| w.id).filter(|id| this.is_none_or(|(this, _)| this != *id));
        for id in others.collect::<Vec<_>>().into_iter().rev() {
            self.run_quietly("window.close", json!({"window": id.0}));
        }
        if let Some((id, false)) = this {
            self.run_quietly("window.open", json!({"window": id.0}));
        }
    }

    /// The window that `command` puts something new into: the one being worked on.
    pub(crate) fn adds_to(&self, command: &str, params: &serde_json::Value) -> Option<WidgetId> {
        if self.session.mode != Mode::Edit || !ADDS.contains(&command) || !params["parent"].is_null() {
            return None;
        }
        let open = self.session.stack().open_windows(self.session.current);
        let (owner, w) = open.last()?;
        (matches!(owner, Owner::Background(_)) == (self.layer == Layer::Background)).then_some(w.id)
    }

    /// The windows of the card, over it: a click shows one to work on it, and another puts it away.
    pub(crate) fn window_tabs(&mut self, ui: &mut Ui, card_rect: Rect) {
        let stack = self.session.stack();
        let on_layer = |o: &Owner| matches!(o, Owner::Background(_)) == (self.layer == Layer::Background);
        let all: Vec<(WidgetId, String, bool, WindowKind)> = stack
            .windows(self.session.current)
            .into_iter()
            .filter(|(o, _)| on_layer(o))
            .map(|(_, w)| (w.id, w.name.clone(), w.shows(), w.window.map_or(WindowKind::PopUp, |win| win.kind)))
            .collect();
        if self.session.mode != Mode::Edit || all.is_empty() {
            return;
        }
        let title = ui.painter().layout_no_wrap(self.card_title(), FontId::proportional(12.0), self.palette.text_muted).size().x;
        let left = card_rect.left() + title + 14.0;
        let bar = Rect::from_min_size(pos2(left, card_rect.top() - 28.0), vec2((card_rect.right() - left).max(220.0), 24.0));
        let mut ui = ui.new_child(UiBuilder::new().max_rect(bar).layout(Layout::left_to_right(Align::Center)));
        ui.spacing_mut().item_spacing.x = 4.0;
        for (id, name, open, kind) in all {
            let short: String = if name.chars().count() > 22 { name.chars().take(21).chain(['\u{2026}']).collect() } else { name.clone() };
            let r = ui.add(egui::Button::new(format!("      {short}")).small().selected(open));
            let at = Rect::from_center_size(pos2(r.rect.left() + 11.0, r.rect.center().y), vec2(11.0, 11.0));
            icon(ui.painter(), at, if open { self.palette.text } else { self.palette.text_muted });
            #[cfg(test)]
            self.lights.buttons.push((format!("tab {}", id.0), r.rect));
            let what = kind.label().to_lowercase();
            let hint = if open {
                format!("Put the {what} \u{201c}{name}\u{201d} away")
            } else {
                format!("Show the {what} \u{201c}{name}\u{201d} to work on it")
            };
            if r.on_hover_text(hint).clicked() {
                if open {
                    self.put_away(id);
                } else {
                    self.run("window.open", json!({"window": id.0}));
                    self.run("widget.select", json!({"ids": [id.0]}));
                }
            }
        }
    }

    /// Beside a frame that was just drawn: is it a box or a window?
    pub(crate) fn window_question(&mut self, ctx: &egui::Context, view: View, area: Rect, layout: &CardLayout) {
        let Some(id) = self.windows.ask else { return };
        let stack = self.session.stack();
        let stands = self.designing() && self.session.selection == [id] && stack.find_widget(id).is_some_and(|(_, w)| !w.is_window());
        if !stands {
            self.windows.ask = None;
            return;
        }
        // In the frame it was drawn in it is not laid out yet.
        let Some(p) = layout.placed(id) else { return };
        if self.drag.is_some() || self.drawing.is_some() {
            return;
        }
        let r = view.rect(p.bounds());
        let (wide, high) = (404.0, 112.0);
        let y = if r.bottom() + 12.0 + high <= area.bottom() { r.bottom() + 12.0 } else { (r.top() - 12.0 - high).max(area.top()) };
        let at = pos2(r.left().clamp(area.left(), (area.right() - wide).max(area.left())), y);
        let mut chosen = None;
        egui::Area::new(Id::unique("a box or a window")).fixed_pos(at).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(RichText::new("What is this frame?").color(self.palette.text_muted));
                ui.horizontal(|ui| {
                    for (kind, name, hint) in KINDS {
                        let (r, response) = ui.allocate_exact_size(vec2(90.0, 66.0), Sense::click());
                        response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, name));
                        if response.hovered() || response.has_focus() {
                            ui.painter().rect_filled(r, 5.0, self.palette.hover);
                        }
                        let small = Rect::from_center_size(r.center_top() + vec2(0.0, 26.0), vec2(54.0, 36.0));
                        picture(ui.painter(), small, kind, self.palette.text_muted, self.palette.accent);
                        ui.painter().text(
                            r.center_bottom() - vec2(0.0, 5.0),
                            Align2::CENTER_BOTTOM,
                            name,
                            FontId::proportional(13.0),
                            self.palette.text,
                        );
                        if response.on_hover_text(hint).clicked() {
                            chosen = Some(kind);
                        }
                    }
                });
            });
        });
        match chosen {
            Some(None) => self.windows.ask = None,
            Some(Some(kind)) => self.becomes_window(id, kind),
            None => {}
        }
    }

    /// Makes the frame `id` a window and shows it open, to put things in.
    pub(crate) fn becomes_window(&mut self, id: WidgetId, kind: WindowKind) {
        self.windows.ask = None;
        let mut p = json!({"id": id.0, "window": json!(kind)});
        // A name of its own, for it is called by it: not the one every frame gets.
        let name = self.session.stack().find_widget(id).map(|(_, w)| w.name.clone()).unwrap_or_default();
        if ["Frame", "Pop-up", "Dropdown", "Side panel"].iter().any(|k| name.strip_prefix(k).is_some_and(|n| n.trim().parse::<u64>().is_ok())) {
            p["name"] = json!(format!("{} {}", kind.label(), id.0));
        }
        if self.run("widget.set", p).is_none() || self.run("window.open", json!({"window": id.0})).is_none() {
            return;
        }
        // The next press is for something in it, not for another frame.
        self.tool = Tool::Select;
        self.status = "It is open now, for you to work on. What you draw or add goes into it; a click beside it puts it away.".into();
    }

    /// The section of a frame that is a window: how it comes, what opens it, and how it goes.
    pub(crate) fn window_section(&mut self, ui: &mut Ui, id: WidgetId) {
        let stack = self.session.stack();
        let Some(was) = stack.find_widget(id).and_then(|(_, w)| w.window) else { return };
        let mut win = was;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (kind, name, hint) in KINDS {
                if let Some(kind) = kind {
                    ui.selectable_value(&mut win.kind, kind, name).on_hover_text(hint);
                }
            }
        });
        if win.kind == WindowKind::Side {
            row(ui, "Along", "The edge of the card it is on. How wide it is, you pull on the card", |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for edge in Edge::ALL {
                    ui.selectable_value(&mut win.edge, edge, edge.label());
                }
            });
        }
        let (by, any) = openers(stack, id);
        let can = can_close(stack, id);
        let muted = self.palette.text_muted;
        let mut show = None;
        row(ui, "Opened by", "What opens it. More under Logic", |ui| {
            ui.vertical(|ui| {
                for o in &by {
                    let words = self.opener_words(o.by, &o.on);
                    if ui.add(egui::Button::new(&words).small().truncate()).on_hover_text("Go to it in the logic").clicked() {
                        show = Some(o.by);
                    }
                }
                if by.is_empty() && !any {
                    ui.label(RichText::new("nothing yet").color(self.palette.action));
                }
                self.opener_menu(ui, id);
            });
        });
        if win.kind != was.kind {
            // As is usual for what it is now.
            win = Window { edge: win.edge, ..Window::new(win.kind) };
        }
        ui.checkbox(&mut win.dims, "The card behind it is darker, and waits").on_hover_text("Nothing on the card can be used until it is closed");
        ui.checkbox(&mut win.click_away, "A click beside it closes it, and Esc");
        if !can && !win.click_away {
            ui.label(RichText::new("Nothing closes it: put a button in it that does.").color(self.palette.action));
        }
        ui.label(RichText::new("Going to another card closes it too.").small().color(muted));
        let (mut button, mut boxed) = (false, false);
        ui.horizontal(|ui| {
            button = ui.small_button("+ Close button").on_hover_text("A small \u{d7} in its corner, that closes it").clicked();
            boxed = ui.small_button("Make it a box again").on_hover_text("No window any more: it is always on the card").clicked();
        });
        if boxed {
            self.run("widget.set", json!({"id": id.0, "window": null}));
        } else if win.kind != was.kind {
            self.becomes_window(id, win.kind);
        } else if win != was {
            self.run("widget.set", json!({"id": id.0, "window": win}));
        }
        if button {
            self.close_button(id);
        }
        if let Some(by) = show {
            if let Target::Widget(w) = by {
                self.run("widget.select", json!({"ids": [w.0]}));
            }
            self.go_to(None, Band::Logic);
        }
    }

    /// `Go: clicked`, `the card opens`.
    fn opener_words(&self, by: Target, on: &str) -> String {
        let when = crate::logic::event_words(on);
        let named = |name: &str| if name.is_empty() { when.clone() } else { format!("{name}: {when}") };
        match by {
            Target::Widget(id) => named(self.session.stack().find_widget(id).map_or("", |(_, w)| w.name.as_str())),
            Target::Card(id) if id == self.session.current => when,
            Target::Card(id) => named(self.session.stack().card(id).map_or("", |c| c.name.as_str())),
            Target::Background(_) => format!("the background: {when}"),
            Target::Stack => format!("the stack: {when}"),
        }
    }

    /// Picks an object of the card that opens the window `id` when it is clicked.
    fn opener_menu(&mut self, ui: &mut Ui, id: WidgetId) {
        let mut picked = None;
        ui.menu_button("+ A click on\u{2026}", |ui| {
            let stack = self.session.stack();
            let behind = stack.card(self.session.current).map(|c| Owner::Background(c.background));
            let owners = [Some(Owner::Card(self.session.current)), behind];
            let inside = |of: WidgetId| stack.window_of(of).is_some_and(|w| w.id == id);
            let all: Vec<_> = owners.into_iter().flatten().flat_map(|o| listed(stack, o)).filter(|l| !l.follows && !inside(l.id)).collect();
            if all.is_empty() {
                ui.label("There is nothing else on this card yet: draw a button first.");
            }
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for l in all.iter().rev().filter(|l| !l.name.trim().is_empty()) {
                    if ui.button(&l.name).clicked() {
                        picked = Some(l.id);
                        ui.close();
                    }
                }
            });
        })
        .response
        .on_hover_text("Pick what opens it when it is clicked");
        let Some(by) = picked else { return };
        let stack = self.session.stack();
        let (Some((_, w)), Some((_, opener))) = (stack.find_widget(id), stack.find_widget(by)) else { return };
        let toggle = !w.window.is_some_and(|win| win.click_away);
        let action = hs_doc::Action::OpenWindow { window: hs_doc::ObjectRef::Named { name: w.name.clone() }, toggle };
        let mut rules = opener.logic.rules.clone();
        rules.push(hs_doc::Rule { event: "mouseUp".into(), actions: vec![action], ..hs_doc::Rule::default() });
        self.run("logic.set", json!({"target": by.0, "rules": rules}));
    }

    /// Puts a small × into the corner of the window `id` that closes it.
    fn close_button(&mut self, id: WidgetId) {
        let stack = self.session.stack();
        let Some((_, w)) = stack.find_widget(id).filter(|(_, w)| w.kind == WidgetKind::Frame) else { return };
        let side = stack.screen.as_ref().map_or(28.0, |s| s.least.max(28.0));
        let (x, y) = (w.frame.x1 - side - 6.0, w.frame.y0 + 6.0);
        self.run("window.open", json!({"window": id.0}));
        let rules = json!([{"event": "mouseUp", "actions": [{"do": "closeWindow"}]}]);
        let p = json!({"kind": "button", "name": "Close", "words": "\u{d7}", "x": x, "y": y, "width": side, "height": side,
            "style": {"fill": "#00000000", "stroke": null, "textColor": "#20303f", "fontSize": 20}, "pins": {"horizontal": "end"}, "rules": rules});
        self.run("widget.prebuilt", p);
        self.run("widget.select", json!({"ids": [id.0]}));
    }
}

/// How far a window that has just opened is on its way in, from 0 to 1, after `seconds`; and how much further it has to come.
pub(crate) fn coming(win: Window, size: hs_geom::Size, seconds: f64) -> Option<(f64, Vec2)> {
    const TAKES: f64 = 0.16;
    if seconds >= TAKES {
        return None;
    }
    let t = (seconds / TAKES).clamp(0.0, 1.0);
    // Fast at first, then slower.
    let t = 1.0 - (1.0 - t).powi(3);
    let left = 1.0 - t;
    let (w, h) = (size.width * left, size.height * left);
    let by = match (win.kind, win.edge) {
        (WindowKind::Side, Edge::Left) => vec2(-w as f32, 0.0),
        (WindowKind::Side, Edge::Right) => vec2(w as f32, 0.0),
        (WindowKind::Side, Edge::Top) => vec2(0.0, -h as f32),
        (WindowKind::Side, Edge::Bottom) => vec2(0.0, h as f32),
        (WindowKind::Dropdown, _) => vec2(0.0, -8.0 * left as f32),
        (WindowKind::PopUp, _) => vec2(0.0, 10.0 * left as f32),
    };
    Some((t, by))
}

#[cfg(test)]
mod tests {
    use egui::{Key, Modifiers, Pos2, vec2};
    use hs_doc::{WidgetId, WindowKind};
    use serde_json::json;

    use crate::hand::Hand;
    use crate::tools::Tool;

    fn on_card(h: &mut Hand, x: f64, y: f64) -> Pos2 {
        let r = h.app.windows.card.unwrap();
        r.min + vec2(x as f32, y as f32) * (r.width() / h.app.session.stack().card_size.width as f32)
    }

    fn open(h: &Hand) -> Vec<String> {
        h.app.session.stack().open_windows(h.app.session.current).iter().map(|(_, w)| w.name.clone()).collect()
    }

    fn drawn(h: &mut Hand, from: (f64, f64), to: (f64, f64)) -> u64 {
        h.key(Key::F, Modifiers::NONE);
        let (a, b) = (on_card(h, from.0, from.1), on_card(h, to.0, to.1));
        h.drag(a, b);
        h.app.session.selection[0].0
    }

    #[test]
    fn a_frame_is_asked_about_once_and_becomes_a_window() {
        let mut h = Hand::new(hs_engine::Session::untitled());
        let first = drawn(&mut h, (60.0, 60.0), (200.0, 160.0));
        assert!(h.sees("What is this frame?"));
        h.press_any("Box");
        assert!(!h.sees("What is this frame?") && h.widget(first).window.is_none());
        // Drawing on goes on without an answer.
        let second = drawn(&mut h, (300.0, 150.0), (560.0, 400.0));
        assert!(h.sees("What is this frame?") && h.app.tool != Tool::Select);
        h.press_any("Pop-up");
        h.rest(4);
        let w = h.widget(second);
        assert_eq!((w.window.unwrap().kind, w.name.clone(), w.shows()), (WindowKind::PopUp, format!("Pop-up {second}"), true));
        assert!(h.app.tool == Tool::Select && !h.sees("What is this frame?"));
        // What is drawn in it is in it; what comes from elsewhere as well, and where it can be seen.
        h.key(Key::T, Modifiers::NONE);
        let at = on_card(&mut h, 330.0, 200.0);
        h.click_at(at, 1);
        h.type_text("Sure");
        h.key(Key::Escape, Modifiers::NONE);
        h.rest(2);
        h.app.run("widget.prebuilt", json!({"kind": "button", "x": 40, "y": 40}));
        h.rest(2);
        let w = h.widget(second).clone();
        assert_eq!(w.children.len(), 2, "{:?}", w.children.iter().map(|c| &c.name).collect::<Vec<_>>());
        assert!(w.children[1].frame.x0 >= 0.0 && w.children[1].frame.x1 <= w.frame.width(), "{:?}", w.children[1].frame);
        h.key(Key::Z, Modifiers::COMMAND);
        h.rest(2);
        assert_eq!(h.widget(second).children.len(), 1, "one step back");
        // A press beside it puts it away and does nothing else; its tab brings it back, with the panel for it.
        h.key(Key::V, Modifiers::NONE);
        let beside = on_card(&mut h, 100.0, 100.0);
        h.click_at(beside, 1);
        h.rest(2);
        assert_eq!((open(&h), h.app.session.selection.clone()), (Vec::<String>::new(), vec![]));
        h.click_at(beside, 1);
        assert_eq!(h.app.session.selection, [WidgetId(first)], "now it is for what is on the card");
        h.press_any(&format!("      Pop-up {second}"));
        h.rest(2);
        assert_eq!((open(&h).len(), h.app.session.selection.clone()), (1, vec![WidgetId(second)]));
        assert!(!h.in_panel("Along").is_empty() || !h.in_panel("Opened by").is_empty(), "{:?}", h.panel());
        assert!(!h.in_panel("nothing yet").is_empty(), "{:?}", h.panel());
    }

    #[test]
    fn the_panel_says_what_opens_and_closes_it() {
        let mut h = Hand::new(hs_engine::Session::untitled());
        let go = h.run("widget.prebuilt", json!({"kind": "button", "name": "Go", "words": "Go", "x": 60, "y": 60}))["id"].as_u64().unwrap();
        let menu = drawn(&mut h, (300.0, 200.0), (460.0, 380.0));
        h.press_any("Dropdown");
        h.rest(4);
        h.press("+ A click on\u{2026}");
        h.press_any("Go");
        h.rest(3);
        assert_eq!(h.widget(go).logic.rules.len(), 1, "{:?}", h.app.status);
        assert!(!h.in_panel("Go: clicked").is_empty(), "{:?}", h.panel());
        h.press("+ Close button");
        h.rest(3);
        assert_eq!((h.widget(menu).children[0].name.as_str(), h.app.session.selection.clone()), ("Close", vec![WidgetId(menu)]));
        // As a side panel it lies along the edge it is told.
        h.press("Side panel");
        h.rest(3);
        h.press("Right");
        h.rest(3);
        let f = h.widget(menu).frame;
        assert_eq!((f.x1, f.y0, f.y1), (800.0, 0.0, 600.0));
        h.press("Make it a box again");
        h.rest(3);
        assert!(h.widget(menu).window.is_none() && h.in_panel("+ Close button").is_empty());
    }

    #[test]
    fn in_use_it_opens_and_a_click_beside_it_or_esc_closes_it() {
        let mut h = Hand::new(hs_engine::Session::untitled());
        let count = json!([{"event": "mouseUp", "actions": [{"do": "script", "code": "add 1 to text \"Count\""}]}]);
        h.run("widget.add", json!({"kind": "text", "name": "Count", "text": "0", "x": 20, "y": 500}));
        h.run("widget.prebuilt", json!({"kind": "button", "name": "Behind", "words": "Behind", "x": 600, "y": 500, "rules": count}));
        let menu = h.run("widget.add", json!({"kind": "frame", "name": "Menu", "x": 300, "y": 300, "width": 160, "height": 120, "window": "popUp"}))
            ["id"]
            .as_u64()
            .unwrap();
        h.run("widget.prebuilt", json!({"kind": "button", "name": "Go", "words": "Go", "x": 60, "y": 60, "rules": [{"event": "mouseUp", "actions": [{"do": "openWindow", "window": {"object": "named", "name": "Menu"}}]}]}));
        h.run("widget.add", json!({"kind": "field", "name": "Name", "parent": menu, "x": 10, "y": 10, "width": 120, "height": 28}));
        h.run("widget.select", json!({"ids": []}));
        h.run("mode.set", json!({"mode": "browse"}));
        h.rest(4);
        let count = |h: &Hand| {
            let s = h.app.session.stack();
            s.cards[0].widgets.iter().find(|w| w.name == "Count").unwrap().prop("text").as_text()
        };
        h.press_any("Go");
        h.rest(6);
        assert_eq!(open(&h), ["Menu"]);
        // The button behind it does nothing; the press closes the window; the next one is the button's.
        h.press_any("Behind");
        assert_eq!((open(&h).len(), count(&h)), (0, "0".to_string()));
        h.press_any("Behind");
        assert_eq!(count(&h), "1");
        // Typing in it, then Esc: the field first, then the window. What was typed stays.
        h.press_any("Go");
        h.rest(6);
        let field = on_card(&mut h, 360.0, 324.0);
        h.click_at(field, 1);
        h.rest(2);
        h.type_text("Ada");
        h.key(Key::Enter, Modifiers::NONE);
        h.rest(2);
        h.key(Key::Escape, Modifiers::NONE);
        h.rest(2);
        assert!(open(&h).is_empty());
        assert_eq!(h.widget(menu).children[0].prop("text").as_text(), "Ada");
        // One that has to be answered stays, whatever is pressed beside it; the arrow keys do not leave it either.
        h.run("mode.set", json!({"mode": "edit"}));
        h.run("widget.set", json!({"id": menu, "window": {"clickAway": false}}));
        h.run("card.new", json!({}));
        h.run("card.go", json!({"to": "first"}));
        h.run("mode.set", json!({"mode": "browse"}));
        h.rest(4);
        h.press_any("Go");
        h.rest(6);
        h.press_any("Behind");
        h.key(Key::Escape, Modifiers::NONE);
        h.key(Key::ArrowRight, Modifiers::NONE);
        h.rest(2);
        assert_eq!((open(&h), count(&h)), (vec!["Menu".to_string()], "1".into()));
        assert_eq!(h.app.session.current, h.app.session.stack().cards[0].id);
    }

    #[test]
    fn a_finished_program_has_them_too() {
        let mut s = hs_engine::Session::untitled();
        let mut run = |cmd: &str, p| s.execute(cmd, &p).unwrap()["id"].clone();
        let opens = |name: &str| json!([{"event": "mouseUp", "actions": [{"do": "openWindow", "window": {"object": "named", "name": name}}]}]);
        run("widget.prebuilt", json!({"kind": "button", "words": "Bread", "x": 600, "y": 40, "width": 140, "height": 40, "rules": opens("Kinds")}));
        run("widget.prebuilt", json!({"kind": "button", "words": "Order", "x": 60, "y": 40, "width": 140, "height": 40, "rules": opens("Sure")}));
        let kinds = run("widget.add", json!({"kind": "frame", "name": "Kinds", "x": 0, "y": 400, "width": 240, "height": 100, "window": "dropdown"}));
        run("widget.add", json!({"kind": "text", "text": "Rye", "parent": kinds, "x": 10, "y": 10}));
        let must = json!({"kind": "popUp", "clickAway": false});
        let sure = run("widget.add", json!({"kind": "frame", "name": "Sure", "x": 250, "y": 200, "width": 300, "height": 160, "window": must}));
        let closes = json!([{"event": "mouseUp", "actions": [{"do": "closeWindow"}]}]);
        run("widget.prebuilt", json!({"kind": "button", "words": "Yes", "parent": sure, "x": 90, "y": 90, "rules": closes}));
        let mut h = Hand::new(s);
        h.app.player = true;
        h.rest(4);
        assert!(!h.sees("Rye") && !h.sees("Yes") && !h.sees("      Kinds"), "{:?}", h.texts());
        h.press_any("Bread");
        h.rest(6);
        // Under its button, and moved in to stay on the card.
        let (box_at, words) = (on_card(&mut h, 570.0, 94.0), h.texts().into_iter().find(|(t, _)| t == "Rye").unwrap().1);
        let inside = words.min - box_at;
        assert!((0.0..16.0).contains(&inside.x) && (0.0..16.0).contains(&inside.y), "{words:?} {box_at:?}");
        h.key(Key::Escape, Modifiers::NONE);
        h.rest(2);
        assert!(open(&h).is_empty());
        h.press_any("Order");
        h.rest(6);
        h.press_any("Bread");
        assert_eq!(open(&h), ["Sure"], "it has to be answered");
        h.press_any("Yes");
        h.rest(2);
        assert!(open(&h).is_empty() && !h.sees("Yes"));
    }

    #[test]
    fn the_list_shows_a_window_and_puts_it_away() {
        let mut h = Hand::new(hs_engine::Session::untitled());
        let menu = h.run("widget.add", json!({"kind": "frame", "name": "Menu", "x": 300, "y": 300, "width": 160, "height": 120, "window": "popUp"}))
            ["id"]
            .as_u64()
            .unwrap();
        let inner = h.run("widget.add", json!({"kind": "text", "name": "Inner", "parent": menu}))["id"].as_u64().unwrap();
        let other = h.run("widget.add", json!({"kind": "rectangle", "name": "Other", "x": 20, "y": 20}))["id"].as_u64().unwrap();
        h.rest(2);
        assert!(open(&h).is_empty(), "what is on the card was made last");
        h.run("widget.select", json!({"ids": [inner]}));
        h.rest(2);
        assert_eq!(open(&h), ["Menu"], "it opens for what is picked in it");
        // Another window comes instead of it, not over it.
        let second = h.run("widget.add", json!({"kind": "frame", "name": "Second", "x": 100, "y": 100, "window": "side"}))["id"].as_u64().unwrap();
        h.run("widget.select", json!({"ids": [second]}));
        h.rest(2);
        assert_eq!(open(&h), ["Second"]);
        h.run("widget.select", json!({"ids": [other]}));
        h.rest(2);
        assert!(open(&h).is_empty());
        let line = |h: &Hand, what: &str| h.app.lights.buttons.iter().rfind(|(n, _)| *n == format!("{what} {menu}")).map(|b| b.1.center());
        let at = line(&h, "layer").unwrap();
        h.frame(vec![egui::Event::PointerMoved(at)]);
        h.rest(2);
        let eye = line(&h, "eye").unwrap();
        h.click_at(eye, 1);
        h.rest(2);
        assert_eq!(open(&h), ["Menu"]);
        assert!(h.widget(menu).visible, "the eye shows it, and does not hide it");
    }
}
