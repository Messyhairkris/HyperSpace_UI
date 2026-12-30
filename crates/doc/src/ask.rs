//! What the person asks an agent about the plan, and what comes back: an answer in parts, each of which waits
//! until the person takes it or leaves it. Kept with the stack while it is made; an app that is built has none.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::CardId;

/// What an agent is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Wish {
    /// Read the plan and say what it thinks of it.
    Look,
    /// Fill in what the plan does not say yet.
    Fill,
    /// Make the design of what is planned.
    Design,
    /// The design, and the logic too.
    Build,
    /// Do what the notes pinned to the cards say, and nothing else.
    Notes,
}

impl Wish {
    pub const ALL: [Wish; 5] = [Wish::Look, Wish::Fill, Wish::Design, Wish::Build, Wish::Notes];

    pub fn label(self) -> &'static str {
        match self {
            Wish::Look => "Look it over",
            Wish::Fill => "Fill in what is missing",
            Wish::Design => "Make the design",
            Wish::Build => "Build it",
            Wish::Notes => "Do what my notes say",
        }
    }

    /// Whether an answer to it may have logic in it.
    pub fn has_logic(self) -> bool {
        matches!(self, Wish::Build | Wish::Notes)
    }
}

/// One command of a part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// The command: `widget.add`.
    #[serde(rename = "do")]
    pub cmd: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub with: Value,
    /// What later steps call the thing it makes: `start`, written there as `$start`.
    #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
    pub name: String,
}

/// What became of a part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Fate {
    #[default]
    Waiting,
    Taken,
    Left,
}

/// A part of an answer: something to take or to leave as a whole.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Part {
    pub title: String,
    /// Why, in plain words.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub says: String,
    /// The card it is about: its id, its name, or `$name` for one that another part makes.
    #[serde(skip_serializing_if = "Value::is_null")]
    pub card: Value,
    /// What taking it does. None: a remark.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub run: Vec<Step>,
    /// The notes it is for: taking it ticks them off, or, when it does nothing, puts its words under them.
    #[serde(alias = "note", deserialize_with = "one_or_more", skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<u32>,
    pub fate: Fate,
    /// What its steps made, by the names they gave it, for the parts that go on from there.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub made: BTreeMap<String, Value>,
}

/// Numbers, or one of them by itself.
fn one_or_more<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<u32>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Given {
        One(u32),
        More(Vec<u32>),
    }
    Ok(match Given::deserialize(d)? {
        Given::One(n) => vec![n],
        Given::More(all) => all,
    })
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Answer {
    /// The whole of it in a few words.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub says: String,
    pub parts: Vec<Part>,
}

/// A request that comes after this one, when it is done with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stage {
    pub wish: Wish,
    pub cards: Vec<CardId>,
}

/// So many cards an agent is asked for the logic of at once. Asked about more, some think until they may think no
/// longer and answer nothing.
pub const AT_ONCE: usize = 3;

/// `Build it` for many cards, one after the other: the look of all of them, where most have none yet, and then the
/// logic of a few at a time. One stage, as it was asked, for few cards.
pub fn stages(stack: &crate::Stack, cards: &[CardId]) -> Vec<Stage> {
    let asked: Vec<&crate::Card> = stack.cards.iter().filter(|c| cards.is_empty() || cards.contains(&c.id)).collect();
    if asked.len() <= AT_ONCE {
        return vec![Stage { wish: Wish::Build, cards: cards.to_vec() }];
    }
    let bare = asked.iter().filter(|c| c.widgets.is_empty()).count();
    let look = (bare * 2 > asked.len()).then(|| Stage { wish: Wish::Design, cards: cards.to_vec() });
    let logic = asked.chunks(AT_ONCE).map(|some| Stage { wish: Wish::Build, cards: some.iter().map(|c| c.id).collect() });
    look.into_iter().chain(logic).collect()
}

/// Something asked of an agent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ask {
    pub n: u32,
    pub wish: Wish,
    /// What the person adds in their own words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    /// The cards it is about; none: all of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<CardId>,
    /// The notes it is about, by their numbers ([`Wish::Notes`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<Answer>,
    /// What is asked after it, one after the other ([`stages`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub next: Vec<Stage>,
}

