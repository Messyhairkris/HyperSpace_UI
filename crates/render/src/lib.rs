//! L3: a card as a display list.
//!
//! [`render_card`] turns a card and its [`CardLayout`] into [`DrawCmd`]s in paint order. The list
//! knows no UI toolkit: the egui canvas paints it today, and an Android front end or a software
//! rasteriser (thumbnails, exports) can paint the same list later.

pub mod chart;
pub mod page;
pub mod transition;

use hs_doc::{CardId, Paint, Stack, Style, TextAlign, Value, Widget, WidgetKind};
use hs_geom::kurbo::{Ellipse, RoundedRect, Shape as _};
use hs_geom::{Affine, BezPath, Color, Point, Rect};
use hs_layout::CardLayout;

/// The outline a fill or stroke follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Rect { corner_radius: f64 },
    Ellipse,
}

/// One drawing operation, in card coordinates.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawCmd {
    Fill {
        rect: Rect,
        shape: Shape,
        color: Color,
    },
    Stroke {
        rect: Rect,
        shape: Shape,
        color: Color,
        width: f64,
    },
    /// A straight line from `from` to `to`, `width` wide, with round ends.
    Line {
        from: Point,
        to: Point,
        color: Color,
        width: f64,
    },
    /// The inside of an outline by the non-zero rule, every subpath closed (polygons, stars,
    /// paths). It may be concave: [`hs_geom::tess::fill`] gives its triangles.
    FillPath {
        path: BezPath,
        color: Color,
    },
    /// An outline's stroke, centred on it, `width` wide; open subpaths end round.
    StrokePath {
        path: BezPath,
        color: Color,
        width: f64,
    },
    /// Text in `rect`, vertically centred, clipped to the rectangle; with an `angle` (radians
    /// clockwise) the rectangle and its text turn about the rectangle's centre.
    Text {
        rect: Rect,
        text: String,
        color: Color,
        size: f64,
        align: TextAlign,
        angle: f64,
        /// Lines this many sizes apart; extra points between letters.
        line_height: f64,
        spacing: f64,
        /// Wrapped at the box's width (a text object's words); a label stays on one line.
        wrap: bool,
        /// Runs styled apart ([`hs_doc::Span`]).
        spans: Vec<hs_doc::Span>,
        /// The font, and whether all of it is underlined.
        face: hs_doc::fonts::Pick,
        underline: bool,
    },
    /// A picture from the stack's media: `crop` the part of it used (fractions of its width and
    /// height), `fit` how it meets the box (`fill` covers it, cut about the `focus` point; `fit`, standing there,
    /// shows it all; `stretch`), turned by `angle` about the box's centre.
    Image {
        rect: Rect,
        media: String,
        crop: Rect,
        fit: String,
        focus: (f64, f64),
        opacity: f64,
        angle: f64,
    },
    /// The inside of an outline (non-zero rule) in a linear gradient along the line `from` to
    /// `to`: `stops` (place 0 to 1, colour) in order, their colours held before the first and past
    /// the last ([`hs_geom::tess::graded`]).
    GradientFill {
        path: BezPath,
        from: Point,
        to: Point,
        stops: Vec<(f64, Color)>,
    },
    /// A soft shadow of a box: `rect` with `corner_radius`, its edge softened over `blur`.
    BoxShadow {
        rect: Rect,
        corner_radius: f64,
        color: Color,
        blur: f64,
    },
    /// A soft shadow of any outline, grown by `spread`, its edge softened over `blur`
    /// ([`hs_geom::tess::halo`]).
    PathShadow {
        path: BezPath,
        color: Color,
        spread: f64,
        blur: f64,
    },
}

