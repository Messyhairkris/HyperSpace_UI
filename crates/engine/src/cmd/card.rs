//! Card commands: create, navigate, rename, reorder, delete.

use hs_doc::{BackgroundId, Card, CardId, Transition, TransitionKind, WidgetId};
use serde_json::{Value, json};

use super::CommandSpec;
use super::params::{opt_bool, opt_u64, parse, req_str, req_u64};
use crate::{EngineError, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "card.new",
            "New card",
            "{after?: card id, background?: background id} (a card after `after`, default the current card, on its background; becomes current; returns {id})",
            true,
            new
        ),
        spec!(
            "card.go",
            "Go to card",
            "{to: \"next\"|\"previous\"|\"first\"|\"last\"|card id|card name, wrap?: bool} (next/previous wrap around unless wrap is false; in Browse mode sends closeCard and openCard, whose handlers are part of the same undo step)",
            true,
            go
        ),
        spec!("card.rename", "Rename card", "{id?: card id (default current), name}", true, rename),
        spec!("card.move", "Move card", "{id?: card id (default current), to: index} (0-based position in stack order)", true, move_card),
        spec!("card.delete", "Delete card", "{id?: card id (default current)} (the last card cannot be deleted)", true, delete),
        spec!(
            "card.duplicate",
            "Duplicate card",
            "{id?: card id (default current)} (a copy right after it, its widgets with new ids; becomes current; returns {id})",
            true,
            duplicate
        ),
        spec!("card.setBackground", "Change card background", "{id?: card id (default current), background: background id}", true, set_background),
        spec!("card.mark", "Mark card", "{id?: card id (default current), marked?: bool} (without marked, the mark flips)", true, mark),
        spec!(
            "card.transition",
            "Card transition",
            "{id?: card id (default current), kind: cut|dissolve|pushLeft|pushRight|pushUp|pushDown|morph|null, durationMs?: 0..=5000 (default 300)} (null removes it)",
            true,
            transition
        ),
    ]
}

