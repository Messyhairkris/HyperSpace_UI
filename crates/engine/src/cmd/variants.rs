//! Variant set commands (`hs_doc::variants`): put components in a set with property values, add a
//! variant beside a main, and switch instances between the variants of their set.

use std::collections::BTreeMap;

use hs_doc::components::{Component, switch};
use hs_doc::variants::{STATE, properties, variant_with};
use hs_doc::{ComponentId, WidgetId};
use serde_json::{Value, json};

use super::CommandSpec;
use super::components::component;
use super::widget::ids_or_selection;
use crate::{EngineError, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "component.variant",
            "Set variant",
            "{component: id or name, set?: name or null (null or \"\" takes it out of its set), values?: {property: value} (its values for the set's properties, replacing those it had; \"\" leaves a property out)} (a component given values and no set joins the set named by its name's first part: Button/Hover joins Button)",
            true,
            set_variant
        ),
        spec!(
            "component.add_variant",
            "Add variant",
            "{component: id or name, values?: {property: value}} (a copy of the component's main, placed below it, becomes a new component in the same set - the component joins a set named after it first, as state Default - with these values, or by default the next unused state of Default, Hover, Pressed, Disabled; returns {component, id})",
            true,
            add_variant
        ),
        spec!(
            "component.switch",
            "Switch variant",
            "{ids?: [widget id] (default the selection), values: {property: value}} (instances become the variant of their set with these values and, as far as it can, their other values; changes made in them stay, matched by part name; returns {switched})",
            true,
            switch_cmd
        ),
    ]
}

/// `values` as property to value; numbers and true/false are taken as their text.
fn values(cmd: &'static str, p: &Value) -> Result<Option<BTreeMap<String, String>>> {
    let bad = || EngineError::BadParams { cmd, msg: "`values` is an object of property to value, like {\"state\": \"Hover\"}".into() };
    match p.get("values") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(m)) => {
            let mut out = BTreeMap::new();
            for (k, v) in m {
                let v = match v {
                    Value::String(s) => s.trim().to_string(),
                    Value::Number(n) => n.to_string(),
                    Value::Bool(b) => b.to_string(),
                    _ => return Err(bad()),
                };
                if !k.trim().is_empty() && !v.is_empty() {
                    out.insert(k.trim().to_string(), v);
                }
            }
            Ok(Some(out))
        }
        Some(_) => Err(bad()),
    }
}

/// The set a component's name suggests: its first part (`Button/Hover` is in `Button`).
fn set_from_name(name: &str) -> String {
    name.split('/').next().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(name).to_string()
}

fn component_mut(s: &mut Session, c: ComponentId) -> Result<&mut Component> {
    s.stack_mut().components.get_mut(&c).ok_or_else(|| EngineError::NotFound(c.to_string()))
}

fn set_variant(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "component.variant";
    let c = component(ID, s, p)?;
    let set = match p.get("set") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(x)) => Some(Some(x.trim().to_string()).filter(|x| !x.is_empty())),
        Some(_) => return Err(EngineError::BadParams { cmd: ID, msg: "`set` is a name, or null".into() }),
    };
    let vals = values(ID, p)?;
    let k = component_mut(s, c)?;
    if let Some(set) = set {
        k.set = set;
    }
    if let Some(vals) = vals {
        k.variant = vals;
    }
    if k.set.is_none() {
        if p.get("set").is_some() {
            k.variant.clear();
        } else if !k.variant.is_empty() {
            k.set = Some(set_from_name(&k.name));
        }
    }
    Ok(Value::Null)
}

