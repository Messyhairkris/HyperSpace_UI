//! What logic sees of an object by the names people use: its words, wherever a control keeps them, and how it
//! looks. A ready-made control is a group of shapes, so its words and colours are those of its parts: `set the
//! text of button "Go" to "Stop"` changes its Label, `set the fill of button "Go" to "red"` its Back.

use hs_doc::{Color, Role, Value, Widget, WidgetId, WidgetKind};
use serde_json::{Value as Json, json};

use crate::{EngineError, Result, Session};

/// The colours known by name, as many as a person would try.
const COLORS: [(&str, u32); 20] = [
    ("black", 0x00_0000),
    ("white", 0xff_ffff),
    ("gray", 0x80_8080),
    ("grey", 0x80_8080),
    ("silver", 0xc0_c0c0),
    ("red", 0xd9_3636),
    ("orange", 0xf0_8a24),
    ("yellow", 0xf5_c833),
    ("gold", 0xd4_a017),
    ("green", 0x2e_9e5b),
    ("lime", 0x8b_c34a),
    ("teal", 0x1b_998b),
    ("cyan", 0x26_b7d1),
    ("blue", 0x2f_6fde),
    ("navy", 0x1b_2a5c),
    ("purple", 0x7a_4fc9),
    ("magenta", 0xc9_3fa8),
    ("pink", 0xf0_7fa8),
    ("brown", 0x8b_5a2b),
    ("beige", 0xef_e3c8),
];

/// The names a script may use for how an object looks, for the request to an agent and for `stack.check`.
pub const NAMES: [&str; 13] = [
    "fill", "stroke", "strokeWidth", "cornerRadius", "textColor", "fontSize", "textAlign", "opacity", "font", "fontWeight", "bold", "italic", "underline",
];

/// Those of them that are about letters.
const OF_LETTERS: [&str; 8] = ["textColor", "fontSize", "textAlign", "font", "fontWeight", "bold", "italic", "underline"];

/// The style property `prop` (in small letters) means for `w`.
fn style_key(w: &Widget, prop: &str) -> Option<&'static str> {
    Some(match prop {
        "fill" | "fillcolor" | "backgroundcolor" => "fill",
        "stroke" | "strokecolor" | "bordercolor" => "stroke",
        "strokewidth" => "strokeWidth",
        "cornerradius" => "cornerRadius",
        "textcolor" => "textColor",
        "fontsize" | "textsize" => "fontSize",
        "textalign" => "textAlign",
        "font" | "fontfamily" | "textfont" => "font",
        "fontweight" => "fontWeight",
        "bold" => "bold",
        "italic" => "italic",
        "underline" => "underline",
        "opacity" => "opacity",
        "color" | "colour" if surface(w).is_none() || matches!(w.kind, WidgetKind::Text | WidgetKind::Field) => "textColor",
        "color" | "colour" => "fill",
        _ => return None,
    })
}

/// The first of `w`'s parts, at any depth, that `is`.
fn within<'a>(w: &'a Widget, is: &impl Fn(&Widget) -> bool) -> Option<&'a Widget> {
    w.children.iter().find_map(|c| if is(c) { Some(c) } else { within(c, is) })
}

fn named<'a>(w: &'a Widget, name: &str) -> Option<&'a Widget> {
    within(w, &|c| c.name.eq_ignore_ascii_case(name))
}

/// What shows the colour of `w`: itself, or in a group the part that is its body.
fn surface(w: &Widget) -> Option<&Widget> {
    if w.kind != WidgetKind::Group {
        return Some(w);
    }
    let body = if w.role == Some(Role::Slider) { "Fill" } else { "Back" };
    let shape = |c: &Widget| !matches!(c.kind, WidgetKind::Text | WidgetKind::Group);
    named(w, body).or_else(|| named(w, "On").and_then(|on| if shape(on) { Some(on) } else { within(on, &shape) })).or_else(|| within(w, &shape))
}

/// What shows the words of `w`: itself, or in a group its label.
fn letters(w: &Widget) -> Option<&Widget> {
    if !w.kind.is_container() {
        return Some(w);
    }
    ["Label", "Text", "Items"].iter().find_map(|n| named(w, n)).or_else(|| within(w, &|c| c.kind == WidgetKind::Text))
}

