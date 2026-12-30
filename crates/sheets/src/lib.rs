//! L3: spreadsheets as rows of text: Excel's `.xlsx`, `.xlsm`, `.xlsb` and `.xls` through the Craft libraries, and
//! OpenDocument's `.ods` ([`ods`]).
//!
//! Every cell is given as somebody reads it, whatever the file keeps: `2026-12-29` for a date, which is a number in
//! Excel's files, `12.5%` for a share, `01234` for a number that is shown with its zeros. What a column is, is found
//! from there (`hs_runtime::table_shape`), the same way as for a text file.
//!
//! A finished app takes nothing in from a spreadsheet, so this is linked into the editor and `stack-cli`, not into
//! the players (`hs_engine::Session::reader`).

mod ods;

use craft_xls::Value;

/// One sheet: its name and its rows, without the empty ones at the end.
pub type Sheet = (String, Vec<Vec<String>>);

/// The most rows and columns taken from a sheet.
pub const ROWS: usize = 200_000;
pub const COLUMNS: usize = 500;

/// Whether these are the bytes of a spreadsheet, rather than of a text.
pub fn is_spreadsheet(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0])
}

/// The sheets of a spreadsheet file that can be seen, in order.
pub fn read(bytes: &[u8]) -> Result<Vec<Sheet>, String> {
    let sheets = if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        old_excel(bytes)?
    } else if ods::is(bytes) {
        ods::read(bytes)?
    } else {
        excel(bytes)?
    };
    if sheets.is_empty() { Err("there is no sheet with cells in it".into()) } else { Ok(sheets) }
}

/// Puts a cell where it belongs. `false` when it is outside of what is taken.
fn put(rows: &mut Vec<Vec<String>>, row: usize, column: usize, text: String) -> bool {
    if row >= ROWS || column >= COLUMNS {
        return false;
    }
    if text.is_empty() {
        return true;
    }
    if rows.len() <= row {
        rows.resize(row + 1, Vec::new());
    }
    if let Some(cells) = rows.get_mut(row) {
        if cells.len() <= column {
            cells.resize(column + 1, String::new());
        }
        cells[column] = text;
    }
    true
}

fn excel(bytes: &[u8]) -> Result<Vec<Sheet>, String> {
    let why = |e: craft_xlsx::Error| e.to_string();
    let mut package = craft_xlsx::Package::open(bytes, &craft_xlsx::Limits::default()).map_err(why)?;
    let book = package.workbook().map_err(why)?;
    let strings = package.shared_strings().map_err(why)?;
    let styles = package.styles().map_err(why)?;
    // What each cell format shows, by its number.
    let shows: Vec<Shows> = styles
        .iter()
        .flat_map(|s| {
            s.cell_xfs.iter().map(|xf| {
                let own = s.num_fmts.iter().find(|(id, _)| *id == xf.num_fmt_id).map(|(_, code)| code.as_str());
                // 27 to 36 and 50 to 58 are dates in the eastern Excels, and have no code of their own.
                let code = own.or_else(|| craft_xlsx::builtin_format(xf.num_fmt_id)).unwrap_or(match xf.num_fmt_id {
                    27..=36 | 50..=58 => "yyyy-mm-dd",
                    _ => "General",
                });
                Shows::of(code)
            })
        })
        .collect();
    let seen = |s: &&craft_xlsx::SheetEntry| s.kind == craft_xlsx::SheetKind::Worksheet && s.part.is_some();
    let visible: Vec<_> = book.sheets.iter().filter(seen).filter(|s| s.visibility == craft_xlsx::Visibility::Visible).collect();
    let mut out = Vec::new();
    for entry in if visible.is_empty() { book.sheets.iter().filter(seen).collect() } else { visible } {
        let mut rows = Vec::new();
        let read = package.sheet(entry, |row| {
            for c in &row.cells {
                let how = shows.get(c.style as usize).copied().unwrap_or(Shows::Plain);
                put(&mut rows, row.index as usize, c.at.col as usize, said(&c.value.resolve(&strings, book.date_1904), how, book.date_1904));
            }
            Ok(())
        });
        read.map_err(why)?;
        out.push((entry.name.clone(), rows));
    }
    Ok(out)
}

