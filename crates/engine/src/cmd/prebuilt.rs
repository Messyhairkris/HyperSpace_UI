//! Prebuilt controls (the style guide's step 11): a button, checkbox, toggle, slider, text input
//! or list made of ordinary shapes with a role, its parts named as the role's contract asks
//! (`hs_doc::roles`). Nothing in them is special: restyle, reshape or replace any part, or make
//! one a component to reuse it.

use hs_doc::{Color, Owner, Rect, Role, TextAlign, Value, Widget, WidgetId, WidgetKind};
use serde_json::{Value as Json, json};

use super::CommandSpec;
use super::params::{opt_f64, opt_str, opt_u64, req_str};
use crate::{EngineError, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![spec!(
        "widget.prebuilt",
        "Insert prebuilt control",
        "{kind: \"button\"|\"checkbox\"|\"toggle\"|\"slider\"|\"textInput\"|\"list\", name?, words?: what a button or checkbox says, or a text input's hint, text?: the same, or what is typed in a text input already, x?, y?, width?, height? (a toggle keeps its shape), layer?: \"card\"|\"background\", parent?: container widget id (a frame, a group or a window it goes into; x and y are relative to that), props?: {checked} for a checkbox or toggle, {min, max, step, value} for a slider, {text} for what is typed already, {items: [text], selected: index or -1} for a list, and as widget.set takes them: style? (its fill, stroke and corners go to its back, its letters to its words), visible?, locked?, pins?, script?, formulas?, rules?} (a group of plain shapes with the role and the parts its contract names - On/Off, Track/Fill/Thumb, Text/Placeholder, Items/Highlight - so every part stays editable; selects it; returns {id, parts: {name: id}}, to give a part its own style with widget.set)",
        true,
        prebuilt
    )]
}

const ACCENT: Color = Color::rgb(0x4d, 0x91, 0xd1);
const LINE: Color = Color::rgb(0x8b, 0x8d, 0x98);
const MUTED: Color = Color::rgb(0x9a, 0xa3, 0xad);
const INK: Color = Color::rgb(0x20, 0x2b, 0x38);
const TRACK: Color = Color::rgb(0xc9, 0xcd, 0xd4);

/// Hands out ids from the stack's counter.
struct Ids<'a>(&'a mut hs_doc::Stack);

impl Ids<'_> {
    fn shape(&mut self, kind: WidgetKind, name: &str, r: [f64; 4]) -> Widget {
        let id = WidgetId(self.0.alloc_id());
        Widget::new(id, kind, name, Rect::new(r[0], r[1], r[0] + r[2], r[1] + r[3]))
    }

    fn rect(&mut self, name: &str, r: [f64; 4], fill: Option<Color>, stroke: Option<Color>, radius: f64) -> Widget {
        let mut w = self.shape(WidgetKind::Rectangle, name, r);
        w.style.fill = fill;
        w.style.stroke = stroke;
        w.style.corner_radius = radius;
        w
    }

    fn ellipse(&mut self, name: &str, r: [f64; 4], fill: Color, stroke: Option<Color>) -> Widget {
        let mut w = self.shape(WidgetKind::Ellipse, name, r);
        w.style.fill = Some(fill);
        w.style.stroke = stroke;
        w.style.stroke_width = 2.0;
        w
    }

    fn text(&mut self, name: &str, r: [f64; 4], text: &str, color: Color, align: TextAlign) -> Widget {
        let mut w = self.shape(WidgetKind::Text, name, r);
        w.props.insert("text".into(), Value::from(text));
        w.style.text_color = color;
        w.style.text_align = align;
        w
    }

    fn group(&mut self, name: &str, r: [f64; 4], children: Vec<Widget>) -> Widget {
        let mut g = self.shape(WidgetKind::Group, name, r);
        g.children = children;
        g
    }
}

