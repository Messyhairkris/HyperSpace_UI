//! A card's sheet in the plan: boxes for what is not made yet, notes, links and pictures; what leads where; the
//! map of all cards; and making the real thing of a box. An agent can add to a sheet, but what a person put
//! there it neither changes nor takes away.

use hs_doc::{Card, CardId, Item, Lead, Plan, Sketched, Thing, Transition, TransitionKind, WidgetId};
use hs_geom::{Point, Rect, Size};
use hs_runtime::Target;
use serde_json::{Value as Json, json};

use super::CommandSpec;
use super::browse::target_of;
use super::params::{opt_bool, opt_f64, opt_str, opt_u64, parse};
use crate::{EngineError, Result, Session, spec};

/// The smallest side something on a sheet has.
const LEAST: f64 = 12.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "plan.draw",
            "Put on the sheet",
            "{what: \"box\"|\"note\"|\"link\"|\"picture\", x, y, width?, height?, card?: card id or name (default current), name?: what a box is called, is?: \"unsure\"|\"button\"|\"text\"|\"textInput\"|\"checkbox\"|\"toggle\"|\"slider\"|\"list\"|\"picture\"|\"area\", text?: a note's words, or what is meant by a link or picture, address?: a link's, media?: a picture's, purpose?, behaviour?} (on a card's plan, in its units, on the card or beside it; no part of the app. Returns {item})",
            true,
            draw
        ),
        spec!(
            "plan.change",
            "Change on the sheet",
            "{item, card?, and what changes: x, y, width, height, name, is, text, address, media, crop: [left, top, right, bottom] as parts of 1 or null, purpose, behaviour}",
            true,
            change
        ),
        spec!("plan.erase", "Take off the sheet", "{items: [item], card?}", true, erase),
        spec!(
            "plan.lead",
            "Say where it leads",
            "{target?: as plan.set (default the card), or item?: on the card's sheet, card?: id or name of the card whose sheet that is, to: card id or name, or new: the name of a card to be made for it, when?: in plain words, transition?: {kind, durationMs?} | null, off?: true takes it away} (an arrow on the map of the cards, dashed until a rule does it)",
            true,
            lead
        ),
        spec!("plan.place", "Move on the map", "{card, x?, y?} (without a place, back where it stands by itself)", true, place),
        spec!(
            "plan.make",
            "Make what was planned",
            "{item, card?, is?: as plan.draw} (makes the real thing of a box, at its place and size, with its name; what was written about it and where it leads goes along. Returns {id, parts?: as widget.prebuilt})",
            true,
            make
        ),
        spec!(
            "plan.map",
            "Read the map",
            "{} (what leads where: {cards: [{card, name, x, y}], ways: [{from, to, who, when, transition, built}]}; `built` when a rule or a script does it)",
            false,
            read_map
        ),
    ]
}

/// The card a sheet belongs to.
fn sheet_of(cmd: &'static str, s: &Session, p: &Json) -> Result<CardId> {
    let named = p.get("card").filter(|v| v.is_string());
    if named.is_some() {
        return card_named(cmd, s, named);
    }
    let id = opt_u64(cmd, p, "card")?.map_or(s.current, CardId);
    s.stack().card(id).map(|c| c.id).ok_or_else(|| EngineError::NotFound(id.to_string()))
}

fn card_mut(s: &mut Session, id: CardId) -> Result<&mut Card> {
    s.stack_mut().card_mut(id).ok_or_else(|| EngineError::NotFound(id.to_string()))
}

fn number(cmd: &'static str, p: &Json) -> Result<u32> {
    let n = opt_u64(cmd, p, "item")?.and_then(|n| u32::try_from(n).ok());
    n.ok_or_else(|| EngineError::BadParams { cmd, msg: "`item` is required: its number on the sheet".into() })
}

fn no_item(n: u32) -> EngineError {
    EngineError::NotFound(format!("item {n} on this sheet (what is made already is given as `target`)"))
}

