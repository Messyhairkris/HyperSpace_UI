// From the Crew (2026-12-18): Gordon's reference for the svg_shapes contract (crew/contracts/hs_svg_shapes.md),
// which passes his hidden tests; landed after review while the coding campaign was still running.
//! HyperSpace SVG import: an SVG element tree into flat editable shapes.

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub name: String,
    pub d: String,
    pub transform: [f64; 6],
    pub fill: Option<String>,
    pub stroke: Option<String>,
    pub stroke_width: f64,
    pub opacity: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub width: f64,
    pub height: f64,
    pub shapes: Vec<Shape>,
    pub skipped: Vec<String>,
}

const IDENTITY: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn local(name: &str) -> &str {
    match name.find(':') {
        Some(i) => &name[i + 1..],
        None => name,
    }
}

fn attr<'a>(node: &'a Node, key: &str) -> Option<&'a str> {
    for (k, v) in &node.attrs {
        if local(k) == key {
            return Some(v.as_str());
        }
    }
    None
}

fn parse_num(s: &str) -> Option<f64> {
    match s.trim().parse::<f64>() {
        Ok(v) if v.is_finite() => Some(v),
        _ => None,
    }
}

fn num_attr(node: &Node, key: &str) -> f64 {
    attr(node, key).and_then(parse_num).unwrap_or(0.0)
}

fn parse_len(s: &str) -> Option<f64> {
    let t = s.trim();
    let t = match t.strip_suffix("px") {
        Some(rest) => rest.trim(),
        None => t,
    };
    parse_num(t)
}

fn parse_viewbox(s: &str) -> Option<[f64; 4]> {
    let mut vals: Vec<f64> = Vec::new();
    for piece in s.split(|c: char| c == ',' || c.is_whitespace()) {
        if piece.is_empty() {
            continue;
        }
        match piece.parse::<f64>() {
            Ok(v) if v.is_finite() => vals.push(v),
            _ => return None,
        }
    }
    if vals.len() == 4 { Some([vals[0], vals[1], vals[2], vals[3]]) } else { None }
}

fn mul(m1: [f64; 6], m2: [f64; 6]) -> [f64; 6] {
    [
        m1[0] * m2[0] + m1[2] * m2[1],
        m1[1] * m2[0] + m1[3] * m2[1],
        m1[0] * m2[2] + m1[2] * m2[3],
        m1[1] * m2[2] + m1[3] * m2[3],
        m1[0] * m2[4] + m1[2] * m2[5] + m1[4],
        m1[1] * m2[4] + m1[3] * m2[5] + m1[5],
    ]
}

fn translate(x: f64, y: f64) -> [f64; 6] {
    [1.0, 0.0, 0.0, 1.0, x, y]
}

fn scale(sx: f64, sy: f64) -> [f64; 6] {
    [sx, 0.0, 0.0, sy, 0.0, 0.0]
}

fn rotate_deg(a: f64) -> [f64; 6] {
    let r = a.to_radians();
    let c = r.cos();
    let s = r.sin();
    [c, s, -s, c, 0.0, 0.0]
}

fn rotate_about(a: f64, cx: f64, cy: f64) -> [f64; 6] {
    mul(mul(translate(cx, cy), rotate_deg(a)), translate(-cx, -cy))
}