/// How the parts of a control go with it when it is made bigger, by name: its back fills it, its
/// words and its mark stay in the middle, a thumb stays round. Parts not named scale with it.
fn pin(kind: &str, w: &mut Widget) {
    use hs_doc::pins::{Pin, Pins};
    for c in &mut w.children {
        let (horizontal, vertical) = match (kind, c.name.as_str()) {
            ("button" | "checkbox", "Label") | ("slider", "Track" | "Fill") => (Pin::Both, Pin::Center),
            ("checkbox", "On" | "Off") => (Pin::Start, Pin::Center),
            ("slider", "Thumb") => (Pin::Center, Pin::Center),
            ("list", "Highlight") => (Pin::Both, Pin::Start),
            ("button" | "textInput" | "list", _) => (Pin::Both, Pin::Both),
            _ => continue,
        };
        c.pins = Pins { horizontal, vertical };
    }
}

/// The control of `kind` with its top-left corner at (x, y).
fn build(ids: &mut Ids, kind: &str, x: f64, y: f64) -> Option<Widget> {
    let mut w = match kind {
        "button" => {
            let back = ids.rect("Back", [0.0, 0.0, 120.0, 36.0], Some(ACCENT), None, 8.0);
            let label = ids.text("Label", [0.0, 7.0, 120.0, 22.0], "Button", Color::WHITE, TextAlign::Center);
            let mut g = ids.group("Button", [x, y, 120.0, 36.0], vec![back, label]);
            g.role = Some(Role::Button);
            g
        }
        "checkbox" => {
            let off = ids.rect("Off", [0.0, 2.0, 20.0, 20.0], Some(Color::WHITE), Some(LINE), 4.0);
            let box_on = ids.rect("Box", [0.0, 2.0, 20.0, 20.0], Some(ACCENT), None, 4.0);
            let mut tick = ids.shape(WidgetKind::Path, "Tick", [4.0, 7.0, 12.0, 9.0]);
            tick.props.insert("d".into(), Value::from("M0 4.5 L4.5 9 L12 0"));
            tick.style.stroke = Some(Color::WHITE);
            tick.style.stroke_width = 2.5;
            let mut on = ids.group("On", [0.0, 2.0, 20.0, 20.0], vec![box_on, tick]);
            // The group sits 2 down; its parts are relative to it.
            on.children[0].frame = Rect::new(0.0, 0.0, 20.0, 20.0);
            on.children[1].frame = Rect::new(4.0, 5.0, 16.0, 14.0);
            let label = ids.text("Label", [28.0, 0.0, 132.0, 24.0], "Checkbox", INK, TextAlign::Left);
            let mut g = ids.group("Checkbox", [x, y, 160.0, 24.0], vec![off, on, label]);
            g.role = Some(Role::Checkbox);
            g.props.insert("checked".into(), Value::Bool(false));
            g
        }
        "toggle" => {
            let off_track = ids.rect("Track", [0.0, 0.0, 44.0, 24.0], Some(TRACK), None, 12.0);
            let off_knob = ids.ellipse("Knob", [2.0, 2.0, 20.0, 20.0], Color::WHITE, None);
            let off = ids.group("Off", [0.0, 0.0, 44.0, 24.0], vec![off_track, off_knob]);
            let on_track = ids.rect("Track", [0.0, 0.0, 44.0, 24.0], Some(ACCENT), None, 12.0);
            let on_knob = ids.ellipse("Knob", [22.0, 2.0, 20.0, 20.0], Color::WHITE, None);
            let on = ids.group("On", [0.0, 0.0, 44.0, 24.0], vec![on_track, on_knob]);
            let mut g = ids.group("Toggle", [x, y, 44.0, 24.0], vec![off, on]);
            g.role = Some(Role::Toggle);
            g.props.insert("checked".into(), Value::Bool(false));
            g
        }
        "slider" => {
            let track = ids.rect("Track", [10.0, 10.0, 180.0, 4.0], Some(TRACK), None, 2.0);
            let fill = ids.rect("Fill", [10.0, 10.0, 90.0, 4.0], Some(ACCENT), None, 2.0);
            let thumb = ids.ellipse("Thumb", [90.0, 2.0, 20.0, 20.0], Color::WHITE, Some(ACCENT));
            let mut g = ids.group("Slider", [x, y, 200.0, 24.0], vec![track, fill, thumb]);
            g.role = Some(Role::Slider);
            for (k, v) in [("min", 0.0), ("max", 100.0), ("step", 1.0), ("value", 50.0)] {
                g.props.insert(k.into(), Value::Number(v));
            }
            g
        }
        "textInput" => {
            let back = ids.rect("Back", [0.0, 0.0, 200.0, 32.0], Some(Color::WHITE), Some(LINE), 6.0);
            let text = ids.text("Text", [6.0, 5.0, 188.0, 22.0], "", INK, TextAlign::Left);
            let hint = ids.text("Placeholder", [6.0, 5.0, 188.0, 22.0], "Type here", MUTED, TextAlign::Left);
            let mut g = ids.group("Text input", [x, y, 200.0, 32.0], vec![back, text, hint]);
            g.role = Some(Role::TextInput);
            g.props.insert("text".into(), Value::from(""));
            g
        }
        "list" => {
            let back = ids.rect("Back", [0.0, 0.0, 200.0, 120.0], Some(Color::WHITE), Some(LINE), 6.0);
            let highlight = ids.rect("Highlight", [2.0, 6.0, 196.0, 17.5], Some(Color::rgba(0x4d, 0x91, 0xd1, 0x40)), None, 3.0);
            let items = ids.text("Items", [2.0, 4.0, 196.0, 112.0], "", INK, TextAlign::Left);
            let mut g = ids.group("List", [x, y, 200.0, 120.0], vec![back, highlight, items]);
            g.role = Some(Role::List);
            g.props.insert("items".into(), Value::List(vec![Value::from("First"), Value::from("Second"), Value::from("Third")]));
            g.props.insert("selected".into(), Value::Number(-1.0));
            g
        }
        _ => return None,
    };
    pin(kind, &mut w);
    hs_doc::roles::apply(&mut w);
    Some(w)
}

