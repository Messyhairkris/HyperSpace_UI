//! Shortcuts a stack hears while another program is in front ([`hs_runtime::shortcut`]): a rule names one, and does what
//! it says when that is pressed, whatever the person is working in.
//!
//! Those are heard that a rule on the card shown names, on its background or on the stack, in Browse mode, and once the
//! person has allowed each of them. Windows is asked for them by name and tells of nothing else. A pressed one goes to
//! the card as a key does: to every object with a rule for it, and then up from the card. A script hears it as well,
//! with `on shortcut which`, but it is a rule that names what is listened for.

use std::collections::{BTreeMap, BTreeSet};

use hs_doc::{Logic, Owner, Stack, Value};
use hs_runtime::shortcut::Shortcut;
use hs_runtime::{Target, same_message};

use crate::calls::{Kind, agreed_shortcut};
use crate::cmd::browse::tell_card;
use crate::cmd::failures::of_the_clock;
use crate::cmd::switch::{running, walk_running};
use crate::programs::Went;
use crate::{Mode, Output, Result, Session};

/// What is heard for an open stack.
#[derive(Default)]
pub struct Shortcuts {
    /// What the host was last asked to hear; none before it was asked.
    asked: Option<Vec<Shortcut>>,
    /// Those of them that cannot be had, and why.
    refused: BTreeMap<Shortcut, String>,
    /// Those the person was told so of, since they began to use the stack.
    told: BTreeSet<Shortcut>,
    /// Pressed, and not told to the card yet.
    ready: Vec<Shortcut>,
}

impl Shortcuts {
    /// Whether any is heard, so that somebody has to look whether it was pressed.
    pub fn any(&self) -> bool {
        self.asked.as_ref().is_some_and(|all| all.len() > self.refused.len())
    }

    /// Why this one is not heard, though it is asked for.
    pub fn trouble(&self, shortcut: Shortcut) -> Option<&str> {
        self.refused.get(&shortcut).map(String::as_str)
    }

    /// Whether this one is heard now.
    pub fn is_heard(&self, shortcut: Shortcut) -> bool {
        self.asked.as_ref().is_some_and(|all| all.contains(&shortcut)) && !self.refused.contains_key(&shortcut)
    }

    /// The host is another: it has not been asked for anything.
    pub(crate) fn begin_again(&mut self) {
        self.asked = None;
        self.refused.clear();
    }
}

/// Those the rules of `logic` name that are switched on.
fn of_rules(logic: &Logic, out: &mut BTreeSet<Shortcut>) {
    let rules = logic.rules.iter().filter(|r| r.enabled && same_message(&r.event, "shortcut"));
    out.extend(rules.filter_map(|r| Shortcut::parse(&r.key).ok()));
}

/// All the stack names, on any card.
pub fn named(stack: &Stack) -> BTreeSet<Shortcut> {
    let mut out = BTreeSet::new();
    of_rules(&stack.logic, &mut out);
    let parts = stack.backgrounds.iter().map(|b| (&b.logic, &b.widgets)).chain(stack.cards.iter().map(|c| (&c.logic, &c.widgets)));
    for (logic, widgets) in parts {
        of_rules(logic, &mut out);
        widgets.iter().for_each(|w| w.walk(&mut |w| of_rules(&w.logic, &mut out)));
    }
    out
}

/// Those that mean something on the card shown.
pub(crate) fn here(s: &Session) -> BTreeSet<Shortcut> {
    let mut out = BTreeSet::new();
    let stack = s.stack();
    let Some(card) = stack.card(s.current) else { return out };
    for owner in [Owner::Background(card.background), Owner::Card(card.id)] {
        walk_running(stack, owner, &mut |w| of_rules(&w.logic, &mut out));
    }
    for page in [Target::Card(card.id), Target::Background(card.background), Target::Stack] {
        if let Some(logic) = running(stack, page) {
            of_rules(logic, &mut out);
        }
    }
    out
}

/// Sees to it that those are heard that mean something now, and looks which were pressed; whether there is one to tell
/// the card. A front end calls this on each frame, by way of [`crate::programs::poll`].
pub(crate) fn poll(s: &mut Session) -> bool {
    let in_use = s.mode == Mode::Browse && !s.finishing && s.may_reach_out().is_ok();
    let wanted: Vec<Shortcut> = if in_use { here(s).into_iter().collect() } else { Vec::new() };
    if !in_use {
        s.shortcuts.told.clear();
        s.shortcuts.ready.clear();
    }
    let (heard, open): (Vec<Shortcut>, Vec<Shortcut>) = wanted.into_iter().partition(|k| s.allowed.contains(&agreed_shortcut(*k)));
    if !open.is_empty() && s.programs.somebody && s.host.can_call() && !s.programs.calls_declined.contains(&Kind::Shortcuts) {
        s.programs.calls_asked.insert(Kind::Shortcuts);
    }
    if s.shortcuts.asked.as_ref().is_none_or(|before| *before != heard) && !(heard.is_empty() && s.shortcuts.asked.is_none()) {
        ask(s, heard);
    }
    if s.shortcuts.any() {
        match s.host.pressed() {
            Ok(all) => {
                // While a dialog waits nobody looks: pressed again and again meanwhile, it is meant once.
                for k in all {
                    if s.shortcuts.is_heard(k) && !s.shortcuts.ready.contains(&k) {
                        s.shortcuts.ready.push(k);
                    }
                }
            }
            Err(e) => {
                let why = e.to_string();
                let all = s.shortcuts.asked.clone().unwrap_or_default();
                s.shortcuts.refused = all.into_iter().map(|k| (k, why.clone())).collect();
                s.say(Output::Failed(why));
            }
        }
    }
    !s.shortcuts.ready.is_empty()
}

/// Has the host hear these and no others, and says once of each that cannot be had why.
fn ask(s: &mut Session, heard: Vec<Shortcut>) {
    let refused = match s.host.hear(&heard) {
        Ok(refused) => refused,
        Err(e) => heard.iter().map(|k| (*k, e.to_string())).collect(),
    };
    let new: Vec<String> = refused.iter().filter(|(k, _)| s.shortcuts.told.insert(*k)).map(|(k, why)| format!("{k} is not heard: {why}")).collect();
    s.shortcuts.refused = refused.into_iter().collect();
    s.shortcuts.asked = Some(heard);
    if !new.is_empty() {
        s.say(Output::Failed(new.join(". ")));
    }
}

/// Tells the card of those that were pressed.
pub(crate) fn listen(s: &mut Session, went: &mut Went) {
    for k in std::mem::take(&mut s.shortcuts.ready) {
        // The one before may have led to a card where this means nothing.
        if s.mode != Mode::Browse || !here(s).contains(&k) {
            continue;
        }
        went.heard += 1;
        s.failures.begin();
        if let Err(e) = s.attempt(|s| press(s, k)) {
            s.note(0, || format!("error: {e}"));
            let e = of_the_clock(s, None, false, e);
            went.failed(&e);
        }
    }
}

/// What pressing it does on the card shown; whether anything took it.
pub(crate) fn press(s: &mut Session, k: Shortcut) -> Result<bool> {
    tell_card(s, "shortcut", &[Value::Text(k.to_string())])
}