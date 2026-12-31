//! The stack, its backgrounds, cards and card-sorter sections.

use std::collections::{BTreeMap, BTreeSet};

use hs_geom::{Color, Size};
use serde::{Deserialize, Serialize};

use crate::library::{Library, Release};
use crate::source::DataSource;
use crate::tokens::Tokens;
use crate::{BackgroundId, CardId, Logic, Plan, SectionId, Value, Widget, WidgetId};

/// The `stack.json` schema version this build writes.
pub const FORMAT_VERSION: u32 = 1;

/// How the next card replaces the current one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TransitionKind {
    #[default]
    Cut,
    Dissolve,
    PushLeft,
    PushRight,
    PushUp,
    PushDown,
    /// Widgets with the same name on both cards move and resize into place.
    Morph,
}

/// The transition played when a card opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transition {
    pub kind: TransitionKind,
    pub duration_ms: u32,
}

/// A master layout shared by cards (HyperCard's background).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Background {
    pub id: BackgroundId,
    pub name: String,
    pub fill: Color,
    #[serde(default)]
    pub widgets: Vec<Widget>,
    #[serde(default, skip_serializing_if = "Logic::is_empty")]
    pub logic: Logic,
}

/// One screen of the stack.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub id: CardId,
    pub name: String,
    pub background: BackgroundId,
    #[serde(default)]
    pub widgets: Vec<Widget>,
    /// This card's own values for its background's widgets (a background field's text differs from
    /// card to card): widget id, then property name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<WidgetId, BTreeMap<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<Transition>,
    /// HyperCard's marked flag, for "go to next marked card" and the sorter's filter.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub marked: bool,
    #[serde(default, skip_serializing_if = "Logic::is_empty")]
    pub logic: Logic,
    /// What it is for and what should happen there; built apps have none.
    #[serde(default, skip_serializing_if = "Plan::is_empty")]
    pub plan: Plan,
}

/// A named run of cards in the card sorter, from `starts_at` to the next section's start.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub id: SectionId,
    pub name: String,
    pub starts_at: CardId,
}

/// Where a widget lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "layer", content = "id", rename_all = "camelCase")]
pub enum Owner {
    Card(CardId),
    Background(BackgroundId),
}

/// A stack document: the contents of `stack.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stack {
    pub format: u32,
    pub name: String,
    /// Every card's size, in logical pixels.
    pub card_size: Size,
    /// The screen it is made for, once somebody has said (`crate::screen`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<crate::screen::Screen>,
    /// The font of all words that have none of their own; empty: the letters HyperSpace brings along.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub font: String,
    pub backgrounds: Vec<Background>,
    /// Cards in stack order.
    pub cards: Vec<Card>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<Section>,
    #[serde(default, skip_serializing_if = "Logic::is_empty")]
    pub logic: Logic,
    /// Which of the two kinds it is. An ordinary stack plays inside HyperSpace: it can start no program and use no
    /// file, whatever it asks for. One that works with this computer may, once the person has allowed it; its file
    /// has another ending, so that it can be told before it is opened. Only a person changes this.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub works_with_computer: bool,
    /// The programs it may start (`crate::connection`), when it works with this computer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connections: Vec<crate::Connection>,
    /// The file of its own calls, when it works with this computer: functions written in AutoHotkey, that rules and
    /// scripts call by their names. A whole path, or one from the stack's folder; empty: it has none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub calls: String,
    /// What the stack asks to be allowed (`files`, `network`, `database`, `audio`): a request the
    /// person sees when the stack opens, never a grant.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requests: Vec<String>,
    /// The only web hosts the stack may reach (`api.example.com`, or `*.example.com` for its
    /// subdomains); empty means any, once the person allows network access.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<String>,
    /// Design tokens and their modes (`crate::tokens`).
    #[serde(default, skip_serializing_if = "Tokens::is_empty")]
    pub tokens: Tokens,
    /// Components: groups or objects made reusable, by id (`crate::components`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub components: BTreeMap<crate::ComponentId, crate::components::Component>,
    /// Web data that fills tables of the stack's database.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<DataSource>,
    /// Values kept in sight while the stack is being made (`crate::watch`); built apps have none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub watches: Vec<crate::watch::Watch>,
    /// This stack's versions as a library (`crate::library`), the newest last; built apps have none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub releases: Vec<Release>,
    /// The libraries it uses, and what it took from each; built apps have none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub libraries: Vec<Library>,
    /// What was asked of agents about the plan (`crate::ask`); built apps have none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asks: Vec<crate::ask::Ask>,
    /// Notes pinned to what is on the cards (`crate::note`); built apps have none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<crate::Note>,
    /// The next id to hand out; ids are never reused.
    pub next_id: u64,
}

