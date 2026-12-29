//! The tokenizer of HyperSpace's HyperTalk-style scripts: tokens with byte spans and lines, so the
//! parser can hand an expression's exact source to the formula evaluator.
//!
//! Crew module `script_lex` (wave 2, 2026-12-14): contract, reference and hidden tests by Gordon
//! as the PA (`tests/script_lex.rs`); written by Deepak from the contract alone, first attempt, 2
//! requests (Qwen's earlier try hit the provider's timeout); Kimi's tests in
//! `tests/script_lex_crew.rs`. Mutation run: 10 of 12 killed; both survivors are equivalent (a
//! `\r\n` check that only matters at the very end of the source, and a step past a character the
//! guard already proved is a digit). It replaced the stand-in Claude wrote to the same API.

/// Maximum accepted source length in UTF-8 bytes (rule A1).
pub const MAX_LEN: usize = 100_000;

/// One lexical token.
#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    /// A word: ASCII letter or `_`, then ASCII letters, digits and `_` (rule A7).
    Word(String),
    /// A number literal, already parsed (rule A8).
    Number(f64),
    /// A double-quoted text literal; the payload excludes the quotes (rule A11).
    Text(String),
    /// An operator, held as written (rule A9).
    Op(String),
    /// A physical line end that closed a line producing at least one token (rule A4).
    Newline,
}

/// A token plus its byte span and 1-based physical line (rule A2).
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    /// Byte offset of the first byte of the token.
    pub start: usize,
    /// Byte offset one past the last byte of the token.
    pub end: usize,
    /// 1-based physical line the token starts on.
    pub line: usize,
    /// The token itself.
    pub tok: Tok,
}

/// The first error found while lexing (rule A12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexError {
    /// 1-based physical line `at` is on.
    pub line: usize,
    /// Byte offset of the offending character or token start.
    pub at: usize,
    /// Human-readable message, spelled as the contract writes it.
    pub message: String,
}

/// Length of the two-character operator starting at `i`, else of the one-character
/// operator there, else `None` (rule A9).
fn operator_len(bytes: &[u8], i: usize) -> Option<usize> {
    let b = bytes[i];
    if i + 1 < bytes.len() {
        let c = bytes[i + 1];
        let two = (b == b'<' && (c == b'=' || c == b'>')) || (b == b'>' && c == b'=') || (b == b'!' && c == b'=');
        if two {
            return Some(2);
        }
    }
    match b {
        b'+' | b'-' | b'*' | b'/' | b'^' | b'&' | b'=' | b'<' | b'>' | b'(' | b')' | b',' | b':' => Some(1),
        _ => None,
    }
}

/// If a continuation marker ends at `j`, returns the index to resume at and whether a
/// line end was consumed (rule A6).
fn continuation_end(bytes: &[u8], mut j: usize) -> Option<(usize, bool)> {
    let len = bytes.len();
    while j < len && (bytes[j] == b' ' || bytes[j] == b'\t') {
        j += 1;
    }
    if j + 1 < len && bytes[j] == b'-' && bytes[j + 1] == b'-' {
        while j < len && bytes[j] != b'\n' && bytes[j] != b'\r' {
            j += 1;
        }
    }
    if j >= len {
        Some((len, false))
    } else if bytes[j] == b'\n' {
        Some((j + 1, true))
    } else if bytes[j] == b'\r' {
        if j + 1 < len && bytes[j + 1] == b'\n' { Some((j + 2, true)) } else { Some((j + 1, true)) }
    } else {
        None
    }
}

