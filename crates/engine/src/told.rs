//! What changes between two states of a stack, told to the person who is to agree to it: plans word for word,
//! logic in full, the design in short, as a picture says the rest.

use std::collections::BTreeMap;

use hs_doc::{Card, CardId, Item, Lead, Logic, Plan, Rule, Sketched, Stack, Thing, WidgetId};
use hs_format::StackFile;

use crate::cmd::changes::changes;
use crate::map::{in_words, when};
use crate::written::{On, write};

/// Which layer a line is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Plan,
    Design,
    Logic,
}

/// One change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub layer: Layer,
    /// What it is about: `Card “Start”`, `“Begin”`.
    pub who: String,
    pub says: String,
}

fn quoted(text: &str) -> String {
    format!("\u{201c}{text}\u{201d}")
}

fn text_change(what: &str, a: &str, b: &str) -> Option<String> {
    match (a, b) {
        _ if a == b => None,
        (_, "") => Some(format!("{what}: no longer {}", quoted(a))),
        ("", _) => Some(format!("{what}: {}", quoted(b))),
        _ => Some(format!("{what}: {} instead of {}", quoted(b), quoted(a))),
    }
}

/// Where something leads, in words.
pub(crate) fn lead(stack: &Stack, l: &Lead) -> String {
    let mut says = quoted(stack.card(l.to).map_or("?", |c| c.name.as_str()));
    if !l.when.is_empty() {
        says.push_str(&format!(", when {}", l.when));
    }
    if let Some(t) = l.transition {
        says.push_str(&format!(", which {}", in_words(t.kind)));
    }
    says
}

/// What something on a sheet is called, and what it is.
pub(crate) fn item(i: &Item) -> String {
    match i.what {
        Sketched::Box => {
            let is = if i.is == Thing::Unsure { String::new() } else { format!(", to be a {}", i.is.label().to_lowercase()) };
            format!("box {}{is}", quoted(&i.name))
        }
        Sketched::Note => format!("note {}", quoted(&i.text)),
        Sketched::Link => format!("link {} {}", i.address, quoted(&i.text)),
        Sketched::Picture => format!("picture {} {}", i.media, quoted(&i.text)),
    }
}

fn leads(st: (&Stack, &Stack), a: &[Lead], b: &[Lead]) -> Vec<String> {
    let mut out: Vec<String> = b.iter().filter(|l| !a.contains(l)).map(|l| format!("Leads to {}", lead(st.1, l))).collect();
    let gone = a.iter().filter(|l| !b.iter().any(|m| m.to == l.to));
    out.extend(gone.map(|l| format!("No longer leads to {}", quoted(st.0.card(l.to).map_or("?", |c| c.name.as_str())))));
    out
}

fn sheet(st: (&Stack, &Stack), a: &Plan, b: &Plan) -> Vec<String> {
    let mut out = Vec::new();
    for i in &b.sheet {
        let what = item(i);
        let Some(was) = a.item(i.n) else {
            let words = [i.purpose.as_str(), i.behaviour.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(". ");
            out.push(if words.is_empty() { format!("New {what}") } else { format!("New {what}. {words}") });
            out.extend(leads(st, &[], &i.leads).into_iter().map(|l| format!("{}: {l}", quoted(&i.name))));
            continue;
        };
        let mut how: Vec<String> = [
            text_change("What it is for", &was.purpose, &i.purpose),
            text_change("What should happen", &was.behaviour, &i.behaviour),
            text_change("Called", &was.name, &i.name),
            text_change("Says", &was.text, &i.text),
            text_change("Address", &was.address, &i.address),
            text_change("Picture", &was.media, &i.media),
        ]
        .into_iter()
        .flatten()
        .collect();
        if was.is != i.is {
            how.push(format!("To be a {}", i.is.label().to_lowercase()));
        }
        if was.frame != i.frame {
            how.push("Moved or resized".into());
        }
        how.extend(leads(st, &was.leads, &i.leads));
        out.extend(how.into_iter().map(|h| format!("The {what}: {h}")));
    }
    let gone = |i: &Item| match i.what {
        Sketched::Box => format!("The box {} goes from the sheet", quoted(&i.name)),
        _ => format!("The {} goes from the sheet", item(i)),
    };
    out.extend(a.sheet.iter().filter(|i| b.item(i.n).is_none()).map(gone));
    out
}

fn plan(st: (&Stack, &Stack), a: &Plan, b: &Plan) -> Vec<String> {
    let words = [text_change("What it is for", &a.purpose, &b.purpose), text_change("What should happen", &a.behaviour, &b.behaviour)];
    let mut out: Vec<String> = words.into_iter().flatten().collect();
    out.extend(leads(st, &a.leads, &b.leads));
    out.extend(sheet(st, a, b));
    out
}

/// A rule in full, as one reads it.
pub(crate) fn rule(stack: &Stack, card: CardId, r: &Rule) -> String {
    let mut says = format!("When {}", when(r));
    if !r.condition.is_empty() {
        says.push_str(&format!(", only if {}", r.condition));
    }
    if r.actions.is_empty() {
        return format!("{says}: {} (nothing is done yet)", quoted(&r.english));
    }
    let on = On { stack, card };
    let code = write(on, &r.actions).unwrap_or_else(|_| {
        // What the language has no words for is shown as it is kept.
        let one = |a| write(on, std::slice::from_ref(a)).unwrap_or_else(|_| serde_json::to_string(a).unwrap_or_default());
        r.actions.iter().map(one).collect::<Vec<_>>().join("\n")
    });
    let lines: Vec<String> = code.lines().map(|l| format!("  {l}")).collect();
    format!("{says}:\n{}", lines.join("\n"))
}

fn logic(st: (&Stack, &Stack), card: CardId, a: &Logic, b: &Logic) -> Vec<String> {
    let mut out: Vec<String> = b.rules.iter().filter(|r| !a.rules.contains(r)).map(|r| rule(st.1, card, r)).collect();
    out.extend(a.rules.iter().filter(|r| !b.rules.contains(r)).map(|r| format!("No longer: {}", rule(st.0, card, r))));
    if a.script != b.script {
        out.push(if b.script.trim().is_empty() { format!("No longer its script:\n{}", a.script) } else { format!("Its script:\n{}", b.script) });
    }
    out.extend(b.formulas.iter().filter(|(k, f)| a.formulas.get(*k) != Some(f)).map(|(k, f)| format!("Its {k} is always {f}")));
    out.extend(a.formulas.keys().filter(|k| !b.formulas.contains_key(*k)).map(|k| format!("Its {k} is no longer worked out")));
    out
}

/// Something with a plan or logic of its own.
struct Told<'a> {
    who: String,
    /// The card its rules are read on.
    card: CardId,
    plan: &'a Plan,
    logic: &'a Logic,
}

