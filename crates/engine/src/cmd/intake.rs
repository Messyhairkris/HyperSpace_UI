//! Taking a table in from a file: Excel, OpenDocument, PDF, CSV, TSV, JSON, or a text that was copied. It is looked at
//! first (`data.look`): which sheet, which row has the names, what each column is and which cells do not fit. Then it
//! is taken (`data.take`) into a table of the stack's database, with every choice made or left as it was found.
//!
//! Whatever it was, it ends as rows of text ([`Sheet`]), and what a column is, is found from those
//! ([`hs_runtime::table_shape`]). A person answers the same questions in File > Take in data.

use std::path::Path;

use hs_doc::Value;
use hs_runtime::table_shape::{Column, Kind, columns, date, day_first, number, shape, yes_no};
use serde_json::{Value as Json, json};

use super::CommandSpec;
use super::data::{Fill, csv_lines, fill_as, ident, objects_in};
use super::params::{opt_str, opt_u64};
use crate::{EngineError, Result, Session, spec};

/// A sheet's name and its rows.
pub type Sheet = (String, Vec<Vec<String>>);

/// Rows and cells an agent is shown.
const SHOWN: usize = 8;
const ODD: usize = 5;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "data.look",
            "Look at a file with data",
            "{path? or text?: what was copied, sheet?: name or number from 1, heading?: the row with the names, from 1, or 0 for none} (an Excel, OpenDocument, PDF, CSV, TSV or JSON file, looked at and not taken in; the tables of a PDF are found from where its letters and lines stand, so compare them with it: returns {sheets: [{name, rows, columns}], sheet, heading, columns: [{name, kind: \"words\"|\"whole\"|\"number\"|\"yesNo\"|\"date\"|\"empty\", filled, odd: [{row, says}] that do not fit}], rows: the first few, table: a name for it})",
            false,
            look_cmd
        ),
        spec!(
            "data.take",
            "Take data in",
            "{path? or text?, sheet?, heading?: as for data.look, table?: its name, how?: \"new\" (default; refused when there is one of that name)|\"add\" to the rows there|\"replace\" the table, columns?: [{column: name or number from 1, name?: another, kind?, leave?: true to leave it out}]} (into a table of the stack's own database; numbers become numbers, dates 2026-12-29, and a cell that does not fit its column stays as it is written; returns {table, columns, rows, odd: how many cells do not fit})",
            true,
            take_cmd
        ),
        spec!("data.tables", "List tables", "{} (the tables in the stack's database: returns {tables: [{name, columns, rows}]})", false, tables_cmd),
        spec!(
            "data.show",
            "Show a table on the card",
            "{table, as?: \"table\"|\"chart\", x?, y?, width?, height?} (an object on the card that shows its rows whenever the card opens; a chart takes the first column of words and up to four of numbers; returns {id})",
            true,
            show_cmd
        ),
    ]
}

/// The name a kind goes by in commands.
pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Empty => "empty",
        Kind::Whole => "whole",
        Kind::Number => "number",
        Kind::YesNo => "yesNo",
        Kind::Date => "date",
        Kind::Words => "words",
    }
}

const KINDS: [Kind; 6] = [Kind::Empty, Kind::Whole, Kind::Number, Kind::YesNo, Kind::Date, Kind::Words];

/// The text in `bytes`: UTF-8, UTF-16 with its mark, or else the Windows letters Excel writes a CSV in.
fn decoded(bytes: &[u8]) -> String {
    let wide = |from: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|b| from(*b)).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xFF, 0xFE, ..] => wide(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => wide(u16::from_be_bytes),
        _ => std::str::from_utf8(bytes).map_or_else(|_| bytes.iter().map(|b| windows(*b)).collect(), str::to_string),
    }
}

/// A letter of Windows-1252.
fn windows(b: u8) -> char {
    const HIGH: [u16; 32] = [
        0x20AC, 0x81, 0x201A, 0x192, 0x201E, 0x2026, 0x2020, 0x2021, 0x2C6, 0x2030, 0x160, 0x2039, 0x152, 0x8D, 0x17D, 0x8F, 0x90, 0x2018, 0x2019,
        0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x2DC, 0x2122, 0x161, 0x203A, 0x153, 0x9D, 0x17E, 0x178,
    ];
    match b {
        0x80..=0x9F => char::from_u32(u32::from(HIGH[usize::from(b - 0x80)])).unwrap_or('?'),
        _ => char::from(b),
    }
}

