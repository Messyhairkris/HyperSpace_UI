//! Time in Browse mode: rules that run every so many seconds (`timer`), and the rest of a rule or
//! script that came to a Wait, or to a question it asks the person.
//!
//! Nothing here sleeps or holds a thread. A wait parks what is left ([`Later`]) with the time it is
//! due on [`Session::clock`]; a timer keeps when it next runs. The front end moves the clock on each
//! frame, asks [`next_due`] how long there is to sleep, and runs `browse.clock` when something is
//! due. `browse.clock {dt}` does the same without a front end (agents, tests): it lets `dt` seconds
//! pass, running everything due on the way at its time.
//!
//! A wait belongs to the card it started on. When the person leaves that card, goes to Edit mode or
//! closes the app first, what was left is done at once ([`finish`]), so that a rule such as "hide
//! me, wait 2 seconds, show me" never stops half way and leaves the object hidden. What was only to
//! be seen or heard later is left out: sounds, dialogs and going to another card; a loop with no
//! end stops. What waits for an answer to a question ([`Question`]) is not done without one: it is dropped, and so is
//! what waits until something is so.
//! Timers of the card and its objects start afresh when it opens; those of a background
//! or the stack run on from card to card. Like ticks, none of this makes undo steps; each timer or
//! wait that fails is put back on its own.

use hs_doc::{Action, CardId, Logic, ObjectRef, Owner, Stack, Value, WidgetId};
use hs_runtime::{Target, same_message};
use serde_json::{Value as Json, json};

use super::CommandSpec;
use super::browse::{object_of, run_actions, run_rule, set_property};
use super::failures::of_the_clock;
use super::params::{opt_bool, opt_f64};
use super::switch::{is_silent, running, walk_running};
use super::tries::Place;
use crate::{EngineError, Mode, Result, Session, spec};

/// The shortest wait and the fastest timer: one frame.
const SHORTEST: f64 = 1.0 / 60.0;
/// The longest, a day.
const LONGEST: f64 = 86_400.0;
/// Most rules and scripts that may be waiting at once.
const MOST_WAITING: usize = 1000;
/// Most timers and waits one `browse.clock` runs.
const MOST_RUNS: usize = 10_000;
/// Something due at most this long ago runs as if on time, so timers do not drift by a frame each
/// time round. Later than that (the window was not drawn) the missed time is not caught up on.
const ON_TIME: f64 = 0.1;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "browse.clock",
            "Let time pass",
            "{dt?: seconds} (Browse mode: runs the `timer` rules and the waits that are due; with dt, lets that much time pass first, running each thing at its time; returns {ran, errors: [message], told: [message] of failures the stack's own error rule dealt with, next: seconds until something is due, or null}; not an undo step)",
            false,
            clock
        ),
        spec!(
            "browse.reply",
            "Answer a question",
            "{text?: what the person types, or which of the choices they take; cancel?: true} (to the question a script or rule asks and waits with, as `asks` in session.commands' browse results says; without text what stands in the box already; returns {errors: [message], told: [message], asks: the next question or null}; not an undo step)",
            false,
            reply
        ),
    ]
}

/// What a dialog asks the person, while a script or a rule waits for it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Question {
    pub text: String,
    /// What stands in the box at first.
    pub given: String,
    /// To choose from, in place of a box to type in.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
}

impl Question {
    /// The answer where there is nobody to ask: while a stack is edited.
    pub(crate) fn unasked(&self) -> Value {
        Value::Text(self.choices.first().unwrap_or(&self.given).clone())
    }
}

/// The question that waits for the person, the oldest first.
pub fn question(s: &Session) -> Option<&Question> {
    s.waiting.iter().find_map(|w| w.question.as_ref())
}

/// A rule or script that came to a Wait, and how long it waits.
#[derive(Clone, Debug, Default)]
pub(crate) struct Pause {
    pub seconds: f64,
    /// The connection whose program it waits for, when it waits for its end and not for a time.
    pub program: Option<String>,
    /// What it asks, when it waits for an answer and not for a time.
    pub question: Option<Question>,
    /// It looks again and again whether something is so.
    pub until: bool,
    /// Where the answer goes, when a rule's block asks.
    pub into: Option<ObjectRef>,
    /// The script that waits, if it was a script that did.
    pub script: Option<crate::script::Frame>,
}

