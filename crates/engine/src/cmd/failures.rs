//! When something fails: the stack is told, so that an app can say so in its own words.
//!
//! In Browse mode a rule or handler that fails is put back, as before, and then `error` goes to the
//! object whose logic failed, and up its path to the card, the background and the stack, with what
//! went wrong and where (`on error what, where`; `the errorMessage` and `the errorPlace` in a
//! rule's values). Unlike other messages it goes on up past a rule whose `only if` does not hold.
//! If nobody takes it, the person is told as before, by the status bar or the player's red line.
//!
//! Nothing here can go round in circles. What fails while an error is being told, or later in what
//! an error rule left waiting, is not told again; and what fails by the clock (a timer, `tick`, a
//! data source) is told once, until it has worked again.
//!
//! The messages the runtime sends by itself on the way somewhere - `openCard`, `closeCard`,
//! `dataChanged` - are steps of their own ([`alone`]): one that fails is put back and told, and does
//! not keep the person from opening or leaving the card, or the table from being filled.

use std::collections::BTreeMap;

use hs_doc::Value;
use hs_runtime::{Target, message_path, same_message};
use serde_json::{Value as Json, json};

use super::browse::{describe, run_one, send_with, widget_of};
use super::switch::running;
use crate::{EngineError, Mode, Output, Result, Session};

/// What went wrong, and where, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// Why, without "refused:" in front.
    pub message: String,
    /// `button "Save"`, `data source "Weather"`.
    pub place: String,
}

/// What a session knows about things going wrong; none of it is saved.
#[derive(Debug, Default)]
pub(crate) struct Failures {
    /// What failed last: `the errorMessage` and `the errorPlace`.
    pub last: Option<Failure>,
    /// The innermost object whose logic is failing now.
    at: Option<Target>,
    /// Messages nest without end: everything stops, and nothing carries on past it.
    runaway: bool,
    /// An error rule is running, or what one left waiting.
    pub telling: bool,
    /// What fails by the clock and has been told, with whether somebody took it.
    told: BTreeMap<String, bool>,
}

impl Failures {
    /// A new message from outside: what failed before has been dealt with.
    pub fn begin(&mut self) {
        (self.at, self.runaway) = (None, false);
    }

    /// `obj`'s logic failed, unless it only sent on to one that did.
    pub fn mark(&mut self, obj: Target) {
        self.at.get_or_insert(obj);
    }

    pub fn run_away(&mut self) {
        self.runaway = true;
    }

    /// `what` worked, so it is told again when it fails.
    pub fn worked(&mut self, what: &str) {
        self.told.remove(what);
    }

    /// Forgets what was told by the clock (the mode changed).
    pub fn stop(&mut self) {
        self.told.clear();
    }
}

/// What came of telling an error.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Told {
    /// Nobody took it: the person has to hear of it.
    No,
    Yes,
    /// The error rule failed too, and why.
    Failed(String),
}

/// Tells `error` to `to` and up its path; see the module documentation.
pub(crate) fn tell(s: &mut Session, to: Target, place: String, why: &str) -> Told {
    if s.failures.telling || s.finishing {
        return Told::No;
    }
    s.failures.last = Some(Failure { message: for_people(why).to_string(), place });
    let path = message_path(s.stack(), s.current, to);
    let hears = |t: &Target| {
        let logic = running(s.stack(), *t);
        logic.is_some_and(|l| crate::script::has_handler(&l.script, "error") || l.rules.iter().any(|r| r.enabled && same_message(&r.event, "error")))
    };
    if !path.iter().any(hears) {
        return Told::No;
    }
    s.failures.telling = true;
    let result = s.attempt(|s| path.iter().try_fold(false, |taken, obj| Ok(taken || takes(s, *obj)?)));
    s.failures.telling = false;
    s.failures.begin();
    match result {
        Ok(true) => Told::Yes,
        Ok(false) => Told::No,
        Err(e) => {
            s.note(0, || format!("error: the error rule failed too: {e}"));
            Told::Failed(e.reason())
        }
    }
}

