//! Components (the style guide's step 10): any object or group made reusable.
//!
//! The **main component** is an ordinary widget somewhere in the stack: editing it edits the
//! component. An **instance** is a copy of it whose root names the component (`instance_of`) and
//! whose descendants each name the main's widget they mirror (`master`). An instance keeps its own
//! name, place and turn; anything else changed in it - a text, a style, whether a part shows, a
//! token binding, its size - is an [`Override`], kept by the id of the main's widget it changes,
//! so it survives later changes to the main.
//!
//! [`sync`] runs after every command. It first notes what the command changed inside instances
//! as overrides (comparing each part with the main as it was when instances were last brought up
//! to date), then rebuilds every instance from the main as it is now and its overrides. Parts of
//! an instance keep their ids from one rebuild to the next.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{ComponentId, Stack, Style, TokenId, Value, Widget, WidgetId, WidgetKind};

/// A component: its name and the widget that defines it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Component {
    pub name: String,
    pub main: WidgetId,
    /// The library stack it came from, if any: importing that library again updates it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
    /// The variant set it belongs to (`Button`): the components sharing a set are its variants.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<String>,
    /// Its value for each of the set's properties: `{"state": "Hover", "size": "Large"}`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variant: BTreeMap<String, String>,
    /// Named handles on its parts that each instance sets ([`Property`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<Property>,
}

impl Component {
    /// A component of no set and no library.
    pub fn new(name: impl Into<String>, main: WidgetId) -> Component {
        Component { name: name.into(), main, library: None, set: None, variant: BTreeMap::new(), properties: Vec::new() }
    }

    /// The property called `name` (case aside).
    pub fn property(&self, name: &str) -> Option<&Property> {
        self.properties.iter().find(|p| p.name.eq_ignore_ascii_case(name.trim()))
    }
}

/// A named handle on one part of a component, which each instance sets (Figma's component
/// properties, FlutterFlow's parameters): `Title` for a heading's words, `Picture` for an image,
/// `Show badge` for whether a part shows. The value lives in the instance as an ordinary
/// override of that part; scripts and rules read and set it by name, like any property.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Property {
    pub name: String,
    pub kind: PropertyKind,
    /// The main's widget it sets: the main itself or one of its parts.
    pub part: WidgetId,
}

/// What a [`Property`] sets on its part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PropertyKind {
    /// Its words: a text's or a field's `text`, a button's or a checkbox's `label`.
    Text,
    /// The picture an image shows: its `media`.
    Image,
    /// Whether it shows.
    Visible,
}

impl PropertyKind {
    /// The kind a part of `kind` suggests: words, a picture, or else whether it shows.
    pub fn for_part(kind: WidgetKind) -> PropertyKind {
        match kind {
            WidgetKind::Text | WidgetKind::Field | WidgetKind::Button | WidgetKind::Checkbox => PropertyKind::Text,
            WidgetKind::Image => PropertyKind::Image,
            _ => PropertyKind::Visible,
        }
    }

    /// The prop it sets on a part of `kind`; `None` when it sets whether the part shows.
    pub fn prop(self, kind: WidgetKind) -> Option<&'static str> {
        match self {
            PropertyKind::Text if matches!(kind, WidgetKind::Button | WidgetKind::Checkbox) => Some("label"),
            PropertyKind::Text => Some("text"),
            PropertyKind::Image => Some("media"),
            PropertyKind::Visible => None,
        }
    }
}

/// The instance's widget that mirrors the main's widget `part` (the instance itself for the main).
fn instance_part(inst: &Widget, main: WidgetId, part: WidgetId) -> Option<&Widget> {
    if part == main {
        return Some(inst);
    }
    let mut found = None;
    inst.walk(&mut |w| {
        if found.is_none() && w.master == Some(part) {
            found = Some(w.id);
        }
    });
    inst.find(found?)
}

/// The instance `inst`'s value of its component's property `name`: `None` when it is not an
/// instance or its component has no such property.
pub fn property_value(stack: &Stack, inst: WidgetId, name: &str) -> Option<Value> {
    let w = stack.find_widget(inst)?.1;
    let c = stack.components.get(&w.instance_of?)?;
    let p = c.property(name)?;
    let part = instance_part(w, c.main, p.part)?;
    Some(match p.kind.prop(part.kind) {
        Some(prop) => part.prop(prop).clone(),
        None => Value::Bool(part.visible),
    })
}

