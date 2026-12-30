//! Data (the research's "connectors"): CSV or JSON into tables of the stack's own database, so
//! rules, scripts and tables can use a spreadsheet's or a web service's data.
//!
//! `data.import` takes the text as a parameter (the editor reads the file the person picks), so
//! the engine never opens files. A **data source** ([`hs_doc::DataSource`]) is a web address whose
//! reply fills a table afresh each time it is refreshed: by `data.refresh`, the rule action
//! Refresh data, the script's `refresh data "name"`, or the editor and player, which fetch on
//! another thread ([`source_job`], then [`receive`]) when Browse mode starts and every so many
//! seconds after. Each refresh sends `dataChanged` (with the source's name) to the card in Browse
//! mode, so a rule there can query the table again.
//!
//! A source may sign in, send headers and ask with a POST ([`super::sign_in`]). When it fails, what
//! was sent and what came back is kept to be looked at, and a front end stops fetching it on its
//! timer after [`GIVE_UP`] failures in a row.

use std::cmp::Reverse;

use hs_doc::{DataSource, Stack, Value};
use hs_runtime::Capability;
use hs_runtime::Target;
use hs_runtime::host::{HttpJob, HttpResponse, host_allowed, url_host};
use serde_json::{Value as Json, json};

use super::CommandSpec;
use super::params::{opt_bool, opt_str, opt_u64, req_str};
use super::sign_in;
use crate::{EngineError, Mode, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "data.import",
            "Import data",
            "{text, format?: \"csv\"|\"json\" (default: json when it starts with [ or {, else csv), table, replace?: bool} (CSV, or the same with tabs or semicolons between the cells, with a header row; or JSON - an array of objects, or an object holding one - becomes the rows of `table` in the stack's database, made if missing with a column for each field; numbers stay numbers; replace empties the table first; returns {table, columns, rows})",
            true,
            import
        ),
        spec!(
            "data.source.set",
            "Set data source",
            "{name, url?, table?, path?, every?: seconds, method?: \"GET\"|\"POST\", headers?: [{name, value}], body?, signIn?: null|{kind: \"bearer\", token}|{kind: \"basic\", user, password}} (a web address whose CSV or JSON reply fills `table` afresh at each refresh: made when there is no source of that name - url needed, table defaulting to the name - else changed; path picks the rows inside a JSON reply, like data.items; every refreshes it that often while the stack is used, 0 only when Browse mode starts and when asked; the url must be http or https and, when the stack lists hosts, reach one of them; the stack then asks for network access when it opens. A key or password is never written here: write a name for it in double braces, like {{weather key}}, in signIn, a header's value, the body or the address after the server's name; only the person can give the secret itself, in File > Data sources, and it stays on their computer; returns {name})",
            true,
            source_set
        ),
        spec!("data.source.delete", "Delete data source", "{name} (its table stays as it is)", true, source_delete),
        spec!(
            "data.source.list",
            "List data sources",
            "{} (returns {sources: [{name, url, table, path, every, method, headers, body, signIn, needs: [{name, server, kept: whether this computer has that secret}], status?: {at: seconds since 1970, rows?, error?, failures: in a row, stopped: no longer fetched on its timer, sent?, reply?: {status, text}}}]})",
            false,
            source_list
        ),
        spec!(
            "data.refresh",
            "Refresh data",
            "{name?} (fetches the source now - every source without a name - waiting for the reply, and fills its table afresh; in Browse mode the card then gets dataChanged with the source's name; needs network access; returns {refreshed: [{name, rows}], failed: [{name, error}]}, or fails when the one named fails)",
            false,
            refresh_cmd
        ),
        spec!(
            "data.receive",
            "Receive data",
            "{name, text?, status?: HTTP status (default 200), error?} (a source's reply that a front end fetched in the background: fills its table as data.refresh does, or notes the error, telling the card `error` the first time in a row in Browse mode; returns {rows})",
            false,
            receive_cmd
        ),
    ]
}

