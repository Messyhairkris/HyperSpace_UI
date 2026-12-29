//! Variant sets (the research's third suggestion): components that are versions of one thing.
//!
//! A component joins a set by naming it ([`Component::set`](crate::components::Component)) and
//! gives its value for each of the set's properties (`state: Hover`, `size: Large`). An instance
//! moves between the variants of its set by property ([`variant_with`], then
//! [`switch`](crate::components::switch), which keeps its overrides by part name).
//!
//! A set with a `state` property also shows how an object with a role is being used: while the
//! pointer is over it, while it is pressed, and while it is disabled (`enabled` false), Browse
//! mode draws the variant whose state names that ([`showing`]). The document does not change: the
//! stack is copied for drawing only.

use std::collections::BTreeMap;

use crate::components::switch;
use crate::{ComponentId, Stack, Value, Widget, WidgetId};

/// The property whose values name how an object is being used.
pub const STATE: &str = "state";

/// What is happening to an object with a role, for the variants that show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interaction {
    Hover,
    Pressed,
    Disabled,
}

impl Interaction {
    /// The `state` values that mean it, lower case: the first is the one new variants take.
    pub fn names(self) -> &'static [&'static str] {
        match self {
            Interaction::Hover => &["hover", "hovered", "over"],
            Interaction::Pressed => &["pressed", "down", "active"],
            Interaction::Disabled => &["disabled", "inactive"],
        }
    }
}

/// Whether an object takes clicks: everything does unless its `enabled` is set to something
/// false (`set the enabled of button "Send" to false` in a script).
pub fn enabled(w: &Widget) -> bool {
    match w.prop("enabled") {
        Value::Null => true,
        v => v.is_truthy(),
    }
}

/// The components of the set `set`, in the order they were made.
pub fn members(stack: &Stack, set: &str) -> Vec<ComponentId> {
    stack.components.iter().filter(|(_, c)| c.set.as_deref() == Some(set)).map(|(id, _)| *id).collect()
}

/// The set's properties, each with its values in the order its variants give them.
pub fn properties(stack: &Stack, set: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for c in stack.components.values().filter(|c| c.set.as_deref() == Some(set)) {
        for (k, v) in &c.variant {
            match out.iter_mut().find(|(name, _)| name == k) {
                Some((_, values)) if !values.contains(v) => values.push(v.clone()),
                Some(_) => {}
                None => out.push((k.clone(), vec![v.clone()])),
            }
        }
    }
    out
}

/// Whether `a` and `b` name the same value (case aside).
fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// The variant of `from`'s set that has every value in `changes` and, of those, the most of
/// `from`'s other values (the first made, on a tie). `None` when `from` is in no set or no variant
/// has those values.
pub fn variant_with(stack: &Stack, from: ComponentId, changes: &BTreeMap<String, String>) -> Option<ComponentId> {
    let c = stack.components.get(&from)?;
    let set = c.set.as_deref()?;
    let mut want = c.variant.clone();
    want.extend(changes.iter().map(|(k, v)| (k.clone(), v.clone())));
    let alike = |k: &crate::components::Component, values: &BTreeMap<String, String>| {
        values.iter().filter(|(p, v)| k.variant.get(*p).is_some_and(|x| same(x, v))).count()
    };
    stack
        .components
        .iter()
        .filter(|(_, k)| k.set.as_deref() == Some(set) && alike(k, changes) == changes.len())
        .max_by_key(|(id, k)| (alike(k, &want), std::cmp::Reverse(id.0)))
        .map(|(id, _)| *id)
}

/// The variant an instance shows while `what` happens to it: the one of its set whose `state`
/// names `what`, its other values the instance's own. `None` when there is none, or the instance
/// is that variant already.
pub fn state_variant(stack: &Stack, inst: WidgetId, what: Interaction) -> Option<ComponentId> {
    let from = stack.find_widget(inst)?.1.instance_of?;
    let set = stack.components.get(&from)?.set.as_deref()?;
    let (key, values) = properties(stack, set).into_iter().find(|(k, _)| same(k, STATE))?;
    let value = values.into_iter().find(|v| what.names().iter().any(|n| same(n, v)))?;
    variant_with(stack, from, &BTreeMap::from([(key, value)])).filter(|v| *v != from)
}

/// A copy of the stack in which each instance in `states` shows its variant for what is happening
/// to it; `None` when none of them has one, so nothing need be copied.
pub fn showing(stack: &Stack, states: &[(WidgetId, Interaction)]) -> Option<Stack> {
    let swaps: Vec<(WidgetId, ComponentId)> = states.iter().filter_map(|(id, what)| Some((*id, state_variant(stack, *id, *what)?))).collect();
    if swaps.is_empty() {
        return None;
    }
    let mut copy = stack.clone();
    for (id, to) in swaps {
        switch(&mut copy, id, to);
    }
    Some(copy)
}

