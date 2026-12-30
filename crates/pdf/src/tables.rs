//! Tables found from places alone. A PDF has none: it has letters at places on a page, and sometimes lines. What
//! somebody reads as a table is
//!
//! - **ruled**, where lines cross and make cells: whatever stands in a cell is in it; or
//! - **in columns**, where several lines one under the other have pieces of text apart from each other, and the gaps
//!   between those stand over each other all the way down.
//!
//! The way PdfCraft goes about it, thought through anew for tables that are to be taken in as data: a paragraph beside
//! another must not become one, a cell of two lines is one cell, and a table that goes on over the page goes on here.
//! It stays a guess, which is why a person looks at it first. `y` grows downwards.

/// Letters that belong together on one line: a word, or a cell of a table.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub text: String,
    pub x0: f64,
    pub x1: f64,
}

/// One line of text: its pieces from left to right, the line they stand on, and how big the letters are.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub pieces: Vec<Piece>,
    pub y: f64,
    pub size: f64,
}

/// One letter, or the few that one sign stands for.
#[derive(Clone, Debug, PartialEq)]
pub struct Letter {
    pub text: String,
    pub x0: f64,
    pub x1: f64,
    /// The line it stands on.
    pub y: f64,
    pub size: f64,
}

/// A drawn line, straight across or straight down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    /// At `y`, from `x0` to `x1`.
    Across { y: f64, x0: f64, x1: f64 },
    /// At `x`, from `y0` to `y1`.
    Down { x: f64, y0: f64, y1: f64 },
}

/// A table on one page: its rows, and where its columns are.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub rows: Vec<Vec<String>>,
    /// The left and right end of each column.
    pub columns: Vec<(f64, f64)>,
    /// Where it begins and ends on the page.
    pub y0: f64,
    pub y1: f64,
}

/// What stands on a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub letters: Vec<Letter>,
    pub rules: Vec<Rule>,
}

/// Parts of a letter's size: a gap that is a space between words, and one that parts two cells.
const SPACE: f64 = 0.18;
const APART: f64 = 0.95;
/// Lines whose feet are nearer than this part of their size are one line.
const LEVEL: f64 = 0.35;
/// Rows further apart than so many sizes are not of the same table.
const FAR: f64 = 4.0;
/// How near two drawn lines must come to meet.
const MEET: f64 = 2.5;
/// Cells of so many letters are sentences, not data.
const LONG: usize = 48;

/// Joins letters into lines, top to bottom, cut into pieces where the gap is wide or one of `cuts` runs between.
pub fn lines(letters: &[Letter], cuts: &[f64]) -> Vec<Line> {
    let mut all: Vec<&Letter> = letters.iter().filter(|l| l.size > 0.0).collect();
    all.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x0.total_cmp(&b.x0)));
    let mut rows: Vec<Vec<&Letter>> = Vec::new();
    for l in all {
        let level = |r: &Vec<&Letter>| r.first().is_some_and(|f| (f.y - l.y).abs() <= LEVEL * f.size.min(l.size));
        // Small letters may stand a little higher in between, so the last few lines are looked at.
        match rows.iter_mut().rev().take(3).find(|r| level(r)) {
            Some(r) => r.push(l),
            None => rows.push(vec![l]),
        }
    }
    let mut out: Vec<Line> = rows.into_iter().filter_map(|r| line(r, cuts)).collect();
    out.sort_by(|a, b| a.y.total_cmp(&b.y));
    out
}

fn line(mut row: Vec<&Letter>, cuts: &[f64]) -> Option<Line> {
    row.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    // Bold letters are sometimes the same ones twice, a hair apart.
    let mut once: Vec<&Letter> = Vec::new();
    for l in row {
        let twice = |o: &&&Letter| o.text == l.text && (o.x0 - l.x0).abs() < 0.12 * l.size && (o.y - l.y).abs() < 0.12 * l.size;
        if !once.iter().rev().take(3).any(|o| twice(&o)) {
            once.push(l);
        }
    }
    let seen = || once.iter().filter(|l| !l.text.trim().is_empty());
    let (y, size) = seen().max_by(|a, b| a.size.total_cmp(&b.size)).map(|l| (l.y, l.size))?;
    let mut pieces: Vec<Piece> = Vec::new();
    for l in seen() {
        let last = pieces.last_mut();
        let cut = |end: f64| cuts.iter().any(|c| *c > end - 0.5 && *c < l.x0 + 0.5);
        match last {
            Some(p) if l.x0 - p.x1 < APART * l.size && !cut(p.x1) => {
                if l.x0 - p.x1 > SPACE * l.size {
                    p.text.push(' ');
                }
                p.text.push_str(l.text.trim());
                p.x1 = p.x1.max(l.x1);
            }
            _ => pieces.push(Piece { text: l.text.trim().to_string(), x0: l.x0, x1: l.x1 }),
        }
    }
    Some(Line { pieces, y, size })
}