/// What stands between the cells: a tab, a semicolon (Excel's CSV where a comma is in the numbers) or a comma, whichever is
/// in most of the first lines, outside quotes. A title above the table has none of them.
fn between(text: &str) -> char {
    const LINES: usize = 20;
    const MARKS: [char; 3] = ['\t', ';', ','];
    // In how many lines each is, and how often in all.
    let (mut lines, mut all) = ([0usize; 3], [0usize; 3]);
    let (mut here, mut read, mut quoted) = ([false; 3], 0, false);
    for c in text.trim_start_matches('\u{feff}').chars().chain(['\n']) {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '\n' => {
                (0..3).filter(|i| here[*i]).for_each(|i| lines[i] += 1);
                read += usize::from(here.contains(&true));
                here = [false; 3];
                if read == LINES {
                    break;
                }
            }
            c => {
                if let Some(i) = MARKS.iter().position(|m| *m == c) {
                    (here[i], all[i]) = (true, all[i] + 1);
                }
            }
        }
    }
    // As many lines with both: a tab nobody types in a text; else the one there is more of, and a semicolon when there
    // are as many, for `Tea;1,50` has its comma in the number.
    let best = (0..3).max_by_key(|i| (lines[*i], if *i == 0 { usize::MAX } else { all[*i] }, Reverse(*i)));
    best.filter(|i| lines[*i] > 0).map_or(',', |i| MARKS[i])
}

/// Rows of CSV (RFC 4180: quotes doubled inside quotes, line breaks inside quotes), or of the same with
/// tabs or semicolons between the cells. Empty lines are left out.
pub fn csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = csv_lines(text);
    rows.retain(|r| !(r.len() == 1 && r[0].is_empty()));
    rows
}

/// The same with the empty lines, so that a row's place is its place in the text.
pub fn csv_lines(text: &str) -> Vec<Vec<String>> {
    let between = between(text);
    let mut rows = Vec::new();
    let (mut row, mut field, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        any = true;
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            ('"', true) => quoted = false,
            ('"', false) if field.is_empty() => quoted = true,
            (c, false) if c == between => row.push(std::mem::take(&mut field)),
            ('\r', false) => {}
            ('\n', false) => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                any = false;
            }
            (c, _) => field.push(c),
        }
    }
    if any {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// A cell as a value: a number when it reads as one, else text.
fn cell(s: &str) -> Value {
    match s.trim().parse::<f64>() {
        Ok(n) if n.is_finite() && !s.trim().is_empty() => Value::Number(n),
        _ => Value::Text(s.to_string()),
    }
}

/// The part of a JSON document at `path`: keys and list positions with dots between.
fn at_path<'a>(doc: &'a Json, path: &str) -> std::result::Result<&'a Json, String> {
    let mut v = doc;
    for key in path.split('.').map(str::trim).filter(|k| !k.is_empty()) {
        let next = match v {
            Json::Object(o) => o.get(key),
            Json::Array(a) => key.parse::<usize>().ok().and_then(|i| a.get(i)),
            _ => None,
        };
        v = next.ok_or_else(|| format!("the reply has nothing at `{key}` (path `{path}`)"))?;
    }
    Ok(v)
}

/// The rows a JSON value holds: a list's items (an item that is not an object becomes
/// `{"value": item}`); an object's first list of objects, unless `exact` (a path led to it), else
/// the object itself as one row.
fn items(v: &Json, exact: bool) -> Vec<Json> {
    match v {
        Json::Array(a) => a.iter().map(|x| if x.is_object() { x.clone() } else { json!({ "value": x }) }).collect(),
        Json::Object(o) if !exact => match o.values().find_map(|x| x.as_array().filter(|a| a.iter().all(Json::is_object))) {
            Some(a) => a.clone(),
            None => vec![v.clone()],
        },
        Json::Object(_) => vec![v.clone()],
        Json::Null => Vec::new(),
        other => vec![json!({ "value": other })],
    }
}

/// Columns and rows from JSON objects: a column for each key, in the order they first appear.
fn objects(items: &[Json]) -> (Vec<String>, Vec<Vec<Value>>) {
    let mut columns: Vec<String> = Vec::new();
    for item in items {
        for k in item.as_object().map(|o| o.keys()).into_iter().flatten() {
            if !columns.contains(k) {
                columns.push(k.clone());
            }
        }
    }
    let rows = items
        .iter()
        .map(|item| {
            columns
                .iter()
                .map(|c| match &item[c.as_str()] {
                    Json::Null => Value::Null,
                    Json::Bool(b) => Value::Bool(*b),
                    Json::Number(n) => Value::Number(n.as_f64().unwrap_or(0.0)),
                    Json::String(s) => Value::Text(s.clone()),
                    other => Value::Text(other.to_string()),
                })
                .collect()
        })
        .collect();
    (columns, rows)
}

