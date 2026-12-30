//! The tool rail: the style guide's left rail (section 4) and its tool behaviour (section 3).
//! The frame comes first, as it does in a new stack, where nothing else can be done yet
//! (crate::start). Select is the default tool after that; below it the shapes (a flyout: rectangle,
//! ellipse, line, polygon, star), the pen (crate::pen), text and image, then the prebuilt controls
//! in a flyout.
//! With a drawing tool a drag on the canvas draws that object (Shift: a square, a circle or a
//! 45-degree line; Alt: from the centre; Ctrl: no snapping) and a click places it at its usual
//! size. Either way it is one `widget.add`, and the tool stays in hand for the next one until another
//! is picked, or Esc is pressed with nothing drawn or selected.

use egui::epaint::StrokeKind;
use egui::{Align2, Color32, FontId, Key, Painter, Pos2, Response, Sense, Shape as EShape, Stroke, Vec2};
use hs_doc::{WidgetId, WidgetKind, line_through};
use hs_engine::Mode;
use hs_geom::{Point, Rect};
use hs_layout::CardLayout;
use hs_layout::snap::{self, Guide};
use serde_json::json;

use crate::app::{EditorApp, Layer};
use crate::paint::View;

/// The shapes in the rail's shape flyout.
pub(crate) const SHAPES: [WidgetKind; 5] = [WidgetKind::Rectangle, WidgetKind::Ellipse, WidgetKind::Line, WidgetKind::Polygon, WidgetKind::Star];

/// The prebuilt controls in the rail's controls flyout.
pub(crate) const CONTROLS: [WidgetKind; 9] = [
    WidgetKind::Button,
    WidgetKind::Field,
    WidgetKind::Checkbox,
    WidgetKind::Slider,
    WidgetKind::Dropdown,
    WidgetKind::Table,
    WidgetKind::Chart,
    WidgetKind::Media,
    WidgetKind::Canvas,
];

/// Below this many card units both ways, a drag counts as a click.
const CLICK: f64 = 2.0;

/// The side of a rail button, in points.
const BUTTON: f32 = 32.0;

/// What a press on the canvas does in Edit mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tool {
    /// Select, move and resize (the default).
    #[default]
    Select,
    /// Draw an object of this kind.
    Draw(WidgetKind),
    /// Draw a path point by point (crate::pen).
    Pen,
    /// Drag to move the view (crate::viewport); Space held does the same with any tool.
    Hand,
    /// Click to say what should change there (crate::notes).
    Note,
}

impl Tool {
    /// The keys that pick a tool on their own.
    pub(crate) const KEYS: [Key; 10] = [Key::V, Key::H, Key::R, Key::O, Key::L, Key::P, Key::T, Key::K, Key::F, Key::N];

    /// The tool a key pressed on its own picks.
    pub(crate) fn for_key(key: Key) -> Option<Tool> {
        Some(match key {
            Key::V => Tool::Select,
            Key::H => Tool::Hand,
            Key::R => Tool::Draw(WidgetKind::Rectangle),
            Key::O => Tool::Draw(WidgetKind::Ellipse),
            Key::L => Tool::Draw(WidgetKind::Line),
            Key::P => Tool::Pen,
            Key::T => Tool::Draw(WidgetKind::Text),
            Key::K => Tool::Draw(WidgetKind::Image),
            Key::F => Tool::Draw(WidgetKind::Frame),
            Key::N => Tool::Note,
            _ => return None,
        })
    }
}

/// The key that picks `kind`'s tool, shown in tooltips and menus.
fn key_of(kind: WidgetKind) -> &'static str {
    match kind {
        WidgetKind::Rectangle => "R",
        WidgetKind::Ellipse => "O",
        WidgetKind::Line => "L",
        WidgetKind::Text => "T",
        WidgetKind::Image => "K",
        WidgetKind::Frame => "F",
        _ => "",
    }
}

/// `kind` as a person reads it.
pub(crate) fn name(kind: WidgetKind) -> &'static str {
    match kind {
        WidgetKind::Frame => "Frame",
        WidgetKind::Group => "Group",
        WidgetKind::Rectangle => "Rectangle",
        WidgetKind::Ellipse => "Ellipse",
        WidgetKind::Line => "Line",
        WidgetKind::Polygon => "Polygon",
        WidgetKind::Star => "Star",
        WidgetKind::Path => "Path",
        WidgetKind::Text => "Text",
        WidgetKind::Button => "Button",
        WidgetKind::Field => "Field",
        WidgetKind::Checkbox => "Checkbox",
        WidgetKind::Slider => "Slider",
        WidgetKind::Dropdown => "Dropdown",
        WidgetKind::Table => "Table",
        WidgetKind::Chart => "Chart",
        WidgetKind::Image => "Image",
        WidgetKind::Media => "Media",
        WidgetKind::Canvas => "Canvas",
    }
}