/// Sets the instance `inst`'s property `name` to `value` by changing its part, which the next
/// [`sync`] keeps as an override. `Ok(false)` when it is not an instance with such a property.
pub fn set_property_value(stack: &mut Stack, inst: WidgetId, name: &str, value: Value) -> Result<bool, String> {
    let Some((_, w)) = stack.find_widget(inst) else { return Ok(false) };
    let Some(c) = w.instance_of.and_then(|c| stack.components.get(&c)) else { return Ok(false) };
    let Some(p) = c.property(name).cloned() else { return Ok(false) };
    let target = instance_part(w, c.main, p.part).map(|x| x.id).ok_or_else(|| format!("the part `{}` sets is gone from this instance", p.name))?;
    let Some(part) = stack.find_widget_mut(target) else { return Ok(false) };
    match p.kind.prop(part.kind) {
        Some(prop) => {
            part.props.insert(prop.to_string(), Value::Text(value.as_text()));
        }
        None => part.visible = value.is_truthy(),
    }
    Ok(true)
}

/// What an instance changes in one widget of its component.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Override {
    /// Properties set in the instance (a label's or a text's words, a checkbox's state).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, Value>,
    /// Style properties set in the instance, by their names in a stack file (`fill`,
    /// `cornerRadius`), so the main's other style changes still reach it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub style: BTreeMap<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<BTreeMap<String, TokenId>>,
    /// The instance's own width and height (its root only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f64; 2]>,
    /// Whether its logic is switched off here. The logic itself is the component's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub off: Option<bool>,
}

impl Override {
    pub fn is_empty(&self) -> bool {
        self.props.is_empty() && self.style.is_empty() && self.visible.is_none() && self.tokens.is_none() && self.size.is_none() && self.off.is_none()
    }

    /// Puts these changes on `w`.
    fn apply(&self, w: &mut Widget) {
        for (k, v) in &self.props {
            w.props.insert(k.clone(), v.clone());
        }
        if !self.style.is_empty()
            && let Ok(mut v) = serde_json::to_value(&w.style)
        {
            for (k, x) in &self.style {
                v[k] = x.clone();
            }
            if let Ok(s) = serde_json::from_value::<Style>(v) {
                w.style = s;
            }
        }
        if let Some(v) = self.visible {
            w.visible = v;
        }
        if let Some(t) = &self.tokens {
            w.tokens = t.clone();
        }
        if let Some(off) = self.off {
            w.logic.off = off;
        }
    }

    /// Notes where `actual` differs from what it was expected to be, then drops what only repeats
    /// the main's own `base`.
    fn note(&mut self, actual: &Widget, expected: &Widget, base: &Widget) {
        for (k, v) in &actual.props {
            if expected.props.get(k) != Some(v) {
                self.props.insert(k.clone(), v.clone());
            }
        }
        if actual.style != expected.style {
            let (a, e) = (style_map(&actual.style), style_map(&expected.style));
            for k in a.keys().chain(e.keys()) {
                let av = a.get(k).cloned().unwrap_or_else(|| crate::style::left_out(k));
                if e.get(k).cloned().unwrap_or_else(|| crate::style::left_out(k)) != av {
                    self.style.insert(k.clone(), av);
                }
            }
        }
        if actual.visible != expected.visible {
            self.visible = Some(actual.visible);
        }
        if actual.tokens != expected.tokens {
            self.tokens = Some(actual.tokens.clone());
        }
        if actual.logic.off != expected.logic.off {
            self.off = Some(actual.logic.off);
        }
        self.drop_repeats(base);
    }

    /// Drops what only repeats the main's own `base`.
    fn drop_repeats(&mut self, base: &Widget) {
        self.props.retain(|k, v| base.props.get(k) != Some(v));
        let b = style_map(&base.style);
        self.style.retain(|k, v| b.get(k).cloned().unwrap_or_else(|| crate::style::left_out(k)) != *v);
        if self.visible == Some(base.visible) {
            self.visible = None;
        }
        if self.tokens.as_ref() == Some(&base.tokens) {
            self.tokens = None;
        }
        if self.off == Some(base.logic.off) {
            self.off = None;
        }
    }
}