/// Every card and every object, by its id.
fn each(stack: &Stack) -> BTreeMap<u64, Told<'_>> {
    let page = |c: &'_ Card| format!("Card {}", quoted(&c.name));
    let mut out: BTreeMap<u64, Told<'_>> =
        stack.cards.iter().map(|c| (c.id.0, Told { who: page(c), card: c.id, plan: &c.plan, logic: &c.logic })).collect();
    let first = stack.cards.first().map_or(CardId(0), |c| c.id);
    let pages = stack.cards.iter().map(|c| (c.id, &c.widgets)).chain(stack.backgrounds.iter().map(|b| (first, &b.widgets)));
    let mut ids: Vec<(WidgetId, CardId)> = Vec::new();
    for (card, widgets) in pages {
        // What a copy has from its component is said of the component.
        widgets.iter().for_each(|w| w.walk(&mut |w| ids.extend(w.master.is_none().then_some((w.id, card)))));
    }
    for (id, card) in ids {
        if let Some((_, w)) = stack.find_widget(id) {
            out.insert(id.0, Told { who: quoted(&w.name), card, plan: &w.plan, logic: &w.logic });
        }
    }
    out
}

/// What is different in `b` from `a`: the plan first, then the design, then the logic.
pub fn told(a: &Stack, b: &Stack) -> Vec<Line> {
    let (old, new) = (each(a), each(b));
    let (no_plan, no_logic) = (Plan::default(), Logic::default());
    let lines = |layer: Layer, who: &str, all: Vec<String>| {
        let who = who.to_string();
        all.into_iter().map(move |says| Line { layer, who: who.clone(), says })
    };
    let (mut plans, mut logics) = (Vec::new(), Vec::new());
    for (id, now) in &new {
        let (was, had) = old.get(id).map_or((&no_plan, &no_logic), |t| (t.plan, t.logic));
        plans.extend(lines(Layer::Plan, &now.who, plan((a, b), was, now.plan)));
        logics.extend(lines(Layer::Logic, &now.who, logic((a, b), now.card, had, now.logic)));
    }
    let first = b.cards.first().map_or(CardId(0), |c| c.id);
    for x in &b.backgrounds {
        let had = a.background(x.id).map_or(&no_logic, |x| &x.logic);
        logics.extend(lines(Layer::Logic, &format!("Background {}", quoted(&x.name)), logic((a, b), first, had, &x.logic)));
    }
    logics.extend(lines(Layer::Logic, "The stack", logic((a, b), first, &a.logic, &b.logic)));
    plans.into_iter().chain(design(a, b)).chain(logics).collect()
}

