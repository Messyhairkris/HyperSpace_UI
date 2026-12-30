//! What a table holds, before it is taken in: which row has the names, where the data begins, what
//! each column is, and which cells do not fit. The rows come as text, from Excel, OpenDocument, CSV or
//! TSV. (Crew module: Deepak from Gordon's contract, tests by Gordon and Qwen; landed 2026-12-28 after
//! review, in smaller parts.)
//!
//! Each cell is read by itself, so `1.234` is a little over one and `1.234,50` over a thousand. Whoever
//! takes a column in has to settle its marks for the whole column, and its dates with [`day_first`].

/// What a column is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Nothing in it.
    Empty,
    /// Whole numbers.
    Whole,
    /// Numbers with a fraction or a percent sign.
    Number,
    /// Yes or no.
    YesNo,
    /// Dates.
    Date,
    /// Anything else.
    Words,
}

/// One column of the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    /// Its name, unlike every other column's.
    pub name: String,
    pub kind: Kind,
    /// How many of the data rows have something in it.
    pub filled: usize,
    /// The rows whose cell is not of its kind.
    pub odd: Vec<usize>,
}

/// A table's shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shape {
    /// The row with the names, when there is one.
    pub heading: Option<usize>,
    /// The first row of the data; the number of rows when there is none.
    pub first: usize,
    pub columns: Vec<Column>,
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn is_currency(c: char) -> bool {
    matches!(c, '$' | '\u{20AC}' | '\u{A3}')
}

/// Whether `text` is digits in threes with `mark` between them, the first group of one to three.
fn in_threes(text: &str, mark: char) -> bool {
    text.split(mark).enumerate().all(|(i, g)| digits(g) && (g.len() == 3 || (i == 0 && g.len() < 3)))
}

/// Which marks part the thousands and the fraction of `text`; `None` when they contradict each other.
fn marks(text: &str) -> Option<(Option<char>, Option<char>)> {
    let (commas, dots) = (text.matches(',').count(), text.matches('.').count());
    let only = |commas| if commas == 1 { ',' } else { '.' };
    match (text.contains(' '), text.contains('\''), commas, dots) {
        (true, true, ..) => None,
        (false, false, 0, 0) => Some((None, None)),
        (false, false, 0, 1) => Some((None, Some('.'))),
        (false, false, 0, _) => Some((Some('.'), None)),
        // One comma: thousands when it could be, else a fraction.
        (false, false, 1, 0) if in_threes(text, ',') && !text.starts_with('0') => Some((Some(','), None)),
        (false, false, 1, 0) => Some((None, Some(','))),
        (false, false, _, 0) => Some((Some(','), None)),
        // Both: the last one begins the fraction.
        (false, false, ..) if text.rfind('.') > text.rfind(',') => Some((Some(','), Some('.'))),
        (false, false, ..) => Some((Some('.'), Some(','))),
        (space, ..) if commas + dots <= 1 => Some((Some(if space { ' ' } else { '\'' }), (commas + dots == 1).then(|| only(commas)))),
        _ => None,
    }
}

/// The number `text` says: with a sign or in parentheses, a currency sign, thousands parted by a
/// comma, dot, space or apostrophe, a decimal comma or dot, a percent sign. Not one with a leading
/// zero, which is a code.
pub fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    let (negative, rest) = match text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        Some(inside) => (true, inside),
        None => text.strip_prefix('-').map_or_else(|| (false, text.strip_prefix('+').unwrap_or(text)), |t| (true, t)),
    };
    let rest = rest.trim();
    let before = rest.strip_prefix(is_currency);
    let rest = before.unwrap_or(rest).trim();
    let percent = rest.strip_suffix('%');
    let rest = percent.unwrap_or(rest).trim();
    let after = rest.strip_suffix(is_currency);
    let rest = after.unwrap_or(rest).trim();
    if before.is_some() && after.is_some() {
        return None;
    }
    let (thousands, decimal) = marks(rest)?;
    let (whole, fraction) = match decimal {
        Some(mark) => rest.split_once(mark)?,
        None => (rest, "0"),
    };
    let whole = match thousands {
        Some(mark) => in_threes(whole, mark).then(|| whole.replace(mark, ""))?,
        None => whole.to_string(),
    };
    if !digits(&whole) || !digits(fraction) || (whole.len() > 1 && whole.starts_with('0')) {
        return None;
    }
    let value: f64 = format!("{whole}.{fraction}").parse().ok()?;
    let value = if negative { -value } else { value } / if percent.is_some() { 100.0 } else { 1.0 };
    // No minus zero.
    Some(value + 0.0)
}

/// The answer `text` gives: yes, true or y; no, false or n.
pub fn yes_no(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "yes" | "true" | "y" => Some(true),
        "no" | "false" | "n" => Some(false),
        _ => None,
    }
}

/// Whether `text` is a time of day: `9:05`, `09:05:30`, `09:05:30.25Z`.
fn is_time(text: &str) -> bool {
    let two = |t: &str| t.len() == 2 && digits(t);
    let second = |t: &str| t.split_once('.').map_or_else(|| two(t), |(s, part)| two(s) && digits(part));
    let parts: Vec<&str> = text.strip_suffix('Z').unwrap_or(text).split(':').collect();
    match parts[..] {
        [h, m] => digits(h) && h.len() <= 2 && two(m),
        [h, m, s] => digits(h) && h.len() <= 2 && two(m) && second(s),
        _ => false,
    }
}

