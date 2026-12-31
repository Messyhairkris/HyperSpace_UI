//! The programs of the stack's connections ([`hs_doc::Connection`]) as they run: started, listened to, told more
//! and ended. The commands for it are in [`crate::cmd::connection`].
//!
//! Three things have to hold before one starts: the stack is one that works with this computer
//! ([`Session::may_reach_out`]), the program is there, and the person has allowed this very connection. The last
//! is asked when it is first needed, and what wanted it waits meanwhile; where nobody can be asked (a try-out, an
//! agent's server, the command line) it is refused.
//!
//! Nothing here waits for a program. A front end calls [`poll`] on each frame, which takes in what was said, and
//! runs `connection.listen` when there is something to be done with it: it is shown in the connection's object, kept in
//! its table, and told to the card shown, line by line (`programSaid`) and at the end (`programDone`). A program
//! runs on from card to card, and ends with Browse mode.
//!
//! One that gives a number other than 0 at its end *and* has said something about trouble has failed: what waited
//! for it is not done, and the card gets `error`. The number alone says little: many programs use it for an answer.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;

use hs_doc::connection::Manner;
use hs_doc::source::fill as fill_in;
use hs_doc::{Connection, Value};
use hs_runtime::Target;
use hs_runtime::host::{Heard, Launch, Running};
use web_time::Instant;

use crate::cmd::browse::{object_named, set_property, would_hear};
use crate::cmd::{clock, data, failures};
use crate::{EngineError, Mode, Result, Session};

/// The most lines dealt with at a time, and the most that may lie ready before the program has to wait.
const AT_ONCE: usize = 200;
const LYING_READY: usize = 2000;
/// The longest line; a longer one is taken as several.
const LINE: usize = 64 * 1024;
/// How long the beginning of a line is left before it is taken for a question: `Name? `.
const QUIET: f64 = 0.3;
/// How much an object shows, the newest; how much is kept of all it said; and how many lines the editor lists.
const SHOWN: usize = 20_000;
const KEPT: usize = 4 << 20;
const LISTED: usize = 500;
/// After so many failures in a row it does not start by itself any more, as with a data source.
const GIVE_UP: u32 = data::GIVE_UP;

/// A line somebody said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    /// The next one takes its place, as when a program counts up to 100 %.
    pub passing: bool,
    pub by: By,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Program,
    /// The program, about something that went wrong.
    Trouble,
    /// The app or the person, to the program.
    Us,
}

/// Bytes as they come, made into lines.
#[derive(Debug, Default)]
struct Lines {
    rest: Vec<u8>,
    /// The last thing was a carriage return: a line end with what follows, or the place to begin again.
    returned: bool,
    since: Option<Instant>,
}

impl Lines {
    fn feed(&mut self, bytes: &[u8], out: &mut Vec<(String, bool)>) {
        self.since = Some(Instant::now());
        for &b in bytes {
            if std::mem::take(&mut self.returned) {
                match b {
                    b'\r' => {
                        self.returned = true;
                        continue;
                    }
                    b'\n' => {
                        out.push((self.take(), false));
                        continue;
                    }
                    // Said in place of what was there.
                    _ => out.push((self.take(), true)),
                }
            }
            match b {
                b'\r' => self.returned = true,
                b'\n' => out.push((self.take(), false)),
                b => {
                    self.rest.push(b);
                    if self.rest.len() >= LINE {
                        out.push((self.take(), false));
                    }
                }
            }
        }
    }

    fn take(&mut self) -> String {
        plain(&std::mem::take(&mut self.rest))
    }

    /// What was begun and is not going on: a question, or the last line without its end.
    fn begun(&mut self, ended: bool) -> Option<(String, bool)> {
        let quiet = ended || self.since.is_some_and(|t| t.elapsed().as_secs_f64() > QUIET);
        if !quiet || self.rest.is_empty() {
            return None;
        }
        let line = (self.take(), std::mem::take(&mut self.returned) && !ended);
        // Nothing but signs for a terminal is nothing said.
        Some(line).filter(|(text, _)| !text.is_empty())
    }
}

/// The letters 128 to 255 of the alphabet older Windows programs write in (code page 850).
const OLD_LETTERS: &str =
    "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜø£Ø×ƒáíóúñÑªº¿®¬½¼¡«»░▒▓│┤ÁÂÀ©╣║╗╝¢¥┐└┴┬├─┼ãÃ╚╔╩╦╠═╬¤ðÐÊËÈıÍÎÏ┘┌█▄¦Ì▀ÓßÔÒõÕµþÞÚÛÙýÝ¯´\u{ad}±‗¾¶§÷¸°¨·¹³²■\u{a0}";

