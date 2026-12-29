//! The Crew's hidden tests for `hs_format::svg_xml` (Gordon, as the PA), kept with the module.
#![allow(clippy::float_cmp, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use hs_format::svg_xml::{Element, MAX_DEPTH, MAX_LEN, XmlError, parse};

fn e(name: &str, attrs: &[(&str, &str)], children: Vec<Element>) -> Element {
    Element { name: name.to_string(), attrs: attrs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), children }
}

fn err(at: usize, message: &str) -> XmlError {
    XmlError { at, message: message.to_string() }
}

#[test]
fn rule_a1_input_limit_and_bom() {
    let too_long = "x".repeat(MAX_LEN + 1);
    assert!(parse(&too_long) == Err(err(0, "too long")));

    let mut exact = " ".repeat(MAX_LEN - 6);
    exact.push_str("<svg/>");
    assert!(exact.len() == MAX_LEN);
    assert!(parse(&exact) == Ok(e("svg", &[], vec![])));

    assert!(parse("\u{feff}<svg/>") == Ok(e("svg", &[], vec![])));
    assert!(parse("<svg/>") == Ok(e("svg", &[], vec![])));
}

#[test]
fn rule_a2_names() {
    let xml = "<svg:path _a.b-c:d=\"v\"><n:1/><:/></svg:path>";
    let expected = e("svg:path", &[("_a.b-c:d", "v")], vec![e("n:1", &[], vec![]), e(":", &[], vec![])]);
    assert!(parse(xml) == Ok(expected));
}

#[test]
fn rule_a3_scanning_root_text() {
    let xml = "text </ignored> <3> <svg/> trailing <broken";
    assert!(parse(xml) == Ok(e("svg", &[], vec![])));
    assert!(parse("</only>") == Err(err(0, "no element")));
    assert!(parse("<svg><3></svg>") == Ok(e("svg", &[], vec![])));
}

#[test]
fn rule_a4_skipped_constructs() {
    let xml = concat!(
        "<?xml version=\"1.0\"?>",
        "<!-- c -->",
        "<!DOCTYPE svg [<!ENTITY x \"a>b\"><!ELEMENT svg ANY>]>",
        "<svg>",
        "<?p?>",
        "<!--in-->",
        "<![CDATA[<x>&y]]>",
        "<g/>",
        "<!FOO bar>",
        "</svg>"
    );
    assert!(parse(xml) == Ok(e("svg", &[], vec![e("g", &[], vec![])])));

    assert!(parse("<!DOCTYPE svg SYSTEM \"a>b\"><svg/>") == Ok(e("svg", &[], vec![])));
    assert!(parse("<?xml version=\"1.0\"?><svg/>") == Ok(e("svg", &[], vec![])));
    assert!(parse("<!-- a > b --><svg/>") == Ok(e("svg", &[], vec![])));
    assert!(parse("<![CDATA[x > y]]><svg/>") == Ok(e("svg", &[], vec![])));
    assert!(parse("<!ENTITY x \"y\"><svg/>") == Ok(e("svg", &[], vec![])));
}

#[test]
fn rule_a5_elements_and_nesting() {
    let xml = "<svg><g ><path d=\"M0 0\"/><rect/></g ignored><circle/></svg>";
    let expected = e("svg", &[], vec![e("g", &[], vec![e("path", &[("d", "M0 0")], vec![]), e("rect", &[], vec![])]), e("circle", &[], vec![])]);
    assert!(parse(xml) == Ok(expected));
    assert!(parse("<svg ><g /></svg >") == Ok(e("svg", &[], vec![e("g", &[], vec![])])));
}

#[test]
fn rule_a6_attributes() {
    let xml = "<svg a = \"1\" b= '2' c=\"x'y<z>\"\nd=\"3\" e=\"4\"f=\"5\"/>";
    let expected = e("svg", &[("a", "1"), ("b", "2"), ("c", "x'y<z>"), ("d", "3"), ("e", "4"), ("f", "5")], vec![]);
    assert!(parse(xml) == Ok(expected));

    let dup = "<svg a=\"1\" a=\"2\" b=\"3\"/>";
    assert!(parse(dup) == Ok(e("svg", &[("a", "1"), ("a", "2"), ("b", "3")], vec![])));
}