/// Makes a control at least `least` wide and high: a back fills the new room, while a mark, a knob
/// and words stay as they are in the middle of it.
fn grow(kind: &str, w: &mut Widget, least: f64) {
    let old = hs_doc::Size::new(w.frame.width(), w.frame.height());
    let more = hs_geom::Vec2::new((least - old.width).max(0.0), (least - old.height).max(0.0));
    if more == hs_geom::Vec2::ZERO {
        return;
    }
    w.frame = Rect::new(w.frame.x0, w.frame.y0, w.frame.x1 + more.x, w.frame.y1 + more.y);
    match kind {
        "toggle" => w.children.iter_mut().for_each(|c| c.frame = c.frame + more / 2.0),
        "textInput" => {
            hs_doc::pins::follow(w, old);
            for c in w.children.iter_mut().filter(|c| c.kind == WidgetKind::Text) {
                let r = c.frame;
                c.frame = Rect::new(r.x0, r.y0 + more.y / 2.0, r.x1, r.y1 - more.y / 2.0);
            }
        }
        _ => hs_doc::pins::follow(w, old),
    }
    hs_doc::roles::apply(w);
}

fn prebuilt(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "widget.prebuilt";
    let kind = req_str(ID, p, "kind")?.to_string();
    let card = s.stack().card(s.current).ok_or_else(|| EngineError::NotFound(s.current.to_string()))?;
    let owner = match opt_str(ID, p, "layer")? {
        None | Some("card") => Owner::Card(card.id),
        Some("background") => Owner::Background(card.background),
        Some(other) => return Err(EngineError::BadParams { cmd: ID, msg: format!("`layer` must be card or background, not `{other}`") }),
    };
    let (x, y) = (opt_f64(ID, p, "x")?.unwrap_or(40.0), opt_f64(ID, p, "y")?.unwrap_or(40.0));
    let st = s.stack_mut();
    let least = st.screen.as_ref().map_or(0.0, |s| s.least);
    let mut w = build(&mut Ids(st), &kind, x, y).ok_or_else(|| EngineError::BadParams {
        cmd: ID,
        msg: format!(
            "no prebuilt `{kind}`: button, checkbox, toggle, slider, textInput or list; a text, a shape or a picture is made with widget.add"
        ),
    })?;
    grow(&kind, &mut w, least);
    if let Some(name) = opt_str(ID, p, "name")? {
        w.name = name.to_string();
    }
    if let Some(typed) = p.get("text").filter(|v| !v.is_null()) {
        super::widget::merge_props(ID, &mut w, &json!({"text": typed}))?;
    }
    if let Some(words) = opt_str(ID, p, "words")? {
        let says = w.children.iter_mut().find(|c| matches!(c.name.as_str(), "Label" | "Placeholder"));
        let says = says.ok_or_else(|| EngineError::BadParams { cmd: ID, msg: format!("a {kind} says nothing: leave `words` out") })?;
        says.props.insert("text".into(), words.into());
    }
    let (width, height) = (opt_f64(ID, p, "width")?, opt_f64(ID, p, "height")?);
    if kind != "toggle" && (width.is_some() || height.is_some()) {
        let (f, least) = (w.frame, w.kind.min_side());
        let (width, height) = (width.unwrap_or(f.width()).max(least), height.unwrap_or(f.height()).max(least));
        w.frame = Rect::new(f.x0, f.y0, f.x0 + width, f.y0 + height);
        hs_doc::pins::follow(&mut w, f.size());
        hs_doc::roles::apply(&mut w);
    }
    let parts: serde_json::Map<String, Json> = w.children.iter().map(|c| (c.name.clone(), json!(c.id.0))).collect();
    let id = w.id;
    if let Some(props) = p.get("props").filter(|v| !v.is_null()) {
        super::widget::merge_props(ID, &mut w, props)?;
        hs_doc::roles::apply(&mut w);
    }
    super::widget::put_into(st, owner, opt_u64(ID, p, "parent")?.map(WidgetId), w)?;
    super::widget::set_rest(s, id, p)?;
    s.selection = vec![id];
    Ok(json!({"id": id.0, "parts": parts}))
}