/// A style as the map a stack file writes; lists left out when empty.
fn style_map(s: &Style) -> serde_json::Map<String, serde_json::Value> {
    match serde_json::to_value(s) {
        Ok(serde_json::Value::Object(m)) => m,
        _ => serde_json::Map::new(),
    }
}

/// Every component's main widget as it is now, by component.
pub fn mains(stack: &Stack) -> BTreeMap<ComponentId, Widget> {
    stack.components.iter().filter_map(|(id, c)| Some((*id, stack.find_widget(c.main)?.1.clone()))).collect()
}

/// The component whose main is `id`, if any.
pub fn component_of_main(stack: &Stack, id: WidgetId) -> Option<ComponentId> {
    stack.components.iter().find(|(_, c)| c.main == id).map(|(cid, _)| *cid)
}

/// Each widget of a subtree, by its id.
fn by_id(w: &Widget) -> BTreeMap<WidgetId, &Widget> {
    let mut out = BTreeMap::new();
    w.walk(&mut |w| {
        out.insert(w.id, w);
    });
    out
}

/// The main-component id each part of an instance answers to: the root's is the main's own.
fn key(part: &Widget, root: &Widget, main: &Widget) -> Option<WidgetId> {
    if part.id == root.id { Some(main.id) } else { part.master }
}

/// Notes the instance's changes since `last` (the main when the instance was last rebuilt).
fn record(inst: &mut Widget, last: &Widget) {
    let parts = by_id(last);
    let mut overrides = std::mem::take(&mut inst.overrides);
    let mut seen = BTreeSet::new();
    let root = inst.clone();
    root.walk(&mut |part| {
        let Some(k) = key(part, &root, last) else { return };
        seen.insert(k);
        let Some(base) = parts.get(&k) else { return };
        let o = overrides.entry(k).or_default();
        let mut expected = (*base).clone();
        o.apply(&mut expected);
        o.note(part, &expected, base);
        if part.id == root.id {
            let size = [part.frame.width(), part.frame.height()];
            let was = o.size.unwrap_or([expected.frame.width(), expected.frame.height()]);
            if size != was {
                o.size = Some(size);
            }
            if o.size == Some([base.frame.width(), base.frame.height()]) {
                o.size = None;
            }
        }
    });
    // A part deleted from an instance is hidden there: the main still has it. What a slot holds in
    // the main is not deleted when an instance fills the slot with its own.
    let mut in_slots = BTreeSet::new();
    last.walk(&mut |w| {
        if w.slot {
            for c in &w.children {
                c.walk(&mut |x| {
                    in_slots.insert(x.id);
                });
            }
        }
    });
    for k in parts.keys() {
        if !seen.contains(k) && !in_slots.contains(k) {
            overrides.entry(*k).or_default().visible = Some(false);
        }
    }
    overrides.retain(|_, o| !o.is_empty());
    inst.overrides = overrides;
}

