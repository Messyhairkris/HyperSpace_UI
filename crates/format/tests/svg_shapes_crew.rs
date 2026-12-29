//! The Crew's hidden tests for `hs_format::svg_shapes` (Gordon, as the PA), kept with the module.
#![allow(clippy::float_cmp, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use hs_format::svg_shapes::{Imported, Node, Shape, import};

const I: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn node(name: &str, attrs: &[(&str, &str)], children: Vec<Node>) -> Node {
    Node { name: name.to_string(), attrs: attrs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), children }
}

fn leaf(name: &str, attrs: &[(&str, &str)]) -> Node {
    node(name, attrs, Vec::new())
}

fn svg(attrs: &[(&str, &str)], children: Vec<Node>) -> Node {
    node("svg", attrs, children)
}

fn shape(name: &str, d: &str, t: [f64; 6], fill: Option<&str>, stroke: Option<&str>, sw: f64, op: f64) -> Shape {
    Shape {
        name: name.to_string(),
        d: d.to_string(),
        transform: t,
        fill: fill.map(|s| s.to_string()),
        stroke: stroke.map(|s| s.to_string()),
        stroke_width: sw,
        opacity: op,
    }
}

#[test]
fn a1_local_names_for_elements_and_attributes() {
    let root = node(
        "svg:svg",
        &[("svg:viewBox", "0 0 10 10"), ("svg:width", "20"), ("svg:height", "20")],
        vec![leaf("svg:rect", &[("svg:x", "1"), ("svg:y", "1"), ("svg:width", "2"), ("svg:height", "2"), ("svg:fill", "#abc")])],
    );
    let out = import(&root);
    assert_eq!(out.width, 20.0);
    assert_eq!(out.height, 20.0);
    assert_eq!(out.shapes.len(), 1);
    assert_eq!(out.shapes[0].d, "M1 1 H3 V3 H1 Z");
    assert_eq!(out.shapes[0].fill, Some("#aabbcc".to_string()));
    assert_eq!(out.shapes[0].transform, [2.0, 0.0, 0.0, 2.0, 0.0, 0.0]);
    assert!(out.skipped.is_empty());
    // the first attribute whose local name matches wins
    let dup = svg(&[], vec![leaf("rect", &[("x", "1"), ("x", "5"), ("y", "0"), ("width", "2"), ("height", "2")])]);
    let out = import(&dup);
    assert_eq!(out.shapes[0].d, "M1 0 H3 V2 H1 Z");
    // local name is the part after the first colon
    let odd = svg(&[], vec![leaf("a:b:rect", &[])]);
    let out = import(&odd);
    assert_eq!(out.skipped, vec!["element b:rect".to_string()]);
}

#[test]
fn a2_non_svg_root_returns_zero_and_not_an_svg_file() {
    let root = node("g", &[("width", "10")], vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "1"), ("height", "1")])]);
    let out = import(&root);
    assert_eq!(out, Imported { width: 0.0, height: 0.0, shapes: vec![], skipped: vec!["not an SVG file".to_string()] });
    // names are case-sensitive
    let out = import(&leaf("SVG", &[("width", "5")]));
    assert_eq!(out.skipped, vec!["not an SVG file".to_string()]);
    assert!(out.shapes.is_empty());
}

#[test]
fn a3_size_attributes_px_and_fallbacks() {
    let out = import(&svg(&[("width", " 200px "), ("height", "50"), ("viewBox", "0 0 100 50")], vec![]));
    assert_eq!(out.width, 200.0);
    assert_eq!(out.height, 50.0);
    // width only: height comes from the viewBox, but not both are given -> no scale
    let out = import(&svg(&[("width", "200"), ("viewBox", "0 0 100 50")], vec![leaf("line", &[("x1", "0"), ("y1", "0"), ("x2", "1"), ("y2", "1")])]));
    assert_eq!(out.width, 200.0);
    assert_eq!(out.height, 50.0);
    assert_eq!(out.shapes[0].transform, I);
    // unreadable values fall back to the viewBox
    let out = import(&svg(&[("width", "100%"), ("height", "NaN"), ("viewBox", "0 0 30 40")], vec![]));
    assert_eq!(out.width, 30.0);
    assert_eq!(out.height, 40.0);
    // neither attribute nor viewBox -> 0.0
    let out = import(&svg(&[], vec![]));
    assert_eq!(out.width, 0.0);
    assert_eq!(out.height, 0.0);
    // huge or non-finite values do not count
    let out = import(&svg(&[("width", "1e400"), ("height", "inf")], vec![]));
    assert_eq!(out.width, 0.0);
    assert_eq!(out.height, 0.0);
}

