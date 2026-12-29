//! Libraries: another stack's components and tokens, taken into this one and kept up to date.
//!
//! A stack remembers what each part it took was at that time ([`hs_doc::library`]). Set beside the
//! library as it is now, every part is one of a few things ([`State`]): changed in the library,
//! changed here, both, new, gone. [`take()`] brings in the parts it is told to and no others, so what
//! was changed here stays until the person says otherwise.

mod places;
mod prints;
mod take;

pub use places::{found, home, written};
pub use take::{Taking, take};

use std::collections::{BTreeMap, BTreeSet};

use hs_doc::library::{Library, Release, Taken};
use hs_doc::tokens::{Token, TokenValue, Tokens};
use hs_doc::{ComponentId, Stack, TokenId};
use hs_format::StackFile;
use serde::Serialize;

use crate::cmd::changes;
use prints::Side;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Component,
    Token,
}

/// What a part of a library is to a stack that uses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// In the library and never taken.
    New,
    /// Not the same here, and the library's has changed since it was taken.
    Changed,
    Same,
    /// Changed here only: the library's is as it was.
    Yours,
    /// Taken, and deleted here since.
    Deleted,
    /// Taken, and no longer in the library.
    Gone,
}

/// Why taking a part would lose something of this stack's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Own {
    /// It was changed here after it was taken.
    Changed,
    /// It was here before: a token of the same name.
    Before,
    /// It was taken before stacks remembered what they took, so it cannot be told.
    Unknown,
}

/// A component or a token of a library, set beside this stack's.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    /// What commands call it: `component:Button`, `token:color/brand`.
    pub part: String,
    #[serde(skip)]
    pub kind: Kind,
    #[serde(skip)]
    pub name: String,
    pub state: State,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own: Option<Own>,
    /// Its id in the library, here, and here once taken (in [`Comparison::after`]).
    #[serde(skip)]
    pub there: Option<u64>,
    #[serde(skip)]
    pub here: Option<u64>,
    #[serde(skip)]
    pub after: Option<u64>,
    /// How this stack's would change to become the library's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
}

impl Part {
    /// Whether an update brings it in without being told to: it is news, and nothing of this
    /// stack's is lost.
    pub fn is_update(&self) -> bool {
        matches!(self.state, State::New | State::Changed) && self.own.is_none()
    }

    /// Whether it can be taken at all, and taking it would do something.
    pub fn can_take(&self) -> bool {
        !matches!(self.state, State::Same | State::Gone)
    }
}

/// A library set beside a stack that uses it, or might.
#[derive(Clone, Debug)]
pub struct Comparison {
    /// The version last taken from, and the library's now.
    pub had: Option<u32>,
    pub now: Option<u32>,
    /// The library has changed since its version was made.
    pub unnamed: bool,
    /// Something in it is not as it was when this stack last took from it.
    pub news: bool,
    /// The versions made since, the newest first.
    pub releases: Vec<Release>,
    pub parts: Vec<Part>,
    /// This stack with every part taken, to show what each would become: without its data, and with
    /// only those of its pictures and sounds that the library has too, or brings.
    pub after: StackFile,
}

/// The fingerprint of everything `file` has for other stacks.
pub fn mark(file: &StackFile) -> String {
    Side::new(file, None).mark()
}

fn record<'a>(stack: &'a Stack, name: &str) -> Option<&'a Library> {
    stack.libraries.iter().find(|l| l.name == name)
}

/// What is known of the library's part called `name` there, whose id there is `id`: by its name, or
/// when nothing there has the name it was taken by any more, by its id, as it was renamed.
fn taken<'a>(list: &'a [Taken], name: &str, id: u64, there: &BTreeSet<&str>) -> Option<&'a Taken> {
    list.iter().find(|t| t.name == name).or_else(|| list.iter().find(|t| t.from == id && !there.contains(t.name.as_str())))
}

