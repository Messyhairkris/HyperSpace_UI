//! Calls ([`hs_runtime::calls`]) in an open stack: whether other programs run and which windows are open, and the
//! functions in the stack's own file. A rule and a script call them as they call a function of the stack's own, which
//! comes first when it has the same name.
//!
//! As with programs, the stack has to be one that works with this computer, and the person has to have allowed it: once
//! to look at what is open, and once for the file with its own calls. They are asked when the stack opens, or is first
//! used. What is refused meanwhile fails with words that say so; it is not done later.

use std::path::PathBuf;

use hs_doc::{Action, Logic, Manner, Stack, Value};
use hs_runtime::calls::{Look, MOST_GIVEN, OwnCall, calls_in, look, mentions};

use crate::programs::State;
use crate::script::text_of;
use crate::{EngineError, Result, Session};

/// What the person allows by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// To see which programs run and which windows are open.
    Look,
    /// To use the functions in the stack's own file.
    Own,
}

/// What is kept when somebody allows a stack to look ([`hs_doc::Connection::agreed`] is a list as well, and never this one).
pub(crate) const LOOK: &str = "[\"look\"]";

fn refused<T>(why: impl Into<String>) -> Result<T> {
    Err(EngineError::Refused(why.into()))
}

/// The file with the stack's own calls, when it says it has one.
pub fn file(s: &Session) -> Option<PathBuf> {
    let name = s.stack().calls.trim();
    (!name.is_empty() && s.stack().works_with_computer).then(|| s.home().join(name))
}

/// What the person agrees to.
fn agreed(s: &Session, kind: Kind) -> Option<String> {
    match kind {
        Kind::Look => Some(LOOK.to_string()),
        Kind::Own => file(s).map(|f| serde_json::json!(["calls", f.display().to_string()]).to_string()),
    }
}

pub fn allowed(s: &Session, kind: Kind) -> bool {
    agreed(s, kind).is_some_and(|a| s.allowed.contains(&a))
}

/// The functions in the stack's own file; none when it has no file, and why when that cannot be read.
pub fn own(s: &Session) -> std::result::Result<Vec<OwnCall>, String> {
    match file(s) {
        Some(f) => s.host.own_calls(&f).map(|words| calls_in(&words)).map_err(|e| e.to_string()),
        None => Ok(Vec::new()),
    }
}

/// Every text of `logic` that is, or may be, written in the language.
fn texts(logic: &Logic) -> Vec<String> {
    fn all(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::String(t) => out.push(t.clone()),
            serde_json::Value::Array(a) => a.iter().for_each(|v| all(v, out)),
            serde_json::Value::Object(o) => o.values().for_each(|v| all(v, out)),
            _ => {}
        }
    }
    let mut out = vec![logic.script.clone()];
    for r in &logic.rules {
        out.push(r.condition.clone());
        r.actions.iter().for_each(|a| all(&serde_json::to_value(a).unwrap_or_default(), &mut out));
    }
    out
}

/// Whether `logic` asks about other programs. What it asks about a connection of the stack is known without looking.
pub(crate) fn looks(stack: &Stack, logic: &Logic) -> bool {
    let known = |g: &str| stack.connection(g).is_some_and(|c| c.manner != Manner::Opens);
    let about_one_of_its_own = |l: &Look, given: Option<&str>| l.name == "isRunning" && given.is_some_and(known);
    let blocks = logic.rules.iter().flat_map(|r| &r.actions).filter_map(|a| match a {
        Action::Call { call, give } => look(call).map(|l| (l, give.first().map(String::as_str))),
        _ => None,
    });
    let written = texts(logic).iter().any(|t| {
        // The name alone, in a block that calls it, is dealt with there.
        look(t).is_none() && hs_runtime::calls::LOOKS.iter().any(|l| mentions(t, l.name).into_iter().any(|g| !about_one_of_its_own(l, g)))
    });
    written || blocks.into_iter().any(|(l, given)| !about_one_of_its_own(l, given))
}

/// Whether anything in the stack asks about other programs.
fn stack_looks(stack: &Stack) -> bool {
    let mut found = looks(stack, &stack.logic);
    let parts = stack.backgrounds.iter().map(|b| (&b.logic, &b.widgets)).chain(stack.cards.iter().map(|c| (&c.logic, &c.widgets)));
    for (logic, widgets) in parts {
        found |= looks(stack, logic);
        widgets.iter().for_each(|w| w.walk(&mut |w| found |= looks(stack, &w.logic)));
    }
    found
}

/// What the stack would use and has not been allowed, nor refused since it was opened: what the person is asked when it
/// opens, and before it is used.
pub fn wishes(s: &Session) -> Vec<Kind> {
    if s.may_reach_out().is_err() || !s.host.can_call() {
        return Vec::new();
    }
    let mut all = Vec::new();
    let open = |kind| !allowed(s, kind) && !s.programs.calls_declined.contains(&kind);
    if open(Kind::Look) && stack_looks(s.stack()) {
        all.push(Kind::Look);
    }
    if open(Kind::Own) && own(s).is_ok_and(|all| !all.is_empty()) {
        all.push(Kind::Own);
    }
    all
}

/// The call named `name`, given `values`; `None` when there is none of that name.
pub(crate) fn call(s: &mut Session, name: &str, values: &[Value]) -> Option<Result<Value>> {
    let mine = own(s);
    let found = mine.as_ref().ok().and_then(|all| all.iter().find(|c| c.name.eq_ignore_ascii_case(name)).cloned());
    Some(match (found, look(name), mine) {
        (Some(c), ..) => one_of_its_own(s, &c, values),
        (None, Some(l), _) => ask(s, l, values),
        // It may well be in the file.
        (None, None, Err(why)) => refused(format!("there is no `{name}`, and the stack's own calls cannot be read: {why}")),
        (None, None, Ok(_)) => return None,
    })
}

/// What is given, in AutoHotkey's words: a yes is 1.
fn given(name: &str, takes: usize, needs: usize, values: &[Value]) -> Result<Vec<String>> {
    let mut words: Vec<String> = values.iter().map(|v| if let Value::Bool(b) = v { u8::from(*b).to_string() } else { text_of(v) }).collect();
    // What a block leaves empty at the end is not given.
    while words.len() > needs && words.last().is_some_and(String::is_empty) {
        words.pop();
    }
    let many = |n: usize| format!("{n} value{}", if n == 1 { "" } else { "s" });
    if words.len() < needs {
        return refused(format!("{name} takes {}, and is given {}", many(needs), words.len()));
    }
    if words.len() > takes {
        return refused(format!("{name} takes {} at most, and is given {}", many(takes), words.len()));
    }
    Ok(words)
}

fn may(s: &mut Session, kind: Kind) -> Result<()> {
    s.may_reach_out()?;
    if allowed(s, kind) {
        return Ok(());
    }
    if s.programs.somebody && !s.programs.calls_declined.contains(&kind) {
        s.programs.calls_asked.insert(kind);
    }
    let what = match kind {
        Kind::Look => "look at other programs and windows".to_string(),
        Kind::Own => format!("use the calls in {}", s.stack().calls),
    };
    refused(format!("this stack is not allowed to {what} yet: the person has to allow it first"))
}

fn ask(s: &mut Session, l: &Look, values: &[Value]) -> Result<Value> {
    let mut give = given(l.name, l.takes.len(), l.needs, values)?;
    if l.name == "isRunning"
        && let Some(c) = give.first().and_then(|n| s.stack().connection(n))
    {
        // One with a window of its own was left alone when it was started: only Windows knows.
        if c.manner != Manner::Opens {
            return Ok(Value::Bool(s.programs.status(&c.name).is_some_and(|st| st.state == State::Running)));
        }
        give = vec![c.program.clone()];
    }
    let answer = |said: &str| if l.yes_or_no { Value::Bool(said == "1") } else { Value::Text(said.to_string()) };
    // A try-out finds nothing open, and goes on.
    if s.until.is_some() {
        return Ok(answer(""));
    }
    may(s, Kind::Look)?;
    s.host.call(None, l.name, &give).map(|said| answer(&said)).map_err(|e| EngineError::Refused(e.to_string()))
}