fn parse_transform(text: &str) -> Option<[f64; 6]> {
    if text.trim().is_empty() {
        return Some(IDENTITY);
    }
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut i = 0usize;
    let mut acc = IDENTITY;
    let mut count = 0usize;
    while i < n {
        while i < n && (chars[i].is_whitespace() || chars[i] == ',') {
            i += 1;
        }
        if i >= n {
            break;
        }
        let start = i;
        while i < n && chars[i].is_ascii_alphabetic() {
            i += 1;
        }
        if i == start {
            return None;
        }
        let name: String = chars[start..i].iter().collect();
        while i < n && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= n || chars[i] != '(' {
            return None;
        }
        i += 1;
        let cstart = i;
        while i < n && chars[i] != ')' {
            i += 1;
        }
        if i >= n {
            return None;
        }
        let content: String = chars[cstart..i].iter().collect();
        i += 1;
        let mut args: Vec<f64> = Vec::new();
        for piece in content.split(|c: char| c == ',' || c.is_whitespace()) {
            if piece.is_empty() {
                continue;
            }
            match piece.parse::<f64>() {
                Ok(v) if v.is_finite() => args.push(v),
                _ => return None,
            }
        }
        let m = match name.as_str() {
            "translate" => match args.len() {
                1 => translate(args[0], 0.0),
                2 => translate(args[0], args[1]),
                _ => return None,
            },
            "scale" => match args.len() {
                1 => scale(args[0], args[0]),
                2 => scale(args[0], args[1]),
                _ => return None,
            },
            "rotate" => match args.len() {
                1 => rotate_deg(args[0]),
                3 => rotate_about(args[0], args[1], args[2]),
                _ => return None,
            },
            "matrix" => {
                if args.len() != 6 {
                    return None;
                }
                [args[0], args[1], args[2], args[3], args[4], args[5]]
            }
            "skewX" => {
                if args.len() != 1 {
                    return None;
                }
                [1.0, 0.0, args[0].to_radians().tan(), 1.0, 0.0, 0.0]
            }
            "skewY" => {
                if args.len() != 1 {
                    return None;
                }
                [1.0, args[0].to_radians().tan(), 0.0, 1.0, 0.0, 0.0]
            }
            _ => return None,
        };
        acc = mul(acc, m);
        count += 1;
    }
    if count == 0 { None } else { Some(acc) }
}

enum Colour {
    Valid(Option<String>),
    Invalid,
}

fn parse_hex(h: &str) -> Option<String> {
    if h.is_empty() || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let lower = h.to_ascii_lowercase();
    match lower.len() {
        3 => {
            let mut out = String::from("#");
            for ch in lower.chars() {
                out.push(ch);
                out.push(ch);
            }
            Some(out)
        }
        6 => Some(format!("#{}", lower)),
        _ => None,
    }
}

fn parse_colour(value: &str) -> Colour {
    let v = value.trim();
    let lower = v.to_ascii_lowercase();
    match lower.as_str() {
        "none" | "transparent" => return Colour::Valid(None),
        "currentcolor" => return Colour::Valid(Some("#000000".to_string())),
        "black" => return Colour::Valid(Some("#000000".to_string())),
        "white" => return Colour::Valid(Some("#ffffff".to_string())),
        "red" => return Colour::Valid(Some("#ff0000".to_string())),
        "green" => return Colour::Valid(Some("#008000".to_string())),
        "blue" => return Colour::Valid(Some("#0000ff".to_string())),
        "yellow" => return Colour::Valid(Some("#ffff00".to_string())),
        "gray" | "grey" => return Colour::Valid(Some("#808080".to_string())),
        "orange" => return Colour::Valid(Some("#ffa500".to_string())),
        "purple" => return Colour::Valid(Some("#800080".to_string())),
        _ => {}
    }
    if let Some(rest) = v.strip_prefix('#') {
        return match parse_hex(rest) {
            Some(c) => Colour::Valid(Some(c)),
            None => Colour::Invalid,
        };
    }
    if lower.starts_with("rgb(") && lower.ends_with(')') && v.len() > 5 {
        let inner = &v[4..v.len() - 1];
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() == 3 {
            let mut nums = [0u8; 3];
            let mut ok = true;
            for (idx, part) in parts.iter().enumerate() {
                match part.trim().parse::<u8>() {
                    Ok(n) => nums[idx] = n,
                    Err(_) => ok = false,
                }
            }
            if ok {
                return Colour::Valid(Some(format!("#{:02x}{:02x}{:02x}", nums[0], nums[1], nums[2])));
            }
        }
    }
    Colour::Invalid
}

fn prop_value(node: &Node, prop: &str) -> Option<String> {
    let mut found: Option<String> = None;
    if let Some(s) = attr(node, "style") {
        for part in s.split(';') {
            if let Some(colon) = part.find(':') {
                let name = part[..colon].trim();
                let value = part[colon + 1..].trim();
                if value.is_empty() {
                    continue;
                }
                if name.eq_ignore_ascii_case(prop) {
                    found = Some(value.to_string());
                }
            }
        }
    }
    if found.is_some() {
        return found;
    }
    attr(node, prop).map(|v| v.trim().to_string())
}

#[derive(Clone)]
struct Paint {
    fill: Option<String>,
    stroke: Option<String>,
    stroke_width: f64,
    opacity: f64,
}

struct Ctx {
    shapes: Vec<Shape>,
    skipped: Vec<String>,
    count: usize,
}

impl Ctx {
    fn skip(&mut self, entry: String) {
        if !self.skipped.contains(&entry) {
            self.skipped.push(entry);
        }
    }
}