impl DrawCmd {
    /// This command drawn through `t`, a rotation and a move (a turned widget's transform): boxes
    /// and ellipses become outlines, lines and outlines move their points, text gains the angle.
    pub fn turned(self, t: Affine) -> DrawCmd {
        let [a, b, ..] = t.as_coeffs();
        let angle = b.atan2(a);
        let outline = |rect: Rect, shape: Shape| -> BezPath {
            let mut path = shape_path(rect, shape);
            path.apply_affine(t);
            path
        };
        match self {
            DrawCmd::Fill { rect, shape, color } => DrawCmd::FillPath { path: outline(rect, shape), color },
            // A box's stroke lies inside it; an outline's is centred on it.
            DrawCmd::Stroke { rect, shape: s @ Shape::Rect { corner_radius }, color, width } => {
                let inner = rect.inset(-width / 2.0);
                let s = if corner_radius > 0.0 { Shape::Rect { corner_radius: (corner_radius - width / 2.0).max(0.0) } } else { s };
                DrawCmd::StrokePath { path: outline(inner, s), color, width }
            }
            DrawCmd::Stroke { rect, shape, color, width } => DrawCmd::StrokePath { path: outline(rect, shape), color, width },
            DrawCmd::Line { from, to, color, width } => DrawCmd::Line { from: t * from, to: t * to, color, width },
            DrawCmd::FillPath { mut path, color } => {
                path.apply_affine(t);
                DrawCmd::FillPath { path, color }
            }
            DrawCmd::StrokePath { mut path, color, width } => {
                path.apply_affine(t);
                DrawCmd::StrokePath { path, color, width }
            }
            DrawCmd::Text { rect, text, color, size, align, angle: own, line_height, spacing, wrap, spans, face, underline } => {
                let c = rect.center();
                DrawCmd::Text {
                    rect: rect + ((t * c) - c),
                    text,
                    color,
                    size,
                    align,
                    angle: own + angle,
                    line_height,
                    spacing,
                    wrap,
                    spans,
                    face,
                    underline,
                }
            }
            DrawCmd::Image { rect, media, crop, fit, focus, opacity, angle: own } => {
                let c = rect.center();
                DrawCmd::Image { rect: rect + ((t * c) - c), media, crop, fit, focus, opacity, angle: own + angle }
            }
            DrawCmd::GradientFill { mut path, from, to, stops } => {
                path.apply_affine(t);
                DrawCmd::GradientFill { path, from: t * from, to: t * to, stops }
            }
            DrawCmd::BoxShadow { rect, corner_radius, color, blur } => {
                DrawCmd::PathShadow { path: outline(rect, Shape::Rect { corner_radius }), color, spread: 0.0, blur }
            }
            DrawCmd::PathShadow { mut path, color, spread, blur } => {
                path.apply_affine(t);
                DrawCmd::PathShadow { path, color, spread, blur }
            }
        }
    }
}

/// The outline of `shape` in `rect`, as a path.
fn shape_path(rect: Rect, shape: Shape) -> BezPath {
    match shape {
        Shape::Rect { corner_radius } if corner_radius > 0.0 => RoundedRect::from_rect(rect, corner_radius).to_path(0.1),
        Shape::Rect { .. } => rect.to_path(0.1),
        Shape::Ellipse => Ellipse::from_rect(rect).to_path(0.1),
    }
}

/// The card's display list, background first; `None` when the card or its background is missing.
pub fn render_card(stack: &Stack, card: CardId, layout: &CardLayout) -> Option<Vec<DrawCmd>> {
    let c = stack.card(card)?;
    let bg = stack.background(c.background)?;
    let mut out = vec![DrawCmd::Fill {
        rect: Rect::new(0.0, 0.0, stack.card_size.width, stack.card_size.height),
        shape: Shape::Rect { corner_radius: 0.0 },
        color: bg.fill,
    }];
    let mut ctx = Ctx { stack, card, layout, out: &mut out };
    for w in bg.widgets.iter().chain(&c.widgets).filter(|w| w.visible && !w.is_window()) {
        ctx.widget(w, 1.0);
    }
    for (_, w) in stack.open_windows(card) {
        if w.window.is_some_and(|win| win.dims) {
            let all = Rect::new(0.0, 0.0, stack.card_size.width, stack.card_size.height);
            ctx.out.push(DrawCmd::Fill { rect: all, shape: Shape::Rect { corner_radius: 0.0 }, color: BEHIND });
        }
        ctx.widget(w, 1.0);
    }
    Some(out)
}

/// What lies over the card behind a window that dims it.
const BEHIND: Color = Color::rgba(0x0b, 0x12, 0x1c, 0x73);

/// What a widget's fills, strokes and shadows follow: its box (or ellipse), or its outline.
enum Area {
    Box(Rect, Shape),
    Path(BezPath),
}