/// Tokenizes a whole event script, or reports the first error in source order.
pub fn lex(source: &str) -> Result<Vec<Token>, LexError> {
    if source.len() > MAX_LEN {
        return Err(LexError { line: 1, at: 0, message: "script too long".to_string() });
    }
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut tokens: Vec<Token> = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut line_has_token = false;

    while i < len {
        let b = bytes[i];

        // A4: physical line end.
        if b == b'\n' || b == b'\r' {
            let end = if b == b'\r' && i + 1 < len && bytes[i + 1] == b'\n' { i + 2 } else { i + 1 };
            if line_has_token {
                tokens.push(Token { tok: Tok::Newline, start: i, end, line });
            }
            i = end;
            line += 1;
            line_has_token = false;
            continue;
        }

        // A3: spaces and tabs.
        if b == b' ' || b == b'\t' {
            i += 1;
            continue;
        }

        // A5: comment.
        if b == b'-' && i + 1 < len && bytes[i + 1] == b'-' {
            while i < len && bytes[i] != b'\n' && bytes[i] != b'\r' {
                i += 1;
            }
            continue;
        }

        // A6: line continuation.
        if b == b'\\' || (b == 0xC2 && i + 1 < len && bytes[i + 1] == 0xAC) {
            let marker_len = if b == b'\\' { 1 } else { 2 };
            if let Some((next, consumed_line_end)) = continuation_end(bytes, i + marker_len) {
                i = next;
                if consumed_line_end {
                    line += 1;
                    line_has_token = false;
                }
                continue;
            }
            // Not a continuation: falls through to A10.
        }

        // A11: text literal.
        if b == b'"' {
            let mut k = i + 1;
            let mut closed = false;
            while k < len {
                let c = bytes[k];
                if c == b'"' {
                    closed = true;
                    break;
                }
                if c == b'\n' || c == b'\r' {
                    break;
                }
                k += 1;
            }
            if !closed {
                return Err(LexError { line, at: i, message: "unterminated string".to_string() });
            }
            tokens.push(Token { tok: Tok::Text(source[i + 1..k].to_string()), start: i, end: k + 1, line });
            i = k + 1;
            line_has_token = true;
            continue;
        }

        // A8: number.
        if b.is_ascii_digit() || (b == b'.' && i + 1 < len && bytes[i + 1].is_ascii_digit()) {
            let start = i;
            let mut j = i;
            if bytes[j] == b'.' {
                j += 1;
                while j < len && bytes[j].is_ascii_digit() {
                    j += 1;
                }
            } else {
                while j < len && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j + 1 < len && bytes[j] == b'.' && bytes[j + 1].is_ascii_digit() {
                    j += 1;
                    while j < len && bytes[j].is_ascii_digit() {
                        j += 1;
                    }
                }
            }
            let bad = if j < len {
                let c = bytes[j];
                c.is_ascii_alphabetic() || c == b'_' || (c == b'.' && j + 1 < len && bytes[j + 1].is_ascii_digit())
            } else {
                false
            };
            if bad {
                let mut e = start;
                while e < len && (bytes[e].is_ascii_alphanumeric() || bytes[e] == b'_' || bytes[e] == b'.') {
                    e += 1;
                }
                return Err(LexError { line, at: start, message: format!("bad number: {}", &source[start..e]) });
            }
            let text = &source[start..j];
            let value = text.parse::<f64>().unwrap_or(0.0);
            tokens.push(Token { tok: Tok::Number(value), start, end: j, line });
            i = j;
            line_has_token = true;
            continue;
        }

        // A7: word.
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            let mut j = i;
            while j < len && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            tokens.push(Token { tok: Tok::Word(source[start..j].to_string()), start, end: j, line });
            i = j;
            line_has_token = true;
            continue;
        }

        // A9: operator.
        if let Some(op_len) = operator_len(bytes, i) {
            let end = i + op_len;
            tokens.push(Token { tok: Tok::Op(source[i..end].to_string()), start: i, end, line });
            i = end;
            line_has_token = true;
            continue;
        }

        // A10: anything else, one whole character.
        let ch = source[i..].chars().next().unwrap_or('\u{fffd}');
        return Err(LexError { line, at: i, message: format!("unexpected character: {}", ch) });
    }

    // A4: end-of-source newline for a last line that produced a token.
    if line_has_token {
        tokens.push(Token { tok: Tok::Newline, start: len, end: len, line });
    }
    Ok(tokens)
}