/// Refuses an agent what a person put there.
fn may_change(agent: bool, i: &Item) -> Result<()> {
    if agent && !i.by_agent {
        return Err(EngineError::Refused(format!("item {} was put there by the person: tell them what you would change", i.n)));
    }
    Ok(())
}

/// How big something is that was only clicked.
pub fn usual_size(what: Sketched) -> Size {
    match what {
        Sketched::Box => Size::new(140.0, 44.0),
        Sketched::Note => Size::new(170.0, 90.0),
        Sketched::Link => Size::new(190.0, 56.0),
        Sketched::Picture => Size::new(180.0, 130.0),
    }
}

/// Takes the words of `p` into `i`. An agent (`fill`) may fill in what is empty on what is not its own.
fn words(cmd: &'static str, i: &mut Item, p: &Json, fill: bool) -> Result<()> {
    let n = i.n;
    let take = |now: &mut String, key: &str| -> Result<()> {
        let Some(text) = opt_str(cmd, p, key)? else { return Ok(()) };
        let text = text.trim();
        if fill && !now.is_empty() && now != text {
            return Err(EngineError::Refused(format!("`{key}` of item {n} is written by the person: tell them what you would change")));
        }
        *now = text.to_string();
        Ok(())
    };
    take(&mut i.name, "name")?;
    take(&mut i.text, "text")?;
    take(&mut i.purpose, "purpose")?;
    take(&mut i.behaviour, "behaviour")?;
    take(&mut i.address, "address")?;
    take(&mut i.media, "media")
}

/// Whether a link leads to the web and nowhere else: a plan may come from somebody else.
fn web_only(cmd: &'static str, i: &Item) -> Result<()> {
    let lower = i.address.to_ascii_lowercase();
    if i.address.is_empty() || lower.starts_with("https://") || lower.starts_with("http://") {
        return Ok(());
    }
    Err(EngineError::BadParams { cmd, msg: "a link's address begins with https:// or http://".into() })
}

fn has_media(s: &Session, i: &Item) -> Result<()> {
    if i.media.is_empty() || s.file.media.contains_key(&i.media) {
        return Ok(());
    }
    Err(EngineError::NotFound(format!("media `{}` in this stack", i.media)))
}

fn crop(cmd: &'static str, p: &Json) -> Result<Option<Option<[f64; 4]>>> {
    let Some(v) = p.get("crop") else { return Ok(None) };
    if v.is_null() {
        return Ok(Some(None));
    }
    let c: [f64; 4] = parse(cmd, "crop", v)?;
    let sound = c.iter().all(|n| (0.0..=1.0).contains(n)) && c[2] - c[0] >= 0.01 && c[3] - c[1] >= 0.01;
    if !sound {
        return Err(EngineError::BadParams { cmd, msg: "`crop` is [left, top, right, bottom], each from 0 to 1, left before right".into() });
    }
    Ok(Some((c != [0.0, 0.0, 1.0, 1.0]).then_some(c)))
}

fn draw(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "plan.draw";
    let card = sheet_of(ID, s, p)?;
    let what: Sketched = parse(ID, "what", p.get("what").unwrap_or(&Json::Null))?;
    let size = usual_size(what);
    let need = |v: Option<f64>, name: &str| v.ok_or_else(|| EngineError::BadParams { cmd: ID, msg: format!("`{name}` is required") });
    let at = Point::new(need(opt_f64(ID, p, "x")?, "x")?, need(opt_f64(ID, p, "y")?, "y")?);
    let size = Size::new(opt_f64(ID, p, "width")?.unwrap_or(size.width).max(LEAST), opt_f64(ID, p, "height")?.unwrap_or(size.height).max(LEAST));
    let n = s.stack().card(card).map_or(1, |c| c.plan.next_item());
    let mut item = Item::new(n, what, Rect::from_origin_size(at, size));
    item.by_agent = s.is_agent();
    if let Some(is) = p.get("is") {
        item.is = parse(ID, "is", is)?;
    }
    words(ID, &mut item, p, false)?;
    web_only(ID, &item)?;
    has_media(s, &item)?;
    card_mut(s, card)?.plan.sheet.push(item);
    Ok(json!({"item": n}))
}