impl Ask {
    /// A request about all cards, without an answer.
    pub fn new(n: u32, wish: Wish) -> Ask {
        Ask { n, wish, words: String::new(), cards: Vec::new(), notes: Vec::new(), answer: None, next: Vec::new() }
    }

    /// How many parts wait for the person.
    pub fn waiting(&self) -> usize {
        self.answer.iter().flat_map(|a| &a.parts).filter(|p| p.fate == Fate::Waiting).count()
    }
}

/// The asks of a stack that goes back to how it was `then`: what was asked and answered since stays, and what
/// was taken since waits again, because it is no longer there.
#[must_use]
pub fn carry(mut now: Vec<Ask>, then: &[Ask]) -> Vec<Ask> {
    for ask in &mut now {
        let Some(answer) = &mut ask.answer else { continue };
        let before = then.iter().find(|a| a.n == ask.n).and_then(|a| a.answer.as_ref());
        for (i, part) in answer.parts.iter_mut().enumerate() {
            let same = before.and_then(|a| a.parts.get(i)).filter(|p| p.run == part.run && p.title == part.title);
            (part.fate, part.made) = same.map_or_else(|| (Fate::Waiting, BTreeMap::new()), |p| (p.fate, p.made.clone()));
        }
    }
    now
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Answer, Ask, Fate, Part, Wish, carry};

    fn ask(n: u32, fates: &[Fate]) -> Ask {
        let part = |(i, f): (usize, &Fate)| Part { title: format!("Part {i}"), fate: *f, ..Part::default() };
        let answer = (!fates.is_empty()).then(|| Answer { says: String::new(), parts: fates.iter().enumerate().map(part).collect() });
        Ask { answer, ..Ask::new(n, Wish::Fill) }
    }

    #[test]
    fn an_answer_is_read_as_an_agent_writes_it() {
        let a: Answer = serde_json::from_value(json!({
            "says": "Two things",
            "parts": [
                {"title": "Begin", "card": "Start", "run": [{"do": "widget.add", "with": {"kind": "text"}, "as": "t"}]},
                {"title": "A thought", "says": "The map could come first"}
            ]
        }))
        .unwrap();
        assert_eq!((a.parts[0].run[0].cmd.as_str(), a.parts[0].run[0].name.as_str(), a.parts[0].fate), ("widget.add", "t", Fate::Waiting));
        assert!(a.parts[1].run.is_empty() && a.parts[1].card.is_null());
        let back = serde_json::to_value(&a).unwrap();
        assert_eq!(back["parts"][0]["run"][0]["do"], json!("widget.add"));
        assert_eq!((back["parts"][1].get("run"), back["parts"][1].get("notes")), (None, None));
        // One note or several, as it comes.
        for (written, read) in [(json!({"note": 3}), vec![3]), (json!({"notes": 3}), vec![3]), (json!({"notes": [3, 4]}), vec![3, 4])] {
            assert_eq!(serde_json::from_value::<Part>(written).unwrap().notes, read);
        }
    }

    #[test]
    fn going_back_keeps_what_was_answered_since_and_puts_back_what_was_taken() {
        use Fate::{Left, Taken, Waiting};
        let fates = |asks: &[Ask]| asks.iter().map(|a| a.answer.iter().flat_map(|a| &a.parts).map(|p| p.fate).collect()).collect::<Vec<Vec<_>>>();
        let now = vec![ask(1, &[Taken, Left, Taken]), ask(2, &[Taken]), ask(3, &[])];
        // Then: the first was answered and one part taken; the second was not answered yet.
        let then = [ask(1, &[Taken, Waiting, Waiting]), ask(2, &[])];
        assert_eq!(fates(&carry(now.clone(), &then)), [vec![Taken, Waiting, Waiting], vec![Waiting], vec![]]);
        assert_eq!(fates(&carry(now, &[])), [vec![Waiting; 3], vec![Waiting], vec![]]);
        assert_eq!(ask(1, &[Taken, Waiting, Left]).waiting(), 1);
    }
}
