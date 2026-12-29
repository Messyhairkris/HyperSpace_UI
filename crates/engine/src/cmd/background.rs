//! Background commands: the master layouts cards share.

use hs_doc::{Background, BackgroundId, Color, Logic};
use serde_json::{Value, json};

use super::CommandSpec;
use super::params::{opt_bool, opt_str, opt_u64, parse, req_u64};
use crate::{EngineError, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "background.new",
            "New background",
            "{name?, fill?: \"#rrggbb\", assign?: bool} (an empty background; with assign, the current card moves onto it; returns {id})",
            true,
            new
        ),
        spec!("background.set", "Change background", "{id?: background id (default the current card's), name?, fill?: \"#rrggbb\"}", true, set),
        spec!("background.delete", "Delete background", "{id} (refused while a card uses it)", true, delete),
    ]
}

fn current_background(s: &Session) -> Result<BackgroundId> {
    s.stack().card(s.current).map(|c| c.background).ok_or_else(|| EngineError::NotFound(s.current.to_string()))
}

fn new(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "background.new";
    let fill: Color = match p.get("fill") {
        Some(v) if !v.is_null() => parse(ID, "fill", v)?,
        _ => Color::WHITE,
    };
    let assign = opt_bool(ID, p, "assign")?.unwrap_or(false);
    let st = s.stack_mut();
    let id = BackgroundId(st.alloc_id());
    let name = opt_str(ID, p, "name")?.map_or_else(|| format!("Background {}", st.backgrounds.len() + 1), str::to_string);
    st.backgrounds.push(Background { id, name, fill, widgets: Vec::new(), logic: Logic::default() });
    if assign {
        let current = s.current;
        if let Some(c) = s.stack_mut().card_mut(current) {
            c.background = id;
            c.overrides.clear();
        }
    }
    Ok(json!({"id": id.0}))
}

fn set(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "background.set";
    let id = match opt_u64(ID, p, "id")? {
        Some(n) => BackgroundId(n),
        None => current_background(s)?,
    };
    let fill: Option<Color> = match p.get("fill") {
        Some(v) if !v.is_null() => Some(parse(ID, "fill", v)?),
        _ => None,
    };
    let name = opt_str(ID, p, "name")?.map(str::to_string);
    let bg = s.stack_mut().background_mut(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    if let Some(n) = name {
        bg.name = n;
    }
    if let Some(f) = fill {
        bg.fill = f;
    }
    Ok(Value::Null)
}

fn delete(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "background.delete";
    let id = BackgroundId(req_u64(ID, p, "id")?);
    let st = s.stack_mut();
    if st.background(id).is_none() {
        return Err(EngineError::NotFound(id.to_string()));
    }
    let users = st.cards.iter().filter(|c| c.background == id).count();
    if users > 0 {
        return Err(EngineError::Refused(format!("{id} is used by {users} card(s)")));
    }
    st.backgrounds.retain(|b| b.id != id);
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn new_assign_set_delete() {
        let mut s = Session::untitled();
        let old = s.stack().backgrounds[0].id.0;
        let id = s.execute("background.new", &json!({"name": "Dark", "fill": "#101010", "assign": true})).unwrap()["id"].as_u64().unwrap();
        assert_eq!(s.stack().cards[0].background.0, id);
        s.execute("background.set", &json!({"name": "Night"})).unwrap();
        assert_eq!(s.stack().backgrounds[1].name, "Night");
        assert!(s.execute("background.delete", &json!({"id": id})).is_err());
        s.execute("background.delete", &json!({"id": old})).unwrap();
        assert_eq!(s.stack().backgrounds.len(), 1);
        assert!(s.execute("background.set", &json!({"fill": "nope"})).is_err());
    }
}
