//! Design commands (the Visual Design & Style Guide, 2026-12-17): group and ungroup, and roles
//! on design objects. Every visible object starts as an editable design object; "Make
//! interactive" attaches a role, "Detach behavior" removes it, and the artwork never changes.

use hs_doc::{Role, Widget, WidgetId, WidgetKind};
use serde_json::{Value, json};

use super::CommandSpec;
use super::params::{opt_u64, parse};
use super::widget::{ids_or_selection, parent_of};
use crate::{EngineError, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "widget.group",
            "Group",
            "{ids?: [widget id] (default the selection)} (puts objects that share a parent and layer into a new group that fits around them, where the front-most one was; selects it; returns {id})",
            true,
            group
        ),
        spec!(
            "widget.ungroup",
            "Ungroup",
            "{id?} (default the one selected group: its children take its place, where and as turned as they are on screen; refused for a group with a role or logic, so nothing is lost; returns {ids})",
            true,
            ungroup
        ),
        spec!(
            "widget.role",
            "Make interactive",
            "{ids?: [widget id] (default the selection), role: \"button\"|\"link\"|null} (attaches a role to any object or group - its whole bounds take clicks, it shows a pressed state and gets mouseDown/mouseUp itself - or, with null, detaches it; the artwork and its logic stay)",
            true,
            role
        ),
        spec!(
            "widget.shapes",
            "Convert to editable shapes",
            "{id?} (a Button widget becomes a group with the button role - a rectangle with its fill, stroke and corners, and its label as a text object - keeping its id, name and logic; returns {id, label: text object id})",
            true,
            shapes
        ),
        spec!(
            "widget.path",
            "Convert to path",
            "{ids?: [widget id] (default the selection)} (rectangles, ellipses, lines, polygons and stars become paths with the same outline - a rectangle's rounded corners as curves - keeping their id, name, frame, style, role and logic, so their points can be edited; anything else is left as it is; returns {ids} of those converted)",
            true,
            to_path
        ),
    ]
}

/// Props that only describe a shape's outline, which a path's `d` replaces.
const OUTLINE_PROPS: [&str; 4] = ["rising", "sides", "points", "ratio"];

fn to_path(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.path";
    let ids = ids_or_selection(ID, s, p)?;
    let mut done = Vec::new();
    for id in ids {
        let Some(w) = s.stack_mut().find_widget_mut(id) else { continue };
        if w.kind == WidgetKind::Path {
            continue;
        }
        let Some(path) = hs_doc::shape::as_path(w) else { continue };
        w.kind = WidgetKind::Path;
        w.props.retain(|k, _| !OUTLINE_PROPS.contains(&k.as_str()));
        w.props.insert("d".into(), hs_doc::shape::svg(&path).into());
        // Corners are now part of the outline.
        w.style.corner_radius = 0.0;
        done.push(id.0);
    }
    if done.is_empty() {
        return Err(EngineError::BadParams {
            cmd: ID,
            msg: "nothing to convert: rectangles, ellipses, lines, polygons and stars become paths".into(),
        });
    }
    Ok(json!({"ids": done}))
}

/// One widget id: `id`, or the single selected widget.
fn one(cmd: &'static str, s: &Session, p: &Value) -> Result<WidgetId> {
    match opt_u64(cmd, p, "id")? {
        Some(id) => Ok(WidgetId(id)),
        None => match s.selection.as_slice() {
            [one] => Ok(*one),
            _ => Err(EngineError::BadParams { cmd, msg: "give `id` or select one object".into() }),
        },
    }
}