/// A line as text: UTF-8, or else what older Windows programs write; without the signs that colour it or move the
/// cursor of a terminal.
fn plain(bytes: &[u8]) -> String {
    let old = |b: &u8| if b.is_ascii() { char::from(*b) } else { OLD_LETTERS.chars().nth(usize::from(*b) - 128).unwrap_or('?') };
    let text = std::str::from_utf8(bytes).map_or_else(|_| bytes.iter().map(old).collect(), str::to_string);
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next_if_eq(&'[').is_some() {
                // Up to the letter that says what it does.
                while chars.next().is_some_and(|c| !('@'..='~').contains(&c)) {}
            }
        } else if c == '\t' || !c.is_control() {
            out.push(c);
        }
    }
    out
}

/// Text that grows by lines, and forgets its beginning when it is too long.
#[derive(Clone, Debug, Default)]
struct Told {
    text: String,
    /// Where the last line begins, when the next takes its place.
    passing: Option<usize>,
}

impl Told {
    fn add(&mut self, line: &str, passing: bool, most: usize) {
        if let Some(at) = self.passing.take() {
            self.text.truncate(at);
        }
        if !self.text.is_empty() {
            self.text.push('\n');
        }
        let at = self.text.len().saturating_sub(usize::from(!self.text.is_empty()));
        self.text.push_str(line);
        if self.text.len() > most {
            let from = self.text.len() - most;
            let cut = self.text[self.text.ceil_char_boundary(from)..].find('\n').map_or(from, |n| self.text.ceil_char_boundary(from) + n + 1);
            self.text.drain(..self.text.ceil_char_boundary(cut));
        } else if passing {
            self.passing = Some(at);
        }
    }

    fn newest(&self) -> &str {
        self.text.rsplit('\n').next().unwrap_or_default()
    }
}

/// How it is with a connection's program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// The person is asked whether it may start.
    Asking,
    Running,
    /// It ended by itself, with this number.
    Done(Option<i32>),
    /// It was started, and left on its own.
    Opened,
    Stopped,
    /// It did not start, or went wrong, and why.
    Failed(String),
}

impl State {
    /// It is there, or will be once the person has said so.
    pub fn is_on(&self) -> bool {
        matches!(self, State::Asking | State::Running)
    }
}

/// How it went, or goes; not saved.
#[derive(Clone, Debug)]
pub struct Status {
    /// Since when, in seconds since 1970.
    pub at: f64,
    pub state: State,
    /// What was said, the newest last.
    pub lines: VecDeque<Line>,
    /// How often in a row it has failed.
    pub failures: u32,
}

/// Adds a line to those somebody reads, in place of one that was only passing.
fn list(lines: &mut VecDeque<Line>, line: Line) {
    if lines.back().is_some_and(|l| l.passing && l.by == line.by) {
        lines.pop_back();
    }
    if lines.len() >= LISTED {
        lines.pop_front();
    }
    lines.push_back(line);
}

/// A program the person starts themselves, and no stack: an agent that is to answer a request ([`for_a_request`]).
/// Dropping it ends it.
pub struct Errand {
    program: Box<dyn Running>,
    said: Lines,
    trouble: Lines,
    /// What it has said, the newest last.
    pub lines: VecDeque<Line>,
    /// It has ended, with this number.
    pub ended: Option<Option<i32>>,
}

impl Errand {
    /// Takes in what it has said since.
    pub fn listen(&mut self) {
        if self.ended.is_some() {
            return;
        }
        let (mut said, mut wrong) = (Vec::new(), Vec::new());
        for heard in self.program.heard() {
            match heard {
                Heard::Said(b) => self.said.feed(&b, &mut said),
                Heard::Trouble(b) => self.trouble.feed(&b, &mut wrong),
                Heard::Ended(n) => self.ended = Some(n),
            }
        }
        said.extend(self.said.begun(self.ended.is_some()));
        wrong.extend(self.trouble.begun(self.ended.is_some()));
        for (all, by) in [(said, By::Program), (wrong, By::Trouble)] {
            all.into_iter().for_each(|(text, passing)| list(&mut self.lines, Line { text, passing, by }));
        }
    }

    pub fn stop(&mut self) {
        self.program.stop();
    }
}

/// Starts the person's own command for an agent, `{{request}}` in it standing for the file `request`, beside which it
/// works. A front end calls this when the person presses for it, and nothing else does: the command is the person's, kept
/// on their computer, and no stack and no agent can say or start it.
pub fn for_a_request(s: &Session, command: &str, request: &std::path::Path) -> Result<Errand> {
    let mut all = hs_doc::connection::words(command).into_iter();
    let Some(program) = all.next() else { return refused("type the command that starts your agent first") };
    let file = request.display().to_string();
    let give: Vec<String> =
        all.map(|g| fill_in(&g, |name| if name.eq_ignore_ascii_case("request") { file.clone() } else { format!("{{{{{name}}}}}") })).collect();
    if !give.iter().any(|g| g.contains(&file)) {
        return refused("the command has to say where the request goes: write {{request}} there");
    }
    let Some(make) = s.host_factory() else { return refused("programs cannot be started from here") };
    let folder = request.parent().map(std::path::Path::to_path_buf).unwrap_or_default();
    let only = hs_runtime::Permissions { programs: true, ..hs_runtime::Permissions::NONE };
    let mut host = make(only, Some(&folder), Vec::new());
    let Some(program) = host.find_program(&program, &folder) else {
        return refused(format!("there is no program called \"{program}\" on this computer"));
    };
    let started = host.start(&Launch { program, give, folder, on_its_own: false }).map_err(|e| EngineError::Refused(e.to_string()))?;
    let Some(mut program) = started else { return refused("it cannot be listened to") };
    // It has all it needs: one that waits for more to be typed would wait for ever.
    program.no_more();
    Ok(Errand { program, said: Lines::default(), trouble: Lines::default(), lines: VecDeque::new(), ended: None })
}

