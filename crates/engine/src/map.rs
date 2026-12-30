//! The map of a stack: its cards, and what leads from one to another. What a rule or a script does already is
//! found in the logic; what is only planned comes from the plans.

use hs_doc::{Action, Card, CardId, CardRef, Lead, Logic, Rule, Stack, Transition, TransitionKind};
use hs_geom::{Point, Rect, Size};
use hs_runtime::script::{self as ast, GoTo, Line, Stmt};

use crate::cmd::browse::card_of;

/// How wide and how high a card may be on the map, the least it is either way, and how far apart cards are at
/// first.
const WIDE: f64 = 180.0;
const HIGH: f64 = 260.0;
const LEAST: f64 = 60.0;
const APART: Size = Size::new(130.0, 90.0);

/// Something that leads from one card to another.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub from: CardId,
    pub to: CardId,
    /// The object that does it, or the box; empty for the card itself.
    pub who: String,
    /// When, in a few words.
    pub when: String,
    /// How the card comes in.
    pub transition: Option<Transition>,
    /// Whether a rule or a script does it; else it is only planned.
    pub built: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    /// Each card and its box.
    pub cards: Vec<(CardId, Rect)>,
    pub ways: Vec<Way>,
}

/// How a card comes in, said of it.
pub fn in_words(kind: TransitionKind) -> &'static str {
    match kind {
        TransitionKind::Cut => "comes at once",
        TransitionKind::Dissolve => "dissolves",
        TransitionKind::PushLeft => "slides left",
        TransitionKind::PushRight => "slides right",
        TransitionKind::PushUp => "slides up",
        TransitionKind::PushDown => "slides down",
        TransitionKind::Morph => "morphs",
    }
}

/// How big a card is on the map: in its own shape, narrower when it is a tall one.
pub fn card_box(stack: &Stack) -> Size {
    let shape = stack.card_size.height / stack.card_size.width.max(1.0);
    if WIDE * shape > HIGH { Size::new((HIGH / shape).max(LEAST), HIGH) } else { Size::new(WIDE, (WIDE * shape).max(LEAST)) }
}

/// Where the card at `index` of `n` is before somebody has moved it: in rows, about as many as columns.
fn at_first(index: usize, n: usize, size: Size) -> Point {
    let columns = (1..=n).find(|c| c * c >= n).unwrap_or(1).max(3);
    let (column, row) = ((index % columns) as f64, (index / columns) as f64);
    Point::new(column * (size.width + APART.width), row * (size.height + APART.height))
}

/// The cards `lines` go to, as they are written.
fn goes(lines: &[Line], found: &mut Vec<CardRef>) {
    for l in lines {
        match &l.stmt {
            Stmt::Go(GoTo::Next) => found.push(CardRef::Next),
            Stmt::Go(GoTo::Previous) => found.push(CardRef::Previous),
            Stmt::Go(GoTo::First) => found.push(CardRef::First),
            Stmt::Go(GoTo::Last) => found.push(CardRef::Last),
            Stmt::Go(GoTo::Card(e)) if e.refs.is_empty() => {
                let src = e.src.trim();
                if let Some(name) = src.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                    found.push(CardRef::Named { name: name.into() });
                } else if let Ok(id) = src.parse() {
                    found.push(CardRef::Id { id: CardId(id) });
                }
            }
            Stmt::If { then, otherwise, .. } => {
                goes(then, found);
                goes(otherwise, found);
            }
            Stmt::Repeat { body, .. } => goes(body, found),
            _ => {}
        }
    }
}

/// When a rule runs, in a few words.
pub(crate) fn when(rule: &Rule) -> String {
    let event = rule.event.to_ascii_lowercase();
    match event.as_str() {
        "mouseup" | "mousedown" => "clicked".into(),
        "opencard" => "it opens".into(),
        "timer" => format!("after {} s", rule.every),
        "keydown" | "keyup" if rule.key.is_empty() => "any key".into(),
        "keydown" | "keyup" => format!("{} pressed", rule.key),
        "change" => "it changes".into(),
        "error" => "something fails".into(),
        "programsaid" if rule.key.is_empty() => "a program says something".into(),
        "programsaid" => format!("{} says something", rule.key),
        "programdone" if rule.key.is_empty() => "a program is done".into(),
        "programdone" => format!("{} is done", rule.key),
        _ => format!("\u{201c}{}\u{201d}", rule.event),
    }
}

