//! Notes pinned to what is on the cards (`hs_doc::note`): writing them, ticking them off, and what an agent may do
//! with them. A person's words are theirs, and so is saying that something is done.

use hs_doc::{CardId, Note, Stack, WidgetId};
use hs_geom::{Point, Rect};
use hs_layout::CardLayout;
use serde_json::{Value as Json, json};

use super::CommandSpec;
use super::params::{opt_bool, opt_f64, opt_str, parse, req_str, req_u64};
use crate::{EngineError, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "note.pin",
            "Pin a note",
            "{text: what should change, on?: an object's id or name (default the card itself), x?, y?: the spot, in the card's units (default its top left corner), card?: id or name (default current)} (stays with its object until it is ticked off; no part of the app. Returns {note: its number})",
            true,
            pin
        ),
        spec!(
            "note.change",
            "Change a note",
            "{note: its number, text?, done?: true ticks it off and false takes that back, reply?: what an agent says to it} (an agent can reply to a person's note, but neither change its words nor tick it off)",
            true,
            change
        ),
        spec!("note.remove", "Take notes away", "{notes: [number]} (an agent: only its own)", true, remove),
        spec!(
            "note.list",
            "Read the notes",
            "{card?: id or name (default every card), done?: true for those ticked off as well} (what the person wants changed, each with where it is: [{note, card, name, on: {id, name} or null for the card itself, gone?: true when its object is, x, y, text, reply?, done?, byAgent?}])",
            false,
            list
        ),
    ]
}

fn gone(n: u32) -> EngineError {
    EngineError::NotFound(format!("note {n}"))
}

fn number(cmd: &'static str, p: &Json) -> Result<u32> {
    let n = req_u64(cmd, p, "note")?;
    u32::try_from(n).map_err(|_| EngineError::NotFound(format!("note {n}")))
}

/// The card `v` names, by its id or its name.
fn card_named(cmd: &'static str, stack: &Stack, v: &Json) -> Result<CardId> {
    let found = match v {
        Json::Number(n) => stack.cards.iter().find(|c| n.as_u64() == Some(c.id.0)),
        Json::String(name) => stack.cards.iter().find(|c| c.name.eq_ignore_ascii_case(name.trim())),
        _ => return Err(EngineError::BadParams { cmd, msg: "`card` is a card's id or its name".into() }),
    };
    found.map(|c| c.id).ok_or_else(|| EngineError::NotFound(format!("card {v}")))
}

/// The object `v` names on a card laid out as `layout`, by its id or its name.
fn object(cmd: &'static str, stack: &Stack, layout: &CardLayout, v: &Json) -> Result<WidgetId> {
    // The front-most of those that are called the same, as everywhere.
    let named = |name: &str| {
        let is = |id: WidgetId| stack.find_widget(id).is_some_and(|(_, w)| w.name.eq_ignore_ascii_case(name.trim()));
        layout.placed.iter().rev().map(|p| p.id).find(|id| is(*id))
    };
    let found = match v {
        Json::Number(n) => n.as_u64().map(WidgetId).filter(|id| layout.placed(*id).is_some()),
        Json::String(name) => named(name),
        _ => return Err(EngineError::BadParams { cmd, msg: "`on` is an object's id or its name".into() }),
    };
    found.ok_or_else(|| EngineError::NotFound(format!("an object {v} on that card")))
}

/// Where a note is on its card, laid out as `layout`: in the card's units. None when its object is gone.
pub fn spot(stack: &Stack, layout: &CardLayout, note: &Note) -> Option<Point> {
    let [across, down] = note.at;
    let within = |r: Rect| Point::new(r.x0 + across * r.width(), r.y0 + down * r.height());
    match note.on {
        None => Some(within(Rect::from_origin_size(Point::ZERO, stack.card_size))),
        Some(id) => layout.placed(id).map(|p| p.transform * within(p.rect)),
    }
}