fn resolve_paint(node: &Node, parent: &Paint, ctx: &mut Ctx) -> Paint {
    let mut paint = parent.clone();
    if let Some(v) = prop_value(node, "fill") {
        match parse_colour(&v) {
            Colour::Valid(c) => paint.fill = c,
            Colour::Invalid => {
                paint.fill = None;
                ctx.skip(format!("paint {}", v));
            }
        }
    }
    if let Some(v) = prop_value(node, "stroke") {
        match parse_colour(&v) {
            Colour::Valid(c) => paint.stroke = c,
            Colour::Invalid => {
                paint.stroke = None;
                ctx.skip(format!("paint {}", v));
            }
        }
    }
    if let Some(v) = prop_value(node, "stroke-width")
        && let Some(n) = parse_num(&v) {
            paint.stroke_width = n;
        }
    if let Some(v) = prop_value(node, "opacity")
        && let Some(n) = parse_num(&v) {
            paint.opacity = parent.opacity * n;
        }
    paint
}

fn own_transform(node: &Node, ctx: &mut Ctx) -> [f64; 6] {
    match attr(node, "transform") {
        Some(raw) => match parse_transform(raw) {
            Some(m) => m,
            None => {
                ctx.skip(format!("transform {}", raw.trim()));
                IDENTITY
            }
        },
        None => IDENTITY,
    }
}

fn is_hidden(node: &Node) -> bool {
    let display_none = match attr(node, "display") {
        Some(v) => v.trim() == "none",
        None => false,
    };
    let visibility_hidden = match attr(node, "visibility") {
        Some(v) => v.trim() == "hidden",
        None => false,
    };
    display_none || visibility_hidden
}

fn is_silent(name: &str) -> bool {
    matches!(
        name,
        "defs"
            | "clipPath"
            | "mask"
            | "symbol"
            | "pattern"
            | "marker"
            | "linearGradient"
            | "radialGradient"
            | "filter"
            | "style"
            | "script"
            | "metadata"
            | "title"
            | "desc"
    )
}

fn rect_d(node: &Node) -> Option<String> {
    let x = num_attr(node, "x");
    let y = num_attr(node, "y");
    let w = num_attr(node, "width");
    let h = num_attr(node, "height");
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let rx_attr = attr(node, "rx").and_then(parse_num);
    let ry_attr = attr(node, "ry").and_then(parse_num);
    let (rx, ry) = match (rx_attr, ry_attr) {
        (None, None) => (0.0, 0.0),
        (Some(r), None) => (r, r),
        (None, Some(r)) => (r, r),
        (Some(rx), Some(ry)) => (rx, ry),
    };
    if rx > 0.0 && ry > 0.0 {
        let rx = rx.min(w / 2.0);
        let ry = ry.min(h / 2.0);
        Some(format!(
            "M{} {} H{} A{} {} 0 0 1 {} {} V{} A{} {} 0 0 1 {} {} H{} A{} {} 0 0 1 {} {} V{} A{} {} 0 0 1 {} {} Z",
            x + rx,
            y,
            x + w - rx,
            rx,
            ry,
            x + w,
            y + ry,
            y + h - ry,
            rx,
            ry,
            x + w - rx,
            y + h,
            x + rx,
            rx,
            ry,
            x,
            y + h - ry,
            y + ry,
            rx,
            ry,
            x + rx,
            y
        ))
    } else {
        Some(format!("M{} {} H{} V{} H{} Z", x, y, x + w, y + h, x))
    }
}

fn ellipse_d(node: &Node) -> Option<String> {
    let cx = num_attr(node, "cx");
    let cy = num_attr(node, "cy");
    let rx = num_attr(node, "rx");
    let ry = num_attr(node, "ry");
    if rx <= 0.0 || ry <= 0.0 {
        return None;
    }
    Some(format!("M{} {} A{} {} 0 1 0 {} {} A{} {} 0 1 0 {} {} Z", cx - rx, cy, rx, ry, cx + rx, cy, rx, ry, cx - rx, cy))
}

fn circle_d(node: &Node) -> Option<String> {
    let cx = num_attr(node, "cx");
    let cy = num_attr(node, "cy");
    let r = num_attr(node, "r");
    if r <= 0.0 {
        return None;
    }
    Some(format!("M{} {} A{} {} 0 1 0 {} {} A{} {} 0 1 0 {} {} Z", cx - r, cy, r, r, cx + r, cy, r, r, cx - r, cy))
}