/// Where `prop` (in small letters) of `w` really is, when that is another name or in a part of it.
pub(crate) fn kept(w: &Widget, prop: &str) -> Option<(WidgetId, &'static str)> {
    let container = w.kind.is_container();
    match (prop, w.kind, w.role) {
        ("text" | "label", WidgetKind::Button | WidgetKind::Checkbox, _) if prop == "text" => Some((w.id, "label")),
        ("label", WidgetKind::Text | WidgetKind::Field, _) => Some((w.id, "text")),
        ("text" | "label", _, Some(Role::Button | Role::Link | Role::Checkbox | Role::Toggle)) if container => {
            letters(w).filter(|l| l.kind == WidgetKind::Text).map(|l| (l.id, "text"))
        }
        ("placeholder", _, Some(Role::TextInput)) => named(w, "Placeholder").map(|p| (p.id, "text")),
        ("items", WidgetKind::Dropdown, _) => Some((w.id, "options")),
        ("options", _, Some(Role::List)) => Some((w.id, "items")),
        ("value", ..) if *w.prop("value") == Value::Null => Some(crate::script::own_prop(w)).filter(|own| *own != "value").map(|own| (w.id, own)),
        _ => None,
    }
}

/// How `w` looks in `prop`; `None` when that is not a name for it.
pub(crate) fn look(w: &Widget, prop: &str) -> Option<Value> {
    let key = style_key(w, prop)?;
    let shown = if OF_LETTERS.contains(&key) { letters(w) } else { surface(w).filter(|_| key != "opacity").or(Some(w)) };
    if key == "bold" {
        return Some(Value::Bool(shown?.style.font_weight >= 600));
    }
    let style = serde_json::to_value(&shown?.style).ok()?;
    Some(match style.get(key).unwrap_or(&hs_doc::style::left_out(key)) {
        Json::Number(n) => Value::Number(n.as_f64().unwrap_or(0.0)),
        Json::String(t) => Value::Text(t.clone()),
        Json::Bool(b) => Value::Bool(*b),
        _ => Value::Text(String::new()),
    })
}

/// A colour as a script says it: `#ff8800`, or by name. `None` for nothing at all.
fn color(prop: &str, v: &Value) -> Result<Option<Color>> {
    let text = v.as_text().trim().to_ascii_lowercase();
    if ["", "none", "transparent"].contains(&text.as_str()) {
        return Ok(None);
    }
    if let Some((_, rgb)) = COLORS.iter().find(|(name, _)| *name == text) {
        let [_, r, g, b] = rgb.to_be_bytes();
        return Ok(Some(Color::rgb(r, g, b)));
    }
    let known = || COLORS.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ");
    text.parse()
        .map(Some)
        .map_err(|_| EngineError::Refused(format!("`{prop}` needs a colour like #ff8800, or one of {}, not `{}`", known(), v.as_text())))
}

/// Changes how the object `id` looks; `Ok(false)` when `prop` (in small letters) is not a name for that.
pub(crate) fn set_look(s: &mut Session, id: WidgetId, prop: &str, v: &Value) -> Result<bool> {
    let Some((_, w)) = s.stack().find_widget(id) else { return Ok(false) };
    let Some(key) = style_key(w, prop) else { return Ok(false) };
    let shown = match key {
        "opacity" => Some(w),
        _ if OF_LETTERS.contains(&key) => letters(w),
        _ => surface(w),
    };
    let part = shown.map(|p| p.id).ok_or_else(|| EngineError::Refused(format!("`{}` has nothing in it that shows a `{prop}`", w.name)))?;
    let new = match key {
        "fill" | "stroke" | "textColor" => match color(prop, v)? {
            Some(c) => json!(c.to_hex()),
            None if key == "textColor" => return Err(EngineError::Refused(format!("`{prop}` needs a colour, not nothing"))),
            None => Json::Null,
        },
        "textAlign" => json!(v.as_text().trim().to_ascii_lowercase()),
        "font" => json!(v.as_text().trim()),
        "fontWeight" => v.as_number().map_or_else(|| json!(v.as_text()), |n| json!(n)),
        "bold" | "italic" | "underline" => match v.as_text().trim().to_ascii_lowercase().as_str() {
            "true" if key == "bold" => json!(hs_doc::fonts::BOLD),
            "false" if key == "bold" => json!(hs_doc::fonts::REGULAR),
            "true" => json!(true),
            "false" => json!(false),
            other => return Err(EngineError::Refused(format!("`{prop}` is true or false, not `{other}`"))),
        },
        _ => {
            let n = v.as_number().filter(|n| n.is_finite() && *n >= 0.0);
            let n = n.ok_or_else(|| EngineError::Refused(format!("`{prop}` needs a number, not `{}`", v.as_text())))?;
            json!(if key == "opacity" { n.min(1.0) } else { n })
        }
    };
    let tokens = s.stack().tokens.clone();
    let Some(w) = s.stack_mut().find_widget_mut(part) else { return Ok(false) };
    let mut style = serde_json::to_value(&w.style).map_err(|e| EngineError::Refused(e.to_string()))?;
    if let Some(all) = style.as_object_mut() {
        all.insert(if key == "bold" { "fontWeight" } else { key }.into(), new);
        // What is painted over it would hide it.
        let over = match key {
            "fill" => "fills",
            "stroke" => "strokes",
            _ => "",
        };
        all.remove(over);
    }
    w.style = serde_json::from_value(style).map_err(|e| EngineError::Refused(format!("`{prop}` cannot be `{}`: {e}", v.as_text())))?;
    hs_doc::tokens::detach_changed(w, &tokens);
    if key == "fontSize"
        && let Some(whole) = s.stack_mut().find_widget_mut(id)
    {
        make_room(whole);
    }
    Ok(true)
}

