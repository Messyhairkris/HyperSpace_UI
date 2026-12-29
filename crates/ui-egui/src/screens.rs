//! The screen a stack is made for, while designing: its name in the top bar, the edges its system
//! keeps for itself drawn on the card, and what will not work there marked on the card and said in
//! the panel, with a button that puts it right where one can.

use egui::{Align2, Color32, FontId, RichText, Shape, Stroke, Ui, pos2, vec2};
use hs_doc::{CardId, WidgetId};
use hs_engine::Mode;
use hs_engine::cmd::screen::{Fault, Remark, remarks};
use hs_layout::CardLayout;
use serde_json::json;

use crate::app::EditorApp;
use crate::paint::View;

/// The most remarks listed under the screen's name.
const LISTED: usize = 8;

/// What was found, and the session revision and card it was found on.
pub(crate) type Found = (u64, CardId, Vec<Remark>);

impl EditorApp {
    /// What on the card being edited will not work well on the stack's screen.
    pub(crate) fn remarks(&mut self) -> &[Remark] {
        let key = (self.session.revision(), self.session.current);
        if self.found.as_ref().is_none_or(|(r, c, _)| (*r, *c) != key) {
            self.found = Some((key.0, key.1, remarks(self.session.stack(), key.1)));
        }
        self.found.as_ref().map_or(&[], |(_, _, found)| found)
    }

    /// The screen's name and size at the right of the top bar, with a menu.
    pub(crate) fn screen_chip(&mut self, ui: &mut Ui) {
        let stack = self.session.stack();
        let size = format!("{} × {}", stack.card_size.width, stack.card_size.height);
        let (label, edges) = match &stack.screen {
            Some(s) if s.name == size => (size, false),
            Some(s) => (format!("{}  ·  {size}", s.name), s.free(stack.card_size).is_some()),
            None => (size, false),
        };
        let edit = self.session.mode == Mode::Edit;
        let found: Vec<Remark> = if edit { self.remarks().to_vec() } else { Vec::new() };
        let mut go = None;
        ui.menu_button(label, |ui| {
            if ui.button("Another screen…").on_hover_text("A phone, a tablet, a computer or a size of your own, for every card").clicked() {
                ui.close();
                self.pick_screen(None);
            }
            if edges {
                let mut on = self.settings.shows_edges();
                if ui.checkbox(&mut on, "Show the edges it keeps for itself").changed() {
                    self.settings.show_edges(on);
                }
            }
            if !found.is_empty() {
                ui.separator();
                ui.label(RichText::new("On this card, to look at").color(self.palette.text_muted));
                for r in found.iter().take(LISTED) {
                    if ui.button(format!("{}: {}", r.name, short(r))).on_hover_text(&r.words).clicked() {
                        go = Some(r.id);
                        ui.close();
                    }
                }
                if found.len() > LISTED {
                    ui.label(format!("and {} more", found.len() - LISTED));
                }
            }
        })
        .response
        .on_hover_text("The screen every card is made for");
        if !found.is_empty() {
            let text = RichText::new(format!("{} to look at", found.len())).color(self.palette.action);
            ui.label(text).on_hover_text("Things on this card that will not work well on this screen: click its name");
        }
        if let Some(id) = go {
            self.go_to_widget(id);
            self.go_to(None, crate::band::Band::Design);
        }
    }