fn change(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "plan.change";
    let (card, n, agent) = (sheet_of(ID, s, p)?, number(ID, p)?, s.is_agent());
    let mut item = s.stack().card(card).and_then(|c| c.plan.item(n)).cloned().ok_or_else(|| no_item(n))?;
    let others = agent && !item.by_agent;
    words(ID, &mut item, p, others)?;
    let side = |now: f64, v: Option<f64>| v.unwrap_or(now).max(LEAST);
    let f = item.frame;
    let at = Point::new(opt_f64(ID, p, "x")?.unwrap_or(f.x0), opt_f64(ID, p, "y")?.unwrap_or(f.y0));
    let frame = Rect::from_origin_size(at, Size::new(side(f.width(), opt_f64(ID, p, "width")?), side(f.height(), opt_f64(ID, p, "height")?)));
    let is: Thing = p.get("is").map_or(Ok(item.is), |v| parse(ID, "is", v))?;
    let crop = crop(ID, p)?.unwrap_or(item.crop);
    if frame != f || crop != item.crop || (is != item.is && item.is != Thing::Unsure) {
        may_change(agent, &item)?;
    }
    (item.frame, item.is, item.crop) = (frame, is, crop);
    web_only(ID, &item)?;
    has_media(s, &item)?;
    if let Some(now) = card_mut(s, card)?.plan.item_mut(n) {
        *now = item;
    }
    Ok(Json::Null)
}

fn erase(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "plan.erase";
    let (card, agent) = (sheet_of(ID, s, p)?, s.is_agent());
    let gone: Vec<u32> = parse(ID, "items", p.get("items").unwrap_or(&Json::Null))?;
    let plan = &mut card_mut(s, card)?.plan;
    for n in &gone {
        may_change(agent, plan.item(*n).ok_or_else(|| no_item(*n))?)?;
    }
    plan.sheet.retain(|i| !gone.contains(&i.n));
    Ok(Json::Null)
}

/// The card `v` names, by its id or its name.
fn card_named(cmd: &'static str, s: &Session, v: Option<&Json>) -> Result<CardId> {
    let cards = &s.stack().cards;
    let found = match v {
        Some(Json::Number(n)) => cards.iter().find(|c| n.as_u64() == Some(c.id.0)),
        Some(Json::String(name)) => cards.iter().find(|c| c.name.eq_ignore_ascii_case(name.trim())),
        _ => return Err(EngineError::BadParams { cmd, msg: "`to` is required: a card's id or its name".into() }),
    };
    found.map(|c| c.id).ok_or_else(|| EngineError::NotFound(format!("card {}", v.unwrap_or(&Json::Null))))
}

fn how(cmd: &'static str, v: &Json) -> Result<Option<Transition>> {
    if v.is_null() {
        return Ok(None);
    }
    let kind: TransitionKind = parse(cmd, "transition.kind", v.get("kind").unwrap_or(&Json::Null))?;
    let duration = opt_u64(cmd, v, "durationMs")?.unwrap_or(300).min(5000);
    Ok(Some(Transition { kind, duration_ms: duration as u32 }))
}

/// The leads of what `p` names: an item of a sheet, an object or a card.
fn leads_mut<'a>(cmd: &'static str, s: &'a mut Session, p: &Json) -> Result<&'a mut Vec<Lead>> {
    if p.get("item").is_some() {
        let (card, n) = (sheet_of(cmd, s, p)?, number(cmd, p)?);
        return card_mut(s, card)?.plan.item_mut(n).map(|i| &mut i.leads).ok_or_else(|| no_item(n));
    }
    let t = target_of(cmd, s, p)?;
    if let Target::Widget(id) = t
        && s.stack().is_mirrored(id)
    {
        return Err(EngineError::Refused("a part of a component's copy has no plan of its own: say it about the copy".into()));
    }
    let plan: Option<&mut Plan> = match t {
        Target::Widget(id) => s.stack_mut().find_widget_mut(id).map(|w| &mut w.plan),
        Target::Card(id) => s.stack_mut().card_mut(id).map(|c| &mut c.plan),
        _ => return Err(EngineError::BadParams { cmd, msg: "a card, an object or an item of a sheet leads somewhere".into() }),
    };
    plan.map(|p| &mut p.leads).ok_or_else(|| EngineError::NotFound("what it is about".into()))
}

