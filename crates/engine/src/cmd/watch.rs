//! Watches: values kept in sight on the card while a stack is built and tried ([`hs_doc::watch`]).
//!
//! Reading one never changes the stack, and never disturbs it either: a watch on an expression that
//! uses `random` leaves the numbers the stack itself draws as they would have been. A number can
//! have a slider, which sets it through `watch.put`; one drag of it is one undo step.

use hs_doc::watch::{Watch, Watched};
use hs_doc::{Value, WidgetId};
use hs_runtime::script::{self as ast, Line, Stmt};
use serde_json::{Value as Json, json};

use super::CommandSpec;
use super::browse::{find_named, get_property, set_property};
use super::params::{opt_bool, opt_f64, opt_str, opt_u64, parse, req_u64};
use crate::{EngineError, Result, Session, spec};

/// The most characters of a text a watch shows.
const LONGEST: usize = 60;
/// The room a new label is given, in card units; labels are this far apart down the card.
const ROW: f64 = 28.0;
const WIDE: f64 = 170.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "watch.add",
            "Watch",
            "{object: widget id, property} | {global: name} | {source: name} | {expression: \"the left of group \\\"Boat\\\" + 10\"}, with x?, y?: card units (default: beside the object, or the card's top left) (keeps a value in sight on the card in the editor, in Edit and Browse mode; built programs and web pages do not contain watches; returns {index})",
            true,
            add
        ),
        spec!(
            "watch.set",
            "Change watch",
            "{index, x?, y?, slider?: [low, high] | null} (moves a watch's label; a slider sets the number it shows)",
            true,
            set
        ),
        spec!("watch.remove", "Stop watching", "{index?} (without index, every watch)", true, remove),
        spec!(
            "watch.list",
            "Watches",
            "{} (what every watch shows now: [{index, label, value, number?, failed, here: shown on this card, slider?}])",
            false,
            list
        ),
        spec!(
            "watch.put",
            "Set a watched number",
            "{index, value: number, step?: bool} (what a watch's slider does: sets the object's property or the global; step makes it an undo step, as the start of a drag does)",
            false,
            put
        ),
    ]
}

/// What a watch shows at this moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    /// What it is of: `Boat · left`, `score`.
    pub label: String,
    /// The value as it is shown, or why there is none.
    pub text: String,
    /// The value when it is a number.
    pub number: Option<f64>,
    /// There is no value to show: `text` says why.
    pub failed: bool,
    /// It is a number something else does not work out, so a slider can set it.
    pub settable: bool,
}

/// A value on one line: numbers to two decimals, long texts cut, tables and lists counted.
fn shown(v: &Value) -> String {
    match v {
        Value::Null => "nothing".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => crate::script::text_of(&Value::Number((n * 100.0).round() / 100.0)),
        Value::List(items) => format!("{} {}", items.len(), if items.len() == 1 { "item" } else { "items" }),
        Value::Text(t) if t.is_empty() => "(empty)".into(),
        Value::Text(t) => {
            let line = t.split_whitespace().collect::<Vec<_>>().join(" ");
            if line.chars().count() > LONGEST { line.chars().take(LONGEST - 1).chain(['\u{2026}']).collect() } else { line }
        }
    }
}

/// An error without the parts that are about scripts: `no group named "Boat" on this card`.
fn plainly(e: &EngineError) -> String {
    let text = e.to_string();
    let text = text.strip_prefix("refused: ").unwrap_or(&text);
    text.strip_prefix("script line 1: ").unwrap_or(text).to_string()
}