/// A program that runs, or waits for the person to allow it.
struct Live {
    launch: Launch,
    /// What the person agrees to ([`Connection::agreed`]).
    agreed: String,
    /// None while the person is asked.
    program: Option<Box<dyn Running>>,
    /// What it is told first.
    say: Vec<String>,
    said: Lines,
    trouble: Lines,
    /// Lines that lie ready.
    ready: VecDeque<Line>,
    /// All it said, and all it said about trouble.
    all: Told,
    wrong: Told,
    shown: Told,
    ended: Option<Option<i32>>,
    stopped: bool,
}

/// The programs of an open stack.
#[derive(Default)]
pub struct Programs {
    live: BTreeMap<String, Live>,
    status: BTreeMap<String, Status>,
    /// When those that start by themselves are next due ([`Session::clock`]); one missing is due now.
    due: BTreeMap<String, f64>,
    /// Those the person would not allow for now: they do not ask again by themselves.
    declined: BTreeSet<String>,
    /// Calls ([`crate::calls`]) that were wanted and not allowed yet: the person is to be asked; and those they would
    /// not allow for now.
    pub calls_asked: BTreeSet<crate::calls::Kind>,
    pub calls_declined: BTreeSet<crate::calls::Kind>,
    /// Somebody is there to be asked: a front end says so, never a command.
    pub somebody: bool,
}

impl Programs {
    /// How it is with the program of the connection `name`, if it was ever started.
    pub fn status(&self, name: &str) -> Option<&Status> {
        self.status.get(name)
    }

    /// Whether any runs, so that somebody has to listen.
    pub fn any(&self) -> bool {
        !self.live.is_empty()
    }

    /// The connections that wait for the person to allow them.
    pub fn asking(&self) -> Vec<String> {
        self.live.iter().filter(|(_, l)| l.program.is_none()).map(|(n, _)| n.clone()).collect()
    }

    /// Browse mode begins or ends, or the window closes: nothing goes on, and what starts by itself is due again.
    pub fn end_all(&mut self) {
        for name in std::mem::take(&mut self.live).into_keys() {
            self.set(&name, State::Stopped);
        }
        self.due.clear();
        self.declined.clear();
        self.calls_asked.clear();
        self.status.values_mut().for_each(|s| s.failures = 0);
    }

    fn set(&mut self, name: &str, state: State) {
        let st =
            self.status.entry(name.to_string()).or_insert_with(|| Status { at: 0.0, state: State::Running, lines: VecDeque::new(), failures: 0 });
        st.failures = match &state {
            State::Failed(_) => st.failures.saturating_add(1),
            State::Asking | State::Running => st.failures,
            _ => 0,
        };
        (st.at, st.state) = (data::now(), state);
    }

    fn say(&mut self, name: &str, line: Line) {
        if let Some(st) = self.status.get_mut(name) {
            list(&mut st.lines, line);
        }
    }
}

/// What the person is told of a program before they allow it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wants {
    pub name: String,
    /// As it would be typed.
    pub command: String,
    /// The file it is; none when it is not on this computer.
    pub file: Option<PathBuf>,
    pub folder: PathBuf,
    /// What it is told at the start.
    pub say: String,
    pub manner: Manner,
    /// It does whatever it is told, and the app's fields decide some of that.
    pub takes_orders: bool,
    pub allowed: bool,
}

fn refused<T>(why: impl Into<String>) -> Result<T> {
    Err(EngineError::Refused(why.into()))
}

fn known(s: &Session, name: &str) -> Result<Connection> {
    let found = s.stack().connection(name).cloned();
    found.ok_or_else(|| EngineError::NotFound(format!("connection \"{}\"", name.trim())))
}

/// Where the program of `c` is, and the folder it works in.
fn place(s: &Session, c: &Connection) -> (Option<PathBuf>, PathBuf) {
    let home = s.home();
    let folder = if c.folder.trim().is_empty() { home.clone() } else { home.join(c.folder.trim()) };
    (s.host.find_program(&c.program, &home), folder)
}