fn of_text(text: &str, name: &str) -> std::result::Result<Vec<Sheet>, String> {
    let text = text.trim_start_matches('\u{feff}');
    let rows = if text.trim_start().starts_with(['[', '{']) {
        let (columns, rows) = objects_in(text)?;
        let said = |v: &Value| match v {
            Value::Bool(b) => if *b { "yes" } else { "no" }.to_string(),
            v => v.as_text(),
        };
        std::iter::once(columns).chain(rows.iter().map(|r| r.iter().map(said).collect())).collect()
    } else {
        csv_lines(text)
    };
    let blank = rows.iter().flatten().all(|t: &String| t.trim().is_empty());
    if blank { Err("there is nothing in it".into()) } else { Ok(vec![(name.to_string(), rows)]) }
}

/// Whether these are the bytes of a PDF: some programs write a few others before its mark.
pub fn is_pdf(bytes: &[u8]) -> bool {
    bytes.get(..bytes.len().min(1024)).is_some_and(|b| b.windows(5).any(|w| w == b"%PDF-"))
}

/// The sheets of the file at `path`; a text file is one sheet, and each table of a PDF.
pub fn open(s: &Session, path: &Path) -> std::result::Result<Vec<Sheet>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let is_book = bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]);
    if is_book {
        let read = s.reader.ok_or("a spreadsheet cannot be read here: save it as CSV")?;
        return read(&bytes);
    }
    if is_pdf(&bytes) {
        let read = s.reader.ok_or("a PDF cannot be read here: copy the table out of it and paste it")?;
        return read(&bytes);
    }
    if bytes.iter().take(4000).any(|b| *b == 0) && !matches!(bytes.as_slice(), [0xFF, 0xFE, ..] | [0xFE, 0xFF, ..]) {
        return Err("this is no table: Excel, OpenDocument, PDF, CSV, TSV and JSON can be taken in".into());
    }
    of_text(&decoded(&bytes), &path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
}

/// The sheets in a text somebody copied, such as cells from a spreadsheet or a web page.
pub fn pasted(text: &str) -> std::result::Result<Vec<Sheet>, String> {
    of_text(text, "Pasted")
}

/// What was found in a sheet, and can be decided otherwise.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub sheet: usize,
    pub heading: Option<usize>,
    /// The first row of the data.
    pub first: usize,
    pub columns: Vec<Column>,
    /// Which of them are taken.
    pub taken: Vec<bool>,
    /// The name for the table.
    pub table: String,
}

/// A name for the table: the sheet's, or the file's when the sheet is only called `Sheet1`.
fn called(file: &str, sheet: &str, only: bool) -> String {
    let numbered = sheet.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ');
    let plain =
        sheet.is_empty() || (numbered.len() < sheet.len() && ["Sheet", "Tabelle", "Table", "Feuil", "Hoja", "Foglio", "Blad"].contains(&numbered));
    // Tables of a PDF are called by the page they are on.
    let paged = ["Page ", "Pages ", "All its text"].iter().any(|p| sheet.starts_with(p));
    let name = if (plain || only || paged) && !file.is_empty() { file } else { sheet };
    let tidy: String = name.chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { ' ' }).collect();
    let tidy = tidy.split_whitespace().collect::<Vec<_>>().join(" ");
    if tidy.is_empty() { "Data".into() } else { tidy }
}

/// What is in `sheet`. `heading`: decided by the person, else looked for. `file` is what the file is called.
pub fn found(sheets: &[Sheet], sheet: usize, heading: Option<Option<usize>>, file: &str) -> Option<Plan> {
    let (name, rows) = sheets.get(sheet)?;
    let (heading, first, columns) = match heading {
        None => {
            let s = shape(rows);
            (s.heading, s.first, s.columns)
        }
        Some(heading) => {
            let first = heading.map_or(0, |h| h + 1);
            (heading, first, columns(rows, heading, first))
        }
    };
    let taken = columns.iter().map(|c| c.kind != Kind::Empty || heading.is_some_and(|h| rows[h].iter().any(|t| t.trim() == c.name))).collect();
    Some(Plan { sheet, heading, first, columns, taken, table: called(file, name, sheets.len() == 1) })
}

