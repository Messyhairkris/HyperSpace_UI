//! SVG import (the style guide's step 12: "SVG import as editable vector nodes where supported;
//! report unsupported filters/effects"). The Crew's `hs_format::svg_xml` reads the file's text
//! and `hs_format::svg_shapes` turns its elements into flat shapes; each becomes a path object,
//! all of them in one group, and what was left out is reported.

use std::collections::BTreeMap;

use hs_doc::{Color, Gradient, Owner, Paint, Rect, Stop, Value, Widget, WidgetId, WidgetKind};
use hs_format::svg_shapes::{self, Node};
use hs_format::svg_xml::{self, Element};
use hs_geom::{Affine, BezPath};
use serde_json::{Value as Json, json};

use super::CommandSpec;
use super::params::{opt_f64, opt_str, req_str};
use crate::{EngineError, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![spec!(
        "svg.import",
        "Import SVG",
        "{text: the SVG file's text, name?, x?, y?, layer?: \"card\"|\"background\"} (its paths, rectangles, circles, ellipses, lines, polylines and polygons become path objects with their fills, strokes and opacity, in one group, placed at x, y; returns {id, shapes, skipped: [what was left out, such as `element text` or `transform ...`]})",
        true,
        import
    )]
}

/// A number or a percentage (`50%` is 0.5).
fn fraction(v: Option<&str>, default: f64) -> f64 {
    let Some(v) = v.map(str::trim) else { return default };
    let n = match v.strip_suffix('%') {
        Some(p) => p.trim().parse::<f64>().map(|x| x / 100.0),
        None => v.parse::<f64>(),
    };
    n.ok().filter(|x| x.is_finite()).unwrap_or(default)
}

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// A property set as an attribute or inside `style`.
fn property(e: &Element, name: &str) -> Option<String> {
    let in_style = e.attr("style").and_then(|s| {
        s.split(';').find_map(|decl| {
            let (k, v) = decl.split_once(':')?;
            (k.trim() == name).then(|| v.trim().to_string())
        })
    });
    in_style.or_else(|| e.attr(name).map(|v| v.trim().to_string()))
}

/// The file's gradients by id, as HyperSpace's linear gradients (a radial one is drawn as a
/// linear one from top to bottom, and reported).
fn gradients(root: &Element, out: &mut BTreeMap<String, (Gradient, bool)>) {
    let kind = local(&root.name);
    if (kind == "linearGradient" || kind == "radialGradient")
        && let Some(id) = root.attr("id")
    {
        let angle = if kind == "linearGradient" {
            let (x1, y1) = (fraction(root.attr("x1"), 0.0), fraction(root.attr("y1"), 0.0));
            let (x2, y2) = (fraction(root.attr("x2"), 1.0), fraction(root.attr("y2"), 0.0));
            (y2 - y1).atan2(x2 - x1).to_degrees()
        } else {
            90.0
        };
        let stops: Vec<Stop> = root
            .children
            .iter()
            .filter(|c| local(&c.name) == "stop")
            .filter_map(|c| {
                let mut color = property(c, "stop-color")?.parse::<Color>().ok()?;
                let alpha = fraction(property(c, "stop-opacity").as_deref(), 1.0).clamp(0.0, 1.0);
                color.a = (f64::from(color.a) * alpha).round() as u8;
                Some(Stop { at: fraction(c.attr("offset"), 0.0).clamp(0.0, 1.0), color })
            })
            .collect();
        if !stops.is_empty() {
            out.insert(id.to_string(), (Gradient { angle, stops }, kind == "radialGradient"));
        }
    }
    for c in &root.children {
        gradients(c, out);
    }
}

/// Puts a stand-in colour, one per gradient, wherever a fill or stroke names a known gradient,
/// so the shapes that use it can be found after import.
fn tag(e: &mut Element, ids: &BTreeMap<String, String>) {
    for (k, v) in &mut e.attrs {
        let key = local(k);
        if key == "fill" || key == "stroke" || key == "style" {
            for (id, stand_in) in ids {
                *v = v.replace(&format!("url(#{id})"), stand_in).replace(&format!("url('#{id}')"), stand_in);
            }
        }
    }
    for c in &mut e.children {
        tag(c, ids);
    }
}