/// A card called `name` after the one shown, which stays shown.
fn new_card(s: &mut Session, name: &str) -> Result<CardId> {
    let here = s.current;
    let background = s.stack().card(here).map(|c| c.background).ok_or_else(|| EngineError::NotFound(here.to_string()))?;
    let id = s.stack_mut().add_card(Some(here), background).ok_or_else(|| EngineError::NotFound(background.to_string()))?;
    if !name.is_empty() {
        card_mut(s, id)?.name = name.to_string();
    }
    Ok(id)
}

fn lead(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "plan.lead";
    // Checked first: a card that is made for nothing would stay.
    leads_mut(ID, s, p)?;
    let to = match opt_str(ID, p, "new")? {
        Some(name) => new_card(s, name.trim())?,
        None => card_named(ID, s, p.get("to"))?,
    };
    let (off, agent) = (opt_bool(ID, p, "off")?.unwrap_or(false), s.is_agent());
    let when = opt_str(ID, p, "when")?.map(|t| t.trim().to_string());
    let transition = p.get("transition").map(|v| how(ID, v)).transpose()?;
    let leads = leads_mut(ID, s, p)?;
    let at = leads.iter().position(|l| l.to == to);
    if off {
        if agent {
            return Err(EngineError::Refused("where things lead is the person's to take away".into()));
        }
        leads.retain(|l| l.to != to);
        return Ok(Json::Null);
    }
    match at.and_then(|i| leads.get_mut(i)) {
        None => leads.push(Lead { to, when: when.unwrap_or_default(), transition: transition.flatten() }),
        Some(l) => {
            let other = when.as_ref().is_some_and(|w| !l.when.is_empty() && *w != l.when) || (transition.is_some() && l.transition.is_some());
            if agent && other {
                return Err(EngineError::Refused("this is said already: tell the person what you would change".into()));
            }
            l.when = when.unwrap_or_else(|| std::mem::take(&mut l.when));
            l.transition = transition.unwrap_or(l.transition);
        }
    }
    Ok(Json::Null)
}

fn place(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "plan.place";
    let card = sheet_of(ID, s, p)?;
    let at = opt_f64(ID, p, "x")?.zip(opt_f64(ID, p, "y")?).map(|(x, y)| [x, y]);
    card_mut(s, card)?.plan.place = at;
    Ok(Json::Null)
}

/// Runs another command as a part of this one: one step to undo.
fn within(s: &mut Session, id: &str, p: &Json) -> Result<Json> {
    let c = super::find_command(id).ok_or_else(|| EngineError::UnknownCommand(id.into()))?;
    (c.run)(s, p)
}

fn make(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "plan.make";
    let (card, n) = (sheet_of(ID, s, p)?, number(ID, p)?);
    let item = s.stack().card(card).and_then(|c| c.plan.item(n)).cloned().ok_or_else(|| no_item(n))?;
    if item.what != Sketched::Box {
        return Err(EngineError::Refused("only a box is something to be made; notes, links and pictures are to be read".into()));
    }
    let is: Thing = p.get("is").map_or(Ok(item.is), |v| parse(ID, "is", v))?;
    s.current = card;
    let f = item.frame;
    let name = if item.name.is_empty() { is.label().to_string() } else { item.name.clone() };
    let ready_made = match is {
        Thing::Button => "button",
        Thing::TextInput => "textInput",
        Thing::Checkbox => "checkbox",
        Thing::Toggle => "toggle",
        Thing::Slider => "slider",
        Thing::List => "list",
        _ => "",
    };
    let made = if ready_made.is_empty() {
        let kind = match is {
            Thing::Text => "text",
            Thing::Picture => "image",
            Thing::Window => "frame",
            _ => "rectangle",
        };
        let props = if is == Thing::Text { json!({"text": name}) } else { json!({}) };
        let mut q = json!({"kind": kind, "x": f.x0, "y": f.y0, "width": f.width(), "height": f.height(), "props": props});
        if is == Thing::Window {
            q["window"] = json!("popUp");
        }
        within(s, "widget.add", &q)?
    } else {
        let mut q = json!({"kind": ready_made, "x": f.x0, "y": f.y0, "width": f.width(), "height": f.height()});
        // Its words are its name until somebody says otherwise.
        if matches!(is, Thing::Button | Thing::Checkbox | Thing::TextInput) {
            q["words"] = json!(name);
        }
        within(s, "widget.prebuilt", &q)?
    };
    let id = made["id"].as_u64().map(WidgetId).ok_or_else(|| EngineError::NotFound("what was made".into()))?;
    let st = s.stack_mut();
    if let Some(w) = st.find_widget_mut(id) {
        w.name.clone_from(&name);
        w.plan = Plan { purpose: item.purpose, behaviour: item.behaviour, leads: item.leads, ..Plan::default() };
    }
    if let Some(c) = st.card_mut(card) {
        c.plan.sheet.retain(|i| i.n != n);
    }
    s.selection = vec![id];
    Ok(made)
}

fn read_map(s: &mut Session, _: &Json) -> Result<Json> {
    let m = crate::map::map(s.stack());
    let name = |id: CardId| s.stack().card(id).map(|c| c.name.clone()).unwrap_or_default();
    let cards: Vec<Json> = m.cards.iter().map(|(id, r)| json!({"card": id.0, "name": name(*id), "x": r.x0, "y": r.y0})).collect();
    let ways: Vec<Json> = m
        .ways
        .iter()
        .map(|w| json!({"from": w.from.0, "to": w.to.0, "who": w.who, "when": w.when, "transition": w.transition, "built": w.built}))
        .collect();
    Ok(json!({"cards": cards, "ways": ways}))
}

/// Where `leads` lead, for whoever reads a plan.
pub(crate) fn leads_json(s: &Session, leads: &[Lead]) -> Json {
    let one = |l: &Lead| {
        let mut o = json!({"to": l.to.0, "name": s.stack().card(l.to).map(|c| c.name.as_str())});
        if !l.when.is_empty() {
            o["when"] = json!(l.when);
        }
        if let Some(t) = l.transition {
            o["transition"] = json!(t);
        }
        o
    };
    leads.iter().map(one).collect()
}

/// A sheet, for whoever reads a plan.
pub(crate) fn sheet_json(s: &Session, sheet: &[Item]) -> Json {
    let one = |i: &Item| {
        let mut o = serde_json::to_value(i).unwrap_or_default();
        if let Some(m) = o.as_object_mut() {
            m.remove("frame");
            m.remove("leads");
            m.remove("n");
        }
        o["item"] = json!(i.n);
        for (key, v) in [("x", i.frame.x0), ("y", i.frame.y0), ("width", i.frame.width()), ("height", i.frame.height())] {
            o[key] = json!(v);
        }
        if !i.leads.is_empty() {
            o["leads"] = leads_json(s, &i.leads);
        }
        o
    };
    sheet.iter().map(one).collect()
}

#[cfg(test)]
mod tests {
    use hs_doc::{Role, Sketched, Thing, WidgetId, WidgetKind};
    use serde_json::{Value, json};

    use crate::Session;

    fn run(s: &mut Session, cmd: &str, p: Value) -> Value {
        s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"))
    }

    fn why(s: &mut Session, cmd: &str, p: Value) -> String {
        s.execute(cmd, &p).map(|v| panic!("{cmd} {p} worked: {v}")).unwrap_err().to_string()
    }