fn line_d(node: &Node) -> String {
    let x1 = num_attr(node, "x1");
    let y1 = num_attr(node, "y1");
    let x2 = num_attr(node, "x2");
    let y2 = num_attr(node, "y2");
    format!("M{} {} L{} {}", x1, y1, x2, y2)
}

fn points_d(node: &Node, close: bool) -> String {
    let mut nums: Vec<f64> = Vec::new();
    if let Some(s) = attr(node, "points") {
        for piece in s.split(|c: char| c == ',' || c.is_whitespace()) {
            if piece.is_empty() {
                continue;
            }
            let v = match piece.parse::<f64>() {
                Ok(v) if v.is_finite() => v,
                _ => 0.0,
            };
            nums.push(v);
        }
    }
    let mut pts: Vec<(f64, f64)> = Vec::new();
    let mut i = 0usize;
    while i < nums.len() {
        let x = nums[i];
        let y = if i + 1 < nums.len() { nums[i + 1] } else { 0.0 };
        pts.push((x, y));
        i += 2;
    }
    if pts.is_empty() {
        return String::new();
    }
    let mut out = format!("M{} {}", pts[0].0, pts[0].1);
    for p in pts.iter().skip(1) {
        out.push_str(&format!(" L{} {}", p.0, p.1));
    }
    if close {
        out.push_str(" Z");
    }
    out
}

fn visit(node: &Node, parent_t: [f64; 6], parent_paint: &Paint, ctx: &mut Ctx) {
    if is_hidden(node) {
        return;
    }
    let name = local(&node.name);
    if is_silent(name) {
        return;
    }
    if name == "g" || name == "svg" {
        let own = own_transform(node, ctx);
        let t = mul(parent_t, own);
        let paint = resolve_paint(node, parent_paint, ctx);
        for child in &node.children {
            visit(child, t, &paint, ctx);
        }
        return;
    }
    let d_opt: Option<String> = match name {
        "path" => Some(match attr(node, "d") {
            Some(v) => v.trim().to_string(),
            None => String::new(),
        }),
        "rect" => rect_d(node),
        "circle" => circle_d(node),
        "ellipse" => ellipse_d(node),
        "line" => Some(line_d(node)),
        "polyline" => Some(points_d(node, false)),
        "polygon" => Some(points_d(node, true)),
        _ => {
            ctx.skip(format!("element {}", name));
            return;
        }
    };
    let d = match d_opt {
        Some(d) => d,
        None => return,
    };
    let own = own_transform(node, ctx);
    let t = mul(parent_t, own);
    let paint = resolve_paint(node, parent_paint, ctx);
    ctx.count += 1;
    let n = ctx.count;
    let shape_name = match attr(node, "id") {
        Some(id) => id.to_string(),
        None => format!("{} {}", name, n),
    };
    ctx.shapes.push(Shape {
        name: shape_name,
        d,
        transform: t,
        fill: paint.fill,
        stroke: paint.stroke,
        stroke_width: paint.stroke_width,
        opacity: paint.opacity,
    });
}

pub fn import(root: &Node) -> Imported {
    if local(&root.name) != "svg" {
        return Imported { width: 0.0, height: 0.0, shapes: Vec::new(), skipped: vec!["not an SVG file".to_string()] };
    }
    let w_attr = attr(root, "width").and_then(parse_len);
    let h_attr = attr(root, "height").and_then(parse_len);
    let vb = attr(root, "viewBox").and_then(parse_viewbox);
    let vb_w = vb.map(|v| v[2]);
    let vb_h = vb.map(|v| v[3]);
    let width = w_attr.or(vb_w).unwrap_or(0.0);
    let height = h_attr.or(vb_h).unwrap_or(0.0);
    let base = match vb {
        Some(v) => {
            let t = translate(-v[0], -v[1]);
            if w_attr.is_some() && h_attr.is_some() && v[2] > 0.0 && v[3] > 0.0 { mul(scale(width / v[2], height / v[3]), t) } else { t }
        }
        None => IDENTITY,
    };
    let mut ctx = Ctx { shapes: Vec::new(), skipped: Vec::new(), count: 0 };
    let start = Paint { fill: Some("#000000".to_string()), stroke: None, stroke_width: 1.0, opacity: 1.0 };
    visit(root, base, &start, &mut ctx);
    Imported { width, height, shapes: ctx.shapes, skipped: ctx.skipped }
}