#[cfg(test)]
mod tests {
    use hs_doc::{Value, WidgetId};
    use serde_json::json;

    use crate::Session;

    fn insert(s: &mut Session, kind: &str) -> u64 {
        s.execute("widget.prebuilt", &json!({"kind": kind})).unwrap()["id"].as_u64().unwrap()
    }

    fn part_visible(s: &Session, id: u64, name: &str) -> bool {
        s.stack().find_widget(WidgetId(id)).unwrap().1.children.iter().find(|c| c.name == name).unwrap().visible
    }

    #[test]
    fn prebuilt_controls_work_through_their_roles() {
        let mut s = Session::untitled();
        let check = insert(&mut s, "checkbox");
        assert!(!part_visible(&s, check, "On") && part_visible(&s, check, "Off"));
        s.execute("browse.set", &json!({"id": check, "value": true})).unwrap();
        assert!(part_visible(&s, check, "On") && !part_visible(&s, check, "Off"));

        let slider = insert(&mut s, "slider");
        s.execute("browse.set", &json!({"id": slider, "value": 100})).unwrap();
        let thumb = s.stack().find_widget(WidgetId(slider)).unwrap().1.children[2].frame;
        assert_eq!(thumb.center().x, 190.0, "at the track's end");

        let input = insert(&mut s, "textInput");
        assert!(part_visible(&s, input, "Placeholder"));
        s.execute("browse.set", &json!({"id": input, "value": "Ada"})).unwrap();
        assert!(!part_visible(&s, input, "Placeholder"));

        let list = insert(&mut s, "list");
        s.execute("browse.set", &json!({"id": list, "value": "Second"})).unwrap();
        let w = s.stack().find_widget(WidgetId(list)).unwrap().1;
        assert_eq!(w.props["selected"], Value::Number(1.0));
        assert!(w.children[1].visible, "the highlight shows");

        assert!(s.execute("widget.prebuilt", &json!({"kind": "dial"})).is_err());
        assert_eq!(s.stack().problems(), vec![]);
    }