/// What a part is, from its fingerprints there and here and what it was when it was taken.
fn state(theirs: &str, ours: Option<&str>, taken: Option<&Taken>, otherwise: Own) -> (State, Option<Own>) {
    match (ours, taken) {
        (None, None) => (State::New, None),
        (None, Some(_)) => (State::Deleted, None),
        (Some(ours), _) if ours == theirs => (State::Same, None),
        (Some(_), None) => (State::Changed, Some(otherwise)),
        (Some(ours), Some(t)) => {
            let untouched = ours == t.theirs || t.ours.as_deref() == Some(ours);
            match (untouched, theirs == t.theirs) {
                (true, true) => (State::Same, None),
                (true, false) => (State::Changed, None),
                (false, true) => (State::Yours, Some(Own::Changed)),
                (false, false) => (State::Changed, Some(Own::Changed)),
            }
        }
    }
}

/// Every part of the library `lib`, called `name` here, as it is to the stack `ours`; the parts that
/// are gone from it last.
pub fn parts(ours: &StackFile, lib: &StackFile, name: &str) -> Vec<Part> {
    let known = record(&ours.stack, name);
    let (mine, theirs) = (Side::new(ours, known), Side::new(lib, None));
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut add = |kind: Kind, name: &str, there: u64, here: Option<u64>, (state, own): (State, Option<Own>)| {
        let word = if kind == Kind::Component { "component" } else { "token" };
        let part = format!("{word}:{name}");
        out.push(Part { part, kind, name: name.into(), state, own, there: Some(there), here, after: None, details: Vec::new() });
    };

    let names = lib.stack.components.values().map(|c| c.name.as_str()).collect();
    for (id, c) in &lib.stack.components {
        let Some(print) = theirs.component(*id) else { continue };
        let was = known.and_then(|k| taken(&k.components, &c.name, id.0, &names));
        // Taken before stacks remembered: it says which library it is from, and has the name.
        let by_name = || ours.stack.components.iter().find(|(_, o)| o.library.as_deref() == Some(name) && o.name == c.name).map(|(id, _)| id.0);
        let here = match was {
            Some(t) => Some(t.here),
            None => by_name(),
        };
        let print_here = here.and_then(|h| mine.component(ComponentId(h)));
        seen.extend(was.map(|t| (Kind::Component, t.here)));
        add(Kind::Component, &c.name, id.0, here.filter(|_| print_here.is_some()), state(&print, print_here.as_deref(), was, Own::Unknown));
    }

    let names = lib.stack.tokens.tokens.values().map(|t| t.name.as_str()).collect();
    for (id, t) in &lib.stack.tokens.tokens {
        let Some(print) = theirs.token(*id) else { continue };
        let was = known.and_then(|k| taken(&k.tokens, &t.name, id.0, &names));
        let here = match was {
            Some(t) if ours.stack.tokens.tokens.contains_key(&TokenId(t.here)) => Some(t.here),
            _ => ours.stack.tokens.by_name(&t.name).map(|(id, _)| id.0),
        };
        let was = was.filter(|w| here.is_none_or(|h| h == w.here));
        let print_here = here.and_then(|h| mine.token(TokenId(h)));
        seen.extend(was.map(|t| (Kind::Token, t.here)));
        add(Kind::Token, &t.name, id.0, here, state(&print, print_here.as_deref(), was, Own::Before));
    }

    for (kind, word, list) in known.into_iter().flat_map(|k| [(Kind::Component, "component", &k.components), (Kind::Token, "token", &k.tokens)]) {
        for t in list.iter().filter(|t| !seen.contains(&(kind, t.here))) {
            let still = match kind {
                Kind::Component => ours.stack.components.contains_key(&ComponentId(t.here)),
                Kind::Token => ours.stack.tokens.tokens.contains_key(&TokenId(t.here)),
            };
            if still {
                let part = format!("{word}:{}", t.name);
                out.push(Part {
                    part,
                    kind,
                    name: t.name.clone(),
                    state: State::Gone,
                    own: None,
                    there: None,
                    here: Some(t.here),
                    after: None,
                    details: Vec::new(),
                });
            }
        }
    }
    out
}

