//! Trying one rule, one action or one script handler, from where it is written.
//!
//! It runs whether or not its event would happen, in Edit mode too, and there its waits take their
//! time as they would in the app ([`super::clock`]). Whatever it changes in the stack - the waits'
//! part included, the card shown and the scripts' globals as well - is one undo step. What it does
//! outside the stack is done: the result names what undo cannot take back.
//!
//! What ran is noted as it runs ([`Ran`]), here and whenever a stack is used, so that a front end
//! can light up the blocks.

use hs_doc::Value;
use hs_runtime::{Target, is_key_message, same_message};
use serde_json::{Value as Json, json};

use super::CommandSpec;
use super::browse::{describe, logic_of, run_actions, run_one, target_of, widget_of};
use super::params::{opt_str, opt_u64};
use crate::{EngineError, Result, Session, spec};

/// The most of [`Ran`] kept for a front end that never asks.
const KEPT: usize = 200;

pub fn specs() -> Vec<CommandSpec> {
    vec![spec!(
        "logic.try",
        "Try it",
        "{target?: as logic.set, rule: index, action?: index} or {target?, handler: \"mouseUp\"} (runs just that rule, that one action of it, or that script handler, in Edit or Browse mode and even when it is switched off; a rule still minds its `only if`. One undo step. Returns {held: its condition held, undo: whether there is a step to undo, waiting: it came to a wait, outside: what undo cannot take back so far})",
        false,
        try_it
    )]
}

/// A step of an object's logic that ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// An action of a rule, both by index.
    Action { rule: usize, action: usize },
    /// A rule whose `only if` did not hold, so that none of its actions ran.
    NotNow { rule: usize },
    /// A script handler.
    Handler { name: String },
}

/// What ran, whose it was, and whether it failed (then noted a second time).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ran {
    pub of: Target,
    pub step: Step,
    pub failed: bool,
}

/// Where in an object's logic a list of actions comes from: the rule, and its first action's index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    pub of: Target,
    pub rule: usize,
    pub from: usize,
}

impl Session {
    /// Notes that a step ran, or failed.
    pub(crate) fn note_ran(&mut self, of: Target, step: Step, failed: bool) {
        if self.ran.len() >= KEPT {
            self.ran.remove(0);
        }
        self.ran.push(Ran { of, step, failed });
    }

    /// Notes that something outside the stack was changed.
    pub(crate) fn reached(&mut self, what: &'static str) {
        self.outside.insert(what);
    }

    /// What undo cannot take back of what ran since this was last asked: `the database`, `files`,
    /// `a web service`.
    pub fn take_outside(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.outside).into_iter().collect()
    }
}

/// The actions now waiting, by object, rule and index.
pub fn waiting_at(s: &Session) -> Vec<(Target, usize, usize)> {
    s.waiting.iter().filter_map(|w| w.place).filter(|p| p.from > 0).map(|p| (p.of, p.rule, p.from - 1)).collect()
}

/// Arguments a handler for `message` would be given, so that trying it has something to work on.
fn usual_arguments(s: &Session, message: &str) -> Vec<Value> {
    if is_key_message(message) {
        vec![Value::from("Space")]
    } else if same_message(message, "shortcut") {
        crate::shortcuts::named(s.stack()).first().map(|k| Value::Text(k.to_string())).into_iter().collect()
    } else if same_message(message, "tick") {
        vec![Value::Number(1.0 / 60.0)]
    } else if same_message(message, "error") {
        super::failures::arguments(s)
    } else if same_message(message, "dataChanged") {
        s.stack().sources.first().map(|d| Value::Text(d.name.clone())).into_iter().collect()
    } else if hs_runtime::is_program_message(message) {
        s.stack().connections.first().map_or_else(Vec::new, |c| vec![Value::Text(c.name.clone()), Value::from("what it says is here")])
    } else {
        Vec::new()
    }
}