/// The tables on a page, from the top.
pub fn tables(sheet: &Sheet) -> Vec<Table> {
    let mut found = ruled(sheet);
    let rest = |found: &[Table]| -> Vec<Letter> {
        let free = |l: &&Letter| !found.iter().any(|t| l.y > t.y0 && l.y < t.y1 && l.x1 > left(t) && l.x0 < right(t));
        sheet.letters.iter().filter(free).cloned().collect()
    };
    let around = lines(&rest(&found), &[]);
    found.iter_mut().for_each(|t| grow(t, &around));
    // What is not in a ruled one is looked at for columns.
    found.extend(in_columns(&lines(&rest(&found), &[])));
    found.sort_by(|a, b| a.y0.total_cmp(&b.y0));
    found
}

fn left(t: &Table) -> f64 {
    t.columns.first().map_or(0.0, |c| c.0)
}

fn right(t: &Table) -> f64 {
    t.columns.last().map_or(0.0, |c| c.1)
}

/// Sorts `at` and makes one of those that are nearly the same.
fn apart(mut at: Vec<f64>) -> Vec<f64> {
    at.sort_by(f64::total_cmp);
    at.dedup_by(|b, a| (*b - *a).abs() < MEET);
    at
}

// ---- With lines ----

/// Sorts drawn lines into those that touch each other, straight or by way of others.
fn joined(rules: &[Rule]) -> Vec<Vec<Rule>> {
    let touch = |a: &Rule, b: &Rule| match (*a, *b) {
        (Rule::Across { y, x0, x1 }, Rule::Down { x, y0, y1 }) | (Rule::Down { x, y0, y1 }, Rule::Across { y, x0, x1 }) => {
            x > x0 - MEET && x < x1 + MEET && y > y0 - MEET && y < y1 + MEET
        }
        // Cells are often drawn one by one, each with lines of its own.
        (Rule::Across { y: a, x0, x1 }, Rule::Across { y: b, x0: u0, x1: u1 }) => (a - b).abs() < MEET && x0 < u1 + MEET && u0 < x1 + MEET,
        (Rule::Down { x: a, y0, y1 }, Rule::Down { x: b, y0: v0, y1: v1 }) => (a - b).abs() < MEET && y0 < v1 + MEET && v0 < y1 + MEET,
    };
    let mut groups: Vec<Vec<Rule>> = Vec::new();
    for r in rules {
        let (with, without): (Vec<_>, Vec<_>) = groups.into_iter().partition(|g| g.iter().any(|o| touch(o, r)));
        groups = without;
        groups.push(with.into_iter().flatten().chain([*r]).collect());
    }
    groups
}

/// Tables whose cells are drawn.
fn ruled(sheet: &Sheet) -> Vec<Table> {
    let mut out = Vec::new();
    for group in joined(&sheet.rules) {
        let xs = apart(group.iter().filter_map(|r| if let Rule::Down { x, .. } = r { Some(*x) } else { None }).collect());
        let ys = apart(group.iter().filter_map(|r| if let Rule::Across { y, .. } = r { Some(*y) } else { None }).collect());
        // Two by two at least; anything less is a box or a frame.
        if xs.len() < 3 || ys.len() < 3 {
            continue;
        }
        let (Some((x0, x1)), Some((y0, y1))) = (xs.first().zip(xs.last()), ys.first().zip(ys.last())) else { continue };
        let inside = |l: &&Letter| l.y > *y0 && l.y < *y1 + MEET && l.x1 > *x0 && l.x0 < *x1;
        let letters: Vec<Letter> = sheet.letters.iter().filter(inside).cloned().collect();
        let mut rows = vec![vec![String::new(); xs.len() - 1]; ys.len() - 1];
        for l in lines(&letters, &xs) {
            // By the middle of its letters, which stand on their line.
            let y = l.y - 0.3 * l.size;
            let Some(row) = ys.windows(2).position(|w| y >= w[0] && y < w[1]) else { continue };
            for p in &l.pieces {
                let x = p.x0 + 0.25 * l.size.min(p.x1 - p.x0);
                let column = xs.windows(2).position(|w| x >= w[0] && x < w[1]).unwrap_or(0);
                add(&mut rows[row][column], &p.text);
            }
        }
        rows.retain(|r| r.iter().any(|c| !c.is_empty()));
        let filled = rows.iter().filter(|r| r.iter().filter(|c| !c.is_empty()).count() > 1).count();
        if filled >= 2 {
            out.push(Table { rows, columns: xs.windows(2).map(|w| (w[0], w[1])).collect(), y0: *y0, y1: *y1 });
        }
    }
    out
}