/// What the person is asked about the connection `name`.
pub fn wants(s: &Session, name: &str) -> Result<Wants> {
    let c = known(s, name)?;
    let (file, folder) = place(s, &c);
    let allowed = file.as_ref().is_some_and(|f| s.allowed.contains(&c.agreed(&f.display().to_string())));
    Ok(Wants { command: c.command(), takes_orders: c.takes_orders(), name: c.name, file, folder, say: c.say, manner: c.manner, allowed })
}

/// `text` with what the blanks in it stand for.
fn filled(s: &Session, c: &Connection, text: &str) -> Result<String> {
    let mut missing = None;
    let done = fill_in(text, |name| {
        let there = object_named(s, name).and_then(|id| crate::script::main_value(s, id).ok());
        let value = there.or_else(|| s.globals.iter().find(|(g, _)| g.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone()));
        value.map_or_else(
            || {
                missing.get_or_insert_with(|| name.to_string());
                String::new()
            },
            |v| crate::script::text_of(&v),
        )
    });
    match missing {
        Some(name) => refused(format!("\"{}\" is given {{{{{name}}}}}, and nothing on this card is called that, nor is a global", c.name)),
        None => Ok(done),
    }
}

/// Starts the program of the connection `name`, or asks the person whether it may. One that runs already is left as it
/// is. `by_itself`: nobody asked for it just now.
pub(crate) fn start(s: &mut Session, name: &str, by_itself: bool) -> Result<()> {
    let c = known(s, name)?;
    if s.finishing || s.programs.live.contains_key(&c.name) {
        return Ok(());
    }
    let before = s.programs.status(&c.name).map_or(0, |st| st.failures);
    let begun = make_ready(s, &c, by_itself);
    if let Err(e) = &begun
        && s.programs.status(&c.name).map_or(0, |st| st.failures) == before
    {
        s.programs.set(&c.name, State::Failed(e.reason()));
    }
    begun
}

fn make_ready(s: &mut Session, c: &Connection, by_itself: bool) -> Result<()> {
    s.may_reach_out()?;
    if !s.programs.somebody && s.allowed.is_empty() {
        return refused(format!("this stack is not allowed to start \"{}\": the person has to allow it first", c.name));
    }
    let (file, folder) = place(s, c);
    let Some(program) = file else { return refused(format!("there is no program called \"{}\" on this computer", c.program)) };
    let agreed = c.agreed(&program.display().to_string());
    let give = c.give.iter().map(|g| filled(s, c, g)).collect::<Result<_>>()?;
    let say = if c.say.is_empty() { Vec::new() } else { vec![filled(s, c, &c.say)?] };
    let allowed = s.allowed.contains(&agreed);
    if !allowed && !s.programs.somebody {
        return refused(format!("this stack is not allowed to start \"{}\" as it is now: the person has to allow it first", c.name));
    }
    if !allowed && by_itself && s.programs.declined.contains(&c.name) {
        return Ok(());
    }
    let live = Live {
        launch: Launch { program, give, folder, on_its_own: c.manner == Manner::Opens },
        agreed,
        program: None,
        say,
        said: Lines::default(),
        trouble: Lines::default(),
        ready: VecDeque::new(),
        all: Told::default(),
        wrong: Told::default(),
        shown: Told::default(),
        ended: None,
        stopped: false,
    };
    s.programs.status.entry(c.name.clone()).and_modify(|st| st.lines.clear());
    s.programs.set(&c.name, State::Asking);
    s.programs.live.insert(c.name.clone(), live);
    if allowed { begin(s, c) } else { Ok(()) }
}

/// Starts what the person has allowed.
fn begin(s: &mut Session, c: &Connection) -> Result<()> {
    let Some(mut live) = s.programs.live.remove(&c.name) else { return Ok(()) };
    s.note(0, || format!("starts {}", live.launch.program.display()));
    match s.host.start(&live.launch) {
        Ok(Some(mut program)) => {
            for text in std::mem::take(&mut live.say) {
                let _ = program.tell(&format!("{text}\n"));
            }
            if c.manner == Manner::Runs {
                program.no_more();
            }
            live.program = Some(program);
            s.programs.set(&c.name, State::Running);
            s.programs.live.insert(c.name.clone(), live);
            Ok(())
        }
        Ok(None) => {
            s.programs.set(&c.name, State::Opened);
            s.programs.due.insert(c.name.clone(), f64::INFINITY);
            Ok(())
        }
        Err(e) => {
            let why = e.to_string();
            s.programs.set(&c.name, State::Failed(why.clone()));
            again_later(s, c);
            refused(format!("program \"{}\": {why}", c.name))
        }
    }
}

/// Starts it and lets what comes next wait for its end.
pub(crate) fn run(s: &mut Session, name: &str) -> Result<Option<clock::Pause>> {
    let c = known(s, name)?;
    if s.programs.live.contains_key(&c.name) {
        return refused(format!("\"{}\" is running already", c.name));
    }
    start(s, &c.name, false)?;
    let waits = clock::runs(s) && s.programs.live.contains_key(&c.name);
    Ok(waits.then(|| clock::Pause { program: Some(c.name), ..clock::Pause::default() }))
}