/// Rebuilds an instance from `main` and its overrides, keeping its parts' ids.
fn rebuild(inst: &mut Widget, main: &Widget, alloc: &mut impl FnMut() -> WidgetId) {
    let mut ids: BTreeMap<WidgetId, WidgetId> = BTreeMap::new();
    for c in &inst.children {
        c.walk(&mut |w| {
            if let Some(m) = w.master {
                ids.insert(m, w.id);
            }
        });
    }
    let extras: Vec<Widget> = inst.children.iter().filter(|c| c.master.is_none()).cloned().collect();
    // What reached the main in the same step (a token's new value, say) is not the instance's own.
    let parts = by_id(main);
    inst.overrides.retain(|k, o| {
        if let Some(base) = parts.get(k) {
            o.drop_repeats(base);
        }
        !o.is_empty()
    });
    let overrides = inst.overrides.clone();
    // What the instance has put in each slot, by the main's slot widget.
    let mut own: BTreeMap<WidgetId, Vec<Widget>> = BTreeMap::new();
    for c in &inst.children {
        c.walk(&mut |w| {
            if let (Some(m), true) = (w.master, w.slot) {
                let content: Vec<Widget> = w.children.iter().filter(|x| x.master.is_none()).cloned().collect();
                if !content.is_empty() {
                    own.insert(m, content);
                }
            }
        });
    }
    struct Parts<'a> {
        ids: &'a BTreeMap<WidgetId, WidgetId>,
        overrides: &'a BTreeMap<WidgetId, Override>,
        own: &'a BTreeMap<WidgetId, Vec<Widget>>,
    }
    fn part(mc: &Widget, ps: &Parts, alloc: &mut impl FnMut() -> WidgetId) -> Widget {
        let mut w = mc.clone();
        w.id = ps.ids.get(&mc.id).copied().unwrap_or_else(&mut *alloc);
        w.master = Some(mc.id);
        w.plan = crate::Plan::default();
        if let Some(o) = ps.overrides.get(&mc.id) {
            o.apply(&mut w);
        }
        // A slot holds the instance's own content when it has some, else the main's.
        w.children = match ps.own.get(&mc.id).filter(|_| mc.slot) {
            Some(content) => content.clone(),
            None => mc.children.iter().map(|c| part(c, ps, alloc)).collect(),
        };
        w
    }
    let ps = Parts { ids: &ids, overrides: &overrides, own: &own };
    inst.kind = main.kind;
    inst.style = main.style.clone();
    inst.props = main.props.clone();
    inst.layout = main.layout;
    inst.width_sizing = main.width_sizing;
    inst.height_sizing = main.height_sizing;
    inst.logic = main.logic.clone();
    inst.role = main.role;
    inst.tokens = main.tokens.clone();
    inst.window = main.window;
    let mut size = [main.frame.width(), main.frame.height()];
    if let Some(o) = overrides.get(&main.id) {
        o.apply(inst);
        size = o.size.unwrap_or(size);
    }
    inst.frame = crate::Rect::new(inst.frame.x0, inst.frame.y0, inst.frame.x0 + size[0], inst.frame.y0 + size[1]);
    inst.children = main.children.iter().map(|c| part(c, &ps, alloc)).collect();
    // Its parts are where the main has them: they go with its own size. What it holds of its own
    // went along when it was resized.
    crate::pins::follow_where(inst, crate::Size::new(main.frame.width(), main.frame.height()), &|w| w.master.is_some());
    inst.children.extend(extras);
}

/// Calls `f` on every top-level instance (one not inside another instance) of a component whose
/// main is known, outside its own main.
fn each_instance(
    widgets: &mut [Widget],
    mains: &BTreeMap<ComponentId, Widget>,
    inside: &mut Vec<WidgetId>,
    f: &mut impl FnMut(&mut Widget, &Widget),
) {
    for w in widgets {
        if let Some(main) = w.instance_of.and_then(|c| mains.get(&c)) {
            if !inside.contains(&main.id) && w.id != main.id {
                f(w, main);
            }
            // What the instance put in its slots is its own: instances there follow their mains.
            in_slots(w, mains, inside, f);
            continue;
        }
        inside.push(w.id);
        each_instance(&mut w.children, mains, inside, f);
        inside.pop();
    }
}

/// [`each_instance`] over the content an instance's slots hold of its own.
fn in_slots(w: &mut Widget, mains: &BTreeMap<ComponentId, Widget>, inside: &mut Vec<WidgetId>, f: &mut impl FnMut(&mut Widget, &Widget)) {
    for c in &mut w.children {
        if c.slot && c.master.is_some() {
            for own in c.children.iter_mut().filter(|x| x.master.is_none()) {
                each_instance(std::slice::from_mut(own), mains, inside, f);
            }
        } else if c.master.is_some() {
            in_slots(c, mains, inside, f);
        }
    }
}

fn for_all(stack: &mut Stack, mains: &BTreeMap<ComponentId, Widget>, f: &mut impl FnMut(&mut Widget, &Widget)) {
    for b in &mut stack.backgrounds {
        each_instance(&mut b.widgets, mains, &mut Vec::new(), f);
    }
    for c in &mut stack.cards {
        each_instance(&mut c.widgets, mains, &mut Vec::new(), f);
    }
}

