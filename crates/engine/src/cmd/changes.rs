//! What differs between two states of a stack, in words: between a kept version and now.
//!
//! Cards and objects are matched by their ids, which a stack never uses twice, so one that was
//! renamed or moved is the same one. What comes from somewhere else is said once, where it comes
//! from: an instance's parts follow its component, so only the component is named, and the
//! instance when it has changes of its own.

use std::collections::{BTreeMap, BTreeSet};

use hs_doc::components::Component;
use hs_doc::{Card, Logic, Stack, Widget, WidgetId};
use hs_format::StackFile;
use serde::Serialize;

/// Something that is different, and how.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Change {
    /// `Card "Game"`, `Card "Weather" is new`, `Design tokens`.
    pub what: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
}

/// The most names written out in one line.
const NAMED: usize = 6;

fn listed(names: &[String]) -> String {
    let more = names.len().saturating_sub(NAMED);
    let shown = names.iter().take(NAMED).map(String::as_str).collect::<Vec<_>>().join(", ");
    if more > 0 { format!("{shown} and {more} more") } else { shown }
}

/// What is new, gone and changed between two sets of named things; `changed` says how a thing in
/// both differs, if it does.
fn compare<K: Ord, T>(
    old: &BTreeMap<K, T>,
    new: &BTreeMap<K, T>,
    name: impl Fn(&K, &T) -> String,
    changed: impl Fn(&T, &T) -> Vec<String>,
) -> Vec<String> {
    let only = |a: &BTreeMap<K, T>, b: &BTreeMap<K, T>| a.iter().filter(|(k, _)| !b.contains_key(k)).map(|(k, v)| name(k, v)).collect::<Vec<_>>();
    let mut out = Vec::new();
    for (word, names) in [("new", only(new, old)), ("gone", only(old, new))] {
        if !names.is_empty() {
            out.push(format!("{word}: {}", listed(&names)));
        }
    }
    for (k, b) in new {
        if let Some(a) = old.get(k) {
            let how = changed(a, b);
            if !how.is_empty() {
                out.push(format!("{}: {}", name(k, b), how.join(", ")));
            }
        }
    }
    out
}

fn logic(a: &Logic, b: &Logic) -> Vec<String> {
    let switched = if b.off { "logic, switched off" } else { "logic, switched on" };
    [("script", a.script != b.script), ("rules", a.rules != b.rules), ("formulas", a.formulas != b.formulas), (switched, a.off != b.off)]
        .into_iter()
        .filter(|(_, differs)| *differs)
        .map(|(what, _)| what.to_string())
        .collect()
}

/// How the object `b` differs from `a`, what it was before.
fn object(a: &Widget, b: &Widget) -> Vec<String> {
    let mut how = Vec::new();
    if a.name != b.name {
        how.push(format!("was \"{}\"", a.name));
    }
    if a.frame.size() != b.frame.size() {
        how.push("resized".into());
    } else if a.frame != b.frame {
        how.push("moved".into());
    }
    let mut say = |differs: bool, what: &str| {
        if differs {
            how.push(what.to_string());
        }
    };
    say(a.rotation != b.rotation, "turned");
    say(a.visible != b.visible, if b.visible { "shown" } else { "hidden" });
    say(a.window != b.window, if b.window.is_some() { "as a window" } else { "no window any more" });
    // What an instance has from its component is the component's to say.
    if b.instance_of.is_some() && a.instance_of == b.instance_of {
        say(a.overrides != b.overrides, "its own changes to the component");
    } else {
        say(a.instance_of != b.instance_of, "another component");
        say(a.style != b.style || a.tokens != b.tokens, "look");
        let keys: Vec<&String> = b.props.keys().filter(|k| a.props.get(*k) != b.props.get(*k)).collect();
        let gone = a.props.keys().filter(|k| !b.props.contains_key(*k));
        for key in keys.into_iter().chain(gone).take(NAMED) {
            say(true, key);
        }
    }
    let arranged = (&a.layout, &a.width_sizing, &a.height_sizing, &a.pins) != (&b.layout, &b.width_sizing, &b.height_sizing, &b.pins);
    say(arranged, "layout");
    say(a.role != b.role, "role");
    say(a.locked != b.locked, if b.locked { "locked" } else { "unlocked" });
    say(a.plan != b.plan, "its plan");
    how.extend(logic(&a.logic, &b.logic));
    how
}

