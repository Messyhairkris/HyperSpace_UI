//! A new stack begins empty: no card, one tool. The first frame drawn asks what the stack is for,
//! and becomes its first card in that screen's size, as every card after it does. The same choice
//! can be made again from the screen's name in the top bar (crate::screens).

use egui::{Align2, Color32, FontId, Key, Modifiers, Pos2, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, vec2};
use hs_doc::Stack;
use hs_doc::screen::{Input, KNOWN};
use serde_json::{Value, json};

use crate::app::EditorApp;
use crate::sections::{number, row};
use crate::settings::MyScreen;

/// A frame smaller than this (points) was a click.
const CLICK: f32 = 8.0;

const TILE: Vec2 = Vec2::new(152.0, 52.0);

/// The empty start, and the choice of a screen.
#[derive(Default)]
pub(crate) struct Start {
    /// New stacks begin empty. The program's own window says so; a test or a photo when it wants to.
    pub(crate) on: bool,
    /// The first frame being drawn, corner to corner (points of the window).
    drawing: Option<(Pos2, Pos2)>,
    pub(crate) picker: Option<Picker>,
}

/// The choice of a screen, while it is being made.
pub(crate) struct Picker {
    /// The size drawn, if one was.
    drawn: Option<(f64, f64)>,
    on_its_side: bool,
    own: MyScreen,
    /// Keep the size of one's own for the next stacks.
    keep: bool,
}

/// Something pressed in the picker.
enum Choice {
    Known(&'static str),
    Own(MyScreen),
    Forget(String),
    Never,
}

/// The size `a` to `b`, in whole points.
fn drawn_size(a: Pos2, b: Pos2) -> (f64, f64) {
    let s = egui::Rect::from_two_pos(a, b).size().round();
    (f64::from(s.x), f64::from(s.y))
}

impl EditorApp {
    /// Whether there is nothing yet: a new stack nobody has touched. Undoing everything comes back
    /// here, and a command from elsewhere, or a recovered copy, leaves it.
    pub(crate) fn unbegun(&self) -> bool {
        let s = &self.session;
        self.start.on && !self.player && s.path.is_none() && !s.can_undo() && *s.stack() == Stack::new("Untitled")
    }

    /// The keys that do something before there is a card.
    pub(crate) fn start_keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let cmd = Modifiers::COMMAND;
        let (redo, msg, open, frame) = ctx.input_mut(|i| {
            (
                i.consume_key(cmd | Modifiers::SHIFT, Key::Z) || i.consume_key(cmd, Key::Y),
                i.consume_key(cmd, Key::M),
                i.consume_key(cmd, Key::O),
                i.consume_key(Modifiers::NONE, Key::F) || i.consume_key(Modifiers::NONE, Key::Enter),
            )
        });
        if redo && self.session.can_redo() {
            self.run("edit.redo", Value::Null);
        }
        if msg {
            self.message_box.open = !self.message_box.open;
        }
        if open {
            self.open_dialog();
        }
        if frame {
            self.pick_screen(None);
        }
    }