#[test]
fn rule_a7_entity_decoding() {
    let xml = concat!("<svg v=\"", "&amp;&lt;&gt;&quot;&apos;", "&#38;&#x26;&#0038;&#x00026;", "&nbsp;&amp;amp;", "\"/>");
    let expected_value = "&<>\"'&&&&&nbsp;&amp;";
    assert!(parse(xml) == Ok(e("svg", &[("v", expected_value)], vec![])));

    let invalid = concat!("<svg v=\"", "&#xD800;&#x110000;&#X26;&#999999999999999999999;&amp", "\"/>");
    let expected_invalid = "&#xD800;&#x110000;&#X26;&#999999999999999999999;&amp";
    assert!(parse(invalid) == Ok(e("svg", &[("v", expected_invalid)], vec![])));

    assert!(parse("<svg v=\"&#x1F600;\"/>") == Ok(e("svg", &[("v", "\u{1f600}")], vec![])));
    assert!(parse("<svg v=\"&#0;\"/>") == Ok(e("svg", &[("v", "\0")], vec![])));
    assert!(parse("<svg v=\"&;\"/>") == Ok(e("svg", &[("v", "&;")], vec![])));
    assert!(parse("<svg v=\"&#;\"/>") == Ok(e("svg", &[("v", "&#;")], vec![])));
}

#[test]
fn rule_a8_attr_lookup() {
    let xml = "<svg a:b:c=\"7\" :=\"empty\" xlink:href=\"first\" href=\"second\"/>";
    let parsed = parse(xml);
    assert!(parsed.is_ok());
    if let Ok(el) = parsed {
        assert!(el.attr("c") == Some("7"));
        assert!(el.attr("") == Some("empty"));
        assert!(el.attr("href") == Some("first"));
        assert!(el.attr("xlink:href").is_none());
        assert!(el.attr("missing").is_none());
    }

    let nested = parse("<svg href=\"root\"><g href=\"child\"/></svg>");
    assert!(nested.is_ok());
    if let Ok(el) = nested {
        assert!(el.attr("href") == Some("root"));
        assert!(el.attr("other").is_none());
    }
}

#[test]
fn rule_e1_errors_and_order() {
    let xml = "<svg>\u{e9}<g";
    assert!(parse(xml) == Err(err(7, "unclosed tag")));

    let xml = "<svg><g><rect x=1></rect></svg>";
    assert!(parse(xml) == Err(err(8, "bad attribute")));
}

#[test]
fn rule_e2_no_element() {
    assert!(parse("") == Err(err(0, "no element")));
    assert!(parse("\u{feff}") == Err(err(0, "no element")));
    assert!(parse("plain text only") == Err(err(0, "no element")));
    assert!(parse("<?xml version=\"1.0\"?>") == Err(err(0, "no element")));
    assert!(parse("<!-- just a comment -->") == Err(err(0, "no element")));
    assert!(parse("</svg>") == Err(err(0, "no element")));
}

#[test]
fn rule_e3_unclosed_tag() {
    assert!(parse("<svg") == Err(err(0, "unclosed tag")));
    assert!(parse("<svg><g") == Err(err(5, "unclosed tag")));
    assert!(parse("<svg v=\"abc") == Err(err(0, "unclosed tag")));
    assert!(parse("<?xml") == Err(err(0, "unclosed tag")));
    assert!(parse("<!-- c >") == Err(err(0, "unclosed tag")));
    assert!(parse("<![CDATA[x>") == Err(err(0, "unclosed tag")));
    assert!(parse("<!DOCTYPE svg [") == Err(err(0, "unclosed tag")));
    assert!(parse("<!") == Err(err(0, "unclosed tag")));
    assert!(parse("<a><") == Err(err(3, "unclosed tag")));
    assert!(parse("<a x=") == Err(err(0, "unclosed tag")));
    assert!(parse("<a x") == Err(err(0, "unclosed tag")));
    assert!(parse("<a /") == Err(err(0, "unclosed tag")));
    assert!(parse("<a x=\"1\"") == Err(err(0, "unclosed tag")));
    assert!(parse("<a></a") == Err(err(3, "unclosed tag")));
    assert!(parse("<svg><!") == Err(err(5, "unclosed tag")));
}

#[test]
fn rule_e4_mismatched_closing() {
    assert!(parse("<svg><g></svg></g>") == Err(err(8, "expected </g>, found </svg>")));
    assert!(parse("<svg></ svg>") == Err(err(5, "expected </svg>, found </>")));
    assert!(parse("<svg><g></g></svg>") == Ok(e("svg", &[], vec![e("g", &[], vec![])])));
    assert!(parse("<svg><g></g ></svg>") == Ok(e("svg", &[], vec![e("g", &[], vec![])])));
}

#[test]
fn rule_e5_unclosed_element() {
    assert!(parse("<svg>") == Err(err(0, "unclosed element svg")));
    assert!(parse("<svg><g><path>") == Err(err(8, "unclosed element path")));
    assert!(parse("<svg>text") == Err(err(0, "unclosed element svg")));
    assert!(parse("<svg><g></g>") == Err(err(0, "unclosed element svg")));
}

