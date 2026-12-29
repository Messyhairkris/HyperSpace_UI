//! Design token commands (the style guide's step 9): make, change, rename and delete tokens,
//! switch and edit modes, bind widget properties to tokens, audit them, and move them in and out
//! as Design Tokens Community Group (DTCG) JSON. Every change rewrites the bound properties
//! (`Stack::apply_tokens`), so it is one undo step.

use std::collections::{BTreeMap, BTreeSet};

use hs_doc::tokens::{BINDABLE, Broken, Resolved, Token, TokenKind, TokenValue, Tokens, bindable, contrast};
use hs_doc::{Color, Stack, TokenId, Widget, WidgetKind};
use serde_json::{Map, Value, json};

use super::CommandSpec;
use super::params::{opt_str, opt_u64, req_str, req_u64};
use super::widget::ids_or_selection;
use crate::{EngineError, Result, Session, spec};

/// The `$extensions` key HyperSpace keeps its modes under in DTCG files.
const EXTENSION: &str = "com.hyperspace";

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "token.list",
            "List tokens",
            "{} (returns {modes, mode, tokens: [{id, name, kind: \"color\"|\"number\", values: {mode: value}, value: in the mode in use, broken?, uses}]}; a value is \"#rrggbb\", a number, or {alias: token id})",
            false,
            list
        ),
        spec!(
            "token.set",
            "Set token",
            "{id?, name?, kind?: \"color\"|\"number\", value?: \"#rrggbb\" | number | {alias: token id or name}, mode?: (default the mode in use)} (without id makes a token, which needs a unique name and a value or kind; with id renames it or sets its value in that mode; names are paths like color/surface/raised; refuses an alias that loops back; returns {id})",
            true,
            set
        ),
        spec!(
            "token.delete",
            "Delete token",
            "{id} (refused while another token aliases it; widgets bound to it keep its last value and let go; returns {unbound})",
            true,
            delete
        ),
        spec!(
            "token.mode",
            "Token mode",
            "{use?: mode, add?: mode (its values copied from the mode in use), rename?: {from, to}, remove?: mode} (modes such as light and dark; the first is where a token without a value of its own looks; every bound property follows the mode in use)",
            true,
            mode
        ),
        spec!(
            "widget.bind",
            "Bind to token",
            "{ids?: [widget id] (default the selection), property: fill|stroke|textColor|strokeWidth|cornerRadius|fontSize|gap|padding, token: id or name | null (unbinds)} (the property takes the token's value now and whenever it or the mode changes; setting the property by hand unbinds it)",
            true,
            bind
        ),
        spec!(
            "token.audit",
            "Audit tokens",
            "{} (returns {unused: [name], duplicates: [[name]], broken: [{name, mode, why}], bindings: [{widget, name, property, why}], contrast: [{widget, name, ratio}]}: tokens nothing uses, tokens with the same values in every mode, aliases that lead nowhere or loop, bindings to missing or broken tokens, and text under 4.5:1 against its fill or its background)",
            false,
            audit
        ),
        spec!(
            "token.export",
            "Export tokens",
            "{} (returns the tokens as Design Tokens Community Group JSON: groups by name, $type color or dimension, aliases as {group.name}, other modes' values under $extensions.\"com.hyperspace\".modes)",
            false,
            export
        ),
        spec!(
            "token.import",
            "Import tokens",
            "{tokens: DTCG JSON} (color and dimension tokens, px or rem; a token whose name exists is updated, keeping its id and bindings; returns {created, updated, skipped: [name]})",
            true,
            import
        ),
        spec!(
            "token.starter",
            "Starter tokens",
            "{} (adds light and dark modes and a small set to begin with: surfaces, text, accent, spacing, radius and type sizes; refused when the stack has tokens; returns {ids})",
            true,
            starter
        ),
    ]
}

fn kind_word(kind: TokenKind) -> &'static str {
    match kind {
        TokenKind::Color => "color",
        TokenKind::Number => "number",
    }
}

fn resolved_json(r: Resolved) -> Value {
    match r {
        Resolved::Color(c) => json!(c.to_hex()),
        Resolved::Number(n) => json!(n),
    }
}

