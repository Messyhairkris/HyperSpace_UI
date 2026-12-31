//! Connections: the programs a stack may start, and starting, telling and stopping them ([`crate::programs`]).
//!
//! An agent may write a connection, as it may write a rule. It cannot make a stack one that works with this computer,
//! nor allow a program: those are the person's, and no command does them.

use hs_doc::connection::{Manner, words};
use hs_doc::{Connection, WidgetId};
use hs_runtime::shortcut::Shortcut;
use serde_json::{Value as Json, json};

use super::CommandSpec;
use super::browse::object_named;
use super::params::{opt_bool, opt_str, opt_u64, parse, req_str};
use crate::calls::{Kind, agreed_shortcut};
use crate::programs::{self, By, State, wants};
use crate::{EngineError, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "connection.set",
            "Set connection",
            "{name, command?, manner?: \"runs\"|\"talks\"|\"opens\", folder?, say?, atStart?: bool, every?: seconds, into?: an object's id or name or null, newest?: bool, table?, lines?: bool, errors?: bool} (a program on this computer the stack can start: made when there is no connection of that name, else changed. `command` is typed as in a terminal, quotes round what has spaces: git status --short; no shell reads it, so no pipes and no >. It may have blanks, {{Folder}}: what the object of that name on the card holds, or a global. manner: runs - it does something and ends; talks - it goes on and is told more; opens - it has a window of its own and is left alone. say: what it is told at the start, as if typed. folder: where it works, from the stack's own. atStart: with the app; every: again so many seconds after it ended. into: the object that shows what it says, only the newest line with newest. table: keeps it in the stack's database: what it says is CSV or JSON, or with lines each line is a row (at, said). errors: what it says about trouble counts too. Only in a stack that works with this computer, which only a person can make it; and only a person can allow a program to start; returns {name})",
            true,
            set
        ),
        spec!("connection.delete", "Delete connection", "{name} (its program ends; its table stays as it is)", true, delete),
        spec!(
            "connection.list",
            "List connections",
            "{} (returns {worksWithComputer, calls: {look: whether the person has allowed it to ask about other programs, with isRunning, windowOpen, windowInFront, windowTitle and windowPlace, windows: and to take their windows in hand, with windowToFront, windowSnap, windowMove, windowMinimize, windowOnTop and windowClose, shortcuts: [{shortcut, allowed, heard: now, error?}] its rules name, file: the one with its own calls or null, allowed, functions: [{name, takes: [name]}], error?}, connections: [{name, command, manner, folder, say, atStart, every, into, newest, table, lines, errors, blanks, file: where the program is on this computer or null, allowed, status?: {state: asking|running|done|opened|stopped|failed, at: seconds since 1970, number?: what it gave at its end, error?, said: [the last lines]}}]})",
            false,
            list
        ),
        spec!(
            "calls.set",
            "Set calls",
            "{file} (the file with the stack's own calls, from its folder, or empty for none: functions written in AutoHotkey, version 1, which rules and scripts call by their names, as mine(\"a\"), and in a rule's block {do: \"call\", call: \"mine\", give: [\"a\"]}. The file is written by a person, and they are asked before it is used; only in a stack that works with this computer; returns {functions: [{name, takes}]})",
            true,
            set_calls
        ),
        spec!(
            "connection.start",
            "Start program",
            "{name} (starts the connection's program and goes on; one that runs already is left as it is. The person is asked first when they have not allowed it yet, and it is refused where nobody can be asked; returns {state})",
            false,
            start
        ),
        spec!("connection.tell", "Tell program", "{name, text} (a line, as if it were typed, to a program that runs)", false, tell),
        spec!("connection.stop", "Stop program", "{name} (ends it and whatever it has started)", false, stop),
        spec!(
            "connection.listen",
            "Listen to programs",
            "{} (deals with what programs have said since: shows and keeps it, and tells the card programSaid and programDone; and with shortcuts that were pressed; a front end runs it when there is something; returns {heard: lines and shortcuts, errors: [message], told: [message] of failures the stack's own error rule dealt with}; not an undo step)",
            false,
            listen
        ),
    ]
}

/// The longest name, as a rule's list has room for it.
const NAME_MAX: usize = 60;

