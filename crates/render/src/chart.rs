//! A chart of a table's rows: the first column names them, each column of numbers after it is a series. As columns, as
//! bars lying down, or as lines. It has one scale, thin marks, a legend from two series on, and a number at each bar
//! where they fit, else a scale at the side. The eight colours are told apart by people who see colours differently
//! too, in this order; a series keeps its colour whatever else is shown.

use hs_doc::words::Letters;
use hs_doc::{CardId, Stack, Style, TextAlign, Value, WidgetId};
use hs_geom::kurbo::{RoundedRect, RoundedRectRadii, Shape as _};
use hs_geom::{BezPath, Color, Point, Rect};

use crate::{DrawCmd, Shape, fade};

/// The colours of the series on something light, and on something dark.
const ON_LIGHT: [Color; 8] = [
    Color::rgb(0x25, 0x7d, 0xe0),
    Color::rgb(0xf4, 0x72, 0x30),
    Color::rgb(0x00, 0xb8, 0x94),
    Color::rgb(0xf2, 0xa6, 0x00),
    Color::rgb(0xee, 0x7f, 0xac),
    Color::rgb(0x00, 0x8a, 0x17),
    Color::rgb(0x6a, 0x4c, 0xe2),
    Color::rgb(0xec, 0x46, 0x47),
];
const ON_DARK: [Color; 8] = [
    Color::rgb(0x33, 0x8c, 0xed),
    Color::rgb(0xe7, 0x66, 0x24),
    Color::rgb(0x00, 0xa8, 0x88),
    Color::rgb(0xd2, 0x8e, 0x05),
    Color::rgb(0xe2, 0x4d, 0x8b),
    Color::rgb(0x0a, 0xac, 0x23),
    Color::rgb(0x98, 0x87, 0xef),
    Color::rgb(0xeb, 0x62, 0x63),
];