/// Tells the program of the connection `name` a line.
pub(crate) fn tell(s: &mut Session, name: &str, text: &str) -> Result<()> {
    let c = known(s, name)?;
    if s.finishing {
        return Ok(());
    }
    let Some(live) = s.programs.live.get_mut(&c.name).filter(|l| l.ended.is_none()) else {
        return refused(format!("\"{}\" is not running, so there is nobody to tell", c.name));
    };
    match &mut live.program {
        // It hears it once it may start.
        None => live.say.push(text.to_string()),
        Some(p) => p.tell(&format!("{text}\n")).map_err(|e| EngineError::Refused(format!("program \"{}\": {e}", c.name)))?,
    }
    s.programs.say(&c.name, Line { text: text.to_string(), passing: false, by: By::Us });
    Ok(())
}

/// Ends the program of the connection `name`, if it runs. Its end is dealt with like any other, the next time somebody
/// listens.
pub(crate) fn stop(s: &mut Session, name: &str) -> Result<()> {
    let c = known(s, name)?;
    if let Some(live) = s.programs.live.get_mut(&c.name) {
        live.stopped = true;
        match &mut live.program {
            Some(p) => p.stop(),
            None => live.ended = Some(None),
        }
    }
    Ok(())
}

/// When it is due again by itself.
fn again_later(s: &mut Session, c: &Connection) {
    let at = if c.every > 0 { s.clock + f64::from(c.every) } else { f64::INFINITY };
    s.programs.due.insert(c.name.clone(), at);
}

/// Starts what starts by itself and is due, in Browse mode. What cannot start says so once in its status, and to the
/// person.
fn start_due(s: &mut Session) {
    if s.mode != Mode::Browse || !s.programs.somebody {
        return;
    }
    let wanted = |c: &&Connection| c.at_start || c.every > 0;
    let due: Vec<Connection> = s.stack().connections.iter().filter(wanted).cloned().collect();
    for c in due {
        let first = !s.programs.due.contains_key(&c.name);
        let now = s.programs.due.get(&c.name).is_none_or(|t| s.clock >= *t);
        let tired = s.programs.status(&c.name).is_some_and(|st| st.failures >= GIVE_UP);
        // Without `at_start`, the first time is only so many seconds from now.
        if first && !c.at_start {
            again_later(s, &c);
        } else if now && !tired && !s.programs.live.contains_key(&c.name) {
            s.programs.due.insert(c.name.clone(), f64::INFINITY);
            if let Err(e) = start(s, &c.name, true) {
                again_later(s, &c);
                // Said once: it would fail in the same way every time it is due.
                if s.programs.status(&c.name).is_none_or(|st| st.failures <= 1) {
                    s.output.push(crate::Output::Failed(format!("\"{}\" did not start: {}", c.name, e.reason())));
                }
            }
        }
    }
}

/// Takes in what the programs have said, and starts those that are due; whether there is something for
/// `connection.listen` to do. Costs next to nothing when there is no connection.
pub fn poll(s: &mut Session) -> bool {
    if !s.stack().connections.is_empty() {
        start_due(s);
    }
    let mut work = crate::shortcuts::poll(s);
    for live in s.programs.live.values_mut() {
        if let Some(p) = live.program.as_mut().filter(|_| live.ended.is_none() && live.ready.len() < LYING_READY) {
            let (mut said, mut wrong, mut ready) = (Vec::new(), Vec::new(), Vec::new());
            let mut put = |lines: &mut Vec<(String, bool)>, by| ready.extend(lines.drain(..).map(|(text, passing)| Line { text, passing, by }));
            for heard in p.heard() {
                match heard {
                    Heard::Said(b) => live.said.feed(&b, &mut said),
                    Heard::Trouble(b) => live.trouble.feed(&b, &mut wrong),
                    Heard::Ended(n) => live.ended = Some(n),
                }
                put(&mut said, By::Program);
                put(&mut wrong, By::Trouble);
            }
            let ended = live.ended.is_some();
            said.extend(live.said.begun(ended));
            put(&mut said, By::Program);
            wrong.extend(live.trouble.begun(ended));
            put(&mut wrong, By::Trouble);
            live.ready.extend(ready);
        }
        work |= !live.ready.is_empty() || live.ended.is_some();
    }
    work
}

/// What went wrong while listening: `told` was dealt with by the stack's own error rule.
#[derive(Debug, Default)]
pub(crate) struct Went {
    pub heard: usize,
    pub errors: Vec<String>,
    pub told: Vec<String>,
}

impl Went {
    pub fn failed(&mut self, e: &EngineError) {
        if e.was_told() { &mut self.told } else { &mut self.errors }.push(e.reason());
    }
}

