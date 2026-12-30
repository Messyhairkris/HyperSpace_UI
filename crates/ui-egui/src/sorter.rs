//! The card sorter: every card in stack order as a small picture between its two bands, the plan on
//! the left and the logic on the right (crate::band); sections, drag to reorder.

use egui::{Color32, Pos2, RichText, Sense, Stroke, StrokeKind, Vec2};
use hs_doc::{Card, CardId, SectionId};
use hs_engine::cmd::switch::{Holds, on_card};
use hs_layout::layout_card;
use hs_render::render_card;
use serde_json::json;

use crate::app::EditorApp;
use crate::band::Band;
use crate::paint::{self, View};

const THUMB_WIDTH: f32 = 140.0;
/// The most a picture is high: a phone's is narrower, so that several cards are in sight.
const THUMB_HEIGHT: f32 = 170.0;
/// How wide the bands of the plan and the logic are.
const BAND: f32 = 14.0;

/// What a card's bands say: what its logic holds, whether that is switched off, and whether
/// anything is written about it; and how many notes pinned to it are still to be done.
pub(crate) type Marks = (CardId, Holds, bool, bool, usize);

/// What the user asked for while the list was drawn; applied afterwards.
enum Act {
    NewCard,
    Go(CardId, Band),
    Switch(CardId, bool),
    Move { from: usize, to: usize },
    Duplicate(CardId),
    Delete(CardId),
    Mark(CardId),
    NewSection(CardId),
    StartRename(SectionId, String),
    Rename(SectionId, String),
    DeleteSection(SectionId),
}

/// What each card of `stack` looks like.
pub(crate) fn display_lists(stack: &hs_doc::Stack) -> Vec<(CardId, Vec<hs_render::DrawCmd>)> {
    stack
        .cards
        .iter()
        .filter_map(|c| {
            let layout = layout_card(stack, c.id)?;
            Some((c.id, render_card(stack, c.id, &layout)?))
        })
        .collect()
}

impl EditorApp {
    /// Every card's display list, recomputed when the session changes.
    fn refresh_thumbs(&mut self) {
        let rev = self.session.revision();
        if self.thumbs.as_ref().is_some_and(|(r, _)| *r == rev) {
            return;
        }
        self.thumbs = Some((rev, display_lists(self.session.stack())));
        let stack = self.session.stack();
        self.sorter.marks =
            stack.cards.iter().map(|c| (c.id, on_card(stack, c.id), c.logic.off, stack.is_planned(c.id), stack.open_notes(c.id).count())).collect();
    }

