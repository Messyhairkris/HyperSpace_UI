//! Widget commands: add, change, delete, select.

use hs_doc::{CardId, Owner, Rect, Stack, Widget, WidgetId, WidgetKind};
use serde_json::{Map, Value, json};

use super::CommandSpec;
use super::params::{opt_bool, opt_f64, opt_str, opt_u64, parse, req_str, req_u64};
use crate::{EngineError, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "widget.add",
            "Add widget",
            "{kind: frame|group|rectangle|ellipse|line|polygon|star|path|text|button|field|checkbox|slider|dropdown|table|image|media|canvas, layer?: \"card\"|\"background\", parent?: container widget id, name?, x?, y?, width?, height?, rotation?: degrees clockwise about its centre, text?: what it says, props?: {..}, and as widget.set takes them: style?, visible?, locked?, layout?, widthSizing?, heightSizing?, pins?, window?, script?, formulas?, rules?} (on the current card or its background; x and y are relative to the parent; a line runs corner to corner of its frame, with props {rising: true} from bottom-left to top-right, and may be 0 wide or high; a polygon has props {sides: 3..60}, a star {points: 3..60, ratio: inner over outer radius}; a path has {d: SVG path data in any units}, drawn scaled so its outline fills the frame, which is the outline's own size unless width and height are given; returns {id}; selects it)",
            true,
            add
        ),
        spec!(
            "widget.set",
            "Change widget",
            "{id, name?, x?, y?, width?, height?, rotation?: degrees clockwise about its centre, text?: what it says, props?: {name: value|null}, card?: card id (props of a background widget for that card only), style?: {fill?, stroke?, strokeWidth?, fills?: [{solid: color} | {linear: {angle: degrees (0 left to right, 90 top to bottom), stops: [{at: 0..1, color}]}}] (more fills over fill, bottom to top), strokes?: [{color, width}] (more strokes over stroke), shadows?: [{color, x, y, blur, spread}] (cast by an object with a fill), cornerRadius?, textColor?, fontSize?, textAlign?: left|center|right, lineHeight?, letterSpacing?, opacity?} (colours as \"#rrggbb\" or \"#rrggbbaa\"), layout?: {mode?: horizontal|vertical, gap?, padding?: {top, right, bottom, left}, mainAlign?: min|center|max|spaceBetween, crossAlign?: min|center|max|stretch, wrap?: bool} | null (a frame places what is in it), widthSizing?: fixed|hug|fill, heightSizing?, visible?, locked?, slot?: bool (a frame or group of a main component that each instance fills with content of its own), pins?: {horizontal?, vertical?: start|end|both|center|scale} (how it follows a frame without Auto Layout, or the card, when that changes size; a part of a group with neither set scales with the group), window?: \"popUp\"|\"dropdown\"|\"side\" or {kind, edge?: left|right|top|bottom (of a side panel), dims?: bool (the card behind it is darker and cannot be used), clickAway?: bool (a click beside it or Esc closes it)} | null (a frame on the card itself that opens over the card with openWindow and closes again; closed, it is not seen: see_card and card.picture show it with `window`), script?, formulas?: {prop: \"= expr\"|null}, rules?: [Rule]}",
            true,
            set
        ),
        spec!("widget.delete", "Delete widgets", "{id} or {ids?: [widget id] (default the selection)}", true, delete),
        spec!(
            "widget.copy",
            "Copy widgets",
            "{ids?: [widget id] (default the selection)} (returns {kind: \"hyperspace/widgets\", widgets: [..]} with card-space frames, for widget.paste)",
            false,
            copy
        ),
        spec!(
            "widget.paste",
            "Paste widgets",
            "{widgets: [Widget] (from widget.copy), layer?: \"card\"|\"background\"} (onto the current card with fresh ids, stepped 16 while they would sit exactly on a widget; selects them; returns {ids})",
            true,
            paste
        ),
        spec!("widget.select", "Select widgets", "{ids: [widget id]} (Edit mode selection; unknown ids are dropped)", false, select),
        spec!(
            "widget.duplicate",
            "Duplicate widgets",
            "{ids?: [widget id] (default the selection), dx?: 16, dy?: 16} (each copy goes right after its original, offset; the copies are selected; returns {ids})",
            true,
            duplicate
        ),
        spec!(
            "widget.reparent",
            "Move into frame",
            "{id, parent: frame or group id | null (the top of its layer), x?, y? (card coordinates of its new top-left, as layout reports it: it moves by the difference; default where it is), index?} (keeps it on its own layer and its look: inside or out of a turned frame its rotation changes so it shows as turned as before; a frame with Auto Layout places it itself)",
            true,
            reparent
        ),
        spec!("widget.nudge", "Move widgets", "{ids?: [widget id] (default the selection), dx, dy} (one undo step for all of them)", true, nudge),
        spec!(
            "widget.scale",
            "Scale in proportion",
            "{id, by: 0.01..=100, x?, y? (its new top left corner, as in widget.set; default where it is)} (that many times as big with everything about it: what it holds, letters, corners, outlines and shadows; widget.set's width and height change only its box and what it holds)",
            true,
            scale
        ),
        spec!(
            "widget.arrange",
            "Arrange widget",
            "{id, to: \"front\"|\"back\"|\"forward\"|\"backward\"} (paint order among its siblings; front is drawn last)",
            true,
            arrange
        ),
    ]
}