fn group(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.group";
    let ids = ids_or_selection(ID, s, p)?;
    let first = ids[0];
    let owner = s.stack().find_widget(first).map(|(o, _)| o);
    let parent = parent_of(s, first);
    if ids.iter().any(|id| s.stack().find_widget(*id).map(|(o, _)| o) != owner || parent_of(s, *id) != parent) {
        return Err(EngineError::BadParams { cmd: ID, msg: "group objects that sit side by side: same layer, same frame or group".into() });
    }
    if let Some(pid) = parent
        && s.stack().find_widget(pid).is_some_and(|(_, w)| w.layout.is_some())
    {
        return Err(EngineError::Refused("the objects are in an Auto Layout frame, which places them itself; group them outside it".into()));
    }
    let st = s.stack_mut();
    let gid = WidgetId(st.alloc_id());
    let (list, _) = st.locate_widget_mut(first).ok_or_else(|| EngineError::NotFound(first.to_string()))?;
    let mut at: Vec<usize> = list.iter().enumerate().filter(|(_, w)| ids.contains(&w.id)).map(|(i, _)| i).collect();
    at.sort_unstable();
    let front = *at.last().ok_or_else(|| EngineError::NotFound(first.to_string()))?;
    let mut members: Vec<Widget> = at.iter().rev().map(|&i| list.remove(i)).collect();
    members.reverse();
    let bounds = members.iter().skip(1).fold(members[0].frame, |r, m| r.union(m.frame));
    let origin = bounds.origin().to_vec2();
    for m in &mut members {
        m.frame = m.frame - origin;
    }
    let mut g = Widget::new(gid, WidgetKind::Group, "Group", bounds);
    g.children = members;
    list.insert(front + 1 - at.len(), g);
    s.selection = vec![gid];
    Ok(json!({"id": gid.0}))
}

