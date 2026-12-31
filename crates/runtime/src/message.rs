//! The message hierarchy.

use hs_doc::{BackgroundId, CardId, Owner, Stack, WidgetId};

/// An object that can receive a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Widget(WidgetId),
    Card(CardId),
    Background(BackgroundId),
    Stack,
}

/// The messages the runtime sends by itself; any other name is one of the stack's own.
pub const EVENTS: [&str; 17] = [
    "mouseUp",
    "mouseDown",
    "change",
    "keyDown",
    "keyUp",
    "shortcut",
    "timer",
    "openCard",
    "closeCard",
    "openWindow",
    "closeWindow",
    "startUp",
    "dataChanged",
    "programSaid",
    "programDone",
    "error",
    "tick",
];

/// Whether a handler or rule named `a` takes the message `b`. Capitals and spaces do not count, so
/// a script's `on ballKicked` hears the message "Ball kicked"; `cardOpen` and `cardClose` stand for
/// HyperCard's `openCard` and `closeCard`.
pub fn same_message(a: &str, b: &str) -> bool {
    fn canon(m: &str) -> String {
        let m: String = m.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect();
        match m.as_str() {
            "cardopen" => "opencard".into(),
            "cardclose" => "closecard".into(),
            _ => m,
        }
    }
    canon(a) == canon(b)
}

/// Whether `name` is a message the runtime sends by itself ([`EVENTS`]).
pub fn is_event(name: &str) -> bool {
    EVENTS.iter().any(|e| same_message(e, name))
}

/// Whether `message` is about a key, so a rule for it may name the key it wants.
pub fn is_key_message(message: &str) -> bool {
    same_message(message, "keyDown") || same_message(message, "keyUp")
}

/// Whether `message` is about a program, so a rule for it may name the connection it wants.
pub fn is_program_message(message: &str) -> bool {
    same_message(message, "programSaid") || same_message(message, "programDone")
}

/// A key's name as it is compared: `Left`, `left arrow` and `the Left Arrow key` are one key, as
/// are `Escape` and `Esc`, `Enter` and `Return`, `Plus` and `+`.
pub fn key_name(key: &str) -> String {
    if key == " " {
        return "space".into();
    }
    let k = key.to_lowercase();
    let words: Vec<&str> = k.split_whitespace().filter(|w| !matches!(*w, "the" | "arrow" | "key" | "bar")).collect();
    let k = words.concat();
    let k = k.strip_prefix("arrow").filter(|rest| !rest.is_empty()).unwrap_or(&k);
    match k {
        "spacebar" => "space",
        "return" => "enter",
        "esc" => "escape",
        "del" => "delete",
        "pgup" => "pageup",
        "pgdn" | "pgdown" => "pagedown",
        "+" => "plus",
        "-" => "minus",
        "," => "comma",
        "." => "period",
        "/" => "slash",
        "=" => "equals",
        other => other,
    }
    .into()
}

/// The keys a person is offered by name, as [`key_name`] takes them.
pub const KEYS: [&str; 51] = [
    "Space",
    "Left",
    "Right",
    "Up",
    "Down",
    "Enter",
    "Escape",
    "Tab",
    "Backspace",
    "Delete",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Plus",
    "A",
    "B",
    "C",
    "D",
    "E",
    "F",
    "G",
    "H",
    "I",
    "J",
    "K",
    "L",
    "M",
    "N",
    "O",
    "P",
    "Q",
    "R",
    "S",
    "T",
    "U",
    "V",
    "W",
    "X",
    "Y",
    "Z",
    "0",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
];

/// Whether `key` is one of [`KEYS`], however it is written.
pub fn is_key(key: &str) -> bool {
    let k = key_name(key);
    KEYS.iter().any(|known| known.eq_ignore_ascii_case(&k))
}

/// The objects a message sent to `target` visits, in order, while `current_card` is shown.
///
/// A widget's message goes to the widget, then to each enclosing group or frame from the inside
/// out, then to the current card, its background and the stack. A background widget's message
/// also passes through the current card, as in HyperCard. A card's message starts at the card.
/// An unknown target, or a card that does not exist, gives just `[Stack]`.
pub fn message_path(stack: &Stack, current_card: CardId, target: Target) -> Vec<Target> {
    let Some(card) = stack.card(current_card) else { return vec![Target::Stack] };
    let tail = [Target::Card(card.id), Target::Background(card.background), Target::Stack];
    match target {
        Target::Widget(id) => {
            let owner = stack.find_widget(id).map(|(o, _)| o);
            let path = owner.and_then(|o| stack.widget_path(o, id));
            match (owner, path) {
                (Some(Owner::Card(c)), Some(_)) if c != card.id => vec![Target::Stack],
                (Some(_), Some(ids)) => ids.into_iter().rev().map(Target::Widget).chain(tail).collect(),
                _ => vec![Target::Stack],
            }
        }
        Target::Card(c) if c == card.id => tail.to_vec(),
        Target::Card(_) => vec![Target::Stack],
        Target::Background(b) => vec![Target::Background(b), Target::Stack],
        Target::Stack => vec![Target::Stack],
    }
}

