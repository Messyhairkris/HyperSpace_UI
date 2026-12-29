//! A stack as it goes to the people who use it: without what belongs to its making, and as a program
//! of its own.

use std::collections::BTreeSet;

use hs_doc::{Background, BackgroundId, CardId, CardRef, Logic, Stack, WidgetId};
use hs_format::StackFile;

use crate::Result;

/// `file` as it goes to the people who use it: without what belongs to its making.
#[must_use]
pub fn for_release(file: &StackFile) -> StackFile {
    let mut file = file.clone();
    put_libraries_aside(&mut file.stack);
    file.stack.watches.clear();
    file.stack.releases.clear();
    file.stack.libraries.clear();
    put_inspiration_aside(&mut file);
    file.stack.components.values_mut().for_each(|c| c.library = None);
    crate::fonts::pack(&mut file);
    file
}

/// Whether `text` has `name` in it as a word of its own: `a.png` is not in `sea.png`.
fn mentions(text: &str, name: &str) -> bool {
    let part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'));
    text.match_indices(name).any(|(at, _)| !part(text[..at].chars().next_back()) && !part(text[at + name.len()..].chars().next()))
}

/// The plans go, and the pictures only they show: what somebody pinned up to look at is not theirs to give away.
fn put_inspiration_aside(file: &mut StackFile) {
    let shown = file.stack.media_of_plans();
    file.stack.forget_plans();
    // A quote inside a script is written \" there.
    let left = serde_json::to_string(&file.stack).unwrap_or_default().replace("\\\"", "\"");
    // By name with or without its extension: a script may say `play "Chime"`.
    let stem = |name: &str| name.rsplit_once('.').map_or(name, |(stem, _)| stem).to_string();
    let used = |name: &str| mentions(&left, name) || left.to_lowercase().contains(&format!("\"{}\"", stem(name).to_lowercase()));
    file.media.retain(|name, _| !shown.contains(name) || used(name));
}

/// The program that runs `file`: `player`, the HyperSpace player, with the stack inside it.
pub fn program(player: &[u8], file: &StackFile) -> Result<Vec<u8>> {
    let stack = hs_format::write(&for_release(file))?;
    Ok(hs_format::bundle::append(hs_format::bundle::player_part(player), &stack))
}

/// Everything in the stack that has logic.
pub(crate) fn each_logic(st: &Stack, f: &mut impl FnMut(&Logic)) {
    f(&st.logic);
    for (logic, widgets) in st.cards.iter().map(|c| (&c.logic, &c.widgets)).chain(st.backgrounds.iter().map(|b| (&b.logic, &b.widgets))) {
        f(logic);
        widgets.iter().for_each(|w| w.walk(&mut |w| f(&w.logic)));
    }
}

/// Whether something goes to `card` on purpose.
fn is_gone_to(st: &Stack, card: CardId, name: &str) -> bool {
    let mut found = false;
    each_logic(st, &mut |l| {
        found |= l.script.contains(name);
        l.clone().relink(&mut |_| {}, &mut |c| {
            found |= match c {
                CardRef::Id { id } => *id == card,
                CardRef::Named { name: n } => n.eq_ignore_ascii_case(name),
                _ => false,
            };
        });
    });
    found
}

/// The cards that only hold what was taken from a library are for making the stack: nobody turns to
/// them in the finished app. What is on them moves to a background no card has, where the copies of a
/// component still find it. A card with anything else on it, or that something goes to, stays.
fn put_libraries_aside(st: &mut Stack) {
    let taken: BTreeSet<WidgetId> = st.components.values().filter(|c| c.library.is_some()).map(|c| c.main).collect();
    let aside: Vec<CardId> = st
        .cards
        .iter()
        .filter(|c| c.name.starts_with("Library: ") && !c.widgets.is_empty() && c.logic.says_nothing())
        .filter(|c| c.widgets.iter().all(|w| taken.contains(&w.id)) && !is_gone_to(st, c.id, &c.name))
        .map(|c| c.id)
        .collect();
    for id in aside {
        let Some(at) = st.card_index(id).filter(|_| st.cards.len() > 1) else { return };
        let card = st.cards.remove(at);
        st.sections.retain(|s| s.starts_at != id);
        let fill = st.background(card.background).map_or(hs_geom::Color::WHITE, |b| b.fill);
        let id = BackgroundId(st.alloc_id());
        st.backgrounds.push(Background { id, name: card.name, fill, widgets: card.widgets, logic: Logic::default() });
    }
}

