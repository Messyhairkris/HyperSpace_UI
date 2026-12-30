//! One card for each row of a table, as mail merge in a word processor: a card is the pattern, places such as
//! `{{First name}}` in its words are filled from the row ([`hs_runtime::merge`]), and out come cards, pictures, or
//! the pages of a PDF. A person does it in File > One for each row.
//!
//! Pictures and pages are drawn from a copy of the stack; only new cards change it.

use std::path::{Path, PathBuf};

use hs_doc::{CardId, Stack, Value, Widget};
use hs_format::StackFile;
use hs_runtime::merge::{fill, places, same_name};
use serde_json::{Value as Json, json};

use super::CommandSpec;
use super::data::{MONEY, ident};
use super::params::{opt_bool, opt_str, req_str};
use crate::{EngineError, Result, Session, Show, spec};

/// The most rows that become cards of the stack, and pictures or pages.
const CARDS: usize = 300;
const PAGES: usize = 2000;
/// The longer side of a picture and of a page, in pixels.
const ACROSS: f64 = 1600.0;
const PAGE: f64 = 2400.0;

/// The props of an object that hold words, or the name of a picture.
const WORDS: [&str; 3] = ["text", "label", "media"];

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "rows.look",
            "See what a row would fill",
            "{card?: id or name (default the one shown), table?} (a card whose words have places like {{First name}} or {{Title|friend}} is a pattern: returns {card, places: [{name, column: the table's that fills it, or null}], rows, first: the names of the first few it would make}; the table is the one that fills most places when none is given)",
            false,
            look_cmd
        ),
        spec!(
            "rows.make",
            "One for each row",
            "{card?, table?, as: \"cards\"|\"pictures\"|\"pdf\", path?: the folder for pictures, or the PDF file, name?: what each is called, with places, replace?: bool} (a copy of the card for each row of the table, its places filled: as new cards after it, as PNG files, or as the pages of one PDF, in the size of the card; a line whose places are all empty is left out; returns {made, missing: places no column fills})",
            true,
            make_cmd
        ),
    ]
}

/// A table as words: its columns and its rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub name: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// The rows of the table `name`, as they would be printed.
pub fn table(s: &mut Session, name: &str) -> std::result::Result<Table, String> {
    let r = s.host.query(&format!("SELECT * FROM {} LIMIT {}", ident(name), PAGES + 1), &[]).map_err(|e| e.to_string())?;
    let known = s.host.query(&format!("PRAGMA table_info({})", ident(name)), &[]).map_err(|e| e.to_string())?;
    let known: Vec<bool> = known.rows.iter().map(|c| c.get(2).is_some_and(|kind| kind.as_text() == MONEY)).collect();
    Ok(Table { name: name.to_string(), rows: printed(&r.rows, &known), columns: r.columns })
}

/// The cells as words. Money (`known`, or found from its cells) has two places everywhere: `48.50` beside `9.99`, where
/// `48.5` is what is kept.
fn printed(rows: &[Vec<Value>], known: &[bool]) -> Vec<Vec<String>> {
    let plain = |n: f64| Value::Number((n * 1e9).round() / 1e9).as_text();
    let places = |v: &Value| match v {
        Value::Number(n) => plain(*n).split_once('.').map_or(0, |(_, after)| after.len()),
        _ => 0,
    };
    let is_money = |(c, known): (usize, &bool)| *known || rows.iter().filter_map(|r| r.get(c)).map(places).max() == Some(2);
    let money: Vec<bool> = known.iter().enumerate().map(is_money).collect();
    let said = |(c, v): (usize, &Value)| match v {
        Value::Number(n) if money.get(c) == Some(&true) => format!("{n:.2}"),
        Value::Number(n) => plain(*n),
        v => v.as_text(),
    };
    rows.iter().map(|r| r.iter().enumerate().map(said).collect()).collect()
}

fn each_words(widgets: &[Widget], f: &mut impl FnMut(&str)) {
    for w in widgets {
        w.walk(&mut |w| {
            for text in WORDS.iter().filter_map(|p| w.props.get(*p)).map(Value::as_text).filter(|t| t.contains("{{")) {
                f(&text);
            }
        });
    }
}