/// Where only some cells are drawn, as those with a colour are, the names over them and the sums under them stand
/// outside: lines close by whose pieces are each over or under a column of their own.
fn grow(t: &mut Table, lines: &[Line]) {
    let cells = |t: &Table, l: &Line| {
        let mut row = vec![String::new(); t.columns.len()];
        for p in &l.pieces {
            let at = t.columns.iter().position(|c| p.x0 > c.0 - MEET && p.x1 < c.1 + MEET)?;
            if !row[at].is_empty() {
                return None;
            }
            row[at].clone_from(&p.text);
        }
        (l.pieces.len() > 1).then_some(row)
    };
    let near = |l: &Line| 2.2 * l.size;
    if let Some(l) = lines.iter().rev().find(|l| l.y < t.y0 + MEET)
        && t.y0 - l.y < near(l)
        && let Some(row) = cells(t, l)
    {
        t.rows.insert(0, row);
        t.y0 = l.y - l.size;
    }
    if let Some(l) = lines.iter().find(|l| l.y - 0.7 * l.size > t.y1 - MEET)
        && l.y - l.size - t.y1 < near(l)
        && let Some(row) = cells(t, l)
    {
        t.rows.push(row);
        t.y1 = l.y + 0.3 * l.size;
    }
}

/// Puts more words into a cell: those of its next line.
fn add(cell: &mut String, text: &str) {
    if !cell.is_empty() {
        cell.push(' ');
    }
    cell.push_str(text);
}

// ---- In columns ----

/// The middle one of some numbers.
fn middle(mut all: Vec<f64>) -> f64 {
    all.sort_by(f64::total_cmp);
    all.get(all.len() / 2).copied().unwrap_or(0.0)
}

/// Tables without lines: stretches of text lines whose pieces stand under each other.
fn in_columns(lines: &[Line]) -> Vec<Table> {
    let mut out = Vec::new();
    let mut from = 0;
    while from < lines.len() {
        if lines[from].pieces.len() < 2 {
            from += 1;
            continue;
        }
        let mut to = from + 1;
        while to < lines.len() && follows(lines, from, to) {
            to += 1;
        }
        // It ends with a line that has more than one piece.
        while to > from + 1 && lines[to - 1].pieces.len() < 2 && !is_under(lines, from, to - 1) {
            to -= 1;
        }
        out.extend(table_of(&lines[from..to]));
        from = to;
    }
    out
}

/// Whether the line `at` is still of the table that began at `from`.
fn follows(lines: &[Line], from: usize, at: usize) -> bool {
    let (before, this) = (&lines[at - 1], &lines[at]);
    let gap = this.y - before.y;
    let size = before.size.max(this.size);
    let usual = middle(lines[from..at].windows(2).map(|w| w[1].y - w[0].y).collect());
    // The first row may stand off from the rest, as the one with the names does.
    let near = gap < FAR * size && (at - from < 3 || gap < 2.2 * usual.max(1.2 * size));
    near && (this.pieces.len() > 1 || is_under(lines, from, at) || lines.get(at + 1).is_some_and(|n| n.pieces.len() > 1 && n.y - this.y < FAR * size))
}

/// Whether the one piece of the line `at` goes on with a cell of the lines before it, and not with the first.
fn is_under(lines: &[Line], from: usize, at: usize) -> bool {
    let [p] = lines[at].pieces.as_slice() else { return false };
    let Some(before) = lines[from..at].iter().rev().find(|l| l.pieces.len() > 1) else { return false };
    before.pieces.iter().skip(1).any(|b| p.x0 > b.x0 - lines[at].size && p.x0 < b.x1 && p.x1 < b.x1 + 4.0 * lines[at].size)
}