/// The columns and rows of a JSON text.
pub(crate) fn objects_in(text: &str) -> std::result::Result<(Vec<String>, Vec<Vec<Value>>), String> {
    table_at(text, "json", "")
}

/// The columns and rows of CSV or JSON text.
pub fn table(text: &str, format: &str) -> std::result::Result<(Vec<String>, Vec<Vec<Value>>), String> {
    table_at(text, format, "")
}

/// [`table`], the rows of a JSON reply taken from `path` (see [`DataSource::path`]).
pub fn table_at(text: &str, format: &str, path: &str) -> std::result::Result<(Vec<String>, Vec<Vec<Value>>), String> {
    let text = text.trim_start_matches('\u{feff}');
    if format == "json" {
        let doc: Json = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
        let at = at_path(&doc, path)?;
        return Ok(objects(&items(at, !path.trim().is_empty())));
    }
    let mut rows = csv(text).into_iter();
    let columns = rows.next().ok_or("no header row")?;
    let width = columns.len();
    let rows = rows.map(|r| (0..width).map(|i| r.get(i).map_or(Value::Null, |s| cell(s))).collect()).collect();
    Ok((columns, rows))
}

/// JSON when the text starts like it, else CSV.
pub(crate) fn guess(text: &str) -> &'static str {
    if text.trim_start_matches('\u{feff}').trim_start().starts_with(['[', '{']) { "json" } else { "csv" }
}

/// A name as an SQL identifier: in double quotes, any inside doubled.
pub(crate) fn ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// How rows go into a table.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fill {
    /// Added to what is there (the table made if missing).
    Append,
    /// What is there removed first.
    Replace,
    /// The table made afresh, so its columns follow the data (a data source's table).
    Rebuild,
}

/// Puts `rows` into the table `name`, all at once: if one fails, the table is as it was.
pub(crate) fn fill(s: &mut Session, name: &str, columns: &[String], rows: &[Vec<Value>], how: Fill) -> Result<()> {
    fill_as(s, name, columns, &[], rows, how)
}

/// What a column of money is called in the database, so that its two places are not forgotten: 48.5 is `48.50`.
pub(crate) const MONEY: &str = "DECIMAL(12,2)";

/// The same; `money` says which columns are, when the table is made.
pub(crate) fn fill_as(s: &mut Session, name: &str, columns: &[String], money: &[bool], rows: &[Vec<Value>], how: Fill) -> Result<()> {
    let err = |e: hs_runtime::HostError| EngineError::Refused(e.to_string());
    let t = ident(name);
    if columns.is_empty() {
        // An empty list gives no columns: the table, if there is one, empties.
        if how != Fill::Append {
            let _ = s.host.query(&format!("DELETE FROM {t}"), &[]);
            s.sync_database();
        }
        return Ok(());
    }
    let cols = columns.iter().map(|c| ident(c)).collect::<Vec<_>>().join(", ");
    let marks = vec!["?"; columns.len()].join(", ");
    let mut statements = Vec::new();
    if how == Fill::Rebuild {
        statements.push(format!("DROP TABLE IF EXISTS {t}"));
    }
    let made = |(i, c): (usize, &String)| if money.get(i) == Some(&true) { format!("{} {MONEY}", ident(c)) } else { ident(c) };
    let made = columns.iter().enumerate().map(made).collect::<Vec<_>>().join(", ");
    statements.push(format!("CREATE TABLE IF NOT EXISTS {t} ({made})"));
    if how == Fill::Replace {
        statements.push(format!("DELETE FROM {t}"));
    }
    s.host.query("BEGIN", &[]).map_err(err)?;
    let mut done = statements.iter().try_for_each(|sql| s.host.query(sql, &[]).map(|_| ()));
    let insert = format!("INSERT INTO {t} ({cols}) VALUES ({marks})");
    if done.is_ok() {
        done = rows.iter().try_for_each(|row| s.host.query(&insert, row).map(|_| ()));
    }
    match done {
        Ok(()) => {
            s.host.query("COMMIT", &[]).map_err(err)?;
            s.sync_database();
            Ok(())
        }
        Err(e) => {
            let _ = s.host.query("ROLLBACK", &[]);
            Err(err(e))
        }
    }
}

