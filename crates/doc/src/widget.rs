//! Widgets: the shapes and controls on a card or background, and the frames that group them.

use std::collections::BTreeMap;

use hs_geom::{Color, Insets, Point, Rect};
use serde::{Deserialize, Serialize};

use crate::style::{Paint, Shadow, StrokeLayer};
use crate::{Logic, Plan, Value, WidgetId};

/// What a widget is. Kind-specific state lives in [`Widget::props`] (see each variant).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WidgetKind {
    /// A container; with [`Widget::layout`] its children flow (Auto Layout).
    Frame,
    /// A container without its own fill; messages pass through it (HyperCard groups).
    Group,
    Rectangle,
    Ellipse,
    /// A straight line across its frame, corner to corner, drawn with the stroke: from top-left
    /// to bottom-right, or with `rising` from bottom-left to top-right. Its frame may be zero
    /// wide or high (a vertical or horizontal line). See [`line_ends`].
    Line,
    /// A regular polygon filling its frame, a corner at the top: `sides` (3 to 60). See
    /// [`crate::shape::outline`].
    Polygon,
    /// A star filling its frame, a point at the top: `points` (3 to 60) and `ratio`, its inner
    /// radius over its outer (0.05 to 1).
    Star,
    /// A vector path: `d`, SVG path data in any units, drawn scaled so its outline fills the
    /// frame. The pen draws them, and any shape can become one; its frame may be zero wide or high.
    Path,
    /// Static text: `text`.
    Text,
    /// A push button: `label`.
    Button,
    /// An editable text field: `text`, `placeholder`, `multiline`.
    Field,
    /// `label`, `checked`.
    Checkbox,
    /// `value`, `min`, `max`, `step`.
    Slider,
    /// `options` (a list), `selected` (an index).
    Dropdown,
    /// `columns` (a list), `rows` (a list of lists), `query` (SQL that fills it).
    Table,
    /// The numbers of `rows` (a list of lists, the first cell of each its name) under `columns`, as `shows` says: `columns`,
    /// `bars` or `line`; `colors` in place of the usual ones.
    Chart,
    /// `media` (a path under `media/` in the stack file), `fit`.
    Image,
    /// Audio or video: `media`, `autoplay`, `loop`.
    Media,
    /// A 2D drawing surface scripts paint each tick (games).
    Canvas,
}

impl WidgetKind {
    /// Whether the widget holds children.
    pub fn is_container(self) -> bool {
        matches!(self, WidgetKind::Frame | WidgetKind::Group)
    }

    /// Whether it shows rows of data, and a query can fill it.
    pub fn holds_rows(self) -> bool {
        matches!(self, WidgetKind::Table | WidgetKind::Chart)
    }

    /// The smallest width or height its frame may have: 0 for a line or a path (a horizontal line
    /// is zero high), 1 for everything else.
    pub fn min_side(self) -> f64 {
        if matches!(self, WidgetKind::Line | WidgetKind::Path) { 0.0 } else { 1.0 }
    }

    /// Every kind, in the order the tool palette shows them.
    pub const ALL: [WidgetKind; 19] = [
        WidgetKind::Frame,
        WidgetKind::Group,
        WidgetKind::Rectangle,
        WidgetKind::Ellipse,
        WidgetKind::Line,
        WidgetKind::Polygon,
        WidgetKind::Star,
        WidgetKind::Path,
        WidgetKind::Text,
        WidgetKind::Button,
        WidgetKind::Field,
        WidgetKind::Checkbox,
        WidgetKind::Slider,
        WidgetKind::Dropdown,
        WidgetKind::Table,
        WidgetKind::Chart,
        WidgetKind::Image,
        WidgetKind::Media,
        WidgetKind::Canvas,
    ];
}