/// The places on `card`, in the order they are met.
pub fn places_on(stack: &Stack, card: CardId) -> Vec<String> {
    let mut texts = Vec::new();
    if let Some(c) = stack.card(card) {
        each_words(&c.widgets, &mut |t| texts.push(t.to_string()));
    }
    places(&texts.iter().map(String::as_str).collect::<Vec<_>>())
}

/// Fills the places on `card` from row `at`.
pub fn fill_card(stack: &mut Stack, card: CardId, table: &Table, at: usize) {
    let Some(row) = table.rows.get(at) else { return };
    let columns: Vec<&str> = table.columns.iter().map(String::as_str).collect();
    let row: Vec<&str> = row.iter().map(String::as_str).collect();
    let Some(c) = stack.card_mut(card) else { return };
    for w in &mut c.widgets {
        w.walk_mut(&mut |w| {
            for prop in WORDS {
                let Some(text) = w.props.get(prop).map(Value::as_text).filter(|t| t.contains("{{")) else { continue };
                w.props.insert(prop.into(), Value::Text(fill(&text, &columns, &row).text));
            }
        });
    }
}

/// The table that fills most of `places`, and how many it fills.
pub fn best(tables: &[(String, Vec<String>, u64)], places: &[String]) -> Option<String> {
    let fills = |t: &(String, Vec<String>, u64)| places.iter().filter(|p| t.1.iter().any(|c| same_name(c, p))).count();
    let best = tables.iter().max_by_key(|t| fills(t))?;
    (fills(best) > 0 || tables.len() == 1).then(|| best.0.clone())
}

/// What each one is called: by the pattern `name`, else by the first place that is filled, else by its number.
pub fn names(table: &Table, places: &[String], name: Option<&str>) -> Vec<String> {
    let columns: Vec<&str> = table.columns.iter().map(String::as_str).collect();
    let first = places.iter().find(|p| table.columns.iter().any(|c| same_name(c, p))).or(table.columns.first());
    let usual = first.map(|p| format!("{{{{{p}}}}}")).unwrap_or_default();
    let pattern = name.map(str::trim).filter(|n| !n.is_empty()).unwrap_or(&usual);
    let mut out: Vec<String> = Vec::new();
    for (i, row) in table.rows.iter().enumerate() {
        let row: Vec<&str> = row.iter().map(String::as_str).collect();
        let said = fill(pattern, &columns, &row).text.split_whitespace().collect::<Vec<_>>().join(" ");
        let base = if said.is_empty() { format!("Row {}", i + 1) } else { said.chars().take(60).collect() };
        let taken = |n: &str, out: &[String]| out.iter().any(|o| o.eq_ignore_ascii_case(n));
        let mut one = base.clone();
        let mut n = 2;
        while taken(&one, &out) {
            one = format!("{base} {n}");
            n += 1;
        }
        out.push(one);
    }
    out
}

/// The card, its places and the table a command is about.
fn given(cmd: &'static str, s: &mut Session, p: &Json) -> Result<(CardId, Vec<String>, Table)> {
    let refused = EngineError::Refused;
    let card = match &p["card"] {
        Json::Null => s.current,
        Json::Number(n) => {
            n.as_u64().map(CardId).filter(|c| s.stack().card(*c).is_some()).ok_or_else(|| EngineError::NotFound(format!("card {n}")))?
        }
        v => {
            let name = v.as_str().unwrap_or_default().trim().to_string();
            let found = s.stack().cards.iter().find(|c| c.name.eq_ignore_ascii_case(&name)).map(|c| c.id);
            found.ok_or_else(|| EngineError::NotFound(format!("a card called {name}")))?
        }
    };
    let places = places_on(s.stack(), card);
    if places.is_empty() {
        return Err(refused("the card has no places to fill: write one into its words, such as {{Name}}".into()));
    }
    let tables = super::intake::tables(s).map_err(refused)?;
    let name = match opt_str(cmd, p, "table")? {
        Some(name) => tables
            .iter()
            .find(|t| t.0.eq_ignore_ascii_case(name.trim()))
            .map(|t| t.0.clone())
            .ok_or_else(|| EngineError::NotFound(format!("a table called {name}")))?,
        None => best(&tables, &places)
            .ok_or_else(|| refused("no table of this stack has columns by those names: take one in first, or say which".into()))?,
    };
    Ok((card, places, table(s, &name).map_err(refused)?))
}

