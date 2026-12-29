//! What a page opens with when the browser kept something from last time.
//!
//! The same page: the kept copy, exactly as it was left. A new version of the page: the new stack,
//! with what the person typed and chose carried over wherever the same control is still there (the
//! same id, name and kind). The desktop player keeps an app's database across versions; a page has
//! no database, so its controls are where its data lives.

use std::collections::BTreeMap;

use hs_doc::{Role, Stack, Value, Widget, WidgetId, WidgetKind};
use hs_format::{FormatError, StackFile};

/// What became of the kept copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resumed {
    /// There was none: the page's own stack.
    Fresh,
    /// The kept copy, from this version of the page.
    Kept,
    /// The page's stack is new: the person's input carried over. The old copy should be put aside.
    Carried,
    /// The kept copy could not be read: the page's own stack. The copy should be put aside.
    Unreadable,
}

/// The stack to run: `page` is the page's own stack; `kept` the copy the browser kept and the
/// build it was made with.
pub fn resume(page: &[u8], kept: Option<(&[u8], &str)>) -> Result<(StackFile, Resumed), FormatError> {
    let mut fresh = hs_format::read(page)?;
    let Some((bytes, build)) = kept else { return Ok((fresh, Resumed::Fresh)) };
    let Ok(old) = hs_format::read(bytes) else { return Ok((fresh, Resumed::Unreadable)) };
    if build == hs_format::bundle::build_id(page) {
        return Ok((old, Resumed::Kept));
    }
    carry(&old.stack, &mut fresh.stack);
    Ok((fresh, Resumed::Carried))
}

/// The property that holds what a person puts into a control; `None` for anything else.
fn input(w: &Widget) -> Option<&'static str> {
    match (w.role, w.kind) {
        (Some(Role::TextInput), _) | (None, WidgetKind::Field) => Some("text"),
        (Some(Role::Checkbox | Role::Toggle), _) | (None, WidgetKind::Checkbox) => Some("checked"),
        (Some(Role::Slider), _) | (None, WidgetKind::Slider) => Some("value"),
        (Some(Role::List), _) | (None, WidgetKind::Dropdown) => Some("selected"),
        _ => None,
    }
}