fn import(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "data.import";
    let text = req_str(ID, p, "text")?;
    let name = req_str(ID, p, "table")?.trim().to_string();
    if name.is_empty() {
        return Err(EngineError::BadParams { cmd: ID, msg: "give `table` a name".into() });
    }
    let format = match opt_str(ID, p, "format")? {
        Some(f @ ("csv" | "json")) => f,
        Some(other) => return Err(EngineError::BadParams { cmd: ID, msg: format!("`format` must be csv or json, not `{other}`") }),
        None => guess(text),
    };
    let (columns, rows) = table(text, format).map_err(|e| EngineError::BadParams { cmd: ID, msg: e })?;
    if columns.is_empty() {
        return Err(EngineError::BadParams { cmd: ID, msg: "no columns found".into() });
    }
    let how = if opt_bool(ID, p, "replace")?.unwrap_or(false) { Fill::Replace } else { Fill::Append };
    fill(s, &name, &columns, &rows, how)?;
    Ok(json!({"table": name, "columns": columns, "rows": rows.len()}))
}

/// After this many failures in a row a source is not fetched on its timer any more: the server is
/// down, or does not want to be asked. A person, rule or script can still ask.
pub const GIVE_UP: u32 = 5;

/// The most characters of a reply kept to show a person.
const REPLY_SHOWN: usize = 2000;

/// How a data source's last refresh went (kept by the session, not saved).
#[derive(Clone, Debug, PartialEq)]
pub struct SourceStatus {
    /// When, in seconds since 1970.
    pub at: f64,
    /// The rows it put in its table, or why it could not.
    pub outcome: std::result::Result<usize, String>,
    /// How many times in a row it has failed.
    pub failures: u32,
    /// When it failed: the request, with its secrets' names and not them.
    pub sent: Option<String>,
    /// When it failed though the server answered: the status and the start of the reply, any
    /// secret in it blotted out.
    pub reply: Option<(u16, String)>,
}

impl SourceStatus {
    /// It is not fetched on its timer any more.
    pub fn stopped(&self) -> bool {
        self.failures >= GIVE_UP
    }

    /// The server would not have the secrets it was sent.
    pub fn refused(&self) -> bool {
        matches!(self.reply, Some((401 | 403, _)))
    }
}

/// Notes that the source `name` failed, and why.
fn note_failure(s: &mut Session, src: &DataSource, why: &str, reply: Option<(u16, String)>) {
    let failures = s.sources.get(&src.name).map_or(0, |st| st.failures).saturating_add(1);
    let status = SourceStatus { at: now(), outcome: Err(why.to_string()), failures, sent: Some(sign_in::describe(src)), reply };
    s.sources.insert(src.name.clone(), status);
}

/// The start of a reply, as much as a person will read.
fn start_of(text: &str) -> String {
    let all = text.chars().count();
    if all <= REPLY_SHOWN {
        return text.to_string();
    }
    let start: String = text.chars().take(REPLY_SHOWN).collect();
    format!("{start}\n… ({all} characters in all)")
}

pub(crate) fn now() -> f64 {
    web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// The data source named `name` (case aside).
fn source(s: &Session, name: &str) -> Result<DataSource> {
    s.stack()
        .sources
        .iter()
        .find(|d| d.name.eq_ignore_ascii_case(name.trim()))
        .cloned()
        .ok_or_else(|| EngineError::NotFound(format!("data source \"{name}\"")))
}

/// Whether this stack may fetch `url`: http or https and, when the stack lists hosts, one of them.
fn reachable(stack: &Stack, url: &str) -> std::result::Result<(), String> {
    let lower = url.trim().to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) || url_host(url).is_none() {
        return Err(format!("`{url}` is not an http or https address"));
    }
    if !host_allowed(&stack.hosts, url) {
        let host = url_host(url).unwrap_or(url);
        return Err(format!("this stack may only reach {}, not {host}: add it to the stack's hosts first", stack.hosts.join(", ")));
    }
    Ok(())
}

