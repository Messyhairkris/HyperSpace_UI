//! Watches: values the person building a stack keeps in sight on the card while it runs (Scratch's
//! monitors). They are saved with the stack and belong to its making, not to the app: the player
//! never shows them, and a built program or web page does not contain them.

use serde::{Deserialize, Serialize};

use crate::{CardId, Owner, Stack, WidgetId};

/// What a watch shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "watch", rename_all = "camelCase")]
pub enum Watched {
    /// A property of an object, on the cards that show the object.
    Property { object: WidgetId, property: String },
    /// A script global (`global score`), on every card.
    Global { name: String },
    /// How a data source's last refresh went, on every card.
    Source { name: String },
    /// A script expression (`the left of group "Boat" + 10`), on `card`; without it, on every card.
    Expression {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        card: Option<CardId>,
    },
}

/// A value kept in sight, and where its label sits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Watch {
    #[serde(flatten)]
    pub what: Watched,
    /// The label's top left corner, in card units; it may lie beside the card.
    pub x: f64,
    pub y: f64,
    /// A slider between these two numbers that sets the value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slider: Option<[f64; 2]>,
}

impl Watch {
    /// Whether it is shown while `card` is.
    pub fn is_on(&self, stack: &Stack, card: CardId) -> bool {
        match &self.what {
            Watched::Property { object, .. } => match stack.find_widget(*object).map(|(owner, _)| owner) {
                Some(Owner::Card(c)) => c == card,
                Some(Owner::Background(b)) => stack.card(card).is_some_and(|c| c.background == b),
                None => false,
            },
            Watched::Expression { card: Some(c), .. } => *c == card,
            _ => true,
        }
    }
}

impl Stack {
    /// Forgets the watches of objects and cards that are gone.
    pub fn prune_watches(&mut self) {
        if self.watches.is_empty() {
            return;
        }
        let mut watches = std::mem::take(&mut self.watches);
        watches.retain(|w| match &w.what {
            Watched::Property { object, .. } => self.find_widget(*object).is_some(),
            Watched::Expression { card: Some(c), .. } => self.card(*c).is_some(),
            _ => true,
        });
        self.watches = watches;
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Watch, Watched};
    use crate::{Owner, Rect, Stack, Widget, WidgetId, WidgetKind};

    #[test]
    fn watches_read_as_they_are_written() {
        let json = json!([
            {"watch": "property", "object": 12, "property": "left", "x": 10.0, "y": 20.0, "slider": [0.0, 800.0]},
            {"watch": "global", "name": "score", "x": 0.0, "y": 0.0},
            {"watch": "source", "name": "Weather", "x": 0.0, "y": 0.0},
            {"watch": "expression", "text": "1 + 1", "x": 0.0, "y": 0.0}
        ]);
        let watches: Vec<Watch> = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(watches[0].what, Watched::Property { object: WidgetId(12), property: "left".into() });
        assert_eq!(serde_json::to_value(&watches).unwrap(), json);
        // A stack without any says nothing about them.
        assert!(serde_json::to_value(Stack::new("S")).unwrap().get("watches").is_none());
    }

    #[test]
    fn a_watch_shows_with_its_object_and_goes_with_it() {
        let mut s = Stack::new("S");
        let (first, bg) = (s.cards[0].id, s.backgrounds[0].id);
        let second = s.add_card(None, bg).unwrap();
        let (on_card, shared) = (WidgetId(s.alloc_id()), WidgetId(s.alloc_id()));
        s.widgets_mut(Owner::Card(first)).unwrap().push(Widget::new(on_card, WidgetKind::Field, "A", Rect::ZERO));
        s.widgets_mut(Owner::Background(bg)).unwrap().push(Widget::new(shared, WidgetKind::Field, "B", Rect::ZERO));
        let watch = |what| Watch { what, x: 0.0, y: 0.0, slider: None };
        let property = |object| watch(Watched::Property { object, property: "text".into() });
        s.watches = vec![
            property(on_card),
            property(shared),
            watch(Watched::Expression { text: "1".into(), card: Some(second) }),
            watch(Watched::Global { name: "g".into() }),
        ];
        let on = |card| s.watches.iter().map(|w| w.is_on(&s, card)).collect::<Vec<_>>();
        assert_eq!(on(first), [true, true, false, true]);
        assert_eq!(on(second), [false, true, true, true]);
        s.widgets_mut(Owner::Card(first)).unwrap().clear();
        s.prune_watches();
        assert_eq!(s.watches.len(), 3);
    }
}