/// What a point or a bar stands for, and where the pointer finds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub at: Rect,
    pub label: String,
    /// The series, its colour and its number there.
    pub values: Vec<(String, Color, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Data {
    labels: Vec<String>,
    series: Vec<(String, Vec<Option<f64>>)>,
}

fn list(v: Value) -> Vec<Value> {
    match v {
        Value::List(items) => items,
        Value::Null => Vec::new(),
        other => other.as_text().lines().map(Value::from).collect(),
    }
}

/// The number in a cell, also with a currency or a percent sign and commas between thousands.
fn number(v: &Value) -> Option<f64> {
    v.as_number()
        .or_else(|| v.as_text().trim().trim_matches(['$', '\u{20ac}', '\u{a3}', '%', ' ']).replace(',', "").parse().ok())
        .filter(|n: &f64| n.is_finite())
}

impl Data {
    fn read(columns: Value, rows: Value) -> Data {
        let names: Vec<String> = list(columns).iter().map(Value::as_text).collect();
        let rows: Vec<Vec<Value>> = list(rows)
            .into_iter()
            .map(|r| match r {
                Value::List(cells) => cells,
                Value::Text(t) if t.contains('\t') => t.split('\t').map(Value::from).collect(),
                one => vec![one],
            })
            .collect();
        let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
        // One column alone is the numbers themselves.
        let first = usize::from(wide > 1);
        let series = (first..wide).filter_map(|c| {
            let values: Vec<Option<f64>> = rows.iter().map(|r| r.get(c).and_then(number)).collect();
            values.iter().any(Option::is_some).then(|| (names.get(c).cloned().unwrap_or_default(), values))
        });
        let labels = rows.iter().map(|r| if first == 1 { r.first().map(Value::as_text).unwrap_or_default() } else { String::new() }).collect();
        Data { labels, series: series.take(ON_LIGHT.len()).collect() }
    }

    fn range(&self) -> (f64, f64) {
        let all = || self.series.iter().flat_map(|s| s.1.iter().flatten().copied());
        (all().fold(f64::INFINITY, f64::min), all().fold(f64::NEG_INFINITY, f64::max))
    }
}

/// A step people count in: 1, 2, 2.5 or 5 times a power of ten.
fn step(range: f64, parts: f64) -> f64 {
    let raw = (range / parts).max(1e-9);
    let power = 10f64.powf(raw.log10().floor());
    let times = [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().find(|t| t * power >= raw - 1e-12).unwrap_or(10.0);
    times * power
}

/// `1250` as `1,250`, `0.30000001` as `0.3`.
fn said(n: f64) -> String {
    let places = if n.abs() >= 1000.0 { 0 } else { 2 };
    let text = format!("{:.places$}", n.abs());
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let part = part.trim_end_matches('0');
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if !part.is_empty() {
        out.push('.');
        out.push_str(part);
    }
    let zero = out.chars().all(|c| matches!(c, '0' | '.' | ','));
    if n < 0.0 && !zero { format!("-{out}") } else { out }
}

/// A number on the scale: `20K` once it reaches ten thousand.
fn short(n: f64, most: f64) -> String {
    match most.abs() {
        m if m >= 1e9 => format!("{}B", said(n / 1e9)),
        m if m >= 1e6 => format!("{}M", said(n / 1e6)),
        m if m >= 1e4 => format!("{}K", said(n / 1e3)),
        _ => said(n),
    }
    .replace("0K", if n == 0.0 { "0" } else { "0K" })
    .replace("0M", if n == 0.0 { "0" } else { "0M" })
    .replace("0B", if n == 0.0 { "0" } else { "0B" })
}

struct Chart<'a> {
    data: &'a Data,
    /// The letters of names and numbers.
    style: Style,
    letters: Letters,
    text: Color,
    quiet: Color,
    rule: Color,
    colours: Vec<Color>,
    surface: Option<Color>,
    out: Vec<DrawCmd>,
    marks: Vec<Mark>,
}

impl Chart<'_> {
    fn wide(&self, text: &str) -> f64 {
        self.letters.width(text, &self.style)
    }

    /// `text` in at most `room`, with a mark where it was cut.
    fn cut(&self, text: &str, room: f64) -> String {
        if self.wide(text) <= room {
            return text.to_string();
        }
        let mut kept = String::new();
        for c in text.chars() {
            if self.wide(&format!("{kept}{c}\u{2026}")) > room {
                break;
            }
            kept.push(c);
        }
        if kept.is_empty() { kept } else { format!("{}\u{2026}", kept.trim_end()) }
    }

    fn write(&mut self, rect: Rect, text: String, align: TextAlign, colour: Color) {
        if text.is_empty() {
            return;
        }
        self.out.push(DrawCmd::Text {
            rect,
            text,
            color: colour,
            size: self.style.font_size,
            align,
            angle: 0.0,
            line_height: 1.2,
            spacing: 0.0,
            wrap: false,
            spans: Vec::new(),
            face: hs_doc::fonts::Pick { family: self.style.font.clone(), weight: self.style.font_weight, italic: self.style.italic },
            underline: self.style.underline,
        });
    }

    fn hairline(&mut self, from: Point, to: Point, colour: Color) {
        self.out.push(DrawCmd::Line { from, to, color: colour, width: 1.0 });
    }

    fn line_height(&self) -> f64 {
        self.style.font_size * 1.5
    }

    /// The names of the series beside their colours, along the top; gives back what is left under them.
    fn legend(&mut self, rect: Rect) -> Rect {
        let (high, key) = (self.line_height(), self.style.font_size * 0.75);
        // In a small box the marks come first.
        if self.data.series.len() < 2 || rect.height() < 4.0 * high {
            return rect;
        }
        let (mut x, mut y) = (rect.x0, rect.y0);
        for (i, (name, _)) in self.data.series.iter().enumerate() {
            let name = self.cut(name, rect.width() - key - 6.0);
            let wide = key + 6.0 + self.wide(&name);
            if x > rect.x0 && x + wide > rect.x1 {
                if y + 2.0 * high > rect.y0 + 0.4 * rect.height() {
                    break;
                }
                (x, y) = (rect.x0, y + high);
            }
            let top = y + (high - key) / 2.0;
            let colour = self.colours[i];
            self.out.push(DrawCmd::Fill { rect: Rect::new(x, top, x + key, top + key), shape: Shape::Rect { corner_radius: 2.0 }, color: colour });
            self.write(Rect::new(x + key + 6.0, y, x + wide + 4.0, y + high), name, TextAlign::Left, self.quiet);
            x += wide + 16.0;
        }
        Rect::new(rect.x0, (y + high + 6.0).min(rect.y1), rect.x1, rect.y1)
    }

    /// A bar from `base`, its other end rounded.
    fn bar(&mut self, rect: Rect, base: Side, colour: Color) {
        let r = 4f64.min(rect.width() / 2.0).min(rect.height() / 2.0);
        let radii = match base {
            Side::Bottom => RoundedRectRadii::new(r, r, 0.0, 0.0),
            Side::Top => RoundedRectRadii::new(0.0, 0.0, r, r),
            Side::Left => RoundedRectRadii::new(0.0, r, r, 0.0),
            Side::Right => RoundedRectRadii::new(r, 0.0, 0.0, r),
        };
        let path = RoundedRect::from_rect(rect, radii).to_path(0.1);
        self.out.push(DrawCmd::FillPath { path, color: colour });
    }

    fn mark(&self, i: usize, at: Rect) -> Mark {
        let values = self.data.series.iter().zip(&self.colours);
        Mark {
            at,
            label: self.data.labels[i].clone(),
            values: values.filter_map(|((name, v), c)| Some((name.clone(), *c, said((*v.get(i)?)?)))).collect(),
        }
    }

    /// How thick a bar is when `each` of a group share `band`.
    fn thick(&self, band: f64, each: usize) -> f64 {
        let gaps = 2.0 * (each - 1) as f64;
        ((band * 0.74 - gaps) / each as f64).min(self.style.font_size * 1.8).max(1.0)
    }

    /// The scale at the side with its lines, for what stands upright. Gives the room for the marks and what is where.
    fn scale(&mut self, room: Rect, low: f64, high: f64, numbers: bool) -> (Rect, impl Fn(f64) -> f64 + use<>) {
        let step = step(high - low, (room.height() / (self.style.font_size * 3.2)).clamp(2.0, 5.0));
        let (low, high) = ((low / step + 1e-9).floor() * step, (high / step - 1e-9).ceil() * step);
        let high = if high > low { high } else { low + step };
        let ticks: Vec<f64> = (0..=((high - low) / step).round() as usize).map(|i| low + i as f64 * step).collect();
        let most = low.abs().max(high.abs());
        let side = if numbers { ticks.iter().map(|t| self.wide(&short(*t, most))).fold(0.0, f64::max) + 8.0 } else { 0.0 };
        let plot = Rect::new((room.x0 + side).min(room.x1), room.y0, room.x1, room.y1);
        let y = move |v: f64| plot.y1 - (v - low) / (high - low) * plot.height();
        for t in ticks.iter().filter(|_| numbers) {
            let at = y(*t);
            self.hairline(Point::new(plot.x0, at), Point::new(plot.x1, at), self.rule);
            let half = self.line_height() / 2.0;
            self.write(Rect::new(room.x0, at - half, plot.x0 - 8.0 + 2.0, at + half), short(*t, most), TextAlign::Right, self.quiet);
        }
        if !numbers {
            let at = y(0f64.clamp(low, high));
            self.hairline(Point::new(plot.x0, at), Point::new(plot.x1, at), self.rule);
        }
        (plot, y)
    }

    /// The names under the columns or points: every one, or every second, third … when they are long. A name near a side
    /// of the chart (`rect`) moves inwards rather than out of it.
    fn under(&mut self, plot: Rect, rect: Rect) {
        let n = self.data.labels.len();
        let band = plot.width() / n.max(1) as f64;
        let widest = self.data.labels.iter().map(|l| self.wide(l)).fold(0.0, f64::max).min(self.style.font_size * 7.0) + 8.0;
        let every = (widest / band).ceil().max(1.0) as usize;
        for i in (0..n).step_by(every) {
            let middle = plot.x0 + (i as f64 + 0.5) * band;
            let half = band * every as f64 / 2.0;
            let (from, to) = ((middle - half).max(rect.x0), (middle + half).min(rect.x1));
            let text = self.cut(&self.data.labels[i], to - from - 4.0);
            let wide = self.wide(&text) / 2.0 + 2.0;
            let middle = middle.min(to - wide).max(from + wide);
            self.write(Rect::new(middle - wide, rect.y1 - self.line_height(), middle + wide, rect.y1), text, TextAlign::Center, self.quiet);
        }
    }

    fn columns(&mut self, rect: Rect) {
        let (low, high) = self.data.range();
        let (n, each) = (self.data.labels.len(), self.data.series.len());
        let line = self.line_height();
        let named = self.data.labels.iter().any(|l| !l.is_empty());
        let bottom = rect.y1 - if named { line + 2.0 } else { 0.0 };
        // A number on each column in place of a scale, where all of them fit.
        let widest = self.data.series[0].1.iter().flatten().map(|v| self.wide(&said(*v))).fold(0.0, f64::max);
        let direct = each == 1 && widest + 4.0 <= rect.width() / n as f64;
        let above = if direct { line } else { self.style.font_size * 0.6 };
        let below = if direct && low < 0.0 { line } else { 0.0 };
        let room = Rect::new(rect.x0, rect.y0 + above, rect.x1, bottom - below);
        if room.height() < 8.0 {
            return;
        }
        let (plot, y) = self.scale(room, low.min(0.0), high.max(0.0), !direct);
        let band = plot.width() / n as f64;
        let thick = self.thick(band, each);
        let base = y(0.0);
        for i in 0..n {
            let left = plot.x0 + (i as f64 + 0.5) * band - (thick * each as f64 + 2.0 * (each - 1) as f64) / 2.0;
            for s in 0..each {
                let Some(v) = self.data.series[s].1[i] else { continue };
                let (x, at) = (left + s as f64 * (thick + 2.0), y(v));
                let (top, end) = (at.min(base), at.max(base));
                if end - top >= 0.5 {
                    self.bar(Rect::new(x, top, x + thick, end), if v < 0.0 { Side::Top } else { Side::Bottom }, self.colours[s]);
                }
                if direct {
                    let middle = x + thick / 2.0;
                    let at = if v < 0.0 {
                        Rect::new(middle - band / 2.0, end, middle + band / 2.0, end + line)
                    } else {
                        Rect::new(middle - band / 2.0, top - line, middle + band / 2.0, top)
                    };
                    self.write(at, said(v), TextAlign::Center, self.text);
                }
            }
            let mark = self.mark(i, Rect::new(plot.x0 + i as f64 * band, rect.y0, plot.x0 + (i + 1) as f64 * band, rect.y1));
            self.marks.push(mark);
        }
        if named {
            self.under(plot, rect);
        }
    }

    fn bars(&mut self, rect: Rect) {
        let (low, high) = self.data.range();
        let (low, high) = (low.min(0.0), high.max(0.0));
        let (all, each) = (self.data.labels.len(), self.data.series.len());
        let line = self.line_height();
        // As many as can be read; the rest is counted.
        let least = (line * 0.9).max(each as f64 * 5.0);
        let fit = ((rect.height() / least).floor() as usize).max(1);
        let n = if all > fit { fit.saturating_sub(1).max(1) } else { all };
        let names = self.data.labels.iter().take(n).map(|l| self.wide(l)).fold(0.0, f64::max);
        let names = if names > 0.0 { (names + 10.0).min(rect.width() * 0.4) } else { 0.0 };
        let numbers = self.data.series.iter().flat_map(|s| s.1.iter().take(n).flatten()).map(|v| self.wide(&said(*v))).fold(0.0, f64::max) + 8.0;
        let left = if low < 0.0 { numbers } else { 0.0 };
        let plot = Rect::new(rect.x0 + names + left, rect.y0, (rect.x1 - numbers).max(rect.x0 + names + left + 4.0), rect.y1);
        let x = |v: f64| plot.x0 + (v - low) / (high - low).max(1e-9) * plot.width();
        let band = (rect.height() / (n + usize::from(n < all)) as f64).min(self.style.font_size * 3.0 * (1.0 + (each - 1) as f64 * 0.6));
        let thick = self.thick(band, each);
        let base = x(0.0);
        for i in 0..n {
            let top = rect.y0 + i as f64 * band;
            let name = self.cut(&self.data.labels[i], names - 10.0);
            self.write(Rect::new(rect.x0, top, rect.x0 + names - 8.0, top + band), name, TextAlign::Left, self.quiet);
            let start = top + (band - thick * each as f64 - 2.0 * (each - 1) as f64) / 2.0;
            for s in 0..each {
                let Some(v) = self.data.series[s].1[i] else { continue };
                let (y, at) = (start + s as f64 * (thick + 2.0), x(v));
                if (at - base).abs() >= 0.5 {
                    self.bar(Rect::new(at.min(base), y, at.max(base), y + thick), if v < 0.0 { Side::Right } else { Side::Left }, self.colours[s]);
                }
                // One number for each bar, while the lines of a group are far enough apart.
                if thick >= self.style.font_size * 0.9 || each == 1 {
                    let middle = y + thick / 2.0;
                    let (from, align) = if v < 0.0 { (at - numbers, TextAlign::Right) } else { (at + 2.0, TextAlign::Left) };
                    self.write(Rect::new(from, middle - line / 2.0, from + numbers, middle + line / 2.0), said(v), align, self.text);
                }
            }
            let mark = self.mark(i, Rect::new(rect.x0, top, rect.x1, top + band));
            self.marks.push(mark);
        }
        self.hairline(Point::new(base, rect.y0), Point::new(base, rect.y0 + n as f64 * band), self.rule);
        if n < all {
            let top = rect.y0 + n as f64 * band;
            self.write(Rect::new(rect.x0, top, rect.x1, top + band), format!("and {} more", all - n), TextAlign::Left, self.quiet);
        }
    }

    fn lines(&mut self, rect: Rect) {
        let (low, high) = self.data.range();
        let n = self.data.labels.len();
        let line = self.line_height();
        let named = self.data.labels.iter().any(|l| !l.is_empty());
        let bottom = rect.y1 - if named { line + 4.0 } else { 0.0 };
        // A line shows change: when all of it is far from nought, the scale begins near it.
        let from = if low >= 0.0 && high - low > 0.4 * high { 0.0 } else { low };
        // The last number stands at the end of a line that is alone.
        let last = (self.data.series.len() == 1).then(|| self.data.series[0].1.iter().rposition(Option::is_some)).flatten();
        let end = last.and_then(|i| self.data.series[0].1[i]).map(said);
        let right = end.as_ref().map_or(6.0, |t| self.wide(t) + 12.0);
        let room = Rect::new(rect.x0, rect.y0 + self.style.font_size * 0.6, rect.x1 - right, bottom);
        if room.height() < 8.0 || room.width() < 20.0 {
            return;
        }
        let (plot, y) = self.scale(room, from.min(high), high.max(from), true);
        let band = plot.width() / n as f64;
        let x = |i: usize| plot.x0 + (i as f64 + 0.5) * band;
        for s in 0..self.data.series.len() {
            let mut path = BezPath::new();
            let mut on = false;
            let mut end = None;
            for (i, v) in self.data.series[s].1.iter().enumerate() {
                match v {
                    Some(v) => {
                        let p = Point::new(x(i), y(*v));
                        if on {
                            path.line_to(p)
                        } else {
                            path.move_to(p)
                        }
                        (on, end) = (true, Some(p));
                    }
                    None => on = false,
                }
            }
            self.out.push(DrawCmd::StrokePath { path, color: self.colours[s], width: 2.0 });
            if let Some(p) = end {
                let dot = |r: f64| Rect::new(p.x - r, p.y - r, p.x + r, p.y + r);
                if let Some(surface) = self.surface {
                    self.out.push(DrawCmd::Fill { rect: dot(6.0), shape: Shape::Ellipse, color: surface });
                }
                self.out.push(DrawCmd::Fill { rect: dot(4.0), shape: Shape::Ellipse, color: self.colours[s] });
            }
        }
        if let (Some(text), Some(i)) = (end, last)
            && let Some(v) = self.data.series[0].1[i]
        {
            let at = y(v);
            self.write(Rect::new(x(i) + 9.0, at - line / 2.0, rect.x1 + 4.0, at + line / 2.0), text, TextAlign::Left, self.text);
        }
        for i in 0..n {
            let mark = self.mark(i, Rect::new(plot.x0 + i as f64 * band, rect.y0, plot.x0 + (i + 1) as f64 * band, rect.y1));
            self.marks.push(mark);
        }
        if named {
            self.under(plot, rect);
        }
    }
}