/// `why` without the script's line number, which means nothing to the people using the app; the
/// status bar and the trace keep it.
fn for_people(why: &str) -> &str {
    let mut left = why;
    while let Some((line, rest)) = left.strip_prefix("script line ").and_then(|r| r.split_once(": "))
        && line.bytes().all(|b| b.is_ascii_digit())
    {
        left = rest.strip_prefix("refused: ").unwrap_or(rest);
    }
    left
}

/// Gives the error to one object; whether it did something with it.
fn takes(s: &mut Session, obj: Target) -> Result<bool> {
    let Some(logic) = running(s.stack(), obj).cloned() else { return Ok(false) };
    if crate::script::has_handler(&logic.script, "error") {
        let who = describe(s.stack(), obj);
        s.note(0, || format!("error \u{2192} {who}: script handler"));
        let args = arguments(s);
        return crate::script::run_handler(s, &logic.script, "error", widget_of(obj), obj, &args, 0).map(|passed| !passed);
    }
    let mut did = false;
    for (i, rule) in logic.rules.iter().enumerate().filter(|(_, r)| r.enabled && same_message(&r.event, "error")) {
        did |= run_one(s, obj, i, rule, "error", 0)?;
    }
    Ok(did)
}

/// What an `on error` handler is given: what went wrong, and where.
pub(crate) fn arguments(s: &Session) -> Vec<Value> {
    s.failures.last.iter().flat_map(|f| [Value::Text(f.message.clone()), Value::Text(f.place.clone())]).collect()
}

/// Something for an error rule to say when it is only being tried and nothing has failed yet.
pub(crate) fn sample(s: &mut Session, of: Target) {
    if s.failures.last.is_none() {
        let place = describe(s.stack(), of);
        s.failures.last = Some(Failure { message: "what went wrong is said here".into(), place });
    }
}

/// Sends a message of the runtime's own as a step of its own: one that fails is put back, and told
/// or said, and what it was sent on the way to goes on. Only messages nested without end are an
/// error, which stops everything.
pub(crate) fn alone(s: &mut Session, to: Target, message: &str, args: &[Value], depth: usize) -> Result<()> {
    let outer = s.failures.at.take();
    let result = s.attempt(|s| send_with(s, to, message, args, depth));
    let at = std::mem::replace(&mut s.failures.at, outer);
    let Err(e) = result else { return Ok(()) };
    if s.failures.runaway {
        return Err(e);
    }
    s.note(depth, || format!("error: {e}"));
    let at = at.unwrap_or(to);
    let place = describe(s.stack(), at);
    let why = e.reason();
    let said = format!("{message}, {place}: {why}");
    match tell(s, at, place, &why) {
        Told::Yes => {}
        Told::No => s.say(Output::Failed(said)),
        Told::Failed(more) => s.say(Output::Failed(both(&said, &more))),
    }
    Ok(())
}

fn both(why: &str, more: &str) -> String {
    format!("{why}; and the error rule failed too: {more}")
}

/// What becomes of an error `command` ends with: told to the stack when it came from the stack's
/// logic as a person uses it, else as it was.
pub(crate) fn answer(s: &mut Session, command: &str, params: &Json, e: EngineError) -> EngineError {
    let Some(at) = s.failures.at.take() else { return e };
    // The player starts a stack before it shows its first card.
    let starting = command == "message.send" && params["message"].as_str().is_some_and(|m| same_message(m, "startUp"));
    if command == "logic.try" || !(s.mode == Mode::Browse || starting) {
        return e;
    }
    let place = describe(s.stack(), at);
    if command == "browse.tick" {
        return by_the_clock(s, "tick", at, place, e);
    }
    outcome(tell(s, at, place, &e.reason()), e)
}