#[test]
fn a4_viewbox_scaling_translation_and_parsing() {
    let out = import(&svg(
        &[("width", "200"), ("height", "100"), ("viewBox", "10,20 100,50")],
        vec![leaf("line", &[("x1", "0"), ("y1", "0"), ("x2", "1"), ("y2", "2")])],
    ));
    assert_eq!(out.shapes[0].transform, [2.0, 0.0, 0.0, 2.0, -20.0, -40.0]);
    // viewBox only -> translate only, size from the viewBox
    let out = import(&svg(&[("viewBox", "-10 -20 100 50")], vec![leaf("line", &[])]));
    assert_eq!(out.width, 100.0);
    assert_eq!(out.height, 50.0);
    assert_eq!(out.shapes[0].transform, [1.0, 0.0, 0.0, 1.0, 10.0, 20.0]);
    // w or h not > 0 -> translate only even when width and height are given
    let out = import(&svg(&[("width", "50"), ("height", "50"), ("viewBox", "5 6 0 10")], vec![leaf("line", &[])]));
    assert_eq!(out.shapes[0].transform, [1.0, 0.0, 0.0, 1.0, -5.0, -6.0]);
    // invalid viewBox: too few, extra, or non-finite pieces -> no viewBox
    let out = import(&svg(&[("viewBox", "0 0 100")], vec![leaf("line", &[])]));
    assert_eq!(out.width, 0.0);
    assert_eq!(out.shapes[0].transform, I);
    let out = import(&svg(&[("viewBox", "0 0 10 10 10")], vec![]));
    assert_eq!(out.width, 0.0);
    let out = import(&svg(&[("viewBox", "0 0 10 inf")], vec![]));
    assert_eq!(out.width, 0.0);
}

#[test]
fn a5_composition_parent_times_own_and_list_order() {
    // parent * own: g translate(10, 0), child scale(2) -> T * S
    let out = import(&svg(&[], vec![node("g", &[("transform", "translate(10 0)")], vec![leaf("line", &[("transform", "scale(2)")])])]));
    assert_eq!(out.shapes[0].transform, [2.0, 0.0, 0.0, 2.0, 10.0, 0.0]);
    // list order left to right: translate(10) scale(2) -> T * S
    let out = import(&svg(&[], vec![leaf("line", &[("transform", "translate(10) scale(2)")])]));
    assert_eq!(out.shapes[0].transform, [2.0, 0.0, 0.0, 2.0, 10.0, 0.0]);
    // matrix * translate
    let out = import(&svg(&[], vec![leaf("line", &[("transform", "matrix(1 2 3 4 5 6) translate(10 0)")])]));
    assert_eq!(out.shapes[0].transform, [1.0, 2.0, 3.0, 4.0, 15.0, 26.0]);
    // root viewBox base * root's own transform
    let out = import(&svg(&[("width", "20"), ("height", "20"), ("viewBox", "0 0 10 10"), ("transform", "translate(1 2)")], vec![leaf("line", &[])]));
    assert_eq!(out.shapes[0].transform, [2.0, 0.0, 0.0, 2.0, 2.0, 4.0]);
}