fn ungroup(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.ungroup";
    let id = one(ID, s, p)?;
    let (_, g) = s.stack().find_widget(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    if g.kind != WidgetKind::Group {
        return Err(EngineError::BadParams { cmd: ID, msg: format!("`{}` is not a group", g.name) });
    }
    if g.logic.off {
        return Err(EngineError::Refused(format!(
            "the logic of `{}` is switched off, and ungrouping would switch what is in it on: switch it on first",
            g.name
        )));
    }
    if g.role.is_some() || !g.logic.is_empty() {
        return Err(EngineError::Refused(format!(
            "`{}` has a role or logic, which ungrouping would lose: detach its behavior and clear its logic first",
            g.name
        )));
    }
    let st = s.stack_mut();
    let (list, at) = st.locate_widget_mut(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    let g = list.remove(at);
    let origin = g.frame.origin().to_vec2();
    let mut ids = Vec::new();
    for (i, mut child) in g.children.into_iter().enumerate() {
        child.frame = child.frame + origin;
        // A turned group's children keep their look: each centre turns about the group's centre
        // and each takes the group's turn as well as its own.
        if g.rotation != 0.0 {
            let c = child.frame.center();
            let moved = hs_geom::Affine::rotate_about(g.rotation.to_radians(), g.frame.center()) * c;
            child.frame = child.frame + (moved - c);
            child.rotation = hs_doc::normal_degrees(child.rotation + g.rotation);
        }
        ids.push(child.id);
        list.insert(at + i, child);
    }
    s.selection = ids.clone();
    Ok(json!({"ids": ids.iter().map(|i| i.0).collect::<Vec<_>>()}))
}

fn role(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.role";
    let ids = ids_or_selection(ID, s, p)?;
    let role: Option<Role> = match p.get("role") {
        None => return Err(EngineError::BadParams { cmd: ID, msg: "give `role`: \"button\", \"link\" or null".into() }),
        Some(Value::Null) => None,
        Some(v) => Some(parse(ID, "role", v)?),
    };
    for id in ids {
        if let Some(w) = s.stack_mut().find_widget_mut(id) {
            w.role = role;
        }
    }
    Ok(Value::Null)
}

fn shapes(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.shapes";
    let id = one(ID, s, p)?;
    let card = s.current;
    let label = s.stack().widget_value(card, id, "label").as_text();
    let st = s.stack_mut();
    let rect_id = WidgetId(st.alloc_id());
    let text_id = WidgetId(st.alloc_id());
    let w = st.find_widget_mut(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    if w.kind != WidgetKind::Button {
        return Err(EngineError::BadParams {
            cmd: ID,
            msg: "only Button widgets convert so far; shapes, text and groups already are design objects".into(),
        });
    }
    let size = hs_geom::Rect::new(0.0, 0.0, w.frame.width(), w.frame.height());
    let mut rect = Widget::new(rect_id, WidgetKind::Rectangle, "Background", size);
    rect.style.fill = w.style.fill;
    rect.style.stroke = w.style.stroke;
    rect.style.stroke_width = w.style.stroke_width;
    rect.style.corner_radius = w.style.corner_radius;
    rect.style.fills = w.style.fills.clone();
    rect.style.strokes = w.style.strokes.clone();
    rect.style.shadows = w.style.shadows.clone();
    let mut text = Widget::new(text_id, WidgetKind::Text, "Label", size);
    text.props.insert("text".into(), label.into());
    text.style.text_color = w.style.text_color;
    text.style.font_size = w.style.font_size;
    text.style.text_align = w.style.text_align;
    w.kind = WidgetKind::Group;
    w.props.clear();
    w.style = hs_doc::Style { opacity: w.style.opacity, ..hs_doc::Style::default() };
    w.role = Some(w.role.unwrap_or(Role::Button));
    w.children = vec![rect, text];
    s.selection = vec![id];
    Ok(json!({"id": id.0, "label": text_id.0}))
}

#[cfg(test)]
mod tests {
    use hs_doc::{Role, WidgetId, WidgetKind};
    use serde_json::json;

    use crate::Session;

    fn add(s: &mut Session, kind: &str, x: f64, y: f64) -> u64 {
        s.execute("widget.add", &json!({"kind": kind, "x": x, "y": y, "width": 100, "height": 40})).unwrap()["id"].as_u64().unwrap()
    }

    #[test]
    fn group_and_ungroup_keep_everything_where_it_is() {
        let mut s = Session::untitled();
        let a = add(&mut s, "rectangle", 100.0, 100.0);
        let b = add(&mut s, "text", 150.0, 120.0);
        let c = add(&mut s, "ellipse", 400.0, 400.0);
        let g = s.execute("widget.group", &json!({"ids": [a, b]})).unwrap()["id"].as_u64().unwrap();
        let (_, group) = s.stack().find_widget(WidgetId(g)).unwrap();
        assert_eq!(group.kind, WidgetKind::Group);
        assert_eq!((group.frame.x0, group.frame.y0, group.frame.x1, group.frame.y1), (100.0, 100.0, 250.0, 160.0));
        assert_eq!(group.children[1].frame.x0, 50.0, "children are relative to the group");
        // It sits where the front-most member was: behind the ellipse added after them.
        assert_eq!(s.stack().cards[0].widgets.iter().map(|w| w.id.0).collect::<Vec<_>>(), vec![g, c]);
        assert_eq!(s.selection, vec![WidgetId(g)]);
        s.execute("widget.ungroup", &json!({})).unwrap();
        let ids: Vec<u64> = s.stack().cards[0].widgets.iter().map(|w| w.id.0).collect();
        assert_eq!(ids, vec![a, b, c]);
        assert_eq!(s.stack().find_widget(WidgetId(b)).unwrap().1.frame.x0, 150.0);
        // Not side by side: refused.
        let f = s.execute("widget.add", &json!({"kind": "frame"})).unwrap()["id"].as_u64().unwrap();
        let inner = s.execute("widget.add", &json!({"kind": "rectangle", "parent": f})).unwrap()["id"].as_u64().unwrap();
        assert!(s.execute("widget.group", &json!({"ids": [a, inner]})).is_err());
        assert!(s.execute("widget.ungroup", &json!({"id": a})).is_err());
        // One undo step each.
        assert!(s.undo());
    }

    #[test]
    fn any_group_can_become_a_button_and_back() {
        let mut s = Session::untitled();
        let a = add(&mut s, "rectangle", 0.0, 0.0);
        let b = add(&mut s, "text", 10.0, 10.0);
        let g = s.execute("widget.group", &json!({"ids": [a, b]})).unwrap()["id"].as_u64().unwrap();
        s.execute("widget.role", &json!({"role": "button"})).unwrap();
        assert_eq!(s.stack().find_widget(WidgetId(g)).unwrap().1.role, Some(Role::Button));
        // A click on either shape belongs to the group.
        let top = &s.stack().cards[0].widgets[0];
        assert_eq!(top.role_owner(WidgetId(b)), Some(WidgetId(g)));
        assert_eq!(top.role_owner(WidgetId(g)), Some(WidgetId(g)));
        // With a role it cannot be ungrouped by accident; detached, it can.
        assert!(s.execute("widget.ungroup", &json!({})).is_err());
        s.execute("widget.role", &json!({"role": null})).unwrap();
        assert_eq!(s.stack().cards[0].widgets[0].role_owner(WidgetId(b)), None);
        s.execute("widget.ungroup", &json!({})).unwrap();
        assert!(s.execute("widget.role", &json!({"ids": [a], "role": "dial"})).is_err());
    }

    #[test]
    fn a_button_widget_converts_to_shapes_and_keeps_working() {
        let mut s = Session::untitled();
        let b = s.execute("widget.add", &json!({"kind": "button", "name": "Go"})).unwrap()["id"].as_u64().unwrap();
        s.execute("widget.set", &json!({"id": b, "props": {"label": "Next"}})).unwrap();
        s.execute("logic.set", &json!({"target": b, "script": "on mouseUp\n  go to the next card\nend mouseUp"})).unwrap();
        s.execute("card.new", &json!({})).unwrap();
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        let first = s.current;
        let r = s.execute("widget.shapes", &json!({"id": b})).unwrap();
        let (_, w) = s.stack().find_widget(WidgetId(b)).unwrap();
        assert_eq!((w.kind, w.role, w.name.as_str()), (WidgetKind::Group, Some(Role::Button), "Go"));
        assert_eq!(w.children[0].kind, WidgetKind::Rectangle);
        assert_eq!(w.children[0].style.corner_radius, 6.0);
        assert_eq!(w.children[1].prop("text").as_text(), "Next");
        assert_eq!(r["label"].as_u64(), Some(w.children[1].id.0));
        assert!(w.logic.script.contains("next card"));
        // Its script still runs on a click.
        s.execute("message.send", &json!({"target": b, "message": "mouseUp"})).unwrap();
        assert_ne!(s.current, first);
        assert!(s.execute("widget.shapes", &json!({"id": b})).is_err(), "already shapes");
    }

    #[test]
    fn turned_things_keep_their_look_through_ungroup_reparent_and_scripts() {
        let corners = |s: &Session, id: u64| hs_layout::layout_card(s.stack(), s.current).unwrap().placed(WidgetId(id)).unwrap().corners();
        let same = |a: [hs_geom::Point; 4], b: [hs_geom::Point; 4]| a.iter().zip(b).all(|(p, q)| p.distance(q) < 1e-6);
        let mut s = Session::untitled();
        let a = add(&mut s, "rectangle", 100.0, 100.0);
        let b = add(&mut s, "ellipse", 160.0, 180.0);
        s.execute("widget.set", &json!({"id": b, "rotation": 400})).unwrap();
        assert_eq!(s.stack().find_widget(WidgetId(b)).unwrap().1.rotation, 40.0, "kept between -180 and 180");
        assert!(s.execute("widget.set", &json!({"id": b, "rotation": "lots"})).is_err());
        let g = s.execute("widget.group", &json!({"ids": [a, b]})).unwrap()["id"].as_u64().unwrap();
        s.execute("widget.set", &json!({"id": g, "rotation": 90})).unwrap();
        let (seen_a, seen_b) = (corners(&s, a), corners(&s, b));
        // Out of the group onto the card, then back in: the same corners on the card each time.
        s.execute("widget.reparent", &json!({"id": a, "parent": null})).unwrap();
        assert!(same(corners(&s, a), seen_a));
        assert_eq!(s.stack().find_widget(WidgetId(a)).unwrap().1.rotation, 90.0);
        s.execute("widget.reparent", &json!({"id": a, "parent": g})).unwrap();
        assert!(same(corners(&s, a), seen_a));
        assert_eq!(s.stack().find_widget(WidgetId(a)).unwrap().1.rotation, 0.0);
        // Ungrouped, both stay where and as they were.
        s.execute("widget.ungroup", &json!({"id": g})).unwrap();
        assert!(same(corners(&s, a), seen_a) && same(corners(&s, b), seen_b));
        assert_eq!(s.stack().find_widget(WidgetId(b)).unwrap().1.rotation, 130.0);
        // Scripts read and set it.
        s.execute("widget.set", &json!({"id": a, "name": "Bar"})).unwrap();
        s.execute("logic.set", &json!({"target": b, "script": "on mouseUp\n  set the rotation of widget \"Bar\" to 450\nend mouseUp"})).unwrap();
        s.execute("message.send", &json!({"target": b, "message": "mouseUp"})).unwrap();
        assert_eq!(s.stack().find_widget(WidgetId(a)).unwrap().1.rotation, 90.0);
    }

    #[test]
    fn fills_strokes_and_shadows_are_set_as_json() {
        let mut s = Session::untitled();
        let r = add(&mut s, "rectangle", 10.0, 10.0);
        let style = json!({
            "fill": null,
            "fills": [{"solid": "#ff0000"}, {"linear": {"angle": 0, "stops": [{"at": 0, "color": "#ffffff"}, {"at": 1, "color": "#00000000"}]}}],
            "strokes": [{"color": "#000000", "width": 3}],
            "shadows": [{"color": "#00000040", "y": 6, "blur": 10}]
        });
        s.execute("widget.set", &json!({"id": r, "style": style})).unwrap();
        let w = &s.stack().find_widget(WidgetId(r)).unwrap().1.style;
        assert_eq!(w.fill_layers().len(), 2);
        assert!(matches!(&w.fill_layers()[1], hs_doc::Paint::Linear(g) if g.stops.len() == 2 && g.angle == 0.0));
        assert_eq!((w.strokes[0].width, w.shadows[0].y, w.shadows[0].blur, w.shadows[0].spread), (3.0, 6.0, 10.0, 0.0));
        assert!(s.execute("widget.set", &json!({"id": r, "style": {"fills": [{"plaid": 1}]}})).is_err(), "an unknown paint is refused");
    }

    #[test]
    fn shapes_convert_to_paths_that_draw_the_same_outline() {
        let mut s = Session::untitled();
        let star = s.execute("widget.add", &json!({"kind": "star", "x": 10, "y": 10, "props": {"points": 6}})).unwrap()["id"].as_u64().unwrap();
        let r = add(&mut s, "rectangle", 200.0, 10.0);
        s.execute("widget.set", &json!({"id": r, "style": {"cornerRadius": 8}})).unwrap();
        let b = add(&mut s, "button", 0.0, 300.0);
        let before = hs_layout::layout_card(s.stack(), s.current).unwrap().placed(WidgetId(star)).unwrap().outline.clone().unwrap().path;
        let done = s.execute("widget.path", &json!({"ids": [star, r, b]})).unwrap();
        assert_eq!(done["ids"], json!([star, r]), "the button is not a shape");
        let (_, w) = s.stack().find_widget(WidgetId(star)).unwrap();
        assert_eq!((w.kind, w.frame.x0, w.prop("points").is_truthy()), (WidgetKind::Path, 10.0, false));
        assert!(w.prop("d").as_text().ends_with('Z'), "{}", w.prop("d").as_text());
        // Drawn where it was, the same twelve corners.
        let after = hs_layout::layout_card(s.stack(), s.current).unwrap().placed(WidgetId(star)).unwrap().outline.clone().unwrap().path;
        let corners = |p: &hs_geom::BezPath| p.elements().iter().filter_map(|e| e.end_point()).collect::<Vec<_>>();
        assert_eq!(corners(&before).len(), corners(&after).len());
        assert!(corners(&before).iter().zip(corners(&after)).all(|(a, b)| a.distance(b) < 0.01));
        let (_, rect) = s.stack().find_widget(WidgetId(r)).unwrap();
        assert_eq!((rect.kind, rect.style.corner_radius), (WidgetKind::Path, 0.0), "the corners are curves now");
        assert!(s.execute("widget.path", &json!({"ids": [b]})).is_err());
        assert!(s.undo());
        assert_eq!(s.stack().find_widget(WidgetId(star)).unwrap().1.kind, WidgetKind::Star, "one undo step");
    }
}