fn outcome(told: Told, e: EngineError) -> EngineError {
    match told {
        Told::Yes => EngineError::Told(Box::new(e)),
        Told::No => e,
        Told::Failed(more) => EngineError::Refused(both(&e.reason(), &more)),
    }
}

/// [`tell`] for what fails again and again by itself, `what` being its name: once, until it works.
fn by_the_clock(s: &mut Session, what: &str, at: Target, place: String, e: EngineError) -> EngineError {
    match s.failures.told.get(what) {
        Some(true) => EngineError::Told(Box::new(e)),
        Some(false) => e,
        None => {
            let e = outcome(tell(s, at, place, &e.reason()), e);
            s.failures.told.insert(what.to_string(), e.was_told());
            e
        }
    }
}

/// The error of a timer or of something that had waited. `what` names a timer; `hushed`: it is what
/// an error rule left waiting.
pub(crate) fn of_the_clock(s: &mut Session, what: Option<&str>, hushed: bool, e: EngineError) -> EngineError {
    let at = s.failures.at.take().unwrap_or(Target::Card(s.current));
    let place = describe(s.stack(), at);
    match what {
        _ if hushed => e,
        Some(what) => by_the_clock(s, what, at, place, e),
        None => outcome(tell(s, at, place, &e.reason()), e),
    }
}

/// The error of a data source fetched in the background, told to the card the first time in a row.
pub(crate) fn of_a_source(s: &mut Session, name: &str, e: EngineError) -> EngineError {
    let Some((failures, why)) = s.sources.get(name).and_then(|st| st.outcome.clone().err().map(|why| (st.failures, why))) else { return e };
    if s.mode != Mode::Browse {
        return e;
    }
    let what = format!("source {name}");
    if failures <= 1 {
        s.failures.worked(&what);
    }
    let told = s.failures.told.get(&what).copied();
    match told {
        Some(true) => EngineError::Told(Box::new(e)),
        Some(false) => e,
        None => {
            let e = outcome(tell(s, Target::Card(s.current), format!("data source \"{name}\""), &why), e);
            s.failures.told.insert(what, e.was_told());
            e
        }
    }
}

/// The error of a program nothing waited for, told to the card, once until it has worked again: one that starts by
/// itself every so often would tell it each time.
pub(crate) fn of_a_program(s: &mut Session, name: &str, why: &str) -> EngineError {
    let place = format!("program \"{name}\"");
    match by_the_clock(s, &format!("program {name}"), Target::Card(s.current), place.clone(), EngineError::Refused(why.into())) {
        told @ EngineError::Told(_) => told,
        e => EngineError::Refused(format!("{place}: {}", e.reason())),
    }
}

/// The failures said since `output` had `before` entries, for a command's result.
pub(crate) fn said_since(s: &Session, before: usize) -> Vec<Json> {
    let new = s.output.get(before..).unwrap_or_default();
    new.iter().filter_map(|o| if let Output::Failed(t) = o { Some(json!(t)) } else { None }).collect()
}

#[cfg(test)]
mod tests {
    use hs_doc::WidgetId;
    use serde_json::{Value, json};

    use crate::{Output, Session};

    fn add(s: &mut Session, kind: &str, name: &str) -> u64 {
        s.execute("widget.add", &json!({"kind": kind, "name": name, "props": {"text": ""}})).unwrap()["id"].as_u64().unwrap()
    }

    fn text(s: &Session, id: u64) -> String {
        s.stack().widget_value(s.current, WidgetId(id), "text").as_text()
    }

    fn logic(s: &mut Session, target: Value, rules: Value) {
        s.execute("logic.set", &json!({"target": target, "rules": rules})).unwrap();
    }

    fn says(property_of: &str, value: &str) -> Value {
        json!({"do": "setProperty", "target": {"object": "named", "name": property_of}, "property": "text", "value": value})
    }

    fn nowhere() -> Value {
        json!({"do": "goToCard", "target": {"card": "named", "name": "Nowhere"}})
    }

    fn browse(s: &mut Session) {
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
    }