    /// The band of `card` on one side of its picture; `true` when it was clicked.
    fn band_of(&self, ui: &mut egui::Ui, card: &Card, band: Band, high: f32, (_, holds, off, planned, _): &Marks) -> bool {
        let (rect, r) = ui.allocate_exact_size(Vec2::new(BAND, high), Sense::click());
        let here = card.id == self.session.current && band == self.band;
        let grey = band == Band::Logic && *off;
        let colour = if grey { Color32::from_rgb(0x8A, 0x94, 0xA0) } else { band.colour(&self.palette) };
        let says = match band {
            Band::Plan if *planned => "what it is for".to_string(),
            Band::Plan => "nothing written yet".into(),
            _ if *off => "switched off".into(),
            _ if holds.waiting > 0 => format!("{} waiting for you", holds.waiting),
            _ => match holds.things() {
                0 => "nothing yet".into(),
                1 => "1 thing".into(),
                n => format!("{n} things"),
            },
        };
        let title = format!("{} of {}", band.name(), card.name);
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, here, format!("{title}: {says}")));
        ui.painter().rect_filled(
            rect,
            0.0,
            colour.gamma_multiply(if here {
                1.0
            } else if r.hovered() {
                0.8
            } else {
                0.42
            }),
        );
        let ink = if here || r.hovered() { self.palette.band_text } else { self.palette.text };
        let c = rect.center();
        if band == Band::Plan && *planned {
            // Written lines.
            for (i, w) in [6.0, 6.0, 3.0].into_iter().enumerate() {
                let y = c.y - 4.0 + 4.0 * i as f32;
                ui.painter().line_segment([Pos2::new(c.x - 3.0, y), Pos2::new(c.x - 3.0 + w, y)], Stroke::new(1.3, ink));
            }
        }
        if band == Band::Logic && holds.things() > 0 {
            ui.painter().text(c, egui::Align2::CENTER_CENTER, holds.things(), egui::FontId::proportional(10.5), ink);
            if holds.waiting > 0 {
                ui.painter().circle(rect.center_top() + Vec2::new(0.0, 8.0), 3.5, self.palette.accent, Stroke::new(1.0, Color32::WHITE));
            }
        }
        if r.has_focus() {
            ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.5, self.palette.focus), StrokeKind::Inside);
        }
        r.on_hover_text(format!("{title}: {says}\n{} goes there", band.key())).clicked()
    }

    pub(crate) fn card_sorter(&mut self, ui: &mut egui::Ui) {
        if self.unbegun() {
            ui.heading("Cards");
            ui.separator();
            ui.label(RichText::new("Cards appear here.").color(self.palette.text_muted));
            return;
        }
        self.refresh_thumbs();
        let mut acts = Vec::new();
        ui.horizontal(|ui| {
            ui.heading("Cards");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("+ Section").on_hover_text("Start a section at the current card").clicked() {
                    acts.push(Act::NewSection(self.session.current));
                }
                if ui.button("+").on_hover_text("New card after this one").clicked() {
                    acts.push(Act::NewCard);
                }
            });
        });
        ui.separator();
        let size = self.session.stack().card_size;
        let (wide, high) = (size.width.max(1.0) as f32, size.height.max(1.0) as f32);
        let zoom = (THUMB_WIDTH / wide).min(THUMB_HEIGHT / high);
        let thumb = Vec2::new(wide * zoom, (high * zoom).max(20.0));
        egui::ScrollArea::vertical().id_salt("sorter").show(ui, |ui| {
            let stack = self.session.stack();
            let empty = Vec::new();
            for (i, card) in stack.cards.iter().enumerate() {
                if let Some(section) = stack.sections.iter().find(|s| s.starts_at == card.id) {
                    self.section_header(ui, section.id, &section.name, &mut acts);
                }
                let current = card.id == self.session.current;
                let marks = self.sorter.marks.iter().find(|m| m.0 == card.id).copied().unwrap_or((card.id, Holds::default(), false, false, 0));
                let cmds = self.thumbs.as_ref().and_then(|(_, l)| l.iter().find(|(id, _)| *id == card.id)).map_or(&empty, |(_, c)| c);
                // The picture takes clicks and drags both: something to drag laid over it, as
                // `dnd_drag_source` does, would leave it no clicks.
                let row = ui.push_id(("card-row", card.id), |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(((THUMB_WIDTH - thumb.x) / 2.0).max(0.0));
                        if self.band_of(ui, card, Band::Plan, thumb.y, &marks) {
                            acts.push(Act::Go(card.id, Band::Plan));
                        }
                        let (rect, resp) = ui.allocate_exact_size(thumb, Sense::click_and_drag());
                        let here = current && self.band == Band::Design;
                        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, here, format!("Design of {}", card.name)));
                        paint::paint(&ui.painter_at(rect), View { origin: rect.min, zoom }, cmds);
                        resp.dnd_set_drag_payload(i);
                        if resp.dragged()
                            && let Some(at) = ui.input(|i| i.pointer.latest_pos())
                        {
                            // A small copy goes with the pointer.
                            let held = egui::Rect::from_min_size(at + Vec2::new(10.0, 6.0), thumb * 0.6);
                            let top = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, resp.id)).with_clip_rect(held);
                            paint::paint(&top, View { origin: held.min, zoom: zoom * 0.6 }, cmds);
                            top.rect_stroke(held, 2.0, Stroke::new(2.0, self.palette.accent), StrokeKind::Inside);
                        }
                        if self.band_of(ui, card, Band::Logic, thumb.y, &marks) {
                            acts.push(Act::Go(card.id, Band::Logic));
                        }
                        let (edge, width) = if current { (self.palette.accent, 2.0) } else { (self.palette.border, 1.0) };
                        ui.painter().rect_stroke(rect.expand2(Vec2::new(BAND, 0.0)), 2.0, Stroke::new(width, edge), StrokeKind::Outside);
                        if card.marked {
                            ui.painter().circle_filled(rect.right_top() + Vec2::new(-7.0, 7.0), 4.0, Color32::from_rgb(0xff, 0xc5, 0x3d));
                        }
                        if marks.4 > 0 {
                            let at = egui::Rect::from_min_size(rect.min + Vec2::splat(3.0), Vec2::splat(15.0));
                            crate::notes::paint_pin(&ui.painter_at(rect), at, marks.4 as u32, 1.0);
                        }
                        let bg = stack.background(card.background).map_or("?", |b| b.name.as_str());
                        let notes = match marks.4 {
                            0 => String::new(),
                            1 => "\n1 note to do".into(),
                            n => format!("\n{n} notes to do"),
                        };
                        let resp = resp.on_hover_text(format!("{}\n{} on {bg}{notes}", card.name, card.id));
                        if resp.clicked() {
                            acts.push(Act::Go(card.id, Band::Design));
                        }
                        resp.context_menu(|ui| {
                            if ui.button("Duplicate").clicked() {
                                acts.push(Act::Duplicate(card.id));
                                ui.close();
                            }
                            if ui.button(if card.marked { "Unmark" } else { "Mark" }).clicked() {
                                acts.push(Act::Mark(card.id));
                                ui.close();
                            }
                            if ui.button("Start a section here").clicked() {
                                acts.push(Act::NewSection(card.id));
                                ui.close();
                            }
                            ui.separator();
                            if ui.add_enabled(stack.cards.len() > 1, egui::Button::new("Delete card")).clicked() {
                                acts.push(Act::Delete(card.id));
                                ui.close();
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.set_width(THUMB_WIDTH + 2.0 * BAND);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            // A switch only where there is something to switch.
                            if marks.1.things() > 0 || marks.2 {
                                let mut on = !marks.2;
                                let hint =
                                    if on { "Switch off everything this card does. Nothing is lost" } else { "Switch on again what this card does" };
                                if ui.checkbox(&mut on, RichText::new("logic").small()).on_hover_text(hint).changed() {
                                    acts.push(Act::Switch(card.id, on));
                                }
                            }
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.label(RichText::new((i + 1).to_string()).small().color(self.palette.text_muted));
                                ui.add(egui::Label::new(RichText::new(&card.name).small()).truncate());
                            });
                        });
                    });
                });
                if let Some(from) = row.response.dnd_hover_payload::<usize>().filter(|from| **from != i) {
                    // Where it will go: before this one, or after it when it comes from above.
                    let r = row.response.rect;
                    let y = if *from > i { r.top() - 3.0 } else { r.bottom() + 3.0 };
                    ui.painter().hline(r.x_range(), y, Stroke::new(3.0, self.palette.accent));
                }
                if let Some(from) = row.response.dnd_release_payload::<usize>() {
                    acts.push(Act::Move { from: *from, to: i });
                }
                ui.add_space(4.0);
            }
        });
        for act in acts {
            self.apply(act);
        }
    }

    fn section_header(&self, ui: &mut egui::Ui, id: SectionId, name: &str, acts: &mut Vec<Act>) {
        match &self.sorter.renaming {
            Some((rid, text)) if *rid == id => {
                let mut text = text.clone();
                let r = ui.text_edit_singleline(&mut text);
                r.request_focus();
                if r.lost_focus() {
                    acts.push(Act::Rename(id, text));
                } else if r.changed() {
                    acts.push(Act::StartRename(id, text));
                }
            }
            _ => {
                let r = ui.add(egui::Label::new(RichText::new(name).strong().color(self.palette.text_muted)).sense(Sense::click()));
                if r.double_clicked() {
                    acts.push(Act::StartRename(id, name.to_string()));
                }
                r.on_hover_text("Double-click to rename; right-click for more").context_menu(|ui| {
                    if ui.button("Rename").clicked() {
                        acts.push(Act::StartRename(id, name.to_string()));
                        ui.close();
                    }
                    if ui.button("Delete section").clicked() {
                        acts.push(Act::DeleteSection(id));
                        ui.close();
                    }
                });
            }
        }
    }

    fn apply(&mut self, act: Act) {
        match act {
            Act::NewCard => {
                self.run("card.new", json!({}));
            }
            Act::Go(id, band) => self.go_to(Some(id), band),
            Act::Switch(id, on) => {
                self.run("logic.switch", json!({"target": {"card": id.0}, "on": on}));
            }
            Act::Move { from, to } if from != to => {
                if let Some(card) = self.session.stack().cards.get(from).map(|c| c.id) {
                    self.run("card.move", json!({"id": card.0, "to": to}));
                }
            }
            Act::Move { .. } => {}
            Act::Duplicate(id) => {
                self.run("card.duplicate", json!({"id": id.0}));
            }
            Act::Delete(id) => {
                self.run("card.delete", json!({"id": id.0}));
            }
            Act::Mark(id) => {
                self.run("card.mark", json!({"id": id.0}));
            }
            Act::NewSection(at) => {
                if let Some(r) = self.run("section.new", json!({"at": at.0}))
                    && let Some(id) = r["id"].as_u64()
                {
                    let name = self.session.stack().sections.iter().find(|s| s.id.0 == id).map(|s| s.name.clone()).unwrap_or_default();
                    self.sorter.renaming = Some((SectionId(id), name));
                }
            }
            Act::StartRename(id, text) => self.sorter.renaming = Some((id, text)),
            Act::Rename(id, text) => {
                self.sorter.renaming = None;
                if !text.trim().is_empty() {
                    self.run("section.rename", json!({"id": id.0, "name": text.trim()}));
                }
            }
            Act::DeleteSection(id) => {
                self.run("section.delete", json!({"id": id.0}));
            }
        }
    }
}