/// `kind` as `widget.add` spells it.
fn word(kind: WidgetKind) -> String {
    serde_json::to_value(kind).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

/// A drawing in progress, in card units.
pub(crate) struct Drawing {
    pub kind: WidgetKind,
    /// Where the drag began (snapped).
    pub start: Point,
    /// Where the pointer is (snapped unless Shift shapes the drag).
    pub end: Point,
    /// Shift: equal sides, or a line at a multiple of 45 degrees.
    pub square: bool,
    /// Alt: `start` is the centre.
    pub centred: bool,
    /// The smart guides to draw this frame.
    pub guides: Vec<Guide>,
}

impl Drawing {
    /// The two points that define what is drawn: opposite corners, or a line's ends.
    pub(crate) fn ends(&self) -> (Point, Point) {
        drag_ends(self.kind, self.start, self.end, self.square, self.centred)
    }

    /// Its frame, and for a line whether it rises.
    pub(crate) fn frame(&self) -> (Rect, bool) {
        let (a, b) = self.ends();
        line_through(a, b)
    }
}

/// What a drag from `start` to `end` draws: two opposite corners of a box, or a line's two ends.
/// `square` makes a box's sides equal (the longer one wins) and turns a line to the nearest
/// multiple of 45 degrees; `centred` makes `start` the centre.
pub(crate) fn drag_ends(kind: WidgetKind, start: Point, end: Point, square: bool, centred: bool) -> (Point, Point) {
    let mut d = end - start;
    if square {
        d = if kind == WidgetKind::Line {
            octant(d)
        } else {
            let side = d.x.abs().max(d.y.abs());
            hs_geom::Vec2::new(side.copysign(d.x), side.copysign(d.y))
        };
    }
    if centred { (start - d, start + d) } else { (start, start + d) }
}

/// `d` turned to the nearest multiple of 45 degrees: along an axis it keeps that component, on a
/// diagonal both sides become their mean.
pub(crate) fn octant(d: hs_geom::Vec2) -> hs_geom::Vec2 {
    const TAN_22_5: f64 = 0.414_213_562_373_095_1;
    let (ax, ay) = (d.x.abs(), d.y.abs());
    if ay <= ax * TAN_22_5 {
        hs_geom::Vec2::new(d.x, 0.0)
    } else if ax <= ay * TAN_22_5 {
        hs_geom::Vec2::new(0.0, d.y)
    } else {
        let side = (ax + ay) / 2.0;
        hs_geom::Vec2::new(side.copysign(d.x), side.copysign(d.y))
    }
}

/// `p` moved onto the nearest edge or centre line of `targets` within `reach` (0: not at all).
pub(crate) fn snap_point(p: Point, targets: &[Rect], reach: f64) -> Point {
    if reach <= 0.0 {
        return p;
    }
    let (dx, dy) = snap::snap(&[p.x], &[p.y], targets, reach);
    Point::new(p.x + dx, p.y + dy)
}

/// A rail icon, painted rather than taken from a font (egui's default fonts have few symbols).
#[derive(Clone, Copy)]
enum Icon {
    Select,
    Kind(WidgetKind),
    Pen,
    Hand,
    Controls,
    /// The plan: something on its sheet, the map of the cards, and an arrow on it.
    Sketch(hs_doc::Sketched),
    Map,
    Arrow,
}

/// `n` points round the centre `c` at radius `r`, the first straight up; every other one at
/// `inner` times the radius when given (a star).
fn ring(c: Pos2, r: f32, n: usize, inner: Option<f32>) -> Vec<Pos2> {
    let count = if inner.is_some() { n * 2 } else { n };
    (0..count)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * i as f32 / count as f32;
            let r = if i % 2 == 1 { inner.map_or(r, |k| r * k) } else { r };
            c + Vec2::new(a.cos(), a.sin()) * r
        })
        .collect()
}