#[cfg(test)]
mod tests {
    use hs_doc::WidgetId;
    use serde_json::{Value, json};

    use super::{for_release, program};
    use crate::Session;

    fn run(s: &mut Session, cmd: &str, p: Value) -> Value {
        s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"))
    }

    /// A stack that has taken a component from another one, with a copy of it on its card.
    fn app(dir: &std::path::Path) -> (Session, u64) {
        let kit = dir.join("kit.stack");
        let mut lib = Session::untitled();
        let main = run(&mut lib, "widget.add", json!({"kind": "rectangle", "name": "Badge"}))["id"].clone();
        run(&mut lib, "component.create", json!({"id": main}));
        run(&mut lib, "file.save", json!({"path": kit}));
        let mut s = Session::untitled();
        run(&mut s, "library.import", json!({"path": kit}));
        run(&mut s, "card.go", json!({"to": "first"}));
        let c = *s.stack().components.keys().next().unwrap();
        let copy = run(&mut s, "component.instance", json!({"component": c.0}))["id"].as_u64().unwrap();
        (s, copy)
    }

    #[test]
    fn what_was_pinned_up_to_look_at_is_not_given_away() {
        let mut s = Session::untitled();
        for name in ["a.png", "sea.png", "both.png", "Horn.wav", "plain.png"] {
            s.file.media.insert(name.into(), vec![1]);
        }
        run(&mut s, "widget.add", json!({"kind": "image", "props": {"media": "sea.png"}}));
        run(&mut s, "widget.add", json!({"kind": "image", "props": {"media": "both.png"}}));
        for name in ["a.png", "both.png", "Horn.wav"] {
            run(&mut s, "plan.draw", json!({"what": "picture", "x": 0, "y": 0, "media": name}));
        }
        run(&mut s, "logic.set", json!({"target": "card", "script": "on openCard\n  play \"horn\"\nend openCard"}));
        let kept = |s: &Session| for_release(&s.file).media.into_keys().collect::<Vec<_>>();
        // What only the plan shows goes. What nobody uses was put there for a reason of its own.
        assert_eq!(kept(&s), ["Horn.wav", "both.png", "plain.png", "sea.png"]);
        run(&mut s, "logic.set", json!({"target": "card", "script": ""}));
        assert_eq!(kept(&s), ["both.png", "plain.png", "sea.png"]);
        assert_eq!(s.file.media.len(), 5, "the stack itself keeps them");
    }
    #[test]
    fn a_finished_app_has_no_library_card_and_its_copies_still_follow() {
        let dir = std::env::temp_dir().join(format!("hyperspace-release-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (mut s, copy) = app(&dir);
        assert_eq!(s.stack().cards.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Card 1", "Library: kit"]);
        let made = for_release(&s.file);
        assert_eq!(made.stack.cards.len(), 1);
        assert_eq!(made.stack.problems(), vec![]);
        // Running, the copy is whole, and whatever it is made from is found.
        let mut app = Session::new(made);
        run(&mut app, "mode.set", json!({"mode": "browse"}));
        let here = app.current;
        run(&mut app, "card.go", json!({"to": "next"}));
        assert_eq!(app.current, here, "there is nowhere else to go");
        let main = app.stack().components.values().next().unwrap().main;
        run(&mut app, "widget.set", json!({"id": main.0, "style": {"fill": "#ff0000"}}));
        assert_eq!(app.stack().find_widget(WidgetId(copy)).unwrap().1.style.fill, app.stack().find_widget(main).unwrap().1.style.fill);
        // One that the app goes to, or that has something of its own on it, stays.
        let go = json!([{"event": "mouseUp", "actions": [{"do": "goToCard", "target": {"card": "named", "name": "Library: kit"}}]}]);
        run(&mut s, "logic.set", json!({"target": "card", "rules": go}));
        assert_eq!(for_release(&s.file).stack.cards.len(), 2);
        run(&mut s, "logic.set", json!({"target": "card", "rules": []}));
        run(&mut s, "card.go", json!({"to": "last"}));
        run(&mut s, "widget.add", json!({"kind": "text"}));
        assert_eq!(for_release(&s.file).stack.cards.len(), 2);
        // As a program, it is all inside.
        let exe = program(b"MZ player", &s.file).unwrap();
        let inside = hs_format::read(hs_format::bundle::embedded(&exe).unwrap()).unwrap();
        assert_eq!(inside.stack, for_release(&s.file).stack);
        let _ = std::fs::remove_dir_all(dir);
    }
}
