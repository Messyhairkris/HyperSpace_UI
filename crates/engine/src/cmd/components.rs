//! Component commands (the style guide's step 10): make any object or group a component, place
//! instances of it, reset an instance's overrides, detach an instance, rename and delete. Keeping
//! instances up to date is `hs_doc::components::sync`, which the session runs after every command.

use hs_doc::components::{Component, Property, PropertyKind, component_of_main, detach, instantiate, override_count, set_property_value};
use hs_doc::{ComponentId, Owner, WidgetId};
use serde_json::{Value, json};

use super::CommandSpec;
use super::params::{opt_bool, opt_f64, opt_str, opt_u64, req_str};
use super::widget::ids_or_selection;
use crate::{EngineError, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "component.list",
            "List components",
            "{} (returns {components: [{id, name, main, instances, set, variant: {property: value}, properties: [{name, kind, part}]}]})",
            false,
            list
        ),
        spec!(
            "component.create",
            "Create component",
            "{id?, name?} (the object or group - default the one selected - becomes a component's main: editing it edits every instance; refused for an instance or a part of one; returns {component})",
            true,
            create
        ),
        spec!(
            "component.instance",
            "Insert instance",
            "{component: id or name, x?, y?, layer?: \"card\"|\"background\", parent?: container widget id} (a copy that follows the component; it keeps its own name, place, turn and size, and whatever is changed in it is kept as an override; placed at x, y or beside the last; selects it; returns {id})",
            true,
            instance
        ),
        spec!(
            "component.reset",
            "Reset overrides",
            "{ids?: [widget id] (default the selection)} (instances lose their overrides and look like their component again; returns {reset: count})",
            true,
            reset
        ),
        spec!(
            "component.detach",
            "Detach instance",
            "{ids?: [widget id] (default the selection)} (instances become ordinary objects that keep their look and no longer follow their component; returns {detached: count})",
            true,
            detach_cmd
        ),
        spec!(
            "component.swap",
            "Swap instance",
            "{ids?: [widget id] (default the selection), component: id or name} (instances become instances of another component - Button/Primary to Button/Pressed, say - keeping their name, place, turn and size; their overrides go; returns {swapped})",
            true,
            swap
        ),
        spec!(
            "component.property",
            "Component property",
            "{component: id or name, name, part?: widget id (default the main; the main or one of its parts), kind?: \"text\"|\"image\"|\"visible\" (default by the part: text for a text, field, button or checkbox, image for an image, else visible), rename?: new name, remove?: bool} (a named handle each instance sets: a part's words, its picture, or whether it shows; scripts and rules use it as a property of the instance; returns {properties})",
            true,
            property
        ),
        spec!(
            "instance.set",
            "Set instance properties",
            "{ids?: [widget id] (default the selection), values: {property name: value}} (sets component properties on instances, kept as their own changes; returns {set: count})",
            true,
            instance_set
        ),
        spec!("component.rename", "Rename component", "{component: id or name, name}", true, rename),
        spec!(
            "component.delete",
            "Delete component",
            "{component: id or name} (its instances are detached and its main stays as an ordinary object)",
            true,
            delete
        ),
    ]
}

/// A component by id or by name.
pub(super) fn component(cmd: &'static str, s: &Session, p: &Value) -> Result<ComponentId> {
    let st = s.stack();
    let found = match p.get("component") {
        Some(Value::Number(n)) => n.as_u64().map(ComponentId).filter(|c| st.components.contains_key(c)),
        Some(Value::String(name)) => st.components.iter().find(|(_, c)| &c.name == name).map(|(id, _)| *id),
        _ => return Err(EngineError::BadParams { cmd, msg: "give `component`: its id or name".into() }),
    };
    found.ok_or_else(|| EngineError::NotFound(format!("component {}", p["component"])))
}