impl Icon {
    /// Paints the icon into `r` (about 16 points square) in `ink`.
    fn paint(self, p: &Painter, r: egui::Rect, ink: Color32) {
        let thin = Stroke::new(1.5, ink);
        let at = |x: f32, y: f32| Pos2::new(r.left() + x, r.top() + y);
        match self {
            Icon::Select => {
                // An arrow pointer: the head and the tail, each convex.
                p.add(EShape::convex_polygon(vec![at(3.0, 0.0), at(3.0, 13.5), at(12.5, 9.5)], ink, Stroke::NONE));
                p.add(EShape::convex_polygon(vec![at(6.0, 9.0), at(9.0, 15.5), at(11.0, 14.5), at(8.0, 8.5)], ink, Stroke::NONE));
            }
            Icon::Kind(WidgetKind::Rectangle) => {
                p.rect_stroke(egui::Rect::from_min_max(at(1.0, 3.0), at(15.0, 13.0)), 1.0, thin, StrokeKind::Middle);
            }
            Icon::Kind(WidgetKind::Ellipse) => {
                p.add(EShape::ellipse_stroke(r.center(), Vec2::new(7.0, 6.0), thin));
            }
            Icon::Kind(WidgetKind::Line) => {
                p.line_segment([at(1.5, 14.5), at(14.5, 1.5)], Stroke::new(1.8, ink));
            }
            Icon::Kind(WidgetKind::Polygon) => {
                p.add(EShape::closed_line(ring(at(8.0, 8.5), 7.5, 6, None), thin));
            }
            Icon::Kind(WidgetKind::Star) => {
                p.add(EShape::closed_line(ring(at(8.0, 8.8), 8.0, 5, Some(0.45)), thin));
            }
            Icon::Hand => {
                // Four arrows out from the middle: move the view.
                let c = at(8.0, 8.0);
                for d in [Vec2::new(0.0, -1.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0), Vec2::new(-1.0, 0.0)] {
                    let tip = c + d * 7.5;
                    let side = Vec2::new(-d.y, d.x) * 2.8;
                    p.line_segment([c, tip], thin);
                    p.add(EShape::convex_polygon(vec![tip, tip - d * 3.2 + side, tip - d * 3.2 - side], ink, Stroke::NONE));
                }
            }
            Icon::Pen => {
                // A pen nib: its outline, the slit and the breather hole.
                p.add(EShape::closed_line(vec![at(8.0, 1.0), at(13.5, 8.0), at(8.0, 15.5), at(2.5, 8.0)], thin));
                p.line_segment([at(8.0, 15.0), at(8.0, 9.5)], thin);
                p.circle_filled(at(8.0, 7.5), 1.6, ink);
            }
            Icon::Kind(WidgetKind::Text) => {
                p.text(r.center(), Align2::CENTER_CENTER, "T", FontId::proportional(17.0), ink);
            }
            Icon::Kind(WidgetKind::Image) => {
                p.rect_stroke(egui::Rect::from_min_max(at(0.5, 2.0), at(15.5, 14.0)), 1.5, thin, StrokeKind::Middle);
                p.add(EShape::convex_polygon(vec![at(2.5, 12.5), at(6.5, 6.5), at(10.5, 12.5)], ink, Stroke::NONE));
                p.add(EShape::convex_polygon(vec![at(8.5, 12.5), at(11.0, 9.0), at(13.5, 12.5)], ink, Stroke::NONE));
                p.circle_filled(at(11.5, 5.5), 1.5, ink);
            }
            Icon::Kind(WidgetKind::Frame) => {
                // A frame mark: two rules each way, crossing.
                for x in [4.5, 11.5] {
                    p.line_segment([at(x, 0.5), at(x, 15.5)], thin);
                }
                for y in [4.5, 11.5] {
                    p.line_segment([at(0.5, y), at(15.5, y)], thin);
                }
            }
            Icon::Sketch(hs_doc::Sketched::Picture) => Icon::Kind(WidgetKind::Image).paint(p, r, ink),
            Icon::Sketch(hs_doc::Sketched::Box) => {
                let edge = [at(1.0, 3.0), at(15.0, 3.0), at(15.0, 13.0), at(1.0, 13.0), at(1.0, 3.0)];
                p.extend(EShape::dashed_line(&edge, thin, 3.0, 2.0));
            }
            Icon::Sketch(hs_doc::Sketched::Note) => {
                p.add(EShape::closed_line(vec![at(2.0, 1.5), at(10.0, 1.5), at(14.0, 5.5), at(14.0, 14.5), at(2.0, 14.5)], thin));
                p.line_segment([at(5.0, 8.0), at(11.0, 8.0)], thin);
                p.line_segment([at(5.0, 11.0), at(9.0, 11.0)], thin);
            }
            Icon::Sketch(hs_doc::Sketched::Link) => {
                // Two links of a chain.
                for x in [5.0, 11.0] {
                    p.rect_stroke(egui::Rect::from_center_size(at(x, 8.0), Vec2::new(8.0, 5.5)), 2.7, thin, StrokeKind::Middle);
                }
            }
            Icon::Map => {
                for (x, y) in [(1.0, 1.5), (10.0, 9.5)] {
                    p.rect_stroke(egui::Rect::from_min_size(at(x, y), Vec2::new(5.5, 5.0)), 1.0, thin, StrokeKind::Middle);
                }
                p.add(EShape::line(vec![at(6.5, 4.0), at(12.7, 4.0), at(12.7, 9.0)], thin));
            }
            Icon::Arrow => {
                p.line_segment([at(1.0, 8.0), at(10.0, 8.0)], Stroke::new(1.8, ink));
                p.add(EShape::convex_polygon(vec![at(15.5, 8.0), at(9.5, 4.0), at(9.5, 12.0)], ink, Stroke::NONE));
            }
            Icon::Kind(_) | Icon::Controls => {
                // A toggle switch: the prebuilt controls.
                p.rect_stroke(egui::Rect::from_min_max(at(0.5, 4.0), at(15.5, 12.0)), 4.0, thin, StrokeKind::Middle);
                p.circle_filled(at(11.5, 8.0), 2.5, ink);
            }
        }
    }
}