/// What is left to run after a wait.
#[derive(Clone, Debug)]
pub(crate) struct Later {
    /// When, or never by itself: when it waits for an answer or a program.
    due: f64,
    program: Option<String>,
    question: Option<Question>,
    until: bool,
    into: Option<ObjectRef>,
    card: CardId,
    me: Option<WidgetId>,
    script: Option<crate::script::Frame>,
    actions: Vec<Action>,
    /// Where `actions` come from, when they are a rule's.
    pub(crate) place: Option<Place>,
    /// An error rule left this, so what fails in it is not told again.
    after_error: bool,
}

/// A `timer` rule in use: whose, which, how often, and when it next runs.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Timer {
    of: Target,
    rule: usize,
    every: f64,
    next: f64,
}

/// A Wait's length: a number of seconds, kept within [`SHORTEST`] and [`LONGEST`].
pub(crate) fn seconds_of(v: &Value) -> Result<f64> {
    match v.as_number() {
        Some(n) if n.is_finite() => Ok(n.clamp(SHORTEST, LONGEST)),
        _ => Err(EngineError::Refused(format!("a wait needs a number, not \"{}\"", v.as_text()))),
    }
}

/// Keeps what is left after a wait - the script's, then `rest` - until it is due.
pub(crate) fn park(s: &mut Session, pause: Pause, me: Option<WidgetId>, rest: &[Action], place: Option<Place>) -> Result<()> {
    // Somebody who has gone is not asked any more, and what needs the answer is not done.
    let asks_or_waits = pause.question.is_some() || pause.program.is_some();
    if (pause.script.is_none() && rest.is_empty() && !asks_or_waits) || (asks_or_waits && s.finishing) {
        return Ok(());
    }
    if s.waiting.len() >= MOST_WAITING {
        return Err(EngineError::Refused(format!("more than {MOST_WAITING} rules are waiting at once")));
    }
    // One that looks again and again has said so once.
    if !pause.until {
        s.note(1, || match (&pause.question, &pause.program) {
            (Some(q), _) => format!("asks: {}", q.text),
            (_, Some(p)) => format!("waits until \"{p}\" has ended"),
            _ => format!("waits {} s", (pause.seconds * 100.0).round() / 100.0),
        });
    }
    let due = if asks_or_waits { f64::INFINITY } else { s.clock + pause.seconds };
    let after_error = s.failures.telling;
    let (question, into, program, until) = (pause.question, pause.into, pause.program, pause.until);
    s.waiting.push(Later {
        due,
        program,
        question,
        until,
        into,
        card: s.current,
        me,
        script: pause.script,
        actions: rest.to_vec(),
        place,
        after_error,
    });
    Ok(())
}

/// Whether a wait takes time now: in Browse mode or in something being tried, and not while what
/// was left is finished.
pub(crate) fn runs(s: &Session) -> bool {
    (s.mode == Mode::Browse || s.trying) && !s.finishing
}

impl Later {
    /// Whose logic it is.
    fn whose(&self) -> Option<Target> {
        self.place.map(|p| p.of).or(self.script.as_ref().map(|f| f.target())).or(self.me.map(Target::Widget))
    }
}

/// Does at once what still waits, in the order it was due; see the module documentation.
pub(crate) fn finish(s: &mut Session) {
    finish_those(s, |_, _| true);
}

/// [`finish`] for what was begun by logic that is now switched off.
pub(crate) fn finish_switched_off(s: &mut Session) {
    finish_those(s, |stack, of| of.is_some_and(|t| is_silent(stack, t)));
}

fn finish_those(s: &mut Session, which: impl Fn(&Stack, Option<Target>) -> bool) {
    if s.finishing {
        return;
    }
    let (mut left, stay): (Vec<Later>, Vec<Later>) = std::mem::take(&mut s.waiting).into_iter().partition(|w| which(s.stack(), w.whose()));
    s.waiting = stay;
    let all = left.len();
    left.retain(|w| w.question.is_none() && w.program.is_none() && !w.until);
    if left.len() < all {
        s.note(0, || "nobody waits any more: what waited for an answer, for a program, or until something was so, is not done".to_string());
    }
    if left.is_empty() {
        return;
    }
    left.sort_by(|a, b| a.due.total_cmp(&b.due));
    s.note(0, || format!("not waiting any longer: {} finished at once", left.len()));
    s.finishing = true;
    for later in left {
        if let Err(e) = s.attempt(|s| go_on(s, later)) {
            s.note(0, || format!("error: {e}"));
        }
    }
    s.finishing = false;
}

/// Does at once what still waits, as leaving the card does: for a front end about to close.
pub fn finish_waits(s: &mut Session) {
    finish(s);
}

