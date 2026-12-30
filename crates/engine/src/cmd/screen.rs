//! The screen a stack is made for (`hs_doc::screen`): choosing it, and what on a card will not work
//! there, for the person who draws as for an agent that does.

use hs_doc::screen::{Input, KNOWN, Known, Screen};
use hs_doc::{CardId, Insets, Owner, Rect, Size, Stack, Widget, WidgetId, WidgetKind};
use hs_runtime::{is_key_message, same_message};
use serde_json::{Value, json};

use super::CommandSpec;
use super::params::{opt_bool, opt_f64, opt_str, parse};
use crate::{EngineError, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "screen.list",
            "List screens",
            "{} (the screens known by name: {screens: [{name, group, width, height, input: touch|mouse, least: the least side of something to press, edges: {top, right, bottom, left} kept by its system}]})",
            false,
            list
        ),
        spec!(
            "stack.screen",
            "Choose the screen",
            "{name: one of screen.list's, side?: bool (on its side)} or {name?, width, height, input?: touch|mouse, edges?: {top?, right?, bottom?, left?}} for a size of your own (what every card is made for: sets the size of all of them, what is on them following its pins, and lets stack.check say what will not work there; returns {name, width, height})",
            true,
            choose
        ),
    ]
}

fn list(_: &mut Session, _: &Value) -> Result<Value> {
    let one = |k: &Known| {
        let (size, s) = k.held(false);
        json!({"name": k.name, "group": k.group, "width": size.width, "height": size.height, "input": s.input, "least": s.least, "edges": s.edges})
    };
    Ok(json!({"screens": KNOWN.iter().map(one).collect::<Vec<_>>()}))
}

fn choose(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "stack.screen";
    let name = opt_str(ID, p, "name")?.map(str::trim).filter(|n| !n.is_empty());
    let (width, height) = (opt_f64(ID, p, "width")?, opt_f64(ID, p, "height")?);
    let (size, screen) = match (width, height) {
        (None, None) => {
            let name =
                name.ok_or_else(|| EngineError::BadParams { cmd: ID, msg: "give the `name` of a screen, or a `width` and a `height`".into() })?;
            let known = Known::named(name).ok_or_else(|| {
                let names: Vec<&str> = KNOWN.iter().map(|k| k.name).collect();
                EngineError::NotFound(format!("a screen called `{name}` (there are {}; for another give its width and height)", names.join(", ")))
            })?;
            known.held(opt_bool(ID, p, "side")?.unwrap_or(false))
        }
        (Some(w), Some(h)) => {
            super::stack::check_side(ID, w)?;
            super::stack::check_side(ID, h)?;
            let input = p.get("input").filter(|v| !v.is_null()).map(|v| parse::<Input>(ID, "input", v)).transpose()?.unwrap_or_default();
            let edges = p.get("edges").filter(|v| !v.is_null()).map(|v| parse::<Insets>(ID, "edges", v)).transpose()?.unwrap_or_default();
            let sides = [edges.top, edges.right, edges.bottom, edges.left];
            if sides.iter().any(|e| !e.is_finite() || *e < 0.0) || edges.top + edges.bottom >= h || edges.left + edges.right >= w {
                return Err(EngineError::BadParams { cmd: ID, msg: "`edges` must be 0 or more and leave room between them".into() });
            }
            let name = name.map_or_else(|| super::stack::sized(w, h), str::to_string);
            (Size::new(w, h), Screen { edges, ..Screen::own(name, input) })
        }
        _ => return Err(EngineError::BadParams { cmd: ID, msg: "give both `width` and `height`".into() }),
    };
    let st = s.stack_mut();
    super::stack::resize_cards(st, size);
    let name = screen.name.clone();
    st.screen = Some(screen);
    Ok(json!({"name": name, "width": size.width, "height": size.height}))
}

/// What is the matter with an object on the screen the stack is made for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    /// Something to press that is smaller than `least` one way or both.
    Small { least: f64 },
    /// Words, or something to press, where the system draws its own: at the top, bottom or a side.
    Covered { by: &'static str },
}

/// An object that will not work well on the stack's screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Remark {
    pub id: WidgetId,
    pub name: String,
    pub fault: Fault,
    /// The same as a sentence, without the object's name.
    pub words: String,
}

/// Whether somebody presses `w`: a control, or an object with something of its own to do when it is.
fn pressed(w: &Widget) -> bool {
    use WidgetKind as K;
    let says = |event: &str| ["mouseUp", "mouseDown"].iter().any(|m| same_message(event, m));
    w.role.is_some()
        || matches!(w.kind, K::Button | K::Field | K::Checkbox | K::Slider | K::Dropdown)
        || w.logic.rules.iter().any(|r| r.enabled && says(&r.event))
        || (!w.logic.script.trim().is_empty() && hs_runtime::script::parse(&w.logic.script).is_ok_and(|s| s.handlers.iter().any(|h| says(&h.name))))
}