fn why(b: Broken) -> &'static str {
    match b {
        Broken::Missing => "it, or a token it aliases, is missing",
        Broken::Cycle => "its aliases loop back to it",
        Broken::NoValue => "it has no value in this mode or the first",
        Broken::WrongKind => "an alias reaches a token of the other kind",
    }
}

fn list(s: &mut Session, _: &Value) -> Result<Value> {
    let st = s.stack();
    let uses = st.token_uses();
    let tokens: Vec<Value> = st
        .tokens
        .tokens
        .iter()
        .map(|(id, t)| {
            let mut v = json!({
                "id": id.0, "name": t.name, "kind": kind_word(t.kind),
                "values": serde_json::to_value(&t.values).unwrap_or(Value::Null),
                "uses": uses.get(id).copied().unwrap_or(0),
            });
            match st.tokens.resolve(*id) {
                Ok(r) => v["value"] = resolved_json(r),
                Err(b) => v["broken"] = json!(why(b)),
            }
            v
        })
        .collect();
    Ok(json!({"modes": st.tokens.modes, "mode": st.tokens.mode, "tokens": tokens}))
}

/// A token named by id (a number) or by name (a string).
fn token_ref(cmd: &'static str, tokens: &Tokens, v: &Value) -> Result<TokenId> {
    match v {
        Value::Number(n) => {
            n.as_u64().map(TokenId).filter(|id| tokens.tokens.contains_key(id)).ok_or_else(|| EngineError::NotFound(format!("token {n}")))
        }
        Value::String(name) => tokens.by_name(name).map(|(id, _)| id).ok_or_else(|| EngineError::NotFound(format!("token `{name}`"))),
        _ => Err(EngineError::BadParams { cmd, msg: "a token is its id or its name".into() }),
    }
}

/// `value` from params as a token value of `kind` (an alias may name its target).
fn value_of(cmd: &'static str, tokens: &Tokens, kind: TokenKind, v: &Value) -> Result<TokenValue> {
    let bad = |msg: String| EngineError::BadParams { cmd, msg };
    match (kind, v) {
        (_, Value::Object(o)) if o.contains_key("alias") => Ok(TokenValue::Alias { alias: token_ref(cmd, tokens, &o["alias"])? }),
        (TokenKind::Color, Value::String(text)) => {
            text.parse::<Color>().map(TokenValue::Color).map_err(|e| bad(format!("`{text}` is not a colour: {}", e.0)))
        }
        (TokenKind::Number, Value::Number(n)) => {
            n.as_f64().filter(|n| n.is_finite()).map(TokenValue::Number).ok_or_else(|| bad("a number token needs a finite number".into()))
        }
        (TokenKind::Color, _) => Err(bad("a colour token's value is \"#rrggbb\" or {alias}".into())),
        (TokenKind::Number, _) => Err(bad("a number token's value is a number or {alias}".into())),
    }
}

/// Refuses a name that is empty or taken by another token.
fn check_name(cmd: &'static str, tokens: &Tokens, name: &str, own: Option<TokenId>) -> Result<String> {
    let name = name.trim().trim_matches('/').to_string();
    if name.is_empty() {
        return Err(EngineError::BadParams { cmd, msg: "a token needs a name, such as color/accent".into() });
    }
    if tokens.by_name(&name).is_some_and(|(id, _)| Some(id) != own) {
        return Err(EngineError::Refused(format!("a token is already called `{name}`")));
    }
    Ok(name)
}

/// After a change: no token may loop, and every bound property takes its value.
fn settle(cmd: &'static str, st: &mut Stack, changed: TokenId) -> Result<()> {
    for mode in st.tokens.modes.clone() {
        if st.tokens.resolve_in(changed, &mode) == Err(Broken::Cycle) {
            return Err(EngineError::BadParams { cmd, msg: "that alias would loop back to the token itself".into() });
        }
    }
    st.apply_tokens();
    Ok(())
}