/// What an object means to the running app, kept apart from what it is and how it looks (the
/// style guide's rule: every visible object is first an editable design object; a role is
/// attached to it, never a different object). A group of shapes with the button role is a button,
/// and its shapes stay editable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    /// Pressable: the whole of the object's bounds takes the click (gaps between its shapes
    /// too), shows a pressed state, and gets `mouseDown` / `mouseUp` itself.
    Button,
    /// The same as a button for input; says it navigates (the inspector and agents read it).
    Link,
    /// `checked` flips on a click; parts named `On` show when checked, `Off` when not
    /// ([`crate::roles`]).
    Checkbox,
    /// A checkbox that looks like a switch: the same contract, `On` and `Off` parts.
    Toggle,
    /// `value` between `min` and `max`, set by dragging along the `Track` part (or the whole
    /// object); the `Thumb` part moves to it and the `Fill` part grows to it.
    Slider,
    /// `text` typed in Browse mode, shown by the `Text` part; a `Placeholder` part shows while
    /// it is empty.
    TextInput,
    /// `items` shown one per line by the `Items` part; a click picks one into `selected`, and the
    /// `Highlight` part moves behind it.
    List,
}

impl Role {
    pub const ALL: [Role; 7] = [Role::Button, Role::Link, Role::Checkbox, Role::Toggle, Role::Slider, Role::TextInput, Role::List];

    pub fn label(self) -> &'static str {
        match self {
            Role::Button => "Button",
            Role::Link => "Link",
            Role::Checkbox => "Checkbox",
            Role::Toggle => "Toggle",
            Role::Slider => "Slider",
            Role::TextInput => "Text input",
            Role::List => "List",
        }
    }
}

/// How a frame sizes itself along one axis (figcraft's Fixed / Hug / Fill).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sizing {
    #[default]
    Fixed,
    /// Shrink to the children (Auto Layout frames, text).
    Hug,
    /// Take the free space of the Auto Layout parent.
    Fill,
}

/// The direction children flow in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayoutMode {
    #[default]
    Horizontal,
    Vertical,
}

/// Alignment along the flow direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MainAlign {
    #[default]
    Min,
    Center,
    Max,
    /// The free space goes between the children only.
    SpaceBetween,
}

/// Alignment across the flow direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CrossAlign {
    #[default]
    Min,
    Center,
    Max,
    Stretch,
}

/// Auto Layout on a frame (a subset of figcraft's `AutoLayout`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AutoLayout {
    pub mode: LayoutMode,
    /// Gap between children along the flow.
    pub gap: f64,
    pub padding: Insets,
    pub main_align: MainAlign,
    pub cross_align: CrossAlign,
    /// Wrap onto further lines when the children overflow.
    pub wrap: bool,
}

/// Horizontal text alignment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// A widget's look.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Style {
    pub fill: Option<Color>,
    pub stroke: Option<Color>,
    pub stroke_width: f64,
    pub corner_radius: f64,
    pub text_color: Color,
    pub font_size: f64,
    pub text_align: TextAlign,
    /// 0 (invisible) to 1 (opaque).
    pub opacity: f64,
    /// More fills painted over `fill`, bottom to top (see [`crate::style`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fills: Vec<Paint>,
    /// More strokes over `stroke`, each with its own width.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub strokes: Vec<StrokeLayer>,
    /// Drop shadows under the object, cast by its outline when it has a fill.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shadows: Vec<Shadow>,
    /// Lines of text this many font sizes apart.
    #[serde(skip_serializing_if = "is_default_line_height")]
    pub line_height: f64,
    /// Extra space between letters, in points (negative draws them closer).
    #[serde(skip_serializing_if = "is_zero")]
    pub letter_spacing: f64,
    /// The family its letters are from, by name (`Georgia`); empty: the stack's font ([`crate::fonts`]).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub font: String,
    /// How heavy the letters are: 400 regular, 700 bold; read by name as well.
    #[serde(skip_serializing_if = "is_regular", deserialize_with = "weight")]
    pub font_weight: u16,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
    /// Runs of the text styled apart from the rest ([`Span`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub spans: Vec<Span>,
}

/// A run of an object's text styled apart from the rest: characters `start` up to `end` (counted
/// in characters, clamped to the text), each setting only what it names.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    pub start: usize,
    pub end: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
}

