//! Merging, as mail merge in a word processor: a card is the pattern, its words hold places like
//! `{{First name}}`, and every row of a table fills them in its own copy. (Crew module: Qwen from Gordon's
//! contract, tests by Gordon and Kimi; landed 2026-12-28 after review.) The letters and numbers in the
//! comments below are the contract's rules.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// A run of literal text, with escapes already resolved.
    Words(String),
    /// A valid place: `{{name}}` or `{{name|otherwise}}`.
    Place {
        /// The place name, trimmed, in its original case.
        name: String,
        /// The text after the first `|`, trimmed at its ends; `None` if no `|`.
        otherwise: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Filled {
    /// The merged text, with left-out lines removed.
    pub text: String,
    /// Places with no matching column and no fallback, in report order.
    pub missing: Vec<String>,
    /// Places with a column but a blank or short-row cell and no fallback.
    pub empty: Vec<String>,
}

/// Split `text` into word and place pieces, scanning left to right (A1-A4).
pub fn pieces(text: &str) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut words = String::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 2 < bytes.len() && bytes[i + 1] == b'{' && bytes[i + 2] == b'{' {
            // A3: the backslash is consumed with the braces and emits `{{`.
            words.push_str("{{");
            i += 3;
        } else if bytes[i] == b'{' && i + 1 < bytes.len() && bytes[i + 1] == b'{' {
            let rest = &text[i + 2..];
            match rest.find("}}") {
                Some(off) => match parse_place(&rest[..off]) {
                    Some((name, otherwise)) => {
                        push_words(&mut out, &mut words);
                        out.push(Piece::Place { name, otherwise });
                        i += 2 + off + 2;
                    }
                    None => {
                        // A2: invalid candidate; the braces stay as words.
                        words.push_str("{{");
                        i += 2;
                    }
                },
                None => {
                    // A2: no closing `}}`; the braces stay as words.
                    words.push_str("{{");
                    i += 2;
                }
            }
        } else {
            let len = utf8_len(bytes[i]);
            words.push_str(&text[i..i + len]);
            i += len;
        }
    }
    push_words(&mut out, &mut words);
    out
}

/// A1/A2: split a candidate interior into `(name, otherwise)`, or `None` if
/// the candidate is not a valid place.
fn parse_place(interior: &str) -> Option<(String, Option<String>)> {
    // A2: a newline, an inner `{{`, or an empty trimmed name is invalid.
    if interior.contains('\n') || interior.contains("{{") {
        return None;
    }
    let (name_part, otherwise_part) = match interior.find('|') {
        Some(p) => (&interior[..p], Some(&interior[p + 1..])),
        None => (interior, None),
    };
    let name = name_part.trim();
    if name.is_empty() {
        return None;
    }
    let otherwise = otherwise_part.map(|s| s.trim().to_string());
    Some((name.to_string(), otherwise))
}

/// A4: flush the accumulated literal text as one non-empty Words piece.
fn push_words(out: &mut Vec<Piece>, words: &mut String) {
    if !words.is_empty() {
        out.push(Piece::Words(std::mem::take(words)));
    }
}

/// Byte length of the UTF-8 character starting at a known boundary byte.
fn utf8_len(b: u8) -> usize {
    if b < 0x80 {
        1
    } else if b < 0xE0 {
        2
    } else if b < 0xF0 {
        3
    } else {
        4
    }
}

/// A5: lowercase, split on runs of whitespace/`_`/`-`, rejoin with one space.
fn norm(s: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in s.to_lowercase().chars() {
        if ch.is_whitespace() || ch == '_' || ch == '-' {
            if !cur.is_empty() {
                parts.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts.join(" ")
}

/// A5: true exactly when both names normalize to the same non-empty string.
pub fn same_name(a: &str, b: &str) -> bool {
    let na = norm(a);
    let nb = norm(b);
    !na.is_empty() && na == nb
}

/// A6: the place names used across `texts`, first spelling, first-seen order.
pub fn places(texts: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for text in texts {
        for piece in pieces(text) {
            if let Piece::Place { name, .. } = piece
                && !out.iter().any(|n| same_name(n, &name))
            {
                out.push(name);
            }
        }
    }
    out
}

/// A9: append `name` unless a same_name entry was already reported.
fn push_report(list: &mut Vec<String>, name: &str) {
    if !list.iter().any(|n| same_name(n, name)) {
        list.push(name.to_string());
    }
}

/// A7-A12: fill `text` with one table row and report missing/blank places.
pub fn fill(text: &str, columns: &[&str], row: &[&str]) -> Filled {
    let mut missing: Vec<String> = Vec::new();
    let mut empty: Vec<String> = Vec::new();

    // A10: split at '\n'; a '\r' right before the '\n' belongs to the break.
    let segments: Vec<&str> = text.split('\n').collect();
    let n = segments.len();

    struct Line {
        rendered: String,
        break_str: &'static str,
        kept: bool,
    }
    let mut lines: Vec<Line> = Vec::with_capacity(n);

    for (idx, &seg) in segments.iter().enumerate() {
        let (content, break_str) = match seg.strip_suffix('\r') {
            _ if idx + 1 == n => (seg, ""),
            Some(line) => (line, "\r\n"),
            None => (seg, "\n"),
        };

        let mut rendered = String::new();
        let mut has_place = false;
        let mut all_wrote_empty = true;
        let mut words_blank = true;

        for piece in pieces(content) {
            match piece {
                Piece::Words(w) => {
                    rendered.push_str(&w);
                    if !w.chars().all(char::is_whitespace) {
                        words_blank = false;
                    }
                }
                Piece::Place { name, otherwise } => {
                    has_place = true;
                    // A7: the first column whose name matches the place.
                    let col = columns.iter().position(|c| same_name(c, &name));
                    let value: &str = match col {
                        Some(i) if i < row.len() => row[i].trim(),
                        _ => "",
                    };
                    let written: &str = if !value.is_empty() {
                        value
                    } else if let Some(s) = &otherwise {
                        // A8: a fallback is written as-is and never reported.
                        s
                    } else {
                        if col.is_none() {
                            push_report(&mut missing, &name);
                        } else {
                            push_report(&mut empty, &name);
                        }
                        ""
                    };
                    if !written.is_empty() {
                        all_wrote_empty = false;
                    }
                    rendered.push_str(written);
                }
            }
        }

        // A10: left out only when it has places, all wrote "", and its words
        // are all whitespace (or there are none).
        let kept = !(has_place && all_wrote_empty && words_blank);
        lines.push(Line { rendered, break_str, kept });
    }

    // A11: keep the kept lines in order; a kept line keeps its original break
    // only when another kept line follows it.
    let kept_count = lines.iter().filter(|l| l.kept).count();
    let mut out = String::new();
    let mut seen = 0usize;
    for line in &lines {
        if !line.kept {
            continue;
        }
        out.push_str(&line.rendered);
        seen += 1;
        if seen < kept_count {
            out.push_str(line.break_str);
        }
    }

    Filled { text: out, missing, empty }
}

#[cfg(test)]
mod tests {
    use super::{Piece, pieces};

    /// The Crew's tests let a scan past the end of such a text by.
    #[test]
    fn a_text_may_end_in_the_middle_of_a_brace() {
        for text in ["a\\{", "\\", "{", "a{", "\\{{", "{{"] {
            let words = text.replace("\\{{", "{{");
            assert_eq!(pieces(text), [Piece::Words(words)], "{text}");
        }
    }
}