/// Every object of a list, an instance standing for all of its parts.
fn objects(list: &[Widget]) -> BTreeMap<WidgetId, &Widget> {
    fn gather<'a>(w: &'a Widget, out: &mut BTreeMap<WidgetId, &'a Widget>) {
        out.insert(w.id, w);
        if w.instance_of.is_none() {
            w.children.iter().for_each(|c| gather(c, out));
        }
    }
    let mut out = BTreeMap::new();
    list.iter().for_each(|w| gather(w, &mut out));
    out
}

fn name_of(w: &Widget) -> String {
    let kind = || serde_json::to_value(w.kind).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
    if w.name.trim().is_empty() { format!("{} #{}", kind(), w.id.0) } else { w.name.clone() }
}

/// `all` without what is in a group that is not among `others` either: that goes without saying.
fn said<'a>(all: &BTreeMap<WidgetId, &'a Widget>, others: &BTreeMap<WidgetId, &Widget>) -> BTreeMap<WidgetId, &'a Widget> {
    let whole = all.values().filter(|w| !others.contains_key(&w.id));
    let inside: BTreeSet<WidgetId> = whole.flat_map(|w| &w.children).map(|c| c.id).collect();
    all.iter().filter(|(id, _)| others.contains_key(id) || !inside.contains(id)).map(|(id, w)| (*id, *w)).collect()
}

fn lists(a: &[Widget], b: &[Widget]) -> Vec<String> {
    let (old, new) = (objects(a), objects(b));
    compare(&said(&old, &new), &said(&new, &old), |_, w| name_of(w), |a, b| object(a, b))
}
/// How a component and its main differ from what they were.
pub(crate) fn component((ca, a): (&Component, &Widget), (cb, b): (&Component, &Widget)) -> Vec<String> {
    let mut how = Vec::new();
    if ca.name != cb.name {
        how.push(format!("was called \"{}\"", ca.name));
    }
    if (&ca.set, &ca.variant) != (&cb.set, &cb.variant) {
        how.push("its variant".into());
    }
    let properties = |c: &Component| c.properties.iter().map(|p| (p.name.clone(), p.clone())).collect::<BTreeMap<_, _>>();
    let differ = |a: &hs_doc::components::Property, b: &hs_doc::components::Property| if a == b { Vec::new() } else { vec!["another part".into()] };
    how.extend(compare(&properties(ca), &properties(cb), |name, _| name.clone(), differ).into_iter().map(|w| format!("properties: {w}")));
    let mut a = a.clone();
    if ca.name != cb.name {
        a.name.clone_from(&b.name);
    }
    how.extend(object(&a, b));
    how.extend(lists(&a.children, &b.children));
    how
}

fn card(a: &Card, b: &Card) -> Vec<String> {
    let mut how = Vec::new();
    for (differs, what) in [
        (a.name != b.name, format!("was called \"{}\"", a.name)),
        (a.background != b.background, "on another background".into()),
        (a.transition != b.transition, "its transition".into()),
        (a.overrides != b.overrides, "its own words in the background's objects".into()),
        (a.marked != b.marked, if b.marked { "marked" } else { "unmarked" }.into()),
        (a.plan != b.plan, "its plan".into()),
    ] {
        if differs {
            how.push(what);
        }
    }
    how.extend(logic(&a.logic, &b.logic).into_iter().map(|what| format!("the card's {what}")));
    how.extend(lists(&a.widgets, &b.widgets));
    how
}

/// Pages of a stack (cards, or backgrounds): those that are new, gone or changed.
fn pages<T>(
    kind: &str,
    old: &[T],
    new: &[T],
    id: impl Fn(&T) -> u64,
    name: impl Fn(&T) -> String,
    changed: impl Fn(&T, &T) -> Vec<String>,
) -> Vec<Change> {
    let mut out = Vec::new();
    let find = |list: &[T], wanted: u64| list.iter().position(|x| id(x) == wanted);
    for b in new {
        match find(old, id(b)).and_then(|i| old.get(i)) {
            None => out.push(Change { what: format!("{kind} \"{}\" is new", name(b)), details: Vec::new() }),
            Some(a) => {
                let details = changed(a, b);
                if !details.is_empty() {
                    out.push(Change { what: format!("{kind} \"{}\"", name(b)), details });
                }
            }
        }
    }
    for a in old.iter().filter(|a| find(new, id(a)).is_none()) {
        out.push(Change { what: format!("{kind} \"{}\" is gone", name(a)), details: Vec::new() });
    }
    out
}