/// The cells of a column as what it is. A cell that does not fit stays as it is written.
fn as_kind(cells: &[&str], kind: Kind) -> Vec<Value> {
    let words = |t: &str| if t.trim().is_empty() { Value::Null } else { Value::from(t.trim()) };
    match kind {
        Kind::Whole | Kind::Number => {
            let comma = with_comma(cells);
            let read = |t: &&str| {
                let plain = match comma {
                    Some(true) => t.replace('.', "").replace(',', "."),
                    Some(false) => t.replace(',', ""),
                    None => (*t).to_string(),
                };
                number(&plain).map_or_else(|| words(t), Value::Number)
            };
            cells.iter().map(read).collect()
        }
        Kind::Date => {
            let first = day_first(cells);
            let read = |t: &&str| {
                let time = t.trim().split_once([' ', 'T']).map(|(_, time)| time.trim()).filter(|t| !t.is_empty());
                let time = time.map(|t| format!(" {t}")).unwrap_or_default();
                date(t, first).map_or_else(|| words(t), |(y, m, d)| Value::Text(format!("{y:04}-{m:02}-{d:02}{time}")))
            };
            cells.iter().map(read).collect()
        }
        Kind::YesNo => cells.iter().map(|t| yes_no(t).map_or_else(|| words(t), |yes| Value::from(if yes { "yes" } else { "no" }))).collect(),
        Kind::Words | Kind::Empty => cells.iter().map(|t| words(t)).collect(),
    }
}

/// Whether a comma begins the fraction in this column: found from the numbers that say so, for `1.234` could be both.
fn with_comma(cells: &[&str]) -> Option<bool> {
    let tells = |t: &&str| {
        let (comma, dot) = (t.rfind(','), t.rfind('.'));
        let after = |at: usize| t[at + 1..].chars().take_while(char::is_ascii_digit).count();
        match (comma, dot) {
            (Some(c), Some(d)) => Some(c > d),
            (Some(c), None) if t.matches(',').count() == 1 && after(c) != 3 => Some(true),
            (None, Some(d)) if t.matches('.').count() == 1 && after(d) != 3 => Some(false),
            (None, Some(_)) if t.matches('.').count() > 1 => Some(true),
            (Some(_), None) if t.matches(',').count() > 1 => Some(false),
            _ => None,
        }
    };
    cells.iter().find_map(tells)
}

/// The names and rows that go into the table, and how many cells do not fit.
fn converted(rows: &[Vec<String>], plan: &Plan) -> (Vec<String>, Vec<Vec<Value>>, usize) {
    let taken: Vec<(usize, &Column)> = plan.columns.iter().enumerate().filter(|(i, _)| plan.taken.get(*i).copied().unwrap_or(true)).collect();
    // A row with nothing in it is no row of the table.
    let body: Vec<&Vec<String>> = rows.iter().skip(plan.first).filter(|r| r.iter().any(|t| !t.trim().is_empty())).collect();
    let mut odd = 0;
    let by_column: Vec<Vec<Value>> = taken
        .iter()
        .map(|(i, c)| {
            let cells: Vec<&str> = body.iter().map(|r| r.get(*i).map_or("", String::as_str)).collect();
            let values = as_kind(&cells, c.kind);
            odd += match c.kind {
                Kind::Whole | Kind::Number => values.iter().filter(|v| matches!(v, Value::Text(_))).count(),
                Kind::Date => cells.iter().filter(|t| !t.trim().is_empty() && date(t, true).is_none()).count(),
                Kind::YesNo => cells.iter().filter(|t| !t.trim().is_empty() && yes_no(t).is_none()).count(),
                Kind::Words | Kind::Empty => 0,
            };
            values
        })
        .collect();
    let turned = (0..body.len()).map(|r| by_column.iter().map(|c| c[r].clone()).collect()).collect();
    (taken.iter().map(|(_, c)| c.name.clone()).collect(), turned, odd)
}

/// Which of the columns that are taken are money: written with two places behind the point wherever there are any.
fn money(rows: &[Vec<String>], plan: &Plan) -> Vec<bool> {
    let places = |t: &str| {
        let t = t.trim();
        let after = t.rfind(['.', ',']).map_or(0, |at| t[at + 1..].chars().take_while(char::is_ascii_digit).count());
        // `1,250` is no fraction.
        if after == 3 { 0 } else { after }
    };
    let is = |(i, c): (usize, &Column)| {
        let cells = rows.iter().skip(plan.first).filter_map(|r| r.get(i)).filter(|t| number(t).is_some());
        c.kind == Kind::Number && cells.map(|t| places(t)).max() == Some(2)
    };
    plan.columns.iter().enumerate().filter(|(i, _)| plan.taken.get(*i).copied().unwrap_or(true)).map(is).collect()
}

/// A table in the stack's database: its name, its columns, and how many rows it has.
pub type Kept = (String, Vec<String>, u64);

/// The tables in the stack's database, with their columns and how many rows they have.
pub fn tables(s: &mut Session) -> std::result::Result<Vec<Kept>, String> {
    let why = |e: hs_runtime::HostError| e.to_string();
    let names = s
        .host
        .query("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name COLLATE NOCASE", &[])
        .map_err(why)?;
    let mut out = Vec::new();
    for name in names.rows.iter().filter_map(|r| r.first()).map(Value::as_text) {
        let t = ident(&name);
        let columns = s.host.query(&format!("PRAGMA table_info({t})"), &[]).map_err(why)?;
        let count = s.host.query(&format!("SELECT count(*) FROM {t}"), &[]).map_err(why)?;
        let rows = count.rows.first().and_then(|r| r.first()).and_then(Value::as_number).unwrap_or(0.0);
        out.push((name, columns.rows.iter().filter_map(|r| r.get(1)).map(Value::as_text).collect(), rows as u64));
    }
    Ok(out)
}

/// How a table is taken in beside what is there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum How {
    #[default]
    New,
    Add,
    Replace,
}

fn take(s: &mut Session, rows: &[Vec<String>], plan: &Plan, how: How) -> Result<Json> {
    let refused = |why: String| EngineError::Refused(why);
    let name = plan.table.trim().to_string();
    if name.is_empty() {
        return Err(refused("the table needs a name".into()));
    }
    let (columns, values, odd) = converted(rows, plan);
    let money = money(rows, plan);
    if columns.is_empty() {
        return Err(refused("no column is taken".into()));
    }
    let there = tables(s).map_err(refused)?.into_iter().find(|t| t.0.eq_ignore_ascii_case(&name));
    match (&there, how) {
        (Some(t), How::New) => {
            return Err(refused(format!(
                "there is a table \"{}\" already, with {} rows: add to it, replace it, or give this one another name",
                t.0, t.2
            )));
        }
        (Some(t), How::Add) => {
            for c in columns.iter().filter(|c| !t.1.iter().any(|old| old.eq_ignore_ascii_case(c))) {
                s.host.query(&format!("ALTER TABLE {} ADD COLUMN {}", ident(&t.0), ident(c)), &[]).map_err(|e| refused(e.to_string()))?;
            }
        }
        _ => {}
    }
    let name = there.map_or(name, |t| t.0);
    fill_as(s, &name, &columns, &money, &values, if how == How::Replace { Fill::Rebuild } else { Fill::Append })?;
    s.reached("the database");
    Ok(json!({"table": name, "columns": columns, "rows": values.len(), "odd": odd}))
}

/// The sheets a command is about, and what the file is called.
fn given(cmd: &'static str, s: &Session, p: &Json) -> Result<(Vec<Sheet>, String)> {
    let bad = |msg: String| EngineError::BadParams { cmd, msg };
    match (opt_str(cmd, p, "path")?, opt_str(cmd, p, "text")?) {
        (Some(path), None) => {
            let file = Path::new(path).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            Ok((open(s, Path::new(path)).map_err(EngineError::Refused)?, file))
        }
        (None, Some(text)) => Ok((pasted(text).map_err(bad)?, String::new())),
        _ => Err(bad("give a `path` or a `text`".into())),
    }
}

/// Which of `names` is meant by a name or a number from 1.
fn which(cmd: &'static str, v: &Json, names: &[&str]) -> Result<usize> {
    let at = match v {
        Json::Number(n) => n.as_u64().and_then(|n| usize::try_from(n).ok()?.checked_sub(1)).filter(|i| *i < names.len()),
        Json::String(t) => names.iter().position(|n| n.trim().eq_ignore_ascii_case(t.trim())),
        _ => None,
    };
    at.ok_or_else(|| EngineError::BadParams { cmd, msg: format!("there is no {v}: there are {}", names.join(", ")) })
}

