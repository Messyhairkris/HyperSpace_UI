//! HyperSpace's offline plain-English Logic Card parser (v1).
//!
//! Crew module, with keys, timers, the stack's own messages, Send, Wait and Move added beside it
//! ([`more_triggers`], [`more_actions`]): those are tried only where the Crew's grammar finds
//! nothing, so each sentence it understood still means the same.

use crate::message::{KEYS, is_key, key_name};

/// The possible cards to navigate to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Card {
    Next,
    Previous,
    First,
    Last,
    Named(String),
}

/// The actions that a rule can perform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    GoTo(Card),
    Set {
        object: String,
        property: String,
        value: String,
    },
    Show(String),
    Hide(String),
    PlaySound(String),
    Beep,
    /// Send a message of the stack's own, to one object or (`None`) to everyone on the card.
    Send {
        message: String,
        to: Option<String>,
    },
    /// Wait this many seconds before what follows.
    Wait(String),
    /// Say this in a dialog; `= the errorMessage` for "what went wrong".
    Say(String),
}

/// A parsed rule: an event, an optional object name, and a list of actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub event: String,
    pub object: Option<String>,
    pub actions: Vec<Act>,
}

/// What a key or timer rule needs beside its event.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct When {
    /// For `keyDown` and `keyUp`: the key, as [`KEYS`] names it; empty for any.
    pub key: String,
    /// For `timer`: every this many seconds.
    pub every: f64,
}

/// Information about why parsing failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotUnderstood {
    pub at: usize,
    pub message: String,
}

#[derive(Clone)]
struct Token {
    text: String,
    start: usize,
    end: usize, // exclusive
}

#[derive(Clone)]
struct Trigger {
    event: String,
    object: Option<String>,
    end_idx: usize, // token index of last token belonging to trigger
}

const KIND_WORDS: &[&str] = &["button", "field", "checkbox", "slider", "image"];