/// Something wrong with a stack's structure, found by [`Stack::problems`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    NoCards,
    MissingBackground { card: CardId, background: BackgroundId },
    DuplicateId(u64),
    IdNotBelowCounter(u64),
    SectionStartMissing { section: SectionId, card: CardId },
    UnsupportedFormat(u32),
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Problem::NoCards => write!(f, "the stack has no cards"),
            Problem::MissingBackground { card, background } => write!(f, "{card} uses {background}, which does not exist"),
            Problem::DuplicateId(id) => write!(f, "id {id} is used more than once"),
            Problem::IdNotBelowCounter(id) => write!(f, "id {id} is not below nextId"),
            Problem::SectionStartMissing { section, card } => write!(f, "{section} starts at {card}, which does not exist"),
            Problem::UnsupportedFormat(v) => write!(f, "format {v} is newer than this build reads ({FORMAT_VERSION})"),
        }
    }
}

impl Stack {
    /// A new stack with one background and one card on it, 800 x 600.
    pub fn new(name: impl Into<String>) -> Stack {
        let mut stack = Stack {
            format: FORMAT_VERSION,
            name: name.into(),
            card_size: Size::new(800.0, 600.0),
            screen: None,
            font: String::new(),
            backgrounds: Vec::new(),
            cards: Vec::new(),
            sections: Vec::new(),
            logic: Logic::default(),
            works_with_computer: false,
            connections: Vec::new(),
            calls: String::new(),
            requests: Vec::new(),
            hosts: Vec::new(),
            tokens: Tokens::default(),
            components: BTreeMap::new(),
            sources: Vec::new(),
            watches: Vec::new(),
            releases: Vec::new(),
            libraries: Vec::new(),
            asks: Vec::new(),
            notes: Vec::new(),
            next_id: 1,
        };
        let bg = BackgroundId(stack.alloc_id());
        stack.backgrounds.push(Background { id: bg, name: "Background 1".into(), fill: Color::WHITE, widgets: Vec::new(), logic: Logic::default() });
        let card = CardId(stack.alloc_id());
        stack.cards.push(Card::new(card, "Card 1", bg));
        stack
    }

    /// A fresh id from the stack's counter.
    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// The connection called `name`, whatever its capitals.
    pub fn connection(&self, name: &str) -> Option<&crate::Connection> {
        self.connections.iter().find(|c| c.name.trim().eq_ignore_ascii_case(name.trim()))
    }

    pub fn card(&self, id: CardId) -> Option<&Card> {
        self.cards.iter().find(|c| c.id == id)
    }

    pub fn card_mut(&mut self, id: CardId) -> Option<&mut Card> {
        self.cards.iter_mut().find(|c| c.id == id)
    }

    /// The card's position in stack order.
    pub fn card_index(&self, id: CardId) -> Option<usize> {
        self.cards.iter().position(|c| c.id == id)
    }

    pub fn background(&self, id: BackgroundId) -> Option<&Background> {
        self.backgrounds.iter().find(|b| b.id == id)
    }

    pub fn background_mut(&mut self, id: BackgroundId) -> Option<&mut Background> {
        self.backgrounds.iter_mut().find(|b| b.id == id)
    }

    /// Adds a card on `background` right after `after` (at the end when `None` or not found) and
    /// returns its id. `None` when the background does not exist.
    pub fn add_card(&mut self, after: Option<CardId>, background: BackgroundId) -> Option<CardId> {
        self.background(background)?;
        let id = CardId(self.alloc_id());
        let name = format!("Card {}", self.cards.len() + 1);
        let at = after.and_then(|a| self.card_index(a)).map_or(self.cards.len(), |i| i + 1);
        self.cards.insert(at, Card::new(id, name, background));
        Some(id)
    }