fn set(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "connection.set";
    let bad = |msg: String| Err(EngineError::BadParams { cmd: ID, msg });
    let name = req_str(ID, p, "name")?.trim().to_string();
    if name.is_empty() || name.chars().count() > NAME_MAX || name.contains(char::is_control) {
        return bad(format!("give the connection a `name` of at most {NAME_MAX} letters"));
    }
    if !s.stack().works_with_computer {
        return Err(EngineError::Refused(
            "this stack plays inside HyperSpace and can start no program. Only a person can make it one that works with this computer, in File > Connections".into(),
        ));
    }
    let found = s.stack().connection(&name).cloned();
    let new = found.is_none();
    let mut c = found.unwrap_or_else(|| Connection { name: name.clone(), ..Connection::default() });
    if let Some(command) = opt_str(ID, p, "command")? {
        let mut all = words(command).into_iter();
        let Some(program) = all.next().filter(|w| !w.trim().is_empty()) else { return bad("`command` begins with a program".into()) };
        if program.contains("{{") {
            return bad("the program itself cannot be a blank: what is started never depends on what somebody types".into());
        }
        (c.program, c.give) = (program, all.collect());
    }
    if c.program.is_empty() {
        return bad("a new connection needs a `command`".into());
    }
    if let Some(m) = p.get("manner").filter(|m| !m.is_null()) {
        c.manner = parse::<Manner>(ID, "manner", m)?;
    }
    for (key, of) in [("folder", &mut c.folder), ("say", &mut c.say), ("table", &mut c.table)] {
        if let Some(text) = opt_str(ID, p, key)? {
            *of = if key == "say" { text.to_string() } else { text.trim().to_string() };
        }
    }
    for (key, of) in [("atStart", &mut c.at_start), ("newest", &mut c.newest), ("lines", &mut c.lines), ("errors", &mut c.errors)] {
        if let Some(on) = opt_bool(ID, p, key)? {
            *of = on;
        }
    }
    if let Some(every) = opt_u64(ID, p, "every")? {
        c.every = u32::try_from(every).unwrap_or(u32::MAX);
    }
    match p.get("into") {
        None => {}
        Some(Json::Null) => c.into = None,
        Some(Json::String(n)) if n.trim().is_empty() => c.into = None,
        Some(Json::String(n)) => {
            c.into = Some(object_named(s, n.trim()).ok_or_else(|| EngineError::NotFound(format!("no object named `{}` on this card", n.trim())))?);
        }
        Some(v) => {
            let id = WidgetId(parse::<u64>(ID, "into", v)?);
            s.stack().find_widget(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
            c.into = Some(id);
        }
    }
    // One that is left on its own is not listened to.
    if c.manner == Manner::Opens && (!c.say.is_empty() || c.into.is_some() || !c.table.is_empty()) {
        return bad("a program with a window of its own is left alone: it is told nothing, and what it says is not heard".into());
    }
    let st = s.stack_mut();
    if new {
        st.connections.push(c);
    } else if let Some(slot) = st.connections.iter_mut().find(|o| o.name == c.name) {
        *slot = c;
    }
    let name = s.stack().connection(&name).map(|c| c.name.clone()).unwrap_or(name);
    Ok(json!({"name": name}))
}

fn named(s: &Session, p: &Json, cmd: &'static str) -> Result<String> {
    let name = req_str(cmd, p, "name")?;
    let found = s.stack().connection(name).map(|c| c.name.clone());
    found.ok_or_else(|| EngineError::NotFound(format!("connection \"{}\"", name.trim())))
}

fn delete(s: &mut Session, p: &Json) -> Result<Json> {
    let name = named(s, p, "connection.delete")?;
    programs::stop(s, &name)?;
    s.stack_mut().connections.retain(|c| c.name != name);
    Ok(Json::Null)
}

/// How it is with a program, for `connection.list` and `connection.start`.
fn state(st: &State) -> Json {
    match st {
        State::Asking => json!({"state": "asking"}),
        State::Running => json!({"state": "running"}),
        State::Done(number) => json!({"state": "done", "number": number}),
        State::Opened => json!({"state": "opened"}),
        State::Stopped => json!({"state": "stopped"}),
        State::Failed(why) => json!({"state": "failed", "error": why}),
    }
}

/// The functions of the stack's own file, and why there are none when it cannot be read.
fn functions(s: &Session) -> (Json, Option<String>) {
    match crate::calls::own(s) {
        Ok(all) => (all.iter().map(|c| json!({"name": c.name, "takes": c.takes})).collect(), None),
        Err(why) => (json!([]), Some(why)),
    }
}

fn set_calls(s: &mut Session, p: &Json) -> Result<Json> {
    let file = req_str("calls.set", p, "file")?.trim().to_string();
    if !s.stack().works_with_computer {
        return Err(EngineError::Refused(
            "this stack plays inside HyperSpace and has no calls of its own. Only a person can make it one that works with this computer, in File > Connections".into(),
        ));
    }
    let is_one = std::path::Path::new(&file).extension().is_some_and(|e| e.eq_ignore_ascii_case("ahk"));
    if !file.is_empty() && !is_one {
        return Err(EngineError::BadParams { cmd: "calls.set", msg: "`file` ends in .ahk: its functions are written in AutoHotkey".into() });
    }
    s.stack_mut().calls = file;
    // What was started with the file before is of no use any more.
    s.renew_host();
    Ok(json!({"functions": functions(s).0}))
}

/// How many of the last lines `connection.list` tells.
const TOLD: usize = 40;

fn list(s: &mut Session, _: &Json) -> Result<Json> {
    let one = |c: &Connection| {
        let mut v = json!({
            "name": c.name, "command": c.command(), "manner": c.manner, "folder": c.folder, "say": c.say, "atStart": c.at_start,
            "every": c.every, "into": c.into, "newest": c.newest, "table": c.table, "lines": c.lines, "errors": c.errors, "blanks": c.blanks(),
        });
        if let Ok(w) = wants(s, &c.name) {
            v["file"] = json!(w.file.map(|f| f.display().to_string()));
            v["allowed"] = json!(w.allowed);
        }
        if let Some(st) = s.programs.status(&c.name) {
            v["status"] = state(&st.state);
            v["status"]["at"] = json!(st.at);
            let last = st.lines.iter().filter(|l| l.by != By::Us).rev().take(TOLD).map(|l| l.text.as_str()).collect::<Vec<_>>();
            v["status"]["said"] = json!(last.into_iter().rev().collect::<Vec<_>>());
        }
        v
    };
    let all: Vec<Json> = s.stack().connections.iter().map(one).collect();
    let (functions, error) = functions(s);
    let file = crate::calls::file(s).map(|f| f.display().to_string());
    let may = |kind| crate::calls::allowed(s, kind);
    let shortcut = |k: Shortcut| {
        let mut v = json!({"shortcut": k.to_string(), "allowed": s.allowed.contains(&agreed_shortcut(k)), "heard": s.shortcuts.is_heard(k)});
        if let Some(why) = s.shortcuts.trouble(k) {
            v["error"] = json!(why);
        }
        v
    };
    let shortcuts: Vec<Json> = crate::shortcuts::named(s.stack()).into_iter().map(shortcut).collect();
    let mut calls = json!({
        "look": may(Kind::Look), "windows": may(Kind::Windows), "shortcuts": shortcuts, "file": file, "allowed": may(Kind::Own), "functions": functions,
    });
    if let Some(why) = error {
        calls["error"] = json!(why);
    }
    Ok(json!({"worksWithComputer": s.stack().works_with_computer, "calls": calls, "connections": all}))
}

fn start(s: &mut Session, p: &Json) -> Result<Json> {
    let name = named(s, p, "connection.start")?;
    programs::start(s, &name, false)?;
    Ok(s.programs.status(&name).map_or(Json::Null, |st| state(&st.state)))
}

fn tell(s: &mut Session, p: &Json) -> Result<Json> {
    let name = named(s, p, "connection.tell")?;
    let text = req_str("connection.tell", p, "text")?.to_string();
    programs::tell(s, &name, &text).map(|()| Json::Null)
}

fn stop(s: &mut Session, p: &Json) -> Result<Json> {
    let name = named(s, p, "connection.stop")?;
    programs::stop(s, &name).map(|()| Json::Null)
}

fn listen(s: &mut Session, _: &Json) -> Result<Json> {
    let went = programs::listen(s)?;
    Ok(json!({"heard": went.heard, "errors": went.errors, "told": went.told}))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::{Path, PathBuf};

    use hs_doc::{Value, WidgetId};
    use hs_runtime::grants::Grants;
    use hs_runtime::host::{Heard, HttpResponse, Launch, Rows, Running};
    use hs_runtime::{Host, HostError, Permissions};
    use serde_json::{Value as Json, json};

    use crate::{Mode, Output, Session};

    /// What the programs of a test are to say, and what became of them.
    #[derive(Default)]
    struct Stage {
        /// Heard next, by program.
        next: Vec<Heard>,
        started: Vec<Launch>,
        told: Vec<String>,
        stopped: usize,
        sql: Vec<String>,
        kept: BTreeMap<PathBuf, BTreeSet<String>>,
    }

    thread_local! {
        static STAGE: RefCell<Stage> = RefCell::default();
    }

    fn stage<T>(f: impl FnOnce(&mut Stage) -> T) -> T {
        STAGE.with_borrow_mut(f)
    }

    struct Actor;

    impl Running for Actor {
        fn heard(&mut self) -> Vec<Heard> {
            stage(|s| std::mem::take(&mut s.next))
        }
        fn tell(&mut self, text: &str) -> Result<(), HostError> {
            stage(|s| s.told.push(text.into()));
            Ok(())
        }
        fn no_more(&mut self) {
            stage(|s| s.told.push("(no more)".into()));
        }
        fn stop(&mut self) {
            stage(|s| {
                s.stopped += 1;
                s.next.push(Heard::Ended(None));
            });
        }
    }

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
        fn query(&mut self, sql: &str, args: &[Value]) -> Did<Rows> {
            let args: Vec<String> = args.iter().map(Value::as_text).collect();
            stage(|s| s.sql.push(format!("{sql} {}", args.join("|")).trim().to_string()));
            Ok(Rows::default())
        }
        fn http(&mut self, _: &str, _: &str, _: &str) -> Did<HttpResponse> {
            Err(HostError::Unsupported("http"))
        }
        fn play_sound(&mut self, _: &str) -> Did<()> {
            Ok(())
        }
        fn find_program(&self, program: &str, _: &Path) -> Option<PathBuf> {
            (program != "missing").then(|| Path::new("/bin").join(program))
        }
        fn start(&mut self, launch: &Launch) -> Did<Option<Box<dyn Running>>> {
            self.0.check(hs_runtime::Capability::Programs)?;
            if launch.program.ends_with("broken") {
                return Err(HostError::Failed("broken does not start".into()));
            }
            stage(|s| s.started.push(launch.clone()));
            Ok((!launch.on_its_own).then(|| Box::new(Actor) as Box<dyn Running>))
        }
    }

    /// Keeps what is allowed by file, without regard to what is in it.
    struct Shelf;

    impl Grants for Shelf {
        fn read(&mut self, path: &Path) -> BTreeSet<String> {
            stage(|s| s.kept.get(path).cloned().unwrap_or_default())
        }
        fn keep(&mut self, path: &Path, allowed: &BTreeSet<String>) -> Result<(), String> {
            stage(|s| s.kept.insert(path.into(), allowed.clone()));
            Ok(())
        }
    }

    fn run(s: &mut Session, cmd: &str, p: Json) -> Json {
        s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"))
    }

    /// A stack that works with this computer, with somebody there to be asked, a text "Said" and a button "Go".
    fn tool() -> Session {
        let mut s = Session::untitled();
        s.set_host_factory(|p, _, _| Box::new(Fake(p)));
        s.programs.somebody = true;
        s.work_with_computer(true);
        for (kind, name) in [("text", "Said"), ("field", "Folder"), ("button", "Go")] {
            run(&mut s, "widget.add", json!({"kind": kind, "name": name, "props": {"text": ""}}));
        }
        s
    }

    fn id(s: &Session, name: &str) -> WidgetId {
        super::object_named(s, name).unwrap()
    }

    fn text(s: &Session, name: &str) -> String {
        s.stack().widget_value(s.current, id(s, name), "text").as_text()
    }

    fn state(s: &mut Session, name: &str) -> Json {
        let all = run(s, "connection.list", json!({}));
        let one = all["connections"].as_array().unwrap().iter().find(|c| c["name"] == name).unwrap().clone();
        one["status"].clone()
    }

    /// The program says `heard`, and it is dealt with.
    fn hears(s: &mut Session, heard: Vec<Heard>) -> Json {
        stage(|st| st.next.extend(heard));
        if crate::programs::poll(s) { run(s, "connection.listen", json!({})) } else { Json::Null }
    }

    fn said(t: &str) -> Heard {
        Heard::Said(t.into())
    }

    fn press(s: &mut Session) -> crate::Result<Json> {
        let go = id(s, "Go").0;
        s.execute("message.send", &json!({"target": go, "message": "mouseUp"}))
    }

    fn does(s: &mut Session, script: &str) {
        let go = id(s, "Go").0;
        run(s, "logic.set", json!({"target": go, "script": format!("on mouseUp\n{script}\nend mouseUp")}));
    }

    fn browse(s: &mut Session) {
        run(s, "mode.set", json!({"mode": "browse"}));
    }

    #[test]
    fn a_stack_that_only_plays_starts_nothing_whatever_it_says() {
        let mut s = tool();
        run(&mut s, "connection.set", json!({"name": "Status", "command": "git status"}));
        s.allow_program("status").unwrap();
        s.work_with_computer(false);
        does(&mut s, "start program \"Status\"");
        browse(&mut s);
        assert!(press(&mut s).unwrap_err().to_string().contains("plays inside HyperSpace"));
        assert!(s.execute("connection.set", &json!({"name": "More", "command": "git log"})).unwrap_err().to_string().contains("Only a person"));
        assert!(s.allow_program("Status").is_err());
        assert_eq!(stage(|s| s.started.len()), 0);
        // Going back is a step like any other, with all that hangs on it.
        run(&mut s, "mode.set", json!({"mode": "edit"}));
        assert!(!s.host.permissions().programs);
        while !s.stack().works_with_computer {
            assert!(s.undo());
        }
        assert!(s.host.permissions().programs, "it was allowed");
        // The name of the file has to say it too.
        s.path = Some("C:/x/Status.stack".into());
        let why = s.execute("connection.start", &json!({"name": "Status"})).unwrap_err().to_string();
        assert!(why.contains("Status.stack") && why.contains(".toolstack"), "{why}");
        s.path = Some("C:/x/Status.toolstack".into());
        run(&mut s, "connection.start", json!({"name": "Status"}));
        assert_eq!(stage(|s| s.started.len()), 1);
        // An agent finds it as it is, and has no way to change it.
        assert_eq!(run(&mut s, "stack.info", json!({}))["worksWithComputer"], true);
        assert!(crate::all_commands().iter().all(|c| !c.params.contains("worksWithComputer?")));
    }

    #[test]
    fn each_program_is_allowed_once_and_what_wanted_it_waits() {
        let mut s = tool();
        run(&mut s, "connection.set", json!({"name": "Backup", "command": "copier \"to {{Folder}}\" --all", "folder": "work", "into": "Said"}));
        does(&mut s, "run program \"Backup\"\nput \"done: \" & it into field \"Folder\"");
        browse(&mut s);
        let folder = id(&s, "Folder");
        run(&mut s, "browse.set", json!({"id": folder.0, "value": "D:\\safe & sound"}));
        press(&mut s).unwrap();
        assert_eq!((s.programs.asking(), stage(|s| s.started.len())), (vec!["Backup".to_string()], 0), "nothing runs before the person says so");
        let w = crate::programs::wants(&s, "Backup").unwrap();
        assert_eq!((w.command.as_str(), w.allowed, w.takes_orders), ("copier \"to {{Folder}}\" --all", false, false));
        s.allow_program("Backup").unwrap();
        let launch = stage(|s| s.started[0].clone());
        assert_eq!(launch.give, ["to D:\\safe & sound", "--all"], "one thing each, whatever is in it");
        assert!(launch.folder.ends_with("work") && launch.program.ends_with("copier"));
        assert_eq!(stage(|s| s.told.clone()), ["(no more)"]);
        assert_eq!(text(&s, "Folder"), "D:\\safe & sound", "the rest waits for the end");
        hears(&mut s, vec![said("1 file\r\n2 fi"), said("les\r\n"), Heard::Ended(Some(0))]);
        assert_eq!((text(&s, "Said").as_str(), text(&s, "Folder").as_str()), ("1 file\n2 files", "done: 1 file\n2 files"));
        assert_eq!(state(&mut s, "Backup")["state"], "done");
        // The second time nobody is asked, nor with another value.
        press(&mut s).unwrap();
        assert_eq!((s.programs.asking().len(), stage(|s| s.started.len())), (0, 2));
        assert_eq!(text(&s, "Said"), "1 file\n2 files", "until it says something");
        hears(&mut s, vec![Heard::Ended(Some(0))]);
        assert_eq!(text(&s, "Said"), "", "this time it had nothing to say");
        // Given something else, it is another matter.
        run(&mut s, "connection.set", json!({"name": "backup", "command": "copier \"to {{Folder}}\" --move"}));
        press(&mut s).unwrap();
        assert_eq!(s.programs.asking(), ["Backup"]);
        s.decline_program("Backup");
        let r = hears(&mut s, vec![]);
        assert!(r["errors"][0].as_str().unwrap().contains("you have not allowed it"), "{r}");
        assert_eq!((stage(|s| s.started.len()), state(&mut s, "Backup")["state"].clone()), (2, json!("failed")));
        // What was allowed can be taken back.
        run(&mut s, "connection.set", json!({"name": "backup", "command": "copier \"to {{Folder}}\" --all"}));
        assert!(crate::programs::wants(&s, "Backup").unwrap().allowed);
        s.forbid_program("Backup").unwrap();
        assert!(!crate::programs::wants(&s, "Backup").unwrap().allowed && !s.host.permissions().programs);
    }

    #[test]
    fn where_nobody_can_be_asked_nothing_starts() {
        let mut s = tool();
        s.programs.somebody = false;
        s.set_agent(true);
        run(&mut s, "connection.set", json!({"name": "X", "command": "anything", "atStart": true}));
        let why = s.execute("connection.start", &json!({"name": "X"})).unwrap_err().to_string();
        assert!(why.contains("is not allowed"), "{why}");
        browse(&mut s);
        assert!(!crate::programs::poll(&mut s));
        // Nor does trying everything start it, though the person has allowed it here.
        run(&mut s, "mode.set", json!({"mode": "edit"}));
        s.programs.somebody = true;
        s.allow_program("X").unwrap();
        does(&mut s, "start program \"X\"");
        let r = run(&mut s, "stack.try", json!({}));
        assert_eq!((r["pressed"].as_u64(), r["failed"].clone(), stage(|s| s.started.len())), (Some(2), json!([]), 0), "{r}");
    }

    #[test]
    fn the_card_hears_each_line_and_the_end() {
        let mut s = tool();
        run(
            &mut s,
            "connection.set",
            json!({"name": "Player", "command": "player", "manner": "talks", "say": "open {{Folder}}", "into": "Said", "newest": true}),
        );
        run(&mut s, "connection.set", json!({"name": "Other", "command": "other"}));
        let say = |to: &str, what: &str| json!({"do": "setProperty", "target": {"object": "named", "name": to}, "property": "text", "value": what});
        run(
            &mut s,
            "logic.set",
            json!({"target": "card", "rules": [
                {"event": "programSaid", "key": "player", "condition": "the result contains \"%\"", "actions": [say("Folder", "= the result & \"!\"")]},
                {"event": "programDone", "key": "Other", "actions": [say("Folder", "the other one")]},
                {"event": "programDone", "key": "Player", "actions": [{"do": "showMessage", "text": "= \"it said \" & the result"}]}
            ]}),
        );
        browse(&mut s);
        let folder = id(&s, "Folder");
        run(&mut s, "browse.set", json!({"id": folder.0, "value": "song.mp3"}));
        run(&mut s, "connection.start", json!({"name": "Player"}));
        run(&mut s, "connection.tell", json!({"name": "Player", "text": "louder"}));
        s.allow_program("Player").unwrap();
        assert_eq!(stage(|s| s.told.clone()), ["open song.mp3\n", "louder\n"], "what it was told meanwhile is not lost");
        hears(&mut s, vec![said("10 %\r20 %\r30 %\r")]);
        assert_eq!((text(&s, "Said").as_str(), text(&s, "Folder").as_str()), ("20 %", "20 %!"));
        hears(&mut s, vec![said("ready\n")]);
        assert_eq!((text(&s, "Said").as_str(), text(&s, "Folder").as_str()), ("ready", "30 %!"));
        assert_eq!(state(&mut s, "Player"), json!({"state": "running", "at": state(&mut s, "Player")["at"], "said": ["ready"]}));
        run(&mut s, "connection.stop", json!({"name": "Player"}));
        hears(&mut s, vec![]);
        assert_eq!((stage(|s| s.stopped), state(&mut s, "Player")["state"].clone()), (1, json!("stopped")));
        assert_eq!(s.output, [Output::Answer("it said ready".into())]);
        assert!(s.execute("connection.tell", &json!({"name": "Player", "text": "x"})).is_err());
    }

    #[test]
    fn a_failure_stops_what_waited_and_is_told_once() {
        let mut s = tool();
        run(&mut s, "connection.set", json!({"name": "Count", "command": "python count.py", "into": "Said"}));
        s.allow_program("Count").unwrap();
        does(&mut s, "run program \"Count\"\nput \"never\" into field \"Folder\"");
        browse(&mut s);
        press(&mut s).unwrap();
        let trouble = Heard::Trouble(b"Traceback:\n  line 3\nZeroDivisionError: division by zero\n".to_vec());
        let r = hears(&mut s, vec![said("a\n"), trouble.clone(), Heard::Ended(Some(1))]);
        assert_eq!(r["errors"], json!(["program \"Count\": ZeroDivisionError: division by zero"]));
        assert_eq!((text(&s, "Folder").as_str(), text(&s, "Said").as_str()), ("", "a"));
        // A number alone is an answer, and trouble alone is talk.
        for heard in [vec![Heard::Ended(Some(1))], vec![trouble.clone(), Heard::Ended(Some(0))]] {
            press(&mut s).unwrap();
            assert_eq!(hears(&mut s, heard)["errors"], json!([]));
            assert_eq!(text(&s, "Folder"), "never");
        }
        // Nobody waits: the card is told, and its rule says it.
        let says = json!([{"event": "error", "actions": [{"do": "showMessage", "text": "= the errorPlace & \": \" & the errorMessage"}]}]);
        run(&mut s, "logic.set", json!({"target": "card", "rules": says}));
        run(&mut s, "connection.start", json!({"name": "Count"}));
        let r = hears(&mut s, vec![trouble, Heard::Ended(Some(2))]);
        assert_eq!((r["errors"].clone(), r["told"].as_array().unwrap().len()), (json!([]), 1));
        assert_eq!(s.output, [Output::Answer("program \"Count\": ZeroDivisionError: division by zero".into())]);
        assert_eq!(s.result.as_text(), "ZeroDivisionError: division by zero", "and not what it said the last time");
        // One that is not there, or does not start.
        for (name, command, why) in [("M", "missing", "there is no program called \"missing\""), ("B", "broken", "broken does not start")] {
            run(&mut s, "connection.set", json!({"name": name, "command": command}));
            let said = s.execute("connection.start", &json!({"name": name})).and_then(|_| s.allow_program(name).map(|()| Json::Null));
            assert!(said.unwrap_err().to_string().contains(why));
        }
        run(&mut s, "connection.set", json!({"name": "B", "command": "x {{Nowhere}}"}));
        assert!(s.execute("connection.start", &json!({"name": "B"})).unwrap_err().to_string().contains("{{Nowhere}}"));
        assert!(state(&mut s, "B")["error"].as_str().unwrap().contains("{{Nowhere}}"), "it is seen beside the connection too");
        // By itself it says so once, and gives up after a while.
        run(&mut s, "connection.set", json!({"name": "B", "atStart": true, "every": 5}));
        run(&mut s, "mode.set", json!({"mode": "edit"}));
        browse(&mut s);
        s.output.clear();
        for _ in 0..9 {
            crate::programs::poll(&mut s);
            s.clock += 6.0;
        }
        assert_eq!(s.output.len(), 1, "{:?}", s.output);
        assert_eq!(s.programs.status("B").unwrap().failures, 5);
    }

    #[test]
    fn what_starts_by_itself_does_so_with_the_app_and_every_so_often() {
        let mut s = tool();
        run(&mut s, "connection.set", json!({"name": "Clock", "command": "clock", "atStart": true, "every": 10}));
        run(&mut s, "connection.set", json!({"name": "Later", "command": "later", "every": 60}));
        crate::programs::poll(&mut s);
        assert!(s.programs.asking().is_empty(), "not while it is edited");
        browse(&mut s);
        crate::programs::poll(&mut s);
        assert_eq!(s.programs.asking(), ["Clock"]);
        // Not now: it is not asked again by itself, but when somebody wants it.
        s.decline_program("Clock");
        hears(&mut s, vec![]);
        s.clock += 11.0;
        crate::programs::poll(&mut s);
        assert!(s.programs.asking().is_empty());
        run(&mut s, "connection.start", json!({"name": "Clock"}));
        assert_eq!(s.programs.asking(), ["Clock"]);
        s.allow_program("Clock").unwrap();
        hears(&mut s, vec![Heard::Ended(Some(0))]);
        crate::programs::poll(&mut s);
        assert_eq!(stage(|s| s.started.len()), 1, "ten seconds after its end");
        s.clock += 10.0;
        crate::programs::poll(&mut s);
        assert_eq!(stage(|s| s.started.len()), 2);
        // It ends with Browse mode.
        run(&mut s, "mode.set", json!({"mode": "edit"}));
        assert!(!s.programs.any());
        assert_eq!(s.mode, Mode::Edit);
    }

    #[test]
    fn what_it_says_is_kept_as_a_table_or_line_by_line() {
        let mut s = tool();
        let table = run(&mut s, "widget.add", json!({"kind": "table", "name": "Files"}))["id"].as_u64().unwrap();
        run(&mut s, "connection.set", json!({"name": "List", "command": "list", "table": "files", "into": table}));
        run(&mut s, "connection.set", json!({"name": "Log", "command": "log", "table": "log", "lines": true, "manner": "talks", "errors": true}));
        for name in ["List", "Log"] {
            s.allow_program(name).unwrap();
        }
        browse(&mut s);
        run(&mut s, "connection.start", json!({"name": "List"}));
        // An object in JSON on each line, as many programs say it.
        hears(&mut s, vec![said("{\"name\": \"a\", \"size\": 1}\n{\"name\": \"b\", \"size\": 2}\n"), Heard::Ended(Some(0))]);
        let rows = s.stack().widget_value(s.current, WidgetId(table), "rows");
        assert_eq!(rows, Value::List(vec![Value::List(vec!["a".into(), Value::Number(1.0)]), Value::List(vec!["b".into(), Value::Number(2.0)])]));
        let sql = stage(|s| std::mem::take(&mut s.sql));
        assert!(sql.iter().any(|q| q.starts_with("INSERT INTO \"files\"") && q.ends_with("b|2")), "{sql:?}");
        // What is no table is not taken for one.
        run(&mut s, "connection.start", json!({"name": "List"}));
        let r = hears(&mut s, vec![said("[1, 2"), Heard::Ended(Some(0))]);
        assert!(r["errors"][0].as_str().unwrap().contains("does not go into the table \"files\""), "{r}");
        run(&mut s, "connection.start", json!({"name": "Log"}));
        stage(|s| s.sql.clear());
        hears(&mut s, vec![said("up\n"), Heard::Trouble(b"careful\n".to_vec())]);
        let sql = stage(|s| s.sql.join("\n"));
        assert!(sql.contains("VALUES (datetime('now', 'localtime'), ?) up") && sql.contains("careful"), "{sql}");
    }

    #[test]
    fn what_was_allowed_goes_with_the_file() {
        let dir = std::env::temp_dir().join(format!("hs-connections-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = tool();
        s.set_grants(Box::new(Shelf));
        run(&mut s, "connection.set", json!({"name": "X", "command": "x"}));
        s.allow_program("X").unwrap();
        // The ending is put right, whichever was given.
        let at = run(&mut s, "file.save", json!({"path": dir.join("Tool.stack")}))["path"].as_str().unwrap().to_string();
        assert!(at.ends_with("Tool.toolstack"), "{at}");
        run(&mut s, "file.open", json!({"path": at}));
        assert!(s.programs.somebody && crate::programs::wants(&s, "X").unwrap().allowed && s.host.permissions().programs);
        // A copy is another stack.
        std::fs::copy(&at, dir.join("Copy.toolstack")).unwrap();
        run(&mut s, "file.open", json!({"path": dir.join("Copy.toolstack")}));
        assert!(!crate::programs::wants(&s, "X").unwrap().allowed && !s.host.permissions().programs);
        // Made one that only plays, it takes no other file's place.
        std::fs::write(dir.join("Copy.stack"), b"somebody's").unwrap();
        s.work_with_computer(false);
        assert!(s.execute("file.save", &json!({})).unwrap_err().to_string().contains("there already is"));
        std::fs::remove_file(dir.join("Copy.stack")).unwrap();
        run(&mut s, "file.save", json!({}));
        assert_eq!(s.path.as_deref(), Some(dir.join("Copy.stack").as_path()));
        assert!(dir.join("Copy.toolstack").exists(), "the file it came from stays");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_block_is_tried_while_the_stack_is_edited() {
        let mut s = tool();
        run(&mut s, "connection.set", json!({"name": "X", "command": "x", "into": "Said"}));
        s.allow_program("X").unwrap();
        // Started from the list, what it says stays there.
        run(&mut s, "connection.start", json!({"name": "X"}));
        hears(&mut s, vec![said("only in the list\n"), Heard::Ended(Some(0))]);
        assert_eq!((text(&s, "Said").as_str(), state(&mut s, "X")["said"].clone()), ("", json!(["only in the list"])));
        // A rule that is tried does what it would do.
        let go = id(&s, "Go").0;
        let shows = json!({"do": "setProperty", "target": {"object": "named", "name": "Folder"}, "property": "text", "value": "= the result"});
        run(
            &mut s,
            "logic.set",
            json!({"target": go, "rules": [{"event": "mouseUp", "actions": [{"do": "startProgram", "program": "X", "wait": true}, shows]}]}),
        );
        run(&mut s, "logic.try", json!({"target": go, "rule": 0}));
        assert!(s.is_trying());
        hears(&mut s, vec![said("tried\n"), Heard::Ended(Some(0))]);
        assert_eq!((text(&s, "Said").as_str(), text(&s, "Folder").as_str()), ("tried", "tried"));
        s.undo();
        assert_eq!((text(&s, "Said").as_str(), text(&s, "Folder").as_str()), ("", ""));
    }

    #[test]
    fn the_check_says_what_is_missing() {
        let mut s = tool();
        run(&mut s, "connection.set", json!({"name": "Shell", "command": "cmd /c {{Folder}} {{Nobody}}"}));
        does(&mut s, "start program \"Shel\"\nsend \"x\" to program \"Shell\"");
        let words = |r: &Json, key: &str| {
            r[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| format!("{}: {}", p["object"].as_str().unwrap(), p["message"].as_str().unwrap()))
                .collect::<Vec<_>>()
        };
        let r = run(&mut s, "stack.check", json!({}));
        assert_eq!(words(&r, "problems"), ["button \"Go\": means the program \"Shel\", and the stack has no connection of that name"]);
        let warnings = words(&r, "warnings").join("\n");
        assert!(
            warnings.contains("make it do anything on their computer")
                && warnings.contains("given {{Nobody}}")
                && !warnings.contains("nothing starts it"),
            "{warnings}"
        );
        assert_eq!(r["programs"][0]["command"], "cmd /c {{Folder}} {{Nobody}}");
        s.work_with_computer(false);
        let r = run(&mut s, "stack.check", json!({}));
        assert!(words(&r, "problems").iter().any(|p| p.contains("plays inside HyperSpace")), "{r}");
        for bad in [
            json!({"name": "a", "command": "{{x}} y"}),
            json!({"name": "a"}),
            json!({"name": "", "command": "x"}),
            json!({"name": "a", "command": "x", "manner": "opens", "say": "hello"}),
        ] {
            s.work_with_computer(true);
            assert!(s.execute("connection.set", &bad).is_err(), "{bad}");
        }
    }
}