fn one_of_its_own(s: &mut Session, c: &OwnCall, values: &[Value]) -> Result<Value> {
    let give = given(&c.name, c.takes.len().min(MOST_GIVEN), c.needs, values)?;
    if s.until.is_some() {
        return Ok(Value::Text(String::new()));
    }
    may(s, Kind::Own)?;
    let own = file(s);
    let said = s.host.call(own.as_deref(), &c.name, &give).map_err(|e| EngineError::Refused(e.to_string()))?;
    s.reached("another program");
    Ok(Value::Text(said))
}

impl Session {
    /// The person allows it for this stack. A front end calls this, never a command.
    pub fn allow_calls(&mut self, kind: Kind) -> Result<()> {
        self.may_reach_out()?;
        let Some(agreed) = agreed(self, kind) else { return refused("this stack has no calls of its own") };
        self.programs.calls_asked.remove(&kind);
        self.programs.calls_declined.remove(&kind);
        if self.allowed.insert(agreed) {
            self.keep_allowed();
        }
        self.renew_host();
        Ok(())
    }

    /// The person does not allow it now, and is not asked again while the stack is open: they can still allow it themselves.
    pub fn decline_calls(&mut self, kind: Kind) {
        self.programs.calls_asked.remove(&kind);
        self.programs.calls_declined.insert(kind);
    }

    /// The person takes back what they allowed.
    pub fn forbid_calls(&mut self, kind: Kind) {
        if let Some(agreed) = agreed(self, kind) {
            self.allowed.remove(&agreed);
        }
        self.keep_allowed();
        self.renew_host();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};

    use hs_doc::{Value, WidgetId};
    use hs_runtime::host::{HttpResponse, Rows};
    use hs_runtime::{Capability, Host, HostError, Permissions};
    use serde_json::{Value as Json, json};

    use super::Kind;
    use crate::Session;

    thread_local! {
        /// The programs that run, and what was asked.
        static RUNS: RefCell<Vec<String>> = RefCell::default();
        static ASKED: RefCell<Vec<String>> = RefCell::default();
    }

    /// Stands in for AutoHotkey.
    struct Fake(Permissions);
    type Did<T> = Result<T, HostError>;

    impl Host for Fake {
        fn permissions(&self) -> Permissions {
            self.0
        }
        fn read_text(&mut self, _: &str) -> Did<String> {
            Err(HostError::Unsupported("files"))
        }
        fn write_text(&mut self, _: &str, _: &str) -> Did<()> {
            Err(HostError::Unsupported("files"))
        }
        fn copy_file(&mut self, _: &str, _: &str) -> Did<()> {
            Err(HostError::Unsupported("files"))
        }
        fn extract_archive(&mut self, _: &str, _: &str) -> Did<u64> {
            Err(HostError::Unsupported("files"))
        }
        fn query(&mut self, _: &str, _: &[Value]) -> Did<Rows> {
            Ok(Rows::default())
        }
        fn http(&mut self, _: &str, _: &str, _: &str) -> Did<HttpResponse> {
            Err(HostError::Unsupported("http"))
        }
        fn play_sound(&mut self, _: &str) -> Did<()> {
            Ok(())
        }
        fn find_program(&self, program: &str, _: &Path) -> Option<PathBuf> {
            Some(Path::new("/bin").join(program))
        }
        fn can_call(&self) -> bool {
            true
        }
        fn call(&mut self, own: Option<&Path>, name: &str, give: &[String]) -> Did<String> {
            self.0.check(if own.is_some() { Capability::Programs } else { Capability::Look })?;
            let file = own.map(|f| format!("{}: ", f.file_name().unwrap().to_string_lossy())).unwrap_or_default();
            ASKED.with_borrow_mut(|a| a.push(format!("{file}{name}({})", give.join("|"))));
            let runs = |p: &str| RUNS.with_borrow(|r| r.iter().any(|x| x == p));
            match (name, give) {
                ("isRunning" | "windowOpen", [p]) => Ok(u8::from(runs(p)).to_string()),
                ("windowTitle", []) => Ok("In front".into()),
                ("fails", _) => Err(HostError::Failed("fails: no good".into())),
                (_, give) => Ok(format!("<{}>", give.join("+"))),
            }
        }
        fn own_calls(&self, file: &Path) -> Did<String> {
            if file.ends_with("mine.ahk") {
                return Ok("join(a, b := 1) {\n}\nfails() {\n}\nwindowTitle(x) {\n}\n".into());
            }
            Err(HostError::Failed(format!("there is no file {}", file.display())))
        }
    }