    /// The workspace before there is a card: drag a frame anywhere, or click.
    pub(crate) fn empty_canvas(&mut self, ui: &mut Ui) {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let area = response.rect;
        painter.rect_filled(area, 0.0, self.palette.canvas);
        if self.start.picker.is_some() {
            return;
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        if response.drag_started()
            && let Some(at) = ui.input(|i| i.pointer.press_origin())
        {
            self.start.drawing = Some((at, at));
        }
        if response.dragged()
            && let (Some(at), Some((_, end))) = (ui.input(|i| i.pointer.latest_pos()), &mut self.start.drawing)
        {
            *end = at.clamp(area.min, area.max);
        }
        if let Some((a, b)) = self.start.drawing {
            let rect = egui::Rect::from_two_pos(a, b);
            painter.rect_filled(rect, 0.0, Color32::WHITE);
            painter.rect_stroke(rect, 0.0, Stroke::new(1.5, self.palette.accent), StrokeKind::Outside);
            let (w, h) = drawn_size(a, b);
            painter.text(
                rect.center_bottom() + vec2(0.0, 8.0),
                Align2::CENTER_TOP,
                format!("{w} × {h}"),
                FontId::proportional(12.0),
                self.palette.text,
            );
        } else {
            let middle = area.center();
            painter.text(middle, Align2::CENTER_BOTTOM, "Draw a frame to begin", FontId::proportional(22.0), self.palette.text);
            let more = "Drag anywhere, or click. Then say what it is for: a phone, a computer, a size of your own.";
            painter.text(middle + vec2(0.0, 10.0), Align2::CENTER_TOP, more, FontId::proportional(13.0), self.palette.text_muted);
        }
        if response.drag_stopped()
            && let Some((a, b)) = self.start.drawing.take()
        {
            let big = (b - a).abs().min_elem() >= CLICK;
            self.pick_screen(big.then(|| drawn_size(a, b)));
        } else if response.clicked() {
            self.start.drawing = None;
            self.pick_screen(None);
        }
    }

    /// Asks which screen the stack is for. `drawn`: the size of the frame just drawn.
    pub(crate) fn pick_screen(&mut self, drawn: Option<(f64, f64)>) {
        let stack = self.session.stack();
        let (width, height) = drawn.unwrap_or((stack.card_size.width, stack.card_size.height));
        let input = stack.screen.as_ref().map_or(Input::Mouse, |s| s.input);
        let own = MyScreen { name: String::new(), width: width.max(16.0), height: height.max(16.0), input };
        self.start.picker = Some(Picker { drawn, on_its_side: false, own, keep: false });
    }

    /// The choice of a screen, over everything else until it is made or given up.
    pub(crate) fn screen_picker(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.start.picker.take() else { return };
        let mine = self.settings.screens().to_vec();
        let first = self.unbegun();
        let palette = self.palette;
        let mut choice = None;
        let modal = egui::Modal::new(egui::Id::unique("screen-picker")).show(ctx, |ui| {
            ui.set_width(TILE.x * 4.0 + 24.0);
            ui.heading(if first { "What are you designing for?" } else { "What is this stack for?" });
            let say = if first {
                "Every card after the first is the same size, and the tools keep to what the screen can do."
            } else {
                "It sets the size of every card. What is on them keeps to what you told it to keep to, and Ctrl+Z puts it all back."
            };
            ui.label(RichText::new(say).color(palette.text_muted));
            // As high as it needs at once: growing frame by frame, it slid away from under the pointer.
            let room = (ctx.content_rect().height() - 170.0).max(120.0);
            egui::ScrollArea::vertical().max_height(room).min_scrolled_height(room).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                let group = |ui: &mut Ui, name: &str| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(name).color(palette.text_muted));
                };
                if let Some((w, h)) = p.drawn {
                    group(ui, "As you drew it");
                    if tile(ui, &palette, "This frame", (w, h), p.own.input).clicked() {
                        choice = Some(Choice::Own(MyScreen { name: String::new(), width: w, height: h, input: p.own.input }));
                    }
                }
                if !mine.is_empty() {
                    group(ui, "Mine");
                    ui.horizontal_wrapped(|ui| {
                        for m in &mine {
                            let r = tile(ui, &palette, &m.name, (m.width, m.height), m.input);
                            r.context_menu(|ui| {
                                if ui.button("Forget this size").clicked() {
                                    choice = Some(Choice::Forget(m.name.clone()));
                                    ui.close();
                                }
                            });
                            if r.on_hover_text("Right-click to forget it").clicked() {
                                choice = Some(Choice::Own(m.clone()));
                            }
                        }
                    });
                }
                for kind in ["Phone", "Tablet", "Computer"] {
                    group(ui, kind);
                    ui.horizontal_wrapped(|ui| {
                        for k in KNOWN.iter().filter(|k| k.group == kind) {
                            let (size, screen) = k.held(p.on_its_side && k.input == Input::Touch);
                            if tile(ui, &palette, k.name, (size.width, size.height), screen.input).clicked() {
                                choice = Some(Choice::Known(k.name));
                            }
                        }
                        if kind == "Phone" {
                            ui.checkbox(&mut p.on_its_side, "On its side").on_hover_text("Phones and tablets, held sideways");
                        }
                    });
                }
                group(ui, "A size of your own");
                own_size(ui, &mut p, &mut choice);
            });
            ui.add_space(4.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if ui.button("Cancel").clicked() {
                    choice = Some(Choice::Never);
                }
            });
        });
        if modal.should_close() && choice.is_none() {
            choice = Some(Choice::Never);
        }
        match choice {
            None => self.start.picker = Some(p),
            Some(Choice::Never) => {}
            Some(Choice::Forget(name)) => {
                self.settings.forget_screen(&name);
                self.start.picker = Some(p);
            }
            Some(Choice::Known(name)) => self.choose_screen(json!({"name": name, "side": p.on_its_side})),
            Some(Choice::Own(m)) => {
                if p.keep && !m.name.trim().is_empty() {
                    self.settings.keep_screen(m.clone());
                }
                self.choose_screen(json!({"name": m.name.trim(), "width": m.width, "height": m.height, "input": m.input}));
            }
        }
    }

    fn choose_screen(&mut self, params: Value) {
        let first = self.unbegun();
        let Some(r) = self.run("stack.screen", params) else { return };
        self.view_request = Some(crate::viewport::ViewRequest::FitCard);
        if first {
            self.tool = crate::tools::Tool::Select;
            self.status = format!("{}: every card is {} × {}", r["name"].as_str().unwrap_or_default(), r["width"], r["height"]);
        }
    }
}