    /// The top-level widget list of `owner`.
    pub fn widgets(&self, owner: Owner) -> Option<&Vec<Widget>> {
        match owner {
            Owner::Card(id) => self.card(id).map(|c| &c.widgets),
            Owner::Background(id) => self.background(id).map(|b| &b.widgets),
        }
    }

    /// The top-level widget list of `owner`, mutably.
    pub fn widgets_mut(&mut self, owner: Owner) -> Option<&mut Vec<Widget>> {
        match owner {
            Owner::Card(id) => self.card_mut(id).map(|c| &mut c.widgets),
            Owner::Background(id) => self.background_mut(id).map(|b| &mut b.widgets),
        }
    }

    /// Finds a widget anywhere in the stack, with its owner.
    pub fn find_widget(&self, id: WidgetId) -> Option<(Owner, &Widget)> {
        for c in &self.cards {
            if let Some(w) = c.widgets.iter().find_map(|w| w.find(id)) {
                return Some((Owner::Card(c.id), w));
            }
        }
        for b in &self.backgrounds {
            if let Some(w) = b.widgets.iter().find_map(|w| w.find(id)) {
                return Some((Owner::Background(b.id), w));
            }
        }
        None
    }

    /// Finds a widget anywhere in the stack, mutably.
    pub fn find_widget_mut(&mut self, id: WidgetId) -> Option<&mut Widget> {
        for c in &mut self.cards {
            if let Some(w) = c.widgets.iter_mut().find_map(|w| w.find_mut(id)) {
                return Some(w);
            }
        }
        self.backgrounds.iter_mut().find_map(|b| b.widgets.iter_mut().find_map(|w| w.find_mut(id)))
    }

    /// The sibling list that holds widget `id`, and its index in it.
    pub fn locate_widget_mut(&mut self, id: WidgetId) -> Option<(&mut Vec<Widget>, usize)> {
        for c in &mut self.cards {
            if let Some(found) = crate::widget::locate_in(&mut c.widgets, id) {
                return Some(found);
            }
        }
        for b in &mut self.backgrounds {
            if let Some(found) = crate::widget::locate_in(&mut b.widgets, id) {
                return Some(found);
            }
        }
        None
    }

    /// The widget ids from the owner's top-level widget down to `id`.
    pub fn widget_path(&self, owner: Owner, id: WidgetId) -> Option<Vec<WidgetId>> {
        self.widgets(owner)?.iter().find_map(|w| w.path_to(id))
    }

    /// A widget property as `card` shows it: the card's override for a background widget first,
    /// then the widget's own value.
    pub fn widget_value(&self, card: CardId, widget: WidgetId, prop: &str) -> Value {
        let own = self.find_widget(widget).map(|(_, w)| w.prop(prop).clone()).unwrap_or_default();
        self.card(card).and_then(|c| c.overrides.get(&widget)).and_then(|m| m.get(prop)).cloned().unwrap_or(own)
    }

    /// Everything structurally wrong with the stack; empty when it is sound.
    pub fn problems(&self) -> Vec<Problem> {
        let mut out = Vec::new();
        if self.format > FORMAT_VERSION {
            out.push(Problem::UnsupportedFormat(self.format));
        }
        if self.cards.is_empty() {
            out.push(Problem::NoCards);
        }
        let mut seen = BTreeSet::new();
        let mut note = |id: u64, out: &mut Vec<Problem>| {
            if !seen.insert(id) {
                out.push(Problem::DuplicateId(id));
            }
            if id >= self.next_id {
                out.push(Problem::IdNotBelowCounter(id));
            }
        };
        for id in self.tokens.tokens.keys() {
            note(id.0, &mut out);
        }
        for id in self.components.keys() {
            note(id.0, &mut out);
        }
        for b in &self.backgrounds {
            note(b.id.0, &mut out);
            for w in &b.widgets {
                w.walk(&mut |w| note(w.id.0, &mut out));
            }
        }
        for c in &self.cards {
            note(c.id.0, &mut out);
            if self.background(c.background).is_none() {
                out.push(Problem::MissingBackground { card: c.id, background: c.background });
            }
            for w in &c.widgets {
                w.walk(&mut |w| note(w.id.0, &mut out));
            }
        }
        for s in &self.sections {
            note(s.id.0, &mut out);
            if self.card(s.starts_at).is_none() {
                out.push(Problem::SectionStartMissing { section: s.id, card: s.starts_at });
            }
        }
        out
    }
}