fn set(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "token.set";
    let st = s.stack_mut();
    let mode = opt_str(ID, p, "mode")?.map_or_else(|| st.tokens.mode.clone(), str::to_string);
    if !st.tokens.modes.contains(&mode) {
        return Err(EngineError::NotFound(format!("mode `{mode}`")));
    }
    let id = match opt_u64(ID, p, "id")? {
        Some(raw) => {
            let id = TokenId(raw);
            if !st.tokens.tokens.contains_key(&id) {
                return Err(EngineError::NotFound(id.to_string()));
            }
            if let Some(name) = opt_str(ID, p, "name")? {
                let name = check_name(ID, &st.tokens, name, Some(id))?;
                if let Some(t) = st.tokens.tokens.get_mut(&id) {
                    t.name = name;
                }
            }
            id
        }
        None => {
            let name = check_name(ID, &st.tokens, req_str(ID, p, "name")?, None)?;
            let kind = match (opt_str(ID, p, "kind")?, p.get("value")) {
                (Some("color"), _) | (None, Some(Value::String(_))) => TokenKind::Color,
                (Some("number"), _) | (None, Some(Value::Number(_))) => TokenKind::Number,
                // An alias is the kind of the token it points at.
                (None, Some(Value::Object(o))) if o.contains_key("alias") => {
                    let target = token_ref(ID, &st.tokens, &o["alias"])?;
                    st.tokens.tokens.get(&target).map_or(TokenKind::Color, |t| t.kind)
                }
                (Some(other), _) => return Err(EngineError::BadParams { cmd: ID, msg: format!("`kind` is color or number, not `{other}`") }),
                (None, _) => return Err(EngineError::BadParams { cmd: ID, msg: "give `kind` or a `value` to tell it from".into() }),
            };
            let id = TokenId(st.alloc_id());
            st.tokens.tokens.insert(id, Token { name, kind, values: BTreeMap::new() });
            id
        }
    };
    if let Some(v) = p.get("value") {
        let kind = st.tokens.tokens.get(&id).map_or(TokenKind::Color, |t| t.kind);
        let value = value_of(ID, &st.tokens, kind, v)?;
        if value == (TokenValue::Alias { alias: id }) {
            return Err(EngineError::BadParams { cmd: ID, msg: "a token cannot alias itself".into() });
        }
        if let Some(t) = st.tokens.tokens.get_mut(&id) {
            t.values.insert(mode, value);
        }
    }
    settle(ID, st, id)?;
    Ok(json!({"id": id.0}))
}

/// Every widget on every card and background, mutably.
fn all_widgets(st: &mut Stack, f: &mut impl FnMut(&mut Widget)) {
    fn walk(w: &mut Widget, f: &mut impl FnMut(&mut Widget)) {
        f(w);
        for c in &mut w.children {
            walk(c, f);
        }
    }
    for w in st.cards.iter_mut().flat_map(|c| c.widgets.iter_mut()).chain(st.backgrounds.iter_mut().flat_map(|b| b.widgets.iter_mut())) {
        walk(w, f);
    }
}

fn delete(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "token.delete";
    let id = TokenId(req_u64(ID, p, "id")?);
    let st = s.stack_mut();
    if !st.tokens.tokens.contains_key(&id) {
        return Err(EngineError::NotFound(id.to_string()));
    }
    let aliased: Vec<String> = st.tokens.aliases_of(id).iter().filter_map(|a| st.tokens.tokens.get(a).map(|t| t.name.clone())).collect();
    if !aliased.is_empty() {
        return Err(EngineError::Refused(format!("{} alias it: point them elsewhere first", aliased.join(", "))));
    }
    st.tokens.tokens.remove(&id);
    let mut unbound = 0;
    all_widgets(st, &mut |w| {
        let before = w.tokens.len();
        w.tokens.retain(|_, t| *t != id);
        unbound += before - w.tokens.len();
    });
    Ok(json!({"unbound": unbound}))
}