fn try_it(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "logic.try";
    let of = target_of(ID, s, p)?;
    let (rule, action) = (opt_u64(ID, p, "rule")?, opt_u64(ID, p, "action")?);
    let handler = opt_str(ID, p, "handler")?.map(str::to_string);
    let logic = logic_of(s.stack(), of).cloned().unwrap_or_default();
    // In Edit mode the only thing that can still wait is what was tried before: it is finished
    // first, so that undoing this does not leave that one half done.
    if s.mode == crate::Mode::Edit {
        super::clock::finish(s);
    }
    s.outside.clear();
    let waits = s.waiting.len();
    let me = widget_of(of);
    let who = describe(s.stack(), of);
    let (held, undo) = match (rule, handler) {
        (Some(index), None) => {
            let index = usize::try_from(index).unwrap_or(usize::MAX);
            let rule = logic.rules.get(index).cloned().ok_or_else(|| EngineError::NotFound(format!("rule {} of {who}", index.saturating_add(1))))?;
            if rule.proposed && s.is_agent() {
                return Err(EngineError::Refused("an agent's proposal waits for the person, who can try it before approving it".into()));
            }
            if same_message(&rule.event, "error") {
                super::failures::sample(s, of);
            }
            match action {
                None => s.try_out(|s| run_one(s, of, index, &rule, "try", 0))?,
                Some(n) => {
                    let n = usize::try_from(n).unwrap_or(usize::MAX);
                    let one =
                        rule.actions.get(n).cloned().ok_or_else(|| EngineError::NotFound(format!("action {} of that rule", n.saturating_add(1))))?;
                    s.note(0, || format!("try \u{2192} {who}: rule {}, one action", index + 1));
                    let place = Place { of, rule: index, from: n };
                    s.try_out(|s| run_actions(s, me, &[one], 0, Some(place)).map(|()| true))?
                }
            }
        }
        (None, Some(name)) => {
            if !crate::script::has_handler(&logic.script, &name) {
                return Err(EngineError::NotFound(format!("`on {name}` in the script of {who}")));
            }
            if same_message(&name, "error") {
                super::failures::sample(s, of);
            }
            let args = usual_arguments(s, &name);
            s.note(0, || format!("try \u{2192} {who}: on {name}"));
            s.try_out(|s| crate::script::run_handler(s, &logic.script, &name, me, of, &args, 0).map(|_| true))?
        }
        _ => return Err(EngineError::BadParams { cmd: ID, msg: "give `rule` (an index) or `handler` (a name)".into() }),
    };
    let outside: Vec<&str> = s.outside.iter().copied().collect();
    Ok(json!({"held": held, "undo": undo, "waiting": s.waiting.len() > waits, "outside": outside}))
}

#[cfg(test)]
mod tests {
    use hs_doc::WidgetId;
    use hs_runtime::host::{HttpResponse, Rows};
    use hs_runtime::{Host, HostError, Permissions, Target};
    use serde_json::{Value, json};

    use super::{Ran, Step, waiting_at};
    use crate::{Mode, Session};

    fn text(s: &mut Session, rules: Value) -> u64 {
        let id = s.execute("widget.add", &json!({"kind": "text", "name": "T", "props": {"text": "before"}})).unwrap()["id"].as_u64().unwrap();
        s.execute("logic.set", &json!({"target": id, "rules": rules})).unwrap();
        id
    }

    fn shows(s: &Session, id: u64) -> String {
        s.stack().find_widget(WidgetId(id)).unwrap().1.prop("text").as_text()
    }

    fn set(text: &str) -> Value {
        json!({"do": "setProperty", "target": {"object": "me"}, "property": "text", "value": text})
    }

    #[test]
    fn one_rule_runs_in_edit_mode_and_one_undo_puts_it_back() {
        let mut s = Session::untitled();
        let wait = json!({"do": "wait", "seconds": "1"});
        let id = text(
            &mut s,
            json!([
                {"event": "keyDown", "key": "Space", "enabled": false, "actions": [set("one"), wait, set("two")]},
                {"event": "mouseUp", "actions": [set("another rule")]}
            ]),
        );
        s.ran.clear();
        let r = s.execute("logic.try", &json!({"target": id, "rule": 0})).unwrap();
        assert_eq!(r, json!({"held": true, "undo": true, "waiting": true, "outside": []}));
        // Its wait takes its time, though the stack is being edited.
        assert_eq!((shows(&s, id).as_str(), s.mode), ("one", Mode::Edit));
        assert!(s.is_trying());
        assert_eq!(waiting_at(&s), [(Target::Widget(WidgetId(id)), 0, 1)]);
        assert_eq!(s.execute("browse.clock", &json!({"dt": 1.0})).unwrap()["ran"], json!(1));
        assert_eq!(shows(&s, id), "two");
        assert!(!s.is_trying());
        let of = Target::Widget(WidgetId(id));
        let ran: Vec<Ran> = (0..3).map(|action| Ran { of, step: Step::Action { rule: 0, action }, failed: false }).collect();
        assert_eq!(s.ran, ran, "the three actions, in order");
        assert!(s.undo());
        assert_eq!(shows(&s, id), "before", "the wait's part as well");
        // Nothing else waits in Edit mode afterwards.
        s.execute("logic.set", &json!({"target": "card", "script": "on go\n  wait 1 second\n  answer 1\nend go"})).unwrap();
        s.execute("message.send", &json!({"message": "go"})).unwrap();
        assert_eq!(s.output.len(), 1);
    }