/// `ids` from params, or the selection; refuses an empty result.
pub(crate) fn ids_or_selection(cmd: &'static str, s: &Session, p: &Value) -> Result<Vec<WidgetId>> {
    let ids: Vec<WidgetId> = match p.get("ids") {
        Some(v) if !v.is_null() => parse::<Vec<u64>>(cmd, "ids", v)?.into_iter().map(WidgetId).collect(),
        _ => s.selection.clone(),
    };
    if ids.is_empty() {
        return Err(EngineError::BadParams { cmd, msg: "no widgets: give `ids` or select some".into() });
    }
    for id in &ids {
        if s.stack().find_widget(*id).is_none() {
            return Err(EngineError::NotFound(id.to_string()));
        }
    }
    Ok(ids)
}

fn duplicate(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.duplicate";
    let ids = ids_or_selection(ID, s, p)?;
    let dx = opt_f64(ID, p, "dx")?.unwrap_or(16.0);
    let dy = opt_f64(ID, p, "dy")?.unwrap_or(16.0);
    let st = s.stack_mut();
    let mut copies = Vec::new();
    for id in ids {
        let Some((_, original)) = st.find_widget(id) else { continue };
        let original = original.clone();
        let mut copy = original.copy_with_new_ids(&mut || WidgetId(st.alloc_id()));
        copy.frame = copy.frame + hs_geom::Vec2::new(dx, dy);
        copy.name = format!("{} copy", original.name);
        let (list, at) = st.locate_widget_mut(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
        copies.push(copy.id);
        list.insert(at + 1, copy);
    }
    s.selection = copies.clone();
    Ok(json!({"ids": copies.iter().map(|w| w.0).collect::<Vec<_>>()}))
}

fn nudge(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.nudge";
    let ids = ids_or_selection(ID, s, p)?;
    let dx = opt_f64(ID, p, "dx")?.unwrap_or(0.0);
    let dy = opt_f64(ID, p, "dy")?.unwrap_or(0.0);
    for id in ids {
        if let Some(w) = s.stack_mut().find_widget_mut(id)
            && !w.locked
        {
            w.frame = w.frame + hs_geom::Vec2::new(dx, dy);
        }
    }
    Ok(Value::Null)
}

fn arrange(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.arrange";
    let id = WidgetId(req_u64(ID, p, "id")?);
    let to = req_str(ID, p, "to")?.to_string();
    let (list, at) = s.stack_mut().locate_widget_mut(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    let last = list.len() - 1;
    let target = match to.as_str() {
        "front" => last,
        "back" => 0,
        "forward" => (at + 1).min(last),
        "backward" => at.saturating_sub(1),
        other => return Err(EngineError::BadParams { cmd: ID, msg: format!("`to` must be front, back, forward or backward, not `{other}`") }),
    };
    let w = list.remove(at);
    list.insert(target, w);
    Ok(json!({"index": target}))
}

fn kind_from(cmd: &'static str, word: &str) -> Result<WidgetKind> {
    parse(cmd, "kind", &Value::String(word.to_string()))
}

/// The size a new widget of `kind` gets.
fn default_size(kind: WidgetKind) -> (f64, f64) {
    match kind {
        WidgetKind::Button => (120.0, 32.0),
        WidgetKind::Field | WidgetKind::Dropdown => (200.0, 28.0),
        WidgetKind::Text | WidgetKind::Checkbox => (160.0, 24.0),
        WidgetKind::Slider => (200.0, 24.0),
        WidgetKind::Table => (360.0, 200.0),
        WidgetKind::Chart => (360.0, 220.0),
        WidgetKind::Canvas => (320.0, 240.0),
        WidgetKind::Line => (160.0, 0.0),
        WidgetKind::Polygon | WidgetKind::Star => (120.0, 120.0),
        WidgetKind::Path => (160.0, 45.0),
        WidgetKind::Frame | WidgetKind::Group | WidgetKind::Rectangle | WidgetKind::Ellipse | WidgetKind::Image | WidgetKind::Media => (160.0, 120.0),
    }
}

fn add(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.add";
    let kind = kind_from(ID, req_str(ID, p, "kind")?)?;
    let card = s.stack().card(s.current).ok_or_else(|| EngineError::NotFound(s.current.to_string()))?;
    let owner = match opt_str(ID, p, "layer")? {
        None | Some("card") => Owner::Card(card.id),
        Some("background") => Owner::Background(card.background),
        Some(other) => return Err(EngineError::BadParams { cmd: ID, msg: format!("`layer` must be card or background, not `{other}`") }),
    };
    // A path given its outline is as big as the outline unless told otherwise.
    let drawn = p.pointer("/props/d").and_then(Value::as_str).filter(|_| kind == WidgetKind::Path);
    let (dw, dh) = drawn
        .and_then(|d| hs_geom::BezPath::from_svg(d).ok())
        .and_then(|path| hs_doc::shape::bounds(&path))
        .map_or_else(|| super::screen::big_enough(s.stack(), kind, default_size(kind)), |b| (b.width(), b.height()));
    let parent = opt_u64(ID, p, "parent")?.map(WidgetId);
    // Without a position, a new top-level widget cascades from (40, 40) past the ones already
    // sitting on that diagonal, so it never lands exactly on top of the last one added.
    let taken: Vec<hs_geom::Point> = if parent.is_none() {
        s.stack().widgets(owner).map(|l| l.iter().map(|w| w.frame.origin()).collect()).unwrap_or_default()
    } else {
        Vec::new()
    };
    let mut step = 0.0;
    while step < 400.0 && taken.contains(&hs_geom::Point::new(40.0 + step, 40.0 + step)) {
        step += 16.0;
    }
    let (x, y) = (opt_f64(ID, p, "x")?.unwrap_or(40.0 + step), opt_f64(ID, p, "y")?.unwrap_or(40.0 + step));
    let min = kind.min_side();
    let (w, h) = (opt_f64(ID, p, "width")?.unwrap_or(dw).max(min), opt_f64(ID, p, "height")?.unwrap_or(dh).max(min));
    let id = WidgetId(s.stack_mut().alloc_id());
    let name = opt_str(ID, p, "name")?.map_or_else(|| format!("{} {}", kind_label(kind), id.0), str::to_string);
    let mut widget = Widget::new(id, kind, name, Rect::new(x, y, x + w, y + h));
    widget.rotation = rotation(ID, p)?.unwrap_or(0.0);
    if let Some(props) = p.get("props") {
        merge_props(ID, &mut widget, props)?;
    }
    if let Some(words) = p.get("text").filter(|v| !v.is_null()) {
        merge_props(ID, &mut widget, &json!({"text": words}))?;
    }
    put_into(s.stack_mut(), owner, parent, widget)?;
    set_rest(s, id, p)?;
    s.selection = vec![id];
    Ok(json!({"id": id.0}))
}

/// Puts a new object into the frame or group `parent`, or without one on the card or background itself.
pub(crate) fn put_into(st: &mut Stack, owner: Owner, parent: Option<WidgetId>, w: Widget) -> Result<()> {
    let Some(pid) = parent else {
        st.widgets_mut(owner).ok_or_else(|| EngineError::NotFound("layer".into()))?.push(w);
        return Ok(());
    };
    let container = st.find_widget_mut(pid).ok_or_else(|| EngineError::NotFound(pid.to_string()))?;
    if !container.kind.is_container() {
        return Err(EngineError::Refused(format!("{pid} is a {:?}, not a frame or group", container.kind)));
    }
    takes_content(container)?;
    container.children.push(w);
    Ok(())
}

/// What `widget.set` takes and a command that makes an object takes as well, done to the new one.
pub(crate) fn set_rest(s: &mut Session, id: WidgetId, p: &Value) -> Result<()> {
    const REST: [&str; 11] = ["style", "visible", "locked", "layout", "widthSizing", "heightSizing", "pins", "window", "script", "formulas", "rules"];
    let mut rest: Map<String, Value> =
        REST.iter().filter_map(|k| p.get(*k).filter(|v| !v.is_null()).map(|v| ((*k).to_string(), v.clone()))).collect();
    if rest.is_empty() {
        return Ok(());
    }
    rest.insert("id".into(), json!(id.0));
    set(s, &Value::Object(rest)).map(|_| ())
}

/// `rotation` from params, in degrees, kept between -180 and 180; refused when not a finite number.
fn rotation(cmd: &'static str, p: &Value) -> Result<Option<f64>> {
    match opt_f64(cmd, p, "rotation")? {
        Some(d) if !d.is_finite() => Err(EngineError::BadParams { cmd, msg: "`rotation` must be a number of degrees".into() }),
        other => Ok(other.map(hs_doc::normal_degrees)),
    }
}

fn kind_label(kind: WidgetKind) -> String {
    let word = serde_json::to_value(kind).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
    let mut chars = word.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

pub(crate) fn merge_props(cmd: &'static str, w: &mut Widget, props: &Value) -> Result<()> {
    let Value::Object(map) = props else { return Err(EngineError::BadParams { cmd, msg: "`props` must be an object".into() }) };
    for (k, v) in map {
        // It would be kept and never seen.
        if STYLE.contains(&k.as_str()) {
            return Err(EngineError::BadParams { cmd, msg: format!("`{k}` is how it looks: it goes into `style`, not `props`") });
        }
        // The words of a ready-made control are in one of its parts.
        let (id, own) = crate::looks::kept(w, &k.to_ascii_lowercase()).unwrap_or((w.id, k));
        let own = own.to_string();
        let new: Option<hs_doc::Value> = if v.is_null() { None } else { Some(parse(cmd, k, v)?) };
        w.walk_mut(&mut |part| {
            if part.id == id {
                match &new {
                    None => part.props.remove(&own),
                    Some(new) => part.props.insert(own.clone(), new.clone()),
                };
            }
        });
    }
    Ok(())
}

/// Lays `style` over that of `w`; for a ready-made control over that of its parts, where it shows.
fn restyle(cmd: &'static str, w: &mut Widget, style: &Value) -> Result<()> {
    let mut own = style.clone();
    let shared = own.as_object_mut().map(|own| crate::looks::share_style(w, own)).unwrap_or_default();
    w.style = patched(cmd, ("style", STYLE), &w.style, &own)?;
    let mut done = Ok(());
    for (id, mine) in shared {
        let mine = Value::Object(mine);
        w.walk_mut(&mut |part| {
            if part.id == id && done.is_ok() {
                done = patched(cmd, ("style", STYLE), &part.style, &mine).map(|new| part.style = new);
            }
        });
    }
    crate::looks::make_room(w);
    done
}

/// Overlays the keys of `patch` on `T`'s JSON form.
/// What a style and a layout are made of. Another name is refused: it would be passed over in silence.
const STYLE: &[&str] = &[
    "fill",
    "stroke",
    "strokeWidth",
    "cornerRadius",
    "textColor",
    "fontSize",
    "textAlign",
    "opacity",
    "fills",
    "strokes",
    "shadows",
    "lineHeight",
    "letterSpacing",
    "spans",
    "font",
    "fontWeight",
    "italic",
    "underline",
];
const LAYOUT: &[&str] = &["mode", "gap", "padding", "mainAlign", "crossAlign", "wrap"];

fn patched<T: serde::Serialize + serde::de::DeserializeOwned>(
    cmd: &'static str,
    (name, known): (&str, &[&str]),
    base: &T,
    patch: &Value,
) -> Result<T> {
    let Value::Object(patch) = patch else { return Err(EngineError::BadParams { cmd, msg: format!("`{name}` must be an object") }) };
    if let Some(key) = patch.keys().find(|k| !known.contains(&k.as_str())) {
        return Err(EngineError::BadParams { cmd, msg: format!("`{name}` has no `{key}`: it has {}", known.join(", ")) });
    }
    let mut v = serde_json::to_value(base).map_err(|e| EngineError::Refused(e.to_string()))?;
    let obj: &mut Map<String, Value> = v.as_object_mut().ok_or_else(|| EngineError::Refused(format!("{name} is not an object")))?;
    for (k, val) in patch {
        obj.insert(k.clone(), val.clone());
    }
    parse(cmd, name, &v)
}

fn set(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.set";
    let id = WidgetId(req_u64(ID, p, "id")?);
    let for_card = opt_u64(ID, p, "card")?.map(CardId);
    let (owner, _) = s.stack().find_widget(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    let turn = rotation(ID, p)?;
    if let Some(card) = for_card {
        if !matches!(owner, Owner::Background(_)) {
            return Err(EngineError::BadParams { cmd: ID, msg: "`card` applies only to background widgets".into() });
        }
        let Some(Value::Object(props)) = p.get("props") else {
            return Err(EngineError::BadParams { cmd: ID, msg: "`card` needs `props`".into() });
        };
        let c = s.stack_mut().card_mut(card).ok_or_else(|| EngineError::NotFound(card.to_string()))?;
        let over = c.overrides.entry(id).or_default();
        for (k, v) in props {
            if v.is_null() {
                over.remove(k);
            } else {
                over.insert(k.clone(), parse(ID, k, v)?);
            }
        }
        c.overrides.retain(|_, m| !m.is_empty());
        return Ok(Value::Null);
    }
    if ["script", "formulas", "rules"].iter().any(|k| p.get(*k).is_some_and(|v| !v.is_null())) {
        super::switch::own_logic(s.stack(), id)?;
    }
    let agent = s.is_agent();
    // A slot that instances have filled stays one: their content would go with it.
    if opt_bool(ID, p, "slot")? == Some(false)
        && let Some(holder) = filled_slot(s, id)
    {
        return Err(EngineError::Refused(format!("{holder} has content of its own in this slot: take it out first")));
    }
    // A style or layout value set by hand lets go of the token it was bound to.
    let tokens = (p.get("style").is_some() || p.get("layout").is_some()).then(|| s.stack().tokens.clone());
    let w = s.stack_mut().find_widget_mut(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    if let Some(name) = opt_str(ID, p, "name")? {
        w.name = name.to_string();
    }
    let f = w.frame;
    let x = opt_f64(ID, p, "x")?.unwrap_or(f.x0);
    let y = opt_f64(ID, p, "y")?.unwrap_or(f.y0);
    let width = opt_f64(ID, p, "width")?.unwrap_or(f.width()).max(w.kind.min_side());
    let height = opt_f64(ID, p, "height")?.unwrap_or(f.height()).max(w.kind.min_side());
    w.frame = Rect::new(x, y, x + width, y + height);
    // What it holds goes with it.
    hs_doc::pins::follow(w, hs_geom::Size::new(f.width(), f.height()));
    if let Some(pins) = p.get("pins") {
        w.pins = parse(ID, "pins", pins)?;
    }
    if let Some(turn) = turn {
        w.rotation = turn;
    }
    if let Some(props) = p.get("props") {
        merge_props(ID, w, props)?;
    }
    if let Some(words) = p.get("text").filter(|v| !v.is_null()) {
        merge_props(ID, w, &json!({"text": words}))?;
    }
    if let Some(style) = p.get("style") {
        restyle(ID, w, style)?;
    }
    match p.get("layout") {
        None => {}
        Some(Value::Null) => w.layout = None,
        Some(v) => w.layout = Some(patched(ID, ("layout", LAYOUT), &w.layout.unwrap_or_default(), v)?),
    }
    if let Some(tokens) = &tokens {
        w.walk_mut(&mut |w| hs_doc::tokens::detach_changed(w, tokens));
    }
    if let Some(v) = p.get("widthSizing") {
        w.width_sizing = parse(ID, "widthSizing", v)?;
    }
    if let Some(v) = p.get("heightSizing") {
        w.height_sizing = parse(ID, "heightSizing", v)?;
    }
    if let Some(v) = opt_bool(ID, p, "visible")? {
        w.visible = v;
    }
    if let Some(v) = opt_bool(ID, p, "locked")? {
        w.locked = v;
    }
    if let Some(v) = opt_bool(ID, p, "slot")? {
        if v && !w.kind.is_container() {
            return Err(EngineError::Refused(format!("only a frame or group can be a slot, not a {:?}", w.kind)));
        }
        w.slot = v;
    }
    if let Some(script) = opt_str(ID, p, "script")? {
        w.logic.script = script.to_string();
    }
    if let Some(formulas) = p.get("formulas") {
        let Value::Object(map) = formulas else { return Err(EngineError::BadParams { cmd: ID, msg: "`formulas` must be an object".into() }) };
        for (prop, src) in map {
            match src {
                Value::Null => {
                    w.logic.formulas.remove(prop);
                }
                Value::String(src) => {
                    w.logic.formulas.insert(prop.clone(), src.clone());
                }
                _ => return Err(EngineError::BadParams { cmd: ID, msg: format!("formula for `{prop}` must be a string or null") }),
            }
        }
    }
    if let Some(rules) = p.get("rules") {
        let mut rules: Vec<hs_doc::Rule> = parse(ID, "rules", rules)?;
        if agent {
            super::browse::propose(&w.logic.rules, &mut rules);
        }
        w.logic.rules = rules;
    }
    if let Some(window) = p.get("window") {
        super::windows::make(ID, s, id, window)?;
    }
    Ok(Value::Null)
}

fn scale(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.scale";
    let id = WidgetId(req_u64(ID, p, "id")?);
    let by = opt_f64(ID, p, "by")?.filter(|by| (0.01..=100.0).contains(by));
    let by = by.ok_or_else(|| EngineError::BadParams { cmd: ID, msg: "`by` is a number from 0.01 to 100".into() })?;
    let (x, y) = (opt_f64(ID, p, "x")?, opt_f64(ID, p, "y")?);
    let tokens = s.stack().tokens.clone();
    let w = s.stack_mut().find_widget_mut(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    // No smaller than it can be, a line's missing height aside.
    let least = [w.frame.width(), w.frame.height()].into_iter().filter(|side| *side > 0.0).map(|side| w.kind.min_side() / side).fold(0.0, f64::max);
    hs_doc::pins::enlarge(w, by.max(least));
    let at = w.frame.origin();
    w.frame = w.frame + hs_geom::Vec2::new(x.unwrap_or(at.x) - at.x, y.unwrap_or(at.y) - at.y);
    // A size that is no longer its token's lets go of it.
    w.walk_mut(&mut |w| hs_doc::tokens::detach_changed(w, &tokens));
    Ok(Value::Null)
}

fn delete(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.delete";
    let ids = match opt_u64(ID, p, "id")? {
        Some(id) => vec![WidgetId(id)],
        None => ids_or_selection(ID, s, p)?,
    };
    let st = s.stack_mut();
    for id in &ids {
        let removed =
            st.cards.iter_mut().map(|c| &mut c.widgets).chain(st.backgrounds.iter_mut().map(|b| &mut b.widgets)).any(|list| remove_from(list, *id));
        // An id inside an already deleted container is gone with it.
        if !removed && ids.len() == 1 {
            return Err(EngineError::NotFound(id.to_string()));
        }
        for c in &mut st.cards {
            c.overrides.remove(id);
        }
    }
    s.selection.retain(|id| !ids.contains(id));
    Ok(Value::Null)
}

/// The name of an instance whose copy of the main's widget `id` holds content of its own.
fn filled_slot(s: &Session, id: WidgetId) -> Option<String> {
    let st = s.stack();
    let lists = st.backgrounds.iter().map(|b| &b.widgets).chain(st.cards.iter().map(|c| &c.widgets));
    let mut found = None;
    for list in lists {
        for top in list {
            top.walk(&mut |w| {
                if found.is_none() && w.master == Some(id) && w.children.iter().any(|c| c.master.is_none()) {
                    found = Some(top.name.clone());
                }
            });
        }
    }
    found
}

/// Refuses a part of an instance as a new parent unless it is a slot: its component rebuilds the
/// rest, and what went in would vanish.
fn takes_content(w: &hs_doc::Widget) -> Result<()> {
    if w.master.is_some() && !w.slot {
        return Err(EngineError::Refused(format!("`{}` is part of an instance: only a slot takes content of its own", w.name)));
    }
    Ok(())
}

/// The container a widget sits in (`None`: the top of its card or background).
pub fn parent_of(s: &Session, id: WidgetId) -> Option<WidgetId> {
    let (owner, _) = s.stack().find_widget(id)?;
    let path = s.stack().widget_path(owner, id)?;
    path.len().checked_sub(2).and_then(|i| path.get(i).copied())
}

fn reparent(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.reparent";
    let id = WidgetId(req_u64(ID, p, "id")?);
    let parent = match p.get("parent") {
        None | Some(Value::Null) => None,
        Some(_) => Some(WidgetId(req_u64(ID, p, "parent")?)),
    };
    let (owner, w) = s.stack().find_widget(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    if let Some(pid) = parent {
        let (powner, pw) = s.stack().find_widget(pid).ok_or_else(|| EngineError::NotFound(pid.to_string()))?;
        if !pw.kind.is_container() {
            return Err(EngineError::Refused(format!("{pid} is a {:?}, not a frame or group", pw.kind)));
        }
        takes_content(pw)?;
        if powner != owner {
            return Err(EngineError::Refused("a widget stays on its own layer (card or background)".into()));
        }
        if w.find(pid).is_some() {
            return Err(EngineError::Refused("a widget cannot go inside itself".into()));
        }
    }
    let layout = hs_layout::layout_card(s.stack(), s.current);
    // Where it shows now, moved by the difference between x, y and its laid-out corner; then the
    // frame and rotation that show it just so inside the new parent.
    let (frame, rotation) = match layout.as_ref().and_then(|l| l.placed(id)) {
        Some(here) => {
            let mut there = here.clone();
            let shift =
                hs_geom::Vec2::new(opt_f64(ID, p, "x")?.map_or(0.0, |x| x - here.rect.x0), opt_f64(ID, p, "y")?.map_or(0.0, |y| y - here.rect.y0));
            there.transform = hs_geom::Affine::translate(shift) * here.transform;
            hs_layout::frame_in(&there, parent.and_then(|pid| layout.as_ref().and_then(|l| l.placed(pid))))
        }
        None => (w.frame, w.rotation),
    };
    let st = s.stack_mut();
    let (list, at) = st.locate_widget_mut(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    let mut moved = list.remove(at);
    moved.frame = frame;
    moved.rotation = rotation;
    let dest = match parent {
        Some(pid) => &mut st.find_widget_mut(pid).ok_or_else(|| EngineError::NotFound(pid.to_string()))?.children,
        None => st.widgets_mut(owner).ok_or_else(|| EngineError::NotFound("layer".into()))?,
    };
    let index = opt_u64(ID, p, "index")?.map_or(dest.len(), |i| (i as usize).min(dest.len()));
    dest.insert(index, moved);
    s.selection = vec![id];
    Ok(Value::Null)
}

/// What `widget.copy` returns and `widget.paste` takes; also the system clipboard's text.
pub const CLIPBOARD_TAG: &str = "hyperspace/widgets";

fn copy(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.copy";
    let ids = ids_or_selection(ID, s, p)?;
    // A widget inside another copied widget travels with it, not twice.
    let widgets: Vec<&Widget> = ids
        .iter()
        .filter(|id| !ids.iter().any(|other| other != *id && s.stack().find_widget(*other).is_some_and(|(_, w)| w.find(**id).is_some())))
        .filter_map(|id| s.stack().find_widget(*id).map(|(_, w)| w))
        .collect();
    let layout = hs_layout::layout_card(s.stack(), s.current);
    let mut placed = Vec::new();
    for w in widgets {
        let mut w = w.clone();
        // Children store parent-relative frames; a copied child lands at its place on the card,
        // as turned as it shows there.
        if let Some(here) = layout.as_ref().and_then(|l| l.placed(w.id)) {
            (w.frame, w.rotation) = hs_layout::frame_in(here, None);
        }
        placed.push(w);
    }
    Ok(json!({"kind": CLIPBOARD_TAG, "widgets": placed}))
}

fn paste(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.paste";
    let widgets: Vec<Widget> = match p.get("widgets") {
        Some(v) => parse(ID, "widgets", v)?,
        None => return Err(EngineError::BadParams { cmd: ID, msg: "`widgets` is required (from widget.copy)".into() }),
    };
    let card = s.stack().card(s.current).ok_or_else(|| EngineError::NotFound(s.current.to_string()))?;
    let owner = match opt_str(ID, p, "layer")? {
        None | Some("card") => Owner::Card(card.id),
        Some("background") => Owner::Background(card.background),
        Some(other) => return Err(EngineError::BadParams { cmd: ID, msg: format!("`layer` must be card or background, not `{other}`") }),
    };
    let st = s.stack_mut();
    let existing: Vec<Rect> = st.widgets(owner).map(|l| l.iter().map(|w| w.frame).collect()).unwrap_or_default();
    // Pasting where the originals still are steps the copies down and right, as duplicate does.
    let mut step = 0.0;
    while step < 320.0 && widgets.iter().any(|w| existing.contains(&(w.frame + hs_geom::Vec2::new(step, step)))) {
        step += 16.0;
    }
    let mut ids = Vec::new();
    let mut fresh = Vec::new();
    for w in &widgets {
        let mut copy = w.copy_with_new_ids(&mut || WidgetId(st.alloc_id()));
        copy.frame = copy.frame + hs_geom::Vec2::new(step, step);
        ids.push(copy.id);
        fresh.push(copy);
    }
    st.widgets_mut(owner).ok_or_else(|| EngineError::NotFound("layer".into()))?.extend(fresh);
    s.selection = ids.clone();
    Ok(json!({"ids": ids.iter().map(|w| w.0).collect::<Vec<_>>()}))
}

/// Removes `id` from `list` or any descendant list.
fn remove_from(list: &mut Vec<Widget>, id: WidgetId) -> bool {
    if let Some(i) = list.iter().position(|w| w.id == id) {
        list.remove(i);
        return true;
    }
    list.iter_mut().any(|w| remove_from(&mut w.children, id))
}

fn select(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.select";
    let ids: Vec<u64> = match p.get("ids") {
        Some(v) => parse(ID, "ids", v)?,
        None => return Err(EngineError::BadParams { cmd: ID, msg: "`ids` is required".into() }),
    };
    s.selection = ids.into_iter().map(WidgetId).filter(|id| s.stack().find_widget(*id).is_some()).collect();
    Ok(json!({"selected": s.selection.iter().map(|w| w.0).collect::<Vec<_>>()}))
}

#[cfg(test)]
mod tests {
    use hs_doc::{Value as DocValue, WidgetId};
    use serde_json::json;

    use crate::Session;

    #[test]
    fn add_set_delete_widget() {
        let mut s = Session::untitled();
        let id = s.execute("widget.add", &json!({"kind": "button", "x": 10, "y": 20, "props": {"label": "Go"}})).unwrap()["id"].as_u64().unwrap();
        assert_eq!(s.selection, vec![WidgetId(id)]);
        let (_, w) = s.stack().find_widget(WidgetId(id)).unwrap();
        assert_eq!((w.name.as_str(), w.frame.x0, w.frame.width()), (format!("Button {id}").as_str(), 10.0, 120.0));
        assert_eq!(w.prop("label"), &DocValue::from("Go"));

        s.execute("widget.set", &json!({"id": id, "width": 200, "style": {"fill": "#ff0000"}, "formulas": {"label": "= clicks + 1"}})).unwrap();
        let (_, w) = s.stack().find_widget(WidgetId(id)).unwrap();
        assert_eq!(w.frame.width(), 200.0);
        assert_eq!(w.style.fill.map(|c| c.to_hex()), Some("#ff0000".into()));
        assert_eq!(w.logic.formulas["label"], "= clicks + 1");
        assert!(s.execute("widget.set", &json!({"id": id, "style": {"fill": "red"}})).is_err());
        let e = s.execute("widget.set", &json!({"id": id, "style": {"colour": "#ff0000"}})).unwrap_err().to_string();
        assert!(e.contains("`style` has no `colour`: it has fill"), "{e}");

        s.execute("widget.delete", &json!({"id": id})).unwrap();
        assert!(s.stack().find_widget(WidgetId(id)).is_none());
        assert!(s.selection.is_empty());
    }

    #[test]
    fn a_line_may_be_zero_high_and_turns_with_rising() {
        let mut s = Session::untitled();
        let id = s.execute("widget.add", &json!({"kind": "text", "style": {"fontSize": 30}})).unwrap()["id"].as_u64().unwrap();
        assert!((s.stack().find_widget(WidgetId(id)).unwrap().1.style.font_size - 30.0).abs() < 1e-9);
        let id = s.execute("widget.add", &json!({"kind": "line", "x": 10, "y": 50})).unwrap()["id"].as_u64().unwrap();
        let (_, w) = s.stack().find_widget(WidgetId(id)).unwrap();
        assert_eq!((w.frame.width(), w.frame.height()), (160.0, 0.0), "a horizontal line by default");
        assert_eq!(w.prop("rising"), &DocValue::Bool(false));
        assert_eq!((w.style.stroke.is_some(), w.style.stroke_width, w.style.fill), (true, 2.0, None));
        s.execute("widget.set", &json!({"id": id, "width": 0, "height": 80, "props": {"rising": true}})).unwrap();
        let (_, w) = s.stack().find_widget(WidgetId(id)).unwrap();
        assert_eq!((w.frame.width(), w.frame.height()), (0.0, 80.0), "now vertical");
        // Other kinds still keep at least 1.
        let r = s.execute("widget.add", &json!({"kind": "rectangle", "width": 0, "height": 0})).unwrap()["id"].as_u64().unwrap();
        let (_, w) = s.stack().find_widget(WidgetId(r)).unwrap();
        assert_eq!((w.frame.width(), w.frame.height()), (1.0, 1.0));
    }

    #[test]
    fn duplicate_nudge_arrange() {
        let mut s = Session::untitled();
        let a = s.execute("widget.add", &json!({"kind": "button", "x": 10, "y": 10})).unwrap()["id"].as_u64().unwrap();
        let b = s.execute("widget.add", &json!({"kind": "field"})).unwrap()["id"].as_u64().unwrap();
        s.execute("widget.select", &json!({"ids": [a]})).unwrap();
        let copies = s.execute("widget.duplicate", &json!({})).unwrap()["ids"].clone();
        let c = copies[0].as_u64().unwrap();
        let order = |s: &Session| s.stack().cards[0].widgets.iter().map(|w| w.id.0).collect::<Vec<_>>();
        assert_eq!(order(&s), vec![a, c, b]);
        assert_eq!(s.selection, vec![WidgetId(c)]);
        assert_eq!(s.stack().find_widget(WidgetId(c)).unwrap().1.frame.x0, 26.0);

        s.execute("widget.nudge", &json!({"ids": [a, b], "dx": 5, "dy": -2})).unwrap();
        assert_eq!(s.stack().find_widget(WidgetId(a)).unwrap().1.frame.origin(), hs_doc::Point::new(15.0, 8.0));
        assert!(s.undo());
        assert_eq!(s.stack().find_widget(WidgetId(a)).unwrap().1.frame.x0, 10.0);

        s.execute("widget.arrange", &json!({"id": a, "to": "front"})).unwrap();
        assert_eq!(order(&s), vec![c, b, a]);
        s.execute("widget.arrange", &json!({"id": a, "to": "backward"})).unwrap();
        assert_eq!(order(&s), vec![c, a, b]);
        assert!(s.execute("widget.arrange", &json!({"id": a, "to": "sideways"})).is_err());
        s.execute("widget.select", &json!({"ids": []})).unwrap();
        assert!(s.execute("widget.nudge", &json!({"dx": 1})).is_err());
    }

    #[test]
    fn new_widgets_cascade_instead_of_stacking() {
        let mut s = Session::untitled();
        let at = |s: &mut Session| {
            let id = s.execute("widget.add", &json!({"kind": "button"})).unwrap()["id"].as_u64().unwrap();
            s.stack().find_widget(WidgetId(id)).unwrap().1.frame.origin()
        };
        assert_eq!(at(&mut s), hs_doc::Point::new(40.0, 40.0));
        assert_eq!(at(&mut s), hs_doc::Point::new(56.0, 56.0));
        assert_eq!(at(&mut s), hs_doc::Point::new(72.0, 72.0));
        // A given position is used as it is.
        let id = s.execute("widget.add", &json!({"kind": "button", "x": 40, "y": 40})).unwrap()["id"].as_u64().unwrap();
        assert_eq!(s.stack().find_widget(WidgetId(id)).unwrap().1.frame.origin(), hs_doc::Point::new(40.0, 40.0));
    }

    #[test]
    fn reparent_into_and_out_of_frames() {
        let mut s = Session::untitled();
        let frame = s.execute("widget.add", &json!({"kind": "frame", "x": 100, "y": 100})).unwrap()["id"].as_u64().unwrap();
        let b = s.execute("widget.add", &json!({"kind": "button", "x": 130, "y": 150})).unwrap()["id"].as_u64().unwrap();
        // Into the frame where it already is on the card: its frame becomes parent-relative.
        s.execute("widget.reparent", &json!({"id": b, "parent": frame})).unwrap();
        assert_eq!(super::parent_of(&s, WidgetId(b)), Some(WidgetId(frame)));
        assert_eq!(s.stack().find_widget(WidgetId(b)).unwrap().1.frame.origin(), hs_doc::Point::new(30.0, 50.0));
        // Out again, to a new place on the card.
        s.execute("widget.reparent", &json!({"id": b, "parent": null, "x": 400, "y": 20})).unwrap();
        assert_eq!(super::parent_of(&s, WidgetId(b)), None);
        assert_eq!(s.stack().find_widget(WidgetId(b)).unwrap().1.frame.origin(), hs_doc::Point::new(400.0, 20.0));
        assert!(s.undo());
        assert_eq!(super::parent_of(&s, WidgetId(b)), Some(WidgetId(frame)));
        // Not into itself, not into a non-container, not across layers.
        assert!(s.execute("widget.reparent", &json!({"id": frame, "parent": frame})).is_err());
        assert!(s.execute("widget.reparent", &json!({"id": frame, "parent": b})).is_err());
        let bg = s.execute("widget.add", &json!({"kind": "frame", "layer": "background"})).unwrap()["id"].as_u64().unwrap();
        assert!(s.execute("widget.reparent", &json!({"id": b, "parent": bg})).is_err());
    }

    #[test]
    fn copy_paste_across_cards_and_delete_many() {
        let mut s = Session::untitled();
        let frame = s.execute("widget.add", &json!({"kind": "frame", "x": 100, "y": 100})).unwrap()["id"].as_u64().unwrap();
        let inner = s.execute("widget.add", &json!({"kind": "button", "parent": frame, "x": 10, "y": 20})).unwrap()["id"].as_u64().unwrap();
        // The child alone: copied at its place on the card (110, 120), not its parent-relative frame.
        let clip = s.execute("widget.copy", &json!({"ids": [inner]})).unwrap();
        assert_eq!(clip["kind"], "hyperspace/widgets");
        // The frame and its own child: the child travels inside the frame, once.
        let both = s.execute("widget.copy", &json!({"ids": [frame, inner]})).unwrap();
        assert_eq!(both["widgets"].as_array().unwrap().len(), 1);

        s.execute("card.new", &json!({})).unwrap();
        let pasted = s.execute("widget.paste", &json!({"widgets": clip["widgets"]})).unwrap()["ids"][0].as_u64().unwrap();
        assert_ne!(pasted, inner);
        assert_eq!(s.stack().find_widget(WidgetId(pasted)).unwrap().1.frame.origin(), hs_doc::Point::new(110.0, 120.0));
        // Pasting again on the same spot steps the copy.
        let again = s.execute("widget.paste", &json!({"widgets": clip["widgets"]})).unwrap()["ids"][0].as_u64().unwrap();
        assert_eq!(s.stack().find_widget(WidgetId(again)).unwrap().1.frame.origin(), hs_doc::Point::new(126.0, 136.0));
        assert_eq!(s.selection, vec![WidgetId(again)]);

        s.execute("widget.select", &json!({"ids": [pasted, again]})).unwrap();
        s.execute("widget.delete", &json!({})).unwrap();
        assert!(s.stack().cards[1].widgets.is_empty());
        assert!(s.selection.is_empty());
        assert!(s.undo());
        assert_eq!(s.stack().cards[1].widgets.len(), 2);
        assert!(s.execute("widget.paste", &json!({})).is_err());
    }

    #[test]
    fn children_and_background_overrides() {
        let mut s = Session::untitled();
        let card = s.current.0;
        let frame = s.execute("widget.add", &json!({"kind": "frame", "layer": "background"})).unwrap()["id"].as_u64().unwrap();
        let field = s.execute("widget.add", &json!({"kind": "field", "parent": frame})).unwrap()["id"].as_u64().unwrap();
        assert!(s.execute("widget.add", &json!({"kind": "text", "parent": field})).is_err());
        s.execute("widget.set", &json!({"id": field, "card": card, "props": {"text": "Ada"}})).unwrap();
        assert_eq!(s.stack().widget_value(s.current, WidgetId(field), "text"), DocValue::from("Ada"));
        s.execute("widget.set", &json!({"id": field, "card": card, "props": {"text": null}})).unwrap();
        assert!(s.stack().cards[0].overrides.is_empty());
    }
}