/// A data source's request, ready to run on another thread (the editor and player fetch in the
/// background, so the app never waits on a server). The network permission and the stack's
/// hosts are checked now. Hand what it answers to [`receive`].
pub fn source_job(s: &mut Session, name: &str) -> Result<(String, HttpJob)> {
    let src = source(s, name)?;
    reachable(s.stack(), &src.url).map_err(EngineError::Refused)?;
    // The permission first: without it nobody should be asked for a key.
    s.host.permissions().check(Capability::Network).map_err(|e| EngineError::Refused(e.to_string()))?;
    let request = sign_in::request(s, &src)?;
    let job = s.host.http_job(request).map_err(|e| EngineError::Refused(e.to_string()))?;
    if src.method == hs_doc::source::Method::Post {
        s.reached("a web service");
    }
    Ok((src.name, job))
}

/// Puts a source's reply into its table, notes how it went, and in Browse mode sends the card
/// `dataChanged` with the source's name. Returns the rows it holds.
pub fn receive(s: &mut Session, name: &str, reply: std::result::Result<HttpResponse, String>, depth: usize) -> Result<usize> {
    let src = source(s, name)?;
    let signs_in = !src.secrets().is_empty();
    let parsed = match &reply {
        Ok(r) if (200..300).contains(&r.status) => table_at(&r.body, guess(&r.body), &src.path),
        Ok(HttpResponse { status: status @ (401 | 403), .. }) if signs_in => Err(format!("the server refused the sign-in ({status})")),
        Ok(r) => Err(format!("the server answered {}", r.status)),
        Err(e) => Err(e.clone()),
    };
    let filled = match parsed {
        Ok((columns, rows)) => fill(s, &src.table, &columns, &rows, Fill::Rebuild).map(|()| rows.len()).map_err(|e| e.to_string()),
        Err(e) => Err(e),
    };
    let rows = match filled {
        Ok(rows) => rows,
        Err(why) => {
            let why = sign_in::mask(s, &src, &why);
            // Blotted out before it is cut short, so no secret is left half shown at the end.
            let reply = reply.ok().map(|r| (r.status, start_of(&sign_in::mask(s, &src, &r.body))));
            note_failure(s, &src, &why, reply);
            return Err(EngineError::Refused(format!("data source \"{}\": {why}", src.name)));
        }
    };
    s.sources.insert(src.name.clone(), SourceStatus { at: now(), outcome: Ok(rows), failures: 0, sent: None, reply: None });
    s.reached("the database");
    if s.mode == Mode::Browse {
        super::failures::alone(s, Target::Card(s.current), "dataChanged", &[Value::Text(src.name)], depth + 1)?;
    }
    Ok(rows)
}

/// Fetches sources now and waits for them: `name`'s, or every one. Fails when the one named
/// fails; without a name, says which failed.
pub fn refresh(s: &mut Session, name: Option<&str>, depth: usize) -> Result<Json> {
    let names: Vec<String> = match name {
        Some(n) => vec![source(s, n)?.name],
        None => s.stack().sources.iter().map(|d| d.name.clone()).collect(),
    };
    let (mut refreshed, mut failed) = (Vec::new(), Vec::new());
    for n in names {
        let result = match source_job(s, &n) {
            Ok((_, job)) => receive(s, &n, job().map_err(|e| e.to_string()), depth),
            Err(e) => {
                let src = source(s, &n)?;
                let why = e.reason();
                note_failure(s, &src, &why, None);
                Err(EngineError::Refused(format!("data source \"{n}\": {why}")))
            }
        };
        match result {
            Ok(rows) => refreshed.push(json!({"name": n, "rows": rows})),
            Err(e) if name.is_some() => return Err(e),
            Err(e) => failed.push(json!({"name": n, "error": e.to_string()})),
        }
    }
    Ok(json!({"refreshed": refreshed, "failed": failed}))
}