fn planned(cmd: &'static str, sheets: &[Sheet], file: &str, p: &Json) -> Result<Plan> {
    let names: Vec<&str> = sheets.iter().map(|s| s.0.as_str()).collect();
    let sheet = if p["sheet"].is_null() { sheets.iter().position(|s| !s.1.is_empty()).unwrap_or(0) } else { which(cmd, &p["sheet"], &names)? };
    let heading = match opt_u64(cmd, p, "heading")? {
        None => None,
        Some(0) => Some(None),
        Some(n) => {
            let row = usize::try_from(n - 1).unwrap_or(usize::MAX);
            if row >= sheets[sheet].1.len() {
                return Err(EngineError::BadParams { cmd, msg: format!("`heading`: the sheet has {} rows", sheets[sheet].1.len()) });
            }
            Some(Some(row))
        }
    };
    found(sheets, sheet, heading, file).ok_or_else(|| EngineError::Refused("there is no sheet in it".into()))
}

fn look_cmd(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "data.look";
    let (sheets, file) = given(ID, s, p)?;
    let plan = planned(ID, &sheets, &file, p)?;
    let rows = &sheets[plan.sheet].1;
    let wide = |rows: &[Vec<String>]| rows.iter().map(Vec::len).max().unwrap_or(0);
    let column = |(i, c): (usize, &Column)| {
        let odd: Vec<Json> = c.odd.iter().take(ODD).map(|r| json!({"row": r + 1, "says": rows[*r].get(i)})).collect();
        json!({"name": c.name, "kind": kind_name(c.kind), "filled": c.filled, "odd": odd})
    };
    Ok(json!({
        "sheets": sheets.iter().map(|(name, rows)| json!({"name": name, "rows": rows.len(), "columns": wide(rows)})).collect::<Vec<_>>(),
        "sheet": sheets[plan.sheet].0,
        "heading": plan.heading.map(|h| h + 1),
        "columns": plan.columns.iter().enumerate().map(column).collect::<Vec<_>>(),
        "rows": rows.iter().skip(plan.first).take(SHOWN).collect::<Vec<_>>(),
        "table": plan.table,
    }))
}

fn take_cmd(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "data.take";
    let bad = |msg: String| EngineError::BadParams { cmd: ID, msg };
    let (sheets, file) = given(ID, s, p)?;
    let mut plan = planned(ID, &sheets, &file, p)?;
    let before = plan.columns.clone();
    let names: Vec<&str> = before.iter().map(|c| c.name.as_str()).collect();
    for c in p["columns"].as_array().into_iter().flatten() {
        let i = which(ID, &c["column"], &names)?;
        if let Some(name) = c["name"].as_str().map(str::trim).filter(|n| !n.is_empty()) {
            plan.columns[i].name = name.to_string();
        }
        if let Some(kind) = c["kind"].as_str() {
            plan.columns[i].kind = KINDS
                .into_iter()
                .find(|k| kind_name(*k).eq_ignore_ascii_case(kind))
                .ok_or_else(|| bad(format!("`kind` is words, whole, number, yesNo or date, not {kind}")))?;
        }
        plan.taken[i] = c["leave"] != true;
    }
    let taken: Vec<String> = plan.columns.iter().zip(&plan.taken).filter(|(_, t)| **t).map(|(c, _)| c.name.to_lowercase()).collect();
    if let Some(twice) = taken.iter().enumerate().find(|(i, n)| taken[..*i].contains(n)) {
        return Err(bad(format!("two columns are called {}", twice.1)));
    }
    if let Some(name) = opt_str(ID, p, "table")? {
        plan.table = name.to_string();
    }
    let how = match opt_str(ID, p, "how")? {
        None | Some("new") => How::New,
        Some("add") => How::Add,
        Some("replace") => How::Replace,
        Some(other) => return Err(bad(format!("`how` is new, add or replace, not {other}"))),
    };
    take(s, &sheets[plan.sheet].1, &plan, how)
}

fn tables_cmd(s: &mut Session, _: &Json) -> Result<Json> {
    let all = tables(s).map_err(EngineError::Refused)?;
    Ok(json!({"tables": all.into_iter().map(|(name, columns, rows)| json!({"name": name, "columns": columns, "rows": rows})).collect::<Vec<_>>()}))
}