    #[test]
    fn undoing_half_way_puts_back_all_of_it() {
        let mut s = Session::untitled();
        let id = text(&mut s, json!([{"event": "mouseUp", "actions": [{"do": "wait", "seconds": "1"}, set("late")]}]));
        s.execute("logic.try", &json!({"target": id, "rule": 0})).unwrap();
        // Nothing has changed yet, but what comes is this step's, not the one before it.
        s.execute("browse.clock", &json!({"dt": 1.0})).unwrap();
        assert_eq!(shows(&s, id), "late");
        assert!(s.undo());
        assert_eq!((shows(&s, id).as_str(), s.stack().find_widget(WidgetId(id)).unwrap().1.logic.rules.len()), ("before", 1));
        // Tried twice in a row: the first is finished before the second starts.
        let hide = |v: bool| json!({"do": "setVisible", "target": {"object": "me"}, "visible": v});
        s.execute(
            "logic.set",
            &json!({"target": id, "rules": [{"event": "mouseUp", "actions": [hide(false), {"do": "wait", "seconds": "2"}, hide(true)]}]}),
        )
        .unwrap();
        let seen = |s: &Session| s.stack().find_widget(WidgetId(id)).unwrap().1.visible;
        s.execute("logic.try", &json!({"target": id, "rule": 0})).unwrap();
        s.execute("logic.try", &json!({"target": id, "rule": 0})).unwrap();
        assert!(!seen(&s));
        assert!(s.undo());
        assert!(seen(&s), "not left hidden by the first");
        assert!(!s.is_trying());
    }

    #[test]
    fn conditions_single_actions_and_the_card_shown() {
        let mut s = Session::untitled();
        let id =
            text(&mut s, json!([{"event": "mouseUp", "condition": "1 > 2", "actions": [set("no"), {"do": "goToCard", "target": {"card": "next"}}]}]));
        s.execute("card.new", &json!({})).unwrap();
        let second = s.current;
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        let first = s.current;
        s.ran.clear();
        let r = s.execute("logic.try", &json!({"target": id, "rule": 0})).unwrap();
        assert_eq!((r["held"].clone(), r["undo"].clone()), (json!(false), json!(false)));
        assert_eq!(s.ran[0].step, Step::NotNow { rule: 0 });
        assert_eq!(shows(&s, id), "before");
        // One action on its own does not ask.
        s.execute("logic.try", &json!({"target": id, "rule": 0, "action": 1})).unwrap();
        assert_eq!((s.current, shows(&s, id).as_str()), (second, "before"));
        assert!(s.undo());
        assert_eq!(s.current, first, "undo goes back to the card too");
        for missing in [
            json!({"target": id, "rule": 7}),
            json!({"target": id, "rule": 0, "action": 9}),
            json!({"target": id}),
            json!({"target": id, "handler": "nope"}),
        ] {
            assert!(s.execute("logic.try", &missing).is_err(), "{missing}");
        }
    }

    #[test]
    fn the_action_that_fails_is_marked_and_nothing_stays() {
        let mut s = Session::untitled();
        let id = text(
            &mut s,
            json!([{"event": "mouseUp", "actions": [set("half"), {"do": "goToCard", "target": {"card": "named", "name": "Nowhere"}}, set("never")]}]),
        );
        s.ran.clear();
        let steps = s.can_undo();
        assert!(s.execute("logic.try", &json!({"target": id, "rule": 0})).is_err());
        assert_eq!((shows(&s, id).as_str(), s.can_undo(), s.is_trying()), ("before", steps, false));
        let failed: Vec<&Step> = s.ran.iter().filter(|r| r.failed).map(|r| &r.step).collect();
        assert_eq!(failed, [&Step::Action { rule: 0, action: 1 }]);
        assert!(!s.ran.iter().any(|r| r.step == Step::Action { rule: 0, action: 2 }));
    }