fn mode(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "token.mode";
    let st = s.stack_mut();
    let t = &mut st.tokens;
    if let Some(name) = opt_str(ID, p, "add")? {
        let name = name.trim().to_string();
        if name.is_empty() || t.modes.contains(&name) {
            return Err(EngineError::Refused(format!("there is already a mode `{name}`, or the name is empty")));
        }
        let from = t.mode.clone();
        for token in t.tokens.values_mut() {
            if let Some(v) = token.values.get(&from).copied() {
                token.values.insert(name.clone(), v);
            }
        }
        t.modes.push(name);
    }
    if let Some(r) = p.get("rename") {
        let (from, to) = (req_str(ID, r, "from")?.to_string(), req_str(ID, r, "to")?.trim().to_string());
        let at = t.modes.iter().position(|m| *m == from).ok_or_else(|| EngineError::NotFound(format!("mode `{from}`")))?;
        if to.is_empty() || t.modes.contains(&to) {
            return Err(EngineError::Refused(format!("there is already a mode `{to}`, or the name is empty")));
        }
        t.modes[at] = to.clone();
        for token in t.tokens.values_mut() {
            if let Some(v) = token.values.remove(&from) {
                token.values.insert(to.clone(), v);
            }
        }
        if t.mode == from {
            t.mode = to;
        }
    }
    if let Some(name) = opt_str(ID, p, "remove")? {
        if t.modes.len() < 2 {
            return Err(EngineError::Refused("the last mode stays".into()));
        }
        let at = t.modes.iter().position(|m| m == name).ok_or_else(|| EngineError::NotFound(format!("mode `{name}`")))?;
        t.modes.remove(at);
        for token in t.tokens.values_mut() {
            token.values.remove(name);
        }
        if t.mode == name {
            t.mode = t.modes[0].clone();
        }
    }
    if let Some(name) = opt_str(ID, p, "use")? {
        if !t.modes.iter().any(|m| m == name) {
            return Err(EngineError::NotFound(format!("mode `{name}`")));
        }
        t.mode = name.to_string();
    }
    st.apply_tokens();
    Ok(json!({"modes": st.tokens.modes, "mode": st.tokens.mode}))
}

fn bind(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.bind";
    let ids = ids_or_selection(ID, s, p)?;
    let property = req_str(ID, p, "property")?.to_string();
    let Some(kind) = bindable(&property) else {
        let names: Vec<&str> = BINDABLE.iter().map(|(n, _)| *n).collect();
        return Err(EngineError::BadParams { cmd: ID, msg: format!("`{property}` cannot take a token; these can: {}", names.join(", ")) });
    };
    let token = match p.get("token") {
        None => return Err(EngineError::BadParams { cmd: ID, msg: "give `token` (an id or name, or null to unbind)".into() }),
        Some(Value::Null) => None,
        Some(v) => Some(token_ref(ID, &s.stack().tokens, v)?),
    };
    if let Some(id) = token
        && s.stack().tokens.tokens.get(&id).is_some_and(|t| t.kind != kind)
    {
        return Err(EngineError::BadParams { cmd: ID, msg: format!("`{property}` takes a {} token", kind_word(kind)) });
    }
    let st = s.stack_mut();
    for id in ids {
        if let Some(w) = st.find_widget_mut(id) {
            match token {
                Some(t) => w.tokens.insert(property.clone(), t),
                None => w.tokens.remove(&property),
            };
        }
    }
    st.apply_tokens();
    Ok(Value::Null)
}

/// The kinds that show text against their own fill.
fn shows_text(kind: WidgetKind) -> bool {
    matches!(kind, WidgetKind::Text | WidgetKind::Button | WidgetKind::Field | WidgetKind::Checkbox | WidgetKind::Dropdown)
}

fn audit(s: &mut Session, _: &Value) -> Result<Value> {
    let st = s.stack();
    let t = &st.tokens;
    let name = |id: &TokenId| t.tokens.get(id).map_or_else(|| id.to_string(), |tk| tk.name.clone());
    let uses = st.token_uses();
    let unused: Vec<String> = t.tokens.keys().filter(|id| !uses.contains_key(id) && t.aliases_of(**id).is_empty()).map(name).collect();
    // Tokens of one kind with the same value in every mode.
    let mut same: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (id, tk) in &t.tokens {
        let values: Vec<String> = t.modes.iter().map(|m| t.resolve_in(*id, m).map_or_else(|_| "broken".into(), |r| format!("{r:?}"))).collect();
        if !values.iter().any(|v| v == "broken") {
            same.entry(format!("{:?} {}", tk.kind, values.join(" "))).or_default().push(tk.name.clone());
        }
    }
    let duplicates: Vec<Vec<String>> = same.into_values().filter(|names| names.len() > 1).collect();
    let mut broken = Vec::new();
    for id in t.tokens.keys() {
        for m in &t.modes {
            if let Err(b) = t.resolve_in(*id, m) {
                broken.push(json!({"name": name(id), "mode": m, "why": why(b)}));
            }
        }
    }
    let (mut bindings, mut low) = (Vec::new(), Vec::new());
    let mut visit = |w: &Widget, behind: Color| {
        w.walk(&mut |w| {
            for (property, id) in &w.tokens {
                if let Err(b) = t.resolve(*id) {
                    bindings.push(json!({"widget": w.id.0, "name": w.name, "property": property, "why": why(b)}));
                }
            }
            if shows_text(w.kind) {
                let under = w.style.fill.unwrap_or(behind);
                let ratio = contrast(w.style.text_color, under);
                if ratio < 4.5 {
                    low.push(json!({"widget": w.id.0, "name": w.name, "ratio": (ratio * 100.0).round() / 100.0}));
                }
            }
        });
    };
    let mut seen = BTreeSet::new();
    for c in &st.cards {
        let behind = st.background(c.background).map_or(Color::WHITE, |b| b.fill);
        for w in &c.widgets {
            visit(w, behind);
        }
        if seen.insert(c.background)
            && let Some(b) = st.background(c.background)
        {
            for w in &b.widgets {
                visit(w, b.fill);
            }
        }
    }
    Ok(json!({"unused": unused, "duplicates": duplicates, "broken": broken, "bindings": bindings, "contrast": low}))
}

