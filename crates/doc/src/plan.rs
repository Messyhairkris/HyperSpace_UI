//! What is written about a card or an object while it is planned: what it is for, and what should
//! happen. For the people and agents who make the stack; an app that is built has none of it.

use serde::{Deserialize, Serialize};

use crate::sheet::{Item, Lead};
use crate::{CardId, Owner, Stack, WidgetId};

/// The plan of one card or object, in plain words.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Plan {
    /// What it is for.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub purpose: String,
    /// What should happen there: when it is used, or when the card opens.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub behaviour: String,
    /// The cards it should lead to.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub leads: Vec<Lead>,
    /// A card's: what is drawn, noted and pinned up on its sheet, the front-most last.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sheet: Vec<Item>,
    /// A card's: where it was put on the map of all cards.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<[f64; 2]>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.says_nothing() && self.place.is_none()
    }

    /// Whether nothing is said about what it belongs to.
    pub fn says_nothing(&self) -> bool {
        self.purpose.is_empty() && self.behaviour.is_empty() && self.leads.is_empty() && self.sheet.is_empty()
    }
}

impl Stack {
    /// Whether anything is written about `card` or an object on it.
    pub fn is_planned(&self, card: CardId) -> bool {
        let Some(c) = self.card(card) else { return false };
        let mut written = !c.plan.says_nothing();
        c.widgets.iter().for_each(|w| w.walk(&mut |w| written |= !w.plan.is_empty()));
        written
    }

    /// Takes every plan out, for an app that is built.
    pub fn forget_plans(&mut self) {
        self.asks.clear();
        self.notes.clear();
        for c in &mut self.cards {
            c.plan = Plan::default();
            c.widgets.iter_mut().for_each(|w| w.walk_mut(&mut |w| w.plan = Plan::default()));
        }
        for b in &mut self.backgrounds {
            b.widgets.iter_mut().for_each(|w| w.walk_mut(&mut |w| w.plan = Plan::default()));
        }
    }

    /// Whether `id` is a part its instance has from the component (not the instance itself, nor
    /// what it holds of its own): whatever is set there comes from the main, and goes with it.
    pub fn is_mirrored(&self, id: WidgetId) -> bool {
        self.find_widget(id).is_some_and(|(_, w)| w.master.is_some())
    }

    /// What keeps the logic of the object `id` from running, the outermost first: its card or
    /// background, or an object it is in, or it itself. `None` when nothing does.
    pub fn switched_off_by(&self, id: WidgetId) -> Option<Silence> {
        let (owner, _) = self.find_widget(id)?;
        let whole = match owner {
            Owner::Card(c) => self.card(c)?.logic.off,
            Owner::Background(b) => self.background(b)?.logic.off,
        };
        if whole {
            return Some(Silence::Page(owner));
        }
        self.widget_path(owner, id)?.into_iter().find(|w| self.find_widget(*w).is_some_and(|(_, w)| w.logic.off)).map(Silence::Object)
    }
}

/// What was switched off (see [`Stack::switched_off_by`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Silence {
    /// A whole card or background.
    Page(Owner),
    Object(WidgetId),
}

#[cfg(test)]
mod tests {
    use hs_geom::Rect;

    use super::{Plan, Silence};
    use crate::{Owner, Stack, Widget, WidgetId, WidgetKind};

    fn sample() -> (Stack, WidgetId, WidgetId) {
        let mut s = Stack::new("S");
        let card = s.cards[0].id;
        let (group, part) = (WidgetId(s.alloc_id()), WidgetId(s.alloc_id()));
        let mut g = Widget::new(group, WidgetKind::Group, "Lamp", Rect::new(0.0, 0.0, 50.0, 50.0));
        g.children.push(Widget::new(part, WidgetKind::Ellipse, "Bulb", Rect::new(0.0, 0.0, 10.0, 10.0)));
        s.widgets_mut(Owner::Card(card)).unwrap().push(g);
        (s, group, part)
    }

    #[test]
    fn switching_off_covers_what_is_inside() {
        let (mut s, group, part) = sample();
        assert_eq!(s.switched_off_by(part), None);
        s.find_widget_mut(part).unwrap().logic.off = true;
        assert_eq!((s.switched_off_by(part), s.switched_off_by(group)), (Some(Silence::Object(part)), None));
        s.find_widget_mut(group).unwrap().logic.off = true;
        assert_eq!(s.switched_off_by(part), Some(Silence::Object(group)), "the outermost");
        s.cards[0].logic.off = true;
        let card = Owner::Card(s.cards[0].id);
        assert_eq!((s.switched_off_by(part), s.switched_off_by(group)), (Some(Silence::Page(card)), Some(Silence::Page(card))));
        // Being off is kept though there is no logic yet; being on is not written.
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["cards"][0]["logic"], serde_json::json!({"off": true}));
        assert_eq!(serde_json::from_value::<Stack>(json).unwrap(), s);
        assert!(serde_json::to_value(Stack::new("S")).unwrap()["cards"][0].get("logic").is_none());
    }

    #[test]
    fn plans_are_kept_and_can_be_left_out() {
        let (mut s, group, _) = sample();
        let card = s.cards[0].id;
        assert!(!s.is_planned(card) && serde_json::to_value(&s).unwrap()["cards"][0].get("plan").is_none());
        s.find_widget_mut(group).unwrap().plan = Plan { purpose: "Shows the way".into(), ..Plan::default() };
        assert!(s.is_planned(card));
        let again: Stack = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
        assert_eq!(again, s);
        s.forget_plans();
        assert!(!s.is_planned(card));
    }
}
