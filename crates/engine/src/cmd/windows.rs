//! Windows as they are used ([`hs_doc::window`]): what opens one, what closes it, and what the stack is told of it.
//!
//! In Browse mode a window hears `openWindow` when it opens and `closeWindow` when it closes, each once. Going to
//! another card closes all of them, before the card hears `closeCard`. While a stack is edited they open and close
//! without a word, for somebody to work on them.

use hs_doc::{Action, CardId, Edge, Logic, ObjectRef, Owner, Stack, WidgetId, WidgetKind, Window, WindowKind};
use hs_runtime::script::{self as ast, Obj, Opens, Place, Stmt};
use hs_runtime::{Target, formula};
use serde_json::{Value as Json, json};

use super::CommandSpec;
use super::browse::find_named;
use super::failures::alone;
use super::params::parse;
use crate::{EngineError, Mode, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "window.open",
            "Open a window",
            "{window: id or name, by?: id of the object it opens for (a dropdown opens under it)} (a frame that is a window, widget.set window, shows over the card shown; in Browse mode it hears openWindow; returns {id}. Whether a window is open is never saved)",
            true,
            open_cmd
        ),
        spec!(
            "window.close",
            "Close a window",
            "{window?: id or name (default the front one)} (in Browse mode it hears closeWindow; returns {closed: its id, or null when none was open})",
            true,
            close_cmd
        ),
        spec!(
            "window.list",
            "List windows",
            "{card?: id (default the one shown)} (the windows of a card and its background: returns {windows: [{id, name, kind, open, opened: [{by: what, on: the event}]}]}, `opened` being what opens it)",
            false,
            list_cmd
        ),
    ]
}