/// What `w` shows now.
pub fn read(s: &Session, w: &Watch) -> Reading {
    let (label, value, free) = match &w.what {
        Watched::Property { object, property } => {
            let widget = s.stack().find_widget(*object).map(|(_, w)| w);
            let name = widget.map(|w| if w.name.is_empty() { object.to_string() } else { w.name.clone() }).unwrap_or_else(|| object.to_string());
            // A formula would work the value out again at once.
            let formula = widget.is_some_and(|w| w.logic.formulas.keys().any(|p| p.eq_ignore_ascii_case(property)));
            (format!("{name} \u{b7} {property}"), get_property(s, *object, property), !formula && !property.eq_ignore_ascii_case("id"))
        }
        Watched::Global { name } => {
            let value = s.globals.get(&name.to_lowercase()).cloned();
            (name.clone(), value.ok_or_else(|| EngineError::Refused("not set yet".into())), true)
        }
        Watched::Source { name } => return source(s, name),
        Watched::Expression { text, .. } => (text.clone(), crate::script::peek(s, text), false),
    };
    match value {
        Ok(v) => {
            let number = if let Value::Number(n) = v { Some(n) } else { v.as_number().filter(|_| matches!(v, Value::Text(_))) };
            Reading { label, text: shown(&v), number, failed: false, settable: free && number.is_some() }
        }
        Err(e) => Reading { label, text: plainly(&e), number: None, failed: true, settable: false },
    }
}

/// How a data source's last refresh went.
fn source(s: &Session, name: &str) -> Reading {
    let known = s.stack().sources.iter().any(|d| d.name.eq_ignore_ascii_case(name));
    let status = s.sources.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, st)| st);
    let (text, failed) = match status {
        _ if !known => ("no data source has this name".to_string(), true),
        None => ("not fetched yet".to_string(), false),
        Some(st) => {
            let ago = format!("{} s ago", (super::data::now() - st.at).max(0.0).round());
            match &st.outcome {
                Ok(rows) => (format!("{rows} rows, {ago}"), false),
                Err(e) if st.stopped() => (format!("stopped after failing {} times: {e}", st.failures), true),
                Err(e) => (format!("failed {ago}: {e}"), true),
            }
        }
    };
    Reading { label: name.to_string(), text, number: None, failed, settable: false }
}

/// The properties of `id` worth watching, each with its value now: what it mainly shows, where it
/// is, its component's properties, then whatever else it keeps.
pub fn properties(s: &Session, id: WidgetId) -> Vec<(String, String)> {
    let Some((_, w)) = s.stack().find_widget(id) else { return Vec::new() };
    let mut names: Vec<String> = Vec::new();
    let main = w.role.and_then(hs_doc::roles::state_prop).unwrap_or_else(|| crate::script::main_prop(w.kind));
    if w.role.is_some() || w.props.contains_key(main) {
        names.push(main.into());
    }
    names.extend(["left", "top", "width", "height", "rotation", "visible"].map(String::from));
    if let Some(c) = w.instance_of.and_then(|c| s.stack().components.get(&c)) {
        names.extend(c.properties.iter().map(|p| p.name.clone()));
    }
    // A path's outline is no use as a label.
    names.extend(w.props.keys().filter(|p| *p != "d").cloned());
    let mut out: Vec<(String, String)> = Vec::new();
    for n in names {
        if !out.iter().any(|(known, _)| known.eq_ignore_ascii_case(&n))
            && let Ok(v) = get_property(s, id, &n)
        {
            out.push((n, shown(&v)));
        }
    }
    out
}

/// The stack's script globals: those its scripts declare and those set so far, in order.
pub fn globals(s: &Session) -> Vec<String> {
    fn declared(lines: &[Line], out: &mut Vec<String>) {
        for l in lines {
            match &l.stmt {
                Stmt::Global(names) => out.extend(names.iter().cloned()),
                Stmt::If { then, otherwise, .. } => {
                    declared(then, out);
                    declared(otherwise, out);
                }
                Stmt::Repeat { body, .. } => declared(body, out),
                _ => {}
            }
        }
    }
    let mut out: Vec<String> = s.globals.keys().cloned().collect();
    let mut look = |script: &str| {
        if let Ok(parsed) = ast::parse(script) {
            parsed.handlers.iter().for_each(|h| declared(&h.body, &mut out));
        }
    };
    let st = s.stack();
    look(&st.logic.script);
    for (logic, widgets) in st.backgrounds.iter().map(|b| (&b.logic, &b.widgets)).chain(st.cards.iter().map(|c| (&c.logic, &c.widgets))) {
        look(&logic.script);
        widgets.iter().for_each(|w| w.walk(&mut |w| look(&w.logic.script)));
    }
    out.sort();
    out.dedup();
    out
}