/// `text` cut where `spans` start and end: each piece with the spans over it (later spans win),
/// in order, covering the whole text.
pub fn pieces<'a>(text: &'a str, spans: &[Span]) -> Vec<(&'a str, Option<Span>)> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let n = chars.len();
    let byte = |i: usize| chars.get(i).map_or(text.len(), |(b, _)| *b);
    let mut cuts: Vec<usize> = vec![0, n];
    for s in spans {
        cuts.push(s.start.min(n));
        cuts.push(s.end.min(n));
    }
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = Vec::new();
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a == b {
            continue;
        }
        let mut merged: Option<Span> = None;
        for s in spans.iter().filter(|s| s.start <= a && s.end >= b) {
            let m = merged.get_or_insert(Span { start: a, end: b, color: None, size: None, italic: false, underline: false, bold: false });
            m.color = s.color.or(m.color);
            m.size = s.size.or(m.size);
            m.italic |= s.italic;
            m.underline |= s.underline;
            m.bold |= s.bold;
        }
        out.push((&text[byte(a)..byte(b)], merged));
    }
    out
}

/// How far apart lines of text are, in font sizes, unless a style says otherwise.
pub const LINE_HEIGHT: f64 = 1.25;

fn is_default_line_height(v: &f64) -> bool {
    *v == LINE_HEIGHT
}

fn is_regular(w: &u16) -> bool {
    *w == crate::fonts::REGULAR
}

/// A weight as a number or by its name: `700`, `"bold"`, `"Extra light"`, `"normal"`.
fn weight<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u16, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Said {
        Number(f64),
        Name(String),
    }
    let plain = |t: &str| t.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
    match Said::deserialize(d)? {
        Said::Number(n) => Ok(n.clamp(1.0, 1000.0) as u16),
        Said::Name(t) => {
            let t = plain(&t);
            let known = crate::fonts::WEIGHTS.iter().find(|(_, name)| plain(name) == t).map(|(w, _)| *w);
            known.or_else(|| t.parse().ok()).or_else(|| (t == "normal" || t.is_empty()).then_some(crate::fonts::REGULAR)).ok_or_else(|| {
                serde::de::Error::custom(format!("fontWeight is a number from 100 to 900, or a name such as Regular, Semibold or Bold, not `{t}`"))
            })
        }
    }
}

impl Default for Style {
    fn default() -> Style {
        Style {
            fill: None,
            stroke: None,
            stroke_width: 1.0,
            corner_radius: 0.0,
            text_color: Color::BLACK,
            font_size: 14.0,
            text_align: TextAlign::Left,
            opacity: 1.0,
            fills: Vec::new(),
            strokes: Vec::new(),
            shadows: Vec::new(),
            line_height: LINE_HEIGHT,
            letter_spacing: 0.0,
            font: String::new(),
            font_weight: crate::fonts::REGULAR,
            italic: false,
            underline: false,
            spans: Vec::new(),
        }
    }
}

impl Style {
    /// Every fill, bottom to top: `fill` when set, then `fills`.
    pub fn fill_layers(&self) -> Vec<Paint> {
        self.fill.map(Paint::Solid).into_iter().chain(self.fills.iter().cloned()).collect()
    }

    /// Sets every fill, bottom to top: a solid bottom one goes in `fill`, the rest in `fills`.
    pub fn set_fill_layers(&mut self, mut layers: Vec<Paint>) {
        self.fill = match layers.first() {
            Some(Paint::Solid(c)) => Some(*c),
            _ => None,
        };
        if self.fill.is_some() {
            layers.remove(0);
        }
        self.fills = layers;
    }

    /// Whether anything fills it.
    pub fn has_fill(&self) -> bool {
        self.fill.is_some() || !self.fills.is_empty()
    }

    /// Every stroke, bottom to top: `stroke` at `stroke_width` when set, then `strokes`.
    pub fn stroke_layers(&self) -> Vec<StrokeLayer> {
        let first = self.stroke.map(|color| StrokeLayer { color, width: self.stroke_width });
        first.into_iter().chain(self.strokes.iter().copied()).collect()
    }

    /// Sets every stroke, bottom to top: the first in `stroke` and `stroke_width`, the rest in
    /// `strokes`.
    pub fn set_stroke_layers(&mut self, layers: Vec<StrokeLayer>) {
        let mut rest = layers.into_iter();
        match rest.next() {
            Some(first) => {
                self.stroke = Some(first.color);
                self.stroke_width = first.width;
            }
            None => self.stroke = None,
        }
        self.strokes = rest.collect();
    }
}