#[cfg(test)]
mod tests {
    use hs_doc::{Owner, Rect, Stack, Widget, WidgetId, WidgetKind};

    use super::{Target, message_path};

    #[test]
    fn card_open_is_open_card() {
        assert!(super::same_message("cardOpen", "openCard"));
        assert!(super::same_message("MOUSEUP", "mouseUp"));
        assert!(super::same_message("cardClose", "closecard"));
        assert!(!super::same_message("cardOpen", "closeCard"));
    }

    #[test]
    fn a_stacks_own_messages_ignore_capitals_and_spaces() {
        assert!(super::same_message("Ball kicked", "ballKicked"));
        assert!(super::same_message(" Überraschung ", "überraschung"));
        assert!(!super::same_message("Ball kicked", "Ball kick"));
        assert!(super::is_event("KeyDown") && super::is_event("cardOpen") && !super::is_event("Ball kicked"));
        assert!(super::is_key_message("keyup") && !super::is_key_message("mouseUp"));
    }

    #[test]
    fn keys_answer_to_their_usual_names() {
        for (said, key) in [
            ("Left", "left"),
            ("left arrow", "left"),
            ("the Left Arrow key", "left"),
            ("ArrowLeft", "left"),
            (" ", "space"),
            ("Space bar", "space"),
            ("Return", "enter"),
            ("Esc", "escape"),
            ("+", "plus"),
            ("A", "a"),
            ("the a key", "a"),
        ] {
            assert_eq!(super::key_name(said), key, "{said}");
            assert!(super::is_key(said), "{said}");
        }
        assert!(!super::is_key("Ball") && !super::is_key(""));
    }

    #[test]
    fn widget_in_group_bubbles_to_stack() {
        let mut s = Stack::new("S");
        let card = s.cards[0].id;
        let bg = s.backgrounds[0].id;
        let (g, b) = (WidgetId(s.alloc_id()), WidgetId(s.alloc_id()));
        let mut group = Widget::new(g, WidgetKind::Group, "G", Rect::ZERO);
        group.children.push(Widget::new(b, WidgetKind::Button, "B", Rect::ZERO));
        s.widgets_mut(Owner::Card(card)).unwrap().push(group);
        assert_eq!(
            message_path(&s, card, Target::Widget(b)),
            vec![Target::Widget(b), Target::Widget(g), Target::Card(card), Target::Background(bg), Target::Stack]
        );
        assert_eq!(message_path(&s, card, Target::Card(card)), vec![Target::Card(card), Target::Background(bg), Target::Stack]);
    }

    #[test]
    fn background_widget_passes_through_current_card() {
        let mut s = Stack::new("S");
        let bg = s.backgrounds[0].id;
        let second = s.add_card(None, bg).unwrap();
        let f = WidgetId(s.alloc_id());
        s.widgets_mut(Owner::Background(bg)).unwrap().push(Widget::new(f, WidgetKind::Field, "F", Rect::ZERO));
        assert_eq!(message_path(&s, second, Target::Widget(f)), vec![Target::Widget(f), Target::Card(second), Target::Background(bg), Target::Stack]);
    }

    #[test]
    fn unknown_or_offscreen_targets_reach_only_the_stack() {
        let mut s = Stack::new("S");
        let bg = s.backgrounds[0].id;
        let first = s.cards[0].id;
        let second = s.add_card(None, bg).unwrap();
        let b = WidgetId(s.alloc_id());
        s.widgets_mut(Owner::Card(first)).unwrap().push(Widget::new(b, WidgetKind::Button, "B", Rect::ZERO));
        assert_eq!(message_path(&s, second, Target::Widget(b)), vec![Target::Stack]);
        assert_eq!(message_path(&s, first, Target::Widget(WidgetId(999))), vec![Target::Stack]);
    }
}
