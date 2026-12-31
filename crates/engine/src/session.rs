//! The editing session: the open stack file, the current card, the mode and the undo history.

use std::path::PathBuf;

use hs_doc::{CardId, Stack, WidgetId};
use hs_format::StackFile;
use hs_runtime::grants::{Forgetful, Grants};
use hs_runtime::secrets::{InMemory, SecretId, Secrets, origin};
use hs_runtime::{DenyAll, Host, Permissions};

/// Makes a stack's host from what it is allowed, the folder it lives in, and its database bytes.
pub type HostFactory = fn(Permissions, Option<&std::path::Path>, Vec<u8>) -> Box<dyn Host + Send>;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{EngineError, Result, find_command};

/// Edit mode moves and styles widgets; Browse mode uses them (HyperCard's browse tool).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    #[default]
    Edit,
    Browse,
}

const UNDO_LIMIT: usize = 200;

#[derive(Clone, Debug)]
struct Snapshot {
    stack: Stack,
    current: CardId,
    /// The scripts' globals, for a step that puts them back too (something tried).
    globals: Option<std::collections::BTreeMap<String, hs_doc::Value>>,
}

/// The stack at `path`, as its secrets know it: one file is one stack however its path is written.
fn stack_id(path: &std::path::Path) -> String {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()).display().to_string()
}

/// Something a running stack says to the person using it: `answer` dialogs, `put` with no
/// destination (into the Message Box), and errors from handlers. Front ends drain
/// [`Session::output`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    /// `answer "text"`: a dialog with an OK button.
    Answer(String),
    /// `put x` with no container: shown in the Message Box.
    Message(String),
    /// A card's `openCard`, `closeCard` or `dataChanged` failed, and no error rule took it.
    Failed(String),
    /// `windowToFront` with no window named: the app's own comes to the front.
    Front,
}

/// A file's modified time and length, as far as the file system says.
fn stamp(path: &std::path::Path) -> Option<(Option<std::time::SystemTime>, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok(), m.len()))
}

/// One line of the trace: what ran, nested by message depth (`depth` 0 is a message the person
/// or a command sent).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceLine {
    pub depth: usize,
    pub text: String,
}

/// The trace keeps this many lines, dropping the oldest.
pub const TRACE_LIMIT: usize = 1000;

/// What there can be a picture of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    /// A card as it is now.
    Card(CardId),
    /// The same with one of its windows open.
    Window(CardId, WidgetId),
    /// A picture on the plan of a card, by its number there: the part of it that is meant.
    Planned(CardId, u32),
    /// A card with the numbers of the notes pinned to it.
    Noted(CardId),
}

/// What draws without a window: a PNG whose longer side is at most so long.
pub type Painter = fn(&Session, Show, f64) -> Option<Vec<u8>>;

/// What lays a card out as a page, each letter at its place.
pub type Pager = fn(&Session, Show) -> Option<hs_render::page::Page>;

/// What binds pages into a file, a PDF called so.
pub type Binding = fn(&str) -> Box<dyn hs_render::page::Binder>;

/// What makes the sheets of a spreadsheet's file, or the tables of a PDF, into rows of text.
pub type Reader = fn(&[u8]) -> std::result::Result<Vec<crate::cmd::intake::Sheet>, String>;

/// One open stack and everything about editing it.
pub struct Session {
    /// The open file: the stack, its database and media.
    pub file: StackFile,
    /// Where the file was opened from or last saved to.
    pub path: Option<PathBuf>,
    pub mode: Mode,
    /// The card shown.
    pub current: CardId,
    /// Selected widgets (Edit mode).
    pub selection: Vec<WidgetId>,
    /// Unsaved changes.
    pub dirty: bool,
    /// The outside world as this stack may use it ([`DenyAll`] until a front end grants more).
    pub host: Box<dyn Host + Send>,
    /// What handlers said, oldest first, until a front end takes it.
    pub output: Vec<Output>,
    /// Script globals (`global total`), kept while the session lives; not saved.
    pub globals: std::collections::BTreeMap<String, hs_doc::Value>,
    /// What the last `return` gave back: scripts' `the result`.
    pub(crate) result: hs_doc::Value,
    /// The object the message being handled was sent to: scripts' `the target`.
    pub(crate) told: Option<WidgetId>,
    /// The stack's own logic as it was when it was last told `startUp`: Browse mode tells it when it never was,
    /// or when that has changed.
    pub(crate) started: Option<hs_doc::Logic>,
    /// Where the pointer is over the card (card units), set by the front end each frame; scripts
    /// read it as `mouseH` and `mouseV`.
    pub pointer: Option<(f64, f64)>,
    /// The keys held down, as [`hs_runtime::key_name`] writes them, set by the front end each
    /// frame; scripts and conditions read them as `the leftKey`, `the spaceKey`.
    pub keys: std::collections::BTreeSet<String>,
    /// Seconds of Browse mode so far: the front end adds each frame's time, and stops adding while
    /// a dialog waits for the person. Timers and waits ([`crate::cmd::clock`]) are due on it.
    pub clock: f64,
    pub(crate) waiting: Vec<crate::cmd::clock::Later>,
    pub(crate) timers: Vec<crate::cmd::clock::Timer>,
    /// What was waiting is being done at once ([`crate::cmd::clock::finish`]): nothing waits, and
    /// sounds, dialogs and card changes are left out.
    pub(crate) finishing: bool,
    /// Something was tried in Edit mode ([`crate::cmd::tries`]): until nothing of it waits, waits
    /// take their time as they would in Browse mode.
    pub(crate) trying: bool,
    /// What ran since a front end last took this, to light it up.
    pub ran: Vec<crate::cmd::tries::Ran>,
    /// What was changed outside the stack, which undo cannot take back.
    pub(crate) outside: std::collections::BTreeSet<&'static str>,
    /// Record what runs (messages, handlers, rules and their conditions, actions, errors) into
    /// [`Session::trace`]. `tick` messages are left out: sixty a second would bury the rest.
    pub tracing: bool,
    pub trace: Vec<TraceLine>,
    /// Draws a card as a picture (PNG, its longer side at most this long), where something can.
    pub painter: Option<Painter>,
    /// Lays cards out as pages, and binds pages into a PDF, where something can.
    pub pager: Option<Pager>,
    pub binder: Option<Binding>,
    /// Reads a spreadsheet's file, where something can (a player cannot: a finished app takes none in).
    pub reader: Option<Reader>,
    /// The words of the script line that failed last, the innermost one, until somebody takes them.
    pub(crate) failed_line: Option<String>,
    /// A repeat that is still going on then is stopped: for a try-out, which somebody waits for.
    pub(crate) until: Option<web_time::Instant>,
    /// What went wrong last, and who has been told.
    pub(crate) failures: crate::cmd::failures::Failures,
    /// How each data source's last refresh went, by name; not saved.
    pub sources: std::collections::BTreeMap<String, crate::cmd::data::SourceStatus>,
    /// The programs of the stack's connections, as they run.
    pub programs: crate::programs::Programs,
    /// The shortcuts heard while another program is in front.
    pub shortcuts: crate::shortcuts::Shortcuts,
    /// What the person has allowed this stack to start ([`hs_doc::Connection::agreed`]).
    pub(crate) allowed: std::collections::BTreeSet<String>,
    /// Where that is kept for the next time.
    pub(crate) grants: Box<dyn Grants + Send>,
    /// Where relative paths of connections begin when that is not the folder of the stack's file: a finished program
    /// has its stack in a folder of the person's data, and what it starts lies beside the program.
    pub home: Option<PathBuf>,
    seed: std::cell::Cell<u64>,
    /// When the session started: scripts' `the ticks` count sixtieths of a second from here.
    pub(crate) opened: web_time::Instant,
    /// What the person has allowed this stack (only a front end changes it, never a command,
    /// so neither a script nor an agent can grant itself access).
    permissions: Permissions,
    /// Commands come from an AI agent (the MCP server sets this): rules it writes arrive as
    /// switched-off proposals. Like permissions, only a front end sets it, never a command.
    agent: bool,
    host_factory: Option<HostFactory>,
    /// Where the person's keys and passwords are kept, for stacks that are files; a stack not saved
    /// yet has its own in `unsaved`, which go when it does.
    secrets: Box<dyn Secrets + Send>,
    unsaved: InMemory,
    /// The file at `path` as this session last read or wrote it (modified time, length), so a
    /// save never silently overwrites what another program or person saved there since.
    disk: Option<(PathBuf, Option<std::time::SystemTime>, u64)>,
    revision: u64,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// Each component's main as instances were last built from (`hs_doc::components::sync`).
    mains: std::collections::BTreeMap<hs_doc::ComponentId, hs_doc::Widget>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("path", &self.path)
            .field("mode", &self.mode)
            .field("current", &self.current)
            .field("selection", &self.selection)
            .field("dirty", &self.dirty)
            .field("permissions", &self.host.permissions())
            .field("revision", &self.revision)
            .finish_non_exhaustive()
    }
}

impl Session {
    /// A session on `file`, showing its first card.
    pub fn new(file: StackFile) -> Session {
        let current = file.stack.cards.first().map_or(CardId(0), |c| c.id);
        let mains = hs_doc::components::mains(&file.stack);
        Session {
            mains,
            file,
            path: None,
            mode: Mode::Edit,
            current,
            selection: Vec::new(),
            dirty: false,
            host: Box::new(DenyAll),
            output: Vec::new(),
            globals: std::collections::BTreeMap::new(),
            result: hs_doc::Value::Null,
            told: None,
            started: None,
            pointer: None,
            keys: std::collections::BTreeSet::new(),
            clock: 0.0,
            waiting: Vec::new(),
            timers: Vec::new(),
            finishing: false,
            trying: false,
            ran: Vec::new(),
            outside: std::collections::BTreeSet::new(),
            tracing: false,
            trace: Vec::new(),
            painter: None,
            pager: None,
            binder: None,
            reader: None,
            failed_line: None,
            until: None,
            failures: crate::cmd::failures::Failures::default(),
            sources: std::collections::BTreeMap::new(),
            programs: crate::programs::Programs::default(),
            shortcuts: crate::shortcuts::Shortcuts::default(),
            allowed: std::collections::BTreeSet::new(),
            grants: Box::new(Forgetful),
            home: None,
            seed: std::cell::Cell::new(0x2545_f491_4f6c_dd1d),
            opened: web_time::Instant::now(),
            permissions: Permissions::SAFE,
            agent: false,
            host_factory: None,
            secrets: Box::new(InMemory::default()),
            unsaved: InMemory::default(),
            disk: None,
            revision: 0,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// A number from 0 up to (not including) 1 for scripts' `random` (xorshift64*; games, not
    /// cryptography). Seed it with [`Session::seed_random`] for repeatable runs.
    pub fn random(&self) -> f64 {
        let mut x = self.seed.get();
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.seed.set(x);
        (x.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Runs `f` without its use of `random` changing the numbers drawn after it.
    pub(crate) fn without_chance<T>(&self, f: impl FnOnce() -> T) -> T {
        let seed = self.seed.get();
        let result = f();
        self.seed.set(seed);
        result
    }

    /// Another order of cards and dice each time a stack is opened. A session made in memory keeps to one, so
    /// that what is tried in it can be repeated.
    pub fn seed_from_clock(&mut self) {
        let since = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).unwrap_or_default();
        self.seed_random((since.as_nanos() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    }

    pub fn seed_random(&mut self, seed: u64) {
        self.seed.set(seed.max(1));
    }

    /// Makes the session's host with `make` (now, and whenever another stack is opened).
    pub fn set_host_factory(&mut self, make: HostFactory) {
        self.host_factory = Some(make);
        self.refresh_host();
    }

    pub fn host_factory(&self) -> Option<HostFactory> {
        self.host_factory
    }

    pub fn permissions(&self) -> Permissions {
        self.permissions
    }

    /// Grants `p` to this stack (a person's decision in a front end).
    pub fn set_permissions(&mut self, p: Permissions) {
        self.sync_database();
        self.permissions = p;
        self.refresh_host();
        self.retry_sources();
    }

    /// Keeps what the person allows stacks to start in `store` from now on, and takes from there what they have
    /// allowed the open one before.
    pub fn set_grants(&mut self, store: Box<dyn Grants + Send>) {
        self.grants = store;
        self.recall_allowed();
    }

    /// What was allowed for the stack's file as it is on disk.
    fn recall_allowed(&mut self) {
        self.allowed = self.path.as_deref().map(|p| self.grants.read(p)).unwrap_or_default();
        self.renew_host();
    }

    /// Makes the host anew after something changed that it was made from.
    pub(crate) fn renew_host(&mut self) {
        self.sync_database();
        self.refresh_host();
    }

    /// What is shown may be another.
    pub(crate) fn touched(&mut self) {
        self.revision += 1;
    }

    /// Keeps this session's secrets in `store` from now on, whatever stack is open.
    pub fn set_secret_store(&mut self, store: Box<dyn Secrets + Send>) {
        self.secrets = store;
    }

    /// Where a secret given now is kept, to finish "Kept …".
    pub fn secret_place(&self) -> String {
        match self.path {
            Some(_) => self.secrets.place().to_string(),
            None => format!("in memory until you save this stack, then {}", self.secrets.place()),
        }
    }

    fn in_secrets<T>(&mut self, origin: &str, name: &str, f: impl FnOnce(&mut dyn Secrets, &SecretId) -> T) -> T {
        let id = SecretId { stack: self.path.as_deref().map(stack_id).unwrap_or_default(), origin: origin.into(), name: name.trim().to_lowercase() };
        match self.path {
            Some(_) => f(self.secrets.as_mut(), &id),
            None => f(&mut self.unsaved, &id),
        }
    }

    /// A secret the person gave this stack for the server `origin`.
    pub(crate) fn secret(&mut self, origin: &str, name: &str) -> std::result::Result<Option<String>, String> {
        self.in_secrets(origin, name, |store, id| store.read(id))
    }

    /// Keeps a key or password the person typed, for this stack to send to the server `server`
    /// (`https://api.example.com`) and nowhere else. A front end calls this, never a command, so
    /// no script, rule or agent can give a secret or change where one goes.
    pub fn keep_secret(&mut self, server: &str, name: &str, value: &str) -> Result<()> {
        let refused = |why: &str| Err(EngineError::Refused(why.to_string()));
        let value = value.trim();
        if !hs_doc::source::is_secret_name(name) {
            return refused("a secret's name has letters, digits, spaces, dashes and dots only");
        }
        if value.is_empty() {
            return refused("type the key or password first");
        }
        if value.contains(char::is_control) {
            return refused("a key or password is one line, with no tabs");
        }
        let Some(server) = origin(server) else { return refused("that is not an http or https address") };
        self.in_secrets(&server, name, |store, id| store.keep(id, value)).map_err(EngineError::Refused)?;
        self.retry_sources();
        Ok(())
    }

    /// Removes a secret from this computer.
    pub fn forget_secret(&mut self, server: &str, name: &str) -> Result<()> {
        let server = origin(server).unwrap_or_default();
        self.in_secrets(&server, name, |store, id| store.forget(id)).map_err(EngineError::Refused)
    }

    /// Lets data sources that stopped after failing try again (what they lacked may be there now).
    pub fn retry_sources(&mut self) {
        self.sources.values_mut().for_each(|st| st.failures = 0);
    }

    /// Adds a trace line when tracing is on (`text` is only built then).
    pub(crate) fn note(&mut self, depth: usize, text: impl FnOnce() -> String) {
        if self.tracing {
            if self.trace.len() >= TRACE_LIMIT {
                self.trace.drain(..self.trace.len() + 1 - TRACE_LIMIT);
            }
            self.trace.push(TraceLine { depth, text: text() });
        }
    }

    /// Marks this session as driven by an AI agent (the MCP server does, for its whole life), so
    /// the rules it writes wait for the person's approval.
    pub fn set_agent(&mut self, agent: bool) {
        self.agent = agent;
    }

    pub fn is_agent(&self) -> bool {
        self.agent
    }

    /// Takes the database's bytes back from the host into the file, when queries changed them.
    pub fn sync_database(&mut self) {
        if let Some(db) = self.host.database() {
            self.file.database = Some(db);
        }
    }

    fn refresh_host(&mut self) {
        // Files and programs are for a stack that works with this computer, whatever was granted.
        let out = self.may_reach_out().is_ok();
        let kept = if out { crate::calls::granted(&self.allowed) } else { Permissions::NONE };
        let granted = self.permissions;
        let p = Permissions { files: granted.files && out, network: granted.network, database: granted.database, audio: granted.audio, ..kept };
        self.shortcuts.begin_again();
        self.host = match self.host_factory {
            Some(make) => make(p, self.path.as_deref().and_then(std::path::Path::parent), self.file.database.clone().unwrap_or_default()),
            None => Box::new(DenyAll),
        };
    }

    /// Replaces the open file (File > Open): a fresh session on it that keeps the host factory;
    /// permissions go back to [`Permissions::SAFE`], as granted access belongs to one stack.
    pub fn replace_file(&mut self, file: StackFile, path: Option<PathBuf>) {
        let (factory, agent, tracing, revision) = (self.host_factory, self.agent, self.tracing, self.revision);
        let secrets = std::mem::replace(&mut self.secrets, Box::new(InMemory::default()));
        let grants = std::mem::replace(&mut self.grants, Box::new(Forgetful));
        let somebody = self.programs.somebody;
        let (painter, pager, binder, reader) = (self.painter, self.pager, self.binder, self.reader);
        *self = Session::new(file);
        self.secrets = secrets;
        self.programs.somebody = somebody;
        (self.painter, self.pager, self.binder, self.reader) = (painter, pager, binder, reader);
        // Not from 0 again: what was drawn of the other stack is not what is shown now.
        self.revision = revision + 1;
        self.seed_from_clock();
        self.disk = path.as_ref().and_then(|p| stamp(p).map(|(t, n)| (p.clone(), t, n)));
        self.path = path;
        self.agent = agent;
        self.tracing = tracing;
        self.host_factory = factory;
        self.set_grants(grants);
    }

    /// Puts `file`, an earlier version of the open stack, in its place: unsaved, as any change is,
    /// and with what this session knows of the file on disk.
    pub(crate) fn go_back_to(&mut self, file: StackFile) {
        let disk = self.disk.take();
        self.replace_file(file, self.path.clone());
        self.disk = disk;
        self.dirty = true;
    }

    /// A session on a new, untitled stack.
    pub fn untitled() -> Session {
        Session::new(StackFile::new(Stack::new("Untitled")))
    }

    pub fn stack(&self) -> &Stack {
        &self.file.stack
    }

    pub fn stack_mut(&mut self) -> &mut Stack {
        &mut self.file.stack
    }

    /// Goes up by one after every command that may have changed what is shown; front ends cache
    /// layouts by it.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// How many steps undo has: fewer than after a step means that step was undone.
    pub fn undo_steps(&self) -> usize {
        self.undo.len()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// [`Session::execute`] for a command as an agent or a person wrote it: a name it does not know is pointed out, where
    /// it would be passed over in silence.
    pub fn execute_written(&mut self, id: &str, params: &Value) -> Result<Value> {
        if let Some(spec) = find_command(id)
            && let Some(key) = params.as_object().and_then(|p| p.keys().find(|k| !crate::asks::takes(spec.params, k)))
        {
            return Err(EngineError::BadParams { cmd: spec.id, msg: format!("it takes no `{key}` (session.commands says what it takes)") });
        }
        self.execute(id, params)
    }

    /// Runs command `id` with JSON `params` (an object, or null for none). A command marked as
    /// history is one undo step when it changes the stack; on error nothing changes.
    pub fn execute(&mut self, id: &str, params: &Value) -> Result<Value> {
        let spec = find_command(id).ok_or_else(|| EngineError::UnknownCommand(id.to_string()))?;
        if !(params.is_null() || params.is_object()) {
            return Err(EngineError::BadParams { cmd: spec.id, msg: "params must be a JSON object".into() });
        }
        if crate::cmd::LOOKS.contains(&spec.id) {
            return (spec.run)(self, params);
        }
        if self.waiting.is_empty() {
            self.trying = false;
        }
        self.failures.begin();
        let before = spec.history.then(|| self.snapshot());
        let waiting = self.waiting.clone();
        let selection = self.selection.clone();
        let result = (spec.run)(self, params);
        if result.is_ok() {
            self.follow();
        }
        match (result, before) {
            (Ok(value), Some(before)) => {
                self.step_from(before);
                self.settle();
                Ok(value)
            }
            (Ok(value), None) => {
                self.settle();
                Ok(value)
            }
            (Err(e), before) => {
                if let Some(before) = &before {
                    self.restore(before.clone());
                    self.waiting = waiting;
                    self.selection = selection;
                }
                self.note(0, || format!("error: {e}"));
                // The stack may have something to say about it; what that changes is a step too.
                let e = crate::cmd::failures::answer(self, spec.id, params, e);
                if e.was_told() {
                    self.follow();
                    if let Some(before) = before {
                        self.step_from(before);
                    }
                    self.settle();
                }
                Err(e)
            }
        }
    }

    /// [`Session::execute`] for a command that puts something on the card, while the window `into` is worked on: what is
    /// new goes into that, where it can be seen. One step for undo.
    pub fn execute_into(&mut self, id: &str, params: &Value, into: WidgetId) -> Result<Value> {
        let made = self.execute(id, params)?;
        let new = self.selection.clone();
        for (n, id) in new.iter().enumerate() {
            let layout = hs_layout::layout_card(&self.file.stack, self.current);
            let Some((own, room)) = layout.as_ref().and_then(|l| l.placed(*id).filter(|p| p.depth == 0).zip(l.placed(into))) else { continue };
            let (own, room) = (own.bounds(), room.rect);
            let mut p = serde_json::json!({"id": id.0, "parent": into.0});
            // Where it was made, if that is in the window; else from the window's corner.
            if !hs_geom::rect_contains(room, own.center()) {
                let at = 16.0 * (1 + n + self.file.stack.find_widget(into).map_or(0, |(_, w)| w.children.len() % 8)) as f64;
                p["x"] = serde_json::json!(room.x0 + at.min((room.width() - own.width()).max(0.0)));
                p["y"] = serde_json::json!(room.y0 + at.min((room.height() - own.height()).max(0.0)));
            }
            if self.execute("widget.reparent", &p).is_ok() {
                self.undo.pop();
            }
        }
        self.selection = new;
        Ok(made)
    }

    /// Brings what depends on the rest of the stack up to date after a change.
    pub(crate) fn follow(&mut self) {
        self.file.stack.settle_windows(self.current);
        // Instances follow their components, keeping what the command changed in them.
        hs_doc::components::sync(&mut self.file.stack, &self.mains);
        // Objects with an input role show their state through their parts.
        hs_doc::roles::apply_all(&mut self.file.stack);
        // A watch goes with the object it was of.
        self.file.stack.prune_watches();
        // And so does a note.
        self.file.stack.settle_notes();
        // Formulas follow every change, as spreadsheet cells do, within the same undo step.
        crate::script::recalculate(self);
    }

    /// Instances have been brought up to date with their components' new mains by the command itself
    /// ([`crate::library::take()`]): what it changed in them is not somebody's own change.
    pub(crate) fn components_followed(&mut self) {
        self.mains = hs_doc::components::mains(&self.file.stack);
    }

    /// Makes what changed since `before` one undo step, if anything did.
    fn step_from(&mut self, before: Snapshot) {
        if before.stack == self.file.stack {
            return;
        }
        self.undo.push(before);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    /// Makes the stack as it is now an undo step, for a change that comes in many small ones (a
    /// slider's drag).
    pub(crate) fn begin_step(&mut self) {
        let now = self.snapshot();
        self.undo.push(now);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Whether something tried in Edit mode is still waiting, so that the clock has to run.
    pub fn is_trying(&self) -> bool {
        self.mode == Mode::Edit && self.trying && !self.waiting.is_empty()
    }

    /// Runs `f`, a person's trial of one rule or handler, as one undo step: the stack, the card
    /// shown and the globals, with whatever its waits still do. Also says whether there is a step.
    pub(crate) fn try_out<T>(&mut self, f: impl FnOnce(&mut Session) -> Result<T>) -> Result<(T, bool)> {
        let globals = self.globals.clone();
        let before = Snapshot { globals: Some(globals.clone()), ..self.snapshot() };
        self.trying = true;
        let result = self.attempt(f);
        self.trying = !self.waiting.is_empty();
        let value = match result {
            Ok(value) => value,
            Err(e) => {
                self.globals = globals;
                return Err(e);
            }
        };
        let step = self.trying || before.stack != self.file.stack || before.current != self.current || globals != self.globals;
        if step {
            self.undo.push(before);
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        Ok((value, step))
    }

    /// Something for the person, unless what was waiting is only being finished.
    pub(crate) fn say(&mut self, what: Output) {
        if !self.finishing {
            self.output.push(what);
        }
    }

    /// Runs `f` as a step that is no undo step (a key, a timer, the rest of a rule that waited):
    /// when it fails, the stack and what waits are put back.
    pub(crate) fn attempt<T>(&mut self, f: impl FnOnce(&mut Session) -> Result<T>) -> Result<T> {
        let (before, waiting) = (self.snapshot(), self.waiting.clone());
        let result = f(self);
        if result.is_err() {
            self.restore(before);
            self.waiting = waiting;
        } else if before.stack != self.file.stack {
            self.dirty = true;
        }
        result
    }

    /// Steps back once; `false` when there is nothing to undo.
    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else { return false };
        // What was still waiting belongs to what is being undone.
        self.waiting.clear();
        let mut now = self.snapshot();
        now.globals = prev.globals.as_ref().map(|_| self.globals.clone());
        self.redo.push(now);
        self.travel(prev);
        self.dirty = true;
        self.settle();
        true
    }

    /// Steps forward once; `false` when there is nothing to redo.
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else { return false };
        self.waiting.clear();
        let mut now = self.snapshot();
        now.globals = next.globals.as_ref().map(|_| self.globals.clone());
        self.undo.push(now);
        self.travel(next);
        self.dirty = true;
        self.settle();
        true
    }

    /// Marks the session saved (after the file was written). Saved under another name, the stack
    /// takes its secrets along: the person gave them, and goes on working in the new file.
    pub fn mark_saved(&mut self, path: PathBuf) {
        let moved = self.path.as_deref().map(stack_id) != Some(stack_id(&path));
        let held = if moved { self.held_secrets() } else { Vec::new() };
        self.disk = stamp(&path).map(|(t, n)| (path.clone(), t, n));
        self.path = Some(path);
        self.dirty = false;
        for (server, name, value) in held {
            // One that cannot be kept is asked for again, as on any other computer.
            let _ = self.in_secrets(&server, &name, |store, id| store.keep(id, &value));
        }
        // What was allowed goes with the contents of the file, which are others now.
        if !self.allowed.is_empty() || !self.file.stack.connections.is_empty() || !self.file.stack.calls.is_empty() {
            self.keep_allowed();
        }
        if moved {
            // Another folder, and another ending perhaps.
            self.renew_host();
        }
    }

    /// The secrets this stack's sources need and have: server, name, value.
    fn held_secrets(&mut self) -> Vec<(String, String, String)> {
        let sources = self.file.stack.sources.clone();
        let mut held = Vec::new();
        for src in &sources {
            let Some(server) = origin(&src.url) else { continue };
            for name in src.secrets() {
                if let Ok(Some(value)) = self.secret(&server, &name) {
                    held.push((server.clone(), name, value));
                }
            }
        }
        held
    }

    /// Whether the file at `path` changed on disk since this session last read or wrote it there
    /// (another program, another editor, an agent's server). A file gone since is not a change.
    pub fn changed_on_disk(&self, path: &std::path::Path) -> bool {
        match (&self.disk, stamp(path)) {
            (Some((p, t, n)), Some(now)) if p == path => now != (*t, *n),
            _ => false,
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { stack: self.file.stack.clone(), current: self.current, globals: None }
    }

    /// Goes to another place in the history. What was asked of agents and answered is not a step in it, so an
    /// answer that has come in since is not lost; only what was taken from it goes back.
    fn travel(&mut self, s: Snapshot) {
        let asks = std::mem::take(&mut self.file.stack.asks);
        let with_computer = self.file.stack.works_with_computer;
        self.restore(s);
        let then = std::mem::take(&mut self.file.stack.asks);
        self.file.stack.asks = hs_doc::ask::carry(asks, &then);
        if self.file.stack.works_with_computer != with_computer {
            self.programs.end_all();
            self.renew_host();
        }
    }

    fn restore(&mut self, s: Snapshot) {
        self.file.stack = s.stack;
        self.current = s.current;
        if let Some(globals) = s.globals {
            self.globals = globals;
        }
    }

    /// Keeps the current card and the selection pointing at things that exist.
    fn settle(&mut self) {
        let stack = &self.file.stack;
        if stack.card(self.current).is_none() {
            self.current = stack.cards.first().map_or(CardId(0), |c| c.id);
        }
        self.selection.retain(|id| stack.find_widget(*id).is_some());
        self.mains = hs_doc::components::mains(stack);
        self.revision += 1;
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Mode, Session};

    #[test]
    fn history_commands_undo_and_redo() {
        let mut s = Session::untitled();
        let first = s.current;
        let r = s.execute("card.new", &json!({})).unwrap();
        let second = r["id"].as_u64().unwrap();
        assert_eq!(s.stack().cards.len(), 2);
        assert_eq!(s.current.0, second);
        assert!(s.dirty && s.can_undo());

        assert!(s.undo());
        assert_eq!(s.stack().cards.len(), 1);
        assert_eq!(s.current, first);
        assert!(s.redo());
        assert_eq!(s.stack().cards.len(), 2);
        assert!(!s.redo());
    }

    #[test]
    fn failed_commands_change_nothing() {
        let mut s = Session::untitled();
        let before = s.stack().clone();
        assert!(s.execute("card.delete", &json!({})).is_err());
        assert!(s.execute("widget.add", &json!({"kind": "teapot"})).is_err());
        assert!(s.execute("no.such", &json!({})).is_err());
        assert!(s.execute("card.new", &json!([1, 2])).is_err());
        assert_eq!(s.stack(), &before);
        assert!(!s.can_undo());
    }

    #[test]
    fn no_op_edits_are_not_undo_steps() {
        let mut s = Session::untitled();
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        assert_eq!(s.mode, Mode::Browse);
        let name = s.stack().cards[0].name.clone();
        s.execute("card.rename", &json!({"name": name})).unwrap();
        assert!(!s.can_undo());
    }
}