/// Opens the window `id` for the object `by`, or closes it when it is open and `toggle` says so.
pub(crate) fn open(s: &mut Session, id: WidgetId, by: Option<WidgetId>, toggle: bool, depth: usize) -> Result<()> {
    let (_, w) = s.stack().find_widget(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    if !s.stack().windows(s.current).iter().any(|(_, w)| w.id == id) {
        return Err(EngineError::Refused(if w.is_window() {
            format!("\"{}\" is a window of another card", w.name)
        } else {
            format!("\"{}\" is no window, so it cannot be opened: make its frame one (Window, in the panel), or show and hide it", w.name)
        }));
    }
    let was = w.shows();
    if was && toggle {
        return close(s, id, depth);
    }
    if s.finishing {
        return Ok(());
    }
    // Something in it opens it for no place of its own.
    let by = by.filter(|b| w.find(*b).is_none());
    s.stack_mut().open_window(id, by);
    if !was && s.mode == Mode::Browse {
        alone(s, Target::Widget(id), "openWindow", &[], depth + 1)?;
    }
    Ok(())
}

/// Closes the window `id`, after those that were opened from within it.
pub(crate) fn close(s: &mut Session, id: WidgetId, depth: usize) -> Result<()> {
    let Some((_, w)) = s.stack().find_widget(id).filter(|(_, w)| w.is_window() && w.shows()) else { return Ok(()) };
    let theirs = |other: &hs_doc::Widget| other.id != id && other.open.0.and_then(|o| o.by).is_some_and(|by| w.find(by).is_some());
    let from_it: Vec<WidgetId> = s.stack().open_windows(s.current).iter().filter(|(_, o)| theirs(o)).map(|(_, o)| o.id).collect();
    s.stack_mut().close_windows(|w| w.id == id);
    for other in from_it.into_iter().rev() {
        close(s, other, depth)?;
    }
    if s.mode == Mode::Browse && !s.finishing {
        alone(s, Target::Widget(id), "closeWindow", &[], depth + 1)?;
    }
    Ok(())
}

/// Closes every window of the card shown, the front-most first.
pub(crate) fn close_all(s: &mut Session, depth: usize) -> Result<()> {
    // One that opens another as it closes does not keep the person here.
    for _ in 0..20 {
        let Some(id) = s.stack().open_windows(s.current).last().map(|(_, w)| w.id) else { break };
        close(s, id, depth)?;
    }
    s.stack_mut().close_windows(|_| true);
    Ok(())
}

/// The window meant when none is named: the one `me` is in, or else the front-most.
pub(crate) fn this_one(s: &Session, me: Option<WidgetId>) -> Option<WidgetId> {
    let mine = me.and_then(|me| s.stack().window_of(me)).map(|w| w.id);
    mine.or_else(|| s.stack().open_windows(s.current).last().map(|(_, w)| w.id))
}

/// Shows or hides an object: a window opens or closes. `false` when `id` is none, and nothing was done.
pub(crate) fn show(s: &mut Session, id: WidgetId, shown: bool, me: Option<WidgetId>, depth: usize) -> Result<bool> {
    if !s.stack().find_widget(id).is_some_and(|(_, w)| w.is_window()) {
        return Ok(false);
    }
    if shown {
        open(s, id, me, false, depth)?
    } else {
        close(s, id, depth)?
    };
    Ok(true)
}

/// Makes the frame `id` a window, or changes what it is as one; `null` makes it a box again.
pub(crate) fn make(cmd: &'static str, s: &mut Session, id: WidgetId, v: &Json) -> Result<()> {
    let of = s.stack().card_size;
    let (owner, w) = s.stack().find_widget(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    if w.instance_of.is_some() || w.master.is_some() {
        return Err(EngineError::Refused(format!(
            "\"{}\" follows a component, which says whether it is a window: change the component's main",
            w.name
        )));
    }
    if v.is_null() {
        if let Some(w) = s.stack_mut().find_widget_mut(id) {
            (w.window, w.open) = (None, hs_doc::window::Open::default());
        }
        return Ok(());
    }
    if w.kind != WidgetKind::Frame {
        return Err(EngineError::Refused(format!("only a frame can be a window, and \"{}\" is a {:?}", w.name, w.kind)));
    }
    if !s.stack().widgets(owner).is_some_and(|all| all.iter().any(|w| w.id == id)) {
        return Err(EngineError::Refused(format!("a window stands on the card itself: take \"{}\" out of what it is in first", w.name)));
    }
    let old = w.window;
    // Changed in part, what is not named stays.
    let new: Window = match (old, v) {
        (Some(old), Json::Object(given)) if given.get("kind").is_none_or(|k| *k == json!(old.kind)) => {
            let mut all = serde_json::to_value(old).unwrap_or_default();
            given.iter().for_each(|(k, v)| all[k] = v.clone());
            parse(cmd, "window", &all)?
        }
        _ => parse(cmd, "window", v)?,
    };
    let along = |win: &Window| (win.kind == WindowKind::Side).then_some(matches!(win.edge, Edge::Left | Edge::Right));
    let turned = old.as_ref().and_then(along).zip(along(&new)).is_some_and(|(a, b)| a != b);
    let named = v.get("edge").is_some() || old.is_some_and(|o| o.kind == WindowKind::Side);
    let Some(w) = s.stack_mut().find_widget_mut(id) else { return Ok(()) };
    let edge = if new.kind == WindowKind::Side && !named { Edge::nearest(w.frame, of) } else { new.edge };
    w.window = Some(Window { edge, ..new });
    if new.kind == WindowKind::Side {
        w.rotation = 0.0;
    }
    // As thick along another edge as it was along this one.
    if turned {
        let was = w.frame.size();
        w.frame = hs_doc::Rect::from_origin_size(w.frame.origin(), (was.height, was.width));
        hs_doc::pins::follow(w, was);
    }
    Ok(())
}

/// What opens a window: whose logic, and on which event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opener {
    pub by: Target,
    pub on: String,
}

/// What opens the window `id`, and whether something opens one by a name that is worked out as it runs.
pub fn openers(stack: &Stack, id: WidgetId) -> (Vec<Opener>, bool) {
    let Some((owner, w)) = stack.find_widget(id) else { return (Vec::new(), false) };
    let is = |name: &str| name.eq_ignore_ascii_case(&w.name) || name.parse() == Ok(id.0);
    let mut found: Vec<Opener> = Vec::new();
    let mut any = false;
    let mut look = |by: Target, l: &Logic| {
        let mut add = |on: &str| {
            let one = Opener { by, on: on.to_string() };
            if !found.contains(&one) {
                found.push(one);
            }
        };
        // The window a line names: `Some(None)` for one that is worked out.
        let line = |stmt: &Stmt| -> Option<Option<String>> {
            let obj = match stmt {
                Stmt::Window { obj: Some(obj), does: Opens::Open | Opens::Either } | Stmt::Visible { obj, show: true } => obj,
                Stmt::Set { place: Place::Prop { prop, obj }, .. } if prop.eq_ignore_ascii_case("visible") => obj,
                _ => return None,
            };
            let Obj::Named { name, .. } = obj else { return None };
            Some(name.bare().map(str::to_string).or_else(|| match formula::evaluate(&name.src, &|_| None) {
                Ok(v) if name.refs.is_empty() => Some(match v {
                    formula::Val::Text(t) => t,
                    formula::Val::Num(n) => n.to_string(),
                    other => format!("{other:?}"),
                }),
                _ => None,
            }))
        };
        let mut lines = |on: &str, body: &[ast::Line]| {
            super::names::each_line(body, &mut |l| match line(&l.stmt) {
                Some(Some(name)) if is(&name) => add(on),
                Some(None) => any = true,
                _ => {}
            });
        };
        if let Ok(script) = ast::parse(&l.script) {
            script.handlers.iter().for_each(|h| lines(&h.name, &h.body));
        }
        for r in &l.rules {
            for a in &r.actions {
                if let Action::Script { code } = a
                    && let Ok(body) = ast::parse_statements(code)
                {
                    lines(&r.event, &body);
                }
            }
        }
        for r in &l.rules {
            let opens = r.actions.iter().any(|a| match a {
                Action::OpenWindow { window: ObjectRef::Named { name }, .. }
                | Action::SetVisible { target: ObjectRef::Named { name }, visible: true } => is(name),
                Action::OpenWindow { window: ObjectRef::Widget { id: of }, .. }
                | Action::SetVisible { target: ObjectRef::Widget { id: of }, visible: true } => *of == id,
                Action::SetProperty { target: ObjectRef::Named { name }, property, .. } => property.eq_ignore_ascii_case("visible") && is(name),
                _ => false,
            });
            if opens {
                add(&r.event);
            }
        }
    };
    each_logic(stack, owner, &mut look);
    (found, any || w.logic.formulas.keys().any(|p| p.eq_ignore_ascii_case("visible")))
}

/// Calls `f` on all logic that can reach what is on `owner`: its card's or cards', their background's and the stack's.
fn each_logic(stack: &Stack, owner: Owner, f: &mut impl FnMut(Target, &Logic)) {
    let cards = stack.cards.iter().filter(|c| match owner {
        Owner::Card(card) => c.id == card,
        Owner::Background(b) => c.background == b,
    });
    let behind = match owner {
        Owner::Card(card) => stack.card(card).map(|c| c.background),
        Owner::Background(b) => Some(b),
    };
    f(Target::Stack, &stack.logic);
    if let Some(b) = behind.and_then(|b| stack.background(b)) {
        f(Target::Background(b.id), &b.logic);
        b.widgets.iter().for_each(|w| w.walk(&mut |w| f(Target::Widget(w.id), &w.logic)));
    }
    for c in cards {
        f(Target::Card(c.id), &c.logic);
        c.widgets.iter().for_each(|w| w.walk(&mut |w| f(Target::Widget(w.id), &w.logic)));
    }
}

/// Whether a person can get out of the window `id` again: by a click beside it, or because something closes it or goes
/// to another card.
pub fn can_close(stack: &Stack, id: WidgetId) -> bool {
    let Some((owner, w)) = stack.find_widget(id) else { return true };
    if w.window.is_none_or(|win| win.click_away) {
        return true;
    }
    let is = |name: &str| name.eq_ignore_ascii_case(&w.name) || name.parse() == Ok(id.0);
    let named = |r: &ObjectRef| match r {
        ObjectRef::Me => false,
        ObjectRef::Widget { id: of } => *of == id,
        ObjectRef::Named { name } => is(name),
    };
    let mut can = false;
    each_logic(stack, owner, &mut |by, l| {
        let inside = matches!(by, Target::Widget(of) if w.find(of).is_some());
        // A name that is worked out may be this one.
        let written = |obj: &Obj| match obj {
            Obj::Named { name, .. } => name.src.trim().strip_prefix('"').and_then(|n| n.strip_suffix('"')).or(name.bare()).is_none_or(is),
            Obj::Me => matches!(by, Target::Widget(of) if of == id),
            Obj::Whole { .. } => false,
        };
        let mut lines = |body: &[ast::Line]| {
            super::names::each_line(body, &mut |l| {
                can |= match &l.stmt {
                    Stmt::Window { obj: None, .. } | Stmt::Go(_) => inside,
                    Stmt::Window { obj: Some(obj), does: Opens::Close | Opens::Either } | Stmt::Visible { obj, show: false } => written(obj),
                    _ => false,
                };
            });
        };
        if let Ok(script) = ast::parse(&l.script) {
            script.handlers.iter().for_each(|h| lines(&h.body));
        }
        for a in l.rules.iter().flat_map(|r| &r.actions) {
            if let Action::Script { code } = a
                && let Ok(body) = ast::parse_statements(code)
            {
                lines(&body);
            }
        }
        can |= l.rules.iter().flat_map(|r| &r.actions).any(|a| match a {
            Action::CloseWindow { window: None } | Action::GoToCard { .. } => inside,
            Action::CloseWindow { window: Some(of) }
            | Action::OpenWindow { window: of, toggle: true }
            | Action::SetVisible { target: of, visible: false } => named(of),
            _ => false,
        });
    });
    can
}

/// `stack` with the window `id` open, and no other.
pub fn with_open(stack: &Stack, id: WidgetId) -> Stack {
    let mut open = stack.clone();
    open.close_windows(|_| true);
    open.open_window(id, None);
    open
}

/// The window of `card` that is called so, or has this id.
pub fn named(stack: &Stack, card: CardId, v: &Json) -> Result<WidgetId> {
    let all = stack.windows(card);
    let found = all.iter().find(|(_, w)| match v {
        Json::Number(n) => n.as_u64() == Some(w.id.0),
        v => v.as_str().is_some_and(|n| n.trim().eq_ignore_ascii_case(&w.name)),
    });
    let names = || all.iter().map(|(_, w)| w.name.as_str()).collect::<Vec<_>>().join(", ");
    found.map(|(_, w)| w.id).ok_or_else(|| EngineError::NotFound(format!("a window {v} on that card (there are: {})", names())))
}

/// The window a parameter names, by id or name, on the card shown.
fn given(cmd: &'static str, s: &Session, v: &Json) -> Result<WidgetId> {
    match v {
        Json::Number(n) => n.as_u64().map(WidgetId).ok_or_else(|| EngineError::NotFound(format!("widget {n}"))),
        Json::String(name) => {
            find_named(s.stack(), s.current, name.trim()).ok_or_else(|| EngineError::NotFound(format!("a window called {name} on this card")))
        }
        _ => Err(EngineError::BadParams { cmd, msg: "`window` is an id or a name".into() }),
    }
}

fn open_cmd(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "window.open";
    let id = given(ID, s, &p["window"])?;
    let by = super::params::opt_u64(ID, p, "by")?.map(WidgetId);
    open(s, id, by, false, 0)?;
    Ok(json!({"id": id.0}))
}

fn close_cmd(s: &mut Session, p: &Json) -> Result<Json> {
    let id = match &p["window"] {
        Json::Null => this_one(s, None),
        v => Some(given("window.close", s, v)?),
    };
    let id = id.filter(|id| s.stack().open_windows(s.current).iter().any(|(_, w)| w.id == *id));
    if let Some(id) = id {
        close(s, id, 0)?;
    }
    Ok(json!({"closed": id.map(|id| id.0)}))
}

fn list_cmd(s: &mut Session, p: &Json) -> Result<Json> {
    let card = super::params::opt_u64("window.list", p, "card")?.map_or(s.current, CardId);
    let stack = s.stack();
    let one = |w: &hs_doc::Widget| {
        let by = openers(stack, w.id).0.into_iter().map(|o| json!({"by": super::browse::describe(stack, o.by), "on": o.on})).collect::<Vec<_>>();
        json!({"id": w.id.0, "name": w.name, "kind": w.window.map(|win| win.kind), "open": w.shows(), "opened": by})
    };
    Ok(json!({"windows": stack.windows(card).into_iter().map(|(_, w)| one(w)).collect::<Vec<_>>()}))
}

#[cfg(test)]
mod tests {
    use hs_doc::{Action, ObjectRef, Rect, WidgetId};
    use serde_json::{Value, json};

    use super::openers;
    use crate::Session;

    fn run(s: &mut Session, cmd: &str, p: Value) -> Value {
        s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd}: {e}"))
    }

    fn add(s: &mut Session, p: Value) -> u64 {
        run(s, "widget.add", p)["id"].as_u64().unwrap()
    }

    /// The names of the windows that are open, the front-most last.
    fn open(s: &Session) -> Vec<String> {
        s.stack().open_windows(s.current).iter().map(|(_, w)| w.name.clone()).collect()
    }

    /// A card with a button, a menu that says so when it opens and closes, and a box to say it in.
    fn menu() -> (Session, u64, u64) {
        let mut s = Session::untitled();
        let button = add(&mut s, json!({"kind": "button", "name": "Go", "x": 100, "y": 40, "width": 80, "height": 30}));
        add(&mut s, json!({"kind": "text", "name": "Said", "text": ""}));
        let menu = add(&mut s, json!({"kind": "frame", "name": "Menu", "x": 300, "y": 300, "width": 160, "height": 200, "window": "dropdown"}));
        let says =
            |event: &str, word: &str| json!({"event": event, "actions": [{"do": "script", "code": format!("put \"{word} \" after text \"Said\"")}]});
        run(&mut s, "logic.set", json!({"target": menu, "rules": [says("openWindow", "in"), says("closeWindow", "out")]}));
        run(
            &mut s,
            "logic.set",
            json!({"target": button, "rules": [{"event": "mouseUp", "actions": [{"do": "openWindow", "window": {"object": "named", "name": "menu"}}]}]}),
        );
        (s, button, menu)
    }

    #[test]
    fn a_click_opens_it_and_another_card_closes_it() {
        let (mut s, button, menu) = menu();
        run(&mut s, "card.new", json!({}));
        run(&mut s, "card.go", json!({"to": "first"}));
        let said = |s: &Session| {
            let id = crate::cmd::browse::find_named(s.stack(), s.stack().cards[0].id, "Said").unwrap();
            s.stack().find_widget(id).unwrap().1.prop("text").as_text()
        };
        // While it is edited it opens without a word, and that is no step.
        let (steps, before) = (s.undo_steps(), s.revision());
        run(&mut s, "window.open", json!({"window": "Menu"}));
        assert_eq!((open(&s), said(&s), s.undo_steps()), (vec!["Menu".to_string()], String::new(), steps));
        assert!(s.revision() > before, "what is shown has changed");
        run(&mut s, "mode.set", json!({"mode": "browse"}));
        assert!(open(&s).is_empty(), "the app begins without it");
        run(&mut s, "message.send", json!({"target": button, "message": "mouseUp"}));
        run(&mut s, "message.send", json!({"target": button, "message": "mouseUp"}));
        assert_eq!((open(&s), said(&s)), (vec!["Menu".to_string()], "in ".into()));
        let layout = hs_layout::layout_card(s.stack(), s.current).unwrap();
        assert_eq!(layout.rect(WidgetId(menu)), Some(Rect::new(100.0, 74.0, 260.0, 274.0)), "under the button");
        run(&mut s, "card.go", json!({"to": "next"}));
        assert_eq!(said(&s), "in out ");
        run(&mut s, "card.go", json!({"to": "first"}));
        assert!(open(&s).is_empty());
        assert_eq!(run(&mut s, "window.close", json!({}))["closed"], Value::Null);
    }

    #[test]
    fn scripts_open_and_close_and_ask() {
        let (mut s, button, menu) = menu();
        let inner = add(&mut s, json!({"kind": "button", "name": "Done", "parent": menu}));
        let other = add(&mut s, json!({"kind": "frame", "name": "Sure", "window": {"kind": "popUp", "clickAway": false}}));
        run(&mut s, "logic.set", json!({"target": inner, "script": "on mouseUp\n  close window\nend mouseUp"}));
        run(&mut s, "mode.set", json!({"mode": "browse"}));
        let mut said = |code: &str, target: u64| run(&mut s, "script.run", json!({"code": code, "target": target}))["output"].to_string();
        assert_eq!(said("open window \"Menu\"\nput the visible of window \"Menu\"", button), "[\"true\"]");
        assert_eq!(said("close window \"Menu\"\nput the visible of \"Menu\"", button), "[\"false\"]");
        assert_eq!(said("open or close window \"Menu\"\nopen or close window \"Menu\"\nput the visible of \"Menu\"", button), "[\"false\"]");
        assert_eq!(said("show \"Menu\"\nopen window \"Sure\"\nput the visible of window \"Sure\"", button), "[\"true\"]");
        assert_eq!(open(&s), ["Menu", "Sure"]);
        // A window's own button closes its window, though another is in front.
        run(&mut s, "message.send", json!({"target": inner, "message": "mouseUp"}));
        assert_eq!(open(&s), ["Sure"]);
        assert_eq!(run(&mut s, "window.close", json!({}))["closed"], json!(other));
        let why = s.execute("script.run", &json!({"code": "open window \"Go\""})).unwrap_err().to_string();
        assert!(why.contains("\"Go\" is no window"), "{why}");
    }

    #[test]
    fn one_opened_from_another_goes_with_it_and_none_runs_away() {
        let (mut s, _, menu) = menu();
        let inner = add(&mut s, json!({"kind": "button", "name": "More", "parent": menu}));
        add(&mut s, json!({"kind": "frame", "name": "Sub", "window": "dropdown"}));
        run(&mut s, "mode.set", json!({"mode": "browse"}));
        run(&mut s, "window.open", json!({"window": "Menu"}));
        run(&mut s, "window.open", json!({"window": "Sub", "by": inner}));
        run(&mut s, "window.close", json!({"window": "Menu"}));
        assert!(open(&s).is_empty());
        // Two that open each other as they close: the runtime stops them, and the person gets away.
        let opens = |name: &str| json!([{"event": "closeWindow", "actions": [{"do": "openWindow", "window": {"object": "named", "name": name}}]}]);
        run(&mut s, "logic.set", json!({"target": menu, "rules": opens("Menu")}));
        run(&mut s, "card.new", json!({}));
        run(&mut s, "card.go", json!({"to": "first"}));
        run(&mut s, "window.open", json!({"window": "Menu"}));
        run(&mut s, "card.go", json!({"to": "next"}));
        assert!(s.stack().cards.iter().all(|c| s.stack().open_windows(c.id).is_empty()));
    }

    #[test]
    fn a_frame_becomes_a_window_and_a_box_again() {
        let mut s = Session::untitled();
        let id = add(&mut s, json!({"kind": "frame", "name": "Tools", "x": 560, "y": 100, "width": 200, "height": 300}));
        run(&mut s, "widget.set", json!({"id": id, "rotation": 10}));
        let window = |s: &Session| s.stack().find_widget(WidgetId(id)).unwrap().1.window;
        let frame = |s: &Session| s.stack().find_widget(WidgetId(id)).unwrap().1.frame;
        run(&mut s, "widget.set", json!({"id": id, "window": "side"}));
        assert_eq!((window(&s).unwrap().edge, frame(&s)), (hs_doc::Edge::Right, Rect::new(600.0, 0.0, 800.0, 600.0)), "along the edge it was near");
        assert_eq!(s.stack().find_widget(WidgetId(id)).unwrap().1.rotation, 0.0, "and straight");
        run(&mut s, "widget.set", json!({"id": id, "window": {"edge": "bottom", "dims": false}}));
        assert_eq!((window(&s).unwrap().dims, frame(&s)), (false, Rect::new(0.0, 400.0, 800.0, 600.0)), "as thick as it was");
        run(&mut s, "widget.set", json!({"id": id, "window": {"clickAway": false}}));
        assert_eq!(window(&s).map(|w| (w.edge, w.dims, w.click_away)), Some((hs_doc::Edge::Bottom, false, false)), "the rest stays");
        run(&mut s, "widget.set", json!({"id": id, "window": null}));
        assert_eq!(window(&s), None);
        // What cannot be one says why.
        let button = add(&mut s, json!({"kind": "button"}));
        let inner = add(&mut s, json!({"kind": "frame", "parent": id}));
        for (id, says) in [(button, "only a frame"), (inner, "on the card itself")] {
            let why = s.execute("widget.set", &json!({"id": id, "window": "popUp"})).unwrap_err().to_string();
            assert!(why.contains(says), "{why}");
        }
        assert!(s.execute("widget.set", &json!({"id": id, "window": "cellar"})).is_err());
    }

    #[test]
    fn what_opens_a_window_is_known() {
        let (mut s, _, menu) = menu();
        let other = add(&mut s, json!({"kind": "frame", "name": "Sure", "window": "popUp"}));
        run(&mut s, "logic.set", json!({"target": "card", "script": "on openCard\n  open window \"Menu\"\n  get 1\nend openCard"}));
        let of = |s: &Session, id: u64| openers(s.stack(), WidgetId(id)).0.iter().map(|o| o.on.clone()).collect::<Vec<_>>();
        assert_eq!((of(&s, menu), of(&s, other)), (vec!["openCard".to_string(), "mouseUp".into()], vec![]));
        let list = run(&mut s, "window.list", json!({}));
        assert_eq!(list["windows"][0]["opened"][1], json!({"by": "button \"Go\"", "on": "mouseUp"}));
        let warned = run(&mut s, "stack.check", json!({}))["warnings"].to_string();
        assert!(warned.contains("nothing opens this window") && warned.matches("nothing opens").count() == 1, "{warned}");
        // One that nothing closes: the person would be shut in.
        run(&mut s, "widget.set", json!({"id": other, "window": {"clickAway": false}}));
        assert!(run(&mut s, "stack.check", json!({}))["warnings"].to_string().contains("nothing closes this window"));
        let done = add(&mut s, json!({"kind": "button", "name": "Done", "parent": other}));
        for (rules, can) in [(json!([{"event": "mouseUp", "actions": [{"do": "closeWindow"}]}]), true), (json!([]), false)] {
            run(&mut s, "logic.set", json!({"target": done, "rules": rules}));
            assert_eq!(super::can_close(s.stack(), WidgetId(other)), can);
        }
        run(&mut s, "logic.set", json!({"target": done, "script": "on mouseUp\n  close window\nend mouseUp"}));
        assert!(super::can_close(s.stack(), WidgetId(other)));
        // By a name that is worked out, it may be any.
        run(&mut s, "logic.set", json!({"target": "card", "script": "on openCard\n  get \"Su\" & \"re\"\n  open window (it)\nend openCard"}));
        assert!(!run(&mut s, "stack.check", json!({}))["warnings"].to_string().contains("nothing opens"));
    }

    #[test]
    fn the_blocks_are_written_and_read_back() {
        let (s, ..) = menu();
        let on = crate::written::On { stack: s.stack(), card: s.current };
        let of = |name: &str| ObjectRef::Named { name: name.into() };
        for (action, line) in [
            (Action::OpenWindow { window: of("Menu"), toggle: false }, "open window \"Menu\""),
            (Action::OpenWindow { window: of("Menu"), toggle: true }, "open or close window \"Menu\""),
            (Action::CloseWindow { window: Some(of("Menu")) }, "close window \"Menu\""),
            (Action::CloseWindow { window: None }, "close window"),
        ] {
            assert_eq!(crate::written::write(on, std::slice::from_ref(&action)), Ok(line.to_string()));
            assert_eq!(crate::written::read(on, line, &[]).unwrap(), [action]);
        }
    }
}