/// The stack as it will be when nothing waits any longer, for a copy kept while something does;
/// `None` when nothing waits. The session itself goes on as it was. Nothing outside the stack is
/// touched: a wait that would do so is left out of the copy.
pub fn settled(s: &mut Session) -> Option<hs_format::StackFile> {
    if s.waiting.is_empty() {
        return None;
    }
    let host = std::mem::replace(&mut s.host, Box::new(hs_runtime::DenyAll));
    let was = (s.waiting.clone(), s.globals.clone(), s.sources.clone(), s.output.len(), s.dirty, s.tracing);
    let (ran, outside) = (s.ran.clone(), s.outside.clone());
    let stack = s.file.stack.clone();
    s.tracing = false;
    finish(s);
    let stack = std::mem::replace(&mut s.file.stack, stack);
    s.host = host;
    s.output.truncate(was.3);
    (s.ran, s.outside) = (ran, outside);
    (s.waiting, s.globals, s.sources, s.dirty, s.tracing) = (was.0, was.1, was.2, was.4, was.5);
    Some(hs_format::StackFile { stack, ..s.file.clone() })
}

/// Forgets every timer and wait (the mode changed).
pub(crate) fn stop(s: &mut Session) {
    s.waiting.clear();
    s.timers.clear();
    s.clock = 0.0;
    s.failures.stop();
    s.trying = false;
    s.keys.clear();
}

/// The `timer` rules of the card shown, its objects, its background and the stack.
fn timers_here(s: &Session) -> Vec<(Target, usize, f64)> {
    let st = s.stack();
    let mut out = Vec::new();
    let mut add = |of: Target, l: Option<&Logic>| {
        for (i, r) in l.into_iter().flat_map(|l| &l.rules).enumerate() {
            if r.enabled && r.every > 0.0 && same_message(&r.event, "timer") {
                out.push((of, i, r.every.clamp(SHORTEST, LONGEST)));
            }
        }
    };
    let Some(card) = st.card(s.current) else { return Vec::new() };
    for owner in [Owner::Background(card.background), Owner::Card(card.id)] {
        walk_running(st, owner, &mut |w| add(Target::Widget(w.id), Some(&w.logic)));
    }
    for page in [Target::Card(card.id), Target::Background(card.background), Target::Stack] {
        add(page, running(st, page));
    }
    out
}

/// Starts the timers that came into use and forgets those no longer in use.
fn sync(s: &mut Session) {
    if s.mode != Mode::Browse {
        // Something tried while editing: only its waits run, no timers.
        return if s.is_trying() { s.timers.clear() } else { stop(s) };
    }
    let here = timers_here(s);
    if here.is_empty() && s.timers.is_empty() {
        return;
    }
    let (old, clock) = (std::mem::take(&mut s.timers), s.clock);
    s.timers = here
        .into_iter()
        .map(|(of, rule, every)| {
            let known = old.iter().find(|t| t.of == of && t.rule == rule && t.every == every);
            known.cloned().unwrap_or(Timer { of, rule, every, next: clock + every })
        })
        .collect();
}

fn due(s: &Session) -> Option<f64> {
    s.timers.iter().map(|t| t.next).chain(s.waiting.iter().map(|w| w.due)).filter(|d| d.is_finite()).reduce(f64::min)
}

/// Seconds until a timer or a wait is due (0 or less: now); `None` when nothing is running. The
/// front end asks each frame, after moving [`Session::clock`] on.
pub fn next_due(s: &mut Session) -> Option<f64> {
    sync(s);
    due(s).map(|d| d - s.clock)
}

/// Runs the timer or wait due first, at or before `end`. `None` when there is none; otherwise
/// whether it worked, an error having been told to the stack when it can be.
fn run_next(s: &mut Session, end: f64, every_one: bool) -> Option<Result<()>> {
    s.failures.begin();
    let at = due(s).filter(|d| *d <= end)?;
    // What it starts in turn counts from when it was due, unless that is long gone.
    let now = if every_one || end - at <= ON_TIME { at } else { end };
    s.clock = now;
    if let Some(t) = s.timers.iter_mut().find(|t| t.next <= at) {
        t.next = now + t.every;
        let (of, rule) = (t.of, t.rule);
        let what = format!("timer {of:?} {rule}");
        return Some(match s.attempt(|s| run_rule(s, of, rule, "timer")) {
            Ok(()) => {
                s.failures.worked(&what);
                Ok(())
            }
            Err(e) => {
                s.note(0, || format!("error: {e}"));
                Err(of_the_clock(s, Some(&what), false, e))
            }
        });
    }
    let i = s.waiting.iter().position(|w| w.due <= at)?;
    let later = s.waiting.remove(i);
    let hushed = later.after_error;
    s.failures.telling = hushed;
    let result = s.attempt(|s| go_on(s, later));
    s.failures.telling = false;
    Some(result.map_err(|e| {
        s.note(0, || format!("error: {e}"));
        of_the_clock(s, None, hushed, e)
    }))
}