fn node(e: &Element) -> Node {
    Node { name: e.name.clone(), attrs: e.attrs.clone(), children: e.children.iter().map(node).collect() }
}

fn colour(c: Option<&String>) -> Option<Color> {
    c.and_then(|s| s.parse::<Color>().ok())
}

fn import(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "svg.import";
    let text = req_str(ID, p, "text")?;
    let mut root =
        svg_xml::parse(text).map_err(|e| EngineError::BadParams { cmd: ID, msg: format!("not readable SVG at byte {}: {}", e.at, e.message) })?;
    // Gradients: each gets a stand-in colour the file does not use, found again after import.
    let mut found = BTreeMap::new();
    gradients(&root, &mut found);
    let lower = text.to_ascii_lowercase();
    let mut next = 0x13_579b_u32;
    let mut stand_ins: BTreeMap<String, String> = BTreeMap::new();
    for id in found.keys() {
        while lower.contains(&format!("#{next:06x}")) {
            next += 1;
        }
        stand_ins.insert(id.clone(), format!("#{next:06x}"));
        next += 1;
    }
    tag(&mut root, &stand_ins);
    let mut imported = svg_shapes::import(&node(&root));
    for (id, (_, radial)) in &found {
        if *radial {
            imported.skipped.push(format!("radial gradient {id} drawn as a linear one"));
        }
    }
    let gradient_of = |c: Option<&String>| {
        c.and_then(|c| stand_ins.iter().find(|(_, s)| s.eq_ignore_ascii_case(c))).and_then(|(id, _)| found.get(id)).map(|(g, _)| g.clone())
    };
    if imported.shapes.is_empty() {
        let why = if imported.skipped.is_empty() { "nothing in it".to_string() } else { imported.skipped.join(", ") };
        return Err(EngineError::Refused(format!("no shapes HyperSpace can draw: {why}")));
    }
    let card = s.stack().card(s.current).ok_or_else(|| EngineError::NotFound(s.current.to_string()))?;
    let owner = match opt_str(ID, p, "layer")? {
        None | Some("card") => Owner::Card(card.id),
        Some("background") => Owner::Background(card.background),
        Some(other) => return Err(EngineError::BadParams { cmd: ID, msg: format!("`layer` must be card or background, not `{other}`") }),
    };
    let (x, y) = (opt_f64(ID, p, "x")?.unwrap_or(40.0), opt_f64(ID, p, "y")?.unwrap_or(40.0));
    let st = s.stack_mut();
    let mut parts: Vec<Widget> = Vec::new();
    for (i, shape) in imported.shapes.iter().enumerate() {
        let Ok(mut path) = BezPath::from_svg(&shape.d) else { continue };
        let [a, b, c, d, e, f] = shape.transform;
        let m = Affine::new([a, b, c, d, e, f]);
        path.apply_affine(m);
        let Some(bounds) = hs_doc::shape::bounds(&path) else { continue };
        let id = WidgetId(st.alloc_id());
        let name = if shape.name.is_empty() { format!("Shape {}", i + 1) } else { shape.name.clone() };
        let mut w = Widget::new(id, WidgetKind::Path, name, bounds);
        w.props.insert("d".into(), Value::from(hs_doc::shape::svg(&path)));
        w.style.fill = colour(shape.fill.as_ref());
        w.style.stroke = colour(shape.stroke.as_ref());
        if let Some(g) = gradient_of(shape.fill.as_ref()) {
            w.style.set_fill_layers(vec![Paint::Linear(g)]);
        }
        // Strokes have no gradients here: the gradient's first colour.
        if let Some(g) = gradient_of(shape.stroke.as_ref()) {
            w.style.stroke = g.stops.first().map(|s| s.color);
        }
        // A stroke scales with the shape: by the square root of the area the transform gives.
        w.style.stroke_width = shape.stroke_width * m.determinant().abs().sqrt();
        w.style.opacity = shape.opacity.clamp(0.0, 1.0);
        parts.push(w);
    }
    let Some(first) = parts.first().map(|w| w.frame) else {
        return Err(EngineError::Refused("no shapes HyperSpace can draw".into()));
    };
    let bounds = parts.iter().fold(first, |r, w| r.union(w.frame));
    for w in &mut parts {
        w.frame = w.frame - bounds.origin().to_vec2();
    }
    let gid = WidgetId(st.alloc_id());
    let name = opt_str(ID, p, "name")?.unwrap_or("Imported SVG").to_string();
    let mut group = Widget::new(gid, WidgetKind::Group, name, Rect::new(x, y, x + bounds.width(), y + bounds.height()));
    let count = parts.len();
    group.children = parts;
    st.widgets_mut(owner).ok_or_else(|| EngineError::NotFound("layer".into()))?.push(group);
    s.selection = vec![gid];
    Ok(json!({"id": gid.0, "shapes": count, "skipped": imported.skipped}))
}