/// Deals with what lies ready; see the module documentation.
pub(crate) fn listen(s: &mut Session) -> Result<Went> {
    let mut went = Went::default();
    crate::shortcuts::listen(s, &mut went);
    let names: Vec<String> = s.programs.live.iter().filter(|(_, l)| !l.ready.is_empty() || l.ended.is_some()).map(|(n, _)| n.clone()).collect();
    for name in names {
        // Its connection was deleted: nobody listens any more, and letting go of it ends it.
        let Some(c) = s.stack().connection(&name).cloned() else {
            s.programs.live.remove(&name);
            s.programs.status.remove(&name);
            continue;
        };
        let Some(live) = s.programs.live.get_mut(&name) else { continue };
        let some = live.ready.len().min(AT_ONCE);
        let now: Vec<Line> = live.ready.drain(..some).collect();
        let ended = live.ended.filter(|_| live.ready.is_empty());
        went.heard += now.len();
        hear(s, &c, now, &mut went)?;
        if let Some(number) = ended
            && let Some(live) = s.programs.live.remove(&name)
        {
            end(s, &c, live, number, &mut went)?;
        }
    }
    Ok(went)
}

/// Shows, keeps and tells some lines of the program of `c`.
fn hear(s: &mut Session, c: &Connection, now: Vec<Line>, went: &mut Went) -> Result<()> {
    let mut said = Vec::new();
    for line in now {
        s.programs.say(&c.name, line.clone());
        let Some(live) = s.programs.live.get_mut(&c.name) else { return Ok(()) };
        if line.by == By::Trouble {
            live.wrong.add(&line.text, line.passing, KEPT);
            if !c.errors {
                continue;
            }
        }
        live.all.add(&line.text, line.passing, KEPT);
        live.shown.add(&line.text, line.passing, SHOWN);
        said.push(line);
    }
    // While a stack is edited nothing on its cards changes: what is said is seen in the list of connections.
    if said.is_empty() || !clock::runs(s) {
        return Ok(());
    }
    show(s, c, false, went);
    if c.lines && !c.table.trim().is_empty() {
        let rows = said.iter().filter(|l| !l.passing).map(|l| Value::Text(l.text.clone()));
        if let Err(e) = keep_lines(s, c.table.trim(), rows) {
            went.failed(&failures::of_a_program(s, &c.name, &e.reason()));
        }
    }
    let (message, args) = ("programSaid", |text: &str| [Value::Text(c.name.clone()), Value::Text(text.to_string())]);
    for line in said {
        if would_hear(s, message, &args(&line.text)) {
            s.result = Value::Text(line.text.clone());
            failures::alone(s, Target::Card(s.current), message, &args(&line.text), 1)?;
        }
    }
    Ok(())
}

/// Adds lines to a table of the stack's database, each with the time it came.
fn keep_lines(s: &mut Session, table: &str, lines: impl Iterator<Item = Value>) -> Result<()> {
    let err = |e: hs_runtime::HostError| EngineError::Refused(e.to_string());
    let t = data::ident(table);
    s.host.query(&format!("CREATE TABLE IF NOT EXISTS {t} (\"at\", \"said\")"), &[]).map_err(err)?;
    for line in lines {
        s.host.query(&format!("INSERT INTO {t} (\"at\", \"said\") VALUES (datetime('now', 'localtime'), ?)"), &[line]).map_err(err)?;
    }
    s.reached("the database");
    s.sync_database();
    Ok(())
}

/// Puts what was said into the connection's object: words, the lines of a list, or the rows of a table.
fn show(s: &mut Session, c: &Connection, ended: bool, went: &mut Went) {
    let Some(id) = c.into else { return };
    let Some(live) = s.programs.live.get(&c.name) else { return };
    let (shown, all) = (live.shown.clone(), if ended { live.all.text.clone() } else { String::new() });
    let Some((_, w)) = s.stack().find_widget(id) else {
        let why = "the object that shows what it says is not there any more";
        went.failed(&failures::of_a_program(s, &c.name, why));
        return;
    };
    let lines = || Value::List(shown.text.lines().map(Value::from).collect());
    let list = w.kind == hs_doc::WidgetKind::Dropdown || w.role == Some(hs_doc::Role::List);
    let (rows, list) = (w.kind.holds_rows(), list.then(|| if w.kind == hs_doc::WidgetKind::Dropdown { "options" } else { "items" }));
    let done = s.attempt(|s| match list {
        _ if rows => {
            let (columns, rows) = table_of(&all).filter(|(columns, _)| columns.len() > 1).unwrap_or_else(|| {
                let said = shown.text.lines().map(|l| vec![Value::from(l)]).collect();
                (vec!["said".to_string()], said)
            });
            set_property(s, id, "columns", Value::List(columns.into_iter().map(Value::Text).collect()))?;
            set_property(s, id, "rows", Value::List(rows.into_iter().map(Value::List).collect()))
        }
        Some(prop) => set_property(s, id, prop, lines()),
        None => crate::script::set_main_value(s, id, Value::Text(if c.newest { shown.newest().to_string() } else { shown.text.clone() })),
    });
    if let Err(e) = done {
        went.failed(&e);
    }
}