/// The side a bar begins at.
#[derive(Clone, Copy)]
enum Side {
    Bottom,
    Top,
    Left,
    Right,
}

fn is_light(c: Color) -> bool {
    0.3 * f64::from(c.r) + 0.59 * f64::from(c.g) + 0.11 * f64::from(c.b) > 140.0
}

/// The chart in `rect`: what is drawn and where each mark is. `None` without a number to show.
pub(crate) fn draw(columns: Value, rows: Value, shows: &str, own: &str, s: &Style, rect: Rect, opacity: f64) -> Option<(Vec<DrawCmd>, Vec<Mark>)> {
    let data = Data::read(columns, rows);
    if data.series.is_empty() {
        return None;
    }
    // What it lies on is its fill; without one its letters tell, which are light on something dark.
    let surface = s.fill.filter(|f| f.a == 255);
    let dark = surface.map_or(is_light(s.text_color), |f| !is_light(f));
    let own: Vec<Color> = own.split([',', ' ', '\n']).filter_map(|c| c.trim().parse().ok()).collect();
    let usual = if dark { ON_DARK } else { ON_LIGHT };
    let colours = (0..data.series.len()).map(|i| fade(own.get(i).copied().unwrap_or(usual[i]), opacity)).collect();
    let with = |share: f64| fade(s.text_color, opacity * share);
    let mut c = Chart {
        data: &data,
        style: Style {
            font: s.font.clone(),
            font_weight: s.font_weight,
            italic: s.italic,
            underline: s.underline,
            font_size: s.font_size.max(5.0),
            ..Style::default()
        },
        letters: Letters::default(),
        text: with(1.0),
        quiet: with(0.72),
        rule: with(0.16),
        colours,
        surface: surface.map(|f| fade(f, opacity)),
        out: Vec::new(),
        marks: Vec::new(),
    };
    let inside = if s.fill.is_some() || s.stroke.is_some() { rect.inset(-(s.font_size * 0.8).max(8.0)) } else { rect };
    if inside.width() < 24.0 || inside.height() < 16.0 {
        return Some((Vec::new(), Vec::new()));
    }
    let room = c.legend(inside);
    match shows {
        "bars" => c.bars(room),
        "line" | "lines" => c.lines(room),
        _ => c.columns(room),
    }
    Some((c.out, c.marks))
}