/// A sensible range for a slider on `w`, whose value is `n` now.
pub fn range(s: &Session, w: &Watch, n: f64) -> [f64; 2] {
    let size = s.stack().card_size;
    let usual = match &w.what {
        Watched::Property { object, property } => match property.to_ascii_lowercase().as_str() {
            "left" | "x" | "width" => [0.0, size.width],
            "top" | "y" | "height" => [0.0, size.height],
            "rotation" => [-180.0, 180.0],
            "value" => {
                let end = |p: &str, d: f64| get_property(s, *object, p).ok().and_then(|v| v.as_number()).unwrap_or(d);
                [end("min", 0.0), end("max", 100.0)]
            }
            _ => [0.0, 100.0],
        },
        _ => [0.0, 100.0],
    };
    // Wide enough for what it is now.
    let (low, high) = (usual[0].min((n * 2.0).floor()), usual[1].max((n * 2.0).ceil()));
    if usual[0] <= n && n <= usual[1] && usual[0] < usual[1] { usual } else { [low, if high > low { high } else { low + 100.0 }] }
}

fn at(cmd: &'static str, s: &Session, p: &Json) -> Result<usize> {
    let i = usize::try_from(req_u64(cmd, p, "index")?).unwrap_or(usize::MAX);
    if i < s.stack().watches.len() { Ok(i) } else { Err(EngineError::NotFound(format!("watch {i}"))) }
}

fn add(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "watch.add";
    let bad = |msg: &str| EngineError::BadParams { cmd: ID, msg: msg.into() };
    let named = |key: &str| -> Result<Option<String>> { Ok(opt_str(ID, p, key)?.map(|t| t.trim().to_string()).filter(|t| !t.is_empty())) };
    let what = match (opt_u64(ID, p, "object")?, named("global")?, named("source")?, named("expression")?) {
        (Some(id), None, None, None) => {
            let object = WidgetId(id);
            s.stack().find_widget(object).ok_or_else(|| EngineError::NotFound(object.to_string()))?;
            Watched::Property { object, property: named("property")?.ok_or_else(|| bad("say which `property` of the object"))? }
        }
        (None, Some(name), None, None) => Watched::Global { name: name.to_lowercase() },
        (None, None, Some(name), None) => Watched::Source { name },
        (None, None, None, Some(text)) => {
            let objects =
                crate::script::mentions_objects(s, &text).map_err(|e| EngineError::Refused(format!("`{text}` does not read: {}", plainly(&e))))?;
            Watched::Expression { text, card: objects.then_some(s.current) }
        }
        _ => return Err(bad("give one of `object` (with `property`), `global`, `source` or `expression`")),
    };
    // Watching something twice shows nothing new.
    if let Some(i) = s.stack().watches.iter().position(|w| w.what == what) {
        return Ok(json!({"index": i, "already": true}));
    }
    let (x, y) = match (opt_f64(ID, p, "x")?, opt_f64(ID, p, "y")?) {
        (Some(x), Some(y)) => (x, y),
        _ => place(s, &what),
    };
    let st = s.stack_mut();
    st.watches.push(Watch { what, x, y, slider: None });
    Ok(json!({"index": st.watches.len() - 1}))
}