fn duplicate(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "card.duplicate";
    let id = card_or_current(ID, s, p)?;
    let st = s.stack_mut();
    let at = st.card_index(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    let source = st.cards[at].clone();
    let new_id = CardId(st.alloc_id());
    let widgets = source.widgets.iter().map(|w| w.copy_with_new_ids(&mut || WidgetId(st.alloc_id()))).collect();
    let mut copy = Card { id: new_id, name: format!("{} copy", source.name), widgets, ..source };
    // On the map it stands by itself, not on top of the other.
    copy.plan.place = None;
    st.cards.insert(at + 1, copy);
    s.current = new_id;
    s.selection.clear();
    Ok(json!({"id": new_id.0}))
}

fn set_background(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "card.setBackground";
    let id = card_or_current(ID, s, p)?;
    let bg = BackgroundId(req_u64(ID, p, "background")?);
    let st = s.stack_mut();
    if st.background(bg).is_none() {
        return Err(EngineError::NotFound(bg.to_string()));
    }
    if let Some(c) = st.card_mut(id)
        && c.background != bg
    {
        c.background = bg;
        c.overrides.clear();
    }
    Ok(Value::Null)
}

fn mark(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "card.mark";
    let id = card_or_current(ID, s, p)?;
    let want = opt_bool(ID, p, "marked")?;
    let c = s.stack_mut().card_mut(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    c.marked = want.unwrap_or(!c.marked);
    Ok(json!({"marked": c.marked}))
}

fn transition(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "card.transition";
    let id = card_or_current(ID, s, p)?;
    let kind: Option<TransitionKind> = match p.get("kind") {
        None => return Err(EngineError::BadParams { cmd: ID, msg: "`kind` is required (null removes the transition)".into() }),
        Some(Value::Null) => None,
        Some(v) => Some(parse(ID, "kind", v)?),
    };
    let duration = opt_u64(ID, p, "durationMs")?.unwrap_or(300);
    if duration > 5000 {
        return Err(EngineError::BadParams { cmd: ID, msg: "`durationMs` must be 0 to 5000".into() });
    }
    let c = s.stack_mut().card_mut(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    c.transition = kind.map(|kind| Transition { kind, duration_ms: duration as u32 });
    Ok(Value::Null)
}

fn card_or_current(cmd: &'static str, s: &Session, p: &Value) -> Result<CardId> {
    let id = opt_u64(cmd, p, "id")?.map_or(s.current, CardId);
    s.stack().card(id).map(|c| c.id).ok_or_else(|| EngineError::NotFound(id.to_string()))
}

fn new(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "card.new";
    let after = opt_u64(ID, p, "after")?.map_or(s.current, CardId);
    let after_card = s.stack().card(after).ok_or_else(|| EngineError::NotFound(after.to_string()))?;
    let bg = opt_u64(ID, p, "background")?.map_or(after_card.background, BackgroundId);
    let id = s.stack_mut().add_card(Some(after), bg).ok_or_else(|| EngineError::NotFound(bg.to_string()))?;
    s.current = id;
    Ok(json!({"id": id.0}))
}

fn go(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "card.go";
    let wrap = opt_bool(ID, p, "wrap")?.unwrap_or(true);
    let cards = &s.stack().cards;
    let n = cards.len();
    let here = s.stack().card_index(s.current).unwrap_or(0);
    let target = match p.get("to") {
        Some(Value::Number(_)) => {
            let id = CardId(req_u64(ID, p, "to")?);
            s.stack().card_index(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?
        }
        Some(Value::String(word)) => match word.as_str() {
            "next" if here + 1 < n => here + 1,
            "next" if wrap => 0,
            "next" => here,
            "previous" | "prev" if here > 0 => here - 1,
            "previous" | "prev" if wrap => n.saturating_sub(1),
            "previous" | "prev" => here,
            "first" => 0,
            "last" => n.saturating_sub(1),
            name => cards.iter().position(|c| c.name == name).ok_or_else(|| EngineError::NotFound(format!("card named `{name}`")))?,
        },
        _ => {
            let _ = req_str(ID, p, "to")?;
            return Err(EngineError::BadParams { cmd: ID, msg: "`to` must be a word, a card id or a card name".into() });
        }
    };
    let id = cards.get(target).map(|c| c.id).ok_or_else(|| EngineError::NotFound("card".into()))?;
    s.selection.clear();
    let said = s.output.len();
    super::browse::arrive(s, id, 0)?;
    let mut r = json!({"id": id.0, "index": target});
    let failed = super::failures::said_since(s, said);
    if !failed.is_empty() {
        r["failed"] = failed.into();
    }
    Ok(r)
}

fn rename(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "card.rename";
    let id = card_or_current(ID, s, p)?;
    let name = req_str(ID, p, "name")?.to_string();
    if let Some(c) = s.stack_mut().card_mut(id) {
        c.name = name;
    }
    Ok(Value::Null)
}

fn move_card(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "card.move";
    let id = card_or_current(ID, s, p)?;
    let to = req_u64(ID, p, "to")? as usize;
    let st = s.stack_mut();
    let from = st.card_index(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    if to >= st.cards.len() {
        return Err(EngineError::BadParams { cmd: ID, msg: format!("`to` must be below {}", st.cards.len()) });
    }
    let card = st.cards.remove(from);
    st.cards.insert(to, card);
    Ok(Value::Null)
}

fn delete(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "card.delete";
    let id = card_or_current(ID, s, p)?;
    let st = s.stack_mut();
    if st.cards.len() <= 1 {
        return Err(EngineError::Refused("a stack keeps at least one card".into()));
    }
    let at = st.card_index(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    st.cards.remove(at);
    st.forget_leads_to(id);
    st.sections.retain(|sec| sec.starts_at != id);
    if s.current == id {
        let next = s.stack().cards.get(at.min(s.stack().cards.len() - 1)).map(|c| c.id);
        if let Some(next) = next {
            s.current = next;
        }
    }
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn go_wraps_and_finds_by_name() {
        let mut s = Session::untitled();
        let a = s.current.0;
        let b = s.execute("card.new", &json!({})).unwrap()["id"].as_u64().unwrap();
        s.execute("card.rename", &json!({"name": "Results"})).unwrap();
        assert_eq!(s.execute("card.go", &json!({"to": "next"})).unwrap()["id"], json!(a));
        assert_eq!(s.execute("card.go", &json!({"to": "previous"})).unwrap()["id"], json!(b));
        assert_eq!(s.execute("card.go", &json!({"to": "next", "wrap": false})).unwrap()["id"], json!(b));
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        assert_eq!(s.execute("card.go", &json!({"to": "Results"})).unwrap()["id"], json!(b));
        assert!(s.execute("card.go", &json!({"to": "Nowhere"})).is_err());
        assert!(s.execute("card.go", &json!({"to": true})).is_err());
    }

    #[test]
    fn move_and_delete() {
        let mut s = Session::untitled();
        let a = s.current.0;
        let b = s.execute("card.new", &json!({})).unwrap()["id"].as_u64().unwrap();
        s.execute("card.move", &json!({"id": b, "to": 0})).unwrap();
        assert_eq!(s.stack().cards[0].id.0, b);
        s.execute("card.delete", &json!({"id": b})).unwrap();
        assert_eq!(s.current.0, a);
        assert!(s.execute("card.delete", &json!({})).is_err());
    }

    #[test]
    fn duplicate_copies_widgets_with_new_ids() {
        let mut s = Session::untitled();
        let w = s.execute("widget.add", &json!({"kind": "frame"})).unwrap()["id"].as_u64().unwrap();
        s.execute("widget.add", &json!({"kind": "button", "parent": w})).unwrap();
        let first = s.current;
        let copy = s.execute("card.duplicate", &json!({})).unwrap()["id"].as_u64().unwrap();
        assert_eq!(s.current.0, copy);
        assert_eq!(s.stack().cards[1].name, "Card 1 copy");
        let ids = |c: &hs_doc::Card| {
            let mut v = Vec::new();
            for w in &c.widgets {
                w.walk(&mut |w| v.push(w.id));
            }
            v
        };
        let (a, b) = (ids(s.stack().card(first).unwrap()), ids(&s.stack().cards[1]));
        assert_eq!(a.len(), 2);
        assert_eq!(b.len(), 2);
        assert!(a.iter().all(|id| !b.contains(id)));
        assert_eq!(s.stack().problems(), vec![]);
    }

    #[test]
    fn background_mark_and_transition() {
        let mut s = Session::untitled();
        let bg = s.execute("background.new", &json!({})).unwrap()["id"].as_u64().unwrap();
        s.execute("card.setBackground", &json!({"background": bg})).unwrap();
        assert_eq!(s.stack().cards[0].background.0, bg);
        assert!(s.execute("card.setBackground", &json!({"background": 999})).is_err());
        assert_eq!(s.execute("card.mark", &json!({})).unwrap()["marked"], json!(true));
        assert_eq!(s.execute("card.mark", &json!({})).unwrap()["marked"], json!(false));
        s.execute("card.transition", &json!({"kind": "pushLeft", "durationMs": 400})).unwrap();
        assert_eq!(s.stack().cards[0].transition.map(|t| t.duration_ms), Some(400));
        assert!(s.execute("card.transition", &json!({"kind": "spin"})).is_err());
        s.execute("card.transition", &json!({"kind": null})).unwrap();
        assert!(s.stack().cards[0].transition.is_none());
    }
}