fn pin(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "note.pin";
    let text = req_str(ID, p, "text")?.trim().to_string();
    if text.is_empty() {
        return Err(EngineError::BadParams { cmd: ID, msg: "`text` says what should change".into() });
    }
    let stack = s.stack();
    let card = p.get("card").filter(|v| !v.is_null()).map_or(Ok(s.current), |v| card_named(ID, stack, v))?;
    let layout = hs_layout::layout_card(stack, card).ok_or_else(|| EngineError::NotFound(card.to_string()))?;
    let on = p.get("on").filter(|v| !v.is_null()).map(|v| object(ID, stack, &layout, v)).transpose()?;
    let at = opt_f64(ID, p, "x")?.zip(opt_f64(ID, p, "y")?).map(|(x, y)| Point::new(x, y));
    let whole = Rect::from_origin_size(Point::ZERO, stack.card_size);
    let at = at.map_or([0.0, 0.0], |at| match on.and_then(|id| layout.placed(id)) {
        Some(p) => hs_doc::note::part_of(p.rect, p.local(at)),
        None => hs_doc::note::part_of(whole, at),
    });
    let (n, by_agent) = (stack.next_note(), s.is_agent());
    s.stack_mut().notes.push(Note { n, card, on, at, text, reply: String::new(), done: false, by_agent });
    Ok(json!({"note": n}))
}

fn change(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "note.change";
    let (n, agent) = (number(ID, p)?, s.is_agent());
    let (text, reply) = (opt_str(ID, p, "text")?.map(str::trim), opt_str(ID, p, "reply")?.map(str::trim));
    let done = opt_bool(ID, p, "done")?;
    let note = s.stack_mut().note_mut(n).ok_or_else(|| gone(n))?;
    if agent && !note.by_agent && (text.is_some_and(|t| t != note.text) || done.is_some_and(|d| d != note.done)) {
        return Err(EngineError::Refused(format!(
            "note {n} is the person's: they change it and tick it off. Say what you did, or would do, in `reply`"
        )));
    }
    if text == Some("") {
        return Err(EngineError::BadParams { cmd: ID, msg: "a note says something; note.remove takes it away".into() });
    }
    if let Some(text) = text {
        note.text = text.to_string();
    }
    if let Some(reply) = reply {
        note.reply = reply.to_string();
    }
    note.done = done.unwrap_or(note.done);
    Ok(Json::Null)
}

fn remove(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "note.remove";
    let all: Vec<u32> = parse(ID, "notes", p.get("notes").unwrap_or(&Json::Null))?;
    let agent = s.is_agent();
    for n in &all {
        let note = s.stack().note(*n).ok_or_else(|| gone(*n))?;
        if agent && !note.by_agent {
            return Err(EngineError::Refused(format!("note {n} is the person's to take away")));
        }
    }
    s.stack_mut().notes.retain(|x| !all.contains(&x.n));
    Ok(Json::Null)
}

fn list(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "note.list";
    let stack = s.stack();
    let only = p.get("card").filter(|v| !v.is_null()).map(|v| card_named(ID, stack, v)).transpose()?;
    let ticked = opt_bool(ID, p, "done")?.unwrap_or(false);
    let cards = stack.cards.iter().filter(|c| only.is_none_or(|o| o == c.id));
    Ok(cards.flat_map(|c| on_card(stack, c.id, ticked)).collect())
}