/// The rail's picture of `kind`, for a list of objects.
pub(crate) fn kind_icon(p: &Painter, r: egui::Rect, kind: WidgetKind, ink: Color32) {
    let size = r.width();
    let thin = Stroke::new(1.2, ink);
    match kind {
        WidgetKind::Rectangle => drop(p.rect_stroke(r.shrink2(Vec2::new(0.5, 2.0)), 1.0, thin, StrokeKind::Inside)),
        WidgetKind::Ellipse => drop(p.add(EShape::ellipse_stroke(r.center(), Vec2::new(size * 0.45, size * 0.38), thin))),
        WidgetKind::Line => drop(p.line_segment([r.left_bottom(), r.right_top()], thin)),
        WidgetKind::Polygon => drop(p.add(EShape::closed_line(ring(r.center(), size * 0.48, 6, None), thin))),
        WidgetKind::Star => drop(p.add(EShape::closed_line(ring(r.center(), size * 0.52, 5, Some(0.45)), thin))),
        WidgetKind::Text => drop(p.text(r.center(), Align2::CENTER_CENTER, "T", FontId::proportional(size + 1.0), ink)),
        WidgetKind::Image => {
            p.rect_stroke(r.shrink2(Vec2::new(0.0, 1.0)), 1.0, thin, StrokeKind::Inside);
            let (foot, top) = (r.bottom() - 3.0, r.top() + 4.0);
            p.add(EShape::convex_polygon(
                vec![Pos2::new(r.left() + 2.0, foot), Pos2::new(r.center().x, top), Pos2::new(r.right() - 2.0, foot)],
                ink,
                Stroke::NONE,
            ));
        }
        WidgetKind::Frame => {
            for at in [0.28, 0.72] {
                let (x, y) = (r.left() + size * at, r.top() + size * at);
                p.vline(x, r.y_range(), thin);
                p.hline(r.x_range(), y, thin);
            }
        }
        WidgetKind::Group => {
            // Two sheets, one over the other.
            p.rect_stroke(egui::Rect::from_min_size(r.min, Vec2::splat(size * 0.65)), 1.0, thin, StrokeKind::Inside);
            p.rect_filled(egui::Rect::from_min_max(r.min + Vec2::splat(size * 0.35), r.max), 1.0, ink);
        }
        _ => {
            p.rect_stroke(r.shrink2(Vec2::new(0.0, 2.5)), 3.5, thin, StrokeKind::Inside);
            p.circle_filled(Pos2::new(r.right() - 3.8, r.center().y), 1.8, ink);
        }
    }
}