fn add_variant(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "component.add_variant";
    let c = component(ID, s, p)?;
    let asked = values(ID, p)?.unwrap_or_default();
    let k = component_mut(s, c)?;
    let set = k.set.get_or_insert_with(|| set_from_name(&k.name)).clone();
    if k.variant.is_empty() {
        k.variant.insert(STATE.into(), "Default".into());
    }
    let (main_id, mut vals) = (k.main, k.variant.clone());
    let st = s.stack_mut();
    if asked.is_empty() {
        let key = vals.keys().find(|x| x.eq_ignore_ascii_case(STATE)).cloned().unwrap_or_else(|| STATE.into());
        let used = properties(st, &set).into_iter().find(|(x, _)| *x == key).map(|(_, v)| v).unwrap_or_default();
        let next = ["Default", "Hover", "Pressed", "Disabled"]
            .into_iter()
            .find(|n| !used.iter().any(|u| u.eq_ignore_ascii_case(n)))
            .map_or_else(|| format!("Variant {}", used.len() + 1), str::to_string);
        vals.insert(key, next);
    } else {
        vals.extend(asked);
    }
    let taken = st.components.values().any(|o| o.set.as_deref() == Some(set.as_str()) && o.variant == vals);
    if taken {
        return Err(EngineError::Refused(format!("{set} already has a variant {}", describe(&vals))));
    }
    let main = st.find_widget(main_id).map(|(_, w)| w.clone()).ok_or_else(|| EngineError::Refused(format!("{c}'s main is gone")))?;
    // Below the lowest variant of the set that sits beside this main.
    let (owner, _) = st.find_widget(main_id).ok_or_else(|| EngineError::NotFound(main_id.to_string()))?;
    let beside = st.locate_widget_mut(main_id).map(|(list, _)| list.iter().map(|w| w.id).collect::<Vec<_>>()).unwrap_or_default();
    let bottom = st
        .components
        .values()
        .filter(|o| o.set.as_deref() == Some(set.as_str()) && beside.contains(&o.main))
        .filter_map(|o| st.find_widget(o.main).filter(|(w, _)| *w == owner).map(|(_, w)| w.frame.y1))
        .fold(main.frame.y1, f64::max);
    let mut copy = main.copy_with_new_ids(&mut || WidgetId(st.alloc_id()));
    copy.frame = copy.frame + hs_geom::Vec2::new(0.0, bottom + 16.0 - main.frame.y0);
    copy.name = format!("{set}/{}", vals.values().cloned().collect::<Vec<_>>().join(", "));
    let id = copy.id;
    let name = copy.name.clone();
    let (list, at) = st.locate_widget_mut(main_id).ok_or_else(|| EngineError::NotFound(main_id.to_string()))?;
    list.insert(at + 1, copy);
    let new = ComponentId(st.alloc_id());
    st.components.insert(new, Component { set: Some(set), variant: vals, ..Component::new(name, id) });
    s.selection = vec![id];
    Ok(json!({"component": new.0, "id": id.0}))
}

/// Values as people write them: `state=Hover, size=Large`.
fn describe(vals: &BTreeMap<String, String>) -> String {
    vals.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(", ")
}

fn switch_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "component.switch";
    let ids = ids_or_selection(ID, s, p)?;
    let Some(vals) = values(ID, p)?.filter(|v| !v.is_empty()) else {
        return Err(EngineError::BadParams { cmd: ID, msg: "give `values`, like {\"state\": \"Hover\"}".into() });
    };
    let mut n = 0;
    for id in ids {
        let Some(from) = s.stack().find_widget(id).and_then(|(_, w)| w.instance_of) else { continue };
        let Some(to) = variant_with(s.stack(), from, &vals) else {
            let set = s.stack().components.get(&from).and_then(|k| k.set.clone());
            return Err(EngineError::Refused(match set {
                Some(set) => format!("{set} has no variant {}", describe(&vals)),
                None => "that component is in no variant set".into(),
            }));
        };
        if to != from && switch(s.stack_mut(), id, to) {
            n += 1;
        }
    }
    Ok(json!({"switched": n}))
}

#[cfg(test)]
mod tests {
    use hs_doc::Value as V;
    use serde_json::json;

    use crate::Session;

    fn id(v: serde_json::Value, key: &str) -> u64 {
        v[key].as_u64().unwrap()
    }

