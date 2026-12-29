//! Where the logic of a card is, and switching it off and on: one object with everything in it, or a
//! whole card or background with everything on it. What is switched off is kept as it is and does
//! nothing: messages pass it by, its timers stop, and its formulas leave what they last gave.
//!
//! Only the person switches logic on again. An agent may switch it off.

use hs_doc::{CardId, Logic, Owner, Silence, Stack, Widget, WidgetId, WidgetKind};
use hs_runtime::Target;
use serde_json::{Value as Json, json};

use super::CommandSpec;
use super::browse::{describe, logic_mut, logic_of, target_json, target_of};
use super::params::{opt_bool, opt_u64};
use crate::{EngineError, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "logic.switch",
            "Switch logic off or on",
            "{target?: as logic.set (default the card), on: bool} (off: none of its logic runs, nor that of anything in it - a group's parts, everything on a card or a background; the stack's covers only the stack's own. Nothing is lost. An agent can switch logic off, but only the person switches it on)",
            true,
            switch
        ),
        spec!(
            "logic.list",
            "Where the logic is",
            "{card?: card id (default current)} (every object of the card and its background that has logic, then the card, the background and the stack if they have: [{target, name, rules, proposed, formulas, script, off, runs}], target as logic.set takes it; runs is false when it, or what it is in, is switched off)",
            false,
            list
        ),
    ]
}

/// Whether `t`, or what it is in, is switched off.
pub(crate) fn is_silent(stack: &Stack, t: Target) -> bool {
    match t {
        Target::Widget(id) => stack.switched_off_by(id).is_some(),
        _ => logic_of(stack, t).is_some_and(|l| l.off),
    }
}

/// The logic of `t`, when it runs.
pub(crate) fn running(stack: &Stack, t: Target) -> Option<&Logic> {
    logic_of(stack, t).filter(|_| !is_silent(stack, t))
}

/// The objects of `owner` whose logic is not switched off.
pub(crate) fn walk_running<'a>(stack: &'a Stack, owner: Owner, f: &mut impl FnMut(&'a Widget)) {
    let off = match owner {
        Owner::Card(c) => stack.card(c).is_none_or(|c| c.logic.off),
        Owner::Background(b) => stack.background(b).is_none_or(|b| b.logic.off),
    };
    if !off {
        stack.widgets(owner).into_iter().flatten().for_each(|w| w.walk_running(f));
    }
}

/// A copy of a component has the component's logic: refuses to change it there, where the change
/// would be gone with the next one.
pub(crate) fn own_logic(stack: &Stack, id: WidgetId) -> Result<()> {
    match stack.find_widget(id) {
        Some((_, w)) if w.master.is_some() || w.instance_of.is_some() => Err(EngineError::Refused(format!(
            "`{}` follows a component, and its logic is the component's: change it on the component's main, or detach the instance first",
            w.name
        ))),
        _ => Ok(()),
    }
}

/// What some logic holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Holds {
    pub rules: usize,
    /// Of those, an agent's that wait for the person.
    pub waiting: usize,
    pub formulas: usize,
    pub script: bool,
}

impl Holds {
    pub fn of(l: &Logic) -> Holds {
        Holds {
            rules: l.rules.len(),
            waiting: l.rules.iter().filter(|r| r.proposed).count(),
            formulas: l.formulas.len(),
            script: !l.script.trim().is_empty(),
        }
    }

    /// How many things: each rule and formula, and a script as one.
    pub fn things(&self) -> usize {
        self.rules + self.formulas + usize::from(self.script)
    }

    fn and(self, other: Holds) -> Holds {
        Holds {
            rules: self.rules + other.rules,
            waiting: self.waiting + other.waiting,
            formulas: self.formulas + other.formulas,
            script: self.script || other.script,
        }
    }
}

/// An object as the logic layer lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub id: WidgetId,
    pub name: String,
    pub holds: Holds,
    /// It is switched off itself.
    pub off: bool,
    /// It follows a component, whose logic it has.
    pub follows: bool,
    /// Everything in it, however deep, that is not listed for itself.
    pub parts: Vec<Listed>,
}

impl Listed {
    fn new(w: &Widget) -> Listed {
        let follows = w.master.is_some() || w.instance_of.is_some();
        Listed { id: w.id, name: w.name.clone(), holds: Holds::of(&w.logic), off: w.logic.off, follows, parts: Vec::new() }
    }

    /// What it and its parts hold together.
    pub fn all(&self) -> Holds {
        self.parts.iter().fold(self.holds, |sum, p| sum.and(p.holds))
    }

    pub fn has(&self, id: WidgetId) -> bool {
        self.id == id || self.parts.iter().any(|p| p.id == id)
    }
}