fn ci_eq(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn unquoted(t: &Token) -> &str {
    t.text.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(&t.text)
}

/// The words of `tokens` with single spaces, without quotes.
fn phrase(tokens: &[Token]) -> String {
    tokens.iter().map(unquoted).collect::<Vec<_>>().join(" ")
}

fn is(t: Option<&Token>, words: &[&str]) -> bool {
    t.is_some_and(|t| words.iter().any(|w| ci_eq(&t.text, w)))
}

/// `2`, `0.5`, `two`, `a`: a number above 0.
fn number(t: &Token) -> Option<f64> {
    const WORDS: [&str; 10] = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
    if is(Some(t), &["a", "an"]) {
        return Some(1.0);
    }
    let word = WORDS.iter().position(|w| ci_eq(w, &t.text)).map(|i| i as f64 + 1.0);
    word.or_else(|| t.text.parse().ok()).filter(|n: &f64| n.is_finite() && *n > 0.0)
}

/// `[n] second(s)|minute(s)|hour(s)` filling all of `tokens`, in seconds.
fn time(tokens: &[Token]) -> Option<f64> {
    let (n, unit) = match tokens {
        [unit] => (1.0, unit),
        [n, unit] => (number(n)?, unit),
        _ => return None,
    };
    let one = match unit.text.to_ascii_lowercase().as_str() {
        "second" | "seconds" => 1.0,
        "minute" | "minutes" => 60.0,
        "hour" | "hours" => 3600.0,
        _ => return None,
    };
    Some(n * one)
}

/// The key a phrase names: `Some("")` for any key, as [`KEYS`] writes it otherwise.
fn key_in(tokens: &[Token]) -> Option<String> {
    let said = phrase(tokens);
    if ["a key", "any key"].iter().any(|any| ci_eq(any, &said)) {
        return Some(String::new());
    }
    let name = key_name(&said);
    KEYS.iter().find(|k| is_key(&said) && ci_eq(k, &name)).map(|k| (*k).to_string())
}

/// The triggers added to the Crew's: `when the Space key is pressed` (or `released`), `when I press
/// Space`, `every 5 seconds`, `when I hear "Ball kicked"`, `when something goes wrong`.
fn more_triggers(tokens: &[Token]) -> Option<(Trigger, When)> {
    let end = tokens.iter().position(|t| is(Some(t), &[",", "then"])).unwrap_or(tokens.len());
    let told = &tokens[..end];
    let found = |event: &str, when: When| Some((Trigger { event: event.to_string(), object: None, end_idx: end.saturating_sub(1) }, when));
    let from = usize::from(is(told.first(), &["on"]));
    if is(told.get(from), &["every"]) {
        return found("timer", When { every: time(&told[from + 1..])?, ..When::default() });
    }
    if !is(told.first(), &["when", "whenever"]) {
        return None;
    }
    let wrong = phrase(&told[1..]).to_ascii_lowercase();
    if matches!(
        wrong.as_str(),
        "something fails"
            | "anything fails"
            | "something goes wrong"
            | "anything goes wrong"
            | "an error happens"
            | "an error occurs"
            | "there is an error"
    ) {
        return found("error", When::default());
    }
    if is(told.get(1), &["i"]) {
        let rest = told.get(3..)?;
        if is(told.get(2), &["hear", "receive"]) {
            let the = usize::from(is(rest.first(), &["the"]) && is(rest.get(1), &["message"]));
            let message = usize::from(is(rest.get(the), &["message"]) && rest.len() > the + 1);
            let name = phrase(&rest[the + message..]);
            return if name.trim().is_empty() { None } else { found(name.trim(), When::default()) };
        }
        // `when I press Ctrl+Alt+N`, wherever that is.
        if is(told.get(2), &["press", "hit"])
            && let Ok(shortcut) = crate::shortcut::Shortcut::parse(&phrase(rest))
        {
            return found("shortcut", When { key: shortcut.to_string(), ..When::default() });
        }
        let event = if is(told.get(2), &["press", "hit"]) {
            "keyDown"
        } else if is(told.get(2), &["release"]) {
            "keyUp"
        } else {
            return None;
        };
        return found(event, When { key: key_in(rest)?, ..When::default() });
    }
    // `is pressed` about a key, not an object: it says key, arrow or bar.
    let (last, before) = told.split_last()?;
    let event = if is(Some(last), &["pressed"]) { "keyDown" } else { "keyUp" };
    let (verb, which) = before.split_last()?;
    let which = which.get(1..)?;
    if is(Some(last), &["pressed", "released"]) && is(Some(verb), &["is"]) && which.iter().any(|t| is(Some(t), &["key", "arrow", "bar"])) {
        return found(event, When { key: key_in(which)?, ..When::default() });
    }
    None
}

/// `[the] <name> [kind]` filling all of `tokens`: the name, without quotes.
fn object_in(tokens: &[Token]) -> Option<String> {
    let rest = if is(tokens.first(), &["the"]) { &tokens[1..] } else { tokens };
    match rest {
        [name] => Some(unquoted(name).to_string()),
        [name, kind] if is(Some(kind), KIND_WORDS) => Some(unquoted(name).to_string()),
        _ => None,
    }
}

/// A number as a person would write it: `2`, `0.5`.
fn plain(n: f64) -> String {
    format!("{n}")
}

/// The actions added to the Crew's: `send "Ball kicked" [to the Cat]`, `broadcast "Ball kicked"`,
/// `wait 2 seconds`, `move the Boat right by 10`, `say "Sorry"`, `say what went wrong`.
fn more_actions(slice: &[Token]) -> Option<Act> {
    let (verb, rest) = slice.split_first()?;
    if is(Some(verb), &["say", "show"]) && ci_eq(&phrase(rest), "what went wrong") {
        return Some(Act::Say("= the errorMessage".into()));
    }
    if is(Some(verb), &["say"]) {
        let words = phrase(rest).trim().to_string();
        return (!words.is_empty()).then_some(Act::Say(words));
    }
    if is(Some(verb), &["wait"]) {
        let rest = if is(rest.first(), &["for"]) { &rest[1..] } else { rest };
        return time(rest).filter(|_| !rest.is_empty()).map(|n| Act::Wait(plain(n)));
    }
    if is(Some(verb), &["send", "broadcast"]) {
        let the = usize::from(is(rest.first(), &["the"]) && is(rest.get(1), &["message"]));
        let rest = &rest[the..];
        let rest = if is(rest.first(), &["message"]) && rest.len() > 1 { &rest[1..] } else { rest };
        let to = rest.iter().rposition(|t| is(Some(t), &["to"]));
        let (name, who) = to.map_or((rest, None), |k| (&rest[..k], Some(&rest[k + 1..])));
        let message = phrase(name).trim().to_string();
        if message.is_empty() {
            return None;
        }
        let to = match who {
            None => None,
            Some([all]) if is(Some(all), &["everyone", "everybody", "all"]) => None,
            Some(who) => Some(object_in(who)?),
        };
        return Some(Act::Send { message, to });
    }
    if is(Some(verb), &["move"]) {
        let at = rest.iter().rposition(|t| is(Some(t), &["left", "right", "up", "down"]))?;
        let name = object_in(&rest[..at])?;
        let mut by = &rest[at + 1..];
        if is(by.first(), &["by"]) {
            by = &by[1..];
        }
        if is(by.last(), &["pixels", "points", "units"]) {
            by = &by[..by.len() - 1];
        }
        let [by] = by else { return None };
        let (property, sign) = match rest[at].text.to_ascii_lowercase().as_str() {
            "left" => ("left", "-"),
            "right" => ("left", "+"),
            "up" => ("top", "-"),
            _ => ("top", "+"),
        };
        let of = if ci_eq(&name, "me") { "me".to_string() } else { format!("widget \"{name}\"") };
        let value = format!("= the {property} of {of} {sign} {}", plain(number(by)?));
        return Some(Act::Set { object: name, property: property.into(), value });
    }
    None
}

/// Parse a sentence into a `Rule` or a `NotUnderstood`. [`parse_when`] also gives the key or the
/// time a key or timer rule needs.
pub fn parse(sentence: &str) -> Result<Rule, NotUnderstood> {
    parse_when(sentence).map(|(rule, _)| rule)
}

/// [`parse`], with what the event needs beside its name.
pub fn parse_when(sentence: &str) -> Result<(Rule, When), NotUnderstood> {
    // Trim trailing whitespace, then drop a single final '.' or '!' if present.
    let trimmed_end = sentence.trim_end_matches([' ', '\t', '\n', '\r']);
    let (kept_text, kept_len) = if let Some(last) = trimmed_end.chars().last() {
        if last == '.' || last == '!' {
            let byte_len = trimmed_end.len() - last.len_utf8();
            (&trimmed_end[..byte_len], byte_len)
        } else {
            (trimmed_end, trimmed_end.len())
        }
    } else {
        ("", 0)
    };

    // ---------- Error E1: empty ----------
    if kept_text.trim().is_empty() {
        return Err(NotUnderstood { at: 0, message: "nothing to understand".to_string() });
    }

    // ---------- Error E2: unclosed quote ----------
    // Scan the original sentence for an opening quote without a closing one.
    let mut quote_pos: Option<usize> = None;
    let mut i = 0;
    while i < sentence.len() {
        let b = sentence.as_bytes()[i];
        if b == b'"' {
            if quote_pos.is_some() {
                // closing quote found
                quote_pos = None;
            } else {
                // opening quote
                quote_pos = Some(i);
            }
        }
        i += 1;
    }
    if let Some(pos) = quote_pos {
        return Err(NotUnderstood { at: pos, message: "unclosed quote".to_string() });
    }

    // ---------- Tokenisation ----------
    let mut tokens: Vec<Token> = Vec::new();
    let mut idx = 0usize;
    let bytes = kept_text.as_bytes();
    while idx < kept_len {
        // skip whitespace
        while idx < kept_len && (bytes[idx] == b' ' || bytes[idx] == b'\t' || bytes[idx] == b'\n' || bytes[idx] == b'\r') {
            idx += 1;
        }
        if idx >= kept_len {
            break;
        }
        let start = idx;
        let ch = bytes[idx] as char;
        if ch == ',' {
            // comma token
            tokens.push(Token { text: ",".to_string(), start, end: idx + 1 });
            idx += 1;
            continue;
        }
        if ch == '"' {
            // quoted token
            idx += 1; // skip opening quote
            while idx < kept_len && bytes[idx] != b'"' {
                idx += 1;
            }
            // idx now points at closing quote or end (but unclosed handled earlier)
            let end = if idx < kept_len { idx + 1 } else { idx };
            let raw = &sentence[start..end]; // include quotes from original sentence
            tokens.push(Token { text: raw.to_string(), start, end });
            idx = end;
            continue;
        }
        // regular word token (run of non-whitespace, non-comma, non-quote)
        while idx < kept_len
            && !(bytes[idx] == b' ' || bytes[idx] == b'\t' || bytes[idx] == b'\n' || bytes[idx] == b'\r' || bytes[idx] == b',' || bytes[idx] == b'"')
        {
            idx += 1;
        }
        let end = idx;
        let raw = &sentence[start..end];
        tokens.push(Token { text: raw.to_string(), start, end });
    }

    // ---------- Trigger parsing ----------
    fn match_trigger(tokens: &[Token]) -> Option<Trigger> {
        // Helper to compare a slice of tokens to a list of words (case-insensitive)
        fn slice_eq(tokens: &[Token], words: &[&str]) -> bool {
            if tokens.len() != words.len() {
                return false;
            }
            tokens.iter().zip(words).all(|(t, w)| ci_eq(&t.text, w))
        }

        // T1 - tick
        let t1_patterns = [&["every", "tick"][..], &["every", "frame"][..], &["on", "every", "tick"][..], &["on", "every", "frame"][..]];
        for pat in &t1_patterns {
            if tokens.len() >= pat.len() && slice_eq(&tokens[0..pat.len()], pat) {
                return Some(Trigger { event: "tick".into(), object: None, end_idx: pat.len() - 1 });
            }
        }

        // T2 - openCard
        let t2_patterns =
            [&["when", "the", "card", "opens"][..], &["when", "the", "card", "is", "opened"][..], &["when", "the", "card", "appears"][..]];
        for pat in &t2_patterns {
            if tokens.len() >= pat.len() && slice_eq(&tokens[0..pat.len()], pat) {
                return Some(Trigger { event: "openCard".into(), object: None, end_idx: pat.len() - 1 });
            }
        }

        // T3 - closeCard
        let t3_patterns = [&["when", "the", "card", "closes"][..], &["when", "the", "card", "is", "closed"][..]];
        for pat in &t3_patterns {
            if tokens.len() >= pat.len() && slice_eq(&tokens[0..pat.len()], pat) {
                return Some(Trigger { event: "closeCard".into(), object: None, end_idx: pat.len() - 1 });
            }
        }

        // T4 - change
        // when [the] <name> [kind] changes
        if tokens.len() >= 3 && ci_eq(&tokens[0].text, "when") {
            let mut idx = 1;
            if ci_eq(&tokens[idx].text, "the") {
                idx += 1;
            }
            if idx >= tokens.len() {
                return None;
            }
            // name token
            let name_tok = &tokens[idx];
            let name = if name_tok.text.starts_with('"') && name_tok.text.ends_with('"') {
                name_tok.text[1..name_tok.text.len() - 1].to_string()
            } else {
                name_tok.text.clone()
            };
            idx += 1;
            // optional kind
            if idx < tokens.len() && KIND_WORDS.iter().any(|k| ci_eq(&tokens[idx].text, k)) {
                // drop kind word
                idx += 1;
            }
            if idx < tokens.len() && ci_eq(&tokens[idx].text, "changes") {
                return Some(Trigger { event: "change".into(), object: Some(name), end_idx: idx });
            }
        }

        // T5 - mouseUp
        // when [the] <name> [kind] is clicked|pressed|tapped
        if tokens.len() >= 4 && ci_eq(&tokens[0].text, "when") {
            let mut idx = 1;
            if ci_eq(&tokens[idx].text, "the") {
                idx += 1;
            }
            if idx >= tokens.len() {
                return None;
            }
            let name_tok = &tokens[idx];
            let name = if name_tok.text.starts_with('"') && name_tok.text.ends_with('"') {
                name_tok.text[1..name_tok.text.len() - 1].to_string()
            } else {
                name_tok.text.clone()
            };
            idx += 1;
            // optional kind
            if idx < tokens.len() && KIND_WORDS.iter().any(|k| ci_eq(&tokens[idx].text, k)) {
                idx += 1;
            }
            if idx + 1 < tokens.len()
                && ci_eq(&tokens[idx].text, "is")
                && (ci_eq(&tokens[idx + 1].text, "clicked") || ci_eq(&tokens[idx + 1].text, "pressed") || ci_eq(&tokens[idx + 1].text, "tapped"))
            {
                return Some(Trigger { event: "mouseUp".into(), object: Some(name), end_idx: idx + 1 });
            }
        }

        None
    }

    let (trigger, when) = match match_trigger(&tokens).map(|t| (t, When::default())).or_else(|| more_triggers(&tokens)) {
        Some(found) => found,
        None => return Err(NotUnderstood { at: 0, message: "expected a trigger such as \"When the Next button is clicked\"".to_string() }),
    };

    // ---------- Separator after trigger ----------
    // The token after trigger.end_idx must be ',' or 'then'.
    let mut sep_idx = trigger.end_idx + 1;
    if sep_idx >= tokens.len() {
        // No token after trigger -> E4
        let after = tokens[trigger.end_idx].end;
        return Err(NotUnderstood { at: after, message: "expected a comma after the trigger".to_string() });
    }

    // Accept ',' possibly followed by 'then'/'and', or a lone 'then'.
    let mut consumed_sep = false;
    if ci_eq(&tokens[sep_idx].text, ",") {
        consumed_sep = true;
        sep_idx += 1;
        // optional 'then' or 'and'
        if sep_idx < tokens.len() && (ci_eq(&tokens[sep_idx].text, "then") || ci_eq(&tokens[sep_idx].text, "and")) {
            sep_idx += 1;
        }
    } else if ci_eq(&tokens[sep_idx].text, "then") {
        consumed_sep = true;
        sep_idx += 1;
    }

    if !consumed_sep {
        let after = tokens[trigger.end_idx].end;
        return Err(NotUnderstood { at: after, message: "expected a comma after the trigger".to_string() });
    }

    // ---------- Split actions ----------
    // Remaining tokens from sep_idx onward, split on separators (',', 'and', 'then')
    let mut actions: Vec<Act> = Vec::new();
    let mut i = sep_idx;
    while i < tokens.len() {
        // skip any leading separators (empty actions are ignored)
        while i < tokens.len() && (ci_eq(&tokens[i].text, ",") || ci_eq(&tokens[i].text, "and") || ci_eq(&tokens[i].text, "then")) {
            i += 1;
        }
        if i >= tokens.len() {
            break;
        }
        // start of an action
        let start = i;
        while i < tokens.len() && !(ci_eq(&tokens[i].text, ",") || ci_eq(&tokens[i].text, "and") || ci_eq(&tokens[i].text, "then")) {
            i += 1;
        }
        let end = i; // exclusive
        let slice = &tokens[start..end];

        // ---------- Action matching ----------
        /// `[the] <name> [kind]`, matched completely: the name, without quotes.
        fn object_name(rest: &[Token]) -> Option<String> {
            let mut idx = usize::from(rest.first().is_some_and(|t| ci_eq(&t.text, "the")));
            let tok = rest.get(idx)?;
            let name =
                if tok.text.starts_with('"') && tok.text.ends_with('"') { tok.text[1..tok.text.len() - 1].to_string() } else { tok.text.clone() };
            idx += 1;
            if rest.get(idx).is_some_and(|t| KIND_WORDS.iter().any(|k| ci_eq(&t.text, k))) {
                idx += 1;
            }
            (idx == rest.len()).then_some(name)
        }

        fn match_action(slice: &[Token]) -> Option<Act> {
            // Helper to get lower-case text
            let lc = |t: &Token| t.text.to_ascii_lowercase();

            // A1 - go to next/previous/first/last card
            // A10: a rule that does not fully match must fall through to the
            // next rule, so a non-direction word here is not an error.
            if slice.len() >= 3 && lc(&slice[0]) == "go" && lc(&slice[1]) == "to" {
                let mut idx = 2;
                if idx < slice.len() && lc(&slice[idx]) == "the" {
                    idx += 1;
                }
                if idx < slice.len() {
                    let word = lc(&slice[idx]);
                    let card = match word.as_str() {
                        "next" => Some(Card::Next),
                        "previous" => Some(Card::Previous),
                        "first" => Some(Card::First),
                        "last" => Some(Card::Last),
                        _ => None,
                    };
                    if let Some(card) = card {
                        idx += 1;
                        // optional trailing "card"
                        if idx < slice.len() && lc(&slice[idx]) == "card" {
                            idx += 1;
                        }
                        if idx == slice.len() {
                            return Some(Act::GoTo(card));
                        }
                    }
                }
            }

            // A2 - go to card <name>
            if slice.len() >= 4 && lc(&slice[0]) == "go" && lc(&slice[1]) == "to" && lc(&slice[2]) == "card" {
                let name_tok = &slice[3];
                let name = if name_tok.text.starts_with('"') && name_tok.text.ends_with('"') {
                    name_tok.text[1..name_tok.text.len() - 1].to_string()
                } else {
                    name_tok.text.clone()
                };
                if slice.len() == 4 {
                    return Some(Act::GoTo(Card::Named(name)));
                }
            }

            // A3 - go back
            if slice.len() == 2 && lc(&slice[0]) == "go" && lc(&slice[1]) == "back" {
                return Some(Act::GoTo(Card::Previous));
            }

            // A4 - set [the] <property> of [the] <name> to <value...>
            if slice.len() >= 6 && lc(&slice[0]) == "set" {
                let mut idx = 1;
                if idx < slice.len() && lc(&slice[idx]) == "the" {
                    idx += 1;
                }
                if idx >= slice.len() {
                    return None;
                }
                // property
                let prop_tok = &slice[idx];
                let property = if prop_tok.text.starts_with('"') && prop_tok.text.ends_with('"') {
                    prop_tok.text[1..prop_tok.text.len() - 1].to_string()
                } else {
                    prop_tok.text.clone()
                };
                idx += 1;
                if idx >= slice.len() || lc(&slice[idx]) != "of" {
                    return None;
                }
                idx += 1;
                if idx < slice.len() && lc(&slice[idx]) == "the" {
                    idx += 1;
                }
                if idx >= slice.len() {
                    return None;
                }
                // object name
                let name_tok = &slice[idx];
                let object = if name_tok.text.starts_with('"') && name_tok.text.ends_with('"') {
                    name_tok.text[1..name_tok.text.len() - 1].to_string()
                } else {
                    name_tok.text.clone()
                };
                idx += 1;
                if idx >= slice.len() || lc(&slice[idx]) != "to" {
                    return None;
                }
                idx += 1;
                if idx >= slice.len() {
                    return None;
                }
                // value: everything from idx to end
                let value_slice = &slice[idx..];
                // If exactly one quoted token, strip quotes
                let value = if value_slice.len() == 1 && value_slice[0].text.starts_with('"') && value_slice[0].text.ends_with('"') {
                    value_slice[0].text[1..value_slice[0].text.len() - 1].to_string()
                } else {
                    // join with single spaces preserving token text
                    value_slice.iter().map(|t| t.text.clone()).collect::<Vec<_>>().join(" ")
                };
                return Some(Act::Set { object, property, value });
            }

            // A5 / A6 - show|hide [the] <name> [kind] (one helper since landing: the two rules
            // were the same code, and together they took the function past clippy's
            // complexity limit)
            if slice.len() >= 2
                && (lc(&slice[0]) == "show" || lc(&slice[0]) == "hide")
                && let Some(name) = object_name(&slice[1..])
            {
                return Some(if lc(&slice[0]) == "show" { Act::Show(name) } else { Act::Hide(name) });
            }

            // A7 - play [the] [sound] <name>
            if slice.len() >= 2 && lc(&slice[0]) == "play" {
                let mut idx = 1;
                if idx < slice.len() && lc(&slice[idx]) == "the" {
                    idx += 1;
                }
                if idx < slice.len() && lc(&slice[idx]) == "sound" {
                    idx += 1;
                }
                if idx >= slice.len() {
                    return None;
                }
                let name_tok = &slice[idx];
                let name = if name_tok.text.starts_with('"') && name_tok.text.ends_with('"') {
                    name_tok.text[1..name_tok.text.len() - 1].to_string()
                } else {
                    name_tok.text.clone()
                };
                idx += 1;
                if idx == slice.len() {
                    return Some(Act::PlaySound(name));
                }
            }

            // A8 - beep
            if slice.len() == 1 && lc(&slice[0]) == "beep" {
                return Some(Act::Beep);
            }

            None
        }

        match match_action(slice).or_else(|| more_actions(slice)) {
            Some(act) => actions.push(act),
            None => {
                // E6 - unknown action
                return Err(NotUnderstood {
                    at: slice[0].start,
                    message: format!("did not understand \"{}\"", {
                        // reconstruct the action text from original sentence slice
                        let start = slice[0].start;
                        let end = slice.last().map_or(start, |t| t.end);
                        sentence[start..end].to_string()
                    }),
                });
            }
        }
    }

    // ---------- Error E5 - no action ----------
    if actions.is_empty() {
        // E5: offset of the first token after the trigger separator (the
        // comma, or the word `then`), or the end of the kept text if none.
        let after_sep = trigger.end_idx + 2;
        let at = if after_sep < tokens.len() { tokens[after_sep].start } else { kept_len };
        return Err(NotUnderstood { at, message: "expected an action".to_string() });
    }

    // ---------- Success ----------
    Ok((Rule { event: trigger.event, object: trigger.object, actions }, when))
}