impl Card {
    /// An empty card on `background`.
    pub fn new(id: CardId, name: impl Into<String>, background: BackgroundId) -> Card {
        Card {
            id,
            name: name.into(),
            background,
            widgets: Vec::new(),
            overrides: BTreeMap::new(),
            transition: None,
            marked: false,
            logic: Logic::default(),
            plan: Plan::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use hs_geom::Rect;

    use super::{Owner, Problem, Stack};
    use crate::{Value, Widget, WidgetId, WidgetKind};

    fn sample() -> (Stack, WidgetId, WidgetId) {
        let mut s = Stack::new("Sample");
        let card = s.cards[0].id;
        let group = WidgetId(s.alloc_id());
        let button = WidgetId(s.alloc_id());
        let mut g = Widget::new(group, WidgetKind::Group, "Toolbar", Rect::new(0.0, 0.0, 200.0, 40.0));
        g.children.push(Widget::new(button, WidgetKind::Button, "OK", Rect::new(4.0, 4.0, 84.0, 36.0)));
        s.widgets_mut(Owner::Card(card)).unwrap().push(g);
        (s, group, button)
    }

    #[test]
    fn new_stack_is_sound() {
        let s = Stack::new("Empty");
        assert_eq!(s.cards.len(), 1);
        assert_eq!(s.backgrounds.len(), 1);
        assert_eq!(s.problems(), vec![]);
    }

    #[test]
    fn add_card_inserts_after_and_allocates_fresh_ids() {
        let mut s = Stack::new("S");
        let first = s.cards[0].id;
        let bg = s.backgrounds[0].id;
        let c3 = s.add_card(None, bg).unwrap();
        let c2 = s.add_card(Some(first), bg).unwrap();
        assert_eq!(s.cards.iter().map(|c| c.id).collect::<Vec<_>>(), vec![first, c2, c3]);
        assert!(s.add_card(None, crate::BackgroundId(999)).is_none());
        assert_eq!(s.problems(), vec![]);
    }

    #[test]
    fn widget_paths_and_lookup() {
        let (s, group, button) = sample();
        let card = s.cards[0].id;
        assert_eq!(s.widget_path(Owner::Card(card), button), Some(vec![group, button]));
        assert_eq!(s.find_widget(button).map(|(o, w)| (o, w.name.clone())), Some((Owner::Card(card), "OK".into())));
        assert!(s.find_widget(WidgetId(12345)).is_none());
    }

    #[test]
    fn card_overrides_win_for_background_widgets() {
        let mut s = Stack::new("S");
        let bg = s.backgrounds[0].id;
        let card = s.cards[0].id;
        let field = WidgetId(s.alloc_id());
        s.widgets_mut(Owner::Background(bg)).unwrap().push(Widget::new(field, WidgetKind::Field, "Name", Rect::new(0.0, 0.0, 100.0, 20.0)));
        assert_eq!(s.widget_value(card, field, "text"), Value::from(""));
        s.card_mut(card).unwrap().overrides.entry(field).or_default().insert("text".into(), Value::from("Ada"));
        assert_eq!(s.widget_value(card, field, "text"), Value::from("Ada"));
    }

    #[test]
    fn problems_found() {
        let (mut s, _, button) = sample();
        s.cards[0].widgets[0].children.push(Widget::new(button, WidgetKind::Text, "dup", Rect::ZERO));
        s.next_id = 2;
        let card = s.cards[0].id;
        s.cards[0].background = crate::BackgroundId(77);
        let p = s.problems();
        assert!(p.contains(&Problem::DuplicateId(button.0)));
        assert!(p.contains(&Problem::IdNotBelowCounter(button.0)));
        assert!(p.contains(&Problem::MissingBackground { card, background: crate::BackgroundId(77) }));
    }

    #[test]
    fn json_is_deterministic_and_round_trips() {
        let (s, _, _) = sample();
        let a = serde_json::to_string_pretty(&s).unwrap();
        let b = serde_json::to_string_pretty(&s.clone()).unwrap();
        assert_eq!(a, b);
        assert_eq!(serde_json::from_str::<Stack>(&a).unwrap(), s);
    }
}