#[cfg(test)]
mod tests {
    use hs_doc::{WidgetId, WidgetKind};
    use serde_json::json;

    use crate::Session;

    #[test]
    fn an_svg_becomes_a_group_of_paths_and_says_what_it_left_out() {
        let mut s = Session::untitled();
        let svg = r##"<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50" viewBox="0 0 200 100">
  <rect x="0" y="0" width="200" height="100" fill="#4d91d1"/>
  <g transform="translate(100 50)"><circle r="20" fill="#ffffff" stroke="#000000" stroke-width="4"/></g>
  <text x="10" y="10">Hi</text>
  <filter id="f"/>
</svg>"##;
        let r = s.execute("svg.import", &json!({"text": svg, "x": 10, "y": 20})).unwrap();
        assert_eq!(r["shapes"], json!(2));
        assert_eq!(r["skipped"], json!(["element text"]));
        let g = s.stack().find_widget(WidgetId(r["id"].as_u64().unwrap())).unwrap().1.clone();
        assert_eq!((g.kind, g.frame.x0, g.frame.y0, g.frame.width(), g.frame.height()), (WidgetKind::Group, 10.0, 20.0, 100.0, 50.0));
        assert!(g.children.iter().all(|c| c.kind == WidgetKind::Path));
        // The circle: radius 20 in a viewBox scaled by a half, centred at (50, 25).
        let circle = &g.children[1];
        assert!((circle.frame.center().x - 50.0).abs() < 1e-6 && (circle.frame.width() - 20.0).abs() < 1e-6, "{:?}", circle.frame);
        assert_eq!(circle.style.stroke_width, 2.0);
        assert!(s.execute("svg.import", &json!({"text": "<svg><text>only</text></svg>"})).is_err());
        // A linear gradient becomes the shape's gradient fill, top to bottom here.
        let svg = r##"<svg width="10" height="10"><defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="#ff0000"/><stop offset="100%" style="stop-color:#0000ff"/></linearGradient></defs>
          <rect width="10" height="10" fill="url(#g)"/></svg>"##;
        let r = s.execute("svg.import", &json!({"text": svg})).unwrap();
        assert_eq!(r["skipped"], json!([]));
        let g = s.stack().find_widget(WidgetId(r["id"].as_u64().unwrap())).unwrap().1.children[0].style.clone();
        match g.fill_layers().as_slice() {
            [hs_doc::Paint::Linear(grad)] => {
                assert!((grad.angle - 90.0).abs() < 1e-9);
                assert_eq!(grad.stops.len(), 2);
                assert_eq!(grad.stops[1].at, 1.0);
            }
            other => panic!("not a gradient: {other:?}"),
        }
        assert!(s.execute("svg.import", &json!({"text": "<svg><rect"})).is_err());
        assert_eq!(s.stack().problems(), vec![]);
    }
}