/// Where some logic goes, and when.
fn leads_of(l: &Logic) -> Vec<(CardRef, String)> {
    let mut all = Vec::new();
    for r in l.rules.iter().filter(|r| r.enabled || r.proposed) {
        for a in &r.actions {
            let mut found = Vec::new();
            match a {
                Action::GoToCard { target } => found.push(target.clone()),
                Action::Script { code } => goes(&ast::parse_statements(code).unwrap_or_default(), &mut found),
                _ => {}
            }
            all.extend(found.into_iter().map(|c| (c, when(r))));
        }
    }
    for h in ast::parse(&l.script).map(|s| s.handlers).unwrap_or_default() {
        let mut found = Vec::new();
        goes(&h.body, &mut found);
        let rule = Rule { event: h.name.clone(), ..Rule::default() };
        all.extend(found.into_iter().map(|c| (c, when(&rule))));
    }
    all
}

/// What on `card` and its background goes to another card when it is clicked, and to which: the first it goes to.
pub(crate) fn clicks(stack: &Stack, card: CardId) -> Vec<(hs_doc::WidgetId, CardId)> {
    let Some(c) = stack.card(card) else { return Vec::new() };
    let mut all = Vec::new();
    for w in stack.background(c.background).into_iter().flat_map(|b| &b.widgets).chain(&c.widgets) {
        w.walk(&mut |w| {
            let first = leads_of(&w.logic).into_iter().filter(|(_, when)| when == "clicked").find_map(|(to, _)| card_of(stack, card, &to).ok());
            all.extend(first.filter(|to| *to != card).map(|to| (w.id, to)));
        });
    }
    all
}

/// What leads away from `card`: first what is built, then what is only planned.
fn ways_of(stack: &Stack, card: &Card) -> Vec<Way> {
    let mut all: Vec<Way> = Vec::new();
    let how = |to: CardId| stack.card(to).and_then(|c| c.transition);
    let mut built = |who: &str, l: &Logic| {
        for (to, when) in leads_of(l) {
            // Next and previous of a stack with one card go nowhere.
            let Some(to) = card_of(stack, card.id, &to).ok().filter(|to| *to != card.id) else { continue };
            if !all.iter().any(|w| w.to == to && w.who == who) {
                all.push(Way { from: card.id, to, who: who.into(), when, transition: how(to), built: true });
            }
        }
    };
    built("", &card.logic);
    card.widgets.iter().for_each(|w| w.walk(&mut |w| built(&w.name, &w.logic)));
    let mut planned = |who: &str, leads: &[Lead]| {
        for l in leads.iter().filter(|l| stack.card(l.to).is_some()) {
            // What a card should lead to may be done by anything on it.
            if !all.iter().any(|w| w.to == l.to && (w.who == who || (who.is_empty() && w.built))) {
                let transition = l.transition.or_else(|| how(l.to));
                all.push(Way { from: card.id, to: l.to, who: who.into(), when: l.when.clone(), transition, built: false });
            }
        }
    };
    card.widgets.iter().for_each(|w| w.walk(&mut |w| planned(&w.name, &w.plan.leads)));
    for i in &card.plan.sheet {
        planned(if i.name.is_empty() { "a box" } else { &i.name }, &i.leads);
    }
    planned("", &card.plan.leads);
    all
}