/// What was said, as a table: CSV, JSON, or an object in JSON on each line.
fn table_of(text: &str) -> Option<(Vec<String>, Vec<Vec<Value>>)> {
    read_table(text).ok()
}

fn read_table(text: &str) -> std::result::Result<(Vec<String>, Vec<Vec<Value>>), String> {
    let how = data::guess(text);
    data::table(text, how).or_else(|why| {
        let one_each = text.lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join(",");
        if how == "json" { data::table(&format!("[{one_each}]"), how).map_err(|_| why) } else { Err(why) }
    })
}

/// The program of `c` has ended: what it said is kept, what waited for it goes on, and the card is told.
fn end(s: &mut Session, c: &Connection, live: Live, number: Option<i32>, went: &mut Went) -> Result<()> {
    again_later(s, c);
    let (all, wrong) = (live.all.text.trim_end().to_string(), live.wrong.text.clone());
    let failed = !live.stopped && number != Some(0) && !wrong.trim().is_empty();
    let last = || wrong.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().trim().to_string();
    let mut outcome = if failed { Err(last()) } else { Ok(()) };
    let (never_ran, stopped) = (live.program.is_none(), live.stopped);
    let on_card = clock::runs(s) && !never_ran;
    if on_card {
        // Once more with all of it, for a table is only one when it is whole. It is put back for that moment.
        s.programs.live.insert(c.name.clone(), live);
        show(s, c, true, went);
        s.programs.live.remove(&c.name);
        if outcome.is_ok() && !stopped && !c.lines && !c.table.trim().is_empty() {
            outcome = read_table(&all)
                .and_then(|(columns, rows)| data::fill(s, c.table.trim(), &columns, &rows, data::Fill::Rebuild).map_err(|e| e.reason()))
                .map(|()| s.reached("the database"))
                .map_err(|why| format!("what it said does not go into the table \"{}\": {why}", c.table.trim()));
        }
    }
    s.programs.set(
        &c.name,
        match &outcome {
            _ if stopped => State::Stopped,
            Ok(()) => State::Done(number),
            Err(why) => State::Failed(why.clone()),
        },
    );
    s.note(0, || format!("program \"{}\" has ended{}", c.name, outcome.as_ref().err().map(|w| format!(": {w}")).unwrap_or_default()));
    // Nobody is to take what it said the last time for what it says now.
    if let (Err(why), true) = (&outcome, on_card) {
        s.result = Value::Text(why.clone());
    }
    let waited = match (&outcome, stopped) {
        (_, true) => clock::nobody_ends(s, &c.name),
        (Ok(()), _) => clock::go_on_after(s, &c.name, &Ok(all.clone()), went),
        (Err(why), _) => clock::go_on_after(s, &c.name, &Err(format!("program \"{}\": {why}", c.name)), went),
    };
    if !on_card {
        return Ok(());
    }
    match &outcome {
        Err(why) if !waited => went.failed(&failures::of_a_program(s, &c.name, why)),
        Err(_) => {}
        Ok(()) => {
            s.failures.worked(&format!("program {}", c.name));
            s.result = Value::Text(all.clone());
            failures::alone(s, Target::Card(s.current), "programDone", &[Value::Text(c.name.clone()), Value::Text(all)], 1)?;
        }
    }
    Ok(())
}

impl Session {
    /// Whether this stack may reach out of HyperSpace at all, to programs and files: it has to say that it works
    /// with this computer, and so does the name of its file, which is what somebody sees before opening it.
    pub fn may_reach_out(&self) -> Result<()> {
        if !self.stack().works_with_computer {
            return refused(
                "this stack is not allowed to: it plays inside HyperSpace, without programs and files. Whoever makes it can change that in File > Connections",
            );
        }
        match &self.path {
            Some(p) if hs_format::says_it_only_plays(p) => refused(format!(
                "this stack is not allowed to: its file, {}, is named as one that only plays inside HyperSpace. A stack that works with this computer ends in .{}",
                p.file_name().unwrap_or_default().to_string_lossy(),
                hs_format::TOOL_EXTENSION
            )),
            _ => Ok(()),
        }
    }

    /// Makes it a stack that works with this computer, or one that plays inside HyperSpace: one step for undo. It is a
    /// person's decision in a front end, and no command, so neither a script nor an agent can take it.
    pub fn work_with_computer(&mut self, on: bool) {
        if self.stack().works_with_computer == on {
            return;
        }
        self.begin_step();
        self.stack_mut().works_with_computer = on;
        self.dirty = true;
        self.programs.end_all();
        self.renew_host();
        self.touched();
    }

    /// The folder relative paths of connections begin at: the stack's own, or where the finished program is.
    pub fn home(&self) -> PathBuf {
        let own = || self.path.as_deref().and_then(std::path::Path::parent).filter(|p| !p.as_os_str().is_empty()).map(std::path::Path::to_path_buf);
        self.home.clone().or_else(own).or_else(|| std::env::current_dir().ok()).unwrap_or_default()
    }