/// What on `card` and its background will not work well on the stack's screen; nothing when the
/// stack has not said what it is for.
pub fn remarks(stack: &Stack, card: CardId) -> Vec<Remark> {
    let Some(c) = stack.card(card).filter(|_| stack.screen.is_some()) else { return Vec::new() };
    let lists = [Owner::Background(c.background), Owner::Card(card)];
    let tops: Vec<&Widget> = lists.iter().filter_map(|o| stack.widgets(*o)).flatten().collect();
    let mut out = seen(stack, card, tops.iter().filter(|w| !w.is_window()).copied().collect());
    // What is in a window is looked at while that is open.
    for w in tops.iter().filter(|w| w.is_window()) {
        out.extend(seen(&super::windows::with_open(stack, w.id), card, vec![w]));
    }
    out
}

/// The same of `tops` and what is in them, as `stack` shows them on `card`.
fn seen(stack: &Stack, card: CardId, tops: Vec<&Widget>) -> Vec<Remark> {
    let (Some(screen), Some(layout)) = (&stack.screen, hs_layout::layout_card(stack, card)) else { return Vec::new() };
    let all = Rect::new(0.0, 0.0, stack.card_size.width, stack.card_size.height);
    let free = screen.free(stack.card_size).unwrap_or(all);
    let mut out = Vec::new();
    let mut left: Vec<&Widget> = tops.into_iter().rev().collect();
    while let Some(w) = left.pop() {
        let Some(at) = layout.placed(w.id).filter(|p| p.visible) else { continue };
        let press = pressed(w);
        let mut say = |fault, words| out.push(Remark { id: w.id, name: w.name.clone(), fault, words });
        let (wide, high) = (at.rect.width(), at.rect.height());
        if press && (wide < screen.least || high < screen.least) {
            let least = screen.least;
            let whom = if screen.input == Input::Touch { "a finger" } else { "the pointer" };
            say(
                Fault::Small { least },
                format!("too small for {whom}: {wide:.0} × {high:.0}, where {least} × {least} is the least on {}", screen.name),
            );
        }
        let b = at.bounds();
        let words = w.kind == WidgetKind::Text && !stack.widget_value(card, w.id, "text").as_text().trim().is_empty();
        // What is off the card altogether is not shown at all.
        let on_card = b.x1 > 0.0 && b.y1 > 0.0 && b.x0 < all.x1 && b.y0 < all.y1;
        if (press || words) && on_card {
            let by = [
                (b.y0 < free.y0, "top"),
                (b.y1 > free.y1 && free.y1 < all.y1, "bottom"),
                (b.x0 < free.x0, "left"),
                (b.x1 > free.x1 && free.x1 < all.x1, "right"),
            ];
            // A hair over the line is nothing anybody sees.
            let over = [free.y0 - b.y0, b.y1 - free.y1, free.x0 - b.x0, b.x1 - free.x1];
            if let Some(((_, by), _)) = by.into_iter().zip(over).find(|((there, _), over)| *there && *over > 0.5) {
                say(Fault::Covered { by }, format!("partly under what {} shows at the {by} itself", screen.name));
            }
        }
        // The parts of something to press are pressed as one.
        if !press {
            left.extend(w.children.iter().rev());
        }
    }
    out
}

/// The size a new object of `kind` has unless told otherwise: its usual one, but a control is big
/// enough to press on the stack's screen.
pub(super) fn big_enough(stack: &Stack, kind: WidgetKind, (w, h): (f64, f64)) -> (f64, f64) {
    use WidgetKind as K;
    let least =
        stack.screen.as_ref().filter(|_| matches!(kind, K::Button | K::Field | K::Checkbox | K::Slider | K::Dropdown)).map_or(0.0, |s| s.least);
    (w.max(least), h.max(least))
}