#[test]
fn a6_transform_functions_translate_scale_matrix() {
    let out = import(&svg(
        &[],
        vec![
            leaf("line", &[("id", "t1"), ("transform", "translate(3)")]),
            leaf("line", &[("id", "t2"), ("transform", "translate(3, 4)")]),
            leaf("line", &[("id", "s1"), ("transform", "scale(3)")]),
            leaf("line", &[("id", "s2"), ("transform", "scale(2, 5)")]),
            leaf("line", &[("id", "m"), ("transform", "matrix(1 2 3 4 5 6)")]),
        ],
    ));
    assert_eq!(out.shapes[0].transform, [1.0, 0.0, 0.0, 1.0, 3.0, 0.0]);
    assert_eq!(out.shapes[1].transform, [1.0, 0.0, 0.0, 1.0, 3.0, 4.0]);
    assert_eq!(out.shapes[2].transform, [3.0, 0.0, 0.0, 3.0, 0.0, 0.0]);
    assert_eq!(out.shapes[3].transform, [2.0, 0.0, 0.0, 5.0, 0.0, 0.0]);
    assert_eq!(out.shapes[4].transform, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
}

#[test]
fn a6_transform_functions_rotate_and_skew() {
    let out = import(&svg(
        &[],
        vec![
            leaf("line", &[("id", "r0"), ("transform", "rotate(0)")]),
            leaf("line", &[("id", "r90"), ("transform", "rotate(90)")]),
            leaf("line", &[("id", "rc"), ("transform", "rotate(90 10 20)")]),
        ],
    ));
    assert_eq!(out.shapes[0].transform, I);
    let c = 90f64.to_radians().cos();
    assert_eq!(out.shapes[1].transform, [c, 1.0, -1.0, c, 0.0, 0.0]);
    assert_eq!(out.shapes[2].transform, [c, 1.0, -1.0, c, 30.0, 9.999999999999998]);
    let out =
        import(&svg(&[], vec![leaf("line", &[("id", "sx"), ("transform", "skewX(45)")]), leaf("line", &[("id", "sy"), ("transform", "skewY(45)")])]));
    let t = 45f64.to_radians().tan();
    assert_eq!(out.shapes[0].transform, [1.0, 0.0, t, 1.0, 0.0, 0.0]);
    assert_eq!(out.shapes[1].transform, [1.0, t, 0.0, 1.0, 0.0, 0.0]);
    let out = import(&svg(&[], vec![leaf("line", &[("transform", "skewX(0) skewY(0)")])]));
    assert_eq!(out.shapes[0].transform, I);
}

#[test]
fn a7_unreadable_transform_is_identity_and_skips_trimmed_text() {
    let out = import(&svg(
        &[],
        vec![
            leaf("rect", &[("x", "0"), ("y", "0"), ("width", "2"), ("height", "2"), ("transform", "  translate(10 ")]),
            leaf("rect", &[("x", "0"), ("y", "0"), ("width", "2"), ("height", "2"), ("transform", "bogus(1)")]),
            leaf("rect", &[("x", "0"), ("y", "0"), ("width", "2"), ("height", "2"), ("transform", "rotate(1 2 3 4)")]),
            leaf("rect", &[("x", "0"), ("y", "0"), ("width", "2"), ("height", "2"), ("transform", "translate(1, nan)")]),
            leaf("rect", &[("x", "0"), ("y", "0"), ("width", "2"), ("height", "2"), ("transform", "translate(5 6)")]),
        ],
    ));
    assert_eq!(out.shapes.len(), 5);
    assert_eq!(out.shapes[0].transform, I);
    assert_eq!(out.shapes[1].transform, I);
    assert_eq!(out.shapes[2].transform, I);
    assert_eq!(out.shapes[3].transform, I);
    assert_eq!(out.shapes[4].transform, [1.0, 0.0, 0.0, 1.0, 5.0, 6.0]);
    assert_eq!(
        out.skipped,
        vec![
            "transform translate(10".to_string(),
            "transform bogus(1)".to_string(),
            "transform rotate(1 2 3 4)".to_string(),
            "transform translate(1, nan)".to_string(),
        ]
    );
}

#[test]
fn a7_transform_parsing_lenient_forms_and_g_errors() {
    let out = import(&svg(
        &[],
        vec![
            leaf("line", &[("transform", "   ")]),
            leaf("line", &[("transform", "translate(1,2), scale(3)")]),
            leaf("line", &[("transform", "translate(1 2)scale(3)")]),
            leaf("line", &[("transform", "matrix(1,0,0,1,2,3)")]),
        ],
    ));
    assert!(out.skipped.is_empty());
    assert_eq!(out.shapes[0].transform, I);
    assert_eq!(out.shapes[1].transform, [3.0, 0.0, 0.0, 3.0, 1.0, 2.0]);
    assert_eq!(out.shapes[2].transform, [3.0, 0.0, 0.0, 3.0, 1.0, 2.0]);
    assert_eq!(out.shapes[3].transform, [1.0, 0.0, 0.0, 1.0, 2.0, 3.0]);
    // an unreadable transform on a g: children still inherit its paint
    let out = import(&svg(&[], vec![node("g", &[("transform", "oops"), ("fill", "red")], vec![leaf("line", &[("transform", "translate(1 1)")])])]));
    assert_eq!(out.shapes[0].transform, [1.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
    assert_eq!(out.shapes[0].fill, Some("#ff0000".to_string()));
    assert_eq!(out.skipped, vec!["transform oops".to_string()]);
}

#[test]
fn a8_depth_first_order_numbering_and_skipped_dedup() {
    let root = svg(
        &[],
        vec![
            leaf("text", &[]),
            node("g", &[], vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "1"), ("height", "1")]), leaf("text", &[])]),
            leaf("use", &[]),
            leaf("circle", &[("cx", "0"), ("cy", "0"), ("r", "1")]),
        ],
    );
    let out = import(&root);
    assert_eq!(out.shapes.len(), 2);
    assert_eq!(out.shapes[0].name, "rect 1");
    assert_eq!(out.shapes[1].name, "circle 2");
    assert_eq!(out.skipped, vec!["element text".to_string(), "element use".to_string()]);
    // root's own errors come before its children's; transform before paint on one element
    let root = svg(&[("fill", "url(#r)")], vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "1"), ("height", "1"), ("transform", "nope")])]);
    let out = import(&root);
    assert_eq!(out.skipped, vec!["paint url(#r)".to_string(), "transform nope".to_string()]);
    let out = import(&svg(&[], vec![leaf("line", &[("transform", "nope"), ("stroke", "url(#s)")])]));
    assert_eq!(out.skipped, vec!["transform nope".to_string(), "paint url(#s)".to_string()]);
}

#[test]
fn a9_hidden_silent_set_and_unknown_elements() {
    let root = svg(
        &[],
        vec![
            node("g", &[("display", " none ")], vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "1"), ("height", "1")]), leaf("text", &[])]),
            leaf("rect", &[("x", "0"), ("y", "0"), ("width", "1"), ("height", "1"), ("visibility", "hidden")]),
            node("defs", &[], vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "1"), ("height", "1"), ("fill", "url(#x)")])]),
            node("clipPath", &[], vec![leaf("path", &[("d", "M0 0")])]),
            leaf("title", &[]),
            leaf("rect", &[("x", "1"), ("y", "1"), ("width", "1"), ("height", "1")]),
            leaf("image", &[]),
            leaf("foreignObject", &[]),
            leaf("blink", &[]),
        ],
    );
    let out = import(&root);
    assert_eq!(out.shapes.len(), 1);
    assert_eq!(out.shapes[0].d, "M1 1 H2 V2 H1 Z");
    assert_eq!(out.skipped, vec!["element image".to_string(), "element foreignObject".to_string(), "element blink".to_string(),]);
    // style display is not read
    let out = import(&svg(&[], vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "2"), ("height", "2"), ("style", "display:none")])]));
    assert_eq!(out.shapes.len(), 1);
    // hidden wins over unknown: nothing is added
    let out = import(&svg(&[], vec![leaf("text", &[("display", "none")])]));
    assert!(out.skipped.is_empty());
    // unknown element children are not read
    let out = import(&svg(&[], vec![node("use", &[], vec![leaf("text", &[]), leaf("path", &[("d", "M0 0")])])]));
    assert_eq!(out.skipped, vec!["element use".to_string()]);
    assert!(out.shapes.is_empty());
}