/// The query for a chart of the table `name`: what its rows are called, and the columns that are numbers.
fn charted(s: &mut Session, name: &str, columns: &[String]) -> Result<String> {
    let some = s.host.query(&format!("SELECT * FROM {} LIMIT 200", ident(name)), &[]).map_err(|e| EngineError::Refused(e.to_string()))?;
    let is_number = |c: usize| {
        let mut cells = some.rows.iter().filter_map(|r| r.get(c)).filter(|v| !v.as_text().is_empty()).peekable();
        cells.peek().is_some() && cells.all(|v| matches!(v, Value::Number(_)))
    };
    let numbers: Vec<usize> = (0..columns.len()).filter(|c| is_number(*c)).collect();
    let label = (0..columns.len()).find(|c| !numbers.contains(c)).unwrap_or(0);
    let shown: Vec<String> = numbers.iter().filter(|c| **c != label).take(4).map(|c| ident(&columns[*c])).collect();
    if shown.is_empty() {
        return Err(EngineError::Refused(format!("the table \"{name}\" has no column of numbers to make a chart of")));
    }
    Ok(format!("SELECT {}, {} FROM {}", ident(&columns[label]), shown.join(", "), ident(name)))
}

fn show_cmd(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "data.show";
    let table = super::params::req_str(ID, p, "table")?.trim().to_string();
    let there = tables(s).map_err(EngineError::Refused)?.into_iter().find(|t| t.0.eq_ignore_ascii_case(&table));
    let (name, columns, _) = there.ok_or_else(|| EngineError::NotFound(format!("a table called {table}")))?;
    let size = s.stack().card_size;
    let or = |key: &str, usual: f64| p[key].as_f64().unwrap_or(usual);
    let (x, y) = (or("x", 40.0), or("y", 40.0));
    let width = or("width", (columns.len() as f64 * 130.0).min(size.width - x - 20.0).max(160.0));
    let height = or("height", (size.height - y - 20.0).clamp(80.0, 320.0));
    let add = |s: &mut Session, id: &'static str, p: Json| match super::find_command(id) {
        Some(c) => (c.run)(s, &p),
        None => Err(EngineError::NotFound(id.into())),
    };
    let chart = opt_str(ID, p, "as")? == Some("chart");
    let query = if chart { charted(s, &name, &columns)? } else { format!("SELECT * FROM {}", ident(&name)) };
    let kind = if chart { "chart" } else { "table" };
    let made = add(s, "widget.add", json!({"kind": kind, "name": name, "x": x, "y": y, "width": width, "height": height}))?;
    let action = json!({"do": "runQuery", "sql": query, "into": {"object": "me"}});
    add(
        s,
        "logic.set",
        json!({"target": made["id"], "rules": [{"event": "openCard", "english": format!("When the card opens, show {name}"), "actions": [action]}]}),
    )?;
    // Seen at once, and not only when somebody uses the card.
    let rows = s.host.query(&query, &[]).map_err(|e| EngineError::Refused(e.to_string()))?;
    let id = hs_doc::WidgetId(made["id"].as_u64().unwrap_or_default());
    super::browse::set_property(s, id, "columns", Value::List(rows.columns.into_iter().map(Value::Text).collect()))?;
    super::browse::set_property(s, id, "rows", Value::List(rows.rows.into_iter().take(200).map(Value::List).collect()))?;
    Ok(json!({"id": made["id"]}))
}

#[cfg(test)]
mod tests {
    use hs_runtime::table_shape::Kind;
    use serde_json::{Value, json};

    use super::{as_kind, called, decoded};
    use crate::Session;

    const GUESTS: &str =
        "Guests of the summer party;;;\n;;;\nName;Born;Paid;Costs\nAda;10.12.1815;yes;1.234,50\nBo;03.04.1990;no;12,5\nCy;soon;yes;7\n;;;\n";