/// Where a new label goes: beside its object, or down the left of the card; at the first place that
/// covers neither another label nor (for one beside no object) anything the card shows.
fn place(s: &Session, what: &Watched) -> (f64, f64) {
    let st = s.stack();
    let size = st.card_size;
    let layout = hs_layout::layout_card(st, s.current);
    let label = |x: f64, y: f64| hs_geom::Rect::new(x, y, x + WIDE, y + ROW - 4.0);
    let meets = |a: hs_geom::Rect, b: hs_geom::Rect| a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1;
    let labels: Vec<hs_geom::Rect> = st.watches.iter().filter(|w| w.is_on(st, s.current)).map(|w| label(w.x, w.y)).collect();
    let beside = match what {
        Watched::Property { object, .. } => layout.as_ref().and_then(|l| l.placed(*object)).map(|p| p.bounds()),
        _ => None,
    };
    let inside = |x: f64, y: f64| (x.clamp(0.0, (size.width - WIDE).max(0.0)).round(), y.clamp(0.0, (size.height - ROW).max(0.0)).round());
    let rows = |x: f64, y: f64| (0..40).map(move |i| (x, y + f64::from(i) * ROW));
    if let Some(b) = beside {
        let (x, y) = inside(b.x1 + 8.0, b.y0);
        return rows(x, y).find(|&(x, y)| !labels.iter().any(|l| meets(label(x, y), *l))).unwrap_or((x, y));
    }
    // What fills a good part of the card is its backdrop, not something to keep clear of.
    let shown: Vec<hs_geom::Rect> = layout
        .iter()
        .flat_map(|l| l.placed.iter())
        .filter(|p| p.visible)
        .map(|p| p.bounds())
        .filter(|b| b.width() * b.height() < size.width * size.height * 0.3)
        .collect();
    let free = |x: f64, y: f64| y + ROW <= size.height && !labels.iter().chain(&shown).any(|r| meets(label(x, y), *r));
    let columns = [12.0, size.width - WIDE - 12.0, (size.width - WIDE) / 2.0];
    let spot = columns.iter().flat_map(|x| rows(x.max(0.0), 12.0)).find(|&(x, y)| free(x, y));
    spot.or_else(|| rows(12.0, 12.0).find(|&(x, y)| !labels.iter().any(|l| meets(label(x, y), *l)))).unwrap_or((12.0, 12.0))
}
fn set(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "watch.set";
    let i = at(ID, s, p)?;
    let (x, y) = (opt_f64(ID, p, "x")?, opt_f64(ID, p, "y")?);
    let slider: Option<Option<[f64; 2]>> = p.get("slider").map(|v| parse(ID, "slider", v)).transpose()?;
    if let Some(Some([low, high])) = slider
        && !(low.is_finite() && high.is_finite() && low < high)
    {
        return Err(EngineError::BadParams { cmd: ID, msg: "`slider` goes from a lower number to a higher one".into() });
    }
    if let Some(w) = s.stack_mut().watches.get_mut(i) {
        w.x = x.unwrap_or(w.x);
        w.y = y.unwrap_or(w.y);
        w.slider = slider.unwrap_or(w.slider);
    }
    Ok(Json::Null)
}

fn remove(s: &mut Session, p: &Json) -> Result<Json> {
    if p.get("index").is_none_or(Json::is_null) {
        s.stack_mut().watches.clear();
    } else {
        let i = at("watch.remove", s, p)?;
        s.stack_mut().watches.remove(i);
    }
    Ok(Json::Null)
}

fn list(s: &mut Session, _: &Json) -> Result<Json> {
    let items = s.stack().watches.iter().enumerate().map(|(index, w)| {
        let r = read(s, w);
        let mut v = json!({"index": index, "label": r.label, "value": r.text, "failed": r.failed, "here": w.is_on(s.stack(), s.current)});
        if let Some(n) = r.number {
            v["number"] = json!(n);
        }
        if let Some(range) = w.slider {
            v["slider"] = json!(range);
        }
        v
    });
    Ok(Json::Array(items.collect()))
}

fn put(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "watch.put";
    let i = at(ID, s, p)?;
    let n = opt_f64(ID, p, "value")?.ok_or_else(|| EngineError::BadParams { cmd: ID, msg: "`value` is required".into() })?;
    let Some(w) = s.stack().watches.get(i).cloned() else { return Ok(Json::Null) };
    if !read(s, &w).settable {
        return Err(EngineError::Refused(format!("{} is not a number that can be set", read(s, &w).label)));
    }
    match &w.what {
        Watched::Property { object, property } => {
            if opt_bool(ID, p, "step")?.unwrap_or(false) {
                s.begin_step();
            }
            s.attempt(|s| set_property(s, *object, property, Value::Number(n)))?;
        }
        Watched::Global { name } => {
            s.globals.insert(name.clone(), Value::Number(n));
        }
        _ => {}
    }
    Ok(Json::Null)
}

/// Whether a name in an expression is a widget of the card shown, as a formula reads it.
pub(crate) fn names_a_widget(s: &Session, name: &str) -> bool {
    find_named(s.stack(), s.current, name).is_some()
}