/// The stack without what is told in full.
fn bare(s: &Stack) -> StackFile {
    let mut s = s.clone();
    s.forget_plans();
    s.logic = Logic::default();
    let pages = s.cards.iter_mut().map(|c| (&mut c.logic, &mut c.widgets));
    for (logic, widgets) in pages.chain(s.backgrounds.iter_mut().map(|b| (&mut b.logic, &mut b.widgets))) {
        *logic = Logic::default();
        widgets.iter_mut().for_each(|w| w.walk_mut(&mut |w| w.logic = Logic::default()));
    }
    StackFile::new(s)
}

fn design(a: &Stack, b: &Stack) -> Vec<Line> {
    let mut out = Vec::new();
    for c in changes(&bare(a), &bare(b)) {
        // `Card "Map" is new`, with the quotes the rest has.
        let who = match (c.what.find('"'), c.what.rfind('"')) {
            (Some(a), Some(b)) if a < b => format!("{}{}{}", &c.what[..a], quoted(&c.what[a + 1..b]), &c.what[b + 1..]),
            _ => c.what.clone(),
        };
        let line = |says: String| Line { layer: Layer::Design, who: who.clone(), says };
        if c.details.is_empty() {
            out.push(line(String::new()));
        }
        out.extend(c.details.iter().map(|d| line(d.clone())));
    }
    // A new card: what is on it.
    for c in b.cards.iter().filter(|c| a.card(c.id).is_none() && !c.widgets.is_empty()) {
        let names: Vec<&str> = c.widgets.iter().map(|w| w.name.as_str()).collect();
        out.push(Line { layer: Layer::Design, who: format!("Card {}", quoted(&c.name)), says: format!("on it: {}", names.join(", ")) });
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{Layer, told};
    use crate::Session;

    fn run(s: &mut Session, cmd: &str, p: Value) -> Value {
        s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"))
    }

    #[test]
    fn every_layer_is_told_in_its_own_way() {
        let mut s = Session::untitled();
        let go = run(&mut s, "widget.prebuilt", json!({"kind": "button", "x": 10, "y": 10}))["id"].clone();
        run(&mut s, "widget.set", json!({"id": go, "name": "Go"}));
        run(&mut s, "plan.set", json!({"purpose": "Begins"}));
        run(&mut s, "plan.draw", json!({"what": "note", "x": 900, "y": 0, "text": "Colder"}));
        let before = s.stack().clone();
        assert_eq!(told(&before, &before), []);

        run(&mut s, "plan.set", json!({"purpose": "Begins the story"}));
        run(&mut s, "plan.set", json!({"target": go, "behaviour": "The map slides in"}));
        run(&mut s, "plan.draw", json!({"what": "box", "x": 0, "y": 200, "name": "Help", "is": "button", "purpose": "For who is lost"}));
        run(&mut s, "plan.lead", json!({"item": 2, "new": "Map", "when": "it is pressed", "transition": {"kind": "pushLeft"}}));
        run(&mut s, "plan.erase", json!({"items": [1]}));
        run(&mut s, "widget.set", json!({"id": go, "x": 40}));
        let rule = json!([{"event": "mouseUp", "condition": "2 > 1", "actions": [
            {"do": "goToCard", "target": {"card": "named", "name": "Map"}}, {"do": "wait", "seconds": "1"}]}]);
        run(&mut s, "logic.set", json!({"target": go, "rules": rule}));
        run(&mut s, "logic.set", json!({"target": "card", "script": "on openCard\n  beep\nend openCard"}));
        let all = told(&before, s.stack());
        let of = |layer: Layer| all.iter().filter(|l| l.layer == layer).map(|l| format!("{} | {}", l.who, l.says)).collect::<Vec<_>>();
        assert_eq!(
            of(Layer::Plan),
            [
                "Card “Card 1” | What it is for: “Begins the story” instead of “Begins”",
                "Card “Card 1” | New box “Help”, to be a button. For who is lost",
                "Card “Card 1” | “Help”: Leads to “Map”, when it is pressed, which slides left",
                "Card “Card 1” | The note “Colder” goes from the sheet",
                "“Go” | What should happen: “The map slides in”",
            ]
        );
        let design = of(Layer::Design);
        assert!(design.iter().any(|l| l.contains("Go: moved")) && design.iter().any(|l| l.contains("Map” is new")), "{design:?}");
        assert!(!design.iter().any(|l| l.contains("plan") || l.contains("rules")), "{design:?}");
        let logic = of(Layer::Logic);
        assert!(logic.contains(&"“Go” | When clicked, only if 2 > 1:\n  go to card \"Map\"\n  wait 1 seconds".to_string()), "{logic:?}");
        assert!(logic.contains(&"Card “Card 1” | Its script:\non openCard\n  beep\nend openCard".to_string()), "{logic:?}");

        // Back again: what goes is said too.
        let back = told(s.stack(), &before);
        assert!(back.iter().any(|l| l.says.starts_with("No longer: When clicked")) && back.iter().any(|l| l.says.starts_with("No longer its script")));
    }
}