/// The map of `stack`. What is on a shared background is left out: a Next button there leads from every
/// card to the one after it, which says nothing about any of them.
pub fn map(stack: &Stack) -> Map {
    let size = card_box(stack);
    let n = stack.cards.len();
    let place = |(i, c): (usize, &Card)| {
        let at = c.plan.place.map_or_else(|| at_first(i, n, size), |[x, y]| Point::new(x, y));
        (c.id, Rect::from_origin_size(at, size))
    };
    Map { cards: stack.cards.iter().enumerate().map(place).collect(), ways: stack.cards.iter().flat_map(|c| ways_of(stack, c)).collect() }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Way, map};
    use crate::Session;

    /// Four cards: Start, Map, Cave, End.
    fn story() -> (Session, [u64; 4]) {
        let mut s = Session::untitled();
        let mut ids = [s.current.0, 0, 0, 0];
        for id in &mut ids[1..] {
            *id = s.execute("card.new", &json!({})).unwrap()["id"].as_u64().unwrap();
        }
        for (id, name) in ids.iter().zip(["Start", "Map", "Cave", "End"]) {
            s.execute("card.rename", &json!({"id": id, "name": name})).unwrap();
        }
        s.execute("card.go", &json!({"to": "Start"})).unwrap();
        (s, ids)
    }

    fn said(w: &Way) -> (u64, u64, &str, &str, bool) {
        (w.from.0, w.to.0, w.who.as_str(), w.when.as_str(), w.built)
    }

    #[test]
    fn what_rules_and_scripts_do_and_what_is_planned() {
        let (mut s, [start, map_card, cave, end]) = story();
        let go = s.execute("widget.add", &json!({"kind": "button", "name": "Begin"})).unwrap()["id"].clone();
        s.execute("logic.set", &json!({"target": go, "rules": [{"event": "mouseUp", "actions": [{"do": "goToCard", "target": {"card": "next"}}]}]}))
            .unwrap();
        s.execute("card.transition", &json!({"id": map_card, "kind": "pushLeft"})).unwrap();
        // The same is planned, and something more.
        s.execute("plan.lead", &json!({"to": "Map"})).unwrap();
        s.execute("plan.lead", &json!({"target": go, "to": "Cave", "when": "it is dark"})).unwrap();
        let b = s.execute("plan.draw", &json!({"what": "box", "x": 5, "y": 5, "name": "Give up"})).unwrap()["item"].clone();
        s.execute("plan.lead", &json!({"item": b, "to": end, "transition": {"kind": "dissolve"}})).unwrap();
        s.execute(
            "logic.set",
            &json!({"target": {"card": cave}, "script": "on openCard\n  if 1 = 1 then\n    go to card \"End\"\n  end if\nend openCard"}),
        )
        .unwrap();
        let m = map(s.stack());
        assert_eq!(
            m.ways.iter().map(said).collect::<Vec<_>>(),
            [
                (start, map_card, "Begin", "clicked", true),
                (start, cave, "Begin", "it is dark", false),
                (start, end, "Give up", "", false),
                (cave, end, "", "it opens", true),
            ]
        );
        let how: Vec<Option<String>> = m.ways.iter().map(|w| w.transition.map(|t| format!("{:?}", t.kind))).collect();
        assert_eq!(how, [Some("PushLeft".into()), None, Some("Dissolve".into()), None]);
        // A card that is gone is on no way.
        s.execute("card.delete", &json!({"id": end})).unwrap();
        assert!(map(s.stack()).ways.iter().all(|w| w.to.0 != end));
        assert_eq!(s.stack().cards[0].plan.item(1).unwrap().leads, []);
    }

    #[test]
    fn cards_stand_in_rows_until_they_are_moved() {
        let (mut s, ids) = story();
        let at = |s: &Session| map(s.stack()).cards.iter().map(|(id, r)| (id.0, r.x0, r.y0)).collect::<Vec<_>>();
        let before = at(&s);
        assert!(before[0].2 == before[2].2 && before[3].2 > before[0].2 && before[1].1 > before[0].1, "{before:?}");
        s.execute("plan.place", &json!({"card": ids[1], "x": -40, "y": 500.5})).unwrap();
        let after = at(&s);
        assert_eq!((after[1], after[0], after[2]), ((ids[1], -40.0, 500.5), before[0], before[2]));
        s.execute("plan.place", &json!({"card": ids[1]})).unwrap();
        assert_eq!(at(&s), before);
        // One card has nowhere to go to.
        let mut one = Session::untitled();
        let go = json!([{"event": "mouseUp", "actions": [{"do": "goToCard", "target": {"card": "next"}}]}]);
        one.execute("logic.set", &json!({"rules": go})).unwrap();
        assert_eq!(map(one.stack()).ways, []);
    }
}
