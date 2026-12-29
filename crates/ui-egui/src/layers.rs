//! The panel's lists of fills, outlines, shadows and words styled apart, bottom to top: a row
//! each, with its own controls and × to take it away. What adds one is in crate::look.
//! A fill is a colour or a linear gradient with an angle and stops.

use egui::{DragValue, Ui};
use hs_doc::{Gradient, Paint, Shadow, Span, Stop, StrokeLayer};
use hs_geom::Color;

use crate::paint::{color, doc_color};
use crate::sections::{number, row, take_away};

/// A colour button for a document colour; `true` when it changed.
fn color_button(ui: &mut Ui, c: &mut Color) -> bool {
    let mut c32 = color(*c);
    let changed = ui.color_edit_button_srgba(&mut c32).changed();
    if changed {
        *c = doc_color(c32);
    }
    changed
}

/// The name of the row `i` of `n`: numbered when there are several.
fn numbered(what: &str, i: usize, n: usize) -> String {
    if n > 1 { format!("{what} {}", i + 1) } else { what.to_string() }
}

const ORDER: &str = "Later ones are painted over earlier ones";

/// `fills` with one more on top.
pub(crate) fn one_more_fill(mut fills: Vec<Paint>) -> Vec<Paint> {
    fills.push(Paint::Solid(Color::rgb(0xc8, 0xc9, 0xd0)));
    fills
}

/// `strokes` with one more on top.
pub(crate) fn one_more_stroke(mut strokes: Vec<StrokeLayer>) -> Vec<StrokeLayer> {
    strokes.push(StrokeLayer { color: Color::rgb(0x3a, 0x41, 0x50), width: 1.0 });
    strokes
}

/// The first few of `length` characters, in another colour.
pub(crate) fn one_more_span(length: usize) -> Span {
    Span { start: 0, end: length.clamp(1, 5), color: Some(Color::rgb(0xd1, 0x7a, 0x43)), size: None, italic: false, underline: false, bold: false }
}

/// The fills, bottom to top; `true` when any changed.
pub(crate) fn fills(ui: &mut Ui, fills: &mut Vec<Paint>) -> bool {
    let mut changed = false;
    let mut remove = None;
    let n = fills.len();
    for (i, paint) in fills.iter_mut().enumerate() {
        ui.push_id(("fill", i), |ui| {
            row(ui, &numbered("Fill", i, n), if n > 1 { ORDER } else { "What it is filled with" }, |ui| {
                let linear = matches!(paint, Paint::Linear(_));
                if let Paint::Solid(c) = paint {
                    changed |= color_button(ui, c);
                }
                egui::ComboBox::from_id_salt("kind").width(72.0).selected_text(if linear { "Gradient" } else { "Plain" }).show_ui(ui, |ui| {
                    if ui.selectable_label(!linear, "Plain").clicked()
                        && let Paint::Linear(g) = paint
                    {
                        *paint = Paint::Solid(g.sorted_stops()[0].color);
                        changed = true;
                    }
                    if ui.selectable_label(linear, "Gradient").clicked()
                        && let Paint::Solid(c) = paint
                    {
                        let stops = vec![Stop { at: 0.0, color: *c }, Stop { at: 1.0, color: Color::WHITE }];
                        *paint = Paint::Linear(Gradient { angle: 90.0, stops });
                        changed = true;
                    }
                });
                if let Paint::Linear(g) = paint {
                    let angle = number(&mut g.angle, 1.0, 0).range(-360.0..=360.0).suffix("°");
                    changed |= ui.add(angle).on_hover_text("0°: left to right, 90°: top to bottom").changed();
                }
                if take_away(ui, "Take this fill away") {
                    remove = Some(i);
                }
            });
            if let Paint::Linear(g) = paint {
                changed |= stops(ui, g);
            }
        });
    }
    if let Some(i) = remove {
        fills.remove(i);
        changed = true;
    }
    changed
}