    #[test]
    fn variants_are_added_switched_and_kept_through_undo() {
        let mut s = Session::untitled();
        let b = id(s.execute("widget.add", &json!({"kind": "button", "x": 20, "y": 20, "width": 120, "height": 40})).unwrap(), "id");
        let c = id(s.execute("component.create", &json!({"id": b, "name": "Button"})).unwrap(), "component");
        // Three more variants: Hover, Pressed, Disabled, each a main below the last.
        let mut mains = vec![b];
        for _ in 0..3 {
            let r = s.execute("component.add_variant", &json!({"component": c})).unwrap();
            mains.push(id(r, "id"));
        }
        let list = s.execute("component.list", &json!({})).unwrap();
        let states: Vec<String> =
            list["components"].as_array().unwrap().iter().map(|k| k["variant"]["state"].as_str().unwrap_or("").to_string()).collect();
        assert_eq!(states, ["Default", "Hover", "Pressed", "Disabled"]);
        assert_eq!(list["components"][2]["name"], json!("Button/Pressed"));
        let y = |s: &Session, w: u64| s.stack().find_widget(hs_doc::WidgetId(w)).unwrap().1.frame.y0;
        assert!(y(&s, mains[1]) > y(&s, mains[0]) && y(&s, mains[3]) > y(&s, mains[2]));
        assert!(s.execute("component.add_variant", &json!({"component": c, "values": {"state": "Hover"}})).is_err(), "taken");

        // The Pressed main says so; an instance of Default with its own label switches to it.
        s.execute("widget.set", &json!({"id": mains[2], "props": {"label": "Pressed"}, "style": {"fontSize": 18}})).unwrap();
        let i = id(s.execute("component.instance", &json!({"component": c, "x": 400, "y": 20})).unwrap(), "id");
        s.execute("widget.set", &json!({"id": i, "props": {"label": "Send"}})).unwrap();
        let r = s.execute("component.switch", &json!({"ids": [i], "values": {"state": "pressed"}})).unwrap();
        assert_eq!(r["switched"], json!(1));
        let w = s.stack().find_widget(hs_doc::WidgetId(i)).unwrap().1.clone();
        assert_eq!(w.prop("label"), &V::Text("Send".into()), "its own words stay");
        assert_eq!(w.style.font_size, 18.0, "the rest is Pressed's");
        assert_eq!(w.frame.x0, 400.0);
        assert!(s.execute("component.switch", &json!({"ids": [i], "values": {"state": "Gone"}})).is_err());
        assert!(s.undo());
        assert_eq!(s.stack().find_widget(hs_doc::WidgetId(i)).unwrap().1.instance_of, Some(hs_doc::ComponentId(c)));

        // Out of the set, and back in by name.
        s.execute("component.variant", &json!({"component": c, "set": null})).unwrap();
        assert!(s.stack().components[&hs_doc::ComponentId(c)].variant.is_empty());
        s.execute("component.variant", &json!({"component": c, "values": {"state": "Default"}})).unwrap();
        assert_eq!(s.stack().components[&hs_doc::ComponentId(c)].set.as_deref(), Some("Button"));
    }

    #[test]
    fn a_script_disables_an_instance_and_it_stays_disabled() {
        let mut s = Session::untitled();
        let b = id(s.execute("widget.add", &json!({"kind": "button", "x": 20, "y": 20, "width": 120, "height": 40})).unwrap(), "id");
        s.execute("widget.role", &json!({"ids": [b], "role": "button"})).unwrap();
        let c = id(s.execute("component.create", &json!({"id": b, "name": "Action"})).unwrap(), "component");
        s.execute("component.add_variant", &json!({"component": c, "values": {"state": "Disabled"}})).unwrap();
        let i = id(s.execute("component.instance", &json!({"component": c, "x": 400, "y": 20})).unwrap(), "id");
        s.execute("widget.set", &json!({"id": i, "name": "Delete"})).unwrap();
        let state = |s: &Session| {
            let w = s.stack().find_widget(hs_doc::WidgetId(i)).unwrap().1;
            (hs_doc::variants::enabled(w), hs_doc::variants::state_variant(s.stack(), w.id, hs_doc::variants::Interaction::Disabled).is_some())
        };
        assert_eq!(state(&s), (true, true));
        s.execute("script.run", &json!({"code": "set the enabled of button \"Delete\" to false"})).unwrap();
        assert!(!state(&s).0, "disabled, and kept as the instance's own");
        s.execute("widget.nudge", &json!({"ids": [i], "dx": 5, "dy": 0})).unwrap();
        assert!(!state(&s).0, "still, after another change");
        s.execute("script.run", &json!({"code": "set the enabled of button \"Delete\" to true"})).unwrap();
        assert!(state(&s).0);
    }
}