impl EditorApp {
    /// The tool rail: the frame, Select, the shapes flyout, text, image, the controls flyout.
    pub(crate) fn tool_rail(&mut self, ui: &mut egui::Ui) {
        let unbegun = self.unbegun();
        if self.band == crate::band::Band::Plan && !unbegun {
            return self.plan_rail(ui);
        }
        let edit = self.session.mode == Mode::Edit && !unbegun;
        ui.add_space(6.0);
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add_enabled_ui(edit || unbegun, |ui| {
                let frame = Tool::Draw(WidgetKind::Frame);
                let r = self.rail_button(ui, unbegun || self.tool == frame, false, Icon::Kind(WidgetKind::Frame));
                let hint = if unbegun {
                    "Frame (F)\nThe first one says which screen everything after it is for. Drag it on the workspace, or click here."
                } else {
                    "Frame (F)\nDrag a frame: a container that can clip and lay out what you draw inside it."
                };
                if r.on_hover_text(hint).clicked() {
                    if unbegun { self.pick_screen(None) } else { self.tool = frame }
                }
                ui.separator();
            });
            ui.add_enabled_ui(edit, |ui| {
                let r = self.rail_button(ui, edit && self.tool == Tool::Select, false, Icon::Select);
                if r.on_hover_text("Select (V)\nClick to select, Shift-click to add, drag to move; drag on empty space to select an area. A drawing tool stays in hand until you come back here.").clicked() {
                    self.tool = Tool::Select;
                }
                let r = self.rail_button(ui, self.tool == Tool::Hand, false, Icon::Hand);
                if r.on_hover_text("Hand (H)\nDrag to move the view. Or hold Space and drag with any tool, or drag with the middle button.").clicked() {
                    self.tool = Tool::Hand;
                }
                ui.separator();
                self.shapes_button(ui);
                let r = self.rail_button(ui, self.tool == Tool::Pen, false, Icon::Pen);
                let hint = "Pen (P)\nClick for corners, drag for curves (Shift: 45°). Click the first point to close the shape; Enter keeps it open; Backspace takes back a point, Esc all of it.\nDouble-click a path later to edit its points.";
                if r.on_hover_text(hint).clicked() {
                    self.tool = Tool::Pen;
                }
                for kind in [WidgetKind::Text, WidgetKind::Image] {
                    let hint = match kind {
                        WidgetKind::Text => "Text (T)\nClick to place a line of text, or drag a text box, and type. Click on words to change them.",
                        _ => "Image (K)\nDrag the picture's frame; choose its picture in the panel.",
                    };
                    let r = self.rail_button(ui, self.tool == Tool::Draw(kind), false, Icon::Kind(kind));
                    if r.on_hover_text(hint).clicked() {
                        self.tool = Tool::Draw(kind);
                    }
                }
                ui.separator();
                self.controls_button(ui);
                ui.separator();
                let r = self.rail_button(ui, self.tool == Tool::Note, false, Icon::Sketch(hs_doc::Sketched::Note));
                let hint = "Note (N)\nClick something and say what should change. The note stays with it until it is ticked off. An agent can do what your notes say.";
                if r.on_hover_text(hint).clicked() {
                    self.take_note_tool();
                }
            });
        });
    }

    /// The rail in the plan: what goes on its sheet, and the map.
    fn plan_rail(&mut self, ui: &mut egui::Ui) {
        use crate::sheet::{PlanTool, TOOLS, kind_name};
        let moving = self.tool == Tool::Hand;
        let mut pick = None;
        ui.add_space(6.0);
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let r = self.rail_button(ui, !moving && self.sheet.tool == PlanTool::Pick, false, Icon::Select);
            if r.on_hover_text("Pick (V)\nClick something to write about it, drag what is on the sheet to move it.").clicked() {
                pick = Some(PlanTool::Pick);
            }
            if self.rail_button(ui, moving, false, Icon::Hand).on_hover_text("Hand (H)\nDrag to move the view.").clicked() {
                self.tool = Tool::Hand;
            }
            ui.separator();
            if self.sheet.map {
                let r = self.rail_button(ui, self.sheet.tool == PlanTool::Arrow, false, Icon::Arrow);
                if r.on_hover_text("Arrow (A)\nDrag from one card to another: it should lead there.").clicked() {
                    pick = Some(PlanTool::Arrow);
                }
            } else {
                for (what, _, key) in TOOLS {
                    let r = self.rail_button(ui, self.sheet.tool == PlanTool::Put(what), false, Icon::Sketch(what));
                    let hint = match what {
                        hs_doc::Sketched::Box => "Drag a box for something that is to be made, on the card or beside it.",
                        hs_doc::Sketched::Note => "Drag a note, on the card or beside it.",
                        hs_doc::Sketched::Link => "A web address, and what is to be seen there.",
                        hs_doc::Sketched::Picture => "A picture to look at, or a part of it. It is not in the finished app.",
                    };
                    if r.on_hover_text(format!("{} ({key})\n{hint}", kind_name(what))).clicked() {
                        pick = Some(PlanTool::Put(what));
                    }
                }
            }
            ui.separator();
            let r = self.rail_button(ui, self.sheet.map, false, Icon::Map);
            if r.on_hover_text("All cards (M)\nThe map: every card, and what leads where.").clicked() {
                self.show_map(!self.sheet.map);
            }
        });
        if let Some(tool) = pick {
            (self.sheet.tool, self.tool) = (tool, Tool::Select);
        }
    }

    /// The shapes flyout: the button draws the last shape chosen; a right-click, a click on its
    /// corner mark or a second click opens the list.
    fn shapes_button(&mut self, ui: &mut egui::Ui) {
        let shape = self.shape_tool;
        let active = self.tool == Tool::Draw(shape);
        let r = self.rail_button(ui, active, true, Icon::Kind(shape));
        let corner = r.interact_pointer_pos().is_some_and(|p| p.x > r.rect.right() - 11.0 && p.y > r.rect.bottom() - 11.0);
        let open = r.secondary_clicked() || (r.clicked() && (active || corner));
        if r.clicked() && !open {
            self.tool = Tool::Draw(shape);
        }
        let key = match key_of(shape) {
            "" => String::new(),
            k => format!(" ({k})"),
        };
        let r = r.on_hover_text(format!(
            "{}{key}\nDrag to draw; Shift for a square, circle or 45° line, Alt from the centre, Ctrl without snapping.\nRight-click or the corner mark for the other shapes.",
            name(shape),
        ));
        egui::Popup::menu(&r).open_memory(open.then_some(egui::SetOpenCommand::Bool(true))).align(egui::RectAlign::RIGHT_START).show(|ui| {
            for kind in SHAPES {
                if ui.selectable_label(self.tool == Tool::Draw(kind), format!("{}   {}", name(kind), key_of(kind)).trim_end()).clicked() {
                    self.tool = Tool::Draw(kind);
                    self.shape_tool = kind;
                }
            }
        });
    }

    /// The prebuilt controls, in a flyout: pick one, then drag or click on the card.
    fn controls_button(&mut self, ui: &mut egui::Ui) {
        let active = matches!(self.tool, Tool::Draw(k) if CONTROLS.contains(&k));
        let r = self.rail_button(ui, active, true, Icon::Controls);
        let r = r.on_hover_text("Prebuilt controls\nButton, field, checkbox, slider and more: pick one, then drag or click on the card.\nAnything you draw can also become interactive: right-click › Make interactive.");
        let open = r.clicked() || r.secondary_clicked();
        egui::Popup::menu(&r).open_memory(open.then_some(egui::SetOpenCommand::Bool(true))).align(egui::RectAlign::RIGHT_START).show(|ui| {
            // Made of shapes with a role (hs_doc::roles): every part stays editable.
            ui.label(egui::RichText::new("Made of shapes").small().color(self.palette.text_muted));
            for (kind, label) in [
                ("button", "Button"),
                ("checkbox", "Checkbox"),
                ("toggle", "Toggle"),
                ("slider", "Slider"),
                ("textInput", "Text input"),
                ("list", "List"),
            ] {
                if ui.button(label).on_hover_text("Inserted on the card, ready to restyle; its parts are ordinary shapes").clicked() {
                    let n = self.session.stack().card(self.session.current).map_or(0, |c| c.widgets.len()) as f64;
                    let step = 16.0 * (n % 12.0);
                    self.run("widget.prebuilt", serde_json::json!({"kind": kind, "x": 40.0 + step, "y": 40.0 + step}));
                    ui.close();
                }
            }
            ui.separator();
            ui.label(egui::RichText::new("Classic controls").small().color(self.palette.text_muted));
            for kind in CONTROLS {
                if ui.selectable_label(self.tool == Tool::Draw(kind), name(kind)).clicked() {
                    self.tool = Tool::Draw(kind);
                }
            }
        });
    }

    /// One square rail button with `icon`, filled with the accent while `active`; `flyout` adds
    /// the corner mark that says it opens a list.
    fn rail_button(&self, ui: &mut egui::Ui, active: bool, flyout: bool, icon: Icon) -> Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(BUTTON), Sense::click());
        if ui.is_rect_visible(rect) {
            let p = ui.painter();
            let fill = if active {
                self.palette.accent
            } else if response.hovered() && ui.is_enabled() {
                self.palette.hover
            } else {
                Color32::TRANSPARENT
            };
            p.rect_filled(rect, 5.0, fill);
            let mut ink = if active { self.palette.accent_text } else { self.palette.text };
            if !ui.is_enabled() {
                ink = ink.gamma_multiply(0.35);
            }
            icon.paint(p, egui::Rect::from_center_size(rect.center(), Vec2::splat(16.0)), ink);
            if flyout {
                let (x, y) = (rect.right() - 3.0, rect.bottom() - 3.0);
                let mark = vec![Pos2::new(x, y - 5.0), Pos2::new(x, y), Pos2::new(x - 5.0, y)];
                p.add(EShape::convex_polygon(mark, ink.gamma_multiply(0.8), Stroke::NONE));
            }
        }
        response
    }

    /// A drawing tool on the canvas: drag to draw, click to place. The text tool also types in words
    /// that are there already, and a click while words are being typed only ends that.
    pub(crate) fn draw_interaction(&mut self, ui: &egui::Ui, response: &Response, view: View, layout: &CardLayout, kind: WidgetKind) {
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        let (square, centred, free) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt, i.modifiers.command));
        let reach = if free { 0.0 } else { f64::from(crate::canvas::SNAP_REACH / view.zoom) };
        let targets = self.snap_targets(layout, |_| false);
        if response.drag_started()
            && let Some(origin) = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos())
        {
            let start = snap_point(view.card_point(origin), &targets, reach);
            self.drawing = Some(Drawing { kind, start, end: start, square, centred, guides: Vec::new() });
        }
        if response.dragged()
            && let Some(pos) = ui.input(|i| i.pointer.latest_pos())
            && let Some(d) = &mut self.drawing
        {
            let raw = view.card_point(pos);
            d.square = square;
            d.centred = centred;
            // Shift shapes the drag exactly, so the end is not also pulled onto a guide.
            d.end = if square { raw } else { snap_point(raw, &targets, reach) };
            d.guides = if reach > 0.0 && !square { snap::guides(d.frame().0, &targets) } else { Vec::new() };
        }
        if response.drag_stopped()
            && let Some(d) = self.drawing.take()
        {
            let (rect, rising) = d.frame();
            let drawn = (rect.width() >= CLICK || rect.height() >= CLICK).then_some((rect, rising));
            self.place(kind, d.start, drawn, layout);
        }
        if response.clicked()
            && self.typing.is_none()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let words = (kind == WidgetKind::Text).then(|| self.words_at(layout, view, pos)).flatten();
            if words.is_none_or(|id| !self.type_words(id)) {
                self.place(kind, snap_point(view.card_point(pos), &targets, reach), None, layout);
            }
        }
    }

    /// Adds the object drawn: with `frame` (card units), or with its usual size at `at`. It goes
    /// into the front-most frame under where the drawing began, on the layer being edited.
    fn place(&mut self, kind: WidgetKind, at: Point, frame: Option<(Rect, bool)>, layout: &CardLayout) {
        let parent = self.frame_at(layout, at).and_then(|id| layout.placed(id));
        let layer = if self.layer == Layer::Background { "background" } else { "card" };
        let mut params = json!({"kind": word(kind), "layer": layer});
        if let Some(p) = parent {
            params["parent"] = json!(p.id.0);
        }
        if kind == WidgetKind::Line
            && let Some((_, rising)) = frame
        {
            params["props"] = json!({"rising": rising});
        }
        match (frame, parent) {
            // Inside a turned frame: centred where it was drawn and turned back, so it shows as drawn.
            (Some((r, _)), Some(p)) if p.turned() => {
                let centre = p.transform.inverse() * r.center() - p.rect.origin().to_vec2();
                let r = Rect::from_center_size(centre, r.size());
                params["x"] = json!(r.x0);
                params["y"] = json!(r.y0);
                params["width"] = json!(r.width().round());
                params["height"] = json!(r.height().round());
                params["rotation"] = json!(-p.angle());
            }
            (Some((r, _)), _) => {
                let origin = parent.map_or(Point::ZERO, |p| p.rect.origin());
                params["x"] = json!((r.x0 - origin.x).round());
                params["y"] = json!((r.y0 - origin.y).round());
                params["width"] = json!(r.width().round());
                params["height"] = json!(r.height().round());
            }
            (None, _) => {
                let local = parent.map_or(at, |p| p.transform.inverse() * at - p.rect.origin().to_vec2());
                params["x"] = json!(local.x.round());
                params["y"] = json!(local.y.round());
                if let Some(p) = parent.filter(|p| p.turned()) {
                    params["rotation"] = json!(-p.angle());
                }
            }
        }
        self.commit_words();
        let Some(added) = self.run("widget.add", params) else { return };
        if kind == WidgetKind::Text
            && let Some(id) = added["id"].as_u64()
        {
            // Its words come first; the tool waits.
            self.type_words(WidgetId(id));
        } else {
            self.windows.ask = added["id"].as_u64().map(WidgetId).filter(|_| kind == WidgetKind::Frame && parent.is_none());
            self.status = format!("{} stays in hand: draw another, or press V to select", name(kind));
        }
    }

    /// A text object under `pos` on the layer being edited.
    fn words_at(&self, layout: &CardLayout, view: View, pos: Pos2) -> Option<WidgetId> {
        let id = layout.hit_where(view.card_point(pos), |p| self.on_layer(p))?;
        self.session.stack().find_widget(id).filter(|(_, w)| w.kind == WidgetKind::Text).map(|_| id)
    }

    /// The front-most visible frame on the layer being edited that contains `at`.
    pub(crate) fn frame_at(&self, layout: &CardLayout, at: Point) -> Option<WidgetId> {
        let stack = self.session.stack();
        layout
            .placed
            .iter()
            .rev()
            .find(|p| p.visible && self.on_layer(p) && p.contains(at) && stack.find_widget(p.id).is_some_and(|(_, w)| w.kind == WidgetKind::Frame))
            .map(|p| p.id)
    }

    /// The outline of what is being drawn, its size, and the guides it snapped to.
    pub(crate) fn paint_drawing(&self, painter: &Painter, view: View) {
        let Some(d) = &self.drawing else { return };
        let accent = self.palette.accent;
        let stroke = Stroke::new(1.5, accent);
        let (a, b) = d.ends();
        let (rect, _) = d.frame();
        let shown = view.rect(rect);
        match d.kind {
            WidgetKind::Line => {
                painter.line_segment([view.pos(a.x, a.y), view.pos(b.x, b.y)], stroke);
            }
            WidgetKind::Ellipse => {
                painter.add(EShape::ellipse_stroke(shown.center(), shown.size() / 2.0, stroke));
                painter.rect_stroke(shown, 0.0, Stroke::new(1.0, accent.gamma_multiply(0.4)), StrokeKind::Middle);
            }
            WidgetKind::Polygon | WidgetKind::Star => {
                // The outline it will have, with its usual sides or points.
                let usual = hs_doc::Widget::new(WidgetId(0), d.kind, "", rect);
                if let Some(path) = hs_doc::shape::outline(d.kind, rect, |p| usual.prop(p).clone()) {
                    crate::paint::stroke_path(painter, view, &path, stroke, false);
                }
                painter.rect_stroke(shown, 0.0, Stroke::new(1.0, accent.gamma_multiply(0.4)), StrokeKind::Middle);
            }
            _ => {
                painter.rect_stroke(shown, 0.0, stroke, StrokeKind::Middle);
            }
        }
        let size =
            if d.kind == WidgetKind::Line { format!("{:.0}", (b - a).hypot()) } else { format!("{:.0} × {:.0}", rect.width(), rect.height()) };
        let galley = painter.layout_no_wrap(size, FontId::proportional(11.0), self.palette.accent_text);
        let top = Pos2::new(shown.center().x - galley.size().x / 2.0, shown.bottom() + 8.0);
        let label = egui::Rect::from_min_size(top, galley.size()).expand2(Vec2::new(5.0, 2.0));
        painter.rect_filled(label, 3.0, accent);
        painter.galley(top, galley, self.palette.accent_text);
        crate::canvas::paint_guide_lines(painter, view, &d.guides);
    }
}