    fn run(s: &mut Session, cmd: &str, p: Json) -> Json {
        s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"))
    }

    fn asked() -> Vec<String> {
        ASKED.with_borrow_mut(std::mem::take)
    }

    fn runs(programs: &[&str]) {
        RUNS.set(programs.iter().map(ToString::to_string).collect());
    }

    /// A stack that works with this computer, somebody to be asked, a text "Said" and a button "Go".
    fn tool() -> Session {
        let mut s = Session::untitled();
        s.set_host_factory(|p, _, _| Box::new(Fake(p)));
        s.programs.somebody = true;
        s.work_with_computer(true);
        for (kind, name) in [("text", "Said"), ("button", "Go")] {
            run(&mut s, "widget.add", json!({"kind": kind, "name": name, "props": {"text": ""}}));
        }
        s
    }

    fn id(s: &Session, name: &str) -> WidgetId {
        crate::cmd::browse::object_named(s, name).unwrap()
    }

    fn said(s: &Session) -> String {
        s.stack().widget_value(s.current, id(s, "Said"), "text").as_text()
    }

    fn does(s: &mut Session, script: &str) {
        let go = id(s, "Go").0;
        run(s, "logic.set", json!({"target": go, "rules": [], "script": format!("on mouseUp\n{script}\nend mouseUp")}));
    }

    fn rules(s: &mut Session, rules: Json) {
        let go = id(s, "Go").0;
        run(s, "logic.set", json!({"target": go, "script": "", "rules": rules}));
    }

    fn press(s: &mut Session) -> crate::Result<Json> {
        let go = id(s, "Go").0;
        s.execute("message.send", &json!({"target": go, "message": "mouseUp"}))
    }

    fn mode(s: &mut Session, mode: &str) {
        run(s, "mode.set", json!({"mode": mode}));
    }

    fn says(what: &str) -> Json {
        json!({"do": "setProperty", "target": {"object": "named", "name": "Said"}, "property": "text", "value": what})
    }

    #[test]
    fn looking_is_allowed_once_and_refused_with_words() {
        let mut s = tool();
        assert!(super::wishes(&s).is_empty(), "nothing in it asks");
        does(&mut s, "if isRunning(\"notepad.exe\") then put \"yes\" into text \"Said\"\nelse put \"no\" into text \"Said\"");
        assert_eq!(super::wishes(&s), [Kind::Look]);
        mode(&mut s, "browse");
        let why = press(&mut s).unwrap_err().to_string();
        assert!(why.contains("is not allowed to look at other programs") && asked().is_empty(), "{why}");
        assert_eq!(s.programs.calls_asked.iter().copied().collect::<Vec<_>>(), [Kind::Look]);
        // Not now: it is refused as before, and nobody is asked again.
        s.decline_calls(Kind::Look);
        assert!(press(&mut s).is_err() && s.programs.calls_asked.is_empty());
        mode(&mut s, "edit");
        assert!(super::wishes(&s).is_empty());
        mode(&mut s, "browse");
        assert!(press(&mut s).is_err() && s.programs.calls_asked.is_empty(), "nor when it is used again");
        s.allow_calls(Kind::Look).unwrap();
        assert!(super::wishes(&s).is_empty() && s.host.permissions().look && !s.host.permissions().programs, "it starts no program");
        runs(&[]);
        press(&mut s).unwrap();
        assert_eq!((said(&s).as_str(), asked()), ("no", vec!["isRunning(notepad.exe)".to_string()]));
        runs(&["notepad.exe"]);
        press(&mut s).unwrap();
        assert_eq!(said(&s), "yes");
        s.forbid_calls(Kind::Look);
        assert!(press(&mut s).is_err() && !s.host.permissions().look);
        // One that only plays sees nothing, whatever was allowed.
        s.allow_calls(Kind::Look).unwrap();
        s.work_with_computer(false);
        assert!(press(&mut s).unwrap_err().to_string().contains("plays inside HyperSpace"));
        assert!(super::wishes(&s).is_empty() && s.allow_calls(Kind::Look).is_err());
    }