/// Every object of `owner`, each with its parts. A frame is where things are, not one thing: what
/// is in it is listed beside it.
pub fn listed(stack: &Stack, owner: Owner) -> Vec<Listed> {
    fn add(w: &Widget, out: &mut Vec<Listed>) {
        let mut one = Listed::new(w);
        if w.kind == WidgetKind::Frame && w.role.is_none() && w.instance_of.is_none() {
            out.push(one);
            w.children.iter().for_each(|c| add(c, out));
        } else {
            w.children.iter().for_each(|c| c.walk(&mut |p| one.parts.push(Listed::new(p))));
            out.push(one);
        }
    }
    let mut out = Vec::new();
    stack.widgets(owner).into_iter().flatten().for_each(|w| add(w, &mut out));
    out
}

/// What the logic of `card` and of everything on it comes to; the background and the stack have
/// their own.
pub fn on_card(stack: &Stack, card: CardId) -> Holds {
    let Some(c) = stack.card(card) else { return Holds::default() };
    let mut sum = Holds::of(&c.logic);
    let mut scripts = usize::from(sum.script);
    c.widgets.iter().for_each(|w| {
        w.walk(&mut |w| {
            let h = Holds::of(&w.logic);
            scripts += usize::from(h.script);
            sum = sum.and(h);
        });
    });
    sum
}

fn switch(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "logic.switch";
    let t = target_of(ID, s, p)?;
    let on = opt_bool(ID, p, "on")?.ok_or_else(|| EngineError::BadParams { cmd: ID, msg: "`on` is required (true or false)".into() })?;
    if on && s.is_agent() && logic_of(s.stack(), t).is_some_and(|l| l.off) {
        return Err(EngineError::Refused(format!("only the person can switch the logic of {} on again: ask them to", describe(s.stack(), t))));
    }
    logic_mut(s, t).ok_or_else(|| EngineError::NotFound("object".into()))?.off = !on;
    if !on {
        // What it had begun is ended, as when the person leaves the card: nothing stays half done.
        super::clock::finish_switched_off(s);
    }
    Ok(Json::Null)
}