/// A token value as DTCG writes it.
fn dtcg_value(t: &Tokens, kind: TokenKind, v: &TokenValue) -> Value {
    match v {
        TokenValue::Color(c) => json!(c.to_hex()),
        TokenValue::Number(n) if kind == TokenKind::Number => json!({"value": n, "unit": "px"}),
        TokenValue::Number(n) => json!(n),
        TokenValue::Alias { alias } => json!(format!("{{{}}}", t.tokens.get(alias).map_or_else(|| alias.to_string(), |a| a.name.replace('/', ".")))),
    }
}

/// Puts `leaf` at `path` in `root`, making groups on the way; a token where a group must also be
/// goes in that group's `$root`.
fn place(root: &mut Map<String, Value>, path: &[&str], leaf: Value) {
    let Some((last, groups)) = path.split_last() else { return };
    let mut at = root;
    for g in groups {
        let entry = at.entry(g.to_string()).or_insert_with(|| json!({}));
        if entry.get("$value").is_some() {
            let token = std::mem::replace(entry, json!({}));
            entry["$root"] = token;
        }
        let Value::Object(next) = entry else { return };
        at = next;
    }
    match at.get_mut(*last) {
        Some(Value::Object(group)) if !group.contains_key("$value") => {
            group.insert("$root".into(), leaf);
        }
        _ => {
            at.insert(last.to_string(), leaf);
        }
    }
}

fn export(s: &mut Session, _: &Value) -> Result<Value> {
    let t = &s.stack().tokens;
    let mut root = Map::new();
    root.insert("$extensions".into(), json!({EXTENSION: {"modes": t.modes, "mode": t.mode}}));
    let first = t.modes.first().cloned().unwrap_or_default();
    for tk in t.tokens.values() {
        let Some(base) = tk.values.get(&first).or_else(|| tk.values.values().next()) else { continue };
        let mut leaf = json!({"$type": if tk.kind == TokenKind::Color { "color" } else { "dimension" }, "$value": dtcg_value(t, tk.kind, base)});
        let others: Map<String, Value> =
            tk.values.iter().filter(|(m, v)| **m != first && *v != base).map(|(m, v)| (m.clone(), dtcg_value(t, tk.kind, v))).collect();
        if !others.is_empty() {
            leaf["$extensions"] = json!({EXTENSION: {"modes": others}});
        }
        let path: Vec<&str> = tk.name.split('/').filter(|p| !p.is_empty()).collect();
        place(&mut root, &path, leaf);
    }
    Ok(Value::Object(root))
}