/// An object on a card or background.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Widget {
    pub id: WidgetId,
    pub name: String,
    pub kind: WidgetKind,
    /// Position and size, relative to the parent's top-left corner (the card's for a top-level
    /// widget). Under an Auto Layout parent, the layout pass decides the position.
    pub frame: Rect,
    #[serde(default)]
    pub style: Style,
    /// Kind-specific properties (see [`WidgetKind`]) and any the user adds.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Widget>,
    /// Auto Layout for a container's children.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<AutoLayout>,
    #[serde(default)]
    pub width_sizing: Sizing,
    #[serde(default)]
    pub height_sizing: Sizing,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub visible: bool,
    /// Locked widgets cannot be moved or resized in Edit mode.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    #[serde(default, skip_serializing_if = "Logic::is_empty")]
    pub logic: Logic,
    /// What it is for and what should happen when it is used; built apps have none.
    #[serde(default, skip_serializing_if = "Plan::is_empty")]
    pub plan: Plan,
    /// An optional role for the running app ([`Role`]); the object's look never depends on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// Degrees clockwise about the centre of its frame, more than -180 and at most 180. A
    /// container's rotation turns its children with it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: f64,
    /// Properties bound to design tokens (see [`crate::tokens::BINDABLE`]): each holds its
    /// token's current value.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tokens: BTreeMap<String, crate::TokenId>,
    /// The component this widget is an instance of ([`crate::components`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_of: Option<crate::ComponentId>,
    /// An instance's own changes to its component, by the id of the main component's widget
    /// they change.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<WidgetId, crate::components::Override>,
    /// Inside an instance: the main component's widget this one mirrors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub master: Option<WidgetId>,
    /// How it follows its container when the container changes size ([`crate::pins`]).
    #[serde(default, skip_serializing_if = "crate::pins::Pins::is_default")]
    pub pins: crate::pins::Pins,
    /// In a main component, a frame or group each instance fills with content of its own
    /// ([`crate::components`]): what the main has there shows until an instance puts something in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slot: bool,
    /// A frame that opens over the card and closes again ([`crate::window`]), at the top of a card or background.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<crate::Window>,
    #[serde(skip)]
    pub open: crate::window::Open,
}