/// Brings every instance up to date after a command. `last` holds each component's main as it was
/// after the previous sync ([`mains`] then); a component missing there is taken as unchanged.
pub fn sync(stack: &mut Stack, last: &BTreeMap<ComponentId, Widget>) {
    if stack.components.is_empty() {
        return;
    }
    let now = mains(stack);
    let before: BTreeMap<ComponentId, Widget> = now.iter().map(|(c, m)| (*c, last.get(c).unwrap_or(m).clone())).collect();
    // Instances record against the main they were built from, matched by component.
    let by_main: BTreeMap<WidgetId, &Widget> = before.values().map(|m| (m.id, m)).collect();
    for_all(stack, &now, &mut |inst, main| {
        if let Some(old) = by_main.get(&main.id) {
            record(inst, old);
        }
    });
    // A main may hold instances of other components: repeat until the mains settle.
    let mut current = now;
    for _ in 0..4 {
        let mut next = stack.next_id;
        let mut alloc = || {
            let id = WidgetId(next);
            next += 1;
            id
        };
        for_all(stack, &current, &mut |inst, main| rebuild(inst, main, &mut alloc));
        stack.next_id = next;
        let after = mains(stack);
        if after == current {
            break;
        }
        current = after;
    }
}

/// A new instance of `component` (not yet placed), its ids from the stack's counter; `None` when
/// the component or its main is missing.
pub fn instantiate(stack: &mut Stack, component: ComponentId) -> Option<Widget> {
    let main = stack.find_widget(stack.components.get(&component)?.main)?.1.clone();
    let mut inst = main.clone();
    inst.id = WidgetId(stack.alloc_id());
    inst.children = Vec::new();
    inst.instance_of = Some(component);
    inst.overrides = BTreeMap::new();
    inst.plan = crate::Plan::default();
    inst.master = None;
    let mut next = stack.next_id;
    let mut alloc = || {
        let id = WidgetId(next);
        next += 1;
        id
    };
    rebuild(&mut inst, &main, &mut alloc);
    stack.next_id = next;
    Some(inst)
}

/// The names of the parts from `w` down to `id` (none for `w` itself); `false` when `id` is not in it.
fn names_to(w: &Widget, id: WidgetId, out: &mut Vec<String>) -> bool {
    if w.id == id {
        return true;
    }
    for c in &w.children {
        out.push(c.name.clone());
        if names_to(c, id, out) {
            return true;
        }
        out.pop();
    }
    false
}

/// The part of `w` reached through `names`, one child's name for each level.
fn by_names<'a>(w: &'a Widget, names: &[String]) -> Option<&'a Widget> {
    match names.split_first() {
        None => Some(w),
        Some((first, rest)) => w.children.iter().find(|c| &c.name == first).and_then(|c| by_names(c, rest)),
    }
}

/// Makes the instance `inst` an instance of `to`, another component (a variant of its own, say),
/// carrying its overrides over by name: a change to a part goes to the part of `to`'s main with
/// the same names on the way down, as Figma does between variants; one with no such part is
/// dropped. The instance keeps its id, name, place, turn, lock and pins. `false` when it is not an
/// instance, `to` or its main is missing, or the instance sits inside `to`'s main.
pub fn switch(stack: &mut Stack, inst: WidgetId, to: ComponentId) -> bool {
    let main_of = |stack: &Stack, c: ComponentId| stack.components.get(&c).and_then(|k| stack.find_widget(k.main)).map(|(_, w)| w.clone());
    let Some(new_main) = main_of(stack, to) else { return false };
    let Some(w) = stack.find_widget(inst).map(|(_, w)| w.clone()) else { return false };
    let Some(old_main) = w.instance_of.and_then(|c| main_of(stack, c)) else { return false };
    if new_main.find(inst).is_some() {
        return false;
    }
    let mut overrides = BTreeMap::new();
    for (k, o) in &w.overrides {
        let mut names = Vec::new();
        if names_to(&old_main, *k, &mut names)
            && let Some(part) = by_names(&new_main, &names)
        {
            overrides.insert(part.id, o.clone());
        }
    }
    let mut next = stack.next_id;
    let mut alloc = || {
        let id = WidgetId(next);
        next += 1;
        id
    };
    let Some(target) = stack.find_widget_mut(inst) else { return false };
    target.instance_of = Some(to);
    target.overrides = overrides;
    target.children.retain(|c| c.master.is_none());
    rebuild(target, &new_main, &mut alloc);
    stack.next_id = next;
    true
}