fn source_set(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "data.source.set";
    let name = req_str(ID, p, "name")?.trim().to_string();
    if name.is_empty() {
        return Err(EngineError::BadParams { cmd: ID, msg: "give the source a `name`".into() });
    }
    let found = s.stack().sources.iter().position(|d| d.name.eq_ignore_ascii_case(&name));
    let mut src = match found.and_then(|i| s.stack().sources.get(i).cloned()) {
        Some(d) => d,
        None => {
            let url = opt_str(ID, p, "url")?.ok_or_else(|| EngineError::BadParams { cmd: ID, msg: "a new source needs a `url`".into() })?;
            DataSource { name: name.clone(), url: url.to_string(), table: name.clone(), ..DataSource::default() }
        }
    };
    if let Some(url) = opt_str(ID, p, "url")? {
        src.url = url.trim().to_string();
    }
    if let Some(table) = opt_str(ID, p, "table")? {
        src.table = table.trim().to_string();
    }
    if let Some(path) = opt_str(ID, p, "path")? {
        src.path = path.trim().to_string();
    }
    if let Some(every) = opt_u64(ID, p, "every")? {
        src.every = u32::try_from(every).unwrap_or(u32::MAX);
    }
    if src.table.is_empty() {
        return Err(EngineError::BadParams { cmd: ID, msg: "`table` cannot be empty".into() });
    }
    reachable(s.stack(), &src.url).map_err(EngineError::Refused)?;
    sign_in::set(&mut src, p)?;
    // Changed, it may work: it gets its tries back.
    if let Some(st) = s.sources.get_mut(&src.name) {
        st.failures = 0;
    }
    let st = s.stack_mut();
    // A source is a reason to ask for the network when the stack opens (a request, never a grant).
    if !st.requests.iter().any(|r| r == "network") {
        st.requests.push("network".into());
    }
    match found.and_then(|i| st.sources.get_mut(i)) {
        Some(slot) => *slot = src,
        None => st.sources.push(src),
    }
    Ok(json!({"name": name}))
}

fn source_delete(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "data.source.delete";
    let name = source(s, req_str(ID, p, "name")?)?.name;
    s.stack_mut().sources.retain(|d| d.name != name);
    s.sources.remove(&name);
    Ok(Json::Null)
}

fn source_list(s: &mut Session, _: &Json) -> Result<Json> {
    let sources = s.stack().sources.clone();
    let items: Vec<Json> = sources
        .iter()
        .map(|d| {
            let needs: Vec<Json> = sign_in::needs(s, d).into_iter().map(|n| json!({"name": n.name, "server": n.origin, "kept": n.kept})).collect();
            let mut v = json!({
                "name": d.name, "url": d.url, "table": d.table, "path": d.path, "every": d.every,
                "method": d.method, "headers": d.headers, "body": d.body, "signIn": d.sign_in, "needs": needs,
            });
            if let Some(st) = s.sources.get(&d.name) {
                v["status"] = match &st.outcome {
                    Ok(rows) => json!({"at": st.at, "rows": rows}),
                    Err(e) => json!({
                        "at": st.at, "error": e, "failures": st.failures, "stopped": st.stopped(), "sent": st.sent,
                        "reply": st.reply.as_ref().map(|(status, text)| json!({"status": status, "text": text})),
                    }),
                };
            }
            v
        })
        .collect();
    Ok(json!({"sources": items}))
}

fn refresh_cmd(s: &mut Session, p: &Json) -> Result<Json> {
    let name = opt_str("data.refresh", p, "name")?.map(str::to_string);
    refresh(s, name.as_deref(), 0)
}

fn receive_cmd(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "data.receive";
    let name = req_str(ID, p, "name")?.to_string();
    let reply = match (opt_str(ID, p, "error")?, opt_str(ID, p, "text")?) {
        (Some(e), _) => Err(e.to_string()),
        (None, Some(text)) => {
            let status = opt_u64(ID, p, "status")?.and_then(|n| u16::try_from(n).ok()).unwrap_or(200);
            Ok(HttpResponse { status, body: text.to_string() })
        }
        (None, None) => return Err(EngineError::BadParams { cmd: ID, msg: "give `text` (the reply) or `error`".into() }),
    };
    // Nobody asked for this one, so the card is told when it fails, as it is when it works.
    let rows = receive(s, &name, reply, 0).map_err(|e| {
        s.failures.begin();
        super::failures::of_a_source(s, &name, e)
    })?;
    Ok(json!({"rows": rows}))
}

#[cfg(test)]
mod tests {
    use hs_doc::Value;
    use serde_json::json;

    use super::{csv, table, table_at};
    use crate::Session;