    #[test]
    fn a_sheet_is_drawn_on_changed_and_read() {
        let mut s = Session::untitled();
        s.file.media.insert("sea.png".into(), vec![1]);
        let b = run(&mut s, "plan.draw", json!({"what": "box", "x": 10, "y": 20, "name": " Start ", "is": "button", "purpose": "Begins"}))["item"]
            .clone();
        let note = run(&mut s, "plan.draw", json!({"what": "note", "x": 900, "y": 0, "width": 3, "text": "Colder"}))["item"].clone();
        let link = run(&mut s, "plan.draw", json!({"what": "link", "x": 0, "y": 0, "address": "https://example.com/a"}))["item"].clone();
        let pic = run(&mut s, "plan.draw", json!({"what": "picture", "x": 0, "y": 0, "media": "sea.png"}))["item"].clone();
        assert_eq!((b.clone(), note.clone(), link.clone(), pic.clone()), (json!(1), json!(2), json!(3), json!(4)));
        run(&mut s, "plan.change", json!({"item": pic, "crop": [0.25, 0, 0.75, 1], "text": "This light"}));
        run(&mut s, "plan.change", json!({"item": b, "x": 40, "width": 200, "behaviour": "Press it"}));
        let sheet = run(&mut s, "plan.get", json!({}))[0]["sheet"].clone();
        assert_eq!(
            sheet[0],
            json!({"item": 1, "what": "box", "name": "Start", "is": "button", "purpose": "Begins", "behaviour": "Press it", "x": 40.0, "y": 20.0, "width": 200.0, "height": 44.0})
        );
        assert_eq!((sheet[1]["width"].as_f64(), sheet[3]["crop"].clone()), (Some(12.0), json!([0.25, 0.0, 0.75, 1.0])));
        for (cmd, p, says) in [
            ("plan.draw", json!({"what": "box", "x": 1}), "`y` is required"),
            ("plan.draw", json!({"what": "picture", "x": 1, "y": 1, "media": "no.png"}), "no.png"),
            ("plan.change", json!({"item": 3, "address": "file:///C:/secret"}), "https://"),
            ("plan.change", json!({"item": 3, "address": "javascript:alert(1)"}), "https://"),
            ("plan.change", json!({"item": 4, "crop": [0.8, 0, 0.2, 1]}), "left before right"),
            ("plan.change", json!({"item": 9, "name": "x"}), "item 9"),
            ("plan.erase", json!({"items": [1, 9]}), "item 9"),
        ] {
            let w = why(&mut s, cmd, p.clone());
            assert!(w.contains(says), "{cmd} {p}: {w}");
        }
        run(&mut s, "plan.erase", json!({"items": [note, link]}));
        assert_eq!(s.stack().cards[0].plan.sheet.iter().map(|i| i.what).collect::<Vec<_>>(), [Sketched::Box, Sketched::Picture]);
        assert!(s.undo() && s.stack().cards[0].plan.sheet.len() == 4, "one step");
    }

    #[test]
    fn an_agent_adds_and_fills_in_but_changes_nothing_of_the_persons() {
        let mut s = Session::untitled();
        run(&mut s, "plan.draw", json!({"what": "box", "x": 0, "y": 0, "name": "Mine"}));
        run(&mut s, "plan.lead", json!({"item": 1, "to": "Card 1", "when": "it is over"}));
        s.set_agent(true);
        run(&mut s, "plan.change", json!({"item": 1, "purpose": "What it may be for", "is": "button"}));
        for p in [
            json!({"item": 1, "name": "Yours"}),
            json!({"item": 1, "x": 5}),
            json!({"item": 1, "is": "text"}),
            json!({"item": 1, "purpose": "Other"}),
        ] {
            let w = why(&mut s, "plan.change", p.clone());
            assert!(w.contains("the person"), "{p}: {w}");
        }
        assert!(why(&mut s, "plan.erase", json!({"items": [1]})).contains("the person"));
        assert!(why(&mut s, "plan.lead", json!({"item": 1, "to": "Card 1", "when": "never"})).contains("the person"));
        assert!(why(&mut s, "plan.lead", json!({"item": 1, "to": "Card 1", "off": true})).contains("the person"));
        // Its own it can change, and take away.
        let own = run(&mut s, "plan.draw", json!({"what": "note", "x": 0, "y": 0, "text": "A thought"}))["item"].clone();
        assert!(s.stack().cards[0].plan.item(2).unwrap().by_agent);
        run(&mut s, "plan.change", json!({"item": own, "text": "A better one", "x": 7}));
        run(&mut s, "plan.erase", json!({"items": [own]}));
    }