fn list(s: &mut Session, p: &Json) -> Result<Json> {
    let id = opt_u64("logic.list", p, "card")?.map_or(s.current, CardId);
    let st = s.stack();
    let card = st.card(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    let mut targets = Vec::new();
    for owner in [Owner::Card(id), Owner::Background(card.background)] {
        st.widgets(owner).into_iter().flatten().for_each(|w| w.walk(&mut |w| targets.push(Target::Widget(w.id))));
    }
    targets.extend([Target::Card(id), Target::Background(card.background), Target::Stack]);
    let all = targets.into_iter().filter_map(|t| {
        let logic = logic_of(st, t).filter(|l| !l.is_empty())?;
        let h = Holds::of(logic);
        Some(json!({
            "target": target_json(t), "name": describe(st, t), "rules": h.rules, "proposed": h.waiting, "formulas": h.formulas,
            "script": h.script, "off": logic.off, "runs": !is_silent(st, t)
        }))
    });
    Ok(Json::Array(all.collect()))
}

/// What keeps the object `id` from running, as words: `it`, `the group "Lamp"`, `this card`.
pub fn silence_words(stack: &Stack, id: WidgetId) -> Option<String> {
    Some(match stack.switched_off_by(id)? {
        Silence::Page(Owner::Card(_)) => "this card".into(),
        Silence::Page(Owner::Background(_)) => "its background".into(),
        Silence::Object(by) if by == id => "it".into(),
        Silence::Object(by) => stack.find_widget(by).map_or_else(|| "what it is in".into(), |(_, w)| format!("\u{201c}{}\u{201d}", w.name)),
    })
}

#[cfg(test)]
mod tests {
    use hs_doc::{Owner, WidgetId};
    use serde_json::{Value, json};

    use super::{Holds, listed, on_card};
    use crate::{Mode, Session};

    fn text(s: &mut Session, name: &str, rules: Value) -> u64 {
        let id = s.execute("widget.add", &json!({"kind": "text", "name": name, "props": {"text": ""}})).unwrap()["id"].as_u64().unwrap();
        s.execute("logic.set", &json!({"target": id, "rules": rules})).unwrap();
        id
    }

    fn shows(s: &Session, id: u64) -> String {
        s.stack().widget_value(s.current, WidgetId(id), "text").as_text()
    }

    fn add(letter: &str) -> Value {
        json!({"do": "setProperty", "target": {"object": "me"}, "property": "text", "value": format!("= the text of me & \"{letter}\"")})
    }

    fn off(s: &mut Session, target: Value, on: bool) {
        s.execute("logic.switch", &json!({"target": target, "on": on})).unwrap();
    }

    #[test]
    fn what_is_switched_off_hears_nothing_until_it_is_on_again() {
        let every = json!([
            {"event": "mouseUp", "actions": [add("m")]},
            {"event": "keyDown", "key": "A", "actions": [add("k")]},
            {"event": "timer", "every": 1.0, "actions": [add("t")]},
            {"event": "Ball kicked", "actions": [add("b")]},
            {"event": "tick", "actions": [add("i")]}
        ]);
        // Each way of being off: itself, the group it is in, its card.
        for how in ["itself", "its group", "its card"] {
            let mut s = Session::untitled();
            let a = text(&mut s, "A", every.clone());
            let b = text(&mut s, "B", json!([]));
            let group = s.execute("widget.group", &json!({"ids": [a, b]})).unwrap()["id"].as_u64().unwrap();
            // Whoever has no logic lets a message by: the stack hears the click instead.
            let says = json!({"do": "setProperty", "target": {"object": "widget", "id": b}, "property": "text", "value": "the stack heard"});
            s.execute("logic.set", &json!({"target": "stack", "rules": [{"event": "mouseUp", "actions": [says]}]})).unwrap();
            let of = match how {
                "itself" => json!(a),
                "its group" => json!(group),
                _ => json!("card"),
            };
            let everything = |s: &mut Session| {
                s.execute("message.send", &json!({"message": "mouseUp", "target": a})).unwrap();
                s.execute("browse.key", &json!({"key": "A"})).unwrap();
                s.execute("message.send", &json!({"message": "Ball kicked", "target": "everyone"})).unwrap();
                s.execute("browse.tick", &json!({"dt": 0.1})).unwrap();
                s.execute("browse.clock", &json!({"dt": 1.0})).unwrap();
            };
            s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
            off(&mut s, of.clone(), false);
            assert!(!crate::wants_keys(&s) && !crate::wants_ticks(&s) && crate::next_due(&mut s).is_none(), "{how}");
            everything(&mut s);
            assert_eq!((shows(&s, a).as_str(), shows(&s, b).as_str()), ("", "the stack heard"), "{how}");
            off(&mut s, of, true);
            assert!(crate::wants_keys(&s) && crate::wants_ticks(&s), "{how}");
            everything(&mut s);
            assert_eq!(shows(&s, a), "mkbit", "{how}");
        }
    }

    #[test]
    fn formulas_stop_where_they_are_and_go_on() {
        let mut s = Session::untitled();
        let n = text(&mut s, "Count", json!([]));
        let twice = text(&mut s, "Twice", json!([]));
        s.execute("widget.set", &json!({"id": twice, "formulas": {"text": "= count * 2"}})).unwrap();
        let count = |s: &mut Session, v: &str| s.execute("widget.set", &json!({"id": n, "props": {"text": v}})).unwrap();
        count(&mut s, "4");
        off(&mut s, json!(twice), false);
        count(&mut s, "5");
        assert_eq!(shows(&s, twice), "8");
        off(&mut s, json!(twice), true);
        assert_eq!(shows(&s, twice), "10");
        assert!(s.undo());
        assert_eq!((shows(&s, twice).as_str(), s.stack().find_widget(WidgetId(twice)).unwrap().1.logic.off), ("8", true), "one undo step");
    }

    #[test]
    fn what_had_begun_is_not_left_half_done() {
        let mut s = Session::untitled();
        let wait = json!({"do": "wait", "seconds": "2"});
        let a = text(&mut s, "A", json!([{"event": "mouseUp", "actions": [add("1"), wait, add("2")]}]));
        let b = text(&mut s, "B", json!([{"event": "mouseUp", "actions": [add("1"), wait, add("2")]}]));
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        for id in [a, b] {
            s.execute("message.send", &json!({"message": "mouseUp", "target": id})).unwrap();
        }
        off(&mut s, json!(a), false);
        assert_eq!((shows(&s, a).as_str(), shows(&s, b).as_str()), ("12", "1"), "only the one that was switched off is ended");
        s.execute("browse.clock", &json!({"dt": 2.0})).unwrap();
        assert_eq!((shows(&s, a).as_str(), shows(&s, b).as_str(), s.mode), ("12", "12", Mode::Browse));
    }

    #[test]
    fn an_agent_switches_off_but_not_on_and_its_rules_wait_however_it_writes_them() {
        let mut s = Session::untitled();
        let id = text(&mut s, "A", json!([{"event": "mouseUp", "actions": [add("p")]}]));
        s.set_agent(true);
        off(&mut s, json!(id), false);
        let why = s.execute("logic.switch", &json!({"target": id, "on": true})).unwrap_err().to_string();
        assert!(why.contains("only the person"), "{why}");
        // Through widget.set as well as logic.set.
        let own = serde_json::to_value(&s.stack().find_widget(WidgetId(id)).unwrap().1.logic.rules).unwrap();
        let rules = json!([own[0], {"event": "mouseUp", "actions": [add("a")]}]);
        s.execute("widget.set", &json!({"id": id, "rules": rules})).unwrap();
        let rules = &s.stack().find_widget(WidgetId(id)).unwrap().1.logic.rules;
        assert!(rules[0].enabled && !rules[0].proposed && !rules[1].enabled && rules[1].proposed, "{rules:?}");
        s.set_agent(false);
        off(&mut s, json!(id), true);
        assert!(!s.stack().find_widget(WidgetId(id)).unwrap().1.logic.off);
    }

    #[test]
    fn a_copy_of_a_component_has_its_logic_and_a_switch_of_its_own() {
        let mut s = Session::untitled();
        let main = text(&mut s, "Lamp", json!([{"event": "mouseUp", "actions": [add("x")]}]));
        let c = s.execute("component.create", &json!({"id": main})).unwrap()["component"].clone();
        let copy = s.execute("component.instance", &json!({"component": c})).unwrap()["id"].as_u64().unwrap();
        for (cmd, p) in [
            ("logic.set", json!({"target": copy, "rules": []})),
            ("widget.set", json!({"id": copy, "script": "on mouseUp\n  beep\nend mouseUp"})),
            ("logic.english", json!({"target": copy, "sentence": "When this is clicked, go to the next card"})),
        ] {
            let why = s.execute(cmd, &p).unwrap_err().to_string();
            assert!(why.contains("the component's"), "{cmd}: {why}");
        }
        off(&mut s, json!(copy), false);
        // It stays off when the component changes, and only there.
        s.execute("logic.set", &json!({"target": main, "script": "on hello\n  beep\nend hello"})).unwrap();
        let logic = |s: &Session, id: u64| s.stack().find_widget(WidgetId(id)).unwrap().1.logic.clone();
        assert!(logic(&s, copy).off && !logic(&s, main).off && logic(&s, copy).script.contains("hello"));
        off(&mut s, json!(copy), true);
        assert!(!logic(&s, copy).off && s.stack().find_widget(WidgetId(copy)).unwrap().1.overrides.is_empty());
    }

    #[test]
    fn the_list_says_where_the_logic_is() {
        let mut s = Session::untitled();
        let card = s.current;
        let a = text(&mut s, "A", json!([{"event": "mouseUp", "actions": [add("p")]}]));
        let b = text(&mut s, "B", json!([]));
        let plain = text(&mut s, "Plain", json!([]));
        s.execute("widget.set", &json!({"id": b, "formulas": {"text": "= 1 + 1"}})).unwrap();
        let group = s.execute("widget.group", &json!({"ids": [a, b]})).unwrap()["id"].as_u64().unwrap();
        s.execute("logic.set", &json!({"target": "card", "script": "on openCard\n  beep\nend openCard"})).unwrap();
        let all = listed(s.stack(), Owner::Card(card));
        assert_eq!(all.iter().map(|l| (l.id.0, l.parts.len(), l.all().things())).collect::<Vec<_>>(), [(group, 2, 2), (plain, 0, 0)]);
        assert_eq!(on_card(s.stack(), card), Holds { rules: 1, waiting: 0, formulas: 1, script: true });
        off(&mut s, json!(group), false);
        let r = s.execute("logic.list", &json!({})).unwrap();
        let seen: Vec<_> = r.as_array().unwrap().iter().map(|l| (l["target"].clone(), l["off"] == json!(true), l["runs"] == json!(true))).collect();
        assert_eq!(seen, [(json!(group), true, false), (json!(a), false, false), (json!(b), false, false), (json!({"card": card.0}), false, true)]);
        // A frame is where things are: they are listed beside it.
        let frame = s.execute("widget.add", &json!({"kind": "frame", "x": 0, "y": 0, "width": 300, "height": 300})).unwrap()["id"].as_u64().unwrap();
        s.execute("widget.reparent", &json!({"id": plain, "parent": frame, "x": 1, "y": 1})).unwrap();
        let ids: Vec<u64> = listed(s.stack(), Owner::Card(card)).iter().map(|l| l.id.0).collect();
        assert_eq!(ids, [group, frame, plain]);
        // Ungrouping would switch what is in it on again.
        let why = s.execute("widget.ungroup", &json!({"id": group})).unwrap_err().to_string();
        assert!(why.contains("switched off"), "{why}");
        // The check says it once, and nothing else about what does not run.
        let report = s.execute("stack.check", &json!({})).unwrap().to_string();
        assert_eq!(report.matches("switched off").count(), 1, "{report}");
    }
}