/// The disabled objects with a role among `widgets` and their descendants.
pub fn disabled(widgets: &[Widget]) -> Vec<WidgetId> {
    let mut out = Vec::new();
    for w in widgets {
        w.walk(&mut |x| {
            if x.role.is_some() && !enabled(x) {
                out.push(x.id);
            }
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{Interaction, properties, showing, state_variant, variant_with};
    use crate::components::{Component, instantiate, mains, switch, sync};
    use crate::{Color, ComponentId, Rect, Stack, Value, Widget, WidgetId, WidgetKind};

    /// A button set: Default (blue), Hover (light blue) and Pressed (dark blue, a bigger label),
    /// each a group of `Back` and `Label`; and one instance of Default whose label says "Send".
    fn sample() -> (Stack, [ComponentId; 3], WidgetId) {
        let mut s = Stack::new("t");
        let mut cs = Vec::new();
        for (i, (state, fill)) in [("Default", 0x30), ("Hover", 0x60), ("Pressed", 0x10)].into_iter().enumerate() {
            let y = 10.0 + 60.0 * i as f64;
            let (g, r, t) = (WidgetId(s.alloc_id()), WidgetId(s.alloc_id()), WidgetId(s.alloc_id()));
            let mut group = Widget::new(g, WidgetKind::Group, format!("Button/{state}"), Rect::new(10.0, y, 110.0, y + 40.0));
            let mut back = Widget::new(r, WidgetKind::Rectangle, "Back", Rect::new(0.0, 0.0, 100.0, 40.0));
            back.style.fill = Some(Color::rgb(0, 0, fill));
            group.children.push(back);
            let mut label = Widget::new(t, WidgetKind::Text, "Label", Rect::new(0.0, 0.0, 100.0, 40.0));
            label.props.insert("text".into(), Value::from("OK"));
            label.style.font_size = if state == "Pressed" { 20.0 } else { 14.0 };
            group.children.push(label);
            group.role = Some(crate::Role::Button);
            s.cards[0].widgets.push(group);
            let c = ComponentId(s.alloc_id());
            let mut k = Component::new(format!("Button/{state}"), g);
            k.set = Some("Button".into());
            k.variant = BTreeMap::from([("State".to_string(), state.to_string())]);
            s.components.insert(c, k);
            cs.push(c);
        }
        let mut inst = instantiate(&mut s, cs[0]).unwrap();
        inst.frame = Rect::new(300.0, 10.0, 400.0, 50.0);
        inst.name = "Send button".into();
        let id = inst.id;
        s.cards[0].widgets.push(inst);
        // Its own words, as an override.
        let last = mains(&s);
        let label = s.find_widget(id).map(|(_, w)| w.children[1].id).unwrap_or(id);
        if let Some(l) = s.find_widget_mut(label) {
            l.props.insert("text".into(), Value::from("Send"));
        }
        sync(&mut s, &last);
        (s, [cs[0], cs[1], cs[2]], id)
    }

    fn part(s: &Stack, inst: WidgetId, i: usize) -> Widget {
        s.find_widget(inst).map(|(_, w)| w.children[i].clone()).unwrap()
    }

    #[test]
    fn a_set_knows_its_properties_and_finds_a_variant_by_value() {
        let (s, [default, hover, pressed], inst) = sample();
        assert_eq!(properties(&s, "Button"), vec![("State".to_string(), vec!["Default".into(), "Hover".into(), "Pressed".into()])]);
        let to = |v: &str| BTreeMap::from([("State".to_string(), v.to_string())]);
        assert_eq!(variant_with(&s, default, &to("pressed")), Some(pressed), "case aside");
        assert_eq!(variant_with(&s, pressed, &to("Hover")), Some(hover));
        assert_eq!(variant_with(&s, default, &to("Disabled")), None);
        assert_eq!(state_variant(&s, inst, Interaction::Hover), Some(hover));
        assert_eq!(state_variant(&s, inst, Interaction::Disabled), None);
    }

    #[test]
    fn switching_keeps_the_instances_own_changes_by_part_name() {
        let (mut s, [_, _, pressed], inst) = sample();
        let before = s.find_widget(inst).map(|(_, w)| (w.name.clone(), w.frame)).unwrap();
        assert!(switch(&mut s, inst, pressed));
        let w = s.find_widget(inst).map(|(_, w)| w.clone()).unwrap();
        assert_eq!(w.instance_of, Some(pressed));
        assert_eq!((w.name.clone(), w.frame), before, "its name and place stay");
        assert_eq!(part(&s, inst, 1).props["text"], Value::from("Send"), "the override follows the Label");
        assert_eq!(part(&s, inst, 1).style.font_size, 20.0, "the rest is the Pressed variant's");
        assert_eq!(part(&s, inst, 0).style.fill, Some(Color::rgb(0, 0, 0x10)));
        // A later sync finds nothing new to keep.
        let last = mains(&s);
        sync(&mut s, &last);
        assert_eq!(s.find_widget(inst).map(|(_, w)| w.overrides.len()), Some(1));
        assert_eq!(s.problems(), vec![]);
    }

    #[test]
    fn showing_a_state_copies_the_stack_and_leaves_it_alone() {
        let (s, [default, ..], inst) = sample();
        let shown = showing(&s, &[(inst, Interaction::Pressed)]).unwrap();
        assert_eq!(part(&shown, inst, 0).style.fill, Some(Color::rgb(0, 0, 0x10)));
        assert_eq!(part(&shown, inst, 1).props["text"], Value::from("Send"));
        assert_eq!(s.find_widget(inst).and_then(|(_, w)| w.instance_of), Some(default), "the document is unchanged");
        assert!(showing(&s, &[(inst, Interaction::Disabled)]).is_none(), "no Disabled variant: nothing to copy");
    }
}
