//! What is put on a card's sheet while it is planned: boxes for what is not made yet, notes, links and
//! pictures, on the card or beside it; and where a card or a thing leads. None of it is in an app that is built.

use hs_geom::{Point, Rect};
use serde::{Deserialize, Serialize};

use crate::{CardId, Plan, Stack, Transition};

/// A card that something should lead to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lead {
    pub to: CardId,
    /// When it goes there, in plain words, if that is not said yet: `the story is over`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub when: String,
    /// How the card comes in; none: not decided.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<Transition>,
}

/// What something on a sheet is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sketched {
    /// Something that is to be made: a wireframe with a name.
    Box,
    Note,
    /// A web address, and what is to be seen there.
    Link,
    /// One of the stack's pictures, or the part of it that is meant.
    Picture,
}

/// What a box is going to be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Thing {
    #[default]
    Unsure,
    Button,
    Text,
    TextInput,
    Checkbox,
    Toggle,
    Slider,
    List,
    Picture,
    Area,
    /// It opens over the card and closes again.
    Window,
}

impl Thing {
    pub const ALL: [Thing; 11] = [
        Thing::Unsure,
        Thing::Button,
        Thing::Text,
        Thing::TextInput,
        Thing::Checkbox,
        Thing::Toggle,
        Thing::Slider,
        Thing::List,
        Thing::Picture,
        Thing::Area,
        Thing::Window,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Thing::Unsure => "Not sure yet",
            Thing::Button => "Button",
            Thing::Text => "Text",
            Thing::TextInput => "Text input",
            Thing::Checkbox => "Checkbox",
            Thing::Toggle => "Toggle",
            Thing::Slider => "Slider",
            Thing::List => "List",
            Thing::Picture => "Picture",
            Thing::Area => "Area",
            Thing::Window => "Window",
        }
    }
}

/// Something on a sheet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Its number on this sheet.
    pub n: u32,
    pub what: Sketched,
    /// Where it is, in the card's units; it may lie beside the card.
    pub frame: Rect,
    /// What a box is called.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "is_unsure")]
    pub is: Thing,
    /// The words of a note; what is meant by a link or a picture.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub purpose: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub behaviour: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leads: Vec<Lead>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub address: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub media: String,
    /// The part of the picture that is meant: left, top, right and bottom, as parts of 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<[f64; 4]>,
    /// An agent put it here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_agent: bool,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde asks for a reference
fn is_unsure(t: &Thing) -> bool {
    *t == Thing::Unsure
}

impl Item {
    pub fn new(n: u32, what: Sketched, frame: Rect) -> Item {
        Item {
            n,
            what,
            frame,
            name: String::new(),
            is: Thing::Unsure,
            text: String::new(),
            purpose: String::new(),
            behaviour: String::new(),
            leads: Vec::new(),
            address: String::new(),
            media: String::new(),
            crop: None,
            by_agent: false,
        }
    }
}

impl Plan {
    /// The item with the number `n` on this sheet.
    pub fn item(&self, n: u32) -> Option<&Item> {
        self.sheet.iter().find(|i| i.n == n)
    }

    pub fn item_mut(&mut self, n: u32) -> Option<&mut Item> {
        self.sheet.iter_mut().find(|i| i.n == n)
    }

    /// A number no item of this sheet has.
    pub fn next_item(&self) -> u32 {
        self.sheet.iter().map(|i| i.n).max().unwrap_or(0) + 1
    }

    /// The front-most item at `p`.
    pub fn item_at(&self, p: Point) -> Option<&Item> {
        self.sheet.iter().rev().find(|i| i.frame.contains(p))
    }
}