/// A DTCG value read as a token value of `kind`; an alias comes back as its target's name.
fn read_dtcg(kind: TokenKind, v: &Value) -> Option<std::result::Result<TokenValue, String>> {
    if let Some(text) = v.as_str()
        && let Some(target) = text.strip_prefix('{').and_then(|r| r.strip_suffix('}'))
    {
        return Some(Err(target.replace('.', "/")));
    }
    let px = |n: f64, unit: &str| match unit {
        "px" | "" => Some(n),
        "rem" | "em" => Some(n * 16.0),
        _ => None,
    };
    let number = match v {
        Value::Number(n) => n.as_f64(),
        Value::Object(o) => o.get("value").and_then(Value::as_f64).and_then(|n| px(n, o.get("unit").and_then(Value::as_str).unwrap_or("px"))),
        Value::String(text) => {
            let digits = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
            digits.trim().parse::<f64>().ok().and_then(|n| px(n, &text[digits.len()..]))
        }
        _ => None,
    };
    match kind {
        TokenKind::Color => v.as_str().and_then(|c| c.parse::<Color>().ok()).map(|c| Ok(TokenValue::Color(c))),
        TokenKind::Number => number.filter(|n| n.is_finite()).map(|n| Ok(TokenValue::Number(n))),
    }
}

/// A token found in a DTCG file: its name, kind and values by mode (aliases as names).
type Found = (String, TokenKind, Vec<(String, std::result::Result<TokenValue, String>)>);

/// The tokens under `node`, named from `path`, with the `$type` they inherit; what cannot be read
/// goes in `skipped`.
fn walk_dtcg(node: &Map<String, Value>, path: &[String], inherited: Option<&str>, first: &str, out: &mut Vec<Found>, skipped: &mut Vec<String>) {
    let group_type = node.get("$type").and_then(Value::as_str).or(inherited);
    for (key, child) in node {
        if key.starts_with('$') && key != "$root" {
            continue;
        }
        let Value::Object(obj) = child else { continue };
        let mut here = path.to_vec();
        if key != "$root" {
            here.push(key.clone());
        }
        if !obj.contains_key("$value") {
            walk_dtcg(obj, &here, group_type, first, out, skipped);
            continue;
        }
        let name = here.join("/");
        let kind = match obj.get("$type").and_then(Value::as_str).or(group_type) {
            Some("color") => TokenKind::Color,
            Some("dimension" | "number") => TokenKind::Number,
            _ => {
                skipped.push(name);
                continue;
            }
        };
        let mut values = Vec::new();
        match read_dtcg(kind, &obj["$value"]) {
            Some(v) => values.push((first.to_string(), v)),
            None => {
                skipped.push(name);
                continue;
            }
        }
        if let Some(Value::Object(modes)) = obj.get("$extensions").and_then(|e| e.get(EXTENSION)).and_then(|e| e.get("modes")) {
            for (mode, v) in modes {
                if let Some(v) = read_dtcg(kind, v) {
                    values.push((mode.clone(), v));
                }
            }
        }
        out.push((name, kind, values));
    }
}

fn import(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "token.import";
    let Some(Value::Object(doc)) = p.get("tokens") else {
        return Err(EngineError::BadParams { cmd: ID, msg: "`tokens` must be a DTCG JSON object".into() });
    };
    let st = s.stack_mut();
    if let Some(ext) = doc.get("$extensions").and_then(|e| e.get(EXTENSION)) {
        for m in ext.get("modes").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if !st.tokens.modes.iter().any(|have| have == m) {
                st.tokens.modes.push(m.to_string());
            }
        }
    }
    let first = st.tokens.modes.first().cloned().unwrap_or_else(|| "light".into());
    let (mut found, mut skipped) = (Vec::new(), Vec::new());
    walk_dtcg(doc, &[], None, &first, &mut found, &mut skipped);
    let (mut created, mut updated) = (0, 0);
    // First every token, so aliases can find their targets by name, then their values.
    let mut ids = Vec::new();
    for (name, kind, _) in &found {
        let id = match st.tokens.by_name(name) {
            Some((id, _)) => {
                updated += 1;
                id
            }
            None => {
                created += 1;
                let id = TokenId(st.alloc_id());
                st.tokens.tokens.insert(id, Token { name: name.clone(), kind: *kind, values: BTreeMap::new() });
                id
            }
        };
        ids.push(id);
    }
    for ((name, kind, values), id) in found.into_iter().zip(ids) {
        for (mode, v) in values {
            if !st.tokens.modes.contains(&mode) {
                st.tokens.modes.push(mode.clone());
            }
            let value = match v {
                Ok(v) => v,
                Err(target) => match st.tokens.by_name(&target) {
                    Some((alias, _)) => TokenValue::Alias { alias },
                    None => {
                        skipped.push(format!("{name} (alias of missing {target})"));
                        continue;
                    }
                },
            };
            if let Some(t) = st.tokens.tokens.get_mut(&id) {
                t.kind = kind;
                t.values.insert(mode, value);
            }
        }
    }
    if !st.tokens.modes.contains(&st.tokens.mode) {
        st.tokens.mode = first;
    }
    st.apply_tokens();
    Ok(json!({"created": created, "updated": updated, "skipped": skipped}))
}

