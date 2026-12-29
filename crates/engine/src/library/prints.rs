//! Fingerprints: what a component or a token is, as a few letters that are the same in the library
//! and in a stack that took it, and others as soon as either changes it.
//!
//! So a fingerprint leaves out what differs without anybody changing the part: ids (a part is known
//! by its place in its component), where the main stands on its card, the value a token gives (the
//! token has its own fingerprint) or a formula works out, and the parts of a nested instance, which
//! follow a component of their own.

use std::collections::{BTreeMap, BTreeSet};

use hs_doc::components::Override;
use hs_doc::library::{Library, Taken};
use hs_doc::tokens::TokenValue;
use hs_doc::{CardRef, ComponentId, Logic, ObjectRef, Stack, TokenId, Widget, WidgetId};
use hs_format::StackFile;
use hs_format::bundle::build_id;
use serde_json::{Map, Value, json};

/// The fingerprint of a file's bytes.
pub(crate) fn of_bytes(bytes: &[u8]) -> String {
    build_id(bytes)
}

/// The fingerprint of `v`, whatever order its names are in.
fn of_json(v: &Value) -> String {
    fn write(v: &Value, out: &mut String) {
        match v {
            Value::Object(map) => {
                let sorted: BTreeMap<&String, &Value> = map.iter().collect();
                out.push('{');
                for (k, v) in sorted {
                    out.push_str(&Value::from(k.as_str()).to_string());
                    out.push(':');
                    write(v, out);
                    out.push(',');
                }
                out.push('}');
            }
            Value::Array(list) => {
                out.push('[');
                for v in list {
                    write(v, out);
                    out.push(',');
                }
                out.push(']');
            }
            plain => out.push_str(&plain.to_string()),
        }
    }
    let mut text = String::new();
    write(v, &mut text);
    of_bytes(text.as_bytes())
}

/// Whether `text` has the word or words `word` in it, not as part of a longer word.
fn mentions(text: &str, word: &str) -> bool {
    let (text, word) = (text.to_lowercase(), word.to_lowercase());
    !word.is_empty()
        && text.match_indices(&word).any(|(at, _)| {
            let before = text.get(..at).and_then(|t| t.chars().next_back());
            let after = text.get(at + word.len()..).and_then(|t| t.chars().next());
            !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
        })
}

/// The names in `media` that `main` shows or plays: as a picture, or in its logic, where a sound
/// may go without its extension.
pub(crate) fn media_used<'a>(main: &Widget, media: &'a BTreeMap<String, Vec<u8>>) -> BTreeSet<&'a str> {
    let mut shown = BTreeSet::new();
    let mut logic = String::new();
    main.walk(&mut |w| {
        shown.insert(w.prop("media").as_text());
        shown.extend(w.overrides.values().filter_map(|o| o.props.get("media")).map(hs_doc::Value::as_text));
        if !w.logic.is_empty() {
            logic.push_str(&serde_json::to_string(&w.logic).unwrap_or_default());
        }
    });
    let stem = |n: &'a str| n.rsplit_once('.').map_or(n, |(s, _)| s);
    media.keys().map(String::as_str).filter(|n| shown.contains(*n) || mentions(&logic, n) || mentions(&logic, stem(n))).collect()
}

/// Each widget of `w` by its place, the main itself first.
fn places(w: &Widget) -> BTreeMap<WidgetId, u64> {
    let mut out = BTreeMap::new();
    let mut next = 0;
    w.walk(&mut |w| {
        out.insert(w.id, next);
        next += 1;
    });
    out
}

/// Each widget of `w` by its name, `Label`, or `Label 2` for the second of that name: how something
/// outside `w` speaks of its parts, so that a new part before them is no change to them.
fn names(w: &Widget) -> BTreeMap<WidgetId, String> {
    let mut out = BTreeMap::new();
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    w.walk(&mut |w| {
        let n = seen.entry(w.name.as_str()).or_default();
        *n += 1;
        out.insert(w.id, if *n == 1 { w.name.clone() } else { format!("{} {n}", w.name) });
    });
    out
}

/// A length that moving a main about its card has not changed in its last digits.
fn length(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// A stack's parts as a library knows them.
pub(crate) struct Side<'a> {
    stack: &'a Stack,
    media: &'a BTreeMap<String, Vec<u8>>,
    /// What the library calls what was renamed here.
    components: BTreeMap<u64, &'a str>,
    tokens: BTreeMap<u64, &'a str>,
}

