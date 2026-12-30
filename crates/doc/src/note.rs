//! Notes pinned to what is on the cards: what somebody wants changed, said where it is seen. A note stays with its
//! object, wherever that goes, until it is ticked off. Kept with the stack while it is made; an app that is built
//! has none.

use hs_geom::Rect;
use serde::{Deserialize, Serialize};

use crate::{CardId, Owner, Stack, WidgetId};

/// What somebody says about a spot on a card.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    /// Its number: no other note of the stack has it.
    pub n: u32,
    pub card: CardId,
    /// The object it is about; none: the card itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<WidgetId>,
    /// The spot, across and down, as parts of 1 of what it is about.
    pub at: [f64; 2],
    pub text: String,
    /// What an agent said to it instead of doing it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reply: String,
    /// It is done: ticked off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub done: bool,
    /// An agent put it here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_agent: bool,
}

/// `p` as parts of 1 of `r`, and never outside it.
pub fn part_of(r: Rect, p: hs_geom::Point) -> [f64; 2] {
    let part = |v: f64, from: f64, long: f64| if long > 0.0 { ((v - from) / long).clamp(0.0, 1.0) } else { 0.0 };
    // A thousandth is finer than anybody points.
    [part(p.x, r.x0, r.width()), part(p.y, r.y0, r.height())].map(|v| (v * 1000.0).round() / 1000.0)
}

impl Stack {
    pub fn note(&self, n: u32) -> Option<&Note> {
        self.notes.iter().find(|x| x.n == n)
    }

    pub fn note_mut(&mut self, n: u32) -> Option<&mut Note> {
        self.notes.iter_mut().find(|x| x.n == n)
    }

    /// A number no note has, and none that an agent was asked about: its answer would tick off another.
    pub fn next_note(&self) -> u32 {
        let asked = self.asks.iter().flat_map(|a| a.notes.iter().copied());
        self.notes.iter().map(|x| x.n).chain(asked).max().unwrap_or(0) + 1
    }

    /// The notes on `card` that are still to be done, in the order they were written.
    pub fn open_notes(&self, card: CardId) -> impl Iterator<Item = &Note> {
        self.notes.iter().filter(move |x| x.card == card && !x.done)
    }

    /// A note goes with its object to another card, and is gone when its card is. One whose object is gone stays: it
    /// may say what is to be there instead.
    pub fn settle_notes(&mut self) {
        if self.notes.is_empty() {
            return;
        }
        let mut notes = std::mem::take(&mut self.notes);
        for x in &mut notes {
            if let Some((Owner::Card(c), _)) = x.on.and_then(|id| self.find_widget(id)) {
                x.card = c;
            }
        }
        notes.retain(|x| self.card(x.card).is_some());
        self.notes = notes;
    }
}

#[cfg(test)]
mod tests {
    use hs_geom::{Point, Rect};

    use super::{Note, part_of};
    use crate::ask::{Ask, Wish};
    use crate::{CardId, Owner, Stack, Widget, WidgetId, WidgetKind};

    fn note(n: u32, card: CardId, on: Option<WidgetId>) -> Note {
        Note { n, card, on, at: [0.5, 0.0], text: "Too small".into(), reply: String::new(), done: false, by_agent: false }
    }

    #[test]
    fn a_note_goes_with_its_object_and_with_its_card() {
        let mut s = Stack::new("S");
        let empty = serde_json::to_value(&s).unwrap();
        assert!(empty.get("notes").is_none());
        let (first, bg) = (s.cards[0].id, s.backgrounds[0].id);
        let second = s.add_card(None, bg).unwrap();
        let id = WidgetId(s.alloc_id());
        s.widgets_mut(Owner::Card(first)).unwrap().push(Widget::new(id, WidgetKind::Button, "Go", Rect::ZERO));
        s.notes = vec![note(1, first, Some(id)), note(2, first, None), note(3, second, None)];
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["notes"][1], serde_json::json!({"n": 2, "card": first.0, "at": [0.5, 0.0], "text": "Too small"}));
        assert_eq!(serde_json::from_value::<Stack>(json).unwrap(), s);

        let w = s.widgets_mut(Owner::Card(first)).unwrap().remove(0);
        s.settle_notes();
        assert_eq!(s.open_notes(first).map(|x| x.n).collect::<Vec<_>>(), [1, 2], "its object is gone, it is not");
        s.widgets_mut(Owner::Card(second)).unwrap().push(w);
        s.settle_notes();
        s.note_mut(3).unwrap().done = true;
        assert_eq!(s.open_notes(second).map(|x| x.n).collect::<Vec<_>>(), [1]);
        s.cards.remove(0);
        s.settle_notes();
        assert_eq!(s.notes.iter().map(|x| x.n).collect::<Vec<_>>(), [1, 3]);
        s.forget_plans();
        assert!(s.notes.is_empty());
    }

    #[test]
    fn a_number_is_not_used_again_while_an_agent_has_it() {
        let mut s = Stack::new("S");
        assert_eq!(s.next_note(), 1);
        s.notes.push(note(2, s.cards[0].id, None));
        assert_eq!(s.next_note(), 3);
        s.asks.push(Ask { notes: vec![5], ..Ask::new(1, Wish::Notes) });
        assert_eq!(s.next_note(), 6);
    }

    #[test]
    fn a_spot_is_a_part_of_what_it_is_on() {
        let r = Rect::new(10.0, 20.0, 110.0, 60.0);
        assert_eq!(part_of(r, Point::new(35.0, 60.0)), [0.25, 1.0]);
        assert_eq!(part_of(r, Point::new(0.0, 900.0)), [0.0, 1.0]);
        assert_eq!(part_of(Rect::new(5.0, 5.0, 5.0, 25.0), Point::new(9.0, 15.0)), [0.0, 0.5], "a line straight down");
    }
}