#[cfg(test)]
mod tests {
    use egui::Key;
    use hs_doc::WidgetKind;
    use hs_geom::{Point, Rect, Vec2};

    use super::{Tool, drag_ends, octant, snap_point};

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn a_drag_draws_corner_to_corner_or_from_the_centre() {
        let rect = WidgetKind::Rectangle;
        // Each row: start, end, Shift, Alt, the two points drawn.
        let rows = [
            (p(10.0, 10.0), p(110.0, 60.0), false, false, (p(10.0, 10.0), p(110.0, 60.0))),
            (p(110.0, 60.0), p(10.0, 10.0), false, false, (p(110.0, 60.0), p(10.0, 10.0))),
            (p(10.0, 10.0), p(110.0, 60.0), true, false, (p(10.0, 10.0), p(110.0, 110.0))),
            (p(10.0, 10.0), p(-40.0, 30.0), true, false, (p(10.0, 10.0), p(-40.0, 60.0))),
            (p(50.0, 50.0), p(70.0, 60.0), false, true, (p(30.0, 40.0), p(70.0, 60.0))),
            (p(50.0, 50.0), p(70.0, 60.0), true, true, (p(30.0, 30.0), p(70.0, 70.0))),
        ];
        for (start, end, square, centred, want) in rows {
            assert_eq!(drag_ends(rect, start, end, square, centred), want, "{start:?} to {end:?}, shift {square}, alt {centred}");
        }
    }