fn missing<'p>(table: &Table, places: &'p [String]) -> Vec<&'p String> {
    places.iter().filter(|p| !table.columns.iter().any(|c| same_name(c, p))).collect()
}

fn look_cmd(s: &mut Session, p: &Json) -> Result<Json> {
    let (card, places, table) = given("rows.look", s, p)?;
    let filled = |p: &String| json!({"name": p, "column": table.columns.iter().find(|c| same_name(c, p))});
    let first: Vec<String> = names(&table, &places, None).into_iter().take(5).collect();
    Ok(
        json!({"card": card.0, "table": table.name, "places": places.iter().map(filled).collect::<Vec<_>>(), "rows": table.rows.len(), "first": first}),
    )
}

/// `name` as the name of a file.
fn as_file(name: &str) -> String {
    let tidy: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let tidy = tidy.split_whitespace().collect::<Vec<_>>().join(" ");
    let tidy = tidy.trim_end_matches('.').to_string();
    // What Windows keeps for itself.
    let kept = ["con", "prn", "aux", "nul"].contains(&tidy.to_ascii_lowercase().as_str());
    if tidy.is_empty() || kept { format!("Card {tidy}").trim().to_string() } else { tidy }
}

/// Draws `card` once for each row, handing each picture on.
fn drawn(s: &Session, card: CardId, table: &Table, across: f64, mut each: impl FnMut(usize, Vec<u8>) -> Result<()>) -> Result<()> {
    let paint = s.painter.ok_or_else(|| EngineError::Refused("nothing here can draw a card".into()))?;
    let mut copy = Session::new(StackFile { stack: s.stack().clone(), database: None, media: s.file.media.clone() });
    for at in 0..table.rows.len() {
        copy.file.stack = s.stack().clone();
        fill_card(&mut copy.file.stack, card, table, at);
        let png = paint(&copy, Show::Card(card), across).ok_or_else(|| EngineError::Refused("the card could not be drawn".into()))?;
        each(at, png)?;
    }
    Ok(())
}