fn old_excel(bytes: &[u8]) -> Result<Vec<Sheet>, String> {
    let book = craft_xls::read(bytes).map_err(|e| e.to_string())?.workbook;
    let visible = book.sheets.iter().any(|s| s.visibility == craft_xls::Visibility::Visible);
    let one = |s: &craft_xls::Sheet| {
        let mut rows = Vec::new();
        for (at, cell) in &s.cells {
            let how = cell.format.and_then(|f| book.formats.get(usize::from(f))).map_or(Shows::Plain, |f| Shows::of(&f.number_format));
            put(&mut rows, at.row as usize, at.col as usize, said(&cell.value, how, book.date_1904));
        }
        (s.name.clone(), rows)
    };
    Ok(book.sheets.iter().filter(|s| !visible || s.visibility == craft_xls::Visibility::Visible).map(one).collect())
}

/// What a number format makes of a number, as far as it matters for what the number is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shows {
    Plain,
    Percent,
    /// Two places behind the point, as money has: `0.00`.
    Money,
    /// At least so many digits: `00000`.
    Zeros(usize),
    /// A day; with the time of day as well.
    Day {
        time: bool,
    },
    /// A time of day alone.
    Time,
}

impl Shows {
    fn of(code: &str) -> Shows {
        // The part for numbers above zero, without what is written out in quotes, after a backslash or in brackets.
        let mut plain = String::new();
        let mut chars = code.chars();
        while let Some(c) = chars.next() {
            match c {
                ';' => break,
                '"' => while chars.next().is_some_and(|c| c != '"') {},
                '[' => {
                    let inside: String = chars.by_ref().take_while(|c| *c != ']').collect();
                    // `[h]:mm` counts hours; `[Red]` and `[$-409]` only decorate.
                    if inside.chars().all(|c| "hmsHMS".contains(c)) {
                        plain.push_str(&inside);
                    }
                }
                '\\' | '_' | '*' => {
                    chars.next();
                }
                c => plain.push(c.to_ascii_lowercase()),
            }
        }
        let has = |of: &str| plain.contains(|c| of.contains(c));
        let zeros = plain.len();
        match () {
            () if plain == "general" => Shows::Plain,
            () if has("yd") => Shows::Day { time: has("hs") },
            () if has("hs") => Shows::Time,
            // `mmmm` alone: a month.
            () if has("m") && !has("0#") => Shows::Day { time: false },
            () if has("%") => Shows::Percent,
            () if zeros > 1 && plain.chars().all(|c| c == '0') => Shows::Zeros(zeros),
            () if !has("e")
                && plain.split_once('.').is_some_and(|(_, after)| after.starts_with("00") && !after[2..].starts_with(['0', '#', '?'])) =>
            {
                Shows::Money
            }
            () => Shows::Plain,
        }
    }
}

/// A number without the rubbish past what a spreadsheet keeps: 0.3, not 0.30000000000000004.
fn number(n: f64) -> String {
    let n = format!("{n:.14e}").parse::<f64>().unwrap_or(n);
    format!("{}", n + 0.0)
}

/// The same with two places, `48.50`, when it has no more than two.
fn money(n: f64) -> String {
    let two = format!("{:.2}", n + 0.0);
    if two.parse::<f64>().is_ok_and(|t| (t - n).abs() < 1e-9) { two } else { number(n) }
}

/// The day `days` after 1970-01-01.
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// A day as spreadsheets count them: since the end of 1899, or since 1904.
fn day(serial: f64, since_1904: bool) -> Option<(String, u32)> {
    if !(0.0..2_958_466.0).contains(&serial) {
        return None;
    }
    let seconds = (serial * 86_400.0).round();
    let (days, rest) = ((seconds / 86_400.0).floor(), seconds.rem_euclid(86_400.0) as u32);
    // Excel has a 29 February 1900, which there was not: days before it are counted from a day later.
    let start = if since_1904 {
        -24_107
    } else if days < 60.0 {
        -25_568
    } else {
        -25_569
    };
    let (y, m, d) = civil(days as i64 + start);
    Some((format!("{y:04}-{m:02}-{d:02}"), rest))
}

fn clock(seconds: u32) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if s == 0 { format!("{h:02}:{m:02}") } else { format!("{h:02}:{m:02}:{s:02}") }
}