/// Whether a rule for `event` waits for a key that the stack's screen has not.
pub fn has_no_key_for(stack: &Stack, event: &str) -> bool {
    is_key_message(event) && stack.screen.as_ref().is_some_and(|s| s.input == Input::Touch)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Fault, remarks};
    use crate::Session;

    fn add(s: &mut Session, cmd: &str, p: serde_json::Value) -> u64 {
        s.execute(cmd, &p).unwrap()["id"].as_u64().unwrap()
    }

    #[test]
    fn a_screen_sets_every_cards_size_in_one_step() {
        let mut s = Session::untitled();
        s.execute("card.new", &json!({})).unwrap();
        let r = s.execute("stack.screen", &json!({"name": "iphone 17"})).unwrap();
        assert_eq!(r, json!({"name": "iPhone 17", "width": 402.0, "height": 874.0}));
        assert_eq!((s.stack().card_size.width, s.stack().screen.as_ref().unwrap().edges.top), (402.0, 62.0));
        s.execute("stack.screen", &json!({"name": "iPhone 17", "side": true})).unwrap();
        assert_eq!(s.stack().card_size.width, 874.0);
        assert!(s.undo());
        assert_eq!(s.stack().card_size.width, 402.0);

        s.execute("stack.screen", &json!({"name": "Kiosk", "width": 1080, "height": 1920, "input": "touch", "edges": {"bottom": 40}})).unwrap();
        let k = s.stack().screen.clone().unwrap();
        assert_eq!((k.name.as_str(), k.least, k.edges.bottom), ("Kiosk", 44.0, 40.0));
        // Another size by hand is no longer that screen.
        s.execute("stack.set", &json!({"width": 500})).unwrap();
        let k = s.stack().screen.clone().unwrap();
        assert_eq!((k.name.as_str(), k.least, k.edges.bottom), ("500 × 1920", 44.0, 0.0));
        for bad in [
            json!({}),
            json!({"name": "Nokia"}),
            json!({"width": 400}),
            json!({"width": 4, "height": 400}),
            json!({"width": 100, "height": 100, "edges": {"top": 60, "bottom": 40}}),
        ] {
            assert!(s.execute("stack.screen", &bad).is_err(), "{bad}");
        }
        assert_eq!(s.execute("screen.list", &json!({})).unwrap()["screens"][0]["name"], "iPhone 17");
    }

    #[test]
    fn what_will_not_work_on_the_screen_is_said() {
        let mut s = Session::untitled();
        let card = s.current;
        let small = add(&mut s, "widget.add", json!({"kind": "rectangle", "name": "Dot", "x": 100, "y": 200, "width": 30, "height": 60}));
        let title = add(&mut s, "widget.add", json!({"kind": "text", "name": "Title", "x": 20, "y": 10, "props": {"text": "Hello"}}));
        let sky = add(&mut s, "widget.add", json!({"kind": "rectangle", "name": "Sky", "x": 0, "y": 0, "width": 402, "height": 300}));
        assert_eq!(remarks(s.stack(), card), vec![], "nobody has said what it is for");
        s.execute("stack.screen", &json!({"name": "iPhone 17"})).unwrap();
        let got = |s: &Session| remarks(s.stack(), card).into_iter().map(|r| (r.id.0, r.fault)).collect::<Vec<_>>();
        assert_eq!(got(&s), [(title, Fault::Covered { by: "top" })], "artwork may go under the clock, words may not");
        // The rectangle is only artwork until something happens when it is pressed.
        s.execute("logic.set", &json!({"target": small, "script": "on mouseUp\n  beep\nend mouseUp"})).unwrap();
        assert_eq!(got(&s)[0], (small, Fault::Small { least: 44.0 }));
        let words = &remarks(s.stack(), card)[0].words;
        assert_eq!(words, "too small for a finger: 30 × 60, where 44 × 44 is the least on iPhone 17");
        s.execute(
            "widget.set",
            &json!({"id": sky, "rules": [{"event": "keyDown", "key": "Space", "actions": [{"do": "goToCard", "target": {"card": "next"}}]}]}),
        )
        .unwrap();
        let checked = s.execute("stack.check", &json!({})).unwrap()["warnings"].to_string();
        for part in
            ["too small for a finger", "partly under what iPhone 17 shows at the top itself", "waits for a key, and iPhone 17 has no keyboard"]
        {
            assert!(checked.contains(part), "{part}: {checked}");
        }
        // With a mouse the same dot is big enough.
        s.execute("stack.screen", &json!({"name": "Desktop"})).unwrap();
        assert_eq!(got(&s), []);
    }

    /// Ready-made controls and the older ones come big enough for the screen they are put on.
    #[test]
    fn controls_come_big_enough_for_a_finger() {
        for screen in ["iPhone 17", "Android phone", "Desktop"] {
            let mut s = Session::untitled();
            s.execute("stack.screen", &json!({"name": screen})).unwrap();
            for kind in ["button", "checkbox", "toggle", "slider", "textInput", "list"] {
                add(&mut s, "widget.prebuilt", json!({"kind": kind, "x": 40, "y": 100}));
            }
            for kind in ["button", "field", "checkbox", "slider", "dropdown"] {
                add(&mut s, "widget.add", json!({"kind": kind, "x": 40, "y": 400}));
            }
            assert_eq!(remarks(s.stack(), s.current), vec![], "{screen}");
        }
        // The artwork of a toggle keeps its shape, in the middle of the room it now has.
        let mut s = Session::untitled();
        s.execute("stack.screen", &json!({"name": "Android phone"})).unwrap();
        let id = add(&mut s, "widget.prebuilt", json!({"kind": "toggle", "x": 40, "y": 100}));
        let w = s.stack().find_widget(hs_doc::WidgetId(id)).unwrap().1;
        assert_eq!((w.frame.width(), w.frame.height()), (48.0, 48.0));
        assert_eq!(w.children[0].frame, hs_doc::Rect::new(2.0, 12.0, 46.0, 36.0));
    }
}