type Controls = BTreeMap<WidgetId, (String, &'static str, Value)>;

fn controls(stack: &Stack) -> Controls {
    let mut out = BTreeMap::new();
    let lists = stack.backgrounds.iter().map(|b| &b.widgets).chain(stack.cards.iter().map(|c| &c.widgets));
    for w in lists.flatten() {
        w.walk(&mut |w| {
            if let Some(prop) = input(w) {
                out.insert(w.id, (w.name.clone(), prop, w.prop(prop).clone()));
            }
        });
    }
    out
}

/// Puts the values `old`'s controls hold into the same controls of `new`, background controls card
/// by card.
fn carry(old: &Stack, new: &mut Stack) {
    let was = controls(old);
    let same: Controls = controls(new)
        .into_iter()
        .filter_map(|(id, (name, prop, _))| {
            let (old_name, old_prop, value) = was.get(&id)?;
            (*old_name == name && *old_prop == prop).then(|| (id, (name, prop, value.clone())))
        })
        .collect();
    let lists = new.backgrounds.iter_mut().map(|b| &mut b.widgets).chain(new.cards.iter_mut().map(|c| &mut c.widgets));
    for w in lists.flatten() {
        w.walk_mut(&mut |w| {
            if let Some((_, prop, value)) = same.get(&w.id)
                && *value != Value::Null
            {
                w.props.insert((*prop).to_string(), value.clone());
            }
        });
    }
    for card in &mut new.cards {
        let Some(before) = old.card(card.id) else { continue };
        for (id, props) in &before.overrides {
            if let Some((_, prop, _)) = same.get(id)
                && let Some(value) = props.get(*prop)
            {
                card.overrides.entry(*id).or_default().insert((*prop).to_string(), value.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use hs_doc::{Value, WidgetId};
    use hs_engine::Session;
    use serde_json::json;

    use super::{Resumed, resume};

    fn add(s: &mut Session, params: serde_json::Value) -> u64 {
        s.execute("widget.add", &params).unwrap()["id"].as_u64().unwrap()
    }

    fn set(s: &mut Session, params: serde_json::Value) {
        s.execute("widget.set", &params).unwrap();
    }

    fn bytes(s: &Session) -> Vec<u8> {
        hs_format::write(&s.file).unwrap()
    }

    #[test]
    fn the_same_page_opens_as_it_was_left() {
        let mut s = Session::untitled();
        let note = add(&mut s, json!({"kind": "text", "name": "Score"}));
        let page = bytes(&s);
        assert_eq!(resume(&page, None).unwrap().1, Resumed::Fresh);
        set(&mut s, json!({"id": note, "props": {"text": "12 points"}}));
        let kept = bytes(&s);
        let build = hs_format::bundle::build_id(&page);
        let (file, how) = resume(&page, Some((&kept, &build))).unwrap();
        assert_eq!(how, Resumed::Kept);
        assert_eq!(file, s.file, "all of it, what scripts wrote too");
        // A copy that is not a stack leaves the page usable.
        let (file, how) = resume(&page, Some((b"half a fi", &build))).unwrap();
        assert_eq!((how, file.stack.cards.len()), (Resumed::Unreadable, 1));
    }

    #[test]
    fn a_new_version_keeps_what_was_typed_and_chosen() {
        let mut s = Session::untitled();
        let name = add(&mut s, json!({"kind": "field", "name": "Name"}));
        let agree = add(&mut s, json!({"kind": "checkbox", "name": "Agree"}));
        let gone = add(&mut s, json!({"kind": "field", "name": "Old"}));
        let label = add(&mut s, json!({"kind": "text", "name": "Title", "props": {"text": "Version 1"}}));
        let shared = add(&mut s, json!({"kind": "field", "name": "Per card", "layer": "background"}));
        let first = s.current.0;
        s.execute("card.new", &json!({})).unwrap();
        let second = s.current.0;
        let v1 = bytes(&s);

        // The person fills it in.
        let mut used = Session::untitled();
        used.replace_file(hs_format::read(&v1).unwrap(), None);
        set(&mut used, json!({"id": name, "props": {"text": "Ada"}}));
        set(&mut used, json!({"id": agree, "props": {"checked": true}}));
        set(&mut used, json!({"id": gone, "props": {"text": "lost"}}));
        set(&mut used, json!({"id": shared, "card": first, "props": {"text": "on one"}}));
        set(&mut used, json!({"id": shared, "card": second, "props": {"text": "on two"}}));
        let kept = bytes(&used);

        // Version 2: a new title, one field replaced by another, a new field with words in it.
        set(&mut s, json!({"id": label, "props": {"text": "Version 2"}}));
        set(&mut s, json!({"id": gone, "name": "Something else"}));
        let extra = add(&mut s, json!({"kind": "field", "name": "Extra", "props": {"text": "new"}}));
        let v2 = bytes(&s);
        let (file, how) = resume(&v2, Some((&kept, &hs_format::bundle::build_id(&v1)))).unwrap();
        assert_eq!(how, Resumed::Carried);
        let prop = |id: u64, p: &str| file.stack.find_widget(WidgetId(id)).unwrap().1.prop(p).clone();
        assert_eq!(prop(name, "text"), Value::from("Ada"));
        assert_eq!(prop(agree, "checked"), Value::Bool(true));
        assert_eq!(prop(label, "text"), Value::from("Version 2"), "the page's own words are the new ones");
        assert_eq!(prop(gone, "text"), Value::from(""), "another field now");
        assert_eq!(prop(extra, "text"), Value::from("new"));
        let on = |card: u64| file.stack.widget_value(hs_doc::CardId(card), WidgetId(shared), "text");
        assert_eq!((on(first), on(second)), (Value::from("on one"), Value::from("on two")));
    }

    #[test]
    fn a_control_inside_an_instance_keeps_its_value_once_running() {
        let mut s = Session::untitled();
        let field = add(&mut s, json!({"kind": "field", "name": "Email"}));
        let group = s.execute("widget.group", &json!({"ids": [field]})).unwrap()["id"].as_u64().unwrap();
        s.execute("component.create", &json!({"id": group, "name": "Form"})).unwrap();
        let inst = s.execute("component.instance", &json!({"component": "Form", "x": 300, "y": 10})).unwrap()["id"].as_u64().unwrap();
        let v1 = bytes(&s);
        let part = s.stack().find_widget(WidgetId(inst)).unwrap().1.children[0].id.0;
        set(&mut s, json!({"id": part, "props": {"text": "ada@example.com"}}));
        let kept = bytes(&s);
        let mut next = Session::untitled();
        next.replace_file(hs_format::read(&v1).unwrap(), None);
        set(&mut next, json!({"id": group, "name": "Contact form"}));
        let (file, how) = resume(&bytes(&next), Some((&kept, "another build"))).unwrap();
        assert_eq!(how, Resumed::Carried);
        // Commands rebuild instances from their component: the value must be the instance's own.
        let played = crate::session(file);
        assert_eq!(played.stack().find_widget(WidgetId(part)).unwrap().1.prop("text").as_text(), "ada@example.com");
        assert_eq!(played.stack().find_widget(WidgetId(field)).unwrap().1.prop("text").as_text(), "");
    }
}