fn yes() -> bool {
    true
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// `degrees` brought into the range a rotation is kept in: more than -180, at most 180.
pub fn normal_degrees(degrees: f64) -> f64 {
    let d = degrees.rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

fn is_true(b: &bool) -> bool {
    *b
}

impl Widget {
    /// A widget with default style and props for its kind.
    pub fn new(id: WidgetId, kind: WidgetKind, name: impl Into<String>, frame: Rect) -> Widget {
        let mut props = BTreeMap::new();
        let mut style = Style::default();
        match kind {
            WidgetKind::Button => {
                props.insert("label".into(), Value::from("Button"));
                style.fill = Some(Color::rgb(0xf2, 0xf2, 0xf5));
                style.stroke = Some(Color::rgb(0x8b, 0x8d, 0x98));
                style.corner_radius = 6.0;
                style.text_align = TextAlign::Center;
            }
            WidgetKind::Field => {
                props.insert("text".into(), Value::from(""));
                style.fill = Some(Color::WHITE);
                style.stroke = Some(Color::rgb(0x8b, 0x8d, 0x98));
            }
            WidgetKind::Text => {
                props.insert("text".into(), Value::from("Text"));
            }
            WidgetKind::Checkbox => {
                props.insert("label".into(), Value::from("Checkbox"));
                props.insert("checked".into(), Value::Bool(false));
            }
            WidgetKind::Slider => {
                props.insert("value".into(), Value::Number(0.0));
                props.insert("min".into(), Value::Number(0.0));
                props.insert("max".into(), Value::Number(100.0));
            }
            WidgetKind::Dropdown => {
                props.insert("options".into(), Value::List(vec!["One".into(), "Two".into()]));
                props.insert("selected".into(), Value::Number(0.0));
            }
            WidgetKind::Rectangle | WidgetKind::Ellipse | WidgetKind::Frame => {
                style.fill = Some(Color::rgb(0xe0, 0xe1, 0xe6));
            }
            WidgetKind::Polygon => {
                props.insert("sides".into(), Value::Number(6.0));
                style.fill = Some(Color::rgb(0xe0, 0xe1, 0xe6));
            }
            WidgetKind::Star => {
                props.insert("points".into(), Value::Number(5.0));
                props.insert("ratio".into(), Value::Number(crate::shape::STAR_RATIO));
                style.fill = Some(Color::rgb(0xe0, 0xe1, 0xe6));
            }
            WidgetKind::Line | WidgetKind::Path => {
                if kind == WidgetKind::Line {
                    props.insert("rising".into(), Value::Bool(false));
                } else {
                    // An arch, so a path added without its own `d` is still seen.
                    props.insert("d".into(), Value::from("M0 60 C40 0 120 0 160 60"));
                }
                style.stroke = Some(Color::rgb(0x3a, 0x41, 0x50));
                style.stroke_width = 2.0;
            }
            WidgetKind::Chart => {
                // Something to be seen until it has numbers of its own.
                let row = |day: &str, n: f64| Value::List(vec![day.into(), Value::Number(n)]);
                props.insert("shows".into(), Value::from("columns"));
                props.insert("columns".into(), Value::List(vec!["Day".into(), "Number".into()]));
                props.insert("rows".into(), Value::List(vec![row("Mon", 4.0), row("Tue", 7.0), row("Wed", 5.0), row("Thu", 9.0)]));
            }
            WidgetKind::Group | WidgetKind::Table | WidgetKind::Image | WidgetKind::Media | WidgetKind::Canvas => {}
        }
        Widget {
            id,
            name: name.into(),
            kind,
            frame,
            style,
            props,
            children: Vec::new(),
            layout: None,
            width_sizing: Sizing::Fixed,
            height_sizing: Sizing::Fixed,
            visible: true,
            locked: false,
            logic: Logic::default(),
            plan: Plan::default(),
            role: None,
            rotation: 0.0,
            tokens: BTreeMap::new(),
            instance_of: None,
            overrides: BTreeMap::new(),
            master: None,
            pins: crate::pins::Pins::default(),
            slot: false,
            window: None,
            open: crate::window::Open::default(),
        }
    }

    /// The innermost object on the path from this widget down to `id` that has a role: the one a
    /// click on `id` belongs to. `None` when nothing on the path has a role, or `id` is not here.
    pub fn role_owner(&self, id: WidgetId) -> Option<WidgetId> {
        let path = self.path_to(id)?;
        let mut owner = None;
        let mut w = self;
        for (i, step) in path.iter().enumerate() {
            if i > 0 {
                w = w.children.iter().find(|c| c.id == *step)?;
            }
            if w.role.is_some() {
                owner = Some(w.id);
            }
        }
        owner
    }

    /// A property's value, `Null` when unset.
    pub fn prop(&self, name: &str) -> &Value {
        self.props.get(name).unwrap_or(&Value::Null)
    }

    /// The path of ids from this widget down to `id` (both ends included), searching children
    /// depth-first; `None` when `id` is not in this subtree.
    pub fn path_to(&self, id: WidgetId) -> Option<Vec<WidgetId>> {
        if self.id == id {
            return Some(vec![self.id]);
        }
        self.children.iter().find_map(|child| {
            let mut path = child.path_to(id)?;
            path.insert(0, self.id);
            Some(path)
        })
    }

    /// This widget or a descendant with `id`.
    pub fn find(&self, id: WidgetId) -> Option<&Widget> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(id))
    }

    /// This widget or a descendant with `id`, mutably.
    pub fn find_mut(&mut self, id: WidgetId) -> Option<&mut Widget> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter_mut().find_map(|c| c.find_mut(id))
    }

    /// Calls `f` on this widget and every descendant, parents first.
    pub fn walk<'a>(&'a self, f: &mut impl FnMut(&'a Widget)) {
        f(self);
        for c in &self.children {
            c.walk(f);
        }
    }

    /// [`Widget::walk`] without the objects whose logic is switched off, and what is in them.
    pub fn walk_running<'a>(&'a self, f: &mut impl FnMut(&'a Widget)) {
        if self.logic.off {
            return;
        }
        f(self);
        for c in &self.children {
            c.walk_running(f);
        }
    }

    /// Calls `f` on this widget and every descendant, parents first, mutably.
    pub fn walk_mut(&mut self, f: &mut impl FnMut(&mut Widget)) {
        f(self);
        for c in &mut self.children {
            c.walk_mut(f);
        }
    }

    /// A deep copy whose widget and descendants all get ids from `next_id`.
    pub fn copy_with_new_ids(&self, next_id: &mut impl FnMut() -> WidgetId) -> Widget {
        let mut w = self.clone();
        w.reassign_ids(next_id);
        w
    }

    fn reassign_ids(&mut self, next_id: &mut impl FnMut() -> WidgetId) {
        self.id = next_id();
        for c in &mut self.children {
            c.reassign_ids(next_id);
        }
    }
}