#[test]
fn rule_e6_too_deep() {
    let open = "<a>".repeat(MAX_DEPTH);
    let close = "</a>".repeat(MAX_DEPTH);
    let allowed = format!("{}{}", open, close);
    assert!(parse(&allowed).is_ok());

    let deep = format!("{}<b/>", "<a>".repeat(MAX_DEPTH));
    assert!(parse(&deep) == Err(err(768, "too deep")));

    let bom_deep = format!("\u{feff}{}<b/>", "<a>".repeat(MAX_DEPTH));
    assert!(parse(&bom_deep) == Err(err(771, "too deep")));

    let bad_first = format!("{}<b x>", "<a>".repeat(MAX_DEPTH));
    assert!(parse(&bad_first) == Err(err(768, "bad attribute")));
}

#[test]
fn rule_e7_bad_attribute() {
    for xml in
        ["<a x>", "<a x=>", "<a x= >", "<a x=10>", "<a 1=\"2\">", "<a / >", "<a /x>", "<a x=\"1\" / >", "<a x=foo", "<a x=\"1\"b>", "<a = \"1\">"]
    {
        assert!(parse(xml) == Err(err(0, "bad attribute")));
    }
    assert!(parse("<svg><g !></svg>") == Err(err(5, "bad attribute")));
}

#[test]
fn rule_e8_never_panics() {
    for xml in [
        "",
        "<",
        "<<<<",
        "<svg><",
        "<svg><3",
        "<svg v=\"",
        "<svg v=\"\u{1f600}",
        "<svg \u{1f600}=\"x\"/>",
        "<svg v=\"&#xFFFFFFFFFFFFFFFFFFFFFFFF;\"/>",
        "<svg v='\"'/>",
        "<!--",
        "<?",
        "<![CDATA[",
        "<!DOCTYPE",
        "<a><a><a><a>",
        "</",
        "<svg></",
        "<svg></svg",
        "\u{feff}",
        "\u{feff}<",
        "<a x=\"\u{0}\u{1f600}\"/>",
        "\0<svg/>",
        "<svg>\u{feff}</svg>",
    ] {
        assert!(xml.len() <= MAX_LEN);
        let _ = parse(xml);
    }
}

#[test]
fn multi_byte_boundaries_never_panic() {
    assert!(parse("<svg v=\"caf\u{e9}\u{4e16}\u{754c}\"/>") == Ok(e("svg", &[("v", "caf\u{e9}\u{4e16}\u{754c}")], vec![])));
    assert!(parse("<svg>\u{1f600}<!--\u{4e16}--><g/></svg>") == Ok(e("svg", &[], vec![e("g", &[], vec![])])));
    assert!(parse("<svg v=\"&\u{e9};\"/>") == Ok(e("svg", &[("v", "&\u{e9};")], vec![])));
    assert!(parse("<svg v=\"&#\u{e9};\"/>") == Ok(e("svg", &[("v", "&#\u{e9};")], vec![])));
    assert!(parse("<svg v=\"&amp\u{e9}\"/>") == Ok(e("svg", &[("v", "&amp\u{e9}")], vec![])));
}

#[test]
fn example_row_01_minimal() {
    assert!(parse("<svg/>") == Ok(e("svg", &[], vec![])));
}

#[test]
fn example_row_02_declaration_comment_doctype() {
    let xml = "<?xml version=\"1.0\"?><!-- hi --><!DOCTYPE svg [<!ENTITY a \"b\">]><svg><g/></svg>";
    assert!(parse(xml) == Ok(e("svg", &[], vec![e("g", &[], vec![])])));
}

#[test]
fn example_row_03_nested_path() {
    let xml = "<g><path d=\"M0 0\"/></g>";
    assert!(parse(xml) == Ok(e("g", &[], vec![e("path", &[("d", "M0 0")], vec![])])));
}

#[test]
fn example_row_04_quotes_and_spaces_around_equals() {
    let xml = "<svg width = \"100\" height= '50'></svg>";
    assert!(parse(xml) == Ok(e("svg", &[("width", "100"), ("height", "50")], vec![])));
}

#[test]
fn example_row_05_entities() {
    let xml = "<svg v=\"&amp; &lt; &gt; &quot; &apos; &#38; &#x26; &nbsp;\"/>";
    assert!(parse(xml) == Ok(e("svg", &[("v", "& < > \" ' & & &nbsp;")], vec![])));
}