    fn click(s: &mut Session, id: u64) -> crate::Result<Value> {
        s.execute("message.send", &json!({"target": id, "message": "mouseUp"}))
    }

    /// A card with a button that fails after a change, and a text called Said.
    fn stack() -> (Session, u64, u64) {
        let mut s = Session::untitled();
        let (button, said) = (add(&mut s, "button", "Save"), add(&mut s, "text", "Said"));
        logic(&mut s, json!(button), json!([{"event": "mouseUp", "actions": [says("Said", "half done"), nowhere()]}]));
        (s, button, said)
    }

    #[test]
    fn a_failed_rule_is_put_back_and_the_card_is_told() {
        let (mut s, button, said) = stack();
        logic(
            &mut s,
            json!("card"),
            json!([{"event": "error", "actions": [says("Said", "= \"Sorry, \" & the errorPlace & \": \" & the errorMessage")]}]),
        );
        // While a stack is edited a failure is only reported.
        assert!(!click(&mut s, button).unwrap_err().was_told());
        browse(&mut s);
        let e = click(&mut s, button).unwrap_err();
        assert!(e.was_told() && e.to_string().contains("Nowhere"), "{e}");
        assert_eq!(text(&s, said), "Sorry, button \"Save\": not found: card named `Nowhere`");
        // What the error rule did is an undo step, like any click's.
        assert!(s.undo());
        assert_eq!(text(&s, said), "");
    }

    #[test]
    fn the_object_itself_comes_first_and_a_rule_that_does_not_apply_lets_it_go_on() {
        let (mut s, button, said) = stack();
        logic(&mut s, json!("stack"), json!([{"event": "error", "actions": [says("Said", "the stack")]}]));
        s.execute("logic.set", &json!({"target": "card", "script": "on error what, where\n  put where into text \"Said\"\n  pass error\nend error"}))
            .unwrap();
        browse(&mut s);
        click(&mut s, button).unwrap_err();
        assert_eq!(text(&s, said), "the stack", "the card's script passed it on");
        s.execute("logic.set", &json!({"target": "card", "script": "on error what, where\n  put where into text \"Said\"\nend error"})).unwrap();
        click(&mut s, button).unwrap_err();
        assert_eq!(text(&s, said), "button \"Save\"");
        let own = |only_if: &str| {
            json!([
                {"event": "mouseUp", "actions": [nowhere()]},
                {"event": "error", "condition": only_if, "actions": [says("Said", "the button")]},
            ])
        };
        logic(&mut s, json!(button), own("1 = 2"));
        click(&mut s, button).unwrap_err();
        assert_eq!(text(&s, said), "button \"Save\"", "its only if does not hold, so the card takes it");
        logic(&mut s, json!(button), own("the errorMessage contains \"nowhere\""));
        assert!(click(&mut s, button).unwrap_err().was_told());
        assert_eq!(text(&s, said), "the button");
    }

    #[test]
    fn an_error_rule_that_fails_is_not_told_again() {
        let (mut s, button, said) = stack();
        logic(&mut s, json!("card"), json!([{"event": "error", "actions": [says("Said", "trying"), nowhere()]}]));
        browse(&mut s);
        let e = click(&mut s, button).unwrap_err();
        assert!(!e.was_told() && e.to_string().contains("and the error rule failed too"), "{e}");
        assert_eq!(text(&s, said), "", "both are put back");
        // Nor is what it left waiting, or it would go round for ever.
        logic(&mut s, json!("card"), json!([{"event": "error", "actions": [says("Said", "again"), {"do": "wait", "seconds": "1"}, nowhere()]}]));
        assert!(click(&mut s, button).unwrap_err().was_told());
        let r = s.execute("browse.clock", &json!({"dt": 60.0})).unwrap();
        assert_eq!((r["ran"].as_u64(), r["errors"].as_array().unwrap().len(), r["told"].clone()), (Some(1), 1, json!([])), "{r}");
    }