/// Makes an instance an ordinary copy: no component, no overrides. Instances nested in it stay
/// instances of their own components.
pub fn detach(inst: &mut Widget, main: Option<&Widget>) {
    inst.instance_of = None;
    inst.overrides.clear();
    let parts = main.map(by_id).unwrap_or_default();
    // A nested instance's parts answer to their own component's main again: the main's copy of
    // that part knows which.
    fn unlink(w: &mut Widget, parts: &BTreeMap<WidgetId, &Widget>, in_nested: bool) {
        for c in &mut w.children {
            let own = c.master.and_then(|m| parts.get(&m)).and_then(|p| p.master);
            c.master = if in_nested { own } else { None };
            let nested = in_nested || c.instance_of.is_some();
            unlink(c, parts, nested);
        }
    }
    unlink(inst, &parts, false);
}

/// How many parts of an instance it changes.
pub fn override_count(inst: &Widget) -> usize {
    inst.overrides.values().filter(|o| !o.is_empty()).count()
}

#[cfg(test)]
mod tests {
    use super::{Component, detach, instantiate, mains, override_count, sync};
    use crate::{ComponentId, Rect, Stack, Value, Widget, WidgetId, WidgetKind};

    /// A stack with a button-like group (a rectangle and a label) made a component, and one
    /// instance of it on the card.
    fn sample() -> (Stack, ComponentId, WidgetId) {
        let mut s = Stack::new("t");
        let (g, r, t) = (WidgetId(s.alloc_id()), WidgetId(s.alloc_id()), WidgetId(s.alloc_id()));
        let mut group = Widget::new(g, WidgetKind::Group, "Button", Rect::new(10.0, 10.0, 110.0, 50.0));
        group.children.push(Widget::new(r, WidgetKind::Rectangle, "Back", Rect::new(0.0, 0.0, 100.0, 40.0)));
        let mut label = Widget::new(t, WidgetKind::Text, "Label", Rect::new(0.0, 0.0, 100.0, 40.0));
        label.props.insert("text".into(), Value::from("OK"));
        group.children.push(label);
        s.cards[0].widgets.push(group);
        let c = ComponentId(s.alloc_id());
        s.components.insert(c, Component::new("Button", g));
        let mut inst = instantiate(&mut s, c).unwrap();
        inst.frame = Rect::new(200.0, 10.0, 300.0, 50.0);
        let id = inst.id;
        s.cards[0].widgets.push(inst);
        (s, c, id)
    }

    fn label_of(s: &Stack, inst: WidgetId) -> Value {
        let w = s.find_widget(inst).unwrap().1;
        w.children[1].props["text"].clone()
    }

    #[test]
    fn an_instance_copies_its_main_and_follows_it() {
        let (mut s, _, inst) = sample();
        assert_eq!(s.problems(), vec![]);
        assert_eq!(label_of(&s, inst), Value::from("OK"));
        let last = mains(&s);
        // Change the main's label and colour: the instance follows, keeping its place and ids.
        let ids: Vec<WidgetId> = s.find_widget(inst).unwrap().1.children.iter().map(|c| c.id).collect();
        let main = s.cards[0].widgets[0].clone();
        let m = s.find_widget_mut(main.children[1].id).unwrap();
        m.props.insert("text".into(), Value::from("Go"));
        s.find_widget_mut(main.children[0].id).unwrap().style.fill = Some(crate::Color::rgb(1, 2, 3));
        sync(&mut s, &last);
        let w = s.find_widget(inst).unwrap().1;
        assert_eq!(w.children[1].props["text"], Value::from("Go"));
        assert_eq!(w.children[0].style.fill, Some(crate::Color::rgb(1, 2, 3)));
        assert_eq!(w.frame.x0, 200.0);
        assert_eq!(w.children.iter().map(|c| c.id).collect::<Vec<_>>(), ids);
        assert_eq!(override_count(w), 0);
        assert_eq!(s.problems(), vec![]);
    }