fn days(year: u32, month: u32) -> u32 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The date `text` says, as year, month and day, with or without a time after it: `2026-12-28`,
/// `28.12.2026`, or `28/12/2026`, where `day_first` settles what the numbers themselves do not.
pub fn date(text: &str, day_first: bool) -> Option<(i32, u32, u32)> {
    let text = text.trim();
    let (text, time) = text.split_once([' ', 'T']).map_or((text, None), |(d, t)| (d, Some(t)));
    let mark = text.chars().find(|c| !c.is_ascii_digit()).filter(|c| matches!(c, '.' | '/' | '-'))?;
    let parts: Vec<&str> = text.split(mark).collect();
    let [a, b, c] = parts[..] else { return None };
    if !parts.iter().all(|p| digits(p)) || time.is_some_and(|t| !is_time(t)) {
        return None;
    }
    let read = |p: &str| p.parse::<u32>().ok();
    let (year, month, day) = match (a.len(), b.len(), c.len()) {
        (4, 1..=2, 1..=2) if mark != '.' => (read(a)?, read(b)?, read(c)?),
        (1..=2, 1..=2, 4) => {
            let (a, b) = (read(a)?, read(b)?);
            let is_day = mark == '.' || a > 12 || (b <= 12 && day_first);
            if is_day { (read(c)?, b, a) } else { (read(c)?, a, b) }
        }
        _ => return None,
    };
    let there = (1..=9999).contains(&year) && (1..=12).contains(&month) && (1..=days(year, month)).contains(&day);
    there.then_some((year.cast_signed(), month, day))
}

/// Whether a column with these cells has the day first in its dates: one `28/12/2026` settles what
/// `03/04/2026` means in the others. [`shape`] does not need it, for a date is one either way round;
/// whoever reads the dates does.
pub fn day_first(cells: &[&str]) -> bool {
    cells.iter().any(|text| {
        let first = text.trim().split(['/', '-']).next().unwrap_or_default();
        first.len() == 2 && first.parse::<u32>().is_ok_and(|n| n > 12) && date(text, true).is_some()
    })
}

/// A name for each column, tidied, and unlike the others whatever the capitals; `Column 3` for one that
/// has none.
pub fn names(raw: &[&str]) -> Vec<String> {
    let mut all: Vec<String> = Vec::with_capacity(raw.len());
    let mut taken = std::collections::BTreeSet::new();
    for (i, name) in raw.iter().enumerate() {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        let base = if name.is_empty() { format!("Column {}", i + 1) } else { name };
        let mut name = base.clone();
        let mut next = 2;
        while !taken.insert(name.to_lowercase()) {
            name = format!("{base} {next}");
            next += 1;
        }
        all.push(name);
    }
    all
}

/// Whether a row with these cells can name the columns. No, Y and N can (an item number, coordinates)
/// when something else in the row is no answer.
fn is_heading(cells: &[&str]) -> bool {
    let is_data = |t: &str| {
        let answer = ["yes", "true", "false"].iter().any(|w| t.eq_ignore_ascii_case(w));
        answer || number(t).is_some() || date(t, false).is_some()
    };
    !cells.iter().any(|t| is_data(t)) && cells.iter().any(|t| yes_no(t).is_none())
}

/// A kind, and whether a cell is of it.
type Test<'a> = (Kind, &'a dyn Fn(&str) -> bool);

/// What a column with these cells is (each with its row), and the rows that do not fit: the first kind
/// that nine in ten are.
fn kind(cells: &[(usize, &str)]) -> (Kind, Vec<usize>) {
    if cells.is_empty() {
        return (Kind::Empty, Vec::new());
    }
    let kinds: [Test<'_>; 3] =
        [(Kind::YesNo, &|t| yes_no(t).is_some()), (Kind::Date, &|t| date(t, false).is_some()), (Kind::Number, &|t| number(t).is_some())];
    for (kind, fits) in kinds {
        let odd: Vec<usize> = cells.iter().filter(|(_, t)| !fits(t)).map(|(r, _)| *r).collect();
        if 10 * (cells.len() - odd.len()) >= 9 * cells.len() {
            let whole = |t: &str| number(t).is_none_or(|n| n.fract() == 0.0 && !t.contains('%'));
            let is_whole = kind == Kind::Number && cells.iter().all(|(_, t)| whole(t));
            return (if is_whole { Kind::Whole } else { kind }, odd);
        }
    }
    (Kind::Words, Vec::new())
}

/// The shape of a table. The names are looked for in its first ten rows, past blank ones and a title.
pub fn shape(rows: &[Vec<String>]) -> Shape {
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let cell = |r: usize, c: usize| rows[r].get(c).map_or("", |t| t.trim());
    let filled = |r: usize| (0..width).map(|c| cell(r, c)).filter(|t| !t.is_empty()).collect::<Vec<_>>();
    let top = (0..rows.len().min(10)).find(|r| filled(*r).len() >= width.clamp(1, 2));
    let heading = top.filter(|r| is_heading(&filled(*r)));
    let first = heading.map(|r| r + 1).or(top).unwrap_or(rows.len());
    Shape { heading, first, columns: columns(rows, heading, first) }
}

/// The columns of a table whose names are in the row `heading`, if in any, and whose data begins at `first`.
pub fn columns(rows: &[Vec<String>], heading: Option<usize>, first: usize) -> Vec<Column> {
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let cell = |r: usize, c: usize| rows.get(r).and_then(|r| r.get(c)).map_or("", |t| t.trim());
    let raw: Vec<&str> = (0..width).map(|c| heading.map_or("", |r| cell(r, c))).collect();
    let column = |(c, name): (usize, String)| {
        let cells: Vec<(usize, &str)> = (first..rows.len()).map(|r| (r, cell(r, c))).filter(|(_, t)| !t.is_empty()).collect();
        let (kind, odd) = kind(&cells);
        Column { name, kind, filled: cells.len(), odd }
    };
    names(&raw).into_iter().enumerate().map(column).collect()
}