fn make_cmd(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "rows.make";
    let refused = |why: String| EngineError::Refused(why);
    let (card, places, table) = given(ID, s, p)?;
    let how = req_str(ID, p, "as")?;
    let most = if how == "cards" { CARDS } else { PAGES };
    if table.rows.is_empty() {
        return Err(refused(format!("the table \"{}\" has no rows", table.name)));
    }
    if table.rows.len() > most {
        return Err(refused(format!("the table \"{}\" has too many rows for this: at most {most}", table.name)));
    }
    let names = names(&table, &places, opt_str(ID, p, "name")?);
    let replace = opt_bool(ID, p, "replace")?.unwrap_or(false);
    let there = |path: &Path| path.exists() && !replace;
    match how {
        "cards" => {
            // From the last to the first, so that each comes to stand right after the pattern.
            for at in (0..table.rows.len()).rev() {
                let copy = super::find_command("card.duplicate").ok_or_else(|| EngineError::NotFound("card.duplicate".into()))?;
                let made = (copy.run)(s, &json!({"id": card.0}))?;
                let id = CardId(made["id"].as_u64().unwrap_or_default());
                fill_card(s.stack_mut(), id, &table, at);
                if let Some(c) = s.stack_mut().card_mut(id) {
                    c.name.clone_from(&names[at]);
                }
            }
        }
        "pictures" => {
            let folder = PathBuf::from(req_str(ID, p, "path")?);
            let files: Vec<PathBuf> = names.iter().map(|n| folder.join(format!("{}.png", as_file(n)))).collect();
            let old = files.iter().filter(|f| there(f)).count();
            if old > 0 {
                return Err(refused(format!("{old} of these pictures are in that folder already: choose another, or replace them")));
            }
            std::fs::create_dir_all(&folder).map_err(|e| refused(format!("{}: {e}", folder.display())))?;
            drawn(s, card, &table, ACROSS, |at, png| std::fs::write(&files[at], png).map_err(|e| refused(format!("{}: {e}", files[at].display()))))?;
        }
        "pdf" => {
            let path = PathBuf::from(req_str(ID, p, "path")?);
            if there(&path) {
                return Err(refused(format!("{} is there already: choose another name, or replace it", path.display())));
            }
            let title = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let mut pdf = crate::pdf::Pdf::new(s.stack().card_size.width * 0.75, s.stack().card_size.height * 0.75);
            drawn(s, card, &table, PAGE, |_, png| pdf.page(&png).ok_or_else(|| refused("a page could not be made".into())))?;
            std::fs::write(&path, pdf.finish(&title)).map_err(|e| refused(format!("{}: {e}", path.display())))?;
        }
        other => return Err(EngineError::BadParams { cmd: ID, msg: format!("`as` is cards, pictures or pdf, not {other}") }),
    }
    Ok(json!({"made": table.rows.len(), "missing": missing(&table, &places)}))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{Table, as_file, best, names, printed};
    use crate::Session;

    fn guests() -> Table {
        let row = |a: &str, b: &str| vec![a.to_string(), b.to_string()];
        Table {
            name: "Guests".into(),
            columns: vec!["First name".into(), "Seat".into()],
            rows: vec![row("Ada", "4"), row("Bo", ""), row("ada", "9"), row("", "1")],
        }
    }

    #[test]
    fn each_has_a_name_of_its_own() {
        let places = ["seat no".to_string(), "first_name".to_string()];
        assert_eq!(names(&guests(), &places, None), ["Ada", "Bo", "ada 2", "Row 4"]);
        assert_eq!(names(&guests(), &places, Some("Seat {{Seat|none}}"))[..2], ["Seat 4", "Seat none"]);
        assert_eq!((as_file("A/B: \"C\"?"), as_file("con"), as_file("...")), ("A B C".into(), "Card con".to_string(), "Card".into()));
    }

    #[test]
    fn money_has_two_places_everywhere() {
        let row = |a: f64, b: f64, c: f64| [a, b, c].map(hs_doc::Value::Number).to_vec();
        let said = printed(&[row(48.5, 2.5, 4.0), row(1250.0, 3.0, 5.0), row(0.1 + 0.2, 1.125, 6.0), row(9.99, 1.0, 7.0)], &[false; 3]);
        let column = |c: usize| said.iter().map(|r| r[c].as_str()).collect::<Vec<_>>();
        assert_eq!(column(0), ["48.50", "1250.00", "0.30", "9.99"]);
        assert_eq!((column(1), column(2)), (vec!["2.5", "3", "1.125", "1"], vec!["4", "5", "6", "7"]));
        assert_eq!(printed(&[row(48.5, 2.0, 4.0)], &[true, false, false]), [["48.50", "2", "4"]]);
    }

    #[test]
    fn the_table_that_fits_is_found() {
        let of = |name: &str, columns: &[&str]| (name.to_string(), columns.iter().map(|c| c.to_string()).collect::<Vec<_>>(), 1u64);
        let places = ["Name".to_string(), "Seat".to_string()];
        assert_eq!(best(&[of("a", &["x"]), of("b", &["name", "seat"]), of("c", &["name"])], &places).as_deref(), Some("b"));
        assert_eq!(best(&[of("a", &["x"]), of("b", &["y"])], &places), None);
        assert_eq!(best(&[], &places), None);
    }

    #[test]
    fn a_card_without_places_says_how_one_is_written() {
        let mut s = Session::untitled();
        let why = s.execute("rows.look", &json!({})).unwrap_err().to_string();
        assert!(why.contains("{{Name}}"), "{why}");
        let _: Value = json!(null);
    }
}