#[test]
fn a10_path_keeps_trimmed_d() {
    let out = import(&svg(&[], vec![leaf("path", &[("d", "  M 0 0 L 10 10 Z  ")]), leaf("path", &[]), leaf("path", &[("d", "M0 0")])]));
    assert_eq!(out.shapes.len(), 3);
    assert_eq!(out.shapes[0].d, "M 0 0 L 10 10 Z");
    assert_eq!(out.shapes[1].d, "");
    assert_eq!(out.shapes[2].name, "path 3");
    assert!(out.skipped.is_empty());
}

#[test]
fn a11_rect_plain_rounded_and_corner_resolution() {
    let out = import(&svg(&[], vec![leaf("rect", &[("x", "1"), ("y", "2"), ("width", "3"), ("height", "4")])]));
    assert_eq!(out.shapes[0].d, "M1 2 H4 V6 H1 Z");
    // rx only -> ry = rx
    let out = import(&svg(&[], vec![leaf("rect", &[("x", "10"), ("y", "20"), ("width", "100"), ("height", "40"), ("rx", "8")])]));
    assert_eq!(out.shapes[0].d, "M18 20 H102 A8 8 0 0 1 110 28 V52 A8 8 0 0 1 102 60 H18 A8 8 0 0 1 10 52 V28 A8 8 0 0 1 18 20 Z");
    // ry only -> rx = ry
    let out = import(&svg(&[], vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "10"), ("height", "10"), ("ry", "2")])]));
    assert_eq!(out.shapes[0].d, "M2 0 H8 A2 2 0 0 1 10 2 V8 A2 2 0 0 1 8 10 H2 A2 2 0 0 1 0 8 V2 A2 2 0 0 1 2 0 Z");
    // clamped to half the side: rx 9 -> 5, ry 5 -> 3
    let out = import(&svg(&[], vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "10"), ("height", "6"), ("rx", "9"), ("ry", "5")])]));
    assert_eq!(out.shapes[0].d, "M5 0 H5 A5 3 0 0 1 10 3 V3 A5 3 0 0 1 5 6 H5 A5 3 0 0 1 0 3 V3 A5 3 0 0 1 5 0 Z");
    // a zero corner with a positive other corner gives the plain path
    let out = import(&svg(&[], vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "10"), ("height", "10"), ("rx", "0"), ("ry", "3")])]));
    assert_eq!(out.shapes[0].d, "M0 0 H10 V10 H0 Z");
    // missing x and y are 0
    let out = import(&svg(&[], vec![leaf("rect", &[("width", "4"), ("height", "2")])]));
    assert_eq!(out.shapes[0].d, "M0 0 H4 V2 H0 Z");
}

#[test]
fn a12_circle_and_ellipse_paths() {
    let out = import(&svg(
        &[],
        vec![
            leaf("circle", &[("cx", "50"), ("cy", "60"), ("r", "10")]),
            leaf("ellipse", &[("cx", "50"), ("cy", "60"), ("rx", "20"), ("ry", "10")]),
            leaf("circle", &[("r", "2")]),
            leaf("ellipse", &[("rx", "3")]),
        ],
    ));
    assert_eq!(out.shapes[0].d, "M40 60 A10 10 0 1 0 60 60 A10 10 0 1 0 40 60 Z");
    assert_eq!(out.shapes[1].d, "M30 60 A20 10 0 1 0 70 60 A20 10 0 1 0 30 60 Z");
    // missing cx/cy are 0; the ellipse without ry is skipped silently
    assert_eq!(out.shapes[2].d, "M-2 0 A2 2 0 1 0 2 0 A2 2 0 1 0 -2 0 Z");
    assert_eq!(out.shapes.len(), 3);
    assert!(out.skipped.is_empty());
}

#[test]
fn a13_line_path_and_zero_defaults() {
    let out = import(&svg(&[], vec![leaf("line", &[("x1", "1"), ("y1", "2"), ("x2", "3"), ("y2", "4")]), leaf("line", &[])]));
    assert_eq!(out.shapes[0].d, "M1 2 L3 4");
    assert_eq!(out.shapes[1].d, "M0 0 L0 0");
}

#[test]
fn a14_polyline_and_polygon_points() {
    let out = import(&svg(
        &[],
        vec![
            leaf("polyline", &[("points", "0,0 10,0 10,10")]),
            leaf("polygon", &[("points", "1 1 2 1 2 2")]),
            leaf("polyline", &[("points", "5")]),
            leaf("polygon", &[("points", "1,bogus 2 3")]),
            leaf("polygon", &[]),
        ],
    ));
    assert_eq!(out.shapes[0].d, "M0 0 L10 0 L10 10");
    assert_eq!(out.shapes[1].d, "M1 1 L2 1 L2 2 Z");
    assert_eq!(out.shapes[2].d, "M5 0");
    assert_eq!(out.shapes[3].d, "M1 0 L2 3 Z");
    assert_eq!(out.shapes[4].d, "");
    assert!(out.skipped.is_empty());
}