/// The name, size and way of working of a screen of one's own, and Use it.
fn own_size(ui: &mut Ui, p: &mut Picker, choice: &mut Option<Choice>) {
    row(ui, "Name", "What to call it, here and when you keep it", |ui| {
        ui.add(egui::TextEdit::singleline(&mut p.own.name).hint_text("Kiosk in the hall").desired_width(240.0));
    });
    row(ui, "Size", "In points", |ui| {
        ui.add(number(&mut p.own.width, 1.0, 0).range(16.0..=16384.0).prefix("w "));
        ui.add(number(&mut p.own.height, 1.0, 0).range(16.0..=16384.0).prefix("h "));
    });
    row(ui, "Worked with", "Sets how big something to press must be", |ui| {
        ui.selectable_value(&mut p.own.input, Input::Touch, "Fingers");
        ui.selectable_value(&mut p.own.input, Input::Mouse, "Mouse and keys");
    });
    row(ui, "", "", |ui| {
        if ui.button("Use this size").clicked() {
            *choice = Some(Choice::Own(p.own.clone()));
        }
        let named = !p.own.name.trim().is_empty();
        ui.add_enabled(named, egui::Checkbox::new(&mut p.keep, "and keep it for my next projects")).on_disabled_hover_text("Give it a name first");
    });
}

/// A screen to choose: its shape, its name, its size and what it is worked with.
fn tile(ui: &mut Ui, p: &crate::theme::Palette, name: &str, (w, h): (f64, f64), input: Input) -> Response {
    let (rect, r) = ui.allocate_exact_size(TILE, Sense::click());
    let with = if input == Input::Touch { "fingers" } else { "mouse, keys" };
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{name}, {w} × {h}, {with}")));
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 5.0, if r.hovered() { p.hover } else { p.control });
    if r.has_focus() {
        painter.rect_stroke(rect, 5.0, Stroke::new(1.5, p.focus), StrokeKind::Inside);
    }
    let room = vec2(34.0, 38.0);
    let shape = vec2(w as f32, h as f32);
    let shape = shape * (room.x / shape.x).min(room.y / shape.y);
    let at = egui::Rect::from_center_size(rect.left_center() + vec2(6.0 + room.x / 2.0, 0.0), shape);
    painter.rect(at, if input == Input::Touch { 3.0 } else { 1.0 }, Color32::WHITE, Stroke::new(1.0, p.border), StrokeKind::Outside);
    let text = rect.left_top() + vec2(48.0, 9.0);
    painter.text(text, Align2::LEFT_TOP, name, FontId::proportional(13.0), p.text);
    painter.text(text + vec2(0.0, 17.0), Align2::LEFT_TOP, format!("{w} × {h}"), FontId::proportional(11.0), p.text_muted);
    r.on_hover_text(format!("{name}: {w} × {h}, worked with {with}"))
}
