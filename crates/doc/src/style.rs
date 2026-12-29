//! Layered style (the style guide's step 8): fills over fills, strokes over strokes, linear
//! gradients and drop shadows.
//!
//! A [`crate::Style`] keeps its first solid fill in `fill` and its first stroke in `stroke` and
//! `stroke_width`, as files, scripts and agents have always had them; more go in `fills` and
//! `strokes`. [`crate::Style::fill_layers`] and [`crate::Style::set_fill_layers`] (and the stroke
//! pair) see them as one list, bottom to top.

use hs_geom::{Color, Point, Rect, Vec2};
use serde::{Deserialize, Serialize};

/// What a style writes for `key` when it leaves the key out: the plain value.
pub fn left_out(key: &str) -> serde_json::Value {
    match key {
        "lineHeight" => serde_json::json!(crate::widget::LINE_HEIGHT),
        "letterSpacing" => serde_json::json!(0.0),
        "font" => serde_json::json!(""),
        "fontWeight" => serde_json::json!(crate::fonts::REGULAR),
        "italic" | "underline" => serde_json::json!(false),
        _ => serde_json::json!([]),
    }
}

/// What to change to make the look `from` the look `to`, as `widget.set` takes it: only what
/// differs, also where a list became empty or a value plain again, which a style leaves out.
pub fn changes(from: &crate::Style, to: &crate::Style) -> serde_json::Map<String, serde_json::Value> {
    let map = |s| match serde_json::to_value(s) {
        Ok(serde_json::Value::Object(m)) => m,
        _ => serde_json::Map::new(),
    };
    let (from, to) = (map(from), map(to));
    let mut out = serde_json::Map::new();
    for k in from.keys().chain(to.keys()) {
        let value = |m: &serde_json::Map<String, serde_json::Value>| m.get(k).cloned().unwrap_or_else(|| left_out(k));
        if value(&from) != value(&to) {
            out.insert(k.clone(), value(&to));
        }
    }
    out
}

/// How much `a` stands out from `b`: 1 not at all, 21 black on white (WCAG 2's contrast ratio).
pub fn contrast(a: Color, b: Color) -> f64 {
    let light = |c: Color| {
        let part = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * part(c.r) + 0.7152 * part(c.g) + 0.0722 * part(c.b)
    };
    let (x, y) = (light(a), light(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// `over` as it looks painted on `under`, `opacity` strong.
pub fn blend(over: Color, under: Color, opacity: f64) -> Color {
    let k = (f64::from(over.a) / 255.0 * opacity).clamp(0.0, 1.0);
    let part = |o: u8, u: u8| (f64::from(o) * k + f64::from(u) * (1.0 - k)).round() as u8;
    Color::rgb(part(over.r, under.r), part(over.g, under.g), part(over.b, under.b))
}

/// The colour nearest to `ink` that stands out from `under` at least `enough`: darker or lighter, whichever gets
/// there with less change.
pub fn readable(ink: Color, under: Color, enough: f64) -> Color {
    let towards = |end: Color| (0..=20).map(|i| (i, blend(end, ink, f64::from(i) / 20.0))).find(|(_, c)| contrast(*c, under) >= enough);
    let found = [towards(Color::BLACK), towards(Color::WHITE)].into_iter().flatten().min_by_key(|(steps, _)| *steps);
    found.map_or(if contrast(Color::BLACK, under) > contrast(Color::WHITE, under) { Color::BLACK } else { Color::WHITE }, |(_, c)| c)
}

/// What fills an outline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Paint {
    /// One colour: `{"solid": "#rrggbb"}`.
    Solid(Color),
    /// A linear gradient: `{"linear": {"angle": 90, "stops": [{"at": 0, "color": ..}, ..]}}`.
    Linear(Gradient),
}

/// A linear gradient across the object's box, like CSS's: the line it runs along passes through
/// the box's centre, long enough that the first and last stops touch opposite corners.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Gradient {
    /// The direction the colours run, in degrees clockwise from left to right: 0 runs left to
    /// right, 90 top to bottom.
    pub angle: f64,
    /// Where each colour sits along the line, 0 to 1. Fewer than two act as one colour.
    pub stops: Vec<Stop>,
}

impl Default for Gradient {
    fn default() -> Gradient {
        Gradient { angle: 90.0, stops: vec![Stop { at: 0.0, color: Color::WHITE }, Stop { at: 1.0, color: Color::rgb(0xc8, 0xc9, 0xd0) }] }
    }
}

/// One colour of a gradient.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stop {
    /// 0 at the start of the line, 1 at its end.
    pub at: f64,
    pub color: Color,
}