impl Area {
    fn path(&self) -> BezPath {
        match self {
            Area::Box(rect, shape) => shape_path(*rect, *shape),
            Area::Path(path) => path.clone(),
        }
    }
}

struct Ctx<'a> {
    stack: &'a Stack,
    card: CardId,
    layout: &'a CardLayout,
    out: &'a mut Vec<DrawCmd>,
}

impl Ctx<'_> {
    fn widget(&mut self, w: &Widget, parent_opacity: f64) {
        let Some(placed) = self.layout.placed(w.id) else { return };
        let (rect, transform) = (placed.rect, placed.transform);
        let opacity = (parent_opacity * w.style.opacity).clamp(0.0, 1.0);
        let start = self.out.len();
        self.body(w, rect, opacity);
        // Drawn upright in layout space; a turned widget's commands turn with it.
        if transform != Affine::IDENTITY {
            let turned: Vec<DrawCmd> = self.out.drain(start..).map(|cmd| cmd.turned(transform)).collect();
            self.out.extend(turned);
        }
        for child in w.children.iter().filter(|c| c.visible) {
            self.widget(child, opacity);
        }
    }

    fn value(&self, w: &Widget, prop: &str) -> Value {
        self.stack.widget_value(self.card, w.id, prop)
    }

    fn body(&mut self, w: &Widget, rect: Rect, opacity: f64) {
        let s = &w.style;
        // A line is its strokes alone: no fill, no box, no shadow.
        if w.kind == WidgetKind::Line {
            let (from, to) = hs_doc::line_ends(rect, self.value(w, "rising").is_truthy());
            for layer in s.stroke_layers() {
                self.out.push(DrawCmd::Line { from, to, color: fade(layer.color, opacity), width: layer.width });
            }
            return;
        }
        // Polygons, stars and paths are their outline: shadows, fills inside it, strokes along it.
        if matches!(w.kind, WidgetKind::Polygon | WidgetKind::Star | WidgetKind::Path) {
            if let Some(path) = hs_doc::shape::outline(w.kind, rect, |p| self.value(w, p)) {
                let area = Area::Path(path);
                self.shadows(s, &area, opacity);
                self.fills(s, &area, rect, opacity);
                self.strokes(s, &area, opacity);
            }
            return;
        }
        let shape = match w.kind {
            WidgetKind::Ellipse => Shape::Ellipse,
            _ => Shape::Rect { corner_radius: s.corner_radius },
        };
        let area = Area::Box(rect, shape);
        self.shadows(s, &area, opacity);
        self.fills(s, &area, rect, opacity);
        match w.kind {
            WidgetKind::Text => self.text_wrapped(rect, self.value(w, "text").as_text(), s, opacity),
            WidgetKind::Button => self.text(rect, self.value(w, "label").as_text(), s, opacity),
            WidgetKind::Field => self.text_wrapped(rect.inset(-4.0), self.value(w, "text").as_text(), s, opacity),
            WidgetKind::Checkbox => self.checkbox(w, rect, opacity),
            WidgetKind::Slider => self.slider(w, rect, opacity),
            WidgetKind::Dropdown => {
                let options = self.value(w, "options");
                let selected = self.value(w, "selected").as_number().unwrap_or(0.0).max(0.0) as usize;
                let label = match options {
                    Value::List(items) => items.get(selected).map(Value::as_text).unwrap_or_default(),
                    other => other.as_text().lines().nth(selected).unwrap_or_default().to_string(),
                };
                let words = rect.inset(-6.0);
                self.text(Rect::new(words.x0, words.y0, (words.x1 - 20.0).max(words.x0), words.y1), label, s, opacity);
                // The mark that there are more choices, drawn: no font in the apps has such a sign.
                let (x, y) = (words.x1 - 8.0, rect.center().y);
                let points = [(-4.5, -2.5), (0.0, 2.5), (4.5, -2.5)].map(|(dx, dy)| Point::new(x + dx, y + dy));
                for pair in points.windows(2) {
                    self.out.push(DrawCmd::Line { from: pair[0], to: pair[1], color: fade(s.text_color, opacity), width: 1.5 });
                }
            }
            WidgetKind::Table if self.table(w, rect, opacity) => {}
            WidgetKind::Chart if self.chart(w, rect, opacity) => {}
            WidgetKind::Image if !self.value(w, "media").as_text().is_empty() => {
                let num = |k: &str, d: f64| self.value(w, k).as_number().filter(|n| n.is_finite()).unwrap_or(d).clamp(0.0, 1.0);
                let (l, t, r, b) = (num("cropLeft", 0.0), num("cropTop", 0.0), num("cropRight", 1.0), num("cropBottom", 1.0));
                let crop = Rect::new(l.min(r), t.min(b), r.max(l), b.max(t));
                let fit = match self.value(w, "fit").as_text().as_str() {
                    f @ ("fit" | "stretch") => f.to_string(),
                    _ => "fill".to_string(),
                };
                self.out.push(DrawCmd::Image {
                    rect,
                    media: self.value(w, "media").as_text(),
                    crop,
                    fit,
                    focus: (num("focusX", 0.5), num("focusY", 0.5)),
                    opacity,
                    angle: 0.0,
                });
            }
            WidgetKind::Image | WidgetKind::Media | WidgetKind::Canvas | WidgetKind::Table | WidgetKind::Chart => {
                if !s.has_fill() {
                    self.out.push(DrawCmd::Fill { rect, shape, color: fade(Color::rgb(0xee, 0xee, 0xf0), opacity) });
                }
                let label = match w.kind {
                    WidgetKind::Image => "Image",
                    WidgetKind::Media => "Media",
                    WidgetKind::Table => "Table",
                    WidgetKind::Chart => "Chart, with no numbers yet",
                    _ => "Canvas",
                };
                let hint = Style { text_align: TextAlign::Center, text_color: Color::rgb(0x80, 0x80, 0x88), ..s.clone() };
                self.text(rect, format!("{label}: {}", w.name), &hint, opacity);
            }
            WidgetKind::Frame
            | WidgetKind::Group
            | WidgetKind::Rectangle
            | WidgetKind::Ellipse
            | WidgetKind::Line
            | WidgetKind::Polygon
            | WidgetKind::Star
            | WidgetKind::Path => {}
        }
        self.strokes(s, &area, opacity);
    }

    /// The drop shadows of `s`, cast by `area` when it has a fill, under everything else.
    fn shadows(&mut self, s: &Style, area: &Area, opacity: f64) {
        if !s.has_fill() {
            return;
        }
        for sh in &s.shadows {
            let (color, shift, blur) = (fade(sh.color, opacity), hs_geom::Vec2::new(sh.x, sh.y), sh.blur.max(0.0));
            self.out.push(match area {
                Area::Box(rect, Shape::Rect { corner_radius }) => DrawCmd::BoxShadow {
                    rect: (*rect + shift).inflate(sh.spread, sh.spread),
                    corner_radius: (corner_radius + sh.spread).max(0.0),
                    color,
                    blur,
                },
                Area::Box(rect, Shape::Ellipse) => {
                    DrawCmd::PathShadow { path: shape_path((*rect + shift).inflate(sh.spread, sh.spread), Shape::Ellipse), color, spread: 0.0, blur }
                }
                Area::Path(path) => {
                    let mut moved = path.clone();
                    moved.apply_affine(Affine::translate(shift));
                    DrawCmd::PathShadow { path: moved, color, spread: sh.spread.max(0.0), blur }
                }
            });
        }
    }

    /// The fills of `s` in `area`, bottom to top; a gradient runs across `rect`.
    fn fills(&mut self, s: &Style, area: &Area, rect: Rect, opacity: f64) {
        for paint in s.fill_layers() {
            let cmd = match (paint, area) {
                (Paint::Solid(c), Area::Box(rect, shape)) => DrawCmd::Fill { rect: *rect, shape: *shape, color: fade(c, opacity) },
                (Paint::Solid(c), Area::Path(path)) => DrawCmd::FillPath { path: path.clone(), color: fade(c, opacity) },
                (Paint::Linear(g), area) => {
                    let (from, to) = g.ends(rect);
                    let stops = g.sorted_stops().iter().map(|st| (st.at, fade(st.color, opacity))).collect();
                    DrawCmd::GradientFill { path: area.path(), from, to, stops }
                }
            };
            self.out.push(cmd);
        }
    }

    /// The strokes of `s` along `area`, bottom to top.
    fn strokes(&mut self, s: &Style, area: &Area, opacity: f64) {
        for layer in s.stroke_layers() {
            let (color, width) = (fade(layer.color, opacity), layer.width);
            self.out.push(match area {
                Area::Box(rect, shape) => DrawCmd::Stroke { rect: *rect, shape: *shape, color, width },
                Area::Path(path) => DrawCmd::StrokePath { path: path.clone(), color, width },
            });
        }
    }

    /// A label: one line.
    fn text(&mut self, rect: Rect, text: String, s: &Style, opacity: f64) {
        self.text_in(rect, text, s, opacity, false);
    }

    /// Words wrapped at the box's width.
    fn text_wrapped(&mut self, rect: Rect, text: String, s: &Style, opacity: f64) {
        self.text_in(rect, text, s, opacity, true);
    }

    fn text_in(&mut self, rect: Rect, text: String, s: &Style, opacity: f64, wrap: bool) {
        if !text.is_empty() {
            let spans = s.spans.iter().cloned().map(|mut sp| {
                sp.color = sp.color.map(|c| fade(c, opacity));
                sp
            });
            self.out.push(DrawCmd::Text {
                rect,
                text,
                color: fade(s.text_color, opacity),
                size: s.font_size,
                align: s.text_align,
                angle: 0.0,
                line_height: s.line_height,
                spacing: s.letter_spacing,
                wrap,
                spans: spans.collect(),
                face: hs_doc::fonts::Pick::of(self.stack, s),
                underline: s.underline,
            });
        }
    }

    /// A table's `columns` (a list of names) as a header and its `rows` (a list of lists) below,
    /// as many as fit; `false` when it has neither, so the placeholder shows instead.
    fn table(&mut self, w: &Widget, rect: Rect, opacity: f64) -> bool {
        let list = |v: Value| match v {
            Value::List(items) => items,
            Value::Null => Vec::new(),
            other => other.as_text().lines().map(Value::from).collect(),
        };
        let columns: Vec<String> = list(self.value(w, "columns")).iter().map(Value::as_text).collect();
        let rows: Vec<Vec<String>> = list(self.value(w, "rows"))
            .into_iter()
            .map(|r| match r {
                Value::List(cells) => cells.iter().map(Value::as_text).collect(),
                other => other.as_text().split('\t').map(str::to_string).collect(),
            })
            .collect();
        if columns.is_empty() && rows.is_empty() {
            return false;
        }
        let s = &w.style;
        if s.fill.is_none() {
            self.out.push(DrawCmd::Fill {
                rect,
                shape: Shape::Rect { corner_radius: s.corner_radius },
                color: fade(Color::rgb(0xff, 0xff, 0xff), opacity),
            });
        }
        let n = columns.len().max(rows.iter().map(Vec::len).max().unwrap_or(0)).max(1);
        let (row_h, col_w) = ((s.font_size * 1.7).max(8.0), rect.width() / n as f64);
        let mut y = rect.y0;
        let line = |ctx: &mut Self, cells: &[String], y: f64, header: bool| {
            for (i, cell) in cells.iter().enumerate().take(n) {
                let x = rect.x0 + i as f64 * col_w;
                let style = if header { Style { text_color: Color::rgb(0x55, 0x58, 0x66), ..s.clone() } } else { s.clone() };
                ctx.text(Rect::new(x, y, x + col_w, y + row_h), cell.clone(), &style, opacity);
            }
        };
        if !columns.is_empty() {
            line(self, &columns, y, true);
            y += row_h;
            let rule = Rect::new(rect.x0, y - 1.0, rect.x1, y);
            self.out.push(DrawCmd::Fill {
                rect: rule,
                shape: Shape::Rect { corner_radius: 0.0 },
                color: fade(Color::rgb(0xc8, 0xc9, 0xd0), opacity),
            });
        }
        for r in &rows {
            if y + row_h > rect.y1 {
                break;
            }
            line(self, r, y, false);
            y += row_h;
        }
        true
    }

    /// A chart of its rows; `false` when there is no number in them.
    fn chart(&mut self, w: &Widget, rect: Rect, opacity: f64) -> bool {
        let v = |p: &str| self.value(w, p);
        let drawn = chart::draw(v("columns"), v("rows"), &v("shows").as_text(), &v("colors").as_text(), &w.style, rect, opacity);
        let Some((cmds, _)) = drawn else { return false };
        self.out.extend(cmds);
        true
    }

    fn checkbox(&mut self, w: &Widget, rect: Rect, opacity: f64) {
        let side = rect.height().min(18.0);
        let y0 = rect.y0 + (rect.height() - side) / 2.0;
        let bx = Rect::new(rect.x0, y0, rect.x0 + side, y0 + side);
        let ink = fade(Color::rgb(0x3e, 0x63, 0xdd), opacity);
        if self.value(w, "checked").is_truthy() {
            self.out.push(DrawCmd::Fill { rect: bx, shape: Shape::Rect { corner_radius: 3.0 }, color: ink });
        }
        self.out.push(DrawCmd::Stroke { rect: bx, shape: Shape::Rect { corner_radius: 3.0 }, color: ink, width: 1.5 });
        let label = Rect::new(bx.x1 + 6.0, rect.y0, rect.x1, rect.y1);
        self.text(label, self.value(w, "label").as_text(), &w.style, opacity);
    }

    fn slider(&mut self, w: &Widget, rect: Rect, opacity: f64) {
        let num = |p: &str, d: f64| self.value(w, p).as_number().unwrap_or(d);
        let (min, max, v) = (num("min", 0.0), num("max", 100.0), num("value", 0.0));
        let t = if max > min { ((v - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 };
        let cy = rect.center().y;
        let track = Rect::new(rect.x0, cy - 2.0, rect.x1, cy + 2.0);
        self.out.push(DrawCmd::Fill { rect: track, shape: Shape::Rect { corner_radius: 2.0 }, color: fade(Color::rgb(0xc8, 0xc9, 0xd0), opacity) });
        let kx = rect.x0 + t * rect.width();
        let knob = Rect::new(kx - 8.0, cy - 8.0, kx + 8.0, cy + 8.0);
        self.out.push(DrawCmd::Fill { rect: knob, shape: Shape::Ellipse, color: fade(Color::rgb(0x3e, 0x63, 0xdd), opacity) });
    }
}

/// `c` with its alpha scaled by `opacity` (0 to 1).
fn fade(c: Color, opacity: f64) -> Color {
    let a = (f64::from(c.a) * opacity).round().clamp(0.0, 255.0) as u8;
    Color { a, ..c }
}

#[cfg(test)]
mod tests {
    use hs_doc::{Owner, Stack, Value, Widget, WidgetId, WidgetKind};
    use hs_geom::Rect;
    use hs_layout::layout_card;

    use super::{DrawCmd, render_card};

    #[test]
    fn button_draws_fill_label_stroke_after_background() {
        let mut s = Stack::new("S");
        let card = s.cards[0].id;
        let b = WidgetId(s.alloc_id());
        let mut w = Widget::new(b, WidgetKind::Button, "OK", Rect::new(10.0, 10.0, 90.0, 40.0));
        w.props.insert("label".into(), Value::from("Next"));
        s.widgets_mut(Owner::Card(card)).unwrap().push(w);
        let l = layout_card(&s, card).unwrap();
        let cmds = render_card(&s, card, &l).unwrap();
        assert_eq!(cmds.len(), 4);
        assert!(matches!(&cmds[0], DrawCmd::Fill { rect, .. } if rect.width() == 800.0));
        assert!(matches!(&cmds[1], DrawCmd::Fill { .. }));
        assert!(matches!(&cmds[2], DrawCmd::Text { text, .. } if text == "Next"));
        assert!(matches!(&cmds[3], DrawCmd::Stroke { .. }));
    }

    #[test]
    fn an_open_window_is_drawn_last_over_a_card_that_is_darker() {
        let mut s = Stack::new("S");
        let card = s.cards[0].id;
        let (window, words) = (WidgetId(s.alloc_id()), WidgetId(s.alloc_id()));
        let mut w = Widget::new(window, WidgetKind::Frame, "Sure", Rect::new(100.0, 100.0, 300.0, 200.0));
        w.window = Some(hs_doc::Window::new(hs_doc::WindowKind::PopUp));
        w.style.fill = Some(hs_geom::Color::WHITE);
        let mut text = Widget::new(words, WidgetKind::Text, "Words", Rect::new(10.0, 10.0, 90.0, 40.0));
        text.props.insert("text".into(), Value::from("on the card"));
        // On the card after the window, and still behind it.
        s.widgets_mut(Owner::Card(card)).unwrap().extend([w, text]);
        let draws = |s: &Stack| render_card(s, card, &layout_card(s, card).unwrap()).unwrap();
        assert!(matches!(&draws(&s)[1..], [DrawCmd::Text { .. }]), "a closed window is not drawn");
        s.open_window(window, None);
        let cmds = draws(&s);
        assert!(
            matches!(&cmds[1..], [DrawCmd::Text { .. }, DrawCmd::Fill { rect, color, .. }, DrawCmd::Fill { rect: own, .. }]
                if rect.width() == 800.0 && *color == super::BEHIND && own.x0 == 100.0),
            "{cmds:?}"
        );
        s.widgets_mut(Owner::Card(card)).unwrap()[0].window = Some(hs_doc::Window::new(hs_doc::WindowKind::Dropdown));
        assert_eq!(draws(&s).len(), 3, "a dropdown leaves the card as it is");
    }

    #[test]
    fn a_line_draws_its_stroke_corner_to_corner_and_nothing_else() {
        let mut s = Stack::new("S");
        let card = s.cards[0].id;
        let id = WidgetId(s.alloc_id());
        let mut w = Widget::new(id, WidgetKind::Line, "Rule", Rect::new(10.0, 20.0, 110.0, 70.0));
        w.props.insert("rising".into(), Value::Bool(true));
        w.style.fill = Some(hs_geom::Color::WHITE);
        s.widgets_mut(Owner::Card(card)).unwrap().push(w);
        let l = layout_card(&s, card).unwrap();
        let cmds = render_card(&s, card, &l).unwrap();
        assert_eq!(cmds.len(), 2, "the background, then the line alone: a fill is not drawn");
        // Rising: from bottom-left to top-right.
        assert!(
            matches!(&cmds[1], DrawCmd::Line { from, to, width, .. } if (from.x, from.y, to.x, to.y, *width) == (10.0, 70.0, 110.0, 20.0, 2.0)),
            "{:?}",
            cmds[1]
        );
    }

    #[test]
    fn polygons_stars_and_paths_draw_their_outline_filled_then_stroked() {
        let mut s = Stack::new("S");
        let card = s.cards[0].id;
        let (star, path) = (WidgetId(s.alloc_id()), WidgetId(s.alloc_id()));
        let mut st = Widget::new(star, WidgetKind::Star, "Star", Rect::new(10.0, 10.0, 110.0, 110.0));
        st.style.stroke = Some(hs_geom::Color::BLACK);
        // The usual path: an arch with a stroke and no fill.
        let p = Widget::new(path, WidgetKind::Path, "Arch", Rect::new(200.0, 10.0, 360.0, 70.0));
        s.widgets_mut(Owner::Card(card)).unwrap().extend([st, p]);
        let l = layout_card(&s, card).unwrap();
        let cmds = render_card(&s, card, &l).unwrap();
        assert_eq!(cmds.len(), 4, "{cmds:?}");
        assert!(matches!(&cmds[1], DrawCmd::FillPath { path, .. } if path.elements().len() == 12), "ten corners, closed");
        assert!(matches!(&cmds[2], DrawCmd::StrokePath { width, .. } if *width == 1.0));
        assert!(
            matches!(&cmds[3], DrawCmd::StrokePath { path, .. } if hs_doc::shape::bounds(path).is_some_and(|b| b.x0 == 200.0 && b.x1 == 360.0)),
            "fitted to its frame"
        );
    }

    #[test]
    fn layers_draw_shadows_then_fills_then_strokes() {
        use hs_doc::{Gradient, Paint, Shadow, StrokeLayer};
        let mut s = Stack::new("S");
        let card = s.cards[0].id;
        let (r, star) = (WidgetId(s.alloc_id()), WidgetId(s.alloc_id()));
        let mut w = Widget::new(r, WidgetKind::Rectangle, "Card", Rect::new(10.0, 10.0, 210.0, 110.0));
        w.style.set_fill_layers(vec![Paint::Solid(hs_geom::Color::WHITE), Paint::Linear(Gradient::default())]);
        w.style.set_stroke_layers(vec![
            StrokeLayer { color: hs_geom::Color::BLACK, width: 4.0 },
            StrokeLayer { color: hs_geom::Color::WHITE, width: 1.0 },
        ]);
        w.style.shadows = vec![Shadow::default()];
        // A star with only a gradient still casts its shadow; it is turned, so all of it turns.
        let mut st = Widget::new(star, WidgetKind::Star, "Star", Rect::new(300.0, 10.0, 400.0, 110.0));
        st.style.set_fill_layers(vec![Paint::Linear(Gradient::default())]);
        st.style.shadows = vec![Shadow { spread: 2.0, ..Shadow::default() }];
        st.rotation = 30.0;
        s.widgets_mut(Owner::Card(card)).unwrap().extend([w, st]);
        let l = layout_card(&s, card).unwrap();
        let cmds = render_card(&s, card, &l).unwrap();
        let kinds: Vec<&str> = cmds
            .iter()
            .map(|c| match c {
                DrawCmd::BoxShadow { .. } => "box shadow",
                DrawCmd::PathShadow { .. } => "path shadow",
                DrawCmd::Fill { .. } | DrawCmd::FillPath { .. } => "fill",
                DrawCmd::GradientFill { .. } => "gradient",
                DrawCmd::Stroke { .. } | DrawCmd::StrokePath { .. } => "stroke",
                _ => "other",
            })
            .collect();
        assert_eq!(kinds, ["fill", "box shadow", "fill", "gradient", "stroke", "stroke", "path shadow", "gradient"]);
        // The shadow sits 4 below the box, as big as it; the gradient runs top to bottom.
        assert!(matches!(&cmds[1], DrawCmd::BoxShadow { rect, blur, .. } if *rect == Rect::new(10.0, 14.0, 210.0, 114.0) && *blur == 12.0));
        assert!(matches!(&cmds[3], DrawCmd::GradientFill { from, to, .. }
            if from.distance(hs_geom::Point::new(110.0, 10.0)) < 1e-9 && to.distance(hs_geom::Point::new(110.0, 110.0)) < 1e-9));
        assert!(matches!(&cmds[5], DrawCmd::Stroke { width, .. } if *width == 1.0), "the second stroke over the first");
        assert!(matches!(&cmds[6], DrawCmd::PathShadow { spread, .. } if *spread == 2.0));
    }

    #[test]
    fn a_turned_button_draws_turned_outlines_and_text() {
        let mut s = Stack::new("S");
        let card = s.cards[0].id;
        let b = WidgetId(s.alloc_id());
        // 100 x 40 at the origin, turned upright about its centre (50, 20).
        let mut w = Widget::new(b, WidgetKind::Button, "Go", Rect::new(0.0, 0.0, 100.0, 40.0));
        w.rotation = 90.0;
        s.widgets_mut(Owner::Card(card)).unwrap().push(w);
        let l = layout_card(&s, card).unwrap();
        let cmds = render_card(&s, card, &l).unwrap();
        assert_eq!(cmds.len(), 4, "{cmds:?}");
        // The fill is a path now, standing 40 wide and 100 high round the same centre.
        let filled = match &cmds[1] {
            DrawCmd::FillPath { path, .. } => hs_doc::shape::bounds(path),
            _ => None,
        };
        assert!(
            filled.is_some_and(|r| (r.x0 - 30.0).abs() < 0.2 && (r.y0 + 30.0).abs() < 0.2 && (r.x1 - 70.0).abs() < 0.2 && (r.y1 - 70.0).abs() < 0.2),
            "{filled:?}"
        );
        assert!(
            matches!(&cmds[2], DrawCmd::Text { angle, rect, .. } if (angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9 && rect.center().distance(hs_geom::Point::new(50.0, 20.0)) < 1e-9)
        );
        assert!(matches!(&cmds[3], DrawCmd::StrokePath { .. }));
    }
}