    #[test]
    fn conditions_values_and_blocks_ask_as_scripts_do() {
        let mut s = tool();
        s.allow_calls(Kind::Look).unwrap();
        runs(&["Notepad"]);
        rules(
            &mut s,
            json!([
                {"event": "mouseUp", "condition": "windowOpen(\"Notepad\") and not isRunning(\"x\")", "actions": [says("= \"open, \" & windowTitle()")]},
                {"event": "mouseUp", "condition": "= windowOpen(\"Other\")", "actions": [says("never")]}
            ]),
        );
        mode(&mut s, "browse");
        press(&mut s).unwrap();
        assert_eq!(said(&s), "open, In front");
        // A block asks, and the result is a yes or a no.
        let ask = json!({"do": "call", "call": "isrunning", "give": ["= \"Note\" & \"pad\""]});
        rules(&mut s, json!([{"event": "mouseUp", "actions": [ask, says("= if(the result, \"runs\", \"does not\")")]}]));
        press(&mut s).unwrap();
        assert_eq!(said(&s), "runs");
        // Too little and too much is said; what is left empty at the end is nothing.
        for (script, why) in [("get isRunning()", "takes 1 value, and is given 0"), ("get isRunning(1, 2)", "takes 1 value at most, and is given 2")]
        {
            does(&mut s, script);
            assert!(press(&mut s).unwrap_err().to_string().contains(why));
        }
        does(&mut s, "put windowTitle(\"\") into text \"Said\"");
        press(&mut s).unwrap();
        assert_eq!(asked().last().unwrap(), "windowTitle()");
        // A handler of the stack's own of that name comes first.
        run(&mut s, "logic.set", json!({"target": "card", "script": "on isRunning what\n  return \"mine\"\nend isRunning"}));
        does(&mut s, "put isRunning(\"Notepad\") into text \"Said\"");
        press(&mut s).unwrap();
        assert_eq!(said(&s), "mine");
    }

    #[test]
    fn a_connection_of_its_own_is_known_without_looking() {
        let mut s = tool();
        run(&mut s, "connection.set", json!({"name": "Backup", "command": "copier"}));
        does(&mut s, "put isRunning(\"backup\") into text \"Said\"");
        assert!(super::wishes(&s).is_empty(), "nobody has to be asked for that");
        mode(&mut s, "browse");
        press(&mut s).unwrap();
        assert_eq!((said(&s).as_str(), asked().len()), ("false", 0));
        rules(&mut s, json!([{"event": "mouseUp", "actions": [{"do": "call", "call": "isRunning", "give": ["Backup"]}, says("= the result")]}]));
        assert!(super::wishes(&s).is_empty());
        rules(&mut s, json!([{"event": "mouseUp", "actions": [{"do": "call", "call": "isRunning", "give": ["other.exe"]}]}]));
        assert_eq!(super::wishes(&s), [Kind::Look]);
        // One that was opened and left alone is looked for by its program.
        run(&mut s, "connection.set", json!({"name": "Paper", "command": "C:/x/write.exe new", "manner": "opens"}));
        does(&mut s, "put isRunning(\"Paper\") into text \"Said\"");
        assert_eq!(super::wishes(&s), [Kind::Look]);
        s.allow_calls(Kind::Look).unwrap();
        runs(&["C:/x/write.exe"]);
        press(&mut s).unwrap();
        assert_eq!(said(&s), "true");
    }