/// Every instance of `c` in the stack.
fn instances(s: &Session, c: ComponentId) -> Vec<WidgetId> {
    let st = s.stack();
    let mut out = Vec::new();
    let lists = st.backgrounds.iter().map(|b| &b.widgets).chain(st.cards.iter().map(|c| &c.widgets));
    for list in lists {
        for w in list {
            w.walk(&mut |w| {
                if w.instance_of == Some(c) {
                    out.push(w.id);
                }
            });
        }
    }
    out
}

fn list(s: &mut Session, _: &Value) -> Result<Value> {
    let items: Vec<Value> = s
        .stack()
        .components
        .iter()
        .map(
            |(id, c)| json!({"id": id.0, "name": c.name, "main": c.main.0, "instances": instances(s, *id).len(), "set": c.set, "variant": c.variant, "properties": c.properties}),
        )
        .collect();
    Ok(json!({"components": items}))
}

/// Whether `id` is an instance or sits inside one.
fn in_instance(s: &Session, id: WidgetId) -> bool {
    let st = s.stack();
    let Some((owner, _)) = st.find_widget(id) else { return false };
    let Some(path) = st.widget_path(owner, id) else { return false };
    path.iter().any(|w| st.find_widget(*w).is_some_and(|(_, w)| w.instance_of.is_some()))
}