/// The two ends of a line laid out in `rect`: top-left to bottom-right, or with `rising`
/// bottom-left to top-right.
pub fn line_ends(rect: Rect, rising: bool) -> (Point, Point) {
    if rising { (Point::new(rect.x0, rect.y1), Point::new(rect.x1, rect.y0)) } else { (Point::new(rect.x0, rect.y0), Point::new(rect.x1, rect.y1)) }
}

/// The frame and `rising` of a line from `a` to `b`, the inverse of [`line_ends`] (which end is
/// which is not kept: a line has no direction yet).
pub fn line_through(a: Point, b: Point) -> (Rect, bool) {
    let rect = Rect::new(a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y));
    // Rising when one end is left and below the other: x grows while y shrinks.
    let rising = (b.x - a.x) * (b.y - a.y) < 0.0;
    (rect, rising)
}

/// The list holding `id` (a top-level list or a container's children) and its index there.
pub(crate) fn locate_in(list: &mut Vec<Widget>, id: WidgetId) -> Option<(&mut Vec<Widget>, usize)> {
    if let Some(i) = list.iter().position(|w| w.id == id) {
        return Some((list, i));
    }
    for w in list.iter_mut() {
        if let Some(found) = locate_in(&mut w.children, id) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use hs_geom::{Point, Rect};

    use super::{WidgetKind, line_ends, line_through};

    #[test]
    fn a_line_and_its_frame_turn_into_each_other() {
        let p = |x, y| Point::new(x, y);
        // Each row: one end, the other end, the frame, rising.
        let rows = [
            (p(10.0, 10.0), p(110.0, 60.0), Rect::new(10.0, 10.0, 110.0, 60.0), false),
            (p(110.0, 60.0), p(10.0, 10.0), Rect::new(10.0, 10.0, 110.0, 60.0), false),
            (p(10.0, 60.0), p(110.0, 10.0), Rect::new(10.0, 10.0, 110.0, 60.0), true),
            (p(110.0, 10.0), p(10.0, 60.0), Rect::new(10.0, 10.0, 110.0, 60.0), true),
            (p(0.0, 50.0), p(200.0, 50.0), Rect::new(0.0, 50.0, 200.0, 50.0), false),
            (p(30.0, 90.0), p(30.0, 0.0), Rect::new(30.0, 0.0, 30.0, 90.0), false),
        ];
        for (a, b, rect, rising) in rows {
            assert_eq!(line_through(a, b), (rect, rising), "{a:?} to {b:?}");
            let (s, e) = line_ends(rect, rising);
            assert!((s == a && e == b) || (s == b && e == a), "{a:?} to {b:?} came back as {s:?} to {e:?}");
        }
        assert_eq!(WidgetKind::Line.min_side(), 0.0);
        assert_eq!(WidgetKind::Path.min_side(), 0.0);
        assert_eq!(WidgetKind::Rectangle.min_side(), 1.0);
        assert_eq!(WidgetKind::Star.min_side(), 1.0);
    }

    #[test]
    fn rotations_are_kept_between_minus_180_and_180() {
        for (given, kept) in [(0.0, 0.0), (90.0, 90.0), (180.0, 180.0), (-180.0, 180.0), (270.0, -90.0), (-450.0, -90.0), (725.0, 5.0)] {
            assert_eq!(super::normal_degrees(given), kept, "{given}");
        }
    }
}