#[test]
fn a15_number_formatting_uses_rust_display() {
    let out = import(&svg(&[], vec![leaf("rect", &[("x", "1.5"), ("y", "-2"), ("width", "10.25"), ("height", "4")])]));
    assert_eq!(out.shapes[0].d, "M1.5 -2 H11.75 V2 H1.5 Z");
    let out = import(&svg(&[], vec![leaf("circle", &[("cx", "0.5"), ("cy", "0"), ("r", "0.25")])]));
    assert_eq!(out.shapes[0].d, "M0.25 0 A0.25 0.25 0 1 0 0.75 0 A0.25 0.25 0 1 0 0.25 0 Z");
}

#[test]
fn a16_paint_inheritance_defaults_style_and_opacity() {
    let out = import(&svg(&[], vec![leaf("line", &[])]));
    assert_eq!(out.shapes[0].fill, Some("#000000".to_string()));
    assert_eq!(out.shapes[0].stroke, None);
    assert_eq!(out.shapes[0].stroke_width, 1.0);
    assert_eq!(out.shapes[0].opacity, 1.0);
    // style wins over attributes; last declaration wins; names are case-insensitive
    let out = import(&svg(
        &[],
        vec![leaf(
            "line",
            &[
                ("fill", "red"),
                ("stroke", "blue"),
                ("style", "FILL: #0f0; fill: #00f; stroke: none; stroke-WIDTH: 3; opacity: 0.5"),
                ("stroke-width", "9"),
                ("opacity", "0.25"),
            ],
        )],
    ));
    assert_eq!(out.shapes[0].fill, Some("#0000ff".to_string()));
    assert_eq!(out.shapes[0].stroke, None);
    assert_eq!(out.shapes[0].stroke_width, 3.0);
    assert_eq!(out.shapes[0].opacity, 0.5);
    // inherited from g; a child overrides only fill
    let out = import(&svg(
        &[],
        vec![node(
            "g",
            &[("fill", "red"), ("stroke", "#123456"), ("stroke-width", "2"), ("opacity", "0.5")],
            vec![leaf("line", &[]), leaf("line", &[("fill", "none")])],
        )],
    ));
    assert_eq!(out.shapes[0].fill, Some("#ff0000".to_string()));
    assert_eq!(out.shapes[0].stroke, Some("#123456".to_string()));
    assert_eq!(out.shapes[0].stroke_width, 2.0);
    assert_eq!(out.shapes[0].opacity, 0.5);
    assert_eq!(out.shapes[1].fill, None);
    assert_eq!(out.shapes[1].stroke, Some("#123456".to_string()));
    // unreadable numbers and empty style values leave the inherited value alone
    let out = import(&svg(&[], vec![leaf("line", &[("opacity", "0.5"), ("style", "stroke-width: wide; opacity: ; fill: ")])]));
    assert_eq!(out.shapes[0].stroke_width, 1.0);
    assert_eq!(out.shapes[0].opacity, 0.5);
    assert_eq!(out.shapes[0].fill, Some("#000000".to_string()));
    assert!(out.skipped.is_empty());
}

#[test]
fn a17_colour_forms() {
    let cases: [(&str, Option<&str>); 17] = [
        ("#f00", Some("#ff0000")),
        ("#ABCDEF", Some("#abcdef")),
        ("rgb(255, 128, 0)", Some("#ff8000")),
        ("rgb( 0 , 0 , 255 )", Some("#0000ff")),
        ("black", Some("#000000")),
        ("white", Some("#ffffff")),
        ("red", Some("#ff0000")),
        ("green", Some("#008000")),
        ("blue", Some("#0000ff")),
        ("yellow", Some("#ffff00")),
        ("gray", Some("#808080")),
        ("grey", Some("#808080")),
        ("orange", Some("#ffa500")),
        ("purple", Some("#800080")),
        ("none", None),
        ("transparent", None),
        ("currentColor", Some("#000000")),
    ];
    for &(value, expected) in cases.iter() {
        let out = import(&svg(&[], vec![leaf("line", &[("fill", value)])]));
        assert_eq!(out.shapes[0].fill, expected.map(|s| s.to_string()));
        assert!(out.skipped.is_empty());
    }
    let out = import(&svg(&[], vec![leaf("line", &[("fill", "RED"), ("stroke", "#ABC")])]));
    assert_eq!(out.shapes[0].fill, Some("#ff0000".to_string()));
    assert_eq!(out.shapes[0].stroke, Some("#aabbcc".to_string()));
    assert!(out.skipped.is_empty());
}

