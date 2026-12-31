//! The script interpreter and reactive formulas: parsed scripts ([`hs_runtime::script`]) run
//! against the session, expressions through the formula evaluator ([`hs_runtime::formula`]).
//!
//! Names in an expression resolve in this order: the placeholders the parser made for object
//! references, the handler's locals (parameters, `it`, `repeat with` variables), globals the
//! handler declared, the constants (`empty`, `quote`, `space`, `tab`, `return`, `pi`), then the
//! main value of the widget with that name on the current card. Widget formulas (`= count *
//! price`) see the same names, so a field named `count` feeds a formula naming `count`.

use std::collections::{BTreeMap, BTreeSet};

use hs_doc::{CardRef, Owner, Value, WidgetId, WidgetKind};
use hs_runtime::Target;
use hs_runtime::formula::{self, Val};
use hs_runtime::recalc;
use hs_runtime::script::{self as ast, ArithOp, Does, Expr, GoTo, Line, Obj, Opens, Place, Prep, Repeat, Stmt};

use crate::cmd::browse::{arrive, card_of, find_named, get_property, send_with, set_property, tell_everyone};
use crate::cmd::clock::{Pause, Question, park, runs, seconds_of};
use crate::cmd::windows;
use crate::{EngineError, Output, Result, Session, programs};

/// The most times one `repeat` runs before the runtime stops it.
pub const MAX_LOOPS: u64 = 1_000_000;
/// How often, in seconds, `wait until` looks whether it is so.
const LOOKS_EVERY: &str = "0.25";
/// What is said of a repeat a try-out had no more time for.
pub(crate) const STOPPED: &str = "stopped: there was no more time";

fn fail(line: usize, message: impl std::fmt::Display) -> EngineError {
    EngineError::Refused(format!("script line {line}: {message}"))
}

/// `script` parsed, from a small cache keyed by its text: a game's `on tick` handler is asked for
/// sixty times a second, and the text rarely changes between asks.
fn parsed(script: &str) -> std::result::Result<std::sync::Arc<ast::Script>, ast::ScriptError> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    const KEEP: usize = 256;
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<ast::Script>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock()
        && let Some(hit) = map.get(script)
    {
        return Ok(Arc::clone(hit));
    }
    let fresh = Arc::new(ast::parse(script)?);
    if let Ok(mut map) = cache.lock() {
        if map.len() >= KEEP {
            map.clear();
        }
        map.insert(script.to_string(), Arc::clone(&fresh));
    }
    Ok(fresh)
}

/// Whether `script` has an `on message` handler. A script that does not parse but mentions the
/// handler counts, so running it reports the error instead of ignoring the message.
pub(crate) fn has_handler(script: &str, message: &str) -> bool {
    if script.trim().is_empty() {
        return false;
    }
    match parsed(script) {
        Ok(s) => s.handler(message).is_some(),
        Err(_) => script.to_ascii_lowercase().contains(&format!("on {}", message.to_ascii_lowercase())),
    }
}

/// Runs the `on message` handler of `script` for `target`; `Ok(true)` when it passed the message on.
pub(crate) fn run_handler(
    s: &mut Session,
    script: &str,
    message: &str,
    me: Option<WidgetId>,
    target: Target,
    args: &[Value],
    depth: usize,
) -> Result<bool> {
    let parsed = parsed(script).map_err(|e| fail(e.line, e.message))?;
    let Some(handler) = parsed.handler(message) else { return Ok(true) };
    let mut frame = Frame { me, target, depth, ..Frame::default() };
    for (name, value) in handler.params.iter().zip(args) {
        frame.locals.insert(name.clone(), value.clone());
    }
    let lit = (!message.eq_ignore_ascii_case("tick")).then(|| crate::cmd::tries::Step::Handler { name: handler.name.clone() });
    if let Some(step) = lit.clone() {
        s.note_ran(target, step, false);
    }
    let flow = match frame.block(s, &handler.body) {
        Ok(flow) => flow,
        Err(e) => {
            if let Some(step) = lit {
                s.note_ran(target, step, true);
            }
            if s.failed_line.is_none() {
                let said = e.reason();
                let number = said.strip_prefix("script line ").and_then(|r| r.split(':').next()?.parse::<usize>().ok());
                s.failed_line = number.and_then(|n| script.lines().nth(n.checked_sub(1)?)).map(|l| l.trim().to_string());
            }
            return Err(e);
        }
    };
    if let Some(pause) = frame.paused(flow) {
        park(s, pause, me, &[], None)?;
    }
    Ok(flow == Flow::Pass)
}

/// Runs statements outside any handler (the Message Box, `Script` action blocks). `Some` when
/// they came to a `wait`: the caller parks what is left.
pub(crate) fn run_statements(s: &mut Session, code: &str, me: Option<WidgetId>, depth: usize) -> Result<Option<Pause>> {
    let lines = ast::parse_statements(code).map_err(|e| fail(e.line, e.message))?;
    let target = me.map_or(Target::Card(s.current), Target::Widget);
    let mut frame = Frame { me, target, depth, ..Frame::default() };
    let flow = frame.block(s, &lines)?;
    Ok(frame.paused(flow))
}

/// The wait of a rule's block until `condition` holds, which reads as a rule's own does.
pub(crate) fn wait_until(s: &mut Session, me: Option<WidgetId>, condition: &str, depth: usize) -> Result<Option<Pause>> {
    let condition = condition.trim();
    let bad = |m: &str| EngineError::Refused(format!("wait until `{condition}`: {m}"));
    if condition.is_empty() {
        return Err(EngineError::Refused("a Wait until block does not say yet what it waits for".into()));
    }
    let lines = ast::parse_statements(&format!("wait until {}", condition.strip_prefix('=').unwrap_or(condition))).map_err(|e| bad(&e.message))?;
    if !matches!(lines.as_slice(), [Line { stmt: Stmt::WaitUntil(_), .. }]) {
        return Err(bad("not a single expression"));
    }
    let target = me.map_or(Target::Card(s.current), Target::Widget);
    let mut frame = Frame { me, target, depth, globals: s.globals.keys().cloned().collect(), ..Frame::default() };
    let flow = frame.block(s, &lines).map_err(|e| bad(&e.to_string()))?;
    Ok(frame.paused(flow))
}

/// Goes on with a script that came to a `wait`, until it ends or waits again.
pub(crate) fn resume(s: &mut Session, mut frame: Frame) -> Result<Option<Pause>> {
    // A new start: what went before the wait no longer nests what comes after it.
    (frame.depth, frame.endless) = (0, 0);
    let mut left = std::mem::take(&mut frame.rest).into_iter();
    let mut flow = Flow::Next;
    while let Some(part) = left.next() {
        flow = match (part, flow) {
            (Rest::Lines(lines), Flow::Next) => frame.block(s, &lines)?,
            (Rest::Loop { kind, .. }, Flow::Next | Flow::NextRepeat) if !runs(s) && endless(&kind) => Flow::Exit,
            (Rest::Loop { kind, body, at }, Flow::Next | Flow::NextRepeat) => frame.looping(s, &kind, &body, at)?,
            (Rest::Loop { .. }, Flow::ExitRepeat) => Flow::Next,
            (_, other) => other,
        };
        if flow == Flow::Wait {
            frame.rest.extend(left);
            break;
        }
    }
    Ok(frame.paused(flow))
}

/// The value of an action's `= ...` text. One that mentions an object (`= the left of me + 10`) or
/// says `the` (`= the errorMessage`) reads as it would in a script; the rest are plain formulas.
pub(crate) fn eval_value(s: &Session, me: Option<WidgetId>, src: &str) -> Result<Value> {
    match as_in_a_script(src) {
        Some(e) => loose(s, me).eval(s, &e).map_err(|e| EngineError::Refused(format!("the value `{}`: {e}", src.trim()))),
        None => eval_formula(s, me, &BTreeMap::new(), src),
    }
}

/// [`eval_value`] in a rule, which can call functions of the app's own.
pub(crate) fn value_in_rule(s: &mut Session, me: Option<WidgetId>, src: &str) -> Result<Value> {
    match as_in_a_script(src).filter(Expr::calls) {
        Some(e) => loose(s, me).worked_out(s, &e).map_err(|e| EngineError::Refused(format!("the value `{}`: {e}", src.trim()))),
        None => eval_value(s, me, src),
    }
}