fn starter(s: &mut Session, _: &Value) -> Result<Value> {
    let st = s.stack_mut();
    if !st.tokens.tokens.is_empty() {
        return Err(EngineError::Refused("the stack has tokens already".into()));
    }
    let c = |hex: &str| hex.parse::<Color>().map(TokenValue::Color).unwrap_or(TokenValue::Color(Color::BLACK));
    let n = TokenValue::Number;
    // From the style guide's baseline (section 5), as a start: change them freely.
    let set: [(&str, TokenKind, TokenValue, TokenValue); 13] = [
        ("color/surface/base", TokenKind::Color, c("#FFFFFF"), c("#202833")),
        ("color/surface/raised", TokenKind::Color, c("#F8FAFC"), c("#293442")),
        ("color/text/base", TokenKind::Color, c("#202B38"), c("#E7EDF4")),
        ("color/text/muted", TokenKind::Color, c("#657180"), c("#A4B0BD")),
        ("color/accent", TokenKind::Color, c("#4D91D1"), c("#4D91D1")),
        ("color/action", TokenKind::Color, c("#D17A43"), c("#D17A43")),
        ("spacing/sm", TokenKind::Number, n(8.0), n(8.0)),
        ("spacing/md", TokenKind::Number, n(16.0), n(16.0)),
        ("spacing/lg", TokenKind::Number, n(24.0), n(24.0)),
        ("radius/sm", TokenKind::Number, n(4.0), n(4.0)),
        ("radius/md", TokenKind::Number, n(8.0), n(8.0)),
        ("type/body", TokenKind::Number, n(14.0), n(14.0)),
        ("type/heading", TokenKind::Number, n(24.0), n(24.0)),
    ];
    st.tokens.modes = vec!["light".into(), "dark".into()];
    st.tokens.mode = "light".into();
    let mut ids = Vec::new();
    for (name, kind, light, dark) in set {
        let id = TokenId(st.alloc_id());
        let values = BTreeMap::from([("light".to_string(), light), ("dark".to_string(), dark)]);
        st.tokens.tokens.insert(id, Token { name: name.into(), kind, values });
        ids.push(id.0);
    }
    Ok(json!({"ids": ids}))
}

#[cfg(test)]
mod tests {
    use hs_doc::{Color, WidgetId};
    use serde_json::json;

    use crate::Session;

    fn id(v: serde_json::Value) -> u64 {
        v["id"].as_u64().unwrap()
    }