#[test]
fn a17_unreadable_colours_skip_paint_and_clear_inherited() {
    let out = import(&svg(
        &[("fill", "red")],
        vec![
            leaf("line", &[("fill", "url(#g)")]),
            leaf("line", &[("stroke", "rgb(300, 0, 0)")]),
            leaf("line", &[("fill", "#ff00")]),
            leaf("line", &[("fill", "rgb(1,2)")]),
            leaf("line", &[("fill", " chartreuse ")]),
            leaf("line", &[]),
        ],
    ));
    assert_eq!(out.shapes[0].fill, None);
    assert_eq!(out.shapes[1].stroke, None);
    assert_eq!(out.shapes[2].fill, None);
    assert_eq!(out.shapes[3].fill, None);
    assert_eq!(out.shapes[4].fill, None);
    assert_eq!(out.shapes[5].fill, Some("#ff0000".to_string()));
    assert_eq!(
        out.skipped,
        vec![
            "paint url(#g)".to_string(),
            "paint rgb(300, 0, 0)".to_string(),
            "paint #ff00".to_string(),
            "paint rgb(1,2)".to_string(),
            "paint chartreuse".to_string(),
        ]
    );
}

#[test]
fn a18_shape_names_id_or_local_index() {
    let out = import(&svg(
        &[],
        vec![
            leaf("rect", &[("x", "0"), ("y", "0"), ("width", "1"), ("height", "1")]),
            leaf("rect", &[("id", "box"), ("x", "0"), ("y", "0"), ("width", "1"), ("height", "1")]),
            leaf("circle", &[("cx", "0"), ("cy", "0"), ("r", "1")]),
            leaf("svg:path", &[("d", "M0 0"), ("svg:id", "id2")]),
        ],
    ));
    assert_eq!(out.shapes[0].name, "rect 1");
    assert_eq!(out.shapes[1].name, "box");
    assert_eq!(out.shapes[2].name, "circle 3");
    assert_eq!(out.shapes[3].name, "id2");
    // an id attribute that is present but empty is used as written
    let out = import(&svg(&[], vec![leaf("line", &[("id", "")])]));
    assert_eq!(out.shapes[0].name, "");
}

#[test]
fn a19_odd_and_huge_inputs_never_panic() {
    let empty = node("", &[], vec![]);
    let out = import(&empty);
    assert_eq!(out.skipped, vec!["not an SVG file".to_string()]);

    let bad_size = svg(&[("width", "NaN"), ("height", "inf"), ("viewBox", "NaN inf -inf 1e400")], vec![]);
    let out = import(&bad_size);
    assert_eq!(out.width, 0.0);
    assert_eq!(out.height, 0.0);
    assert!(out.shapes.is_empty());

    let huge = svg(
        &[("width", "1e308"), ("height", "1e308"), ("viewBox", "0 0 1e-308 1e-308"), ("transform", "rotate(1e308) scale(1e308)")],
        vec![leaf("rect", &[("x", "-1e308"), ("y", "1e308"), ("width", "1e308"), ("height", "1e308"), ("rx", "1e308")])],
    );
    let out = import(&huge);
    assert_eq!(out.shapes.len(), 1);

    let weird = vec![
        svg(&[], vec![leaf("circle", &[("cx", "NaN"), ("cy", "inf"), ("r", "1e308")])]),
        svg(&[], vec![leaf("ellipse", &[("rx", "1e308"), ("ry", "1e-308")])]),
        svg(&[], vec![leaf("polygon", &[("points", "NaN inf 1e400 -1e400")])]),
        svg(&[], vec![leaf("path", &[("d", "MNaN")]), leaf("line", &[("transform", "matrix(1e308 1e308 1e308 1e308 1e308 1e308)")])]),
        svg(&[], vec![node("g", &[("transform", "rotate(90 1e308 1e308)")], vec![leaf("rect", &[("width", "1"), ("height", "1")])])]),
        svg(&[], vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "2"), ("height", "2"), ("style", ";;; : ;; fill")])]),
    ];
    for n in &weird {
        let out = import(n);
        assert!(out.width.is_finite() || out.width.is_nan() || out.width.is_infinite());
    }
    let out = import(&weird[4]);
    assert_eq!(out.shapes.len(), 1);
    let out = import(&weird[5]);
    assert_eq!(out.shapes.len(), 1);
    assert!(out.skipped.is_empty());
}

#[test]
fn we01_viewbox_scaling_with_rect() {
    let root = svg(
        &[("width", "200"), ("height", "100"), ("viewBox", "10 20 100 50")],
        vec![leaf("rect", &[("x", "1"), ("y", "2"), ("width", "3"), ("height", "4")])],
    );
    assert_eq!(
        import(&root),
        Imported {
            width: 200.0,
            height: 100.0,
            shapes: vec![shape("rect 1", "M1 2 H4 V6 H1 Z", [2.0, 0.0, 0.0, 2.0, -20.0, -40.0], Some("#000000"), None, 1.0, 1.0,)],
            skipped: vec![],
        }
    );
}

#[test]
fn we02_viewbox_translate_only_with_line() {
    let root = svg(&[("viewBox", "10 20 100 50")], vec![leaf("line", &[("x1", "0"), ("y1", "0"), ("x2", "10"), ("y2", "5")])]);
    assert_eq!(
        import(&root),
        Imported {
            width: 100.0,
            height: 50.0,
            shapes: vec![shape("line 1", "M0 0 L10 5", [1.0, 0.0, 0.0, 1.0, -10.0, -20.0], Some("#000000"), None, 1.0, 1.0,)],
            skipped: vec![],
        }
    );
}