    #[test]
    fn a_card_whose_opening_fails_still_opens_and_can_be_left() {
        let mut s = Session::untitled();
        let first = s.current;
        s.execute("card.new", &json!({})).unwrap();
        let said = add(&mut s, "text", "Said");
        logic(
            &mut s,
            json!("card"),
            json!([{"event": "openCard", "actions": [says("Said", "half"), nowhere()]}, {"event": "closeCard", "actions": [nowhere()]}]),
        );
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        browse(&mut s);
        let r = s.execute("card.go", &json!({"to": "next"})).unwrap();
        assert_ne!(s.current, first);
        assert_eq!(r["failed"], json!(["openCard, card \"Card 2\": not found: card named `Nowhere`"]));
        assert_eq!(text(&s, said), "", "what the rule had done is put back");
        s.output.clear();
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        assert_eq!(s.current, first);
        assert!(matches!(s.output.as_slice(), [Output::Failed(t)] if t.starts_with("closeCard, card \"Card 2\"")), "{:?}", s.output);
        // With an error rule the card says it itself.
        s.output.clear();
        s.execute("mode.set", &json!({"mode": "edit"})).unwrap();
        s.execute("card.go", &json!({"to": "next"})).unwrap();
        let rules = json!([{"event": "openCard", "actions": [nowhere()]}, {"event": "error", "actions": [says("Said", "Could not get it")]}]);
        logic(&mut s, json!("card"), rules);
        browse(&mut s);
        assert_eq!((text(&s, said).as_str(), s.output.len()), ("Could not get it", 0));
    }

    #[test]
    fn cards_that_open_each_other_still_stop() {
        let mut s = Session::untitled();
        s.execute("card.new", &json!({})).unwrap();
        // Each goes to the other twice: without a limit on all of it, this would take for ever.
        let go = json!({"do": "goToCard", "target": {"card": "next"}});
        for _ in 0..2 {
            logic(&mut s, json!("card"), json!([{"event": "openCard", "actions": [go, go]}]));
            s.execute("card.go", &json!({"to": "next"})).unwrap();
        }
        let before = s.current;
        browse(&mut s);
        assert!(matches!(s.output.as_slice(), [Output::Failed(t)] if t.contains("nested more than")), "{:?}", s.output);
        assert_eq!(s.current, before);
        let e = s.execute("card.go", &json!({"to": "next"})).unwrap_err().to_string();
        assert!(e.contains("nested more than"), "{e}");
    }

    #[test]
    fn what_fails_by_the_clock_is_told_once_until_it_works() {
        let mut s = Session::untitled();
        let (said, flag) = (add(&mut s, "text", "Said"), add(&mut s, "text", "Flag"));
        let bad = json!({"do": "script", "code": "if the text of text \"Flag\" = \"\" then go to card \"Nowhere\""});
        logic(&mut s, json!(flag), json!([{"event": "timer", "every": 1, "actions": [bad]}]));
        logic(&mut s, json!("card"), json!([{"event": "error", "actions": [says("Said", "= the text of text \"Said\" & \"!\"")]}]));
        browse(&mut s);
        let r = s.execute("browse.clock", &json!({"dt": 5.0})).unwrap();
        assert_eq!((r["ran"].as_u64(), r["told"].as_array().unwrap().len(), r["errors"].clone()), (Some(5), 5, json!([])), "{r}");
        assert_eq!(text(&s, said), "!");
        s.execute("browse.set", &json!({"id": flag, "value": "ok"})).unwrap();
        s.execute("browse.clock", &json!({"dt": 1.0})).unwrap();
        s.execute("browse.set", &json!({"id": flag, "value": ""})).unwrap();
        s.execute("browse.clock", &json!({"dt": 2.0})).unwrap();
        assert_eq!(text(&s, said), "!!", "it worked in between, so it is told once more");
    }