    #[test]
    fn the_rest_waits_until_it_is_so() {
        let mut s = tool();
        s.allow_calls(Kind::Look).unwrap();
        run(&mut s, "card.new", json!({}));
        run(&mut s, "card.go", json!({"to": "first"}));
        runs(&[]);
        let block = json!([{"event": "mouseUp", "actions": [says("waits"), {"do": "waitUntil", "condition": "isRunning(\"x\")"}, says("there")]}]);
        rules(&mut s, block.clone());
        mode(&mut s, "browse");
        press(&mut s).unwrap();
        run(&mut s, "browse.clock", json!({"dt": 1.1}));
        assert_eq!((said(&s).as_str(), asked().len()), ("waits", 5), "it looks four times a second");
        runs(&["x"]);
        run(&mut s, "browse.clock", json!({"dt": 0.3}));
        assert_eq!(said(&s), "there");
        // In a script, with what it has so far; and there at once, it does not wait.
        does(&mut s, "put 3 into n\nput n into text \"Said\"\nwait until not isRunning(\"x\") or n > 5\nput n + 1 into text \"Said\"");
        press(&mut s).unwrap();
        run(&mut s, "browse.clock", json!({"dt": 2}));
        assert_eq!(said(&s), "3");
        runs(&[]);
        run(&mut s, "browse.clock", json!({"dt": 0.5}));
        assert_eq!(said(&s), "4");
        press(&mut s).unwrap();
        assert_eq!(said(&s), "4");
        // Whoever leaves the card does not wait any longer, and what was to come after is not done.
        for script in [None, Some("put \"waits\" into text \"Said\"\nwait until isRunning(\"x\")\nput \"there\" into text \"Said\"")] {
            match script {
                Some(script) => does(&mut s, script),
                None => rules(&mut s, block.clone()),
            }
            press(&mut s).unwrap();
            run(&mut s, "card.go", json!({"to": "next"}));
            run(&mut s, "card.go", json!({"to": "first"}));
            run(&mut s, "browse.clock", json!({"dt": 5}));
            assert_eq!(said(&s), "waits", "{script:?}");
        }
        // Not filled in yet, it says so; and while a stack is edited nothing waits.
        rules(&mut s, json!([{"event": "mouseUp", "actions": [{"do": "waitUntil", "condition": " "}]}]));
        assert!(press(&mut s).unwrap_err().to_string().contains("what it waits for"));
        mode(&mut s, "edit");
        rules(&mut s, block);
        press(&mut s).unwrap();
        assert_eq!(said(&s), "there");
    }