/// A control's words and colours put where they show: a style given to a ready-made control as a whole.
pub(crate) fn share_style(w: &mut Widget, style: &mut serde_json::Map<String, Json>) -> Vec<(WidgetId, serde_json::Map<String, Json>)> {
    if w.kind != WidgetKind::Group || w.role.is_none() {
        return Vec::new();
    }
    let (body, words) = (surface(w).map(|p| p.id), letters(w).map(|p| p.id));
    let hint = named(w, "Placeholder").filter(|_| w.role == Some(Role::TextInput)).map(|p| p.id);
    // The hint of an input is written as what is typed in it will be, only fainter.
    let same = ["fontSize", "textAlign", "lineHeight", "font", "fontWeight"].iter().filter_map(|k| Some(((*k).to_string(), style.get(*k)?.clone()))).collect();
    let mut take = |keys: &[&str]| keys.iter().filter_map(|k| Some(((*k).to_string(), style.remove(*k)?))).collect();
    let shared: [(Option<WidgetId>, serde_json::Map<String, Json>); 3] = [
        (body, take(&["fill", "stroke", "strokeWidth", "cornerRadius", "fills", "strokes", "shadows"])),
        (words, take(&["textColor", "fontSize", "textAlign", "lineHeight", "letterSpacing", "font", "fontWeight", "italic", "underline"])),
        (hint, same),
    ];
    shared.into_iter().filter(|(_, mine)| !mine.is_empty()).filter_map(|(part, mine)| Some((part?, mine))).collect()
}
/// Gives the words of a ready-made control the height their letters need, about where they are: a label made for
/// small letters would show larger ones cut off.
pub(crate) fn make_room(w: &mut Widget) {
    if w.kind != WidgetKind::Group || matches!(w.role, None | Some(Role::List | Role::Toggle | Role::Slider)) {
        return;
    }
    for c in w.children.iter_mut().filter(|c| c.kind == WidgetKind::Text) {
        let more = hs_doc::words::height(1, &c.style).ceil() + 2.0 - c.frame.height();
        if more > 0.0 {
            c.frame.y0 -= more / 2.0;
            c.frame.y1 += more / 2.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use hs_doc::WidgetId;
    use serde_json::{Value as Json, json};

    use crate::Session;

    fn made(s: &mut Session, p: Json) -> Json {
        s.execute("widget.prebuilt", &p).unwrap()
    }

    fn code(s: &mut Session, code: &str) -> String {
        let out = s.execute("script.run", &json!({"code": code})).unwrap_or_else(|e| panic!("{code}: {e}"));
        out["output"][0].as_str().unwrap_or_default().to_string()
    }

    fn part<'a>(s: &'a Session, made: &Json, name: &str) -> &'a hs_doc::Widget {
        s.stack().find_widget(WidgetId(made["parts"][name].as_u64().unwrap())).unwrap().1
    }

    #[test]
    fn a_controls_words_and_colours_are_changed_where_they_show() {
        let mut s = Session::untitled();
        let go = made(&mut s, json!({"kind": "button", "name": "Go", "words": "Start"}));
        assert_eq!(code(&mut s, "put the text of button \"Go\""), "Start");
        code(&mut s, "set the text of button \"Go\" to \"Stop\"");
        assert_eq!(part(&s, &go, "Label").prop("text").as_text(), "Stop");
        code(&mut s, "put \"Wait\" into button \"Go\"");
        assert_eq!((part(&s, &go, "Label").prop("text").as_text().as_str(), code(&mut s, "put button \"Go\"").as_str()), ("Wait", "Wait"));
        code(&mut s, "set the fill of button \"Go\" to \"red\"\nset the textColor of button \"Go\" to \"#102030\"\nset the fontSize of \"Go\" to 21");
        assert_eq!(part(&s, &go, "Back").style.fill.map(hs_doc::Color::to_hex).as_deref(), Some("#d93636"));
        let label = &part(&s, &go, "Label").style;
        assert_eq!((label.text_color.to_hex().as_str(), label.font_size), ("#102030", 21.0));
        code(&mut s, "set the fontSize of \"Go\" to 40");
        let label = part(&s, &go, "Label");
        assert!(label.frame.height() >= hs_doc::words::height(1, &label.style) && label.frame.center().y == 18.0, "{:?}", label.frame);
        assert_eq!(code(&mut s, "put the fill of button \"Go\" && the fontSize of button \"Go\""), "#d93636 40");
        for wrong in ["set the fill of button \"Go\" to \"reddish\"", "set the opacity of button \"Go\" to \"much\""] {
            assert!(s.execute("script.run", &json!({"code": wrong})).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_plain_object_has_its_own_look_and_a_new_colour_shows() {
        let mut s = Session::untitled();
        let stops = json!([{"linear": {"angle": 90, "stops": [{"at": 0, "color": "#000000"}, {"at": 1, "color": "#ffffff"}]}}]);
        let sky = s.execute("widget.add", &json!({"kind": "rectangle", "name": "Sky", "style": {"fills": stops}})).unwrap()["id"].as_u64().unwrap();
        s.execute("widget.add", &json!({"kind": "text", "name": "Title"})).unwrap();
        s.execute("widget.add", &json!({"kind": "button", "name": "Old"})).unwrap();
        code(&mut s, "set the color of \"Sky\" to \"navy\"\nset the color of text \"Title\" to \"gold\"\nset the text of button \"Old\" to \"New\"");
        let w = s.stack().find_widget(WidgetId(sky)).unwrap().1;
        assert_eq!((w.style.fill.map(hs_doc::Color::to_hex).as_deref(), w.style.fills.len()), (Some("#1b2a5c"), 0));
        assert_eq!(code(&mut s, "put the textColor of text \"Title\" & the label of button \"Old\""), "#d4a017New");
        code(&mut s, "set the fill of \"Sky\" to \"none\"\nset the opacity of \"Sky\" to 0.5");
        assert_eq!(code(&mut s, "put the fill of \"Sky\" & \"|\" & the opacity of \"Sky\""), "|0.5");
    }

    #[test]
    fn the_choices_of_a_list_can_be_told_by_their_words() {
        let mut s = Session::untitled();
        made(&mut s, json!({"kind": "list", "name": "Fruit"}));
        code(&mut s, "set the items of list \"Fruit\" to \"Apple\" & return & \"Pear\"\nset the selected of list \"Fruit\" to 1");
        assert_eq!(code(&mut s, "put the selectedText of list \"Fruit\""), "Pear");
        code(&mut s, "set the selectedText of list \"Fruit\" to \"apple\"");
        assert_eq!(code(&mut s, "put the selected of list \"Fruit\" & the selectedText of list \"Fruit\""), "0Apple");
        code(&mut s, "set the selectedLine of list \"Fruit\" to 2");
        assert_eq!(code(&mut s, "put \"a\" & return & \"b\" into x\nput line (the selectedLine of list \"Fruit\") of x"), "b");
        code(&mut s, "set the selectedLine of list \"Fruit\" to 0");
        assert_eq!(code(&mut s, "put the selectedLine of list \"Fruit\" & the selectedText of list \"Fruit\" & \"|\""), "0|");
        s.execute("widget.add", &json!({"kind": "dropdown", "name": "Kind"})).unwrap();
        code(&mut s, "set the items of dropdown \"Kind\" to \"Food\" & return & \"Home\"\nset the selectedText of dropdown \"Kind\" to \"Home\"");
        assert_eq!(code(&mut s, "put dropdown \"Kind\" & the value of dropdown \"Kind\""), "Home1");
    }
}