    #[test]
    fn an_override_survives_changes_to_the_main_and_detach_keeps_the_look() {
        let (mut s, c, inst) = sample();
        // The instance's own label.
        let last = mains(&s);
        let part = s.find_widget(inst).unwrap().1.children[1].id;
        s.find_widget_mut(part).unwrap().props.insert("text".into(), Value::from("Cancel"));
        sync(&mut s, &last);
        assert_eq!(override_count(s.find_widget(inst).unwrap().1), 1);
        // The main changes its label and fill: the instance keeps its label, takes the fill.
        let last = mains(&s);
        let main = s.cards[0].widgets[0].clone();
        s.find_widget_mut(main.children[1].id).unwrap().props.insert("text".into(), Value::from("Go"));
        s.find_widget_mut(main.children[0].id).unwrap().style.fill = Some(crate::Color::rgb(9, 9, 9));
        sync(&mut s, &last);
        assert_eq!(label_of(&s, inst), Value::from("Cancel"));
        assert_eq!(s.find_widget(inst).unwrap().1.children[0].style.fill, Some(crate::Color::rgb(9, 9, 9)));
        // Deleting a part hides it in that instance only.
        let last = mains(&s);
        let back = s.find_widget(inst).unwrap().1.children[0].id;
        s.find_widget_mut(inst).unwrap().children.retain(|w| w.id != back);
        sync(&mut s, &last);
        let w = s.find_widget(inst).unwrap().1;
        assert_eq!(w.children.len(), 2);
        assert!(!w.children[0].visible);
        assert!(s.cards[0].widgets[0].children[0].visible);
        // Detached, it is a plain group that keeps its look and no longer follows.
        let main = mains(&s).remove(&c);
        let mut w = s.find_widget(inst).unwrap().1.clone();
        detach(&mut w, main.as_ref());
        assert!(w.instance_of.is_none() && w.overrides.is_empty());
        assert!(w.children.iter().all(|c| c.master.is_none()));
        assert_eq!(w.children[1].props["text"], Value::from("Cancel"));
    }

    #[test]
    fn a_tokens_new_value_is_no_change_of_an_instances_own() {
        use crate::tokens::{Token, TokenKind, TokenValue};
        let (mut s, _, inst) = sample();
        let brand = crate::TokenId(s.alloc_id());
        let value = |c: u8| [("light".to_string(), TokenValue::Color(crate::Color::rgb(c, c, c)))].into();
        s.tokens.tokens.insert(brand, Token { name: "brand".into(), kind: TokenKind::Color, values: value(10) });
        let last = mains(&s);
        s.cards[0].widgets[0].children[0].tokens.insert("fill".into(), brand);
        s.apply_tokens();
        sync(&mut s, &last);
        let last = mains(&s);
        s.tokens.tokens.get_mut(&brand).unwrap().values = value(20);
        s.apply_tokens();
        sync(&mut s, &last);
        let w = s.find_widget(inst).unwrap().1;
        assert_eq!(w.children[0].style.fill, Some(crate::Color::rgb(20, 20, 20)));
        assert_eq!(override_count(w), 0);
    }

    /// A card component: a Title text and a Body frame that is a slot holding a Hint, with one
    /// instance of it; and the ids of the instance, its Body, and the main's Title.
    fn card() -> (Stack, ComponentId, WidgetId, WidgetId, WidgetId) {
        let mut s = Stack::new("t");
        let ids: Vec<WidgetId> = (0..4).map(|_| WidgetId(s.alloc_id())).collect();
        let mut group = Widget::new(ids[0], WidgetKind::Group, "Card", Rect::new(10.0, 10.0, 210.0, 160.0));
        let mut title = Widget::new(ids[1], WidgetKind::Text, "Title", Rect::new(0.0, 0.0, 200.0, 30.0));
        title.props.insert("text".into(), Value::from("Title"));
        let mut body = Widget::new(ids[2], WidgetKind::Frame, "Body", Rect::new(0.0, 40.0, 200.0, 150.0));
        body.slot = true;
        body.children.push(Widget::new(ids[3], WidgetKind::Text, "Hint", Rect::new(10.0, 10.0, 180.0, 30.0)));
        group.children.extend([title, body]);
        s.cards[0].widgets.push(group);
        let c = ComponentId(s.alloc_id());
        let mut k = Component::new("Card", ids[0]);
        k.properties.push(super::Property { name: "Title".into(), kind: super::PropertyKind::Text, part: ids[1] });
        s.components.insert(c, k);
        let mut inst = instantiate(&mut s, c).unwrap();
        inst.frame = Rect::new(300.0, 10.0, 500.0, 160.0);
        let (id, body) = (inst.id, inst.children[1].id);
        s.cards[0].widgets.push(inst);
        (s, c, id, body, ids[1])
    }