/// The expression in an action's text, when it is more than a formula.
fn as_in_a_script(src: &str) -> Option<Expr> {
    let inner = src.trim_start().strip_prefix('=').unwrap_or(src);
    match ast::parse_statements(&format!("get {inner}")).ok()?.as_slice() {
        [Line { stmt: Stmt::Get(e), .. }] if !e.refs.is_empty() || without_spaces(&e.src) != without_spaces(inner) => Some(e.clone()),
        _ => None,
    }
}

fn loose(s: &Session, me: Option<WidgetId>) -> Frame {
    Frame { me, target: me.map_or(Target::Card(s.current), Target::Widget), loose: true, ..Frame::default() }
}

fn without_spaces(text: &str) -> String {
    text.split_whitespace().collect()
}

/// Evaluates a widget formula (or an action's `= ...` value) for `me` with `locals`.
pub(crate) fn eval_formula(s: &Session, me: Option<WidgetId>, locals: &BTreeMap<String, Value>, src: &str) -> Result<Value> {
    let frame = Frame { me, locals: locals.clone(), loose: true, ..Frame::default() };
    frame.formula(s, src, &BTreeMap::new()).map_err(|e| EngineError::Refused(format!("formula `{}`: {}", src.trim(), e.message)))
}

/// Where `id` is on its card, whether it is round, and whether it can be seen.
fn extent(stack: &hs_doc::Stack, id: WidgetId) -> Option<(hs_doc::Rect, bool, bool)> {
    let (owner, w) = stack.find_widget(id)?;
    let above = stack.widget_path(owner, id)?;
    let mut at = w.frame;
    let mut seen = w.shows();
    // What is in a group counts from the group's corner.
    for up in above.iter().filter(|u| **u != id).filter_map(|u| stack.find_widget(*u)) {
        at = at + up.1.frame.origin().to_vec2();
        seen &= up.1.shows();
    }
    Some((at, w.kind == hs_doc::WidgetKind::Ellipse, seen))
}

/// Whether two objects lie over each other, by their boxes, and by their round outline for an ellipse. What is hidden
/// touches nothing.
fn touch(stack: &hs_doc::Stack, a: WidgetId, b: WidgetId) -> bool {
    let (Some((a, a_round, a_seen)), Some((b, b_round, b_seen))) = (extent(stack, a), extent(stack, b)) else { return false };
    if !a_seen || !b_seen || a.x0 >= b.x1 || b.x0 >= a.x1 || a.y0 >= b.y1 || b.y0 >= a.y1 {
        return false;
    }
    // How far apart in units of what a round one reaches; 1 is just touching.
    let near = |dx: f64, dy: f64, rx: f64, ry: f64| (dx / rx.max(1e-6)).powi(2) + (dy / ry.max(1e-6)).powi(2) <= 1.0;
    let (ca, cb) = (a.center(), b.center());
    let to_box = |c: hs_doc::Point, round: hs_doc::Rect, other: hs_doc::Rect| {
        let (x, y) = (c.x.clamp(other.x0, other.x1), c.y.clamp(other.y0, other.y1));
        near(c.x - x, c.y - y, round.width() / 2.0, round.height() / 2.0)
    };
    match (a_round, b_round) {
        (true, true) => near(ca.x - cb.x, ca.y - cb.y, (a.width() + b.width()) / 2.0, (a.height() + b.height()) / 2.0),
        (true, false) => to_box(ca, a, b),
        (false, true) => to_box(cb, b, a),
        (false, false) => true,
    }
}

/// `v` as a number. A field nobody typed in and a global nothing was put into count as 0, as in a formula.
fn counted(v: &Value) -> Option<f64> {
    v.as_number().or_else(|| text_of(v).trim().is_empty().then_some(0.0))
}

/// An expression on its own (a watch's), as a script would read it.
fn expression(src: &str) -> Result<Expr> {
    let src = src.trim();
    let lines = ast::parse_statements(&format!("get {}", src.strip_prefix('=').unwrap_or(src))).map_err(|e| fail(e.line, e.message))?;
    match lines.as_slice() {
        [Line { stmt: Stmt::Get(e), .. }] => {
            formula::references(&e.src).map_err(|err| fail(e.line, err.message))?;
            Ok(e.clone())
        }
        _ => Err(fail(1, "not a single expression")),
    }
}

/// The value of an expression as things stand, changing nothing: what a watch shows. The globals
/// set so far can be used without declaring them.
pub(crate) fn peek(s: &Session, src: &str) -> Result<Value> {
    let e = expression(src)?;
    let frame = Frame { target: Target::Card(s.current), globals: s.globals.keys().cloned().collect(), ..Frame::default() };
    s.without_chance(|| frame.eval(s, &e))
}

/// Whether an expression is about objects of the card shown.
pub(crate) fn mentions_objects(s: &Session, src: &str) -> Result<bool> {
    let e = expression(src)?;
    let names = formula::references(&e.src).unwrap_or_default();
    Ok(!e.refs.is_empty() || names.iter().any(|n| crate::cmd::watch::names_a_widget(s, n)))
}

/// An HTTP request from a stack: refused, before the host sees it, when the stack lists the hosts
/// it may reach (`hosts` in stack.json) and this URL's host is not one of them; nor is it sent on to
/// another host by one that is.
pub(crate) fn web(
    s: &mut Session,
    method: &str,
    url: &str,
    body: &str,
) -> std::result::Result<hs_runtime::host::HttpResponse, hs_runtime::HostError> {
    let hosts = &s.file.stack.hosts;
    if !hs_runtime::host::host_allowed(hosts, url) {
        let host = hs_runtime::host::url_host(url).unwrap_or(url);
        return Err(hs_runtime::HostError::Failed(format!("this stack may only reach {}, not {host}", hosts.join(", "))));
    }
    let follow = hs_runtime::host::Follow::for_hosts(hosts);
    let request = hs_runtime::host::HttpRequest { follow, ..hs_runtime::host::HttpRequest::plain(method, url, body) };
    let reply = s.host.http_job(request)?()?;
    if !method.eq_ignore_ascii_case("GET") {
        s.reached("a web service");
    }
    Ok(reply)
}

/// Whether running `sql` may change the database.
fn changes_data(sql: &str) -> bool {
    let words = sql.to_ascii_lowercase();
    let mut words = words.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty());
    match words.next() {
        Some("select" | "pragma" | "explain" | "values") | None => false,
        Some("with") => words.any(|w| matches!(w, "insert" | "update" | "delete" | "replace")),
        Some(_) => true,
    }
}

/// Runs SQL in the stack's database, noting when it may have changed it.
pub(crate) fn query(s: &mut Session, sql: &str, args: &[Value]) -> std::result::Result<hs_runtime::host::Rows, hs_runtime::HostError> {
    let rows = s.host.query(sql, args)?;
    if changes_data(sql) {
        s.reached("the database");
    }
    Ok(rows)
}

/// Whether a rule's condition holds for `me`: a script expression (`field "Name" is not empty`)
/// or a formula starting with `=`. An empty condition always holds. The globals set so far can be used
/// without declaring them, as a condition has no place to do that.
pub(crate) fn condition_holds(s: &mut Session, me: Option<WidgetId>, condition: &str) -> Result<bool> {
    let cond = condition.trim();
    if cond.is_empty() {
        return Ok(true);
    }
    if cond.starts_with('=') {
        return Ok(value_in_rule(s, me, cond)?.is_truthy());
    }
    let bad = |m: &str| EngineError::Refused(format!("the condition `{cond}`: {m}"));
    // Parsed as the expression of a `get`, so it reads exactly as it would in a script.
    let lines = ast::parse_statements(&format!("get {cond}")).map_err(|e| bad(&e.message))?;
    match lines.as_slice() {
        [Line { stmt: Stmt::Get(e), .. }] => {
            let globals = s.globals.keys().cloned().collect();
            let frame = Frame { me, target: me.map_or(Target::Card(s.current), Target::Widget), globals, ..Frame::default() };
            Ok(frame.worked_out(s, e).map_err(|e| bad(&e.to_string()))?.is_truthy())
        }
        _ => Err(bad("not a single expression")),
    }
}