/// A token's value in words: `#3366ff`, `8`, `color/brand`.
pub fn value_in_words(v: &TokenValue, tokens: &Tokens) -> String {
    match v {
        TokenValue::Color(c) => c.to_hex(),
        TokenValue::Number(n) => n.to_string(),
        TokenValue::Alias { alias } => tokens.tokens.get(alias).map_or_else(|| "a missing token".into(), |t| t.name.clone()),
    }
}

fn token_details(a: Option<(&Token, &Tokens)>, (b, theirs): (&Token, &Tokens)) -> Vec<String> {
    let say = |v: Option<&TokenValue>, tokens: &Tokens| v.map_or_else(|| "none".to_string(), |v| value_in_words(v, tokens));
    let mut modes: Vec<&String> = b.values.keys().collect();
    if let Some((a, _)) = a {
        modes.extend(a.values.keys().filter(|m| !b.values.contains_key(*m)));
    }
    let mut out = Vec::new();
    for m in modes {
        let new = say(b.values.get(m), theirs);
        match a {
            None => out.push(format!("{m}: {new}")),
            Some((a, ours)) => {
                let old = say(a.values.get(m), ours);
                if old != new {
                    out.push(format!("{m}: {old} becomes {new}"));
                }
            }
        }
    }
    out
}

/// Sets the library `lib`, called `name` here, beside the stack `ours`.
pub fn compare(ours: &StackFile, lib: &StackFile, name: &str) -> Comparison {
    let known = record(&ours.stack, name);
    let had = known.and_then(|k| k.version);
    let mark = mark(lib);
    let last = lib.stack.releases.last();
    let mut parts = parts(ours, lib, name);
    let media = ours.media.iter().filter(|(n, _)| lib.media.contains_key(*n)).map(|(n, b)| (n.clone(), b.clone())).collect();
    let mut after = StackFile { stack: ours.stack.clone(), database: None, media };
    take(&mut after, lib, name, |_| true);
    // What each part has become is found by what the stack now knows of the library.
    let became: BTreeMap<(Kind, u64), u64> = record(&after.stack, name)
        .into_iter()
        .flat_map(|k| {
            k.components.iter().map(|t| ((Kind::Component, t.from), t.here)).chain(k.tokens.iter().map(|t| ((Kind::Token, t.from), t.here)))
        })
        .collect();
    for p in parts.iter_mut().filter(|p| p.can_take()) {
        let Some(new) = p.there.and_then(|there| became.get(&(p.kind, there))).copied() else { continue };
        match p.kind {
            Kind::Component => {
                let get = |s: &'_ StackFile, id: u64| {
                    let c = s.stack.components.get(&ComponentId(id))?;
                    Some((c.clone(), s.stack.find_widget(c.main)?.1.clone()))
                };
                if let (Some(mut a), Some(b)) = (p.here.and_then(|h| get(ours, h)), get(&after, new)) {
                    // What a token gives it is the token's to say.
                    hs_doc::tokens::apply(&mut a.1, &after.stack.tokens);
                    p.details = changes::component((&a.0, &a.1), (&b.0, &b.1));
                }
                if p.state == State::New && ours.stack.components.values().any(|c| c.name == p.name) {
                    p.details.push("this stack has another component of that name; it comes beside it".into());
                }
                if p.details.is_empty() && p.here.is_some() {
                    p.details.push("its pictures or sounds".into());
                }
            }
            Kind::Token => {
                let old = p.here.and_then(|h| ours.stack.tokens.tokens.get(&TokenId(h)));
                if let Some(b) = after.stack.tokens.tokens.get(&TokenId(new)) {
                    p.details = token_details(old.map(|a| (a, &ours.stack.tokens)), (b, &after.stack.tokens));
                }
            }
        }
        p.after = Some(new);
    }
    Comparison {
        had,
        now: last.map(|r| r.version),
        unnamed: last.is_some_and(|r| r.mark != mark),
        news: known.is_none_or(|k| k.mark != mark),
        releases: lib.stack.releases.iter().rev().filter(|r| had.is_none_or(|h| r.version > h)).cloned().collect(),
        parts,
        after,
    }
}