fn create(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "component.create";
    let id = match opt_u64(ID, p, "id")? {
        Some(id) => WidgetId(id),
        None => match s.selection.as_slice() {
            [one] => *one,
            _ => return Err(EngineError::BadParams { cmd: ID, msg: "give `id` or select one object or group (group several first)".into() }),
        },
    };
    let (_, w) = s.stack().find_widget(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    let default_name = w.name.clone();
    if let Some(c) = component_of_main(s.stack(), id) {
        return Err(EngineError::Refused(format!("`{default_name}` is already component {c}'s main")));
    }
    if in_instance(s, id) {
        return Err(EngineError::Refused(format!("`{default_name}` is an instance or part of one: detach it first")));
    }
    let name = opt_str(ID, p, "name")?.map_or(default_name, str::to_string);
    let st = s.stack_mut();
    let c = ComponentId(st.alloc_id());
    st.components.insert(c, Component::new(name, id));
    Ok(json!({"component": c.0}))
}

fn instance(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "component.instance";
    let c = component(ID, s, p)?;
    let main_id = s.stack().components.get(&c).map(|k| k.main).ok_or_else(|| EngineError::NotFound(c.to_string()))?;
    let (main_owner, main) = s.stack().find_widget(main_id).ok_or_else(|| EngineError::Refused(format!("{c}'s main is gone")))?;
    let (main_frame, main_name) = (main.frame, main.name.clone());
    let parent = opt_u64(ID, p, "parent")?.map(WidgetId);
    if let Some(pid) = parent
        && (pid == main_id || s.stack().find_widget(main_id).is_some_and(|(_, m)| m.find(pid).is_some()))
    {
        return Err(EngineError::Refused("an instance cannot go inside its own component".into()));
    }
    let card = s.stack().card(s.current).ok_or_else(|| EngineError::NotFound(s.current.to_string()))?;
    let owner = match opt_str(ID, p, "layer")? {
        None | Some("card") => Owner::Card(card.id),
        Some("background") => Owner::Background(card.background),
        Some(other) => return Err(EngineError::BadParams { cmd: ID, msg: format!("`layer` must be card or background, not `{other}`") }),
    };
    // Beside the main when it is on this card, else where asked or at the main's own place.
    let beside = main_owner == owner && parent.is_none();
    let x = opt_f64(ID, p, "x")?.unwrap_or(if beside { main_frame.x1 + 24.0 } else { main_frame.x0 });
    let y = opt_f64(ID, p, "y")?.unwrap_or(main_frame.y0);
    let count = instances(s, c).len();
    let st = s.stack_mut();
    let mut w = instantiate(st, c).ok_or_else(|| EngineError::NotFound(c.to_string()))?;
    w.frame = w.frame + hs_geom::Vec2::new(x - w.frame.x0, y - w.frame.y0);
    w.name = format!("{main_name} {}", count + 1);
    let id = w.id;
    match parent {
        Some(pid) => {
            let container = st.find_widget_mut(pid).ok_or_else(|| EngineError::NotFound(pid.to_string()))?;
            if !container.kind.is_container() {
                return Err(EngineError::Refused(format!("{pid} is a {:?}, not a frame or group", container.kind)));
            }
            container.children.push(w);
        }
        None => st.widgets_mut(owner).ok_or_else(|| EngineError::NotFound("layer".into()))?.push(w),
    }
    s.selection = vec![id];
    Ok(json!({"id": id.0}))
}

fn reset(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "component.reset";
    let ids = ids_or_selection(ID, s, p)?;
    let mut n = 0;
    for id in ids {
        let Some(w) = s.stack().find_widget(id).map(|(_, w)| w.clone()) else { continue };
        let Some(c) = w.instance_of else { continue };
        // Rebuilt now from the main alone, so the sync after this command finds nothing changed.
        let st = s.stack_mut();
        let Some(fresh) = instantiate(st, c) else { continue };
        let Some(target) = st.find_widget_mut(id) else { continue };
        n += usize::from(override_count(target) > 0);
        let keep = (target.id, target.name.clone(), target.frame.origin(), target.rotation, target.locked, target.master);
        // The rebuilt parts take the ids the instance's parts had, matched by what they mirror.
        let mut old_ids = std::collections::BTreeMap::new();
        for part in &w.children {
            part.walk(&mut |x| {
                if let Some(m) = x.master {
                    old_ids.insert(m, x.id);
                }
            });
        }
        *target = fresh;
        fn reid(w: &mut hs_doc::Widget, old: &std::collections::BTreeMap<WidgetId, WidgetId>) {
            for c in &mut w.children {
                if let Some(id) = c.master.and_then(|m| old.get(&m)) {
                    c.id = *id;
                }
                reid(c, old);
            }
        }
        reid(target, &old_ids);
        (target.id, target.name, target.rotation, target.locked, target.master) = (keep.0, keep.1, keep.3, keep.4, keep.5);
        target.frame = target.frame + (keep.2 - target.frame.origin());
    }
    Ok(json!({"reset": n}))
}

fn swap(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "component.swap";
    let ids = ids_or_selection(ID, s, p)?;
    let to = component(ID, s, p)?;
    let main = s.stack().components.get(&to).map(|k| k.main).ok_or_else(|| EngineError::NotFound(to.to_string()))?;
    let mut n = 0;
    for id in ids {
        let Some((_, w)) = s.stack().find_widget(id) else { continue };
        if w.instance_of.is_none() || w.instance_of == Some(to) {
            continue;
        }
        // An instance cannot go inside the component it would become.
        if s.stack().find_widget(main).is_some_and(|(_, m)| m.find(id).is_some()) {
            return Err(EngineError::Refused("an instance cannot become the component it sits in".into()));
        }
        let st = s.stack_mut();
        let Some(fresh) = instantiate(st, to) else { continue };
        let Some(target) = st.find_widget_mut(id) else { continue };
        let keep = (target.id, target.name.clone(), target.frame.origin(), target.rotation, target.locked, target.master, target.pins);
        *target = fresh;
        (target.id, target.name, target.rotation, target.locked, target.master, target.pins) = (keep.0, keep.1, keep.3, keep.4, keep.5, keep.6);
        target.frame = target.frame + (keep.2 - target.frame.origin());
        n += 1;
    }
    Ok(json!({"swapped": n}))
}

fn detach_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "component.detach";
    let ids = ids_or_selection(ID, s, p)?;
    let mut n = 0;
    for id in ids {
        let Some(c) = s.stack().find_widget(id).and_then(|(_, w)| w.instance_of) else { continue };
        let main = s.stack().components.get(&c).and_then(|k| s.stack().find_widget(k.main)).map(|(_, m)| m.clone());
        if let Some(w) = s.stack_mut().find_widget_mut(id) {
            detach(w, main.as_ref());
            n += 1;
        }
    }
    if n == 0 {
        return Err(EngineError::BadParams { cmd: ID, msg: "nothing to detach: select instances of a component".into() });
    }
    Ok(json!({"detached": n}))
}

