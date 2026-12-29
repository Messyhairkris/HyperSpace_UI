//! Card-sorter sections: named runs of cards.

use hs_doc::{CardId, Section, SectionId};
use serde_json::{Value, json};

use super::CommandSpec;
use super::params::{opt_str, opt_u64, req_str, req_u64};
use crate::{EngineError, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!("section.new", "New section", "{at?: card id (default current), name?} (a section starting at that card; returns {id})", true, new),
        spec!("section.rename", "Rename section", "{id, name}", true, rename),
        spec!("section.delete", "Delete section", "{id} (its cards stay)", true, delete),
    ]
}

fn new(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "section.new";
    let at = opt_u64(ID, p, "at")?.map_or(s.current, CardId);
    let st = s.stack_mut();
    if st.card(at).is_none() {
        return Err(EngineError::NotFound(at.to_string()));
    }
    if st.sections.iter().any(|sec| sec.starts_at == at) {
        return Err(EngineError::Refused(format!("a section already starts at {at}")));
    }
    let id = SectionId(st.alloc_id());
    let name = opt_str(ID, p, "name")?.map_or_else(|| format!("Section {}", st.sections.len() + 1), str::to_string);
    st.sections.push(Section { id, name, starts_at: at });
    Ok(json!({"id": id.0}))
}

fn rename(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "section.rename";
    let id = SectionId(req_u64(ID, p, "id")?);
    let name = req_str(ID, p, "name")?.to_string();
    let sec = s.stack_mut().sections.iter_mut().find(|x| x.id == id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    sec.name = name;
    Ok(Value::Null)
}

fn delete(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "section.delete";
    let id = SectionId(req_u64(ID, p, "id")?);
    let st = s.stack_mut();
    let before = st.sections.len();
    st.sections.retain(|x| x.id != id);
    if st.sections.len() == before {
        return Err(EngineError::NotFound(id.to_string()));
    }
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn sections_start_at_cards() {
        let mut s = Session::untitled();
        let id = s.execute("section.new", &json!({"name": "Intro"})).unwrap()["id"].as_u64().unwrap();
        assert!(s.execute("section.new", &json!({})).is_err());
        s.execute("section.rename", &json!({"id": id, "name": "Welcome"})).unwrap();
        assert_eq!(s.stack().sections[0].name, "Welcome");
        s.execute("section.delete", &json!({"id": id})).unwrap();
        assert!(s.stack().sections.is_empty());
        assert!(s.execute("section.delete", &json!({"id": id})).is_err());
    }
}