    #[test]
    fn shift_turns_a_line_to_the_nearest_45_degrees() {
        let v = |x, y| Vec2::new(x, y);
        // Each row: the drag, the line drawn.
        let rows = [
            (v(100.0, 10.0), v(100.0, 0.0)),
            (v(-100.0, 30.0), v(-100.0, 0.0)),
            (v(10.0, -100.0), v(0.0, -100.0)),
            (v(90.0, 110.0), v(100.0, 100.0)),
            (v(-60.0, 40.0), v(-50.0, 50.0)),
            (v(0.0, 0.0), v(0.0, 0.0)),
        ];
        for (d, want) in rows {
            assert_eq!(octant(d), want, "{d:?}");
        }
        let line = drag_ends(WidgetKind::Line, p(0.0, 0.0), p(100.0, 10.0), true, false);
        assert_eq!(line, (p(0.0, 0.0), p(100.0, 0.0)));
    }

    #[test]
    fn points_snap_to_edges_and_centres_within_reach() {
        let targets = [Rect::new(100.0, 100.0, 200.0, 160.0)];
        assert_eq!(snap_point(p(103.0, 128.0), &targets, 6.0), p(100.0, 130.0), "left edge, middle line");
        assert_eq!(snap_point(p(103.0, 128.0), &targets, 0.0), p(103.0, 128.0), "Ctrl: free");
        assert_eq!(snap_point(p(300.0, 300.0), &targets, 6.0), p(300.0, 300.0), "nothing near");
    }

    #[test]
    fn single_keys_pick_tools() {
        assert_eq!(Tool::for_key(Key::V), Some(Tool::Select));
        assert_eq!(Tool::for_key(Key::R), Some(Tool::Draw(WidgetKind::Rectangle)));
        assert_eq!(Tool::for_key(Key::O), Some(Tool::Draw(WidgetKind::Ellipse)));
        assert_eq!(Tool::for_key(Key::L), Some(Tool::Draw(WidgetKind::Line)));
        assert_eq!(Tool::for_key(Key::T), Some(Tool::Draw(WidgetKind::Text)));
        assert_eq!(Tool::for_key(Key::K), Some(Tool::Draw(WidgetKind::Image)));
        assert_eq!(Tool::for_key(Key::F), Some(Tool::Draw(WidgetKind::Frame)));
        assert_eq!(Tool::for_key(Key::P), Some(Tool::Pen));
        assert_eq!(Tool::for_key(Key::H), Some(Tool::Hand));
        assert_eq!(Tool::for_key(Key::N), Some(Tool::Note));
        assert_eq!(Tool::for_key(Key::Q), None);
        assert!(Tool::KEYS.iter().all(|k| Tool::for_key(*k).is_some()), "every listed key picks a tool");
    }
}