/// Extracts `archive` into `to`: `media:<name>` is one of the stack's own media (an installer's
/// payload travels inside the `.stack`), anything else a path.
pub(crate) fn extract(s: &mut Session, archive: &str, to: &str) -> Result<u64> {
    let refused = |e: hs_runtime::HostError| EngineError::Refused(e.to_string());
    let files = match archive.strip_prefix("media:") {
        Some(name) => {
            let bytes = s.file.media.get(name).cloned().ok_or_else(|| EngineError::NotFound(format!("media `{name}` in this stack")))?;
            s.host.extract_archive_bytes(&bytes, to).map_err(refused)?
        }
        None => s.host.extract_archive(archive, to).map_err(refused)?,
    };
    s.reached("files");
    Ok(files)
}

/// The stack's media entry `what` names: the exact name, else one whose name without its
/// extension matches in any case (`play "Chime"` finds `chime.wav`).
pub fn media_named<'a>(media: &'a BTreeMap<String, Vec<u8>>, what: &str) -> Option<(&'a str, &'a [u8])> {
    if let Some((name, bytes)) = media.get_key_value(what) {
        return Some((name, bytes));
    }
    let stem = |name: &str| name.rsplit_once('.').map_or(name, |(s, _)| s).to_string();
    media
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(what) || stem(name).eq_ignore_ascii_case(what))
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
}

/// Plays `what` (`play` statements, Play sound blocks): `stop` ends every sound; one of the
/// stack's media by name; otherwise whatever the host plays by name (`beep`, a file's path).
/// A sound that is not allowed, or a machine with no sound output, is silent rather than an
/// error, as a beep is: sound never stops a stack. A sound the stack does not have is an error.
pub(crate) fn play(s: &mut Session, what: &str) -> Result<()> {
    use hs_runtime::HostError;
    if s.finishing {
        return Ok(());
    }
    let what = what.trim();
    let result = if what.eq_ignore_ascii_case("stop") {
        s.host.stop_sounds();
        Ok(())
    } else {
        match media_named(&s.file.media, what) {
            Some((name, bytes)) => s.host.play_media(name, bytes),
            None => s.host.play_sound(what),
        }
    };
    match result {
        Ok(()) | Err(HostError::Denied(_) | HostError::Unsupported(_)) => Ok(()),
        Err(e) => Err(EngineError::Refused(e.to_string())),
    }
}

/// Whether `name` (in small letters) means something in every expression, whatever is on the card.
pub(crate) fn always_there(name: &str) -> bool {
    const NAMES: [&str; 20] = [
        "empty",
        "quote",
        "space",
        "tab",
        "return",
        "cr",
        "linefeed",
        "comma",
        "pi",
        "mouseh",
        "mousex",
        "mousev",
        "mousey",
        "random",
        "result",
        "target",
        "errormessage",
        "errorplace",
        "ticks",
        "seconds",
    ];
    NAMES.contains(&name) || name.strip_suffix("key").is_some_and(hs_runtime::message::is_key)
}

/// The property that holds a widget's main value.
pub(crate) fn main_prop(kind: WidgetKind) -> &'static str {
    match kind {
        WidgetKind::Button => "label",
        WidgetKind::Checkbox => "checked",
        WidgetKind::Slider => "value",
        WidgetKind::Dropdown => "selected",
        _ => "text",
    }
}

/// The property that holds what `w` is for: a role's state, or else its kind's main value.
pub(crate) fn own_prop(w: &hs_doc::Widget) -> &'static str {
    w.role.and_then(hs_doc::roles::state_prop).unwrap_or_else(|| main_prop(w.kind))
}

/// A widget's main value: a field's text, a button's label, a dropdown's selected option text.
pub(crate) fn main_value(s: &Session, id: WidgetId) -> Result<Value> {
    let (kind, role) = s.stack().find_widget(id).map(|(_, w)| (w.kind, w.role)).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    if let Some(prop) = role.and_then(hs_doc::roles::state_prop) {
        return get_property(s, id, prop);
    }
    let v = get_property(s, id, main_prop(kind))?;
    if kind == WidgetKind::Dropdown {
        let options = options(&get_property(s, id, "options")?);
        let at = v.as_number().unwrap_or(0.0).max(0.0) as usize;
        return Ok(Value::Text(options.get(at).cloned().unwrap_or_default()));
    }
    Ok(v)
}

pub(crate) fn set_main_value(s: &mut Session, id: WidgetId, v: Value) -> Result<()> {
    let (kind, role) = s.stack().find_widget(id).map(|(_, w)| (w.kind, w.role)).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    // An object with an input role keeps its state in that role's prop (hs_doc::roles).
    if let Some(role) = role
        && let Some(prop) = hs_doc::roles::state_prop(role)
    {
        let v = match role {
            hs_doc::Role::Checkbox | hs_doc::Role::Toggle => Value::Bool(v.is_truthy()),
            hs_doc::Role::Slider => Value::Number(v.as_number().unwrap_or(0.0)),
            hs_doc::Role::List => {
                let items = s.stack().find_widget(id).map(|(_, w)| hs_doc::roles::items(w)).unwrap_or_default();
                let text = v.as_text();
                match items.iter().position(|i| i.eq_ignore_ascii_case(&text)) {
                    Some(i) => Value::Number(i as f64),
                    None => Value::Number(v.as_number().unwrap_or(-1.0)),
                }
            }
            _ => v,
        };
        return set_property(s, id, prop, v);
    }
    let v = match kind {
        WidgetKind::Dropdown => {
            let options = options(&get_property(s, id, "options")?);
            let text = v.as_text();
            match options.iter().position(|o| o.eq_ignore_ascii_case(&text)) {
                Some(i) => Value::Number(i as f64),
                None => Value::Number(v.as_number().unwrap_or(0.0)),
            }
        }
        WidgetKind::Checkbox => Value::Bool(v.is_truthy()),
        _ => v,
    };
    set_property(s, id, main_prop(kind), v)
}

pub(crate) fn options(v: &Value) -> Vec<String> {
    match v {
        Value::List(items) => items.iter().map(Value::as_text).collect(),
        other => other.as_text().lines().map(str::to_string).collect(),
    }
}

pub(crate) fn to_val(v: &Value) -> Val {
    match v {
        Value::Null => Val::Text(String::new()),
        Value::Bool(b) => Val::Bool(*b),
        Value::Number(n) => Val::Num(*n),
        Value::Text(t) => Val::Text(t.clone()),
        Value::List(items) => Val::Text(items.iter().map(|i| formula::to_text(&to_val(i))).collect::<Vec<_>>().join("\n")),
    }
}

fn from_val(v: Val) -> Value {
    match v {
        Val::Num(n) => Value::Number(n),
        Val::Text(t) => Value::Text(t),
        Val::Bool(b) => Value::Bool(b),
    }
}

/// A value as scripts show it (`put 3` shows `3`, not `3.0`).
pub(crate) fn text_of(v: &Value) -> String {
    formula::to_text(&to_val(v))
}