#[test]
fn we03_path_trimmed_with_stroke() {
    let root = svg(&[], vec![leaf("path", &[("d", " M0 0 L10 10 Z "), ("stroke", "#f00"), ("stroke-width", "2")])]);
    assert_eq!(
        import(&root),
        Imported {
            width: 0.0,
            height: 0.0,
            shapes: vec![shape("path 1", "M0 0 L10 10 Z", I, Some("#000000"), Some("#ff0000"), 2.0, 1.0,)],
            skipped: vec![],
        }
    );
}

#[test]
fn we04_rounded_rect_with_rx_only() {
    let root = svg(&[], vec![leaf("rect", &[("x", "10"), ("y", "20"), ("width", "100"), ("height", "40"), ("rx", "8")])]);
    assert_eq!(
        import(&root),
        Imported {
            width: 0.0,
            height: 0.0,
            shapes: vec![shape(
                "rect 1",
                "M18 20 H102 A8 8 0 0 1 110 28 V52 A8 8 0 0 1 102 60 H18 A8 8 0 0 1 10 52 V28 A8 8 0 0 1 18 20 Z",
                I,
                Some("#000000"),
                None,
                1.0,
                1.0,
            )],
            skipped: vec![],
        }
    );
}

#[test]
fn we05_circle() {
    let root = svg(&[], vec![leaf("circle", &[("cx", "50"), ("cy", "60"), ("r", "10")])]);
    assert_eq!(
        import(&root),
        Imported {
            width: 0.0,
            height: 0.0,
            shapes: vec![shape("circle 1", "M40 60 A10 10 0 1 0 60 60 A10 10 0 1 0 40 60 Z", I, Some("#000000"), None, 1.0, 1.0,)],
            skipped: vec![],
        }
    );
}

#[test]
fn we06_ellipse() {
    let root = svg(&[], vec![leaf("ellipse", &[("cx", "50"), ("cy", "60"), ("rx", "20"), ("ry", "10")])]);
    assert_eq!(
        import(&root),
        Imported {
            width: 0.0,
            height: 0.0,
            shapes: vec![shape("ellipse 1", "M30 60 A20 10 0 1 0 70 60 A20 10 0 1 0 30 60 Z", I, Some("#000000"), None, 1.0, 1.0,)],
            skipped: vec![],
        }
    );
}

#[test]
fn we07_polyline_and_polygon() {
    let root = svg(&[], vec![leaf("polyline", &[("points", "0,0 10,0 10,10")]), leaf("polygon", &[("points", "1 1 2 1 2 2")])]);
    assert_eq!(
        import(&root),
        Imported {
            width: 0.0,
            height: 0.0,
            shapes: vec![
                shape("polyline 1", "M0 0 L10 0 L10 10", I, Some("#000000"), None, 1.0, 1.0,),
                shape("polygon 2", "M1 1 L2 1 L2 2 Z", I, Some("#000000"), None, 1.0, 1.0,),
            ],
            skipped: vec![],
        }
    );
}

#[test]
fn we08_g_with_fill_and_transform_one_child_overrides_fill() {
    let root = svg(
        &[],
        vec![node(
            "g",
            &[("fill", "red"), ("transform", "translate(10, 20)")],
            vec![
                leaf("rect", &[("x", "0"), ("y", "0"), ("width", "5"), ("height", "5")]),
                leaf("rect", &[("x", "1"), ("y", "1"), ("width", "2"), ("height", "2"), ("fill", "blue")]),
            ],
        )],
    );
    assert_eq!(
        import(&root),
        Imported {
            width: 0.0,
            height: 0.0,
            shapes: vec![
                shape("rect 1", "M0 0 H5 V5 H0 Z", [1.0, 0.0, 0.0, 1.0, 10.0, 20.0], Some("#ff0000"), None, 1.0, 1.0,),
                shape("rect 2", "M1 1 H3 V3 H1 Z", [1.0, 0.0, 0.0, 1.0, 10.0, 20.0], Some("#0000ff"), None, 1.0, 1.0,),
            ],
            skipped: vec![],
        }
    );
}

#[test]
fn we09_style_over_attribute() {
    let root = svg(
        &[],
        vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "10"), ("height", "10"), ("fill", "red"), ("style", "fill:#0f0; stroke: blue")])],
    );
    assert_eq!(
        import(&root),
        Imported {
            width: 0.0,
            height: 0.0,
            shapes: vec![shape("rect 1", "M0 0 H10 V10 H0 Z", I, Some("#00ff00"), Some("#0000ff"), 1.0, 1.0,)],
            skipped: vec![],
        }
    );
}

#[test]
fn we10_opacity_multiplied_through_g() {
    let root = svg(
        &[("opacity", "0.5")],
        vec![node("g", &[("opacity", "0.5")], vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "1"), ("height", "1"), ("opacity", "0.5")])])],
    );
    assert_eq!(
        import(&root),
        Imported {
            width: 0.0,
            height: 0.0,
            shapes: vec![shape("rect 1", "M0 0 H1 V1 H0 Z", I, Some("#000000"), None, 1.0, 0.125,)],
            skipped: vec![],
        }
    );
}