/// Runs what was left after a wait.
fn go_on(s: &mut Session, later: Later) -> Result<()> {
    if later.card != s.current {
        return Ok(());
    }
    let whose = later.whose();
    let result = the_rest(s, later);
    if let (Err(_), Some(of)) = (&result, whose) {
        s.failures.mark(of);
    }
    result
}

fn the_rest(s: &mut Session, later: Later) -> Result<()> {
    if let Some(script) = later.script {
        if !later.until {
            s.note(0, || "after the wait: the rest of the script".to_string());
        }
        if let Some(pause) = crate::script::resume(s, script)? {
            return park(s, pause, later.me, &later.actions, later.place);
        }
    }
    if !later.actions.is_empty() {
        s.note(0, || "after the wait:".to_string());
    }
    run_actions(s, later.me, &later.actions, 0, later.place)
}

/// What an agent is told of a question that waits.
pub(crate) fn asks(s: &Session) -> Json {
    question(s).map_or(Json::Null, |q| json!(q))
}

/// The person's answer to the oldest question: what waited for it goes on.
fn reply(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "browse.reply";
    let at = s.waiting.iter().position(|w| w.question.is_some()).ok_or_else(|| EngineError::Refused("nothing is asked just now".into()))?;
    if opt_bool(ID, p, "cancel")?.unwrap_or(false) {
        s.waiting.remove(at);
        s.note(0, || "cancelled: what waited for the answer is not done".to_string());
        return Ok(json!({"errors": [], "told": [], "asks": asks(s)}));
    }
    let asked = s.waiting[at].question.clone();
    let (given, choices) = asked.map(|q| (q.given, q.choices)).unwrap_or_default();
    let typed = match &p["text"] {
        Json::Null => given,
        Json::String(t) => t.clone(),
        v => v.to_string(),
    };
    let text = match choices.iter().find(|c| c.eq_ignore_ascii_case(typed.trim())) {
        Some(choice) => choice.clone(),
        None if choices.is_empty() => typed,
        None => return Err(EngineError::BadParams { cmd: ID, msg: format!("`text` is one of {}", choices.join(", ")) }),
    };
    let later = s.waiting.remove(at);
    let (mut errors, mut told) = (Vec::new(), Vec::new());
    if let Err(e) = go_on_with(s, later, Ok(text)) {
        if e.was_told() { &mut told } else { &mut errors }.push(e.to_string());
    }
    crate::script::recalculate(s);
    sync(s);
    Ok(json!({"errors": errors, "told": told, "asks": asks(s)}))
}

/// What waited goes on with what it waited for, or fails with why there is none; an error has been told to the
/// stack when it can be.
fn go_on_with(s: &mut Session, mut later: Later, answer: std::result::Result<String, String>) -> Result<()> {
    s.failures.begin();
    let hushed = later.after_error;
    s.failures.telling = hushed;
    let result = match answer {
        Ok(text) => s.attempt(|s| {
            let answer = Value::Text(text);
            s.result = answer.clone();
            if let Some(script) = &mut later.script {
                script.is_told(answer.clone());
            }
            if let Some(of) = later.into.take() {
                let id = object_of(s, later.me, &of)?;
                set_property(s, id, "text", answer)?;
            }
            go_on(s, later)
        }),
        Err(why) => {
            if let Some(of) = later.whose() {
                s.failures.mark(of);
            }
            Err(EngineError::Refused(why))
        }
    };
    s.failures.telling = false;
    result.map_err(|e| {
        s.note(0, || format!("error: {e}"));
        of_the_clock(s, None, hushed, e)
    })
}

/// Takes out what waits for the program of the connection `name`.
fn waiting_for(s: &mut Session, name: &str) -> Vec<Later> {
    let (those, rest) = std::mem::take(&mut s.waiting).into_iter().partition(|w| w.program.as_deref() == Some(name));
    s.waiting = rest;
    those
}

/// The program of the connection `name` has ended: what waited for it goes on with what it said, or fails with why.
/// Whether anything did wait.
pub(crate) fn go_on_after(s: &mut Session, name: &str, said: &std::result::Result<String, String>, went: &mut crate::programs::Went) -> bool {
    let those = waiting_for(s, name);
    let any = !those.is_empty();
    for later in those {
        if let Err(e) = go_on_with(s, later, said.clone()) {
            went.failed(&e);
        }
    }
    any
}