#[test]
fn example_row_06_prefixed_element_and_xlink_href() {
    let xml = "<svg:rect xlink:href=\"#a\"/>";
    let parsed = parse(xml);
    assert!(parsed == Ok(e("svg:rect", &[("xlink:href", "#a")], vec![])));
    if let Ok(el) = parsed {
        assert!(el.attr("href") == Some("#a"));
    }
}

#[test]
fn example_row_07_text_comment_pi_cdata_between_elements() {
    let xml = "<svg>hello<!--x--><?pi?><g/><![CDATA[not <xml> & stuff]]><rect/></svg>";
    assert!(parse(xml) == Ok(e("svg", &[], vec![e("g", &[], vec![]), e("rect", &[], vec![])])));
}

#[test]
fn example_row_08_duplicate_attributes() {
    let xml = "<svg a=\"1\" a=\"2\" b=\"3\"/>";
    let parsed = parse(xml);
    assert!(parsed == Ok(e("svg", &[("a", "1"), ("a", "2"), ("b", "3")], vec![])));
    if let Ok(el) = parsed {
        assert!(el.attr("a") == Some("1"));
    }
}

#[test]
fn example_row_09_multi_byte_attribute_value() {
    let xml = "<svg label=\"caf\u{e9} \u{4e16}\u{754c}\"/>";
    assert!(parse(xml) == Ok(e("svg", &[("label", "caf\u{e9} \u{4e16}\u{754c}")], vec![])));
}

#[test]
fn example_row_10_bom_skipped() {
    assert!(parse("\u{feff}<svg/>") == Ok(e("svg", &[], vec![])));
}

#[test]
fn example_row_11_too_long() {
    let xml = "x".repeat(2_000_001);
    assert!(parse(&xml) == Err(err(0, "too long")));
}

#[test]
fn example_row_12_no_element() {
    let xml = "text <?pi?><!--c--><!DOCTYPE svg>";
    assert!(parse(xml) == Err(err(0, "no element")));
}

#[test]
fn example_row_13_unclosed_tag() {
    assert!(parse("<svg><g") == Err(err(5, "unclosed tag")));
}

#[test]
fn example_row_14_mismatched_closing_tag() {
    assert!(parse("<svg><g></svg></g>") == Err(err(8, "expected </g>, found </svg>")));
}

#[test]
fn example_row_15_unclosed_element() {
    assert!(parse("<svg><g>") == Err(err(5, "unclosed element g")));
}

#[test]
fn example_row_16_bad_attribute() {
    assert!(parse("<svg><rect x=10/></svg>") == Err(err(5, "bad attribute")));
}

#[test]
fn example_row_17_too_deep() {
    let xml = format!("{}<b/>", "<a>".repeat(256));
    assert!(parse(&xml) == Err(err(768, "too deep")));
}

#[test]
fn example_row_18_trailing_bytes_ignored() {
    assert!(parse("<svg/>oops<broken") == Ok(e("svg", &[], vec![])));
}

#[test]
fn example_row_19_bom_offsets_counted() {
    assert!(parse("\u{feff}<svg") == Err(err(3, "unclosed tag")));
}

#[test]
fn example_row_20_unrecognised_markup_ignored() {
    assert!(parse("<svg><3></svg>") == Ok(e("svg", &[], vec![])));
}

#[test]
fn example_row_21_whitespace_in_tags() {
    assert!(parse("<svg><g /></svg >") == Ok(e("svg", &[], vec![e("g", &[], vec![])])));
}

#[test]
fn example_row_22_invalid_numeric_references_kept() {
    let xml = concat!("<svg v=\"", "&#x1F600; &#xD800; &#x110000; &#X26; &#999999999999999999999;", "\"/>");
    let expected = "\u{1f600} &#xD800; &#x110000; &#X26; &#999999999999999999999;";
    assert!(parse(xml) == Ok(e("svg", &[("v", expected)], vec![])));
}

#[test]
fn example_row_23_attr_local_names() {
    let xml = "<svg a:b:c=\"7\" :=\"empty\" xlink:href=\"first\" href=\"second\"/>";
    let parsed = parse(xml);
    assert!(parsed == Ok(e("svg", &[("a:b:c", "7"), (":", "empty"), ("xlink:href", "first"), ("href", "second"),], vec![])));
    if let Ok(el) = parsed {
        assert!(el.attr("c") == Some("7"));
        assert!(el.attr("") == Some("empty"));
        assert!(el.attr("href") == Some("first"));
        assert!(el.attr("xlink:href").is_none());
    }
}

#[test]
fn example_row_24_empty_closing_name() {
    assert!(parse("<svg></ svg>") == Err(err(5, "expected </svg>, found </>")));
}