    #[test]
    fn a_file_of_its_own_adds_calls() {
        let mut s = tool();
        assert!(s.execute("calls.set", &json!({"file": "mine.exe"})).is_err());
        let r = run(&mut s, "calls.set", json!({"file": "mine.ahk"}));
        assert_eq!(r["functions"][0], json!({"name": "join", "takes": ["a", "b"]}));
        assert_eq!(super::wishes(&s), [Kind::Own]);
        does(&mut s, "put join(\"x\", true) into text \"Said\"");
        mode(&mut s, "browse");
        // To look is another thing.
        s.allow_calls(Kind::Look).unwrap();
        assert!(press(&mut s).unwrap_err().to_string().contains("is not allowed to use the calls in mine.ahk"));
        s.allow_calls(Kind::Own).unwrap();
        press(&mut s).unwrap();
        assert_eq!((said(&s).as_str(), asked()), ("<x+1>", vec!["mine.ahk: join(x|1)".to_string()]));
        // On a line of its own, and in place of one of HyperSpace's.
        does(&mut s, "join \"only\"\nput the result && windowTitle(\"w\") into text \"Said\"");
        press(&mut s).unwrap();
        assert_eq!((said(&s).as_str(), asked()), ("<only> <w>", vec!["mine.ahk: join(only)".to_string(), "mine.ahk: windowTitle(w)".into()]));
        does(&mut s, "get fails()");
        assert!(press(&mut s).unwrap_err().to_string().contains("fails: no good"));
        does(&mut s, "get join()");
        assert!(press(&mut s).unwrap_err().to_string().contains("join takes 1 value, and is given 0"));
        let list = run(&mut s, "connection.list", json!({}));
        assert_eq!((list["calls"]["allowed"].clone(), list["calls"]["look"].clone()), (json!(true), json!(true)));
        // Another file is another matter; one that is not there says so.
        run(&mut s, "calls.set", json!({"file": "gone.ahk"}));
        does(&mut s, "get join(1)");
        let why = press(&mut s).unwrap_err().to_string();
        assert!(why.contains("there is no `join`") && why.contains("there is no file"), "{why}");
        assert!(!super::allowed(&s, Kind::Own));
        run(&mut s, "calls.set", json!({"file": ""}));
        assert!(press(&mut s).unwrap_err().to_string().contains("there is no function `join`"));
        s.work_with_computer(false);
        assert!(s.execute("calls.set", &json!({"file": "mine.ahk"})).is_err());
    }

    #[test]
    fn the_check_and_a_try_out_know_the_calls() {
        let mut s = tool();
        run(&mut s, "calls.set", json!({"file": "mine.ahk"}));
        does(&mut s, "wait until isRunning(\"a\")\njoin 1\nput windowOpen(\"b\") into text \"Said\"");
        let words = |r: &Json, key: &str| r[key].as_array().unwrap().iter().map(|p| p["message"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let r = run(&mut s, "stack.check", json!({}));
        assert_eq!((words(&r, "problems"), words(&r, "warnings")), (vec![], vec![]));
        assert!(r["uses"].as_array().unwrap().contains(&json!("look")), "{r}");
        rules(
            &mut s,
            json!([{"event": "mouseUp", "condition": "isRunnin(\"x\")", "actions": [
                {"do": "call", "call": "jon"}, {"do": "call", "call": ""}, {"do": "waitUntil", "condition": ""}]}]),
        );
        let found = words(&run(&mut s, "stack.check", json!({})), "problems").join("\n");
        for one in ["no function `isRunnin`", "no call `jon`", "not say yet what is asked", "not say yet what it waits for"] {
            assert!(found.contains(one), "{one}: {found}");
        }
        rules(&mut s, json!([]));
        let text = id(&s, "Said").0;
        run(&mut s, "logic.set", json!({"target": text, "formulas": {"text": "= isRunning(\"x\")"}}));
        assert!(words(&run(&mut s, "stack.check", json!({})), "problems")[0].contains("only a rule or a script can"));
        run(&mut s, "logic.set", json!({"target": text, "formulas": {}}));
        // Tried without a person, nothing is open, nobody is asked, and nothing fails.
        does(&mut s, "if isRunning(\"a\") then put 1 / 0 into text \"Said\"\njoin 1\nput windowTitle(\"b\") into text \"Said\"");
        s.allow_calls(Kind::Look).unwrap();
        let r = run(&mut s, "stack.try", json!({}));
        assert_eq!((r["failed"].clone(), asked().len()), (json!([]), 0), "{r}");
        // In a stack that only plays it is a problem, and in one whose file is gone something to know.
        s.work_with_computer(false);
        assert!(words(&run(&mut s, "stack.check", json!({})), "problems").iter().any(|p| p.starts_with("asks about other programs")));
        s.work_with_computer(true);
        run(&mut s, "calls.set", json!({"file": "gone.ahk"}));
        assert!(words(&run(&mut s, "stack.check", json!({})), "warnings").iter().any(|p| p.contains("its own calls cannot be read")));
    }
}