/// The notes on `card`, for whoever reads them; with those that are ticked off when `ticked`.
pub(crate) fn on_card(stack: &Stack, card: CardId, ticked: bool) -> Vec<Json> {
    let mut notes = stack.notes.iter().filter(|x| x.card == card && (ticked || !x.done)).peekable();
    if notes.peek().is_none() {
        return Vec::new();
    }
    let layout = hs_layout::layout_card(stack, card);
    let one = |x: &Note| {
        let on = x.on.and_then(|id| stack.find_widget(id)).map(|(_, w)| json!({"id": w.id.0, "name": w.name}));
        let mut o = json!({"note": x.n, "card": card.0, "name": stack.card(card).map(|c| c.name.as_str()), "text": x.text, "on": on});
        if x.on.is_some() && on.is_none() {
            o["gone"] = json!(true);
        }
        if let Some(at) = layout.as_ref().and_then(|l| spot(stack, l, x)) {
            (o["x"], o["y"]) = (json!(at.x.round()), json!(at.y.round()));
        }
        if !x.reply.is_empty() {
            o["reply"] = json!(x.reply);
        }
        for (key, so) in [("done", x.done), ("byAgent", x.by_agent)] {
            if so {
                o[key] = json!(true);
            }
        }
        o
    };
    notes.map(one).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::Session;

    fn run(s: &mut Session, cmd: &str, p: Value) -> Value {
        s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"))
    }

    fn why(s: &mut Session, cmd: &str, p: Value) -> String {
        s.execute(cmd, &p).map(|v| panic!("{cmd} {p} worked: {v}")).unwrap_err().to_string()
    }

    #[test]
    fn a_note_stays_where_it_was_pinned_on_its_object() {
        let mut s = Session::untitled();
        let id =
            run(&mut s, "widget.add", json!({"kind": "rectangle", "name": "Lamp", "x": 100, "y": 100, "width": 200, "height": 100}))["id"].clone();
        assert_eq!(run(&mut s, "note.pin", json!({"text": " Too dark \n", "on": "lamp", "x": 150, "y": 200})), json!({"note": 1}));
        run(&mut s, "note.pin", json!({"text": "Something is missing here", "x": 400, "y": 300}));
        run(&mut s, "note.pin", json!({"text": "Rounder", "on": id}));
        let read = run(&mut s, "note.list", json!({}));
        assert_eq!(
            read[0],
            json!({"note": 1, "card": s.current.0, "name": "Card 1", "on": {"id": id, "name": "Lamp"}, "x": 150.0, "y": 200.0, "text": "Too dark"})
        );
        assert_eq!((&read[1]["on"], &read[1]["x"], &read[2]["x"]), (&Value::Null, &json!(400.0), &json!(100.0)));
        assert_eq!(run(&mut s, "plan.get", json!({}))[0]["notes"], read);

        // Moved, made bigger and turned, it is still at the same place of the lamp.
        run(&mut s, "widget.set", json!({"id": id, "x": 0, "y": 0, "width": 400, "height": 400, "rotation": 90}));
        let at = run(&mut s, "note.list", json!({}))[0].clone();
        assert_eq!((at["x"].as_f64(), at["y"].as_f64()), (Some(0.0), Some(100.0)), "{at}");
        // Without its object it is still there to be read.
        run(&mut s, "widget.delete", json!({"ids": [id]}));
        let left = run(&mut s, "note.list", json!({}))[0].clone();
        assert_eq!((&left["gone"], &left["text"], left.get("x")), (&json!(true), &json!("Too dark"), None));

        run(&mut s, "note.change", json!({"note": 1, "text": "A brighter lamp", "done": true}));
        assert_eq!(run(&mut s, "note.list", json!({})).as_array().map(Vec::len), Some(2));
        assert_eq!(run(&mut s, "note.list", json!({"done": true}))[0]["done"], json!(true));
        run(&mut s, "note.remove", json!({"notes": [2, 3]}));
        assert!(s.undo() && s.stack().notes.len() == 3, "one step");
        for (cmd, p, says) in [
            ("note.pin", json!({"text": "  "}), "what should change"),
            ("note.pin", json!({"text": "x", "on": "Nobody"}), "Nobody"),
            ("note.pin", json!({"text": "x", "card": "Nowhere"}), "Nowhere"),
            ("note.change", json!({"note": 1, "text": ""}), "note.remove"),
            ("note.change", json!({"note": 9, "done": true}), "note 9"),
            ("note.remove", json!({"notes": [1, 9]}), "note 9"),
        ] {
            let w = why(&mut s, cmd, p.clone());
            assert!(w.contains(says), "{cmd} {p}: {w}");
        }
        assert!(crate::cmd::release::for_release(&s.file).stack.notes.is_empty(), "a built app has none");
    }

    #[test]
    fn an_agent_replies_and_leaves_the_rest_to_the_person() {
        let mut s = Session::untitled();
        run(&mut s, "note.pin", json!({"text": "Warmer"}));
        s.set_agent(true);
        run(&mut s, "note.change", json!({"note": 1, "reply": "Orange, or red?"}));
        assert_eq!(s.stack().notes[0].reply, "Orange, or red?");
        assert!(why(&mut s, "note.change", json!({"note": 1, "done": true})).contains("the person's"));
        assert!(why(&mut s, "note.change", json!({"note": 1, "text": "Colder"})).contains("the person's"));
        assert!(why(&mut s, "note.remove", json!({"notes": [1]})).contains("the person's"));
        run(&mut s, "note.pin", json!({"text": "This word is spelled with two l"}));
        assert!(s.stack().notes[1].by_agent);
        run(&mut s, "note.change", json!({"note": 2, "done": true}));
        run(&mut s, "note.remove", json!({"notes": [2]}));
    }
}