/// What the marks of the chart `id` stand for, for somebody who points at one; `rect` is where it lies.
pub fn marks(stack: &Stack, card: CardId, id: WidgetId, rect: Rect) -> Vec<Mark> {
    let Some((_, w)) = stack.find_widget(id) else { return Vec::new() };
    let v = |p: &str| stack.widget_value(card, id, p);
    draw(v("columns"), v("rows"), &v("shows").as_text(), &v("colors").as_text(), &w.style, rect, 1.0).map(|d| d.1).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use hs_doc::{Style, Value};
    use hs_geom::Rect;

    use super::{Data, draw, said, short, step};
    use crate::DrawCmd;

    fn rows(all: &[(&str, &[f64])]) -> Value {
        Value::List(
            all.iter().map(|(l, v)| Value::List(std::iter::once(Value::from(*l)).chain(v.iter().map(|n| Value::Number(*n))).collect())).collect(),
        )
    }

    fn names(all: &[&str]) -> Value {
        Value::List(all.iter().map(|n| Value::from(*n)).collect())
    }

    #[test]
    fn numbers_read_as_people_write_them() {
        assert_eq!(
            [said(1250.0), said(0.1 + 0.2), said(-3.5), said(1_234_567.0), said(12.0), said(-0.001)],
            ["1,250", "0.3", "-3.5", "1,234,567", "12", "0"]
        );
        assert_eq!([short(20_000.0, 60_000.0), short(0.0, 60_000.0), short(2_500_000.0, 5e6), short(500.0, 900.0)], ["20K", "0", "2.5M", "500"]);
        assert_eq!([step(9.0, 4.0), step(0.7, 4.0), step(1000.0, 4.0)], [2.5, 0.2, 250.0]);
    }

    #[test]
    fn what_is_charted_is_the_columns_with_numbers() {
        let rows = Value::List(vec![
            Value::List(vec!["Mon".into(), "$1,200".into(), "wet".into()]),
            Value::List(vec!["Tue".into(), "".into(), "dry".into()]),
        ]);
        let d = Data::read(names(&["Day", "Sold", "Weather"]), rows);
        assert_eq!((d.labels, d.series), (vec!["Mon".to_string(), "Tue".into()], vec![("Sold".to_string(), vec![Some(1200.0), None])]));
        let alone = Data::read(Value::Null, Value::List(vec![3.0.into(), 4.0.into()]));
        assert_eq!(alone.series[0].1, [Some(3.0), Some(4.0)]);
        assert!(draw(Value::Null, Value::Null, "", "", &Style::default(), Rect::new(0.0, 0.0, 300.0, 200.0), 1.0).is_none());
    }

    /// Nothing is drawn outside its box, whatever it shows and however small it is, and every row has a mark.
    #[test]
    fn everything_stays_in_its_box() {
        let long = "A name that is a good deal longer than there is room for";
        let some = rows(&[("Mon", &[4.0, -2.0]), (long, &[70_000.0, 12.0]), ("Wed", &[5.5, 0.0])]);
        let many: Vec<(String, f64)> = (0..60).map(|i| (format!("Day {i}"), f64::from(i * i))).collect();
        let many = Value::List(many.into_iter().map(|(l, n)| Value::List(vec![l.into(), n.into()])).collect());
        for (rows, columns, all) in [(some, names(&["", "In", "Out"]), 3), (many, names(&["", "Sold"]), 60)] {
            for shows in ["columns", "bars", "line"] {
                for (w, h) in [(360.0, 220.0), (900.0, 500.0), (120.0, 70.0), (30.0, 20.0)] {
                    let rect = Rect::new(50.0, 40.0, 50.0 + w, 40.0 + h);
                    let (cmds, marks) = draw(columns.clone(), rows.clone(), shows, "", &Style::default(), rect, 1.0).unwrap();
                    let near = rect.inset(8.0);
                    for c in &cmds {
                        let b = match c {
                            DrawCmd::Fill { rect, .. } | DrawCmd::Text { rect, .. } => *rect,
                            DrawCmd::Line { from, to, .. } => Rect::from_points(*from, *to),
                            DrawCmd::FillPath { path, .. } | DrawCmd::StrokePath { path, .. } => hs_geom::kurbo::Shape::bounding_box(path),
                            _ => continue,
                        };
                        let inside = b.x0 >= near.x0 && b.x1 <= near.x1 && b.y0 >= near.y0 && b.y1 <= near.y1;
                        assert!(inside, "{shows} {w} x {h}: {c:?} is outside");
                    }
                    if shows != "bars" && w > 200.0 {
                        assert_eq!(marks.len(), all, "{shows} {w}");
                    }
                }
            }
        }
    }

    #[test]
    fn two_series_have_a_legend_and_one_has_numbers() {
        let texts = |columns: Value, rows: Value| -> Vec<String> {
            let (cmds, _) = draw(columns, rows, "columns", "", &Style::default(), Rect::new(0.0, 0.0, 400.0, 240.0), 1.0).unwrap();
            cmds.into_iter().filter_map(|c| if let DrawCmd::Text { text, .. } = c { Some(text) } else { None }).collect()
        };
        let one = texts(names(&["Day", "Sold"]), rows(&[("Mon", &[4.0]), ("Tue", &[1250.0])]));
        assert_eq!(one, ["4", "1,250", "Mon", "Tue"], "a number on each, and no scale");
        let two = texts(names(&["Day", "Sold", "Left"]), rows(&[("Mon", &[4.0, 3.0]), ("Tue", &[8.0, 1.0])]));
        assert!(
            two.starts_with(&["Sold".to_string(), "Left".into()]) && two.contains(&"0".to_string()) && !two.contains(&"3".to_string()),
            "{two:?}"
        );
    }
}