    /// The strips the screen's system keeps for itself, over the card.
    pub(crate) fn paint_edges(&self, painter: &egui::Painter, view: View) {
        let stack = self.session.stack();
        let Some(free) = stack.screen.as_ref().and_then(|s| s.free(stack.card_size)).filter(|_| self.settings.shows_edges()) else { return };
        let (w, h) = (stack.card_size.width, stack.card_size.height);
        let tint = Color32::from_rgba_unmultiplied(0x60, 0x70, 0x80, 34);
        let line = Stroke::new(1.0, self.palette.accent.gamma_multiply(0.8));
        let quiet = self.palette.text_muted;
        let strip = |r: [f64; 4]| painter.rect_filled(view.rect(hs_geom::Rect::new(r[0], r[1], r[2], r[3])), 0.0, tint);
        let dashed = |a: [f64; 2], b: [f64; 2]| {
            painter.extend(Shape::dashed_line(&[view.pos(a[0], a[1]), view.pos(b[0], b[1])], line, 5.0, 4.0));
        };
        let name = |y: f64, text: &str| {
            let at = view.pos(w, y) + vec2(8.0, 0.0);
            painter.text(at, Align2::LEFT_CENTER, text, FontId::proportional(11.0), quiet);
        };
        if free.y0 > 0.0 {
            strip([0.0, 0.0, w, free.y0]);
            dashed([0.0, free.y0], [w, free.y0]);
            name(free.y0 / 2.0, "its clock and camera");
        }
        if free.y1 < h {
            strip([0.0, free.y1, w, h]);
            dashed([0.0, free.y1], [w, free.y1]);
            name((free.y1 + h) / 2.0, "its own bar");
        }
        if free.x0 > 0.0 {
            strip([0.0, 0.0, free.x0, free.y1]);
            dashed([free.x0, 0.0], [free.x0, free.y1]);
        }
        if free.x1 < w {
            strip([free.x1, 0.0, w, free.y1]);
            dashed([free.x1, 0.0], [free.x1, free.y1]);
        }
    }

    /// A small mark at the corner of each object there is a remark about.
    pub(crate) fn paint_remarks(&mut self, painter: &egui::Painter, view: View, layout: &CardLayout) {
        let ids: Vec<WidgetId> = self.remarks().iter().map(|r| r.id).collect();
        for b in ids.iter().filter_map(|id| layout.placed(*id)).map(hs_layout::Placed::bounds) {
            let at = view.pos(b.x1, b.y0);
            painter.circle(at, 7.0, self.palette.action, Stroke::new(1.0, Color32::WHITE));
            painter.line_segment([at - vec2(0.0, 3.5), at + vec2(0.0, 1.0)], Stroke::new(1.8, Color32::WHITE));
            painter.circle_filled(pos2(at.x, at.y + 3.5), 1.1, Color32::WHITE);
        }
    }

    /// In the panel: what will not work about the object `id`, and a way to put it right.
    pub(crate) fn remark_rows(&mut self, ui: &mut Ui, id: WidgetId) {
        let mine: Vec<Remark> = self.remarks().iter().filter(|r| r.id == id).cloned().collect();
        for r in mine {
            let mut words = r.words.chars();
            let words = words.next().map_or(String::new(), |c| c.to_uppercase().chain(words).collect());
            ui.label(RichText::new(words).color(self.palette.action));
            match r.fault {
                Fault::Small { least } => {
                    let hint = "The artwork grows with it, about the same middle";
                    if ui.small_button("Make it big enough").on_hover_text(hint).clicked() {
                        self.make_big_enough(id, least);
                    }
                }
                Fault::Covered { by } => {
                    if ui.small_button("Move it clear").on_hover_text("Just inside the dashed line").clicked() {
                        self.move_clear(id, by);
                    }
                }
            }
        }
    }

    /// Makes `id` at least `least` wide and high, about the same middle.
    fn make_big_enough(&mut self, id: WidgetId, least: f64) {
        let Some((_, w)) = self.session.stack().find_widget(id) else { return };
        let (f, c) = (w.frame, w.frame.center());
        let (wide, high) = (f.width().max(least), f.height().max(least));
        self.run("widget.set", json!({"id": id.0, "x": c.x - wide / 2.0, "y": c.y - high / 2.0, "width": wide, "height": high}));
    }

    /// Moves `id` off the edge `by`, just inside what is the app's own.
    fn move_clear(&mut self, id: WidgetId, by: &str) {
        let stack = self.session.stack();
        let free = stack.screen.as_ref().and_then(|s| s.free(stack.card_size));
        let at = self.layout().and_then(|l| l.placed(id)).map(hs_layout::Placed::bounds);
        let (Some(free), Some(b)) = (free, at) else { return };
        let (dx, dy) = match by {
            "top" => (0.0, free.y0 - b.y0),
            "bottom" => (0.0, free.y1 - b.y1),
            "left" => (free.x0 - b.x0, 0.0),
            _ => (free.x1 - b.x1, 0.0),
        };
        self.run("widget.nudge", json!({"ids": [id.0], "dx": dx, "dy": dy}));
    }
}

/// A remark in two or three words.
fn short(r: &Remark) -> String {
    match r.fault {
        Fault::Small { .. } => "too small".into(),
        Fault::Covered { by } => format!("covered at the {by}"),
    }
}