impl<'a> Side<'a> {
    /// The parts of `file`; those taken from `library` go by the names they have there, so giving
    /// one another name here is no change to it.
    pub(crate) fn new(file: &'a StackFile, library: Option<&'a Library>) -> Side<'a> {
        let names = |list: &'a [Taken]| list.iter().map(|t| (t.here, t.name.as_str())).collect();
        Side {
            stack: &file.stack,
            media: &file.media,
            components: library.map(|l| names(&l.components)).unwrap_or_default(),
            tokens: library.map(|l| names(&l.tokens)).unwrap_or_default(),
        }
    }

    fn token_name(&self, id: TokenId) -> &str {
        let own = || self.stack.tokens.tokens.get(&id).map_or("", |t| t.name.as_str());
        self.tokens.get(&id.0).copied().unwrap_or_else(own)
    }

    fn component_name(&self, id: ComponentId) -> &str {
        let own = || self.stack.components.get(&id).map_or("", |c| c.name.as_str());
        self.components.get(&id.0).copied().unwrap_or_else(own)
    }

    /// The fingerprint of a token; `None` when there is none.
    pub(crate) fn token(&self, id: TokenId) -> Option<String> {
        let t = self.stack.tokens.tokens.get(&id)?;
        let value = |v: &TokenValue| match v {
            TokenValue::Alias { alias } => json!({"alias": self.token_name(*alias)}),
            plain => serde_json::to_value(plain).unwrap_or_default(),
        };
        let values: BTreeMap<&String, Value> = t.values.iter().map(|(m, v)| (m, value(v))).collect();
        Some(of_json(&json!({"name": self.token_name(id), "kind": t.kind, "values": values})))
    }

    /// The fingerprint of a component; `None` when it or its main is missing.
    pub(crate) fn component(&self, id: ComponentId) -> Option<String> {
        let c = self.stack.components.get(&id)?;
        let (_, main) = self.stack.find_widget(c.main)?;
        let at = places(main);
        let properties: Vec<Value> = c.properties.iter().map(|p| json!({"name": p.name, "kind": p.kind, "part": at.get(&p.part)})).collect();
        let media: BTreeMap<&str, String> =
            media_used(main, self.media).into_iter().filter_map(|n| Some((n, of_bytes(self.media.get(n)?)))).collect();
        let mut plain = self.widget(main, &at);
        // Where the main stands is the stack's own business.
        plain.insert("frame".into(), json!([length(main.frame.width()), length(main.frame.height())]));
        Some(of_json(&json!({
            "name": self.component_name(id),
            "set": c.set,
            "variant": c.variant,
            "properties": properties,
            "media": media,
            "main": plain,
        })))
    }

    /// Everything the stack has for others, as one fingerprint.
    pub(crate) fn mark(&self) -> String {
        let components: Vec<_> = self.stack.components.keys().filter_map(|c| self.component(*c)).collect();
        let tokens: Vec<_> = self.stack.tokens.tokens.keys().filter_map(|t| self.token(*t)).collect();
        of_json(&json!([components, tokens]))
    }

    fn widget(&self, w: &Widget, at: &BTreeMap<WidgetId, u64>) -> Map<String, Value> {
        let Ok(Value::Object(mut v)) = serde_json::to_value(w) else { return Map::new() };
        for key in ["id", "master", "children", "tokens", "overrides", "instanceOf", "logic", "plan"] {
            v.remove(key);
        }
        if let Some(c) = w.instance_of {
            for follows in ["style", "props", "layout", "widthSizing", "heightSizing", "role", "kind"] {
                v.remove(follows);
            }
            v.insert("frame".into(), json!([w.frame.x0, w.frame.y0]));
            v.insert("instanceOf".into(), self.component_name(c).into());
            v.insert("changes".into(), self.overrides(c, &w.overrides));
            v.insert("children".into(), own(w).into_iter().map(|c| Value::Object(self.widget(c, at))).collect());
            return v;
        }
        let bound: BTreeMap<&String, &str> = w.tokens.iter().map(|(k, t)| (k, self.token_name(*t))).collect();
        let made_up = w.logic.formulas.keys();
        for key in bound.keys().copied().chain(made_up) {
            for group in ["style", "layout", "props"] {
                if let Some(Value::Object(m)) = v.get_mut(group) {
                    m.remove(key);
                }
            }
        }
        if w.logic.formulas.keys().any(|k| ["x", "y", "width", "height", "left", "top", "right", "bottom"].contains(&k.to_lowercase().as_str())) {
            v.remove("frame");
        }
        if !bound.is_empty() {
            v.insert("tokens".into(), json!(bound));
        }
        if !w.logic.is_empty() {
            v.insert("logic".into(), serde_json::to_value(self.logic(&w.logic, at)).unwrap_or_default());
        }
        if !w.children.is_empty() {
            v.insert("children".into(), w.children.iter().map(|c| Value::Object(self.widget(c, at))).collect());
        }
        v
    }

    /// Logic whose objects are said by their place in the component, or by name when outside it.
    fn logic(&self, logic: &Logic, at: &BTreeMap<WidgetId, u64>) -> Logic {
        let mut logic = logic.clone();
        relink(&mut logic, self.stack, |id| at.get(&id).map(|place| WidgetId(*place)));
        logic
    }

    /// What a nested instance changes, by the name of each part in its own component.
    fn overrides(&self, c: ComponentId, changes: &BTreeMap<WidgetId, Override>) -> Value {
        let main = self.stack.components.get(&c).and_then(|k| self.stack.find_widget(k.main));
        let at = main.map(|(_, m)| names(m)).unwrap_or_default();
        let list = changes.iter().filter(|(_, o)| !o.is_empty()).map(|(id, o)| {
            let mut v = serde_json::to_value(o).unwrap_or_default();
            if let Some(tokens) = &o.tokens {
                if let Some(Value::Object(style)) = v.get_mut("style") {
                    tokens.keys().for_each(|k| drop(style.remove(k)));
                }
                v["tokens"] = tokens.iter().map(|(k, t)| (k.clone(), Value::from(self.token_name(*t)))).collect::<Map<_, _>>().into();
            }
            (at.get(id).cloned().unwrap_or_default(), v)
        });
        Value::Object(list.collect())
    }
}