fn property(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "component.property";
    let c = component(ID, s, p)?;
    let name = req_str(ID, p, "name")?.trim().to_string();
    if name.is_empty() {
        return Err(EngineError::BadParams { cmd: ID, msg: "give the property a `name`".into() });
    }
    let k = s.stack().components.get(&c).cloned().ok_or_else(|| EngineError::NotFound(c.to_string()))?;
    let at = k.properties.iter().position(|x| x.name.eq_ignore_ascii_case(&name));
    let mut list = k.properties.clone();
    if opt_bool(ID, p, "remove")?.unwrap_or(false) {
        let i = at.ok_or_else(|| EngineError::NotFound(format!("property `{name}` of {}", k.name)))?;
        list.remove(i);
    } else {
        let main = s.stack().find_widget(k.main).map(|(_, w)| w.clone()).ok_or_else(|| EngineError::Refused(format!("{c}'s main is gone")))?;
        let old = at.and_then(|i| list.get(i).cloned());
        let part = opt_u64(ID, p, "part")?.map(WidgetId).or(old.as_ref().map(|o| o.part)).unwrap_or(main.id);
        let target = main.find(part).ok_or_else(|| EngineError::Refused(format!("{part} is not part of {}'s main", k.name)))?;
        let kind = match opt_str(ID, p, "kind")? {
            Some("text") => PropertyKind::Text,
            Some("image") => PropertyKind::Image,
            Some("visible") => PropertyKind::Visible,
            Some(other) => return Err(EngineError::BadParams { cmd: ID, msg: format!("`kind` is text, image or visible, not `{other}`") }),
            None => old.as_ref().filter(|o| o.part == part).map_or_else(|| PropertyKind::for_part(target.kind), |o| o.kind),
        };
        let new_name = opt_str(ID, p, "rename")?.map_or(name.clone(), |n| n.trim().to_string());
        if super::browse::BUILT_IN.contains(&new_name.to_ascii_lowercase().as_str()) {
            return Err(EngineError::Refused(format!("`{new_name}` is a property every object has: pick another name")));
        }
        if new_name.is_empty() || list.iter().enumerate().any(|(i, x)| Some(i) != at && x.name.eq_ignore_ascii_case(&new_name)) {
            return Err(EngineError::Refused(format!("{} already has a property `{new_name}`", k.name)));
        }
        let prop = Property { name: new_name, kind, part };
        match at.and_then(|i| list.get_mut(i)) {
            Some(slot) => *slot = prop,
            None => list.push(prop),
        }
    }
    if let Some(k) = s.stack_mut().components.get_mut(&c) {
        k.properties = list.clone();
    }
    Ok(json!({"properties": list}))
}

fn instance_set(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "instance.set";
    let ids = ids_or_selection(ID, s, p)?;
    let Some(values) = p.get("values").and_then(Value::as_object).filter(|v| !v.is_empty()) else {
        return Err(EngineError::BadParams { cmd: ID, msg: "give `values`: {property name: value}".into() });
    };
    let mut n = 0;
    for id in ids {
        for (name, v) in values {
            let value: hs_doc::Value = serde_json::from_value(v.clone()).unwrap_or_default();
            if !set_property_value(s.stack_mut(), id, name, value).map_err(EngineError::Refused)? {
                return Err(EngineError::NotFound(format!("property `{name}` on {id}")));
            }
        }
        n += 1;
    }
    Ok(json!({"set": n}))
}

fn rename(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "component.rename";
    let c = component(ID, s, p)?;
    let name = req_str(ID, p, "name")?.to_string();
    if let Some(k) = s.stack_mut().components.get_mut(&c) {
        k.name = name;
    }
    Ok(Value::Null)
}

