//! The search in the logic list: a word or two is typed, and what a rule can do that fits comes first,
//! in spite of one slip of the finger. (Crew module: Hoss from Gordon's contract, tests by Gordon and
//! Deepak; landed 2026-12-28 after review, with the marks and the rules written shorter.)

/// Something that can be found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// What it is called.
    pub name: String,
    /// The group it is listed in.
    pub group: String,
    /// Other words people use for it.
    pub also: Vec<String>,
}

/// An entry that fits what was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// Its place in the list searched.
    pub index: usize,
    /// How well it fits: the lower the better.
    pub score: u32,
    /// The letters of its name that match, as byte ranges: in order, apart, never inside a character.
    pub marks: Vec<(usize, usize)>,
}

/// What [`fit`] gives for a word that does not fit.
pub const NO_FIT: u32 = 1000;

/// The words of `text` in small letters, each with where it starts (bytes).
pub fn words(text: &str) -> Vec<(usize, String)> {
    let mut all = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
        match (start, c.is_alphanumeric()) {
            (None, true) => start = Some(i),
            (Some(from), false) => {
                all.push((from, text[from..i].to_lowercase()));
                start = None;
            }
            _ => {}
        }
    }
    all
}

/// Whether `b` is `a` with exactly one slip: a letter changed, added or left out, or two neighbours
/// swapped.
pub fn one_slip(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (long, short) = if a.len() >= b.len() { (&a, &b) } else { (&b, &a) };
    let Some(at) = (0..long.len()).find(|i| short.get(*i) != Some(&long[*i])) else { return false };
    match long.len() - short.len() {
        0 => {
            let swapped = at + 1 < a.len() && a[at] == b[at + 1] && a[at + 1] == b[at] && a[at + 2..] == b[at + 2..];
            swapped || a[at + 1..] == b[at + 1..]
        }
        1 => long[at + 1..] == short[at..],
        _ => false,
    }
}

/// Whether `typed`, of four letters or more, is one slip away from `word` or from its beginning.
fn nearly(typed: &str, word: &str) -> bool {
    let n = typed.chars().count();
    let begins = |n: usize| {
        let begin: String = word.chars().take(n).collect();
        begin.chars().count() == n && one_slip(typed, &begin)
    };
    n >= 4 && (one_slip(typed, word) || (n - 1..=n + 1).any(begins))
}

/// Some words of an entry, and what one of them has to be like.
type Rule<'a> = (&'a [(usize, String)], &'a dyn Fn(&str) -> bool);

/// How well one word, typed in small letters, fits `entry`: the number of the first rule that holds,
/// from 0 (a word of its name) to 7 (a slip in one of its other words), or [`NO_FIT`].
pub fn fit(typed: &str, entry: &Entry) -> u32 {
    let (name, group) = (words(&entry.name), words(&entry.group));
    let also: Vec<_> = entry.also.iter().flat_map(|s| words(s)).collect();
    let is = |w: &str| w == typed;
    let begins = |w: &str| w.starts_with(typed);
    let has = |w: &str| w.contains(typed);
    let slip = |w: &str| nearly(typed, w);
    let rules: [Rule<'_>; 8] =
        [(&name, &is), (&name, &begins), (&also, &is), (&also, &begins), (&name, &has), (&group, &begins), (&name, &slip), (&also, &slip)];
    rules.iter().zip(0..).find(|((list, holds), _)| list.iter().any(|(_, w)| holds(w))).map_or(NO_FIT, |(_, rule)| rule)
}

/// The letters of `name` that made `typed` fit by `rule`, in the first word it holds for; none for the
/// rules that are not about letters of the name.
fn mark(name: &str, typed: &str, rule: u32) -> Option<(usize, usize)> {
    let (start, word, at) = words(name).into_iter().find_map(|(start, w)| {
        let at = match rule {
            0 => (w == typed).then_some(0),
            1 => w.starts_with(typed).then_some(0),
            4 => w.find(typed),
            _ => None,
        };
        at.map(|at| (start, w, at))
    })?;
    let end = name[start..].find(|c: char| !c.is_alphanumeric()).map_or(name.len(), |n| start + n);
    let (from, to) = (start + at, start + at + typed.len());
    // A letter can take more or fewer bytes in small letters: then the places are not the same in both.
    let same = word.len() == end - start && name.is_char_boundary(from) && name.is_char_boundary(to);
    Some(if same { (from, to) } else { (start, end) })
}

/// `marks` in order, those that touch or overlap made one.
fn joined(mut marks: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    marks.sort_unstable();
    let mut all: Vec<(usize, usize)> = Vec::new();
    for (from, to) in marks {
        match all.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => all.push((from, to)),
        }
    }
    all
}

/// The entries that every typed word fits, the best first; all of them, in their order, when nothing
/// is typed.
pub fn find(entries: &[Entry], typed: &str) -> Vec<Hit> {
    let typed_words = words(typed);
    let hit = |(index, entry): (usize, &Entry)| {
        let fits: Vec<u32> = typed_words.iter().map(|(_, t)| fit(t, entry)).collect();
        let marks = typed_words.iter().zip(&fits).filter_map(|((_, t), rule)| mark(&entry.name, t, *rule)).collect();
        (!fits.contains(&NO_FIT)).then(|| Hit { index, score: fits.iter().sum(), marks: joined(marks) })
    };
    let mut hits: Vec<Hit> = entries.iter().enumerate().filter_map(hit).collect();
    if !typed_words.is_empty() {
        let whole = typed.trim().to_lowercase();
        hits.sort_by_cached_key(|h| {
            let name = &entries[h.index].name;
            (h.score, !name.to_lowercase().starts_with(&whole), name.chars().count(), h.index)
        });
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::{Entry, find, one_slip};

    /// Two that the Crew's tests let by: letters that differ on both sides are no swap; and a letter
    /// whose small form is longer beside one whose small form is shorter, which leaves the word as long
    /// as it was and the places in it not.
    #[test]
    fn a_swap_is_both_ways_and_no_mark_cuts_a_letter() {
        assert!(one_slip("abc", "bac") && !one_slip("abc", "bxc") && !one_slip("abc", "xac"));
        let name = "\u{23A}\u{130}\u{212A}";
        assert_eq!(name.len(), name.to_lowercase().len());
        let entries = [Entry { name: name.into(), group: String::new(), also: Vec::new() }];
        for typed in ["\u{2C65}", "i\u{307}", "k", "\u{2C65}i\u{307}"] {
            let hits = find(&entries, typed);
            assert_eq!(hits.len(), 1, "{typed}");
            for (from, to) in &hits[0].marks {
                assert!(name.get(*from..*to).is_some(), "{typed}: {from}..{to}");
            }
        }
    }
}