/// Re-evaluates the formulas of the current card's widgets (and its background's) in dependency
/// order, writing each result into its property; a formula that fails shows `#error: ...`, one on
/// a cycle `#cycle`. Runs after every command, so formulas behave like spreadsheet cells.
pub(crate) fn recalculate(s: &mut Session) {
    let Some(card) = s.stack().card(s.current) else { return };
    // (formula name, widget, property, source)
    let mut found: Vec<(String, WidgetId, String, String)> = Vec::new();
    for owner in [Owner::Background(card.background), Owner::Card(card.id)] {
        crate::cmd::switch::walk_running(s.stack(), owner, &mut |w| {
            for (prop, src) in &w.logic.formulas {
                let name = if prop.eq_ignore_ascii_case(main_prop(w.kind)) { w.name.to_ascii_lowercase() } else { format!("{}.{prop}", w.name) };
                found.push((name, w.id, prop.clone(), src.clone()));
            }
        });
    }
    if found.is_empty() {
        return;
    }
    let graph: Vec<(String, Vec<String>)> = found.iter().map(|(n, _, _, src)| (n.clone(), crate::cmd::names::read_by(src))).collect();
    let (order, cycle) = match recalc::order(&graph) {
        Ok(order) => (order, Vec::new()),
        Err(cycle) => {
            let healthy: Vec<(String, Vec<String>)> = graph.iter().filter(|(n, _)| !cycle.names.contains(n)).cloned().collect();
            (recalc::order(&healthy).unwrap_or_default(), cycle.names)
        }
    };
    let by_name = |n: &String| found.iter().find(|(name, ..)| name == n).cloned();
    for (_, id, prop, _) in cycle.iter().filter_map(by_name) {
        let _ = set_if_changed(s, id, &prop, Value::from("#cycle"));
    }
    for (_, id, prop, src) in order.iter().filter_map(by_name) {
        let v = eval_value(s, Some(id), &src).unwrap_or_else(|e| Value::Text(format!("#error: {e}")));
        let _ = set_if_changed(s, id, &prop, v);
    }
}