    #[test]
    fn csv_reads_quotes_commas_and_line_breaks() {
        let rows = csv("name,note\r\n\"Smith, Ada\",\"said \"\"hi\"\"\"\nBo,\"two\nlines\"\n");
        assert_eq!(rows, vec![vec!["name", "note"], vec!["Smith, Ada", "said \"hi\""], vec!["Bo", "two\nlines"]]);
        assert_eq!(csv("a,b"), vec![vec!["a", "b"]]);
        // From a spreadsheet: tabs, or semicolons where the comma is in the numbers.
        assert_eq!(csv("item\tqty, all\nbolt\t1,5\n"), vec![vec!["item", "qty, all"], vec!["bolt", "1,5"]]);
        assert_eq!(csv("item;\"a;b\"\nbolt;1,5\n"), vec![vec!["item", "a;b"], vec!["bolt", "1,5"]]);
        assert!(csv("").is_empty());
        // A title above the table does not hide what stands between the cells.
        assert_eq!(csv("Guests, all of them\n\nName\tSeat\nAda\t1,5\n")[2], ["Ada", "1,5"]);
        assert_eq!(csv("Prices\nTea;1,50\nMilk;2,25\n")[1], ["Tea", "1,50"]);
    }

    #[test]
    fn csv_and_json_become_columns_and_typed_rows() {
        let (cols, rows) = table("item,qty\nbolt,12\nnut,\n", "csv").unwrap();
        assert_eq!(cols, vec!["item", "qty"]);
        assert_eq!(rows[0], vec![Value::from("bolt"), Value::Number(12.0)]);
        assert_eq!(rows[1][1], Value::from(""));
        let (cols, rows) = table(r#"{"results": [{"a": 1, "b": "x"}, {"a": 2, "c": true}]}"#, "json").unwrap();
        assert_eq!(cols, vec!["a", "b", "c"]);
        assert_eq!(rows[1], vec![Value::Number(2.0), Value::Null, Value::Bool(true)]);
        assert!(table("not json", "json").is_err());
    }

    #[test]
    fn a_path_picks_the_rows_out_of_a_reply() {
        let reply = r#"{"meta": {"n": 2}, "data": {"items": [{"t": 5}, {"t": 7}], "now": {"temp": 21.5, "wind": 3}}, "tags": ["a", "b"]}"#;
        let (cols, rows) = table_at(reply, "json", "data.items").unwrap();
        assert_eq!((cols, rows.len()), (vec!["t".to_string()], 2));
        // An object a path leads to is one row; a list of plain values is a column called value.
        let (cols, rows) = table_at(reply, "json", "data.now").unwrap();
        assert_eq!((cols, rows), (vec!["temp".to_string(), "wind".into()], vec![vec![Value::Number(21.5), Value::Number(3.0)]]));
        let (cols, rows) = table_at(reply, "json", "tags").unwrap();
        assert_eq!((cols, rows[1].clone()), (vec!["value".to_string()], vec![Value::from("b")]));
        assert_eq!(table_at(reply, "json", "data.items.1").unwrap().1, vec![vec![Value::Number(7.0)]]);
        assert!(table_at(reply, "json", "data.missing").unwrap_err().contains("missing"));
    }

    #[test]
    fn sources_are_made_checked_and_listed() {
        let mut s = Session::untitled();
        assert!(s.execute("data.source.set", &json!({"name": "Weather"})).is_err(), "a new source needs a url");
        assert!(s.execute("data.source.set", &json!({"name": "Weather", "url": "ftp://x"})).is_err());
        s.execute("data.source.set", &json!({"name": "Weather", "url": "https://api.example.com/now", "path": "data", "every": 60})).unwrap();
        assert_eq!(s.stack().sources[0].table, "Weather");
        assert!(s.stack().requests.contains(&"network".to_string()), "it asks for the network");
        s.execute("data.source.set", &json!({"name": "weather", "table": "now"})).unwrap();
        assert_eq!((s.stack().sources.len(), s.stack().sources[0].table.as_str()), (1, "now"), "same name, changed");
        // A stack that lists its hosts reaches only those.
        s.stack_mut().hosts = vec!["*.example.com".into()];
        assert!(s.execute("data.source.set", &json!({"name": "Other", "url": "https://other.org/x"})).is_err());
        // Without network access a refresh fails, and says so in the list.
        assert!(s.execute("data.refresh", &json!({"name": "Weather"})).is_err());
        let list = s.execute("data.source.list", &json!({})).unwrap();
        assert!(list["sources"][0]["status"]["error"].as_str().is_some_and(|e| e.contains("network")), "{list}");
        assert!(s.undo(), "the change of table");
        assert!(s.undo(), "the source");
        assert!(s.stack().sources.is_empty());
    }

    #[test]
    fn a_source_stops_after_five_failures_and_says_what_went_wrong() {
        let mut s = Session::untitled();
        let signed =
            json!({"name": "W", "url": "https://api.example.com/now?appid={{k}}", "every": 5, "signIn": {"kind": "bearer", "token": "{{k}}"}});
        s.execute("data.source.set", &signed).unwrap();
        s.keep_secret("https://api.example.com", "k", "s3cret+").unwrap();
        let status = |s: &mut Session| s.execute("data.source.list", &json!({})).unwrap()["sources"][0]["status"].clone();
        // The server repeats the key, as it is and as the address had it: no one gets to read it.
        let body = format!("no: s3cret+ and s3cret%2B{}", "x".repeat(3000));
        for n in 1..=5 {
            let err = s.execute("data.receive", &json!({"name": "W", "text": body, "status": 401})).unwrap_err().to_string();
            assert!(err.contains("refused the sign-in (401)"), "{err}");
            let st = status(&mut s);
            assert_eq!((st["failures"].as_u64(), st["stopped"].as_bool()), (Some(n), Some(n == 5)));
        }
        let st = status(&mut s);
        assert_eq!(st["sent"], "GET https://api.example.com/now?appid={{k}}\nAuthorization: Bearer {{k}}");
        let reply = st["reply"]["text"].as_str().unwrap();
        assert!(reply.starts_with("no: •••• and ••••xxx") && reply.ends_with("characters in all)"), "{reply}");
        assert!(reply.chars().count() < 2100);
        // A failed request may name its address, the key in it.
        let err = s.execute("data.receive", &json!({"name": "W", "error": "https://api.example.com/now?appid=s3cret%2B: timeout"})).unwrap_err();
        assert!(err.to_string().ends_with("appid=••••: timeout"), "{err}");
        assert!(status(&mut s)["reply"].is_null());
        // Changing it, or giving a key, gives it its tries back; and so does doing well.
        s.execute("data.source.set", &json!({"name": "W", "every": 9})).unwrap();
        assert_eq!(status(&mut s)["failures"], 0);
        s.execute("data.receive", &json!({"name": "W", "error": "no reply"})).unwrap_err();
        s.keep_secret("https://api.example.com", "k", "another").unwrap();
        assert_eq!(status(&mut s)["failures"], 0);
        let needs = s.execute("data.source.list", &json!({})).unwrap()["sources"][0]["needs"].clone();
        assert_eq!(needs, json!([{"name": "k", "server": "https://api.example.com", "kept": true}]));
        assert!(!format!("{:?}{}", s.sources, serde_json::to_string(s.stack()).unwrap()).contains("another"));
    }

    #[test]
    fn saving_takes_the_secrets_along_and_the_file_does_not_hold_them() {
        let dir = std::env::temp_dir().join(format!("hs-engine-secrets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Session::untitled();
        let set = json!({"name": "W", "url": "https://api.example.com/now", "signIn": {"kind": "bearer", "token": "{{k}}"}});
        s.execute("data.source.set", &set).unwrap();
        s.keep_secret("https://api.example.com", "k", "s3cret-of-mine").unwrap();
        let lacks = |s: &mut Session| crate::cmd::sign_in::missing(s, "W").len();
        for name in ["one.stack", "two.stack"] {
            let path = dir.join(name);
            s.execute("file.save", &json!({"path": path})).unwrap();
            assert_eq!(lacks(&mut s), 0, "{name}");
            let file = hs_format::load(&path).unwrap();
            assert!(!serde_json::to_string(&file.stack).unwrap().contains("s3cret-of-mine"));
        }
        // The first file still has its own, a file nobody gave one to has none, nor has a new stack.
        s.execute("file.open", &json!({"path": dir.join("one.stack")})).unwrap();
        assert_eq!(lacks(&mut s), 0);
        std::fs::copy(dir.join("one.stack"), dir.join("copy.stack")).unwrap();
        s.execute("file.open", &json!({"path": dir.join("copy.stack")})).unwrap();
        assert_eq!(lacks(&mut s), 1, "a copy asks again");
        s.replace_file(hs_format::StackFile::new(hs_doc::Stack::new("New")), None);
        s.execute("data.source.set", &set).unwrap();
        assert_eq!(lacks(&mut s), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