/// The program of the connection `name` was made to end: what waited for it is not done.
pub(crate) fn nobody_ends(s: &mut Session, name: &str) -> bool {
    let any = !waiting_for(s, name).is_empty();
    if any {
        s.note(0, || format!("\"{name}\" was stopped: what waited for its end is not done"));
    }
    any
}

fn clock(s: &mut Session, p: &Json) -> Result<Json> {
    let dt = opt_f64("browse.clock", p, "dt")?;
    sync(s);
    let end = s.clock + dt.unwrap_or(0.0).clamp(0.0, LONGEST);
    let (mut ran, mut errors, mut told) = (0usize, Vec::new(), Vec::new());
    while ran < MOST_RUNS
        && (s.mode == Mode::Browse || s.is_trying())
        && let Some(result) = run_next(s, end, dt.is_some())
    {
        ran += 1;
        if let Err(e) = result {
            if e.was_told() { &mut told } else { &mut errors }.push(e.to_string());
        }
        // Formulas follow each step, and a card it opened starts its own timers.
        crate::script::recalculate(s);
        sync(s);
    }
    s.clock = end;
    let mut out = json!({"ran": ran, "errors": errors, "told": told, "next": due(s).map(|d| (d - end).max(0.0))});
    if question(s).is_some() {
        out["asks"] = asks(s);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use hs_doc::WidgetId;
    use serde_json::{Value, json};

    use crate::Session;

    fn text(s: &mut Session, name: &str, rules: Value) -> u64 {
        let id = s.execute("widget.add", &json!({"kind": "text", "name": name, "props": {"text": ""}})).unwrap()["id"].as_u64().unwrap();
        s.execute("logic.set", &json!({"target": id, "rules": rules})).unwrap();
        id
    }

    fn shows(s: &Session, id: u64) -> String {
        s.stack().widget_value(s.current, WidgetId(id), "text").as_text()
    }

    fn set(text: &str) -> Value {
        json!({"do": "setProperty", "target": {"object": "me"}, "property": "text", "value": text})
    }

    fn pass(s: &mut Session, dt: f64) -> Value {
        let r = s.execute("browse.clock", &json!({"dt": dt})).unwrap();
        assert_eq!(r["errors"], json!([]), "{r}");
        r
    }

    #[test]
    fn a_rule_waits_and_then_goes_on() {
        let mut s = Session::untitled();
        let wait = |n: &str| json!({"do": "wait", "seconds": n});
        let id = text(&mut s, "T", json!([{"event": "mouseUp", "actions": [set("one"), wait("2"), set("two"), wait("= 1 + 1"), set("three")]}]));
        let click = json!({"target": id, "message": "mouseUp"});
        // Edit mode has no clock: nothing waits.
        s.execute("message.send", &click).unwrap();
        assert_eq!(shows(&s, id), "three");
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        s.execute("message.send", &click).unwrap();
        assert_eq!(shows(&s, id), "one");
        assert_eq!(pass(&mut s, 1.5)["next"], json!(0.5));
        assert_eq!(shows(&s, id), "one");
        pass(&mut s, 1.0);
        assert_eq!(shows(&s, id), "two");
        // The second wait counts from when the first ended, not from when the clock was looked at.
        assert_eq!(pass(&mut s, 1.5), json!({"ran": 1, "errors": [], "told": [], "next": null}));
        assert_eq!(shows(&s, id), "three");
        // Undoing the click puts back what was before it, and nothing is left waiting.
        s.execute("message.send", &click).unwrap();
        assert!(s.undo());
        assert_eq!(pass(&mut s, 10.0)["ran"], json!(0));
        assert_eq!(shows(&s, id), "three");
    }

    fn scripted(script: &str) -> (Session, u64, Value) {
        let mut s = Session::untitled();
        let id = text(&mut s, "T", json!([]));
        s.execute("logic.set", &json!({"target": id, "script": script})).unwrap();
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        (s, id, json!({"target": id, "message": "mouseUp"}))
    }

    #[test]
    fn a_script_asks_and_goes_on_with_the_answer() {
        let (mut s, id, click) = scripted(
            "on mouseUp\n  ask \"Who are you?\" with \"Some\" & \"body\"\n  put it into who\n  repeat 2\n    ask \"And after \" & who & \"?\"\n    put it after who\n  end repeat\n  put who into me\nend mouseUp",
        );
        s.execute("message.send", &click).unwrap();
        let q = super::question(&s).unwrap().clone();
        assert_eq!((q.text.as_str(), q.given.as_str(), q.choices.len()), ("Who are you?", "Somebody", 0));
        // It waits for a person, however long that takes, and wakes nobody.
        assert_eq!((pass(&mut s, 3600.0)["asks"]["text"].clone(), super::next_due(&mut s)), (json!("Who are you?"), None));
        let r = s.execute("browse.reply", &json!({"text": "Ada"})).unwrap();
        assert_eq!(r["asks"]["text"], json!("And after Ada?"));
        s.execute("browse.reply", &json!({"text": "Bo"})).unwrap();
        // Without a text what stands there already is taken.
        let r = s.execute("browse.reply", &json!({})).unwrap();
        assert_eq!((r["asks"].clone(), shows(&s, id)), (Value::Null, "AdaBo".to_string()));
        assert!(s.execute("browse.reply", &json!({"text": "x"})).unwrap_err().to_string().contains("nothing is asked"));

        // Cancel, and what comes after is not done; nor when the person goes to another card or stops using it.
        s.execute("message.send", &click).unwrap();
        s.execute("browse.reply", &json!({"cancel": true})).unwrap();
        assert!(super::question(&s).is_none() && shows(&s, id) == "AdaBo");
        s.execute("message.send", &click).unwrap();
        assert_eq!(super::settled(&mut s).unwrap().stack.widget_value(s.current, WidgetId(id), "text").as_text(), "AdaBo");
        s.execute("mode.set", &json!({"mode": "edit"})).unwrap();
        assert!(super::question(&s).is_none() && shows(&s, id) == "AdaBo");
        // While a stack is edited there is nobody to ask.
        s.execute("message.send", &click).unwrap();
        assert_eq!(shows(&s, id), "Somebody");
    }

    #[test]
    fn a_choice_is_one_of_those_there_are() {
        let (mut s, id, click) = scripted(
            "on mouseUp\n  answer \"Throw it away?\" with \"Yes\" or \"No\"\n  if it is \"Yes\" then put \"gone\" into me\n  else put \"kept\" into me\nend mouseUp",
        );
        s.execute("message.send", &click).unwrap();
        assert_eq!(super::question(&s).unwrap().choices, ["Yes", "No"]);
        assert!(s.execute("browse.reply", &json!({"text": "Perhaps"})).unwrap_err().to_string().contains("one of Yes, No"));
        s.execute("browse.reply", &json!({"text": "no"})).unwrap();
        assert_eq!(shows(&s, id), "kept");
        s.execute("message.send", &click).unwrap();
        s.execute("browse.reply", &json!({"text": "Yes"})).unwrap();
        assert_eq!(shows(&s, id), "gone");
        // With OK alone it is said, and nothing waits, as before.
        s.execute("logic.set", &json!({"target": id, "script": "on mouseUp\n  answer \"Done\"\n  put \"on\" into me\nend mouseUp"})).unwrap();
        s.execute("message.send", &click).unwrap();
        assert!(super::question(&s).is_none() && shows(&s, id) == "on");
    }

    #[test]
    fn a_rule_asks_with_a_block() {
        let mut s = Session::untitled();
        let ask = json!({"do": "ask", "question": "= \"How many, \" & 1 + 1 & \"?\"", "given": 3, "into": {"object": "me"}});
        let more = json!({"do": "setProperty", "target": {"object": "me"}, "property": "width", "value": "= the result * 100"});
        let id = text(&mut s, "T", json!([{"event": "mouseUp", "actions": [ask, more]}]));
        let click = json!({"target": id, "message": "mouseUp"});
        s.execute("message.send", &click).unwrap();
        assert_eq!(shows(&s, id), "3", "what is given, where nobody is asked");
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        s.execute("message.send", &click).unwrap();
        assert_eq!(super::question(&s).unwrap().text, "How many, 2?");
        s.execute("browse.reply", &json!({"text": "4"})).unwrap();
        let w = s.stack().find_widget(WidgetId(id)).unwrap().1.frame.width();
        assert_eq!((shows(&s, id), w), ("4".to_string(), 400.0));
        // What fails after an answer is said.
        s.execute("message.send", &click).unwrap();
        let r = s.execute("browse.reply", &json!({"text": "many"})).unwrap();
        assert!(r["errors"][0].as_str().unwrap().contains("many"), "{r}");
    }

    #[test]
    fn functions_of_ones_own_are_part_of_a_value() {
        let (mut s, id, click) = scripted(
            "on mouseUp\n  put clock(75) & \"/\" & clock(double(double(3)) + 1) into me\n  if double(2) > 3 and not (double(1) > 5) then put \"!\" after me\n  put 1 into n\n  repeat while double(n) < 20\n    add 1 to n\n  end repeat\n  put n after me\nend mouseUp\nfunction clock t\n  put trunc(t / 60) into m\n  put t mod 60 into sec\n  if sec < 10 then put \"0\" before sec\n  return m & \":\" & sec\nend clock",
        );
        // One of them is the card's: it is found along the way a message takes.
        s.execute("logic.set", &json!({"target": "card", "script": "on double n\n  return n * 2\nend double"})).unwrap();
        s.execute("message.send", &click).unwrap();
        assert_eq!(shows(&s, id), "1:15/0:13!10");
        assert_eq!(s.execute("stack.check", &json!({})).unwrap()["problems"], json!([]));
        // In a rule's value and condition too.
        let rule = json!([{"event": "mouseUp", "condition": "double(4) is 8", "actions": [{"do": "setProperty", "target": {"object": "me"}, "property": "text", "value": "= double(21)"}]}]);
        s.execute("logic.set", &json!({"target": id, "script": "", "rules": rule})).unwrap();
        s.execute("message.send", &click).unwrap();
        assert_eq!(shows(&s, id), "42");
        // One there is none of, one that waits, and one that goes round for ever.
        let fails = |s: &mut Session, script: &str| {
            s.execute("logic.set", &json!({"target": id, "rules": [], "script": script})).unwrap();
            s.execute("message.send", &click).unwrap_err().to_string()
        };
        assert!(fails(&mut s, "on mouseUp\n  put treble(2) into me\nend mouseUp").contains("there is no function `treble`"));
        let check = s.execute("stack.check", &json!({})).unwrap()["problems"].to_string();
        assert!(check.contains("there is no function `treble`") && check.contains("round"), "{check}");
        assert!(
            fails(&mut s, "on mouseUp\n  put late(2) into me\nend mouseUp\non late n\n  wait 1 second\n  return n\nend late")
                .contains("waits, and is a part of a value")
        );
        assert!(fails(&mut s, "on mouseUp\n  put on2(2) into me\nend mouseUp\non on2 n\n  return on2(n)\nend on2").contains("nested"));
    }

    #[test]
    fn leaving_finishes_what_was_waiting() {
        let mut s = Session::untitled();
        let first = s.current;
        let wait = json!({"do": "wait", "seconds": "5"});
        let rules = json!([{"event": "mouseUp", "actions": [
            set("busy"), wait, {"do": "showMessage", "text": "too late to see"}, set("half"), wait, set("done"), {"do": "goToCard", "target": {"card": "last"}}
        ]}]);
        let id = text(&mut s, "T", rules);
        s.execute("card.new", &json!({"name": "Two"})).unwrap();
        let second = s.current;
        s.execute("card.new", &json!({})).unwrap();
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        let click = json!({"target": id, "message": "mouseUp"});
        s.execute("message.send", &click).unwrap();
        // A copy kept meanwhile shows it finished, and the session goes on waiting.
        let copy = super::settled(&mut s).unwrap();
        assert_eq!(copy.stack.widget_value(first, WidgetId(id), "text").as_text(), "done");
        assert_eq!((shows(&s, id), super::next_due(&mut s)), ("busy".to_string(), Some(5.0)));
        // Going to another card: what lasts is done, the dialog and the other card are left out.
        s.execute("card.go", &json!({"to": "next"})).unwrap();
        assert_eq!((s.current, s.output.len()), (second, 0));
        assert_eq!(pass(&mut s, 20.0)["ran"], json!(0));
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        assert_eq!(shows(&s, id), "done");
        // So does going back to editing, in the one undo step that took it there.
        s.execute("message.send", &click).unwrap();
        assert_eq!(shows(&s, id), "busy");
        s.execute("mode.set", &json!({"mode": "edit"})).unwrap();
        assert_eq!((s.current, shows(&s, id)), (first, "done".to_string()));
        assert!(super::settled(&mut s).is_none());
    }

    #[test]
    fn timers_run_every_so_often_while_their_card_shows() {
        let mut s = Session::untitled();
        let count = json!({"do": "script", "code": "put the text of me & \"x\" into the text of me"});
        let id = text(&mut s, "T", json!([{"event": "timer", "every": 2.0, "actions": [count]}]));
        s.execute("card.new", &json!({})).unwrap();
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        assert_eq!(super::next_due(&mut s), None, "no time passes in Edit mode");
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        s.dirty = false;
        assert_eq!(super::next_due(&mut s), Some(2.0));
        assert_eq!(pass(&mut s, 7.0), json!({"ran": 3, "errors": [], "told": [], "next": 1.0}));
        assert_eq!(shows(&s, id), "xxx");
        assert!(s.dirty, "what a timer changed is to be saved");
        // Away from the card it stops; back, it starts afresh.
        s.execute("card.go", &json!({"to": "next"})).unwrap();
        assert_eq!(pass(&mut s, 10.0)["ran"], json!(0));
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        assert_eq!(super::next_due(&mut s), Some(2.0));
        // A front end that did not draw for a while runs it once, not once for every time missed.
        s.clock += 60.0;
        assert_eq!(s.execute("browse.clock", &json!({})).unwrap()["ran"], json!(1));
        assert_eq!(super::next_due(&mut s), Some(2.0));
    }

    #[test]
    fn one_that_fails_is_put_back_and_the_others_go_on() {
        let mut s = Session::untitled();
        let bad = text(
            &mut s,
            "Bad",
            json!([{"event": "timer", "every": 1.0, "actions": [set("half done"), {"do": "goToCard", "target": {"card": "named", "name": "Nowhere"}}]}]),
        );
        let good = text(&mut s, "Good", json!([{"event": "timer", "every": 1.0, "actions": [set("fine")]}]));
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        let r = s.execute("browse.clock", &json!({"dt": 1.0})).unwrap();
        assert_eq!(r["ran"], json!(2));
        assert!(r["errors"][0].as_str().unwrap().contains("Nowhere"), "{r}");
        assert_eq!((shows(&s, bad), shows(&s, good)), (String::new(), "fine".to_string()));
    }

    #[test]
    fn scripts_wait_in_the_middle_of_a_loop() {
        let mut s = Session::untitled();
        let id = text(&mut s, "Count", json!([]));
        let script = "on mouseUp\n  put 10 into base\n  repeat with i = 1 to 3\n    if i is 2 then\n      put base + i into me\n      wait 1 second\n      put \"after \" & i into me\n      wait 60 ticks\n      next repeat\n    end if\n    put i into me\n    wait 1 second\n  end repeat\n  put \"done\" into me\nend mouseUp";
        s.execute("logic.set", &json!({"target": id, "script": script})).unwrap();
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        s.execute("message.send", &json!({"target": id, "message": "mouseUp"})).unwrap();
        let mut seen = vec![shows(&s, id)];
        for _ in 0..4 {
            pass(&mut s, 1.0);
            seen.push(shows(&s, id));
        }
        assert_eq!(seen, ["1", "12", "after 2", "3", "done"]);
        assert_eq!(super::next_due(&mut s), None);
        // A wait inside a Script block holds up the blocks after it.
        let rules = json!([{"event": "mouseUp", "actions": [{"do": "script", "code": "wait 1 second\nput \"script\" into me"}, {"do": "wait", "seconds": "1"}, set("block")]}]);
        s.execute("logic.set", &json!({"target": id, "script": "", "rules": rules})).unwrap();
        s.execute("message.send", &json!({"target": id, "message": "mouseUp"})).unwrap();
        assert_eq!(shows(&s, id), "done");
        pass(&mut s, 1.0);
        assert_eq!(shows(&s, id), "script");
        pass(&mut s, 1.0);
        assert_eq!(shows(&s, id), "block");
    }

    #[test]
    fn a_forever_loop_that_waits_is_a_clock() {
        let mut s = Session::untitled();
        let id = text(&mut s, "Clock", json!([]));
        let script = "on openCard\n  put 0 into n\n  repeat forever\n    put n into text \"Clock\"\n    add 1 to n\n    wait 0.5 seconds\n    if n > 4 then exit repeat\n  end repeat\n  put \"stopped\" into text \"Clock\"\nend openCard";
        s.execute("logic.set", &json!({"target": "card", "script": script})).unwrap();
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        assert_eq!(shows(&s, id), "0");
        pass(&mut s, 1.1);
        assert_eq!(shows(&s, id), "2");
        // Leaving stops it where it is, rather than running it to its end or for ever.
        s.execute("mode.set", &json!({"mode": "edit"})).unwrap();
        assert_eq!(shows(&s, id), "2");
        // With no clock it goes round once.
        s.execute("message.send", &json!({"message": "openCard"})).unwrap();
        assert_eq!(shows(&s, id), "0");
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        pass(&mut s, 1.1);
        pass(&mut s, 10.0);
        assert_eq!(shows(&s, id), "stopped");
    }
}