fn delete(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "component.delete";
    let c = component(ID, s, p)?;
    let main = s.stack().components.get(&c).and_then(|k| s.stack().find_widget(k.main)).map(|(_, m)| m.clone());
    for id in instances(s, c) {
        if let Some(w) = s.stack_mut().find_widget_mut(id) {
            detach(w, main.as_ref());
        }
    }
    s.stack_mut().components.remove(&c);
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use hs_doc::{Value, WidgetId};
    use serde_json::json;

    use crate::Session;

    fn add(s: &mut Session, kind: &str, x: f64) -> u64 {
        s.execute("widget.add", &json!({"kind": kind, "x": x, "y": 10, "width": 100, "height": 40})).unwrap()["id"].as_u64().unwrap()
    }

    /// A rectangle and a text grouped and made a component; returns (session, group, text, component).
    fn button() -> (Session, u64, u64, u64) {
        let mut s = Session::untitled();
        let r = add(&mut s, "rectangle", 10.0);
        let t = add(&mut s, "text", 10.0);
        s.execute("widget.set", &json!({"id": t, "props": {"text": "OK"}})).unwrap();
        let g = s.execute("widget.group", &json!({"ids": [r, t]})).unwrap()["id"].as_u64().unwrap();
        let c = s.execute("component.create", &json!({"id": g, "name": "Button"})).unwrap()["component"].as_u64().unwrap();
        (s, g, t, c)
    }

    fn part(s: &Session, inst: u64, i: usize) -> hs_doc::Widget {
        s.stack().find_widget(WidgetId(inst)).unwrap().1.children[i].clone()
    }

    #[test]
    fn instances_follow_the_main_and_keep_their_overrides_through_undo() {
        let (mut s, _, text, _) = button();
        let a = s.execute("component.instance", &json!({"component": "Button"})).unwrap()["id"].as_u64().unwrap();
        let b = s.execute("component.instance", &json!({"component": "Button", "x": 300, "y": 200})).unwrap()["id"].as_u64().unwrap();
        assert_eq!(s.stack().find_widget(WidgetId(b)).unwrap().1.frame.x0, 300.0);
        // Instance b gets its own label.
        let label_b = part(&s, b, 1).id.0;
        s.execute("widget.set", &json!({"id": label_b, "props": {"text": "Cancel"}})).unwrap();
        // The main's label and fill change: a takes both, b keeps its label.
        s.execute("widget.set", &json!({"id": text, "props": {"text": "Go"}})).unwrap();
        let rect = s.stack().cards[0].widgets[0].children[0].id.0;
        s.execute("widget.set", &json!({"id": rect, "style": {"fill": "#112233"}})).unwrap();
        assert_eq!(part(&s, a, 1).props["text"], Value::from("Go"));
        assert_eq!(part(&s, b, 1).props["text"], Value::from("Cancel"));
        assert_eq!(part(&s, b, 0).style.fill, "#112233".parse().ok());
        // An instance's own fill stays when the main's corners change, and the corners arrive.
        let back_a = part(&s, a, 0).id.0;
        s.execute("widget.set", &json!({"id": back_a, "style": {"fill": "#ff0000"}})).unwrap();
        s.execute("widget.set", &json!({"id": rect, "style": {"cornerRadius": 9}})).unwrap();
        assert_eq!(part(&s, a, 0).style.fill, "#ff0000".parse().ok());
        assert_eq!(part(&s, a, 0).style.corner_radius, 9.0);
        assert_eq!(part(&s, b, 0).style.corner_radius, 9.0);
        s.undo();
        s.undo();
        // Undo the fill: both instances go back with the main, and b still has its label.
        assert!(s.undo());
        assert_ne!(part(&s, b, 0).style.fill, "#112233".parse().ok());
        assert_eq!(part(&s, b, 1).props["text"], Value::from("Cancel"));
        s.execute("widget.nudge", &json!({"ids": [a], "dx": 5})).unwrap();
        assert_eq!(part(&s, b, 1).props["text"], Value::from("Cancel"), "an unrelated command changes nothing");
        // Reset brings b back to the component; the main's label shows.
        assert_eq!(s.execute("component.reset", &json!({"ids": [b]})).unwrap()["reset"], json!(1));
        assert_eq!(part(&s, b, 1).props["text"], Value::from("Go"));
        assert_eq!(part(&s, b, 1).id.0, label_b, "parts keep their ids");
        assert_eq!(s.stack().problems(), vec![]);
    }

    #[test]
    fn properties_set_from_commands_scripts_and_rules() {
        let (mut s, g, t, c) = button();
        let back = s.stack().find_widget(WidgetId(g)).unwrap().1.children[0].id.0;
        let r = s.execute("component.property", &json!({"component": c, "name": "Caption", "part": t})).unwrap();
        assert_eq!(r["properties"], json!([{"name": "Caption", "kind": "text", "part": t}]));
        s.execute("component.property", &json!({"component": c, "name": "Show back", "part": back})).unwrap();
        assert!(s.execute("component.property", &json!({"component": c, "name": "caption", "part": back, "rename": "Show back"})).is_err(), "taken");
        assert!(s.execute("component.property", &json!({"component": c, "name": "Name", "part": t})).is_err(), "every object has a name");
        let i = s.execute("component.instance", &json!({"component": c, "x": 300, "y": 10})).unwrap()["id"].as_u64().unwrap();
        s.execute("widget.set", &json!({"id": i, "name": "Send button"})).unwrap();
        assert_eq!(s.execute("instance.set", &json!({"ids": [i], "values": {"Caption": "Send", "Show back": false}})).unwrap()["set"], json!(1));
        let w = s.stack().find_widget(WidgetId(i)).unwrap().1.clone();
        assert_eq!((w.children[1].props["text"].clone(), w.children[0].visible), (Value::from("Send"), false));
        assert!(s.execute("instance.set", &json!({"ids": [i], "values": {"Colour": "red"}})).is_err());

        // Scripts read and set them by name, as the instance's own properties.
        let out = add(&mut s, "text", 600.0);
        s.execute("widget.set", &json!({"id": out, "name": "Out"})).unwrap();
        s.execute(
            "script.run",
            &json!({"code": "set the caption of group \"Send button\" to \"Go\"\nput the Caption of group \"Send button\" into text \"Out\""}),
        )
        .unwrap();
        assert_eq!(s.stack().find_widget(WidgetId(out)).unwrap().1.props["text"], Value::from("Go"));
        // The main's words change; the instance keeps its own.
        s.execute("widget.set", &json!({"id": t, "props": {"text": "Okay"}})).unwrap();
        assert_eq!(hs_doc::components::property_value(s.stack(), WidgetId(i), "Caption"), Some(Value::from("Go")));

        // Renamed and removed; a part of an instance that is not a slot takes no content.
        s.execute("component.property", &json!({"component": c, "name": "Caption", "rename": "Words"})).unwrap();
        s.execute("component.property", &json!({"component": c, "name": "show back", "remove": true})).unwrap();
        let list = s.execute("component.list", &json!({})).unwrap();
        assert_eq!(list["components"][0]["properties"], json!([{"name": "Words", "kind": "text", "part": t}]));
        assert!(s.execute("widget.set", &json!({"id": back, "slot": true})).is_err(), "a rectangle is no slot");
    }

    #[test]
    fn only_a_slot_of_an_instance_takes_content() {
        let mut s = Session::untitled();
        let body = add(&mut s, "frame", 10.0);
        let hint = s.execute("widget.add", &json!({"kind": "text", "parent": body, "name": "Hint"})).unwrap()["id"].as_u64().unwrap();
        let panel = s.execute("widget.group", &json!({"ids": [body]})).unwrap()["id"].as_u64().unwrap();
        s.execute("component.create", &json!({"id": panel, "name": "Panel"})).unwrap();
        let i = s.execute("component.instance", &json!({"component": "Panel", "x": 300, "y": 300})).unwrap()["id"].as_u64().unwrap();
        let part = s.stack().find_widget(WidgetId(i)).unwrap().1.children[0].id.0;
        let err = s.execute("widget.add", &json!({"kind": "text", "parent": part})).unwrap_err();
        assert!(err.to_string().contains("only a slot"), "{err}");
        // The main's frame becomes a slot: the instance's takes a picture of its own, in place of the hint.
        s.execute("widget.set", &json!({"id": body, "slot": true})).unwrap();
        s.execute("widget.add", &json!({"kind": "image", "parent": part, "name": "Photo"})).unwrap();
        let names: Vec<String> = s.stack().find_widget(WidgetId(part)).unwrap().1.children.iter().map(|w| w.name.clone()).collect();
        assert_eq!(names, ["Photo"]);
        assert!(s.stack().find_widget(WidgetId(hint)).is_some(), "the main keeps its hint");
        let err = s.execute("widget.set", &json!({"id": body, "slot": false})).unwrap_err();
        assert!(err.to_string().contains("take it out first"), "{err}");
        assert!(s.undo());
        let names: Vec<String> = s.stack().find_widget(WidgetId(part)).unwrap().1.children.iter().map(|w| w.name.clone()).collect();
        assert_eq!(names, ["Hint"]);
    }

    #[test]
    fn an_instance_swaps_to_another_component() {
        let (mut s, _, _, _) = button();
        let r = add(&mut s, "rectangle", 400.0);
        s.execute("widget.set", &json!({"id": r, "name": "Pressed", "style": {"fill": "#ff0000"}})).unwrap();
        s.execute("component.create", &json!({"id": r, "name": "Button/Pressed"})).unwrap();
        let a = s.execute("component.instance", &json!({"component": "Button", "x": 50, "y": 300})).unwrap()["id"].as_u64().unwrap();
        s.execute("widget.set", &json!({"id": a, "name": "Mine"})).unwrap();
        assert_eq!(s.execute("component.swap", &json!({"ids": [a], "component": "Button/Pressed"})).unwrap()["swapped"], json!(1));
        let w = s.stack().find_widget(WidgetId(a)).unwrap().1;
        assert_eq!((w.name.as_str(), w.frame.x0, w.frame.y0, w.style.fill), ("Mine", 50.0, 300.0, "#ff0000".parse().ok()));
        assert!(s.undo());
        assert_eq!(s.stack().find_widget(WidgetId(a)).unwrap().1.children.len(), 2, "back to the two-part button");
        assert_eq!(s.stack().problems(), vec![]);
    }

    #[test]
    fn detach_delete_and_refusals() {
        let (mut s, g, _, c) = button();
        let a = s.execute("component.instance", &json!({"component": c})).unwrap()["id"].as_u64().unwrap();
        assert!(s.execute("component.create", &json!({"id": g})).is_err(), "already a main");
        assert!(s.execute("component.create", &json!({"id": a})).is_err(), "an instance");
        assert!(s.execute("component.instance", &json!({"component": c, "parent": g})).is_err(), "inside itself");
        let list = s.execute("component.list", &json!({})).unwrap();
        assert_eq!(list["components"][0]["instances"], json!(1));
        s.execute("component.detach", &json!({"ids": [a]})).unwrap();
        let w = s.stack().find_widget(WidgetId(a)).unwrap().1;
        assert!(w.instance_of.is_none() && w.children.iter().all(|c| c.master.is_none()));
        let b = s.execute("component.instance", &json!({"component": c})).unwrap()["id"].as_u64().unwrap();
        s.execute("component.delete", &json!({"component": "Button"})).unwrap();
        assert!(s.stack().components.is_empty());
        assert!(s.stack().find_widget(WidgetId(b)).unwrap().1.instance_of.is_none());
        // Saved and read back, an instance and its overrides survive.
        let (mut s, _, _, _) = button();
        let a = s.execute("component.instance", &json!({"component": "Button"})).unwrap()["id"].as_u64().unwrap();
        let label = part(&s, a, 1).id.0;
        s.execute("widget.set", &json!({"id": label, "props": {"text": "Mine"}})).unwrap();
        let json = serde_json::to_string(s.stack()).unwrap();
        let back: hs_doc::Stack = serde_json::from_str(&json).unwrap();
        assert_eq!(&back, s.stack());
    }
}