fn said(v: &Value, how: Shows, since_1904: bool) -> String {
    match (v, how) {
        (Value::Empty, _) => String::new(),
        (Value::Text(t), _) => t.trim().to_string(),
        (Value::Bool(b), _) => if *b { "yes" } else { "no" }.into(),
        (Value::Error(e), _) => e.to_string(),
        (Value::Number(n), Shows::Percent) => format!("{}%", number(n * 100.0)),
        (Value::Number(n), Shows::Money) => money(*n),
        (Value::Number(n), Shows::Zeros(digits)) if *n >= 0.0 && n.fract() == 0.0 => format!("{:0>digits$}", number(*n)),
        (Value::Number(n), Shows::Day { time }) => match day(*n, since_1904) {
            Some((day, rest)) if time && rest > 0 => format!("{day} {}", clock(rest)),
            Some((day, _)) => day,
            None => number(*n),
        },
        // A length of time may be longer than a day.
        (Value::Number(n), Shows::Time) if (0.0..40_000.0).contains(n) => clock((n * 86_400.0).round() as u32),
        (Value::Number(n), _) => number(*n),
    }
}

#[cfg(test)]
mod tests {
    use super::{Shows, Value, is_spreadsheet, read, said};

    #[test]
    fn what_a_format_shows() {
        for (code, shows) in [
            ("General", Shows::Plain),
            ("#,##0.00", Shows::Money),
            ("0.000", Shows::Plain),
            ("0.00E+00", Shows::Plain),
            ("_(* #,##0.00_);_(* (#,##0.00)", Shows::Money),
            ("0.0%", Shows::Percent),
            ("00000", Shows::Zeros(5)),
            ("m/d/yyyy", Shows::Day { time: false }),
            ("[$-407]d. mmmm yyyy;@", Shows::Day { time: false }),
            ("yyyy-mm-dd hh:mm", Shows::Day { time: true }),
            ("h:mm AM/PM", Shows::Time),
            ("[h]:mm:ss", Shows::Time),
            ("#,##0 \"days\"", Shows::Plain),
            ("[Red]0.00;[Blue]-0.00", Shows::Money),
            ("\"USD\" 0.00", Shows::Money),
        ] {
            assert_eq!(Shows::of(code), shows, "{code}");
        }
    }

    #[test]
    fn cells_are_said_as_they_are_read() {
        let day = Shows::Day { time: true };
        for (n, how, text) in [
            (0.1 + 0.2, Shows::Plain, "0.3"),
            (0.1 + 0.2, Shows::Money, "0.30"),
            (1250.0, Shows::Money, "1250.00"),
            (9.995, Shows::Money, "9.995"),
            (1234.0, Shows::Zeros(5), "01234"),
            (0.07, Shows::Percent, "7%"),
            (1.0, day, "1900-01-01"),
            (61.0, day, "1900-03-01"),
            (46385.0, day, "2026-12-29"),
            (46385.5625, day, "2026-12-29 13:30"),
            (0.75, Shows::Time, "18:00"),
            (1.5, Shows::Time, "36:00"),
            (-3.0, day, "-3"),
        ] {
            assert_eq!(said(&Value::Number(n), how, false), text, "{n}");
        }
        assert_eq!(said(&Value::Number(44923.0), day, true), "2026-12-29", "counted from 1904");
        assert_eq!((said(&Value::Bool(true), day, false), said(&Value::text(" Ada "), day, false)), ("yes".into(), "Ada".into()));
    }

    #[test]
    fn a_workbook_becomes_rows() {
        let rows = r#"<row r="2"><c r="A2" t="s"><v>0</v></c><c r="C2" t="b"><v>1</v></c></row><row r="4"><c r="B4"><v>2.5</v></c></row>"#;
        let bytes = craft_xlsx::testing::workbook(&[("Prices", rows), ("Notes", "")], &["Tea"]).unwrap();
        assert!(is_spreadsheet(&bytes) && !is_spreadsheet(b"a,b\n1,2"));
        let sheets = read(&bytes).unwrap();
        assert_eq!(sheets.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["Prices", "Notes"]);
        let want: Vec<Vec<&str>> = vec![vec![], vec!["Tea", "", "yes"], vec![], vec!["", "2.5"]];
        assert_eq!(sheets[0].1, want);
        assert!(read(b"PK\x03\x04 but no more").is_err());
        assert!(read(&[0xD0, 0xCF, 0x11, 0xE0, 0, 0]).is_err());
    }
}