impl Stack {
    /// Calls `f` on every list of leads there is: those of the cards, of what is on them, and of their sheets.
    fn each_leads_mut(&mut self, f: &mut impl FnMut(&mut Vec<Lead>)) {
        for c in &mut self.cards {
            f(&mut c.plan.leads);
            c.plan.sheet.iter_mut().for_each(|i| f(&mut i.leads));
            c.widgets.iter_mut().for_each(|w| w.walk_mut(&mut |w| f(&mut w.plan.leads)));
        }
        for b in &mut self.backgrounds {
            b.widgets.iter_mut().for_each(|w| w.walk_mut(&mut |w| f(&mut w.plan.leads)));
        }
    }

    /// Nothing leads to `card` any more: it is gone.
    pub fn forget_leads_to(&mut self, card: CardId) {
        self.each_leads_mut(&mut |leads| leads.retain(|l| l.to != card));
    }

    /// The media only plans use: what was pinned up to look at while the stack was made.
    pub fn media_of_plans(&self) -> std::collections::BTreeSet<String> {
        self.cards.iter().flat_map(|c| &c.plan.sheet).map(|i| i.media.clone()).filter(|m| !m.is_empty()).collect()
    }
}

#[cfg(test)]
mod tests {
    use hs_geom::{Point, Rect};

    use super::{Item, Lead, Sketched, Thing};
    use crate::{CardId, Stack, Widget, WidgetId, WidgetKind};

    #[test]
    fn a_sheet_is_kept_and_what_is_not_said_is_not_written() {
        let mut s = Stack::new("S");
        let empty = serde_json::to_value(&s).unwrap();
        assert!(empty["cards"][0].get("plan").is_none());
        let plan = &mut s.cards[0].plan;
        assert_eq!(plan.next_item(), 1);
        let mut start = Item::new(1, Sketched::Box, Rect::new(10.0, 10.0, 110.0, 50.0));
        start.name = "Start".into();
        start.is = Thing::Button;
        start.leads.push(Lead { to: CardId(9), when: String::new(), transition: None });
        plan.sheet.push(start);
        plan.sheet.push(Item::new(4, Sketched::Note, Rect::new(50.0, 20.0, 150.0, 60.0)));
        assert_eq!((plan.next_item(), plan.item_at(Point::new(60.0, 30.0)).unwrap().n), (5, 4), "the front-most");
        assert_eq!(plan.item_at(Point::new(20.0, 20.0)).unwrap().n, 1);
        assert!(plan.item_at(Point::new(500.0, 20.0)).is_none());
        let json = serde_json::to_value(&s).unwrap();
        let first = &json["cards"][0]["plan"]["sheet"][0];
        assert_eq!(
            (first["is"].as_str(), first["what"].as_str(), first.get("text"), first.get("byAgent")),
            (Some("button"), Some("box"), None, None)
        );
        assert_eq!(serde_json::from_value::<Stack>(json).unwrap(), s);
        assert!(s.is_planned(s.cards[0].id));
        s.forget_plans();
        assert_eq!(serde_json::to_value(&s).unwrap(), empty);
    }

    #[test]
    fn a_card_that_is_gone_is_led_to_by_nothing() {
        let mut s = Stack::new("S");
        let id = WidgetId(s.alloc_id());
        let lead = |to: u64| Lead { to: CardId(to), when: String::new(), transition: None };
        let mut w = Widget::new(id, WidgetKind::Button, "Go", Rect::new(0.0, 0.0, 10.0, 10.0));
        w.plan.leads = vec![lead(7), lead(8)];
        let card = &mut s.cards[0];
        card.widgets.push(w);
        card.plan.leads.push(lead(7));
        let mut item = Item::new(1, Sketched::Box, Rect::ZERO);
        item.leads = vec![lead(8), lead(7)];
        item.media = "sea.png".into();
        card.plan.sheet.push(item);
        s.forget_leads_to(CardId(7));
        let card = &s.cards[0];
        assert_eq!(
            (card.plan.leads.len(), card.widgets[0].plan.leads.as_slice(), card.plan.sheet[0].leads.as_slice()),
            (0, &[lead(8)][..], &[lead(8)][..])
        );
        assert_eq!(s.media_of_plans().into_iter().collect::<Vec<_>>(), ["sea.png"]);
    }
}