    fn run(s: &mut Session, cmd: &str, p: Value) -> Value {
        s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd}: {e}"))
    }

    #[test]
    fn a_text_is_looked_at_before_it_is_taken() {
        let mut s = Session::untitled();
        let r = run(&mut s, "data.look", json!({"text": GUESTS}));
        assert_eq!((&r["heading"], &r["table"], r["rows"].as_array().unwrap().len()), (&json!(3), &json!("Pasted"), 4));
        let kinds: Vec<&str> = r["columns"].as_array().unwrap().iter().map(|c| c["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["words", "words", "yesNo", "number"], "a column with one word among three dates is words");
        // Another row has the names, or none.
        let r = run(&mut s, "data.look", json!({"text": GUESTS, "heading": 0}));
        assert_eq!((&r["heading"], &r["columns"][0]["name"]), (&Value::Null, &json!("Column 1")));
        assert!(s.execute("data.look", &json!({"text": GUESTS, "heading": 99})).unwrap_err().to_string().contains("7 rows"));
        // An empty line counts, so a row's number is the one it has in the file.
        let r = run(&mut s, "data.look", json!({"text": "Guests\n\nName\tSeat\nAda\t1\n\nBo\t2\n"}));
        assert_eq!((&r["heading"], &r["sheets"][0]["rows"]), (&json!(3), &json!(6)));
        assert!(s.execute("data.look", &json!({})).unwrap_err().to_string().contains("`path` or a `text`"));
        assert!(s.execute("data.look", &json!({"text": "  \n"})).is_err());
    }

    #[test]
    fn money_keeps_its_two_places() {
        let sheets = super::pasted("What;Costs;Weight;Pieces\nTea;48,50;2,5;1,250\nCake;7;1;3\n").unwrap();
        let mut plan = super::found(&sheets, 0, None, "").unwrap();
        assert_eq!(super::money(&sheets[0].1, &plan), [false, true, false, false]);
        plan.taken[0] = false;
        assert_eq!(super::money(&sheets[0].1, &plan), [true, false, false], "by the columns that are taken");
    }

    #[test]
    fn numbers_and_dates_are_read_a_column_at_a_time() {
        let said = |cells: &[&str], kind| as_kind(cells, kind).iter().map(hs_doc::Value::as_text).collect::<Vec<_>>();
        assert_eq!(said(&["1.234", "7,5", ""], Kind::Number), ["1234", "7.5", ""]);
        assert_eq!(said(&["1.234", "7.5"], Kind::Number), ["1.234", "7.5"]);
        assert_eq!(said(&["1,234", "$5.50", "(3)"], Kind::Number), ["1234", "5.5", "-3"]);
        assert_eq!(
            said(&["28/12/2026", "03/04/2026", "2026-01-05 13:30", "soon"], Kind::Date),
            ["2026-12-28", "2026-04-03", "2026-01-05 13:30", "soon"]
        );
        assert_eq!(said(&["12/28/2026", "03/04/2026"], Kind::Date), ["2026-12-28", "2026-03-04"]);
        assert_eq!(said(&["Y", "false", "perhaps"], Kind::YesNo), ["yes", "no", "perhaps"]);
    }

    #[test]
    fn a_table_has_a_name_and_a_text_its_letters() {
        assert_eq!(called("Guest list 2026.v2", "Sheet1", false), "Guest list 2026 v2");
        assert_eq!((called("Party", "Guests", false), called("Party", "Guests", true)), ("Guests".into(), "Party".into()));
        assert_eq!(called("", "--", true), "Data");
        assert_eq!(decoded(b"Caf\xE9 \x80 5"), "Caf\u{e9} \u{20ac} 5");
        assert_eq!(decoded("Caf\u{e9}".as_bytes()), "Caf\u{e9}");
        assert_eq!(decoded(&[0xFF, 0xFE, 0x41, 0, 0xE9, 0]), "A\u{e9}");
    }

    #[test]
    fn files_that_are_no_tables_say_so() {
        let mut s = Session::untitled();
        let dir = std::env::temp_dir().join(format!("hyperspace-intake-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, bytes, says) in [
            ("a.pdf", b"%PDF-1.7".as_slice(), "PDF"),
            ("b.exe", b"MZ\0\0".as_slice(), "no table"),
            ("c.xlsx", b"PK\x03\x04".as_slice(), "save it as CSV"),
        ] {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            let why = s.execute("data.look", &json!({"path": path})).unwrap_err().to_string();
            assert!(why.contains(says), "{name}: {why}");
        }
        std::fs::write(dir.join("Guest list.json"), "[{\"name\": \"Ada\", \"paid\": true}]").unwrap();
        let r = run(&mut s, "data.look", json!({"path": dir.join("Guest list.json")}));
        assert_eq!((&r["table"], &r["rows"], &r["columns"][1]["kind"]), (&json!("Guest list"), &json!([["Ada", "yes"]]), &json!("yesNo")));
        let _ = std::fs::remove_dir_all(dir);
    }
}