#[test]
fn we11_rotate_with_centre() {
    let root = svg(&[], vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "10"), ("height", "10"), ("transform", "rotate(90 10 20)")])]);
    assert_eq!(
        import(&root),
        Imported {
            width: 0.0,
            height: 0.0,
            shapes: vec![shape(
                "rect 1",
                "M0 0 H10 V10 H0 Z",
                [6.123233995736766e-17, 1.0, -1.0, 6.123233995736766e-17, 30.0, 9.999999999999998,],
                Some("#000000"),
                None,
                1.0,
                1.0,
            )],
            skipped: vec![],
        }
    );
}

#[test]
fn we12_matrix_and_list_order() {
    let root = svg(
        &[],
        vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "10"), ("height", "10"), ("transform", "matrix(1 2 3 4 5 6) translate(10 0)")])],
    );
    assert_eq!(
        import(&root),
        Imported {
            width: 0.0,
            height: 0.0,
            shapes: vec![shape("rect 1", "M0 0 H10 V10 H0 Z", [1.0, 2.0, 3.0, 4.0, 15.0, 26.0], Some("#000000"), None, 1.0, 1.0,)],
            skipped: vec![],
        }
    );
}

#[test]
fn we13_unreadable_transform() {
    let root = svg(&[], vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "2"), ("height", "2"), ("transform", " translate(10 ")])]);
    assert_eq!(
        import(&root),
        Imported {
            width: 0.0,
            height: 0.0,
            shapes: vec![shape("rect 1", "M0 0 H2 V2 H0 Z", I, Some("#000000"), None, 1.0, 1.0,)],
            skipped: vec!["transform translate(10".to_string()],
        }
    );
}

#[test]
fn we14_url_fill_is_skipped() {
    let root = svg(&[], vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "4"), ("height", "4"), ("fill", "url(#g)")])]);
    assert_eq!(
        import(&root),
        Imported {
            width: 0.0,
            height: 0.0,
            shapes: vec![shape("rect 1", "M0 0 H4 V4 H0 Z", I, None, None, 1.0, 1.0,)],
            skipped: vec!["paint url(#g)".to_string()],
        }
    );
}

#[test]
fn we15_display_none_hides_subtree() {
    let root = svg(
        &[],
        vec![
            node("g", &[("display", "none")], vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "1"), ("height", "1")])]),
            leaf("circle", &[("cx", "5"), ("cy", "5"), ("r", "1")]),
        ],
    );
    assert_eq!(
        import(&root),
        Imported {
            width: 0.0,
            height: 0.0,
            shapes: vec![shape("circle 1", "M4 5 A1 1 0 1 0 6 5 A1 1 0 1 0 4 5 Z", I, Some("#000000"), None, 1.0, 1.0,)],
            skipped: vec![],
        }
    );
}

#[test]
fn we16_defs_content_not_imported() {
    let root = svg(
        &[],
        vec![
            node("defs", &[], vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "5"), ("height", "5"), ("fill", "url(#x)")])]),
            leaf("rect", &[("x", "0"), ("y", "0"), ("width", "1"), ("height", "1")]),
        ],
    );
    assert_eq!(
        import(&root),
        Imported { width: 0.0, height: 0.0, shapes: vec![shape("rect 1", "M0 0 H1 V1 H0 Z", I, Some("#000000"), None, 1.0, 1.0,)], skipped: vec![] }
    );
}

#[test]
fn we17_text_and_use_skipped_once_each() {
    let root = svg(
        &[],
        vec![
            node("text", &[("x", "0"), ("y", "0")], vec![leaf("tspan", &[])]),
            leaf("use", &[("href", "#a")]),
            leaf("text", &[]),
            leaf("use", &[("href", "#b")]),
            leaf("rect", &[("x", "0"), ("y", "0"), ("width", "1"), ("height", "1")]),
        ],
    );
    assert_eq!(
        import(&root),
        Imported {
            width: 0.0,
            height: 0.0,
            shapes: vec![shape("rect 1", "M0 0 H1 V1 H0 Z", I, Some("#000000"), None, 1.0, 1.0,)],
            skipped: vec!["element text".to_string(), "element use".to_string()],
        }
    );
}

#[test]
fn we18_non_svg_root() {
    let root = node("g", &[], vec![leaf("rect", &[("x", "0"), ("y", "0"), ("width", "1"), ("height", "1")])]);
    assert_eq!(import(&root), Imported { width: 0.0, height: 0.0, shapes: vec![], skipped: vec!["not an SVG file".to_string()] });
}

#[test]
fn we19_zero_size_shapes_skipped_silently() {
    let root = svg(
        &[],
        vec![
            leaf("rect", &[("x", "0"), ("y", "0"), ("width", "0"), ("height", "10")]),
            leaf("circle", &[("cx", "0"), ("cy", "0"), ("r", "-1")]),
            leaf("rect", &[("x", "5"), ("y", "5"), ("width", "2"), ("height", "2")]),
        ],
    );
    assert_eq!(
        import(&root),
        Imported { width: 0.0, height: 0.0, shapes: vec![shape("rect 1", "M5 5 H7 V7 H5 Z", I, Some("#000000"), None, 1.0, 1.0,)], skipped: vec![] }
    );
}