    #[test]
    fn it_can_lead_to_a_card_there_is_not_yet() {
        let mut s = Session::untitled();
        let here = s.current;
        run(&mut s, "plan.lead", json!({"new": " The cave ", "when": "it is dark"}));
        let cards = &s.stack().cards;
        assert_eq!((s.current, cards.len(), cards[1].name.as_str()), (here, 2, "The cave"));
        assert_eq!((cards[0].plan.leads.len(), cards[0].plan.leads[0].to), (1, cards[1].id));
        assert!(why(&mut s, "plan.lead", json!({"item": 7, "new": "Nowhere"})).contains("item 7"));
        assert_eq!(s.stack().cards.len(), 2);
        assert!(s.undo() && s.stack().cards.len() == 1 && s.stack().cards[0].plan.leads.is_empty(), "one step");
    }

    #[test]
    fn the_real_thing_is_made_of_a_box() {
        for is in Thing::ALL {
            let mut s = Session::untitled();
            s.execute("card.new", &json!({})).unwrap();
            let first = s.stack().cards[0].id.0;
            let n = run(
                &mut s,
                "plan.draw",
                json!({"what": "box", "card": first, "x": 30, "y": 40, "width": 220, "height": 50, "name": "Begin", "is": is, "purpose": "Starts it", "behaviour": "Press it"}),
            )["item"]
                .clone();
            run(&mut s, "plan.lead", json!({"card": first, "item": n, "to": "Card 2"}));
            let id = run(&mut s, "plan.make", json!({"card": first, "item": n}))["id"].as_u64().unwrap();
            assert_eq!((s.current.0, s.selection.as_slice()), (first, [WidgetId(id)].as_slice()));
            let w = s.stack().find_widget(WidgetId(id)).unwrap().1.clone();
            assert_eq!(
                (w.name.as_str(), w.plan.purpose.as_str(), w.plan.behaviour.as_str(), w.plan.leads.len()),
                ("Begin", "Starts it", "Press it", 1),
                "{is:?}"
            );
            assert_eq!((w.frame.x0, w.frame.y0), (30.0, 40.0));
            if is != Thing::Toggle {
                assert_eq!((w.frame.width(), w.frame.height()), (220.0, 50.0), "{is:?}");
            }
            let words = |name: &str| w.children.iter().find(|c| c.name == name).map(|c| c.prop("text").as_text());
            match is {
                Thing::Button => assert_eq!((w.role, words("Label").as_deref()), (Some(Role::Button), Some("Begin"))),
                Thing::TextInput => assert_eq!((w.role, words("Placeholder").as_deref()), (Some(Role::TextInput), Some("Begin"))),
                Thing::Text => assert_eq!((w.kind, w.prop("text").as_text().as_str()), (WidgetKind::Text, "Begin")),
                Thing::Picture => assert_eq!(w.kind, WidgetKind::Image),
                Thing::Window => assert!(w.is_window()),
                Thing::Unsure | Thing::Area => assert_eq!(w.kind, WidgetKind::Rectangle),
                _ => assert!(w.role.is_some()),
            }
            assert!(s.stack().cards[0].plan.sheet.is_empty(), "the thing itself is its box now");
            assert_eq!(s.stack().problems(), vec![]);
            // All of it is one step back.
            assert!(s.undo() && s.stack().find_widget(WidgetId(id)).is_none() && s.stack().cards[0].plan.sheet.len() == 1);
        }
        let mut s = Session::untitled();
        run(&mut s, "plan.draw", json!({"what": "note", "x": 0, "y": 0}));
        assert!(why(&mut s, "plan.make", json!({"item": 1})).contains("only a box"));
    }
}