impl Gradient {
    /// The start and end of the line the colours run along, for a box `rect`.
    pub fn ends(&self, rect: Rect) -> (Point, Point) {
        let (s, c) = self.angle.to_radians().sin_cos();
        let half = (rect.width() * c.abs() + rect.height() * s.abs()) / 2.0;
        let d = Vec2::new(c, s) * half;
        (rect.center() - d, rect.center() + d)
    }

    /// The stops in order, each between 0 and 1, at least two (a lone colour is repeated; none
    /// is transparent).
    pub fn sorted_stops(&self) -> Vec<Stop> {
        let mut stops: Vec<Stop> = self.stops.iter().map(|s| Stop { at: if s.at.is_finite() { s.at.clamp(0.0, 1.0) } else { 0.0 }, ..*s }).collect();
        stops.sort_by(|a, b| a.at.total_cmp(&b.at));
        match stops.as_slice() {
            [] => vec![Stop { at: 0.0, color: Color::TRANSPARENT }, Stop { at: 1.0, color: Color::TRANSPARENT }],
            [one] => vec![Stop { at: 0.0, ..*one }, Stop { at: 1.0, ..*one }],
            _ => stops,
        }
    }

    /// The colour at `t` along the line (0 to 1; before the first stop its colour, past the last
    /// its colour), mixed straight between the stops either side.
    pub fn color_at(&self, t: f64) -> Color {
        let stops = self.sorted_stops();
        let (first, last) = (stops[0], stops[stops.len() - 1]);
        if t <= first.at {
            return first.color;
        }
        for pair in stops.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if t <= b.at {
                let k = if b.at > a.at { (t - a.at) / (b.at - a.at) } else { 1.0 };
                return mix(a.color, b.color, k);
            }
        }
        last.color
    }
}

/// `a` mixed `k` (0 to 1) of the way to `b`, channel by channel.
pub fn mix(a: Color, b: Color, k: f64) -> Color {
    let k = k.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| (f64::from(x) + (f64::from(y) - f64::from(x)) * k).round().clamp(0.0, 255.0) as u8;
    Color::rgba(ch(a.r, b.r), ch(a.g, b.g), ch(a.b, b.b), ch(a.a, b.a))
}

/// One stroke more, over the object's `stroke`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrokeLayer {
    pub color: Color,
    pub width: f64,
}

/// A drop shadow: the object's outline, moved by `x`, `y`, grown by `spread`, softened over
/// `blur`, under everything the object draws. Only an object with a fill casts one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shadow {
    pub color: Color,
    pub x: f64,
    pub y: f64,
    pub blur: f64,
    pub spread: f64,
}