/// Where the columns of some lines are: what is left when everything that stands over or under each other is one.
/// Lines with fewer pieces than most say nothing: a title or a sum may lie across several columns.
fn columns(lines: &[Line]) -> Vec<(f64, f64)> {
    let most = lines.iter().map(|l| l.pieces.len()).max().unwrap_or(0);
    let count = |n: usize| lines.iter().filter(|l| l.pieces.len() == n).count();
    // As many as the most lines have; of two that are as frequent, the more.
    let usual = (2..=most).max_by_key(|n| (count(*n), *n)).unwrap_or(0);
    let mut all: Vec<(f64, f64)> = Vec::new();
    for p in lines.iter().filter(|l| l.pieces.len() >= usual).flat_map(|l| &l.pieces) {
        all.push((p.x0, p.x1));
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (x0, x1) in all {
        match out.last_mut() {
            Some(c) if x0 < c.1 => c.1 = c.1.max(x1),
            _ => out.push((x0, x1)),
        }
    }
    out
}

/// Which column a piece belongs to: the one most of it is in, or else the nearest.
fn column_of(columns: &[(f64, f64)], p: &Piece) -> usize {
    let shared = |c: &(f64, f64)| p.x1.min(c.1) - p.x0.max(c.0);
    // One that lies across several belongs to the first of them.
    if let Some(first) = columns.iter().position(|c| shared(c) > 0.0)
        && columns.iter().filter(|c| shared(c) > 0.0).count() > 1
    {
        return first;
    }
    (0..columns.len()).max_by(|a, b| shared(&columns[*a]).total_cmp(&shared(&columns[*b]))).unwrap_or(0)
}

fn table_of(lines: &[Line]) -> Option<Table> {
    let columns = columns(lines);
    if columns.len() < 2 || lines.len() < 3 {
        return None;
    }
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut last: Option<&Line> = None;
    for l in lines {
        let mut cells = vec![String::new(); columns.len()];
        for p in &l.pieces {
            add(&mut cells[column_of(&columns, p)], &p.text);
        }
        let full = cells.iter().filter(|c| !c.is_empty()).count();
        // The next line of a cell above: nothing in the first column, little in the others, and close by.
        let goes_on = cells[0].is_empty() && full * 2 <= columns.len().max(2) && last.is_some_and(|b| l.y - b.y < 1.7 * l.size);
        match rows.last_mut().filter(|_| goes_on) {
            Some(row) => row.iter_mut().zip(&cells).filter(|(_, c)| !c.is_empty()).for_each(|(to, c)| add(to, c)),
            None => rows.push(cells),
        }
        last = Some(l);
    }
    let (first, end) = (lines.first()?, lines.last()?);
    let table = Table { rows, columns, y0: first.y - first.size, y1: end.y + 0.3 * end.size };
    is_data(&table).then_some(table)
}

/// Whether it is a table, and not text in two columns or a list with its signs.
fn is_data(t: &Table) -> bool {
    let of = |c: usize| t.rows.iter().map(move |r| r[c].as_str()).filter(|s| !s.is_empty());
    let usual = |c: usize| middle(of(c).map(|s| s.chars().count() as f64).collect());
    let long = (0..t.columns.len()).filter(|c| usual(*c) > LONG as f64).count();
    // 1. and •, with the text beside them.
    let sign = |s: &str| s.chars().count() <= 3 && !s.chars().all(char::is_alphanumeric) || s.chars().all(|c| c.is_ascii_punctuation());
    let listed = t.columns.len() == 2 && of(0).all(sign);
    // Most rows have something in more than one column.
    let full = t.rows.iter().filter(|r| r.iter().filter(|c| !c.is_empty()).count() > 1).count();
    t.rows.len() >= 3 && !listed && full * 3 >= t.rows.len() * 2 && long * 2 <= t.columns.len() && usual(0) <= LONG as f64 * 1.5
}

// ---- Over the pages ----

/// The same table on the next page: as many columns, each over or under its like.
fn goes_on(a: &Table, b: &Table) -> bool {
    a.columns.len() == b.columns.len() && a.columns.iter().zip(&b.columns).all(|(a, b)| a.0 < b.1 && b.0 < a.1)
}

/// The tables of all pages with the numbers of the pages, from 1, they begin and end on. The last of a page and the
/// first of the next are one, where they are alike; names that are written again on top are left out.
pub fn over_pages(pages: &[Sheet]) -> Vec<(usize, usize, Table)> {
    let mut out: Vec<(usize, usize, Table)> = Vec::new();
    for (i, sheet) in pages.iter().enumerate() {
        for (n, mut t) in tables(sheet).into_iter().enumerate() {
            let before = out.last_mut().filter(|(_, end, b)| n == 0 && *end == i && goes_on(b, &t));
            let Some((_, end, b)) = before else {
                out.push((i + 1, i + 1, t));
                continue;
            };
            if b.rows.first() == t.rows.first() {
                t.rows.remove(0);
            }
            b.rows.append(&mut t.rows);
            for (a, c) in b.columns.iter_mut().zip(&t.columns) {
                *a = (a.0.min(c.0), a.1.max(c.1));
            }
            *end = i + 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Letter, Rule, Sheet, lines, over_pages, tables};

    /// Letters as wide as half their size, `text` beginning at `x`.
    fn put(sheet: &mut Sheet, x: f64, y: f64, text: &str) {
        for (i, c) in text.chars().enumerate() {
            let x0 = x + 5.0 * i as f64;
            sheet.letters.push(Letter { text: c.to_string(), x0, x1: x0 + 5.0, y, size: 10.0 });
        }
    }

    fn page(all: &[(f64, f64, &str)]) -> Sheet {
        let mut s = Sheet::default();
        all.iter().for_each(|(x, y, t)| put(&mut s, *x, *y, t));
        s
    }

    fn rows(s: &Sheet) -> Vec<Vec<Vec<String>>> {
        tables(s).into_iter().map(|t| t.rows).collect()
    }

    #[test]
    fn letters_become_words_and_pieces() {
        let mut s = page(&[(10.0, 100.0, "Two words"), (90.0, 100.5, "apart"), (10.0, 115.0, "next")]);
        // The same letter twice, a hair apart, is one that is bold.
        s.letters.push(Letter { x0: 10.4, x1: 15.4, ..s.letters[0].clone() });
        let all = lines(&s.letters, &[]);
        let said: Vec<Vec<&str>> = all.iter().map(|l| l.pieces.iter().map(|p| p.text.as_str()).collect()).collect();
        assert_eq!(said, [vec!["Two words", "apart"], vec!["next"]]);
        // A drawn line between two letters parts them, however near they are.
        assert_eq!(lines(&page(&[(10.0, 0.0, "ab")]).letters, &[15.0])[0].pieces.len(), 2);
    }

    #[test]
    fn a_table_without_lines_is_found_between_the_text() {
        let s = page(&[
            (10.0, 40.0, "Bill for the month of May, for everything that was ordered"),
            (10.0, 80.0, "What"),
            (120.0, 80.0, "Pieces"),
            (200.0, 80.0, "Price"),
            (10.0, 100.0, "Rye bread"),
            (145.0, 100.0, "2"),
            (205.0, 100.0, "7.80"),
            (10.0, 115.0, "Seeds"),
            (140.0, 115.0, "12"),
            (200.0, 115.0, "30.00"),
            // Its second line belongs to the cell over it; the sum has no second column.
            (10.0, 130.0, "Rolls"),
            (140.0, 130.0, "40"),
            (200.0, 130.0, "22.00"),
            (10.0, 145.0, "Sum"),
            (200.0, 145.0, "59.80"),
            (10.0, 200.0, "Thank you for buying from us."),
        ]);
        let found = rows(&s);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(
            found[0],
            [["What", "Pieces", "Price"], ["Rye bread", "2", "7.80"], ["Seeds", "12", "30.00"], ["Rolls", "40", "22.00"], ["Sum", "", "59.80"]]
        );
    }

    #[test]
    fn a_cell_of_two_lines_is_one() {
        let s = page(&[
            (10.0, 10.0, "No"),
            (60.0, 10.0, "What it is"),
            (220.0, 10.0, "Costs"),
            (10.0, 30.0, "1"),
            (60.0, 30.0, "A long name that"),
            (220.0, 30.0, "4.50"),
            (60.0, 42.0, "goes on here"),
            (10.0, 62.0, "2"),
            (60.0, 62.0, "Short"),
            (220.0, 62.0, "9.00"),
        ]);
        assert_eq!(
            rows(&s),
            [vec![vec!["No", "What it is", "Costs"], vec!["1", "A long name that goes on here", "4.50"], vec!["2", "Short", "9.00"]]]
        );
    }

    #[test]
    fn text_in_two_columns_and_lists_are_no_tables() {
        let words = "and so the story goes on along the whole of this side of it";
        let two: Vec<(f64, f64, &str)> =
            (0..8).flat_map(|i| [(10.0, 20.0 + 12.0 * f64::from(i), words), (340.0, 20.0 + 12.0 * f64::from(i), words)]).collect();
        assert_eq!(rows(&page(&two)), Vec::<Vec<Vec<String>>>::new());
        let list: Vec<(f64, f64, &str)> =
            (0..6).flat_map(|i| [(10.0, 20.0 + 14.0 * f64::from(i), "\u{2022}"), (40.0, 20.0 + 14.0 * f64::from(i), "One thing to do")]).collect();
        assert_eq!(rows(&page(&list)), Vec::<Vec<Vec<String>>>::new());
        assert_eq!(rows(&page(&[(10.0, 10.0, "Only"), (100.0, 10.0, "one"), (200.0, 10.0, "line")])), Vec::<Vec<Vec<String>>>::new());
    }

    /// A grid with its corner at 10, 10: columns 100 wide, rows 20 high.
    fn grid(columns: i32, rows: i32) -> Vec<Rule> {
        let (w, h) = (100.0 * f64::from(columns), 20.0 * f64::from(rows));
        let across = (0..=rows).map(|r| Rule::Across { y: 10.0 + 20.0 * f64::from(r), x0: 10.0, x1: 10.0 + w });
        let down = (0..=columns).map(|c| Rule::Down { x: 10.0 + 100.0 * f64::from(c), y0: 10.0, y1: 10.0 + h });
        across.chain(down).collect()
    }

    #[test]
    fn drawn_cells_hold_what_is_in_them() {
        // The words of the first cell touch those of the second, and only the line parts them.
        let mut s = page(&[(15.0, 25.0, "Name of the guest."), (111.0, 25.0, "Seat"), (15.0, 45.0, "Ada"), (111.0, 45.0, "7")]);
        s.rules = grid(2, 2);
        assert_eq!(rows(&s), [vec![vec!["Name of the guest.", "Seat"], vec!["Ada", "7"]]]);
        // Names over the drawn cells and a sum under them belong to it; a sentence does not.
        let mut open = s.clone();
        for (x, y, t) in [(15.0, 5.0, "Guest"), (111.0, 5.0, "Place"), (15.0, 65.0, "All"), (111.0, 65.0, "1"), (15.0, 95.0, "See you there")] {
            put(&mut open, x, y, t);
        }
        assert_eq!(rows(&open), [vec![vec!["Guest", "Place"], vec!["Name of the guest.", "Seat"], vec!["Ada", "7"], vec!["All", "1"]]]);
        // A box round everything is no table, nor are cells with nothing in them.
        s.rules = grid(1, 1);
        assert!(rows(&s).is_empty());
        let empty = Sheet { rules: grid(3, 3), ..Sheet::default() };
        assert!(rows(&empty).is_empty());
    }

    #[test]
    fn a_table_goes_on_over_the_page() {
        let head = [(10.0, 20.0, "Day"), (100.0, 20.0, "Sold")];
        let rows_of = |from: i32| {
            (0..4).flat_map(move |i| {
                [(10.0, 35.0 + 15.0 * f64::from(i), format!("{}", from + i)), (100.0, 35.0 + 15.0 * f64::from(i), format!("{}", 100 * (from + i)))]
            })
        };
        let page_of = |from: i32| {
            let mut s = page(&head);
            rows_of(from).for_each(|(x, y, t)| put(&mut s, x, y, &t));
            s
        };
        let all = over_pages(&[page_of(1), page_of(5), page(&[(10.0, 20.0, "The end")])]);
        assert_eq!(all.len(), 1);
        let (first, last, t) = &all[0];
        assert_eq!((*first, *last, t.rows.len()), (1, 2, 9));
        assert_eq!((t.rows[0][0].as_str(), t.rows[8][1].as_str()), ("Day", "800"));
    }
}