    #[test]
    fn a_data_source_that_fails_tells_the_card_once() {
        let mut s = Session::untitled();
        let said = add(&mut s, "text", "Said");
        s.execute("data.source.set", &json!({"name": "Weather", "url": "https://api.example.com/w"})).unwrap();
        logic(
            &mut s,
            json!("card"),
            json!([{"event": "error", "actions": [says("Said", "= the text of text \"Said\" & the errorPlace & \" - \" & the errorMessage")]}]),
        );
        let failed = json!({"name": "Weather", "error": "no reply"});
        assert!(!s.execute("data.receive", &failed).unwrap_err().was_told(), "not while it is edited");
        s.retry_sources();
        browse(&mut s);
        for _ in 0..3 {
            assert!(s.execute("data.receive", &failed).unwrap_err().was_told());
        }
        assert_eq!(text(&s, said), "data source \"Weather\" - no reply");
        // Its tries given back, it is told again.
        s.retry_sources();
        s.execute("data.receive", &failed).unwrap_err();
        assert_eq!(text(&s, said).matches("no reply").count(), 2);
    }

    #[test]
    fn people_are_not_shown_line_numbers() {
        for (why, shown) in [
            ("script line 4: this stack is not allowed files access", "this stack is not allowed files access"),
            ("script line 2: refused: script line 7: no", "no"),
            ("script line ten: no", "script line ten: no"),
            ("no", "no"),
        ] {
            assert_eq!(super::for_people(why), shown);
        }
    }

    #[test]
    fn values_can_ask_what_went_wrong_and_whether_it_mentions_something() {
        let (mut s, button, _) = stack();
        browse(&mut s);
        let value = |s: &mut Session, src: &str| {
            let r = s.execute("script.run", &json!({"code": format!("put {src}")})).unwrap();
            s.output.clear();
            r["output"][0].as_str().unwrap_or_default().to_string()
        };
        assert_eq!(value(&mut s, "the errorMessage"), "", "nothing has failed yet");
        click(&mut s, button).unwrap_err();
        for (src, is) in [
            ("the errorPlace contains \"SAVE\"", "true"),
            ("the errorPlace contains \"Load\"", "false"),
            ("not (the errorMessage contains \"nowhere\") or 1 + 1 = 3", "false"),
            ("\"abc\" & \"d\" contains \"cd\"", "true"),
        ] {
            assert_eq!(value(&mut s, src), is, "{src}");
        }
    }

    #[test]
    fn sentences_and_trying_know_errors() {
        let (mut s, button, said) = stack();
        for (sentence, target) in [
            ("When something goes wrong, set the text of Said to what went wrong", json!("card")),
            ("When something fails, say \"That did not work, sorry\"", json!("stack")),
        ] {
            let r = s.execute("logic.english", &json!({"target": target, "sentence": sentence})).unwrap();
            assert_eq!(r["understood"], json!(true), "{sentence}: {r}");
        }
        // Tried before anything has failed, the rule has something to show.
        s.execute("logic.try", &json!({"target": "card", "rule": 0})).unwrap();
        assert_eq!(text(&s, said), "what went wrong is said here");
        assert!(s.undo());
        browse(&mut s);
        click(&mut s, button).unwrap_err();
        assert_eq!(text(&s, said), "not found: card named `Nowhere`");
        s.execute("logic.set", &json!({"target": "card", "rules": []})).unwrap();
        click(&mut s, button).unwrap_err();
        assert_eq!(s.output, vec![Output::Answer("That did not work, sorry".into())]);
        // Trying a rule that fails shows what failed; it does not set the error rule off.
        s.output.clear();
        s.execute("logic.try", &json!({"target": button, "rule": 0})).unwrap_err();
        assert_eq!(s.output, vec![]);
        assert_eq!(
            s.execute("stack.check", &json!({})).unwrap()["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|w| !w["message"].as_str().unwrap_or_default().starts_with("its words"))
                .count(),
            1,
            "only the missing card"
        );
    }
}