    #[test]
    fn a_slot_holds_each_instances_own_content_and_the_mains_until_then() {
        let (mut s, _, inst, body, title) = card();
        let names = |s: &Stack| s.find_widget(body).unwrap().1.children.iter().map(|w| w.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&s), ["Hint"], "the main's content shows first");
        // The person puts a picture in the slot: it replaces the hint there, in that instance only.
        let last = mains(&s);
        let pic = Widget::new(WidgetId(s.alloc_id()), WidgetKind::Image, "Photo", Rect::new(0.0, 0.0, 100.0, 80.0));
        s.find_widget_mut(body).unwrap().children.push(pic);
        sync(&mut s, &last);
        assert_eq!(names(&s), ["Photo"]);
        // The main changes: the instance follows, keeps its photo, and hides nothing of its own.
        let last = mains(&s);
        s.find_widget_mut(title).unwrap().props.insert("text".into(), Value::from("News"));
        sync(&mut s, &last);
        assert_eq!(names(&s), ["Photo"]);
        assert_eq!(s.find_widget(inst).unwrap().1.children[0].props["text"], Value::from("News"));
        assert!(s.find_widget(inst).unwrap().1.overrides.values().all(|o| o.visible.is_none()), "the hint is not hidden, only not there");
        // Emptied again, the slot shows the main's hint.
        let last = mains(&s);
        s.find_widget_mut(body).unwrap().children.clear();
        sync(&mut s, &last);
        assert_eq!(names(&s), ["Hint"]);
        assert_eq!(s.problems(), vec![]);
    }

    #[test]
    fn a_property_sets_its_part_and_stays_through_changes_to_the_main() {
        let (mut s, _, inst, _, title) = card();
        assert_eq!(super::property_value(&s, inst, "title"), Some(Value::from("Title")));
        let last = mains(&s);
        assert_eq!(super::set_property_value(&mut s, inst, "Title", Value::from("Weather")), Ok(true));
        sync(&mut s, &last);
        assert_eq!(super::property_value(&s, inst, "Title"), Some(Value::from("Weather")));
        let last = mains(&s);
        s.find_widget_mut(title).unwrap().props.insert("text".into(), Value::from("News"));
        sync(&mut s, &last);
        assert_eq!(super::property_value(&s, inst, "Title"), Some(Value::from("Weather")), "an override");
        assert_eq!(super::set_property_value(&mut s, inst, "Nope", Value::Null), Ok(false));
    }

    #[test]
    fn resizing_an_instance_is_its_own_and_an_instance_in_its_main_is_left_alone() {
        let (mut s, c, inst) = sample();
        let last = mains(&s);
        s.find_widget_mut(inst).unwrap().frame = Rect::new(200.0, 10.0, 360.0, 70.0);
        sync(&mut s, &last);
        let w = s.find_widget(inst).unwrap().1;
        assert_eq!((w.frame.width(), w.frame.height()), (160.0, 60.0));
        assert_eq!(w.overrides.values().find_map(|o| o.size), Some([160.0, 60.0]));
        // An instance placed inside its own main does not grow it on every sync.
        let mut nested = instantiate(&mut s, c).unwrap();
        nested.frame = Rect::new(0.0, 0.0, 100.0, 40.0);
        s.cards[0].widgets[0].children.push(nested);
        let count = |s: &Stack| {
            let mut n = 0;
            s.cards[0].widgets[0].walk(&mut |_| n += 1);
            n
        };
        let before = count(&s);
        for _ in 0..3 {
            let last = mains(&s);
            sync(&mut s, &last);
        }
        assert_eq!(count(&s), before);
        assert_eq!(s.problems(), vec![]);
    }
}
