//! The plan of a card and of what is on it, in plain words: what each is for and what should
//! happen. People write it while they think, agents read it to know what is meant, and an app that
//! is built has none of it.

use hs_doc::{Card, CardId, Plan, Widget};
use hs_runtime::Target;
use serde_json::{Map, Value as Json, json};

use super::CommandSpec;
use super::browse::{describe, target_of};
use super::params::{opt_bool, opt_str, opt_u64};
use super::sheet::{leads_json, sheet_json};
use crate::{EngineError, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "plan.set",
            "Write the plan",
            "{target?: widget id | \"card\" | {\"card\": id or name} (default the card), purpose?: what it is for, behaviour?: what should happen} (plain words, kept with the stack while it is made and left out of a built app; an empty text takes one away. An agent can fill in what is empty, but not change what is written)",
            true,
            set
        ),
        spec!(
            "plan.get",
            "Read the plan",
            "{card?: card id (default current), all?: bool (every card)} (what people wrote about each card and object, where each leads, and what is on the card's sheet, made or not: [{card, name, purpose, behaviour, leads: [{to, name, when?, transition?}], sheet: [{item, what, name, is, text, ..}], objects: [{id, name, kind, purpose, behaviour, leads}], notes?: what is still to be done, as note.list}])",
            false,
            get
        ),
    ]
}

fn set(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "plan.set";
    let t = target_of(ID, s, p)?;
    if let Target::Widget(id) = t
        && s.stack().is_mirrored(id)
    {
        return Err(EngineError::Refused("a part of a component's copy has no plan of its own: write it about the copy, or on the component".into()));
    }
    let texts = [opt_str(ID, p, "purpose")?, opt_str(ID, p, "behaviour")?].map(|t| t.map(|t| t.trim().to_string()));
    let (agent, who) = (s.is_agent(), describe(s.stack(), t));
    let st = s.stack_mut();
    let plan: Option<&mut Plan> = match t {
        Target::Widget(id) => st.find_widget_mut(id).map(|w| &mut w.plan),
        Target::Card(id) => st.card_mut(id).map(|c| &mut c.plan),
        _ => return Err(EngineError::BadParams { cmd: ID, msg: "a plan is written about a card or an object".into() }),
    };
    let plan = plan.ok_or_else(|| EngineError::NotFound(who.clone()))?;
    for (now, text) in [&mut plan.purpose, &mut plan.behaviour].into_iter().zip(texts) {
        let Some(text) = text else { continue };
        if agent && !now.is_empty() && *now != text {
            return Err(EngineError::Refused(format!("something is already written about {who}: tell the person what you would change")));
        }
        *now = text;
    }
    Ok(Json::Null)
}

fn texts(s: &Session, plan: &Plan) -> Map<String, Json> {
    let all = [("purpose", &plan.purpose), ("behaviour", &plan.behaviour)];
    let mut all: Map<String, Json> = all.into_iter().filter(|(_, t)| !t.is_empty()).map(|(k, t)| (k.to_string(), json!(t))).collect();
    if !plan.leads.is_empty() {
        all.insert("leads".into(), leads_json(s, &plan.leads));
    }
    if !plan.sheet.is_empty() {
        all.insert("sheet".into(), sheet_json(s, &plan.sheet));
    }
    all
}

pub(crate) fn of_card(s: &Session, c: &Card) -> Json {
    let mut objects = Vec::new();
    let mut look = |w: &Widget| {
        if !w.plan.is_empty() {
            let mut one = texts(s, &w.plan);
            one.extend([("id".to_string(), json!(w.id.0)), ("name".into(), json!(w.name)), ("kind".into(), json!(w.kind))]);
            objects.push(Json::Object(one));
        }
    };
    c.widgets.iter().for_each(|w| w.walk(&mut |w| look(w)));
    let mut card = texts(s, &c.plan);
    let notes = super::note::on_card(s.stack(), c.id, false);
    if !notes.is_empty() {
        card.insert("notes".into(), Json::Array(notes));
    }
    card.extend([("card".to_string(), json!(c.id.0)), ("name".into(), json!(c.name)), ("objects".into(), Json::Array(objects))]);
    Json::Object(card)
}

fn get(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "plan.get";
    if opt_bool(ID, p, "all")?.unwrap_or(false) {
        return Ok(s.stack().cards.iter().map(|c| of_card(s, c)).collect());
    }
    let id = opt_u64(ID, p, "card")?.map_or(s.current, CardId);
    let card = s.stack().card(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    Ok(json!([of_card(s, card)]))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn a_plan_is_written_read_and_left_out_of_an_app() {
        let mut s = Session::untitled();
        let card = s.current;
        let id = s.execute("widget.add", &json!({"kind": "rectangle", "name": "Lamp"})).unwrap()["id"].as_u64().unwrap();
        s.execute("plan.set", &json!({"purpose": " Where the story begins \n"})).unwrap();
        s.execute("plan.set", &json!({"target": id, "purpose": "Shows the way", "behaviour": "Press it and the light sweeps once"})).unwrap();
        let read = s.execute("plan.get", &json!({})).unwrap();
        let lamp =
            json!({"id": id, "name": "Lamp", "kind": "rectangle", "purpose": "Shows the way", "behaviour": "Press it and the light sweeps once"});
        assert_eq!(read, json!([{"card": card.0, "name": "Card 1", "purpose": "Where the story begins", "objects": [lamp]}]));
        // It is one undo step, and an app that is built has none of it.
        let app = crate::cmd::release::for_release(&s.file);
        assert!(!app.stack.is_planned(card) && s.stack().is_planned(card));
        s.execute("plan.set", &json!({"target": id, "purpose": "", "behaviour": ""})).unwrap();
        assert_eq!(s.execute("plan.get", &json!({"all": true})).unwrap()[0]["objects"], json!([]));
        assert!(s.undo());
        assert_eq!(s.execute("plan.get", &json!({"all": true})).unwrap()[0]["objects"], json!([lamp]));
        let why = s.execute("plan.set", &json!({"target": "stack", "purpose": "x"})).unwrap_err().to_string();
        assert!(why.contains("a card or an object"), "{why}");
    }

    #[test]
    fn an_agent_fills_in_what_is_empty() {
        let mut s = Session::untitled();
        s.execute("plan.set", &json!({"purpose": "Mine"})).unwrap();
        s.set_agent(true);
        s.execute("plan.set", &json!({"behaviour": "The title fades in"})).unwrap();
        let why = s.execute("plan.set", &json!({"purpose": "Better"})).unwrap_err().to_string();
        assert!(why.contains("already written"), "{why}");
        assert_eq!(s.stack().cards[0].plan.purpose, "Mine");
    }
}