fn set_if_changed(s: &mut Session, id: WidgetId, prop: &str, v: Value) -> Result<()> {
    if get_property(s, id, prop)? == v { Ok(()) } else { set_property(s, id, prop, v) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flow {
    Next,
    Exit,
    Pass,
    Return,
    NextRepeat,
    ExitRepeat,
    /// The script came to a `wait`: [`Frame::rest`] holds what is left of it.
    Wait,
}

/// A running script: what its names mean and, while it waits, what is left to run.
#[derive(Clone, Debug)]
pub(crate) struct Frame {
    me: Option<WidgetId>,
    target: Target,
    locals: BTreeMap<String, Value>,
    globals: BTreeSet<String>,
    depth: usize,
    /// How long the `wait` it came to lasts, in seconds.
    wait: f64,
    /// What it stopped to ask, when it waits for an answer.
    question: Option<Question>,
    /// The connection it stopped for, when it waits for the end of its program.
    program: Option<String>,
    /// What is left after a `wait`, from the innermost block outwards.
    rest: Vec<Rest>,
    /// How many loops without a count the line running now is inside of.
    endless: usize,
    /// It is a formula or an action's value, which has no place to declare a global: one can be read all the
    /// same, unless an object has its name.
    loose: bool,
}

/// Whether nothing but its own lines ends a loop.
fn endless(kind: &Repeat) -> bool {
    matches!(kind, Repeat::Forever | Repeat::While(_) | Repeat::Until(_))
}

/// What is left of one block of a script that waits.
#[derive(Clone, Debug)]
enum Rest {
    Lines(Vec<Line>),
    Loop { kind: Repeat, body: Vec<Line>, at: At },
}

/// Where a `repeat` has got to: its line, and the count it is at, ends at and goes up by.
#[derive(Clone, Copy, Debug)]
struct At {
    line: usize,
    i: f64,
    end: f64,
    step: f64,
    /// It does nothing but wait for its condition: a `wait until`.
    only_waits: bool,
}

impl Default for Frame {
    fn default() -> Self {
        Frame {
            me: None,
            target: Target::Stack,
            locals: BTreeMap::new(),
            globals: BTreeSet::new(),
            depth: 0,
            wait: 0.0,
            question: None,
            program: None,
            rest: Vec::new(),
            endless: 0,
            loose: false,
        }
    }
}

impl Frame {
    /// The object whose script this is.
    pub(crate) fn target(&self) -> Target {
        self.target
    }

    /// The wait this script came to, when that is how it stopped.
    fn paused(mut self, flow: Flow) -> Option<Pause> {
        let (question, program) = (self.question.take(), self.program.take());
        let until = self.rest.iter().any(|r| matches!(r, Rest::Loop { at, .. } if at.only_waits));
        (flow == Flow::Wait).then_some(Pause { seconds: self.wait, program, question, until, into: None, script: Some(self) })
    }

    /// What the person answered.
    pub(crate) fn is_told(&mut self, answer: Value) {
        self.locals.insert("it".into(), answer);
    }

    /// Asks the person, and stops until there is an answer. While a stack is edited there is nobody to ask.
    fn asks(&mut self, s: &mut Session, q: Question) -> Flow {
        if s.finishing {
            return Flow::Exit;
        }
        if runs(s) {
            self.question = Some(q);
            return Flow::Wait;
        }
        s.result = q.unasked();
        self.is_told(q.unasked());
        Flow::Next
    }

    fn block(&mut self, s: &mut Session, lines: &[Line]) -> Result<Flow> {
        for (n, l) in lines.iter().enumerate() {
            let flow = self.line(s, l)?;
            if flow == Flow::Wait {
                self.rest.push(Rest::Lines(lines[n + 1..].to_vec()));
            }
            if flow != Flow::Next {
                return Ok(flow);
            }
        }
        Ok(Flow::Next)
    }

    fn line(&mut self, s: &mut Session, l: &Line) -> Result<Flow> {
        if !l.calls {
            return self.does(s, &l.stmt, l.line);
        }
        let mut stmt = l.stmt.clone();
        stmt.each_call(&mut |call| self.call(s, call, l.line))?;
        self.does(s, &stmt, l.line)
    }

    /// Runs a function of the app's own that is a part of a value.
    fn call(&self, s: &mut Session, call: &mut ast::Call, line: usize) -> Result<()> {
        let values = call.args.iter().map(|a| self.eval(s, a)).collect::<Result<Vec<_>>>()?;
        let (before, waiting) = (std::mem::replace(&mut s.result, Value::Text(String::new())), s.waiting.len());
        let there = send_with(s, self.target, &call.name, &values, self.depth + 1);
        let gave = std::mem::replace(&mut s.result, before);
        if !there? {
            let asked = crate::calls::call(s, &call.name, &values).ok_or_else(|| fail(line, format!("there is no function `{}`", call.name)))?;
            call.gave = Some(asked.map_err(|e| fail(line, e))?);
            return Ok(());
        }
        if s.waiting.len() > waiting {
            s.waiting.truncate(waiting);
            return Err(fail(line, format!("`{}` waits, and is a part of a value here: call it on a line by itself", call.name)));
        }
        call.gave = Some(gave);
        Ok(())
    }

    /// The value of `e` once the functions of the app's own in it have run.
    fn worked_out(&self, s: &mut Session, e: &Expr) -> Result<Value> {
        if !e.calls() {
            return self.eval(s, e);
        }
        let mut e = e.clone();
        let line = e.line;
        e.each_call(&mut |call| self.call(s, call, line))?;
        self.eval(s, &e)
    }

    fn does(&mut self, s: &mut Session, stmt: &Stmt, line: usize) -> Result<Flow> {
        match stmt {
            Stmt::Put { value, into } => {
                let v = self.eval(s, value)?;
                match into {
                    None => s.say(Output::Message(text_of(&v))),
                    Some((prep, place)) => {
                        let v = match prep {
                            Prep::Into => v,
                            Prep::After => Value::Text(text_of(&self.read(s, place, line)?) + &text_of(&v)),
                            Prep::Before => Value::Text(text_of(&v) + &text_of(&self.read(s, place, line)?)),
                        };
                        self.write(s, place, v, line)?;
                    }
                }
            }
            Stmt::Set { place, value } => {
                let v = self.eval(s, value)?;
                self.write(s, place, v, line)?;
            }
            Stmt::Get(e) => {
                let v = self.eval(s, e)?;
                self.locals.insert("it".into(), v);
            }
            Stmt::Go(to) => {
                let r = match to {
                    GoTo::Next => CardRef::Next,
                    GoTo::Previous | GoTo::Back => CardRef::Previous,
                    GoTo::First => CardRef::First,
                    GoTo::Last => CardRef::Last,
                    GoTo::Card(e) => match self.eval(s, e)? {
                        Value::Number(n) if s.stack().card(hs_doc::CardId(n as u64)).is_some() => CardRef::Id { id: hs_doc::CardId(n as u64) },
                        v => CardRef::Named { name: text_of(&v) },
                    },
                };
                let id = card_of(s.stack(), s.current, &r).map_err(|e| fail(line, e))?;
                arrive(s, id, self.depth + 1)?;
            }
            Stmt::Send { message, to } => {
                let message = text_of(&self.eval(s, message)?);
                let target = match to {
                    Some(Obj::Whole { what, name }) => self.whole(s, what, name.as_deref(), line)?,
                    Some(obj) => Target::Widget(self.object(s, obj, line)?),
                    None => self.target,
                };
                send_with(s, target, &message, &[], self.depth + 1)?;
            }
            Stmt::Broadcast(message) => {
                let message = text_of(&self.eval(s, message)?);
                tell_everyone(s, &message, self.depth + 1)?;
            }
            Stmt::Wait { time, ticks } => {
                let time = seconds_of(&self.eval(s, time)?).map_err(|e| fail(line, e))?;
                // Only Browse mode has a clock: while a stack is edited nothing waits, and a loop
                // that only ever waits for the next time round ends.
                if runs(s) {
                    self.wait = if *ticks { time / 60.0 } else { time };
                    return Ok(Flow::Wait);
                }
                if self.endless > 0 {
                    return Ok(Flow::Exit);
                }
            }
            Stmt::WaitUntil(until) => {
                // While a stack is edited nothing waits, and what somebody left behind waits no longer.
                if !runs(s) {
                    return Ok(if s.finishing { Flow::Exit } else { Flow::Next });
                }
                let said = || crate::written::spoken(until).unwrap_or_else(|| until.src.clone());
                s.note(1, || format!("waits until {}", said()));
                let nap =
                    Line { line, stmt: Stmt::Wait { time: Expr { src: LOOKS_EVERY.into(), refs: Vec::new(), line }, ticks: false }, calls: false };
                let at = At { line, i: 0.0, end: 0.0, step: 0.0, only_waits: true };
                return self.looping(s, &Repeat::Until(until.clone()), &[nap], at);
            }
            Stmt::Pass => return Ok(Flow::Pass),
            Stmt::ExitHandler => return Ok(Flow::Exit),
            Stmt::ExitRepeat => return Ok(Flow::ExitRepeat),
            Stmt::NextRepeat => return Ok(Flow::NextRepeat),
            Stmt::Return(e) => {
                s.result = match e {
                    Some(e) => self.eval(s, e)?,
                    None => Value::Null,
                };
                return Ok(Flow::Return);
            }
            Stmt::If { cond, then, otherwise } => {
                let branch = if self.truthy(s, cond)? { then } else { otherwise };
                return self.block(s, branch);
            }
            Stmt::Repeat { kind, body } => return self.repeat(s, kind, body, line),
            Stmt::Global(names) => {
                for n in names {
                    s.globals.entry(n.clone()).or_insert(Value::Text(String::new()));
                    self.globals.insert(n.clone());
                }
            }
            Stmt::Answer(e, choices) => {
                let text = text_of(&self.eval(s, e)?);
                if !choices.is_empty() {
                    let choices = choices.iter().map(|c| Ok(text_of(&self.eval(s, c)?))).collect::<Result<_>>()?;
                    return Ok(self.asks(s, Question { text, given: String::new(), choices }));
                }
                s.say(Output::Answer(text));
            }
            Stmt::Ask { question, given } => {
                let text = text_of(&self.eval(s, question)?);
                let given = given.as_ref().map_or(Ok(String::new()), |g| Ok::<_, EngineError>(text_of(&self.eval(s, g)?)))?;
                return Ok(self.asks(s, Question { text, given, choices: Vec::new() }));
            }
            Stmt::Visible { obj, show } => {
                let id = self.object(s, obj, line)?;
                if !windows::show(s, id, *show, self.me, self.depth).map_err(|e| fail(line, e))? {
                    set_property(s, id, "visible", Value::Bool(*show))?;
                }
            }
            Stmt::Window { obj, does } => {
                let id = obj.as_ref().map(|o| self.object(s, o, line)).transpose()?.or_else(|| windows::this_one(s, self.me));
                let done = match (id, does) {
                    (Some(id), Opens::Close) => windows::close(s, id, self.depth),
                    (Some(id), _) => windows::open(s, id, self.me, *does == Opens::Either, self.depth),
                    (None, _) => Ok(()),
                };
                done.map_err(|e| fail(line, e))?;
            }
            Stmt::Arith { op, value, place } => {
                let number = |v: &Value, what: &str| counted(v).ok_or_else(|| fail(line, format!("{what} is not a number: \"{}\"", text_of(v))));
                let old = number(&self.read(s, place, line)?, "the container")?;
                let by = number(&self.eval(s, value)?, "the value")?;
                let new = match op {
                    ArithOp::Add => old + by,
                    ArithOp::Subtract => old - by,
                    ArithOp::Multiply => old * by,
                    ArithOp::Divide if by == 0.0 => return Err(fail(line, "division by zero")),
                    ArithOp::Divide => old / by,
                };
                self.write(s, place, Value::Number(new), line)?;
            }
            Stmt::Delete(place) => {
                if let Place::Chunk { kind, from, to, of } = place {
                    let mut pieces = kind.split(&text_of(&self.read(s, of, line)?));
                    let (a, b) = self.span(s, from, to.as_deref(), line)?;
                    let end = b.min(pieces.len());
                    pieces.drain((a - 1).min(end)..end);
                    self.write(s, of, Value::Text(pieces.join(kind.joiner())), line)?;
                }
            }
            Stmt::Play(e) => {
                // `play stop` names no sound: HyperCard's way to end them all.
                let what = if e.src.trim().eq_ignore_ascii_case("stop") { "stop".to_string() } else { text_of(&self.eval(s, e)?) };
                play(s, &what).map_err(|e| fail(line, e))?;
            }
            Stmt::Beep => {
                // A beep that is not allowed is silent, not an error.
                if !s.finishing {
                    let _ = s.host.play_sound("beep");
                }
            }
            // A handler of the stack's own called `refresh` comes before the data sources.
            Stmt::Refresh(None) if crate::cmd::browse::has_handler_for(s, self.target, "refresh") => {
                send_with(s, self.target, "refresh", &[], self.depth + 1)?;
            }
            Stmt::Refresh(name) => {
                let name = match name {
                    Some(e) => Some(text_of(&self.eval(s, e)?)),
                    None => None,
                };
                crate::cmd::data::refresh(s, name.as_deref(), self.depth).map_err(|e| fail(line, e))?;
            }
            Stmt::Program { does, name } => {
                let name = text_of(&self.eval(s, name)?);
                match does {
                    Does::Start => programs::start(s, &name, false).map_err(|e| fail(line, e))?,
                    Does::Stop => programs::stop(s, &name).map_err(|e| fail(line, e))?,
                    Does::Run => {
                        if let Some(pause) = programs::run(s, &name).map_err(|e| fail(line, e))? {
                            self.program = pause.program;
                            return Ok(Flow::Wait);
                        }
                    }
                }
            }
            Stmt::Tell { text, program } => {
                let (text, name) = (text_of(&self.eval(s, text)?), text_of(&self.eval(s, program)?));
                programs::tell(s, &name, &text).map_err(|e| fail(line, e))?;
            }
            Stmt::Extract { archive, to } => {
                let (archive, to) = (text_of(&self.eval(s, archive)?), text_of(&self.eval(s, to)?));
                let n = extract(s, &archive, &to).map_err(|e| fail(line, e))?;
                self.locals.insert("it".into(), Value::Number(n as f64));
            }
            Stmt::CopyFile { from, to } => {
                let (from, to) = (text_of(&self.eval(s, from)?), text_of(&self.eval(s, to)?));
                s.host.copy_file(&from, &to).map_err(|e| fail(line, e))?;
                s.reached("files");
            }
            Stmt::WriteFile { text, path } => {
                let (text, path) = (text_of(&self.eval(s, text)?), text_of(&self.eval(s, path)?));
                s.host.write_text(&path, &text).map_err(|e| fail(line, e))?;
                s.reached("files");
            }
            Stmt::ReadFile(path) => {
                let path = text_of(&self.eval(s, path)?);
                let text = s.host.read_text(&path).map_err(|e| fail(line, e))?;
                self.locals.insert("it".into(), Value::Text(text));
            }
            Stmt::GetUrl(url) => {
                let url = text_of(&self.eval(s, url)?);
                let r = web(s, "GET", &url, "").map_err(|e| fail(line, e))?;
                self.locals.insert("it".into(), Value::Text(r.body));
            }
            Stmt::Query { sql, args, into } => {
                let sql = text_of(&self.eval(s, sql)?);
                let args = args.iter().map(|a| self.eval(s, a)).collect::<Result<Vec<_>>>()?;
                let rows = query(s, &sql, &args).map_err(|e| fail(line, e))?;
                let as_text = rows.rows.iter().map(|r| r.iter().map(text_of).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n");
                let table = match into {
                    Some(Place::Obj(obj)) => {
                        Some(self.object(s, obj, line)?).filter(|id| s.stack().find_widget(*id).is_some_and(|(_, w)| w.kind.holds_rows()))
                    }
                    _ => None,
                };
                match (into, table) {
                    (_, Some(id)) => {
                        set_property(s, id, "columns", Value::List(rows.columns.into_iter().map(Value::Text).collect()))?;
                        set_property(s, id, "rows", Value::List(rows.rows.into_iter().map(Value::List).collect()))?;
                    }
                    (Some(place), None) => self.write(s, place, Value::Text(as_text), line)?,
                    (None, None) => {
                        self.locals.insert("it".into(), Value::Text(as_text));
                    }
                }
            }
            Stmt::Call { name, args } => {
                let values = args.iter().map(|a| self.eval(s, a)).collect::<Result<Vec<_>>>()?;
                if !send_with(s, self.target, name, &values, self.depth + 1)? {
                    let asked = crate::calls::call(s, name, &values).ok_or_else(|| fail(line, format!("no handler for `{name}`")))?;
                    s.result = asked.map_err(|e| fail(line, e))?;
                }
            }
        }
        Ok(Flow::Next)
    }

    fn repeat(&mut self, s: &mut Session, kind: &Repeat, body: &[Line], line: usize) -> Result<Flow> {
        let (i, end, step) = match kind {
            Repeat::With { from, to, down, .. } => {
                let num = |f: &mut Frame, s: &mut Session, e: &Expr| -> Result<f64> {
                    let v = f.eval(s, e)?;
                    counted(&v).ok_or_else(|| fail(line, format!("not a number: \"{}\"", text_of(&v))))
                };
                (num(self, s, from)?, num(self, s, to)?, if *down { -1.0 } else { 1.0 })
            }
            Repeat::Times(e) => {
                let v = self.eval(s, e)?;
                (1.0, counted(&v).ok_or_else(|| fail(line, format!("not a number of times: \"{}\"", text_of(&v))))?.floor(), 1.0)
            }
            _ => (0.0, 0.0, 0.0),
        };
        self.looping(s, kind, body, At { line, i, end, step, only_waits: false })
    }

    /// Runs a `repeat` from where it has got to; one that waits starts counting its limit afresh.
    fn looping(&mut self, s: &mut Session, kind: &Repeat, body: &[Line], at: At) -> Result<Flow> {
        let more = usize::from(endless(kind));
        self.endless += more;
        let flow = self.turns(s, kind, body, at);
        self.endless -= more;
        flow
    }

    fn turns(&mut self, s: &mut Session, kind: &Repeat, body: &[Line], at: At) -> Result<Flow> {
        let At { line, mut i, end, step, only_waits } = at;
        let mut count: u64 = 0;
        loop {
            let go_on = match kind {
                Repeat::Forever => true,
                Repeat::While(c) => self.worked_out(s, c)?.is_truthy(),
                Repeat::Until(c) => !self.worked_out(s, c)?.is_truthy(),
                Repeat::Times(_) => i <= end,
                Repeat::With { var, .. } => {
                    self.locals.insert(var.clone(), Value::Number(i));
                    if step > 0.0 { i <= end } else { i >= end }
                }
            };
            if !go_on {
                return Ok(Flow::Next);
            }
            count += 1;
            if count > MAX_LOOPS {
                return Err(fail(line, format!("repeat ran {MAX_LOOPS} times and was stopped")));
            }
            if count.is_multiple_of(256) && s.until.is_some_and(|u| web_time::Instant::now() > u) {
                return Err(fail(line, STOPPED));
            }
            let flow = self.block(s, body)?;
            i += step;
            match flow {
                Flow::ExitRepeat => return Ok(Flow::Next),
                Flow::Next | Flow::NextRepeat => {}
                Flow::Wait => {
                    self.rest.push(Rest::Loop { kind: kind.clone(), body: body.to_vec(), at: At { line, i, end, step, only_waits } });
                    return Ok(Flow::Wait);
                }
                other => return Ok(other),
            }
        }
    }

    fn truthy(&self, s: &Session, e: &Expr) -> Result<bool> {
        Ok(self.eval(s, e)?.is_truthy())
    }

    fn eval(&self, s: &Session, e: &Expr) -> Result<Value> {
        let mut bound = BTreeMap::new();
        for (name, place) in &e.refs {
            bound.insert(name.clone(), self.read(s, place, e.line)?);
        }
        self.formula(s, &e.src, &bound).map_err(|err| fail(e.line, err.message))
    }

    fn formula(&self, s: &Session, src: &str, bound: &BTreeMap<String, Value>) -> std::result::Result<Value, formula::FormulaError> {
        let lookup = |name: &str| -> Option<Val> {
            if let Some(v) = bound.get(name).or_else(|| self.locals.get(name)) {
                return Some(to_val(v));
            }
            if self.globals.contains(name)
                && let Some(v) = s.globals.get(name)
            {
                return Some(to_val(v));
            }
            let constant = match name {
                "empty" => Some(Val::Text(String::new())),
                "quote" => Some(Val::Text("\"".into())),
                "space" => Some(Val::Text(" ".into())),
                "tab" => Some(Val::Text("\t".into())),
                "return" | "cr" | "linefeed" => Some(Val::Text("\n".into())),
                "comma" => Some(Val::Text(",".into())),
                "pi" => Some(Val::Num(std::f64::consts::PI)),
                // The pointer over the card, in card units (games); -1 when it is elsewhere.
                "mouseh" | "mousex" => Some(Val::Num(s.pointer.map_or(-1.0, |p| p.0))),
                "mousev" | "mousey" => Some(Val::Num(s.pointer.map_or(-1.0, |p| p.1))),
                "random" => Some(Val::Num(s.random())),
                // What the handler called last gave back with `return`.
                "result" => Some(to_val(&s.result)),
                // The name of the object the message was sent to, for a card's handler that hears them all.
                "target" => s.told.and_then(|id| s.stack().find_widget(id)).map(|(_, w)| Val::Text(w.name.clone())),
                // What failed last, for an error rule or handler to say.
                "errormessage" => Some(Val::Text(s.failures.last.as_ref().map(|f| f.message.clone()).unwrap_or_default())),
                "errorplace" => Some(Val::Text(s.failures.last.as_ref().map(|f| f.place.clone()).unwrap_or_default())),
                _ => None,
            };
            let object = || find_named(s.stack(), s.current, name).and_then(|id| main_value(s, id).ok()).map(|v| to_val(&v));
            let global = || s.globals.get(name).filter(|_| self.loose).map(to_val);
            constant.or_else(object).or_else(global).or_else(|| {
                // Clocks and held keys come last, so a widget named Seconds still wins.
                match name {
                    "ticks" => Some(Val::Num((s.opened.elapsed().as_secs_f64() * 60.0).floor())),
                    "seconds" => Some(Val::Num(web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs() as f64))),
                    // `the leftKey`, `the spaceKey`: whether that key is held down now.
                    _ => name
                        .strip_suffix("key")
                        .filter(|k| hs_runtime::message::is_key(k))
                        .map(|k| Val::Bool(s.keys.contains(&hs_runtime::key_name(k)))),
                }
            })
        };
        formula::evaluate(src, &lookup).map(from_val)
    }

    /// The card, the background or the stack a message is sent to.
    fn whole(&self, s: &Session, what: &str, name: Option<&Expr>, line: usize) -> Result<Target> {
        let card = match name {
            Some(name) => card_of(s.stack(), s.current, &CardRef::Named { name: text_of(&self.eval(s, name)?) }).map_err(|e| fail(line, e))?,
            None => s.current,
        };
        Ok(match what {
            "stack" => Target::Stack,
            "background" => s.stack().card(card).map_or(Target::Stack, |c| Target::Background(c.background)),
            _ => Target::Card(card),
        })
    }

    /// The variable `name` of this handler, or the global it declared, when it holds something.
    fn variable<'a>(&'a self, s: &'a Session, name: &str) -> Option<&'a Value> {
        let held = if self.globals.contains(name) { s.globals.get(name) } else { self.locals.get(name) };
        held.filter(|v| !v.as_text().is_empty())
    }

    fn object(&self, s: &Session, obj: &Obj, line: usize) -> Result<WidgetId> {
        match obj {
            Obj::Me => self.me.ok_or_else(|| fail(line, "`me` is not a widget here")),
            Obj::Whole { what, .. } => Err(fail(line, format!("the {what} is no object: name one on it"))),
            Obj::Named { kind, name } => {
                // A bare word is a variable that holds the name (or number), as in HyperTalk, or else the name itself.
                let v = match name.bare() {
                    Some(word) => self.variable(s, &word.to_ascii_lowercase()).cloned().unwrap_or_else(|| Value::from(word)),
                    None => self.eval(s, name)?,
                };
                if let Value::Number(n) = v
                    && s.stack().find_widget(WidgetId(n as u64)).is_some()
                {
                    return Ok(WidgetId(n as u64));
                }
                let name = text_of(&v);
                find_named(s.stack(), s.current, &name).ok_or_else(|| fail(line, format!("no {kind} named \"{name}\" on this card")))
            }
        }
    }

    fn read(&self, s: &Session, place: &Place, line: usize) -> Result<Value> {
        match place {
            Place::Var(name) if self.globals.contains(name) => Ok(s.globals.get(name).cloned().unwrap_or(Value::Text(String::new()))),
            Place::Var(name) => Ok(self.locals.get(name).cloned().unwrap_or(Value::Text(String::new()))),
            Place::Obj(obj) => main_value(s, self.object(s, obj, line)?),
            Place::Prop { prop, obj } => get_property(s, self.object(s, obj, line)?, prop),
            Place::Value(e) => self.eval(s, e),
            Place::Call(call) => call.gave.clone().ok_or_else(|| {
                let words = "is one of the app's own functions, which only a script and a rule can call: let one put what it gives into an object or a global";
                fail(line, format!("`{}` {words}", call.name))
            }),
            Place::Touches(a, b) => Ok(Value::Bool(touch(s.stack(), self.object(s, a, line)?, self.object(s, b, line)?))),
            Place::Count { kind, of } => Ok(Value::Number(kind.split(&text_of(&self.read(s, of, line)?)).len() as f64)),
            Place::Chunk { kind, from, to, of } => {
                let pieces = kind.split(&text_of(&self.read(s, of, line)?));
                let (a, b) = self.span(s, from, to.as_deref(), line)?;
                // Past the end, or a range given backwards, is empty, as in HyperCard.
                let picked: Vec<&str> = pieces.iter().skip(a - 1).take((b + 1).saturating_sub(a)).map(String::as_str).collect();
                Ok(Value::Text(picked.join(kind.joiner())))
            }
        }
    }

    fn write(&mut self, s: &mut Session, place: &Place, v: Value, line: usize) -> Result<()> {
        match place {
            Place::Var(name) if self.globals.contains(name) => {
                s.globals.insert(name.clone(), v);
                Ok(())
            }
            Place::Var(name) => {
                self.locals.insert(name.clone(), v);
                Ok(())
            }
            Place::Obj(obj) => {
                let id = self.object(s, obj, line)?;
                set_main_value(s, id, v)
            }
            Place::Prop { prop, obj } => {
                let id = self.object(s, obj, line)?;
                set_property(s, id, prop, v).map_err(|e| fail(line, e))
            }
            Place::Chunk { kind, from, to, of } => {
                let mut pieces = kind.split(&text_of(&self.read(s, of, line)?));
                let (a, b) = self.span(s, from, to.as_deref(), line)?;
                // Past the end there is made room, as HyperCard does with items and lines.
                if pieces.len() < b {
                    pieces.resize(b, String::new());
                }
                pieces.splice(a - 1..b.max(a - 1), [text_of(&v)]);
                self.write(s, of, Value::Text(pieces.join(kind.joiner())), line)
            }
            Place::Count { .. } | Place::Value(_) | Place::Touches(..) | Place::Call(_) => {
                Err(fail(line, "that can be read, and nothing put into it"))
            }
        }
    }

    /// The first and last number of a chunk: `item 2 to 3`.
    fn span(&self, s: &Session, from: &Expr, to: Option<&Expr>, line: usize) -> Result<(usize, usize)> {
        let index = |e: &Expr| -> Result<usize> {
            let v = self.eval(s, e)?;
            match v.as_number() {
                Some(n) if n >= 1.0 && n.fract() == 0.0 && n <= MAX_LOOPS as f64 => Ok(n as usize),
                _ => Err(fail(line, format!("a chunk number is a whole number from 1, not \"{}\"", text_of(&v)))),
            }
        };
        let a = index(from)?;
        Ok((a, to.map(index).transpose()?.unwrap_or(a)))
    }
}

#[cfg(test)]
mod tests {
    use hs_doc::{Value, WidgetId};
    use serde_json::json;

    use crate::{Output, Session};

    fn widget(s: &mut Session, kind: &str, name: &str) -> u64 {
        s.execute("widget.add", &json!({"kind": kind, "name": name})).unwrap()["id"].as_u64().unwrap()
    }

    #[test]
    fn a_handler_reads_and_writes_fields_and_loops() {
        let mut s = Session::untitled();
        let count = widget(&mut s, "field", "Count");
        let total = widget(&mut s, "field", "Total");
        let b = widget(&mut s, "button", "Go");
        s.execute("widget.set", &json!({"id": count, "props": {"text": "4"}})).unwrap();
        let script = "on mouseUp\n  put 0 into sum\n  repeat with i = 1 to count\n    add i to sum\n  end repeat\n  put sum * 2 into field \"Total\"\n  set the label of me to \"Done \" & sum\n  if sum > 5 then answer \"big\"\nend mouseUp";
        s.execute("widget.set", &json!({"id": b, "script": script})).unwrap();
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        s.execute("message.send", &json!({"target": b, "message": "mouseUp"})).unwrap();
        assert_eq!(s.stack().widget_value(s.current, WidgetId(total), "text"), Value::Number(20.0));
        assert_eq!(s.stack().widget_value(s.current, WidgetId(b), "label"), Value::from("Done 10"));
        assert_eq!(s.output, vec![Output::Answer("big".into())]);
    }

    #[test]
    fn messages_pass_up_and_custom_handlers_take_arguments() {
        let mut s = Session::untitled();
        let b = widget(&mut s, "button", "B");
        let out = widget(&mut s, "field", "Out");
        s.execute("widget.set", &json!({"id": b, "script": "on mouseUp\n  greet \"Ada\", 2\n  pass mouseUp\nend mouseUp"})).unwrap();
        let card_script =
            "on greet who, n\n  put who & \" x\" & n into field \"Out\"\nend greet\non mouseUp\n  put \"!\" after field \"Out\"\nend mouseUp";
        let mut c = s.stack().cards[0].clone();
        c.logic.script = card_script.into();
        s.stack_mut().cards[0] = c;
        s.execute("message.send", &json!({"target": b, "message": "mouseUp"})).unwrap();
        assert_eq!(s.stack().widget_value(s.current, WidgetId(out), "text"), Value::from("Ada x2!"));
        for to in ["this card", "card \"Card 1\"", "card"] {
            s.execute("script.run", &json!({"code": format!("send \"mouseUp\" to {to}")})).unwrap_or_else(|e| panic!("{to}: {e}"));
        }
        assert_eq!(s.stack().widget_value(s.current, WidgetId(out), "text"), Value::from("Ada x2!!!!"));
        assert!(s.execute("script.run", &json!({"code": "send \"mouseUp\" to card \"Nowhere\""})).is_err());
        let r = s.execute("message.send", &json!({"target": out, "message": "nothing"})).unwrap();
        assert_eq!(r["handled"], json!(false));
    }

    #[test]
    fn widget_formulas_recalculate_in_order_and_report_problems() {
        let mut s = Session::untitled();
        let price = widget(&mut s, "field", "Price");
        let qty = widget(&mut s, "field", "Qty");
        let total = widget(&mut s, "text", "Total");
        let label = widget(&mut s, "text", "Label");
        // Label reads Total, which is computed from the fields: order matters, input order does not.
        s.execute("widget.set", &json!({"id": label, "formulas": {"text": "= \"Total: \" & total"}})).unwrap();
        s.execute("widget.set", &json!({"id": total, "formulas": {"text": "= price * qty"}})).unwrap();
        s.execute("widget.set", &json!({"id": price, "props": {"text": "2.5"}})).unwrap();
        s.execute("widget.set", &json!({"id": qty, "props": {"text": "4"}})).unwrap();
        assert_eq!(s.stack().widget_value(s.current, WidgetId(total), "text"), Value::Number(10.0));
        assert_eq!(s.stack().widget_value(s.current, WidgetId(label), "text"), Value::from("Total: 10"));
        s.execute("widget.set", &json!({"id": qty, "props": {"text": "lots"}})).unwrap();
        assert!(s.stack().widget_value(s.current, WidgetId(total), "text").as_text().starts_with("#error"));
        s.execute("widget.set", &json!({"id": price, "formulas": {"text": "= total"}})).unwrap();
        assert_eq!(s.stack().widget_value(s.current, WidgetId(total), "text"), Value::from("#cycle"));
    }

    #[test]
    fn a_ball_touches_what_it_reaches() {
        let mut s = Session::untitled();
        let add = |s: &mut Session, kind: &str, name: &str, at: [i32; 4]| {
            s.execute("widget.add", &json!({"kind": kind, "name": name, "x": at[0], "y": at[1], "width": at[2], "height": at[3]})).unwrap();
        };
        add(&mut s, "ellipse", "Ball", [0, 0, 20, 20]);
        add(&mut s, "rectangle", "Wall", [100, 100, 50, 50]);
        add(&mut s, "ellipse", "Hole", [200, 100, 40, 40]);
        let mut at = |x: f64, y: f64, what: &str| {
            let code =
                format!("set the x of ellipse \"Ball\" to {x}\nset the y of ellipse \"Ball\" to {y}\nput ellipse \"Ball\" touches object \"{what}\"");
            s.execute("script.run", &json!({"code": code})).unwrap()["output"][0] == "true"
        };
        assert!(at(110.0, 85.0, "Wall") && !at(110.0, 79.0, "Wall"), "from above");
        // At a corner the boxes meet before the round ball does.
        assert!(!at(82.0, 82.0, "Wall") && at(84.0, 84.0, "Wall"));
        assert!(at(230.0, 110.0, "Hole") && !at(234.0, 86.0, "Hole"));
        s.execute("script.run", &json!({"code": "hide object \"Wall\"\nset the x of ellipse \"Ball\" to 110\nset the y of ellipse \"Ball\" to 110"}))
            .unwrap();
        assert_eq!(
            s.execute("script.run", &json!({"code": "put ellipse \"Ball\" is touching rectangle \"Wall\""})).unwrap()["output"],
            json!(["false"])
        );
        assert_eq!(s.execute("stack.check", &json!({})).unwrap()["problems"], json!([]));
    }

    #[test]
    fn a_global_nothing_was_put_into_counts_as_nothing() {
        let mut s = Session::untitled();
        let code = "global day\nput 0 into n\nrepeat with i = 1 to day\nadd 1 to n\nend repeat\nrepeat day\nadd 1 to n\nend repeat\nput n + day";
        assert_eq!(s.execute("script.run", &json!({"code": code})).unwrap()["output"], json!(["0"]));
        assert!(s.execute("script.run", &json!({"code": "repeat with i = 1 to \"many\"\nbeep\nend repeat"})).is_err());
    }

    #[test]
    fn chunk_expressions() {
        let mut s = Session::untitled();
        widget(&mut s, "field", "Tags");
        s.execute("script.run", &json!({"code": "put \"red,green,blue\" into field \"Tags\""})).unwrap();
        let said = |s: &mut Session, code: &str| {
            s.execute("script.run", &json!({"code": code})).unwrap()["output"][0].as_str().unwrap_or_default().to_string()
        };
        assert_eq!(said(&mut s, "put word 2 of \"the quick  brown fox\""), "quick");
        assert_eq!(said(&mut s, "put item 2 to 3 of field \"Tags\""), "green,blue");
        assert_eq!(said(&mut s, "put char 1 of item 3 of field \"Tags\" & \"!\""), "b!");
        assert_eq!(said(&mut s, "put the number of items in field \"Tags\""), "3");
        assert_eq!(said(&mut s, "put \"a\" & return & \"b\" into x\nput line 2 of x"), "b");
        assert_eq!(said(&mut s, "put word 9 of \"too short\" & \"|\""), "|");
        // A variable named like a chunk is still a variable.
        assert_eq!(said(&mut s, "put 5 into line\nput line + 1"), "6");
        assert!(s.execute("script.run", &json!({"code": "put word 0 of \"a b\""})).is_err());
        // One is put into in its place, with room made for it.
        assert_eq!(said(&mut s, "put \"a,b,c\" into x\nput \"-\" into item 2 of x\nput x"), "a,-,c");
        assert_eq!(said(&mut s, "put \"a\" into x\nput 7 into item (1 + 2) of x\nadd 1 to item 3 of x\nput x"), "a,,8");
        assert_eq!(said(&mut s, "put \"Z\" into char 1 of item 2 of field \"Tags\"\nput field \"Tags\""), "red,Zreen,blue");
        assert_eq!(said(&mut s, "put \"abcd\" into x\nput \"\" into char 2 to 3 of x\nput x"), "ad");
        assert_eq!(said(&mut s, "put \"a,b,c\" into x\ndelete item 2 of x\ndelete item 9 of x\nput x"), "a,c");
        assert_eq!(said(&mut s, "put \"a,b\" into x\ndelete item 1 to 2 of x\nput x & \"|\""), "|");
        assert!(s.execute("script.run", &json!({"code": "put 1 into the number of items in x"})).is_err());
    }

    #[test]
    fn clocks() {
        let mut s = Session::untitled();
        let said = |s: &mut Session, code: &str| {
            s.execute("script.run", &json!({"code": code})).unwrap()["output"][0].as_str().unwrap_or_default().to_string()
        };
        assert!(said(&mut s, "put the ticks >= 0").eq_ignore_ascii_case("true"));
        // From 2026-01-01 to 2100-01-01, in seconds since 1970.
        assert!(said(&mut s, "put the seconds > 1767225600 and the seconds < 4102444800").eq_ignore_ascii_case("true"));
        // A widget named Seconds wins over the clock.
        let id = widget(&mut s, "field", "Seconds");
        s.execute("widget.set", &json!({"id": id, "props": {"text": "7"}})).unwrap();
        assert_eq!(said(&mut s, "put seconds"), "7");
    }

    #[test]
    fn runaway_loops_and_script_errors_change_nothing() {
        let mut s = Session::untitled();
        let b = widget(&mut s, "button", "B");
        s.execute(
            "widget.set",
            &json!({"id": b, "script": "on mouseUp\n  set the label of me to \"x\"\n  repeat forever\n  end repeat\nend mouseUp"}),
        )
        .unwrap();
        let err = s.execute("message.send", &json!({"target": b, "message": "mouseUp"})).unwrap_err();
        assert!(err.to_string().contains("line 3"), "{err}");
        assert_eq!(s.stack().widget_value(s.current, WidgetId(b), "label"), Value::from("Button"));
        s.execute("widget.set", &json!({"id": b, "script": "on mouseUp\n  put 1 +\nend mouseUp"})).unwrap();
        assert!(s.execute("message.send", &json!({"target": b, "message": "mouseUp"})).is_err());
    }
}