    #[test]
    fn tokens_bind_follow_modes_and_let_go_when_set_by_hand() {
        let mut s = Session::untitled();
        s.execute("token.starter", &json!({})).unwrap();
        let card = id(s.execute("token.set", &json!({"name": "color/card", "value": {"alias": "color/surface/raised"}})).unwrap());
        let r = id(s.execute("widget.add", &json!({"kind": "rectangle"})).unwrap());
        s.execute("widget.bind", &json!({"ids": [r], "property": "fill", "token": card})).unwrap();
        s.execute("widget.bind", &json!({"ids": [r], "property": "cornerRadius", "token": "radius/md"})).unwrap();
        let style = |s: &Session| s.stack().find_widget(WidgetId(r)).unwrap().1.style.clone();
        assert_eq!((style(&s).fill, style(&s).corner_radius), (Some(Color::rgb(0xf8, 0xfa, 0xfc)), 8.0));
        // Dark mode: the alias follows its target's dark value.
        s.execute("token.mode", &json!({"use": "dark"})).unwrap();
        assert_eq!(style(&s).fill, Some(Color::rgb(0x29, 0x34, 0x42)));
        // Renamed, the binding holds; its value changed, the widget follows.
        s.execute("token.set", &json!({"id": card, "name": "color/panel", "value": "#123456"})).unwrap();
        assert_eq!(style(&s).fill, Some(Color::rgb(0x12, 0x34, 0x56)));
        // The whole style sent back unchanged keeps both bindings; a new fill lets the fill go.
        let same = serde_json::to_value(style(&s)).unwrap();
        s.execute("widget.set", &json!({"id": r, "style": same})).unwrap();
        assert_eq!(s.stack().find_widget(WidgetId(r)).unwrap().1.tokens.len(), 2);
        s.execute("widget.set", &json!({"id": r, "style": {"fill": "#ff0000"}})).unwrap();
        assert_eq!(s.stack().find_widget(WidgetId(r)).unwrap().1.tokens.keys().collect::<Vec<_>>(), vec!["cornerRadius"]);
        // Wrong kinds, loops and unknown properties are refused.
        assert!(s.execute("widget.bind", &json!({"ids": [r], "property": "fill", "token": "spacing/md"})).is_err());
        assert!(s.execute("widget.bind", &json!({"ids": [r], "property": "opacity", "token": card})).is_err());
        let other = id(s.execute("token.set", &json!({"name": "color/other", "value": {"alias": card}})).unwrap());
        assert!(s.execute("token.set", &json!({"id": card, "value": {"alias": other}})).is_err(), "a loop");
        assert!(s.execute("token.delete", &json!({"id": card})).is_err(), "aliased by color/other");
        assert!(s.execute("token.set", &json!({"name": "color/other", "value": "#000000"})).is_err(), "the name is taken");
    }

    #[test]
    fn the_audit_finds_unused_duplicates_and_weak_contrast() {
        let mut s = Session::untitled();
        s.execute("token.set", &json!({"name": "a", "value": "#111111"})).unwrap();
        s.execute("token.set", &json!({"name": "b", "value": "#111111"})).unwrap();
        let t = id(s.execute("widget.add", &json!({"kind": "text", "name": "Faint"})).unwrap());
        s.execute("widget.set", &json!({"id": t, "style": {"textColor": "#dddddd"}})).unwrap();
        let a = s.execute("token.audit", &json!({})).unwrap();
        assert_eq!(a["unused"], json!(["a", "b"]));
        assert_eq!(a["duplicates"], json!([["a", "b"]]));
        assert_eq!(a["contrast"][0]["name"], json!("Faint"), "light grey on the white background: {a}");
    }

    #[test]
    fn dtcg_export_and_import_round_trip_with_modes_and_aliases() {
        let mut s = Session::untitled();
        s.execute("token.starter", &json!({})).unwrap();
        s.execute("token.set", &json!({"name": "color/surface", "value": {"alias": "color/surface/base"}})).unwrap();
        let out = s.execute("token.export", &json!({})).unwrap();
        assert_eq!(out["color"]["accent"]["$value"], json!("#4d91d1"));
        assert_eq!(out["spacing"]["md"]["$value"], json!({"value": 16.0, "unit": "px"}));
        assert_eq!(out["color"]["surface"]["base"]["$extensions"]["com.hyperspace"]["modes"]["dark"], json!("#202833"));
        assert_eq!(out["color"]["surface"]["$root"]["$value"], json!("{color.surface.base}"), "a token that is also a group: {out}");
        let mut fresh = Session::untitled();
        let r = fresh.execute("token.import", &json!({"tokens": out})).unwrap();
        assert_eq!((r["created"].as_u64(), r["skipped"].as_array().map(Vec::len)), (Some(14), Some(0)), "{r}");
        let again = fresh.execute("token.export", &json!({})).unwrap();
        assert_eq!(again, out, "the same file back");
        // Strings, rem and an unknown type from other tools.
        let other =
            json!({"space": {"$type": "dimension", "xl": {"$value": "2rem"}}, "font": {"family": {"$type": "fontFamily", "$value": "Inter"}}});
        let r = fresh.execute("token.import", &json!({"tokens": other})).unwrap();
        assert_eq!((r["created"].as_u64(), r["skipped"].clone()), (Some(1), json!(["font/family"])));
        let listed = fresh.execute("token.list", &json!({})).unwrap();
        assert!(listed["tokens"].as_array().unwrap().iter().any(|t| t["name"] == "space/xl" && t["value"] == json!(32.0)));
    }
}