/// A gradient's stops: a colour and a place each, + for one more, × while more than two.
fn stops(ui: &mut Ui, g: &mut Gradient) -> bool {
    let mut changed = false;
    let mut remove = None;
    let many = g.stops.len() > 2;
    for (i, stop) in g.stops.iter_mut().enumerate() {
        ui.push_id(("stop", i), |ui| {
            row(ui, "", "", |ui| {
                changed |= color_button(ui, &mut stop.color);
                let mut at = stop.at * 100.0;
                let place = number(&mut at, 0.5, 1).range(0.0..=100.0).suffix(" %");
                if ui.add(place).on_hover_text("Where along the gradient this colour is").changed() {
                    stop.at = at / 100.0;
                    changed = true;
                }
                if many && take_away(ui, "Take this colour out of the gradient") {
                    remove = Some(i);
                }
            });
        });
    }
    if let Some(i) = remove {
        g.stops.remove(i);
        changed = true;
    }
    row(ui, "", "", |ui| {
        if ui.small_button("+ Colour").on_hover_text("One more in the gradient, half way between the last two").clicked() {
            let s = g.sorted_stops();
            let (a, b) = (s[s.len() - 2], s[s.len() - 1]);
            g.stops.push(Stop { at: (a.at + b.at) / 2.0, color: hs_doc::style::mix(a.color, b.color, 0.5) });
            changed = true;
        }
    });
    changed
}

/// The outlines, bottom to top; `true` when any changed.
pub(crate) fn strokes(ui: &mut Ui, strokes: &mut Vec<StrokeLayer>) -> bool {
    let mut changed = false;
    let mut remove = None;
    let n = strokes.len();
    for (i, layer) in strokes.iter_mut().enumerate() {
        ui.push_id(("stroke", i), |ui| {
            row(ui, &numbered("Outline", i, n), if n > 1 { ORDER } else { "The line around it" }, |ui| {
                changed |= color_button(ui, &mut layer.color);
                let width = number(&mut layer.width, 0.25, 2).range(0.0..=40.0).suffix(" px");
                changed |= ui.add(width).on_hover_text("How thick it is").changed();
                if take_away(ui, "Take this outline away") {
                    remove = Some(i);
                }
            });
        });
    }
    if let Some(i) = remove {
        strokes.remove(i);
        changed = true;
    }
    changed
}

/// The shadows under it.
pub(crate) fn shadows(ui: &mut Ui, shadows: &mut Vec<Shadow>) {
    let mut remove = None;
    let n = shadows.len();
    for (i, sh) in shadows.iter_mut().enumerate() {
        ui.push_id(("shadow", i), |ui| {
            row(ui, &numbered("Shadow", i, n), "Cast by its outline, when it has a fill", |ui| {
                color_button(ui, &mut sh.color);
                ui.add(number(&mut sh.x, 0.5, 1).prefix("x ")).on_hover_text("How far to the right");
                ui.add(number(&mut sh.y, 0.5, 1).prefix("y ")).on_hover_text("How far down");
                if take_away(ui, "Take this shadow away") {
                    remove = Some(i);
                }
            });
            row(ui, "", "", |ui| {
                ui.add(number(&mut sh.blur, 0.5, 1).range(0.0..=200.0).prefix("soft ")).on_hover_text("How soft its edge is");
                ui.add(number(&mut sh.spread, 0.5, 1).range(-100.0..=100.0).prefix("wider ")).on_hover_text("How much bigger than the object");
            });
        });
    }
    if let Some(i) = remove {
        shadows.remove(i);
    }
}

/// The words styled apart from the rest (hs_doc::Span): which letters, and their colour, size,
/// slant and underline. `length` is how many letters there are.
pub(crate) fn spans(ui: &mut Ui, spans: &mut Vec<Span>, length: usize) {
    let mut remove = None;
    let n = spans.len();
    for (i, s) in spans.iter_mut().enumerate() {
        ui.push_id(("span", i), |ui| {
            row(ui, &numbered("Part", i, n), "Which letters look different, counted from 0", |ui| {
                ui.add(DragValue::new(&mut s.start).range(0..=length).prefix("from "));
                ui.add(DragValue::new(&mut s.end).range(0..=length).prefix("to "));
                if take_away(ui, "Like the rest again") {
                    remove = Some(i);
                }
            });
            row(ui, "", "", |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let mut has_colour = s.color.is_some();
                if ui.checkbox(&mut has_colour, "").on_hover_text("A colour of their own").changed() {
                    s.color = has_colour.then_some(Color::rgb(0xd1, 0x7a, 0x43));
                }
                if let Some(c) = &mut s.color {
                    color_button(ui, c);
                }
                let mut size = s.size.unwrap_or(0.0);
                if ui.add(number(&mut size, 0.25, 1).range(0.0..=200.0).suffix(" px")).on_hover_text("Their size; 0: like the rest").changed() {
                    s.size = (size > 0.0).then_some(size);
                }
                ui.toggle_value(&mut s.bold, "B").on_hover_text("Bold");
                ui.toggle_value(&mut s.italic, "I").on_hover_text("Slanted");
                ui.toggle_value(&mut s.underline, "U").on_hover_text("Underlined");
            });
        });
    }
    if let Some(i) = remove {
        spans.remove(i);
    }
}
