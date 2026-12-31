//! Logic cards: the behaviour attached to a widget, card, background or the stack.
//!
//! Three forms live side by side: an event `script` (`on mouseUp ... end mouseUp`), visual
//! [`Rule`]s (an event and a list of [`Action`] blocks, often generated from a plain-English
//! sentence), and reactive `formulas` (`= count * price`) bound to properties.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{CardId, WidgetId};

/// The behaviour attached to one object.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Logic {
    /// Event handlers in the stack's script language.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub script: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<Rule>,
    /// Property name to formula source, e.g. `"text" -> "= count * price"`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub formulas: BTreeMap<String, String>,
    /// Switched off by the person: none of it runs until it is switched on again, nor does the
    /// logic of anything inside (a group's parts, a card's or a background's objects). The stack's
    /// own is the exception: it covers only itself.
    #[serde(skip_serializing_if = "is_false")]
    pub off: bool,
}

impl Logic {
    /// Whether there is nothing to keep: no logic, and not switched off either.
    pub fn is_empty(&self) -> bool {
        self.script.is_empty() && self.rules.is_empty() && self.formulas.is_empty() && !self.off
    }

    /// Whether it has no rule, script or formula, switched off or not.
    pub fn says_nothing(&self) -> bool {
        self.script.trim().is_empty() && self.rules.is_empty() && self.formulas.is_empty()
    }

    /// Calls `object` on every object and `card` on every card its rules name, for logic that goes
    /// to another stack, where ids are others.
    pub fn relink(&mut self, object: &mut impl FnMut(&mut ObjectRef), card: &mut impl FnMut(&mut CardRef)) {
        for action in self.rules.iter_mut().flat_map(|r| r.actions.iter_mut()) {
            match action {
                Action::GoToCard { target } => card(target),
                Action::SetProperty { target, .. } | Action::SetVisible { target, .. } | Action::OpenWindow { window: target, .. } => object(target),
                Action::RunQuery { into: Some(to), .. }
                | Action::HttpRequest { into: Some(to), .. }
                | Action::SendMessage { to: Some(to), .. }
                | Action::Ask { into: Some(to), .. }
                | Action::CloseWindow { window: Some(to) } => {
                    object(to);
                }
                _ => {}
            }
        }
    }
}

/// When `event` reaches the object, run `actions` in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    /// The message name: one the runtime sends (`mouseUp`, `openCard`, `keyDown`, `timer`, `tick`
    /// ...), or any name of the stack's own that a Send message block or a script sends
    /// (`Ball kicked`; a script's `on ballKicked` hears it too).
    pub event: String,
    /// For `keyDown` and `keyUp`: only this key (`Space`, `Left`, `A`); empty: any key. For `programSaid` and
    /// `programDone`: only this connection; empty: any.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key: String,
    /// For `timer`: every this many seconds while the object is in use in Browse mode.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub every: f64,
    /// The plain-English sentence the rule was made from, kept for the inspector and for
    /// regenerating it; empty for rules built block by block.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub english: String,
    /// Only if: the actions run only when this holds - a script expression (`field "Name" is not
    /// empty`) or a formula (`= total > 0`). Empty: always.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub condition: String,
    pub actions: Vec<Action>,
    #[serde(default = "enabled", skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// Written by an agent and not yet approved by the person: it stays switched off until they
    /// read its blocks and switch it on (an agent's proposal never runs by itself).
    #[serde(default, skip_serializing_if = "is_false")]
    pub proposed: bool,
}

impl Default for Rule {
    /// An enabled rule with no event and no actions.
    fn default() -> Rule {
        Rule {
            event: String::new(),
            key: String::new(),
            every: 0.0,
            english: String::new(),
            condition: String::new(),
            actions: Vec::new(),
            enabled: true,
            proposed: false,
        }
    }
}

fn enabled() -> bool {
    true
}

fn is_zero(n: &f64) -> bool {
    *n == 0.0
}

fn is_true(b: &bool) -> bool {
    *b
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// A text that may also be written as a number or as true or false, which it is kept as the words of.
fn text<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    use serde::de::Error;
    match serde_json::Value::deserialize(d)? {
        serde_json::Value::String(t) => Ok(t),
        v @ (serde_json::Value::Bool(_) | serde_json::Value::Number(_)) => Ok(v.to_string()),
        v => Err(D::Error::custom(format!("invalid type: {v}, expected a text, a number, true or false"))),
    }
}

/// Which card an action means.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "card", rename_all = "camelCase")]
pub enum CardRef {
    Next,
    Previous,
    First,
    Last,
    Id { id: CardId },
    Named { name: String },
}

/// Which object an action means.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "object", rename_all = "camelCase")]
pub enum ObjectRef {
    /// The object whose logic is running.
    Me,
    Widget {
        id: WidgetId,
    },
    Named {
        name: String,
    },
}