impl Default for Shadow {
    fn default() -> Shadow {
        Shadow { color: Color::rgba(0, 0, 0, 64), x: 0.0, y: 4.0, blur: 12.0, spread: 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use hs_geom::{Color, Point, Rect};

    use super::{Gradient, Paint, Shadow, Stop, changes, mix};
    use crate::Style;

    #[test]
    fn changes_say_what_was_taken_away_too() {
        let plain = Style::default();
        let mut rich =
            Style { fill: Some(Color::WHITE), line_height: 2.0, letter_spacing: 3.0, shadows: vec![Shadow::default()], ..Style::default() };
        rich.set_fill_layers(vec![Paint::Solid(Color::WHITE), Paint::Linear(Gradient::default())]);
        for (a, b) in [(&plain, &rich), (&rich, &plain)] {
            let mut v = serde_json::to_value(a).unwrap();
            let c = changes(a, b);
            let mut keys: Vec<&str> = c.keys().map(String::as_str).collect();
            keys.sort_unstable();
            assert_eq!(keys, ["fill", "fills", "letterSpacing", "lineHeight", "shadows"]);
            v.as_object_mut().unwrap().extend(c);
            assert_eq!(&serde_json::from_value::<Style>(v).unwrap(), b);
        }
        assert!(changes(&rich, &rich).is_empty());
    }

    #[test]
    fn a_gradient_runs_corner_to_corner_along_its_angle() {
        let r = Rect::new(0.0, 0.0, 200.0, 100.0);
        let g = |angle| Gradient { angle, ..Gradient::default() };
        assert_eq!(g(0.0).ends(r), (Point::new(0.0, 50.0), Point::new(200.0, 50.0)));
        let (a, b) = g(90.0).ends(r);
        assert!(a.distance(Point::new(100.0, 0.0)) < 1e-9 && b.distance(Point::new(100.0, 100.0)) < 1e-9);
        // At 45 degrees the line is long enough to reach the far corners: 150 * sqrt 2.
        let (a, b) = g(45.0).ends(r);
        assert!((a.distance(b) - 150.0 * std::f64::consts::SQRT_2).abs() < 1e-9);
    }

    #[test]
    fn colours_mix_between_stops_and_hold_past_the_ends() {
        let red = Color::rgb(255, 0, 0);
        let blue = Color::rgb(0, 0, 255);
        let g = Gradient { angle: 0.0, stops: vec![Stop { at: 0.75, color: blue }, Stop { at: 0.25, color: red }] };
        assert_eq!(g.color_at(0.0), red, "before the first stop, sorted");
        assert_eq!(g.color_at(0.5), Color::rgb(128, 0, 128));
        assert_eq!(g.color_at(1.0), blue);
        let one = Gradient { angle: 0.0, stops: vec![Stop { at: 0.3, color: red }] };
        assert_eq!((one.color_at(0.0), one.color_at(1.0)), (red, red));
        assert_eq!(mix(Color::rgba(0, 0, 0, 0), Color::WHITE, 0.5), Color::rgba(128, 128, 128, 128));
    }

    #[test]
    fn fills_and_strokes_are_one_list_with_the_old_fields_first() {
        let mut s = Style::default();
        let red = Color::rgb(255, 0, 0);
        let grad = Paint::Linear(Gradient::default());
        s.set_fill_layers(vec![Paint::Solid(red), grad.clone()]);
        assert_eq!((s.fill, s.fills.clone()), (Some(red), vec![grad.clone()]), "a solid bottom fill stays in `fill`");
        assert_eq!(s.fill_layers(), vec![Paint::Solid(red), grad.clone()]);
        s.set_fill_layers(vec![grad.clone()]);
        assert_eq!((s.fill, s.fills.len()), (None, 1), "a gradient at the bottom: no plain fill");
        assert!(s.has_fill());
        s.set_fill_layers(Vec::new());
        assert!(!s.has_fill());
        let strokes = vec![super::StrokeLayer { color: red, width: 3.0 }, super::StrokeLayer { color: Color::BLACK, width: 1.0 }];
        s.set_stroke_layers(strokes.clone());
        assert_eq!((s.stroke, s.stroke_width, s.strokes.len()), (Some(red), 3.0, 1));
        assert_eq!(s.stroke_layers(), strokes);
        // Old files read as before; the new lists are left out when empty.
        let old: Style = serde_json::from_str(r##"{"fill":"#e0e1e6","strokeWidth":2}"##).unwrap_or_default();
        assert_eq!((old.fill, old.fills.len(), old.shadows.len()), (Some(Color::rgb(0xe0, 0xe1, 0xe6)), 0, 0));
        let json = serde_json::to_string(&Style::default()).unwrap_or_default();
        assert!(!json.contains("fills") && !json.contains("shadows"), "{json}");
        let shadow: Shadow = serde_json::from_str(r#"{"y": 8}"#).unwrap_or_default();
        assert_eq!((shadow.y, shadow.blur), (8.0, 12.0), "unset fields take the usual shadow's");
    }
}