    #[test]
    fn a_control_goes_into_the_window_it_is_for() {
        let mut s = Session::untitled();
        let run = |s: &mut Session, cmd: &str, p: serde_json::Value| s.execute(cmd, &p);
        let sure =
            run(&mut s, "widget.add", json!({"kind": "frame", "name": "Sure", "window": {"kind": "popUp", "clickAway": false}})).unwrap()["id"]
                .clone();
        let closes = json!([{"event": "mouseUp", "actions": [{"do": "closeWindow"}]}]);
        let yes =
            run(&mut s, "widget.prebuilt", json!({"kind": "button", "words": "Yes", "parent": sure, "x": 10, "y": 60, "rules": closes})).unwrap();
        let w = s.stack().find_widget(WidgetId(sure.as_u64().unwrap())).unwrap().1;
        assert_eq!((w.children.len(), json!(w.children[0].id.0), w.children[0].frame.y0), (1, yes["id"].clone(), 60.0));
        assert!(!run(&mut s, "stack.check", json!({})).unwrap()["warnings"].to_string().contains("nothing closes"));
        let why = run(&mut s, "widget.prebuilt", json!({"kind": "button", "parent": yes["parts"]["Label"]})).unwrap_err().to_string();
        assert!(why.contains("not a frame or group"), "{why}");
    }

    /// Bigger means bigger: the artwork goes with the control, by a command as by a handler, and an
    /// instance of one too.
    #[test]
    fn a_control_made_bigger_takes_its_parts_along() {
        let mut s = Session::untitled();
        let part = |s: &Session, id: u64, name: &str| {
            let f = s.stack().find_widget(WidgetId(id)).unwrap().1.children.iter().find(|c| c.name == name).unwrap().frame;
            [f.x0, f.y0, f.width(), f.height()]
        };
        let button = insert(&mut s, "button");
        s.execute("widget.set", &json!({"id": button, "width": 240, "height": 60})).unwrap();
        assert_eq!((part(&s, button, "Back"), part(&s, button, "Label")), ([0.0, 0.0, 240.0, 60.0], [0.0, 19.0, 240.0, 22.0]));
        s.execute("logic.set", &json!({"target": button, "script": "on mouseUp\n  set the width of me to 120\nend mouseUp"})).unwrap();
        s.execute("message.send", &json!({"target": button, "message": "mouseUp"})).unwrap();
        assert_eq!(part(&s, button, "Back"), [0.0, 0.0, 120.0, 60.0]);

        let slider = insert(&mut s, "slider");
        s.execute("widget.set", &json!({"id": slider, "width": 420})).unwrap();
        assert_eq!((part(&s, slider, "Track")[2], part(&s, slider, "Fill")[2]), (400.0, 200.0));
        assert_eq!(part(&s, slider, "Thumb"), [200.0, 2.0, 20.0, 20.0], "round, in the middle of the longer track");

        s.execute("component.create", &json!({"id": button, "name": "Button"})).unwrap();
        let copy = s.execute("component.instance", &json!({"component": "Button"})).unwrap()["id"].as_u64().unwrap();
        s.execute("widget.set", &json!({"id": copy, "width": 300})).unwrap();
        for _ in 0..3 {
            s.execute("widget.nudge", &json!({"ids": [copy], "dx": 1, "dy": 0})).unwrap();
        }
        assert_eq!((part(&s, copy, "Back")[2], part(&s, button, "Back")[2]), (300.0, 120.0));
        // The main grows: the instance keeps the size it was given, and its parts fill that.
        s.execute("widget.set", &json!({"id": button, "width": 200, "height": 80})).unwrap();
        assert_eq!(part(&s, copy, "Back"), [0.0, 0.0, 300.0, 60.0]);
    }
}