#[cfg(test)]
mod tests {
    use hs_doc::WidgetId;
    use serde_json::{Value, json};

    use crate::Session;

    fn values(s: &mut Session) -> Vec<(String, String)> {
        let list = s.execute("watch.list", &json!({})).unwrap();
        let text = |v: &Value| v.as_str().unwrap().to_string();
        list.as_array().unwrap().iter().map(|w| (text(&w["label"]), text(&w["value"]))).collect()
    }

    fn boat(s: &mut Session) -> u64 {
        s.execute("widget.add", &json!({"kind": "rectangle", "name": "Boat", "x": 100.0, "y": 50.0, "width": 80.0, "height": 40.0})).unwrap()["id"]
            .as_u64()
            .unwrap()
    }

    #[test]
    fn watches_show_properties_globals_and_expressions_live() {
        let mut s = Session::untitled();
        let id = boat(&mut s);
        for what in [
            json!({"object": id, "property": "left"}),
            json!({"global": "Score"}),
            json!({"expression": "the left of rectangle \"Boat\" / 3"}),
            json!({"source": "Weather"}),
        ] {
            s.execute("watch.add", &what).unwrap();
        }
        let shown = values(&mut s);
        assert_eq!(shown[0], ("Boat \u{b7} left".into(), "100".into()));
        assert_eq!(shown[1], ("score".into(), "not set yet".into()));
        assert_eq!(shown[2].1, "33.33");
        assert_eq!(shown[3].1, "no data source has this name");
        // They follow what the stack does, under the object's new name too.
        s.execute("script.run", &json!({"code": "global score\nput 7 into score\nset the left of rectangle \"Boat\" to 243.333"})).unwrap();
        s.execute("widget.set", &json!({"id": id, "name": "Ship"})).unwrap();
        let shown = values(&mut s);
        assert_eq!(shown[0], ("Ship \u{b7} left".into(), "243.33".into()));
        assert_eq!(shown[1].1, "7");
        // One that stops reading says why, in plain words.
        assert_eq!(shown[2].1, "no rectangle named \"Boat\" on this card");
        // A global can be part of an expression.
        s.execute("watch.add", &json!({"expression": "score * 2"})).unwrap();
        assert_eq!(values(&mut s)[4].1, "14");
        // Nonsense is refused; the same watch twice is one.
        assert!(s.execute("watch.add", &json!({"expression": "score * ("})).is_err());
        assert!(s.execute("watch.add", &json!({"object": 999, "property": "left"})).is_err());
        assert!(s.execute("watch.add", &json!({"object": id})).is_err());
        assert_eq!(s.execute("watch.add", &json!({"global": "SCORE"})).unwrap(), json!({"index": 1, "already": true}));
    }

    #[test]
    fn labels_start_beside_their_object_and_not_on_each_other() {
        let mut s = Session::untitled();
        let id = boat(&mut s);
        for property in ["left", "top", "width"] {
            s.execute("watch.add", &json!({"object": id, "property": property})).unwrap();
        }
        let at: Vec<(f64, f64)> = s.stack().watches.iter().map(|w| (w.x, w.y)).collect();
        assert_eq!(at, [(188.0, 50.0), (188.0, 78.0), (188.0, 106.0)]);
        // One beside no object keeps clear of what the card shows: the boat, and a title at the top.
        s.execute("widget.add", &json!({"kind": "text", "x": 10.0, "y": 8.0, "width": 200.0, "height": 30.0})).unwrap();
        let i = s.execute("watch.add", &json!({"global": "score"})).unwrap()["index"].as_u64().unwrap() as usize;
        assert_eq!((s.stack().watches[i].x, s.stack().watches[i].y), (12.0, 96.0));
        s.execute("watch.remove", &json!({"index": i})).unwrap();
        // Deleting the object takes its watches along, and undo brings them back.
        s.execute("widget.delete", &json!({"id": id})).unwrap();
        assert!(s.stack().watches.is_empty());
        assert!(s.undo());
        assert_eq!(s.stack().watches.len(), 3);
    }