/// What the stack as a whole has.
fn whole(a: &Stack, b: &Stack) -> Vec<String> {
    let mut how = Vec::new();
    for (differs, what) in [
        (a.name != b.name, format!("was called \"{}\"", a.name)),
        (a.card_size != b.card_size, format!("its cards were {} x {}", a.card_size.width, a.card_size.height)),
        (a.screen != b.screen, a.screen.as_ref().map_or("it had no screen of its own".into(), |s| format!("it was made for {}", s.name))),
        (a.sections != b.sections, "sections".into()),
        (a.requests != b.requests, "what it asks to be allowed".into()),
        (
            a.works_with_computer != b.works_with_computer,
            if a.works_with_computer { "it worked with this computer" } else { "it played inside HyperSpace" }.into(),
        ),
        (a.connections != b.connections, "its connections".into()),
        (a.calls != b.calls, "the file with its own calls".into()),
        (a.hosts != b.hosts, "the hosts it may reach".into()),
        (a.watches != b.watches, "watches".into()),
        (a.releases != b.releases, "its versions as a library".into()),
        (a.libraries != b.libraries, "what it took from libraries".into()),
        (a.asks != b.asks, "what was asked of agents".into()),
        (a.notes != b.notes, "the notes pinned to its cards".into()),
    ] {
        if differs {
            how.push(what);
        }
    }
    let order = |s: &Stack, other: &Stack| s.cards.iter().map(|c| c.id).filter(|id| other.card(*id).is_some()).collect::<Vec<_>>();
    if order(a, b) != order(b, a) {
        how.push("its cards are in another order".into());
    }
    how.extend(logic(&a.logic, &b.logic).into_iter().map(|what| format!("the stack's {what}")));
    how
}