/// What an instance holds of its own: in its slots, or added to it.
fn own(inst: &Widget) -> Vec<&Widget> {
    let mut out = Vec::new();
    for c in &inst.children {
        if c.master.is_none() {
            out.push(c);
        } else if c.instance_of.is_none() {
            out.extend(own(c));
        }
    }
    out
}

/// Points `logic`, from `stack`, at what `place` says each object is elsewhere; an object it does
/// not know, and a card, is said by its name.
pub(crate) fn relink(logic: &mut Logic, stack: &Stack, place: impl Fn(WidgetId) -> Option<WidgetId>) {
    logic.relink(
        &mut |object| {
            if let ObjectRef::Widget { id } = object {
                *object = match place(*id) {
                    Some(id) => ObjectRef::Widget { id },
                    None => ObjectRef::Named { name: stack.find_widget(*id).map(|(_, w)| w.name.clone()).unwrap_or_default() },
                };
            }
        },
        &mut |card| {
            if let CardRef::Id { id } = card {
                *card = CardRef::Named { name: stack.card(*id).map(|c| c.name.clone()).unwrap_or_default() };
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use hs_doc::{ComponentId, TokenId, WidgetId};
    use serde_json::json;

    use super::{Side, mentions, of_json};
    use crate::Session;

    #[test]
    fn the_same_content_has_the_same_fingerprint() {
        let a = serde_json::from_str(r#"{"a": [1, {"x": "é\"", "y": null}], "b": 2.5}"#).unwrap();
        let b = serde_json::from_str(r#"{"b": 2.5, "a": [1, {"y": null, "x": "é\""}]}"#).unwrap();
        assert_eq!(of_json(&a), of_json(&b));
        assert_ne!(of_json(&a), of_json(&json!({"a": [1, {"x": "é\"", "y": null}], "b": 2})));
        assert_ne!(of_json(&json!([1, 2])), of_json(&json!([[1], 2])));
    }

    #[test]
    fn a_name_is_found_as_a_word() {
        assert!(mentions("play \"Chime\" twice", "chime") && mentions("chime", "Chime") && mentions("a big bang!", "big bang"));
        assert!(!mentions("chimera", "chime") && !mentions("rechime", "chime") && !mentions("x", ""));
    }

    #[test]
    fn a_component_is_the_same_wherever_it_stands_and_whatever_the_mode() {
        let mut s = Session::untitled();
        let token = s.execute("token.set", &json!({"name": "color/brand", "value": "#3366ff"})).unwrap()["id"].as_u64().unwrap();
        let id =
            s.execute("widget.add", &json!({"kind": "rectangle", "x": 10.1, "y": 10, "width": 33.3, "height": 40})).unwrap()["id"].as_u64().unwrap();
        s.execute("widget.bind", &json!({"ids": [id], "property": "fill", "token": token})).unwrap();
        let c = ComponentId(s.execute("component.create", &json!({"id": id, "name": "Chip"})).unwrap()["component"].as_u64().unwrap());
        let print = |s: &Session| Side::new(&s.file, None).component(c).unwrap();
        let first = print(&s);
        s.execute("widget.set", &json!({"id": id, "x": 417.77})).unwrap();
        assert_eq!(print(&s), first, "moved");
        // The token's value is the token's, not the chip's.
        let brand = Side::new(&s.file, None).token(TokenId(token)).unwrap();
        s.execute("token.set", &json!({"id": token, "value": "#ff3366"})).unwrap();
        assert_eq!(print(&s), first, "another value");
        assert_ne!(Side::new(&s.file, None).token(TokenId(token)).unwrap(), brand);
        // Its own change is one.
        s.execute("widget.set", &json!({"id": id, "style": {"opacity": 0.5}})).unwrap();
        assert_ne!(print(&s), first);
        s.undo();
        assert_eq!(print(&s), first);
        s.execute("widget.set", &json!({"id": id, "width": 50})).unwrap();
        assert_ne!(print(&s), first);
        assert!(s.stack().find_widget(WidgetId(id)).is_some());
    }
}