    #[test]
    fn a_handler_runs_with_something_to_work_on_and_its_globals_go_back() {
        let mut s = Session::untitled();
        let id = text(&mut s, json!([]));
        let script = "on keyDown key\n  global presses\n  add 1 to presses\n  put key into me\nend keyDown";
        s.execute("logic.set", &json!({"target": id, "script": script})).unwrap();
        s.ran.clear();
        s.execute("logic.try", &json!({"target": id, "handler": "keyDown"})).unwrap();
        assert_eq!((shows(&s, id).as_str(), s.globals["presses"].as_number()), ("Space", Some(1.0)));
        assert_eq!(s.ran[0].step, Step::Handler { name: "keyDown".into() });
        assert!(s.undo());
        assert_eq!(shows(&s, id), "before");
        assert!(!s.globals.contains_key("presses"));
        assert!(s.redo());
        assert_eq!(s.globals["presses"].as_number(), Some(1.0));
    }

    /// Everything outside the stack works, and holds nothing.
    struct Outside;

    type Did<T> = std::result::Result<T, HostError>;

    impl Host for Outside {
        fn permissions(&self) -> Permissions {
            Permissions { files: true, network: true, ..Permissions::SAFE }
        }
        fn read_text(&mut self, _: &str) -> Did<String> {
            Ok(String::new())
        }
        fn write_text(&mut self, _: &str, _: &str) -> Did<()> {
            Ok(())
        }
        fn copy_file(&mut self, _: &str, _: &str) -> Did<()> {
            Ok(())
        }
        fn extract_archive(&mut self, _: &str, _: &str) -> Did<u64> {
            Ok(1)
        }
        fn query(&mut self, _: &str, _: &[hs_doc::Value]) -> Did<Rows> {
            Ok(Rows::default())
        }
        fn http(&mut self, _: &str, _: &str, _: &str) -> Did<HttpResponse> {
            Ok(HttpResponse { status: 200, body: String::new() })
        }
        fn play_sound(&mut self, _: &str) -> Did<()> {
            Ok(())
        }
    }

    #[test]
    fn it_says_what_undo_cannot_take_back() {
        let mut s = Session::untitled();
        s.host = Box::new(Outside);
        let query = |sql: &str| json!({"do": "runQuery", "sql": sql});
        let rules = json!([{"event": "mouseUp", "actions": [query("select * from t"), query("insert into t values (1)")]}]);
        let id = text(&mut s, rules);
        let reads = s.execute("logic.try", &json!({"target": id, "rule": 0, "action": 0})).unwrap();
        assert_eq!((reads["outside"].clone(), reads["undo"].clone()), (json!([]), json!(false)));
        let writes = s.execute("logic.try", &json!({"target": id, "rule": 0})).unwrap();
        assert_eq!(writes["outside"], json!(["the database"]));
        assert_eq!(s.take_outside(), ["the database"]);
        // A script may reach further; asking a web service for something changes nothing there.
        let told = |s: &mut Session, line: &str| {
            s.execute("logic.set", &json!({"target": id, "script": format!("on go\n  {line}\nend go")})).unwrap();
            s.execute("logic.try", &json!({"target": id, "handler": "go"})).unwrap()["outside"].clone()
        };
        assert_eq!(told(&mut s, "get url \"https://example.com/a\""), json!([]));
        assert_eq!(told(&mut s, "copy file \"a.txt\" to \"b.txt\""), json!(["files"]));
        assert_eq!(told(&mut s, "query \"with x as (select 1) select * from x\""), json!([]));
        assert_eq!(told(&mut s, "query \"delete from t\""), json!(["the database"]));
    }

    #[test]
    fn an_agent_cannot_try_its_own_proposal_but_the_person_can() {
        let mut s = Session::untitled();
        let id = text(&mut s, json!([]));
        s.set_agent(true);
        s.execute("logic.set", &json!({"target": id, "rules": [{"event": "mouseUp", "actions": [set("ran")]}]})).unwrap();
        assert!(s.execute("logic.try", &json!({"target": id, "rule": 0})).is_err());
        assert_eq!(shows(&s, id), "before");
        s.set_agent(false);
        s.execute("logic.try", &json!({"target": id, "rule": 0})).unwrap();
        assert_eq!(shows(&s, id), "ran");
    }
}