/// What is different in `new` from `old`, the cards first. Empty when nothing is.
pub fn changes(old: &StackFile, new: &StackFile) -> Vec<Change> {
    let (a, b) = (&old.stack, &new.stack);
    let mut out = pages("Card", &a.cards, &b.cards, |c| c.id.0, |c| c.name.clone(), card);
    out.extend(pages(
        "Background",
        &a.backgrounds,
        &b.backgrounds,
        |x| x.id.0,
        |x| x.name.clone(),
        |a, b| {
            let mut how = if a.name == b.name { Vec::new() } else { vec![format!("was called \"{}\"", a.name)] };
            if a.fill != b.fill {
                how.push("its colour".into());
            }
            how.extend(logic(&a.logic, &b.logic).into_iter().map(|what| format!("the background's {what}")));
            how.extend(lists(&a.widgets, &b.widgets));
            how
        },
    ));
    let plain = |differs: bool| if differs { vec!["changed".to_string()] } else { Vec::new() };
    let sources = |s: &Stack| s.sources.iter().map(|d| (d.name.clone(), d.clone())).collect::<BTreeMap<_, _>>();
    let mut tokens = compare(&a.tokens.tokens, &b.tokens.tokens, |_, t| t.name.clone(), |a, b| plain(a != b));
    if a.tokens.mode != b.tokens.mode || a.tokens.modes != b.tokens.modes {
        tokens.push(format!("mode: {}", b.tokens.mode));
    }
    for (what, details) in [
        ("The stack", whole(a, b)),
        ("Design tokens", tokens),
        ("Components", compare(&a.components, &b.components, |_, c| c.name.clone(), |a, b| plain(a != b))),
        ("Data sources", compare(&sources(a), &sources(b), |name, _| name.clone(), |a, b| plain(a != b))),
        ("Sounds, pictures and archives", compare(&old.media, &new.media, |name, _| name.clone(), |a, b| plain(a != b))),
        ("The data in its database", plain(old.database != new.database)),
    ] {
        if !details.is_empty() {
            out.push(Change { what: what.into(), details });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use hs_format::StackFile;
    use serde_json::json;

    use super::{Change, changes};
    use crate::Session;

    fn said(list: &[Change]) -> Vec<String> {
        list.iter().map(|c| if c.details.is_empty() { c.what.clone() } else { format!("{}: {}", c.what, c.details.join("; ")) }).collect()
    }

    #[test]
    fn cards_and_objects_are_followed_by_what_they_are() {
        let mut s = Session::untitled();
        let add =
            |s: &mut Session, kind: &str, name: &str| s.execute("widget.add", &json!({"kind": kind, "name": name})).unwrap()["id"].as_u64().unwrap();
        let (score, cloud, star) = (add(&mut s, "text", "Score"), add(&mut s, "ellipse", "Cloud"), add(&mut s, "star", "Star"));
        s.execute("card.new", &json!({})).unwrap();
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        let old = s.file.clone();
        assert_eq!(changes(&old, &s.file), []);

        s.execute("widget.set", &json!({"id": score, "name": "Points", "props": {"text": "12"}})).unwrap();
        s.execute("widget.set", &json!({"id": star, "x": 300})).unwrap();
        s.execute("logic.set", &json!({"target": star, "script": "on mouseUp\n  beep\nend mouseUp"})).unwrap();
        s.execute("widget.delete", &json!({"ids": [cloud]})).unwrap();
        add(&mut s, "button", "Play");
        s.execute("logic.set", &json!({"target": "card", "rules": [{"event": "openCard", "actions": []}]})).unwrap();
        s.execute("stack.set", &json!({"name": "Game", "requests": ["network"]})).unwrap();
        s.file.media.insert("beep.wav".into(), vec![1]);
        assert_eq!(
            said(&changes(&old, &s.file)),
            [
                "Card \"Card 1\": the card's rules; new: Play; gone: Cloud; Points: was \"Score\", text; Star: moved, script",
                "The stack: was called \"Untitled\"; what it asks to be allowed",
                "Sounds, pictures and archives: new: beep.wav",
            ]
        );
        // The other way round, what was new is gone.
        assert!(said(&changes(&s.file, &old))[0].contains("new: Cloud; gone: Play"));
    }

    #[test]
    fn a_group_that_is_new_or_gone_is_said_without_its_parts() {
        let mut s = Session::untitled();
        let old = s.file.clone();
        let id = s.execute("widget.prebuilt", &json!({"kind": "button"})).unwrap()["id"].clone();
        s.execute("widget.set", &json!({"id": id, "name": "Go"})).unwrap();
        assert_eq!(said(&changes(&old, &s.file)), ["Card \"Card 1\": new: Go"]);
        assert_eq!(said(&changes(&s.file, &old)), ["Card \"Card 1\": gone: Go"]);
        // Taken apart, its parts are still there.
        s.execute("widget.role", &json!({"ids": [id], "role": null})).unwrap();
        let grouped = s.file.clone();
        s.execute("widget.ungroup", &json!({"ids": [id]})).unwrap();
        assert!(said(&changes(&grouped, &s.file))[0].contains("gone: Go") && !said(&changes(&grouped, &s.file))[0].contains("new:"));
    }

    #[test]
    fn whole_cards_and_their_order() {
        let mut s = Session::untitled();
        for _ in 0..2 {
            s.execute("card.new", &json!({})).unwrap();
        }
        let old = s.file.clone();
        s.execute("card.move", &json!({"id": s.stack().cards[2].id.0, "to": 0})).unwrap();
        assert_eq!(said(&changes(&old, &s.file)), ["The stack: its cards are in another order"]);
        s.execute("card.delete", &json!({"id": old.stack.cards[1].id.0})).unwrap();
        s.execute("card.new", &json!({})).unwrap();
        let said = said(&changes(&old, &s.file));
        assert!(said[0].starts_with("Card ") && said[0].ends_with("is new") && said[1] == "Card \"Card 2\" is gone", "{said:?}");
    }

    #[test]
    fn a_change_to_a_component_is_said_once() {
        let mut s = Session::untitled();
        let rect = s.execute("widget.add", &json!({"kind": "rectangle", "name": "Chip"})).unwrap()["id"].as_u64().unwrap();
        s.execute("widget.select", &json!({"ids": [rect]})).unwrap();
        let component = s.execute("component.create", &json!({})).unwrap()["component"].as_u64().unwrap();
        for x in [10, 200, 400] {
            s.execute("component.instance", &json!({"component": component, "x": x, "y": 300})).unwrap();
        }
        let old: StackFile = s.file.clone();
        s.execute("widget.set", &json!({"id": rect, "style": {"fill": "#ff0000"}})).unwrap();
        assert_ne!(s.file.stack, old.stack, "the instances follow");
        assert_eq!(said(&changes(&old, &s.file)), ["Card \"Card 1\": Chip: look"]);
    }
}