    /// The person allows the program of the connection `name` as it is now, for this stack. What waited for that begins.
    /// A front end calls this, never a command.
    pub fn allow_program(&mut self, name: &str) -> Result<()> {
        self.may_reach_out()?;
        let c = known(self, name)?;
        let agreed = match self.programs.live.get(&c.name) {
            Some(live) => live.agreed.clone(),
            None => match place(self, &c).0 {
                Some(file) => c.agreed(&file.display().to_string()),
                None => return refused(format!("there is no program called \"{}\" on this computer", c.program)),
            },
        };
        self.programs.declined.remove(&c.name);
        if self.allowed.insert(agreed) {
            self.keep_allowed();
        }
        self.renew_host();
        if self.programs.live.get(&c.name).is_some_and(|l| l.program.is_none()) { begin(self, &c) } else { Ok(()) }
    }

    /// The person does not allow it now: what wanted it fails, and it does not ask again by itself.
    pub fn decline_program(&mut self, name: &str) {
        let Ok(c) = known(self, name) else { return };
        self.programs.declined.insert(c.name.clone());
        if let Some(live) = self.programs.live.get_mut(&c.name).filter(|l| l.program.is_none()) {
            live.wrong.add("you have not allowed it", false, KEPT);
            live.ended = Some(None);
        }
    }

    /// The person takes back what they allowed; it ends if it runs.
    pub fn forbid_program(&mut self, name: &str) -> Result<()> {
        let c = known(self, name)?;
        if let Some(file) = place(self, &c).0 {
            self.allowed.remove(&c.agreed(&file.display().to_string()));
        }
        self.keep_allowed();
        self.renew_host();
        stop(self, &c.name)
    }

    /// Keeps what was allowed for the stack's file as it is on disk now.
    pub(crate) fn keep_allowed(&mut self) {
        let Some(path) = self.path.clone() else { return };
        if let Err(e) = self.grants.keep(&path, &self.allowed) {
            // It is asked for again the next time.
            self.note(0, || format!("what was allowed is not kept: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Lines, Told, plain};

    fn lines(l: &mut Lines, text: &[u8]) -> Vec<(String, bool)> {
        let mut out = Vec::new();
        l.feed(text, &mut out);
        out
    }

    #[test]
    fn what_comes_in_pieces_becomes_lines() {
        let mut l = Lines::default();
        let whole = |t: &str| (t.to_string(), false);
        assert_eq!(lines(&mut l, b"one\r\ntw"), [whole("one")]);
        assert_eq!(lines(&mut l, b"o\nthree\r"), [whole("two"), whole("three")][..1]);
        assert_eq!(lines(&mut l, b"\n\n"), [whole("three"), whole("")]);
        // Counting up in place.
        assert_eq!(lines(&mut l, b"10 %\r20 %\r"), [("10 %".to_string(), true)]);
        assert_eq!(lines(&mut l, b"100 %\r\r\n"), [("20 %".to_string(), true), whole("100 %")]);
        // A question has no end, and is one once nothing more comes.
        assert_eq!(lines(&mut l, b"Name? "), []);
        assert_eq!(l.begun(false), None);
        std::thread::sleep(std::time::Duration::from_millis(350));
        assert_eq!(l.begun(false), Some(whole("Name? ")));
        assert_eq!(l.begun(true), None);
        lines(&mut l, b"the end");
        assert_eq!(l.begun(true), Some(whole("the end")));
        lines(&mut l, b"\x08 \x08"[..1].as_ref());
        assert_eq!(l.begun(true), None, "a step back is no word");
        assert_eq!(lines(&mut l, &vec![b'x'; super::LINE + 1]).len(), 1, "a line without end is taken in pieces");
    }

    #[test]
    fn old_letters_and_colours_are_read() {
        assert_eq!(plain("naïve ✓".as_bytes()), "naïve ✓");
        assert_eq!(plain(b"M\x81ller caf\x82 \x9b"), "Müller café ø");
        assert_eq!(super::OLD_LETTERS.chars().count(), 128);
        assert_eq!(plain(b"\x1b[1;32mok\x1b[0m\tdone\x07\0"), "ok\tdone");
        assert_eq!(plain(b"half \x1b["), "half ");
    }

    #[test]
    fn long_talk_forgets_its_beginning() {
        let mut t = Told::default();
        for (line, passing) in [("a", false), ("1 %", true), ("2 %", true), ("done", false), ("b", false)] {
            t.add(line, passing, 100);
        }
        assert_eq!((t.text.as_str(), t.newest()), ("a\ndone\nb", "b"));
        let mut t = Told::default();
        t.add("5 %", true, 100);
        t.add("6 %", true, 100);
        assert_eq!(t.text, "6 %");
        for n in 0..50 {
            t.add(&format!("line é {n}"), false, 100);
        }
        assert!(t.text.len() <= 100 && t.text.starts_with("line é ") && t.text.ends_with("line é 49"), "{}", t.text);
    }
}