    #[test]
    fn a_slider_sets_the_number_in_one_undo_step() {
        let mut s = Session::untitled();
        let id = boat(&mut s);
        s.execute("watch.add", &json!({"object": id, "property": "left"})).unwrap();
        s.execute("watch.add", &json!({"object": id, "property": "name"})).unwrap();
        assert!(s.execute("watch.set", &json!({"index": 0, "slider": [5, 5]})).is_err());
        s.execute("watch.set", &json!({"index": 0, "slider": [0, 400]})).unwrap();
        let left = |s: &Session| s.stack().find_widget(WidgetId(id)).unwrap().1.frame.x0;
        for (n, step) in [(120.0, true), (150.0, false), (180.0, false)] {
            s.execute("watch.put", &json!({"index": 0, "value": n, "step": step})).unwrap();
        }
        assert_eq!(left(&s), 180.0);
        assert!(s.undo());
        assert_eq!(left(&s), 100.0, "the whole drag");
        assert_eq!(s.stack().watches[0].slider, Some([0.0, 400.0]), "and nothing before it");
        assert!(s.redo());
        assert_eq!(left(&s), 180.0);
        // Not what is no number, nor what a formula works out.
        assert!(s.execute("watch.put", &json!({"index": 1, "value": 3})).is_err());
        s.execute("widget.set", &json!({"id": id, "formulas": {"left": "= 40 + 2"}})).unwrap();
        assert_eq!(left(&s), 42.0);
        assert!(s.execute("watch.put", &json!({"index": 0, "value": 3})).is_err());
        // A global is set without touching the stack.
        s.execute("script.run", &json!({"code": "global speed\nput 4 into speed"})).unwrap();
        let i = s.execute("watch.add", &json!({"global": "speed"})).unwrap()["index"].clone();
        s.dirty = false;
        s.execute("watch.put", &json!({"index": i, "value": 9.5})).unwrap();
        assert_eq!((s.globals["speed"].as_number(), s.dirty), (Some(9.5), false));
    }

    #[test]
    fn watching_does_not_disturb_the_stack() {
        let run = |watched: bool| {
            let mut s = Session::untitled();
            s.seed_random(5);
            s.execute("watch.add", &json!({"expression": "random"})).unwrap();
            s.seed_random(5);
            if watched {
                let drawn: f64 = values(&mut s)[0].1.parse().unwrap();
                assert!((0.0..1.0).contains(&drawn));
            }
            s.random()
        };
        assert_eq!(run(true), run(false));
    }

    #[test]
    fn what_people_get_has_no_watches() {
        let mut s = Session::untitled();
        s.execute("watch.add", &json!({"global": "score"})).unwrap();
        assert!(crate::cmd::release::for_release(&s.file).stack.watches.is_empty());
        assert_eq!(s.stack().watches.len(), 1);
    }

    #[test]
    fn the_menus_know_properties_globals_and_ranges() {
        let mut s = Session::untitled();
        let field =
            s.execute("widget.add", &json!({"kind": "field", "name": "F", "props": {"text": "hello\n  there"}})).unwrap()["id"].as_u64().unwrap();
        let props = super::properties(&s, WidgetId(field));
        assert_eq!(props[0], ("text".to_string(), "hello there".to_string()));
        assert_eq!(props.iter().filter(|(p, _)| p == "text").count(), 1);
        s.execute("logic.set", &json!({"target": field, "script": "on mouseUp\n  if 1 then\n    global b, a\n  end if\nend mouseUp"})).unwrap();
        assert_eq!(super::globals(&s), ["a", "b"]);
        s.execute("watch.add", &json!({"object": field, "property": "left"})).unwrap();
        s.execute("watch.add", &json!({"global": "a"})).unwrap();
        let w = s.stack().watches.clone();
        assert_eq!(super::range(&s, &w[0], 30.0), [0.0, 800.0]);
        assert_eq!(super::range(&s, &w[1], 30.0), [0.0, 100.0]);
        assert_eq!(super::range(&s, &w[1], 240.0), [0.0, 480.0]);
        assert_eq!(super::range(&s, &w[1], -5.0), [-10.0, 100.0]);
    }
}