/// A visual action block. Strings that hold values (`value`, `url`, `body`) may be formulas
/// starting with `=`; the runtime evaluates them when the action runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "camelCase")]
pub enum Action {
    GoToCard {
        target: CardRef,
    },
    SetProperty {
        target: ObjectRef,
        property: String,
        #[serde(deserialize_with = "text")]
        value: String,
    },
    /// Run SQL against the stack's `data.sqlite`; with `into`, put the rows in that widget's
    /// `rows` property.
    #[serde(rename_all = "camelCase")]
    RunQuery {
        sql: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        into: Option<ObjectRef>,
    },
    /// Copy a file (installers); needs the files permission.
    CopyFile {
        from: String,
        to: String,
    },
    /// Extract an archive into a folder (installers); needs the files permission.
    ExtractArchive {
        archive: String,
        to: String,
    },
    /// Needs the network permission; with `into`, put the response body in that widget's `text`.
    #[serde(rename_all = "camelCase")]
    HttpRequest {
        method: String,
        url: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        body: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        into: Option<ObjectRef>,
    },
    PlaySound {
        media: String,
    },
    /// Fetches a data source again now ([`crate::DataSource`]); an empty `source`, every one.
    /// Needs the network permission.
    RefreshData {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        source: String,
    },
    /// A dialog with `text` and an OK button (the script's `answer`); `text` may be a formula.
    ShowMessage {
        text: String,
    },
    /// A dialog that asks for a line of text (the script's `ask`), which goes into an object; `the result` holds it too.
    /// The rest of the rule waits for it, and is not done when the person takes *Cancel*. `question` and `given`, what
    /// stands in the box at first, may be formulas.
    Ask {
        question: String,
        #[serde(default, deserialize_with = "text", skip_serializing_if = "String::is_empty")]
        given: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        into: Option<ObjectRef>,
    },
    /// Shows or hides an object.
    SetVisible {
        target: ObjectRef,
        visible: bool,
    },
    /// Opens a window over the card ([`crate::window`]); with `toggle`, closes it when it is open already.
    OpenWindow {
        window: ObjectRef,
        #[serde(default, skip_serializing_if = "is_false")]
        toggle: bool,
    },
    /// Closes a window; without `window` the one this object is in, or else the front-most.
    CloseWindow {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        window: Option<ObjectRef>,
    },
    /// Sends a message of the stack's own: to one object, or without `to` to everyone on the card
    /// that listens for it. The sender goes on at once. `message` may be a formula.
    SendMessage {
        message: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<ObjectRef>,
    },
    /// The rest of the rule's actions run this many seconds later (a number or a formula), or at
    /// once, without their sounds, dialogs and card changes, when the person leaves the card first.
    /// Everything else goes on meanwhile.
    Wait {
        #[serde(deserialize_with = "text")]
        seconds: String,
    },
    /// The rest of the rule's actions run once `condition`, written as a rule's own is, holds. It is looked at a few
    /// times a second. When the person leaves the card first, they are not run.
    WaitUntil {
        condition: String,
    },
    /// Calls a function by its name with values, which may be formulas: one that asks about other programs
    /// (`isRunning`), one in the stack's file of its own calls ([`crate::Stack::calls`]), or one a script of the stack has.
    /// `the result` is what it gives.
    Call {
        call: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        give: Vec<String>,
    },
    /// Starts a program of the stack's connections ([`crate::Connection`]), by its name there. With `wait` the rest of
    /// the rule runs once it has ended, and `the result` is what it said; otherwise at once.
    StartProgram {
        program: String,
        #[serde(default, skip_serializing_if = "is_false")]
        wait: bool,
    },
    /// Tells a program that runs a line, as if it were typed. `text` may be a formula.
    TellProgram {
        program: String,
        #[serde(deserialize_with = "text")]
        text: String,
    },
    /// Ends a program that runs.
    StopProgram {
        program: String,
    },
    /// Script statements run as if they were a handler's body.
    Script {
        code: String,
    },
}

#[cfg(test)]
mod tests {
    use super::{Action, CardRef, ObjectRef, Rule};

    #[test]
    fn actions_serialise_with_readable_tags() {
        let rule = Rule {
            event: "mouseUp".into(),
            english: "When clicked, go to the next card".into(),
            actions: vec![
                Action::GoToCard { target: CardRef::Next },
                Action::SetProperty { target: ObjectRef::Me, property: "label".into(), value: "= clicks + 1".into() },
            ],
            ..Rule::default()
        };
        let json = serde_json::to_value(&rule).unwrap();
        assert_eq!(json["actions"][0], serde_json::json!({"do": "goToCard", "target": {"card": "next"}}));
        assert_eq!(json["actions"][1]["target"], serde_json::json!({"object": "me"}));
        for left_out in ["enabled", "proposed", "condition", "key", "every"] {
            assert!(json.get(left_out).is_none(), "{left_out}");
        }
        let shown = serde_json::to_value(Action::SetVisible { target: ObjectRef::Named { name: "Spinner".into() }, visible: false }).unwrap();
        assert_eq!(shown, serde_json::json!({"do": "setVisible", "target": {"object": "named", "name": "Spinner"}, "visible": false}));
        assert_eq!(serde_json::from_value::<Rule>(json).unwrap(), rule);
    }

    #[test]
    fn keys_timers_and_messages_read_as_they_are_written() {
        let json = serde_json::json!([
            {"event": "keyDown", "key": "Space", "actions": [{"do": "sendMessage", "message": "Ball kicked"}]},
            {"event": "timer", "every": 2.5, "actions": [{"do": "wait", "seconds": "0.5"}]},
            {"event": "Ball kicked", "actions": [{"do": "sendMessage", "message": "Back", "to": {"object": "named", "name": "Cat"}}]}
        ]);
        let rules: Vec<Rule> = serde_json::from_value(json).unwrap();
        assert_eq!((rules[0].key.as_str(), rules[1].every), ("Space", 2.5));
        assert_eq!(rules[0].actions, vec![Action::SendMessage { message: "Ball kicked".into(), to: None }]);
        assert_eq!(rules[2].actions[0], Action::SendMessage { message: "Back".into(), to: Some(ObjectRef::Named { name: "Cat".into() }) });
        let again = serde_json::to_value(&rules).unwrap();
        assert!(again[0]["actions"][0].get("to").is_none());
        assert_eq!(serde_json::from_value::<Vec<Rule>>(again).unwrap(), rules);
    }
}
