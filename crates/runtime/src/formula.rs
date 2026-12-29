//! HyperSpace reactive formulas: parse and evaluate one spreadsheet-style formula.
//!
//! Crew module `formula` (wave 1, 2026-12-13/14): contract, reference and 66 hidden tests by
//! Gordon as the PA; written by Kimi from the contract alone on the campaign's third attempt
//! (Hoss and Deepak failed it, Qwen's attempts hit the provider's timeout); Deepak's tests in
//! `tests/formula_crew.rs`, Gordon's hidden tests in `tests/formula.rs`. Mutation run: 11 of 12
//! killed; the survivor (`&` made right-associative) is equivalent, since joining text is
//! associative and operands are still evaluated left to right. It replaced Gordon's reference,
//! which had stood in since Step 3. Landed with one change: a `loop` that clippy wanted as
//! `while let`. The script interpreter evaluates every expression through [`evaluate`], so
//! scripts and widget formulas share one language. Added since: `contains`, `is in`, `is a`, `div`, and
//! the functions in [`MORE`]. A call to a function there is none of is found before a script runs ([`check`]).

use std::collections::HashSet;

/// A formula value.
#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    Num(f64),
    Text(String),
    Bool(bool),
}

/// A formula error: `at` is a byte offset into the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormulaError {
    pub at: usize,
    pub message: String,
}

/// Longest accepted source, in bytes.
pub const MAX_LEN: usize = 10_000;

/// Deepest accepted nesting of parentheses, unary operators and calls.
pub const MAX_DEPTH: usize = 64;

/// Parse and evaluate one formula. Names are looked up lower-cased.
pub fn evaluate(src: &str, lookup: &dyn Fn(&str) -> Option<Val>) -> Result<Val, FormulaError> {
    let expr = parse(src)?;
    let value = eval(&expr, lookup)?;
    // A26 checks only the final value.
    if let Val::Num(n) = value {
        if !n.is_finite() {
            return Err(error(0, "not a finite number"));
        }
        return Ok(Val::Num(n));
    }
    Ok(value)
}

/// The variable names the formula mentions, lower-cased, each once, in first-appearance order.
pub fn references(src: &str) -> Result<Vec<String>, FormulaError> {
    let expr = parse(src)?;
    let mut names = Vec::new();
    let mut seen = HashSet::new();
    collect_references(&expr, &mut names, &mut seen);
    Ok(names)
}

/// Render a value as the text that `&` and the text functions use.
pub fn to_text(v: &Val) -> String {
    match v {
        Val::Text(s) => s.clone(),
        Val::Bool(b) => {
            if *b {
                "true".into()
            } else {
                "false".into()
            }
        }
        Val::Num(n) => {
            if n.is_nan() {
                "NaN".into()
            } else if *n == f64::INFINITY {
                "inf".into()
            } else if *n == f64::NEG_INFINITY {
                "-inf".into()
            } else if *n == 0.0 {
                "0".into()
            } else {
                // Rust's display form is integral without a decimal point here.
                format!("{}", n)
            }
        }
    }
}

fn error(at: usize, message: &str) -> FormulaError {
    FormulaError { at, message: message.into() }
}

#[derive(Clone, Debug)]
enum Kind {
    Num(f64),
    Str(String),
    Name(String),
    Op(&'static str),
    LParen,
    RParen,
    Comma,
    Eof,
}

#[derive(Clone, Debug)]
struct Token {
    kind: Kind,
    at: usize,
    raw: String,
}

struct Lexer<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str) -> Self {
        Lexer { src, pos: 0 }
    }

    fn prepare(&mut self) {
        // A2 and A13: whitespace precedes the one optional formula marker.
        self.skip_ws();
        if self.src.as_bytes().get(self.pos) == Some(&b'=') {
            self.pos += 1;
        }
    }

    fn skip_ws(&mut self) {
        while matches!(self.src.as_bytes().get(self.pos), Some(b' ' | b'\t')) {
            self.pos += 1;
        }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn token_at(&self, kind: Kind, start: usize) -> Token {
        Token { kind, at: start, raw: self.src[start..self.pos].into() }
    }

    fn token(&mut self) -> Result<Token, FormulaError> {
        self.skip_ws();
        let start = self.pos;
        let Some(&first) = self.src.as_bytes().get(self.pos) else {
            return Ok(Token { kind: Kind::Eof, at: self.src.len(), raw: String::new() });
        };

        if first == b'"' {
            return self.string_token(start);
        }
        if first.is_ascii_digit() || first == b'.' {
            return self.number_token(start);
        }
        if first.is_ascii_alphabetic() || first == b'_' {
            self.pos += 1;
            while let Some(&b) = self.src.as_bytes().get(self.pos) {
                if b.is_ascii_alphanumeric() || b == b'_' {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            let raw = self.src[start..self.pos].to_string();
            return Ok(Token { kind: Kind::Name(raw.clone()), at: start, raw });
        }

        let simple = match first {
            b'(' => {
                self.pos += 1;
                return Ok(self.token_at(Kind::LParen, start));
            }
            b')' => {
                self.pos += 1;
                return Ok(self.token_at(Kind::RParen, start));
            }
            b',' => {
                self.pos += 1;
                return Ok(self.token_at(Kind::Comma, start));
            }
            b'+' => Some("+"),
            b'-' => Some("-"),
            b'*' => Some("*"),
            b'/' => Some("/"),
            b'^' => Some("^"),
            b'&' => Some("&"),
            b'=' => Some("="),
            b'<' | b'>' => None,
            _ => None,
        };
        if let Some(op) = simple {
            self.pos += 1;
            return Ok(self.token_at(Kind::Op(op), start));
        }
        if first == b'<' || first == b'>' {
            let rest = self.rest();
            let op = if rest.starts_with("<>") {
                "<>"
            } else if rest.starts_with("<=") {
                "<="
            } else if rest.starts_with(">=") {
                ">="
            } else if first == b'<' {
                "<"
            } else {
                ">"
            };
            self.pos += op.len();
            return Ok(self.token_at(Kind::Op(op), start));
        }

        // A8: consume no input before reporting an unknown character.
        if let Some(c) = self.rest().chars().next() {
            Err(FormulaError { at: start, message: format!("unexpected {}", c) })
        } else {
            Err(error(start, "unexpected end of formula"))
        }
    }

    fn number_token(&mut self, start: usize) -> Result<Token, FormulaError> {
        let mut dot_seen = false;
        while let Some(&b) = self.src.as_bytes().get(self.pos) {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else if b == b'.' && !dot_seen {
                dot_seen = true;
                self.pos += 1;
            } else {
                break;
            }
        }
        let raw = &self.src[start..self.pos];
        if raw == "." {
            return Err(error(start, "unexpected ."));
        }
        match raw.parse::<f64>() {
            Ok(n) => Ok(self.token_at(Kind::Num(n), start)),
            Err(_) => Err(FormulaError { at: start, message: format!("unexpected {}", raw) }),
        }
    }

    fn string_token(&mut self, start: usize) -> Result<Token, FormulaError> {
        self.pos += 1;
        let mut content = String::new();
        while self.pos < self.src.len() {
            if self.src.as_bytes()[self.pos] == b'"' {
                self.pos += 1;
                if self.src.as_bytes().get(self.pos) == Some(&b'"') {
                    content.push('"');
                    self.pos += 1;
                    continue;
                }
                return Ok(self.token_at(Kind::Str(content), start));
            }
            if let Some(c) = self.rest().chars().next() {
                content.push(c);
                self.pos += c.len_utf8();
            }
        }
        Err(error(start, "unterminated string"))
    }
}

#[derive(Debug)]
struct Expr {
    kind: ExprKind,
    at: usize,
}

#[derive(Debug)]
enum ExprKind {
    Num(f64),
    Text(String),
    Bool(bool),
    Name(String),
    Unary(&'static str, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>, usize),
    Call(String, Vec<Expr>),
}

struct Parser<'a> {
    lexer: Lexer<'a>,
    look: Token,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Result<Self, FormulaError> {
        let mut lexer = Lexer::new(src);
        lexer.prepare();
        let look = lexer.token()?;
        Ok(Parser { lexer, look, depth: 0 })
    }

    fn advance(&mut self) -> Result<(), FormulaError> {
        self.look = self.lexer.token()?;
        Ok(())
    }

    fn unexpected(&self) -> FormulaError {
        if matches!(self.look.kind, Kind::Eof) {
            error(self.lexer.src.len(), "unexpected end of formula")
        } else {
            FormulaError { at: self.look.at, message: format!("unexpected {}", self.look.raw) }
        }
    }

    fn check_depth(&self, at: usize) -> Result<(), FormulaError> {
        if self.depth >= MAX_DEPTH { Err(error(at, "formula too deeply nested")) } else { Ok(()) }
    }

    fn parse_expr(&mut self, min_prec: u8) -> Result<Expr, FormulaError> {
        let mut left = self.parse_prefix()?;
        while let Some((op, prec, right_assoc)) = binary_info(&self.look) {
            if prec < min_prec {
                break;
            }
            let op_at = self.look.at;
            self.advance()?;
            let next_min = if right_assoc { prec } else { prec + 1 };
            let right = self.parse_expr(next_min)?;
            let at = left.at;
            left = Expr { kind: ExprKind::Binary(op, Box::new(left), Box::new(right), op_at), at };
        }
        Ok(left)
    }

    fn parse_prefix(&mut self) -> Result<Expr, FormulaError> {
        let minus = matches!(&self.look.kind, Kind::Op(op) if *op == "-");
        if minus {
            let at = self.look.at;
            return self.parse_unary("-", at, 8);
        }
        let not = matches!(&self.look.kind, Kind::Name(name)
            if name.eq_ignore_ascii_case("not"));
        if not {
            let at = self.look.at;
            return self.parse_unary("not", at, 3);
        }
        self.parse_primary()
    }

    fn parse_unary(&mut self, op: &'static str, at: usize, min_prec: u8) -> Result<Expr, FormulaError> {
        self.check_depth(at)?;
        self.depth += 1;
        let result = self.parse_unary_body(op, at, min_prec);
        self.depth -= 1;
        result
    }

    fn parse_unary_body(&mut self, op: &'static str, at: usize, min_prec: u8) -> Result<Expr, FormulaError> {
        self.advance()?;
        let operand = self.parse_expr(min_prec)?;
        Ok(Expr { kind: ExprKind::Unary(op, Box::new(operand)), at })
    }

    fn parse_primary(&mut self) -> Result<Expr, FormulaError> {
        let token = self.look.clone();
        match token.kind {
            Kind::Num(n) => {
                self.advance()?;
                Ok(Expr { kind: ExprKind::Num(n), at: token.at })
            }
            Kind::Str(s) => {
                self.advance()?;
                Ok(Expr { kind: ExprKind::Text(s), at: token.at })
            }
            Kind::Name(name) => {
                let lower = name.to_ascii_lowercase();
                self.advance()?;
                match lower.as_str() {
                    "true" => Ok(Expr { kind: ExprKind::Bool(true), at: token.at }),
                    "false" => Ok(Expr { kind: ExprKind::Bool(false), at: token.at }),
                    "and" | "or" | "not" | "mod" => Err(FormulaError { at: token.at, message: format!("unexpected {}", token.raw) }),
                    _ if matches!(self.look.kind, Kind::LParen) => {
                        let open_at = self.look.at;
                        self.parse_call(lower, token.at, open_at)
                    }
                    _ => Ok(Expr { kind: ExprKind::Name(lower), at: token.at }),
                }
            }
            Kind::LParen => self.parse_group(token.at),
            Kind::Eof => Err(error(self.lexer.src.len(), "unexpected end of formula")),
            _ => Err(self.unexpected()),
        }
    }

    fn parse_group(&mut self, at: usize) -> Result<Expr, FormulaError> {
        self.check_depth(at)?;
        self.depth += 1;
        let result = self.parse_group_body(at);
        self.depth -= 1;
        result
    }

    fn parse_group_body(&mut self, at: usize) -> Result<Expr, FormulaError> {
        self.advance()?;
        let mut expr = self.parse_expr(0)?;
        self.expect_rparen()?;
        // A parenthesised operand starts at its opening parenthesis.
        expr.at = at;
        Ok(expr)
    }

    fn parse_call(&mut self, name: String, name_at: usize, open_at: usize) -> Result<Expr, FormulaError> {
        self.check_depth(open_at)?;
        self.depth += 1;
        let result = self.parse_call_body(name, name_at);
        self.depth -= 1;
        result
    }

    fn parse_call_body(&mut self, name: String, name_at: usize) -> Result<Expr, FormulaError> {
        self.advance()?;
        let mut args = Vec::new();
        if !matches!(self.look.kind, Kind::RParen) {
            loop {
                args.push(self.parse_expr(0)?);
                if matches!(self.look.kind, Kind::Comma) {
                    self.advance()?;
                } else {
                    break;
                }
            }
        }
        self.expect_rparen()?;
        Ok(Expr { kind: ExprKind::Call(name, args), at: name_at })
    }

    fn expect_rparen(&mut self) -> Result<(), FormulaError> {
        if matches!(self.look.kind, Kind::RParen) { self.advance() } else { Err(self.unexpected()) }
    }
}

fn binary_info(token: &Token) -> Option<(&'static str, u8, bool)> {
    match &token.kind {
        Kind::Name(name) if name.eq_ignore_ascii_case("or") => Some(("or", 1, false)),
        Kind::Name(name) if name.eq_ignore_ascii_case("and") => Some(("and", 2, false)),
        Kind::Name(name) if name.eq_ignore_ascii_case("contains") => Some(("contains", 4, false)),
        // How a script's `is in` and `is a` reach the formula ([`crate::script`]).
        Kind::Name(name) if name.eq_ignore_ascii_case("isin") => Some(("isin", 4, false)),
        Kind::Name(name) if name.eq_ignore_ascii_case("isa") => Some(("isa", 4, false)),
        Kind::Name(name) if name.eq_ignore_ascii_case("mod") => Some(("mod", 7, false)),
        Kind::Name(name) if name.eq_ignore_ascii_case("div") => Some(("div", 7, false)),
        Kind::Op(op) => match *op {
            "=" | "<>" | "<" | ">" | "<=" | ">=" => Some((op, 4, false)),
            "&" => Some((op, 5, false)),
            "+" | "-" => Some((op, 6, false)),
            "*" | "/" => Some((op, 7, false)),
            "^" => Some((op, 9, true)),
            _ => None,
        },
        _ => None,
    }
}

fn parse(src: &str) -> Result<Expr, FormulaError> {
    // A1 precedes every other check.
    if src.len() > MAX_LEN {
        return Err(error(0, "formula too long"));
    }
    let mut parser = Parser::new(src)?;
    if matches!(parser.look.kind, Kind::Eof) {
        return Err(error(src.len(), "empty formula"));
    }
    let expr = parser.parse_expr(0)?;
    if !matches!(parser.look.kind, Kind::Eof) {
        return Err(parser.unexpected());
    }
    Ok(expr)
}

fn numeric(v: &Val) -> Option<f64> {
    match v {
        Val::Num(n) => Some(*n),
        Val::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Val::Text(text) => text.trim().parse::<f64>().ok(),
    }
}

fn read_number(v: &Val, at: usize) -> Result<f64, FormulaError> {
    match numeric(v) {
        Some(n) => Ok(n),
        // HyperTalk's: a field nobody has typed in yet, and a global not yet put into, count as 0.
        None if matches!(v, Val::Text(t) if t.trim().is_empty()) => Ok(0.0),
        None => {
            if let Val::Text(text) = v {
                Err(FormulaError { at, message: format!("not a number: \"{}\"", text) })
            } else {
                Err(error(at, "not a number"))
            }
        }
    }
}

fn truthy(v: &Val) -> bool {
    match v {
        Val::Bool(b) => *b,
        Val::Num(n) => *n != 0.0,
        Val::Text(text) => {
            let trimmed = text.trim();
            if trimmed.eq_ignore_ascii_case("true") { true } else { trimmed.parse::<f64>().map(|n| n != 0.0).unwrap_or(false) }
        }
    }
}

fn eval(expr: &Expr, lookup: &dyn Fn(&str) -> Option<Val>) -> Result<Val, FormulaError> {
    match &expr.kind {
        ExprKind::Num(n) => Ok(Val::Num(*n)),
        ExprKind::Text(text) => Ok(Val::Text(text.clone())),
        ExprKind::Bool(b) => Ok(Val::Bool(*b)),
        ExprKind::Name(name) => lookup(name).ok_or_else(|| FormulaError { at: expr.at, message: format!("unknown name: {}", name) }),
        ExprKind::Unary(op, operand) => {
            let value = eval(operand, lookup)?;
            if *op == "not" { Ok(Val::Bool(!truthy(&value))) } else { Ok(Val::Num(-read_number(&value, operand.at)?)) }
        }
        ExprKind::Binary(op, left, right, op_at) => eval_binary(op, left, right, *op_at, lookup),
        ExprKind::Call(name, args) => eval_call(name, args, expr.at, lookup),
    }
}

/// Whether `v` is what `kind` says; `None` for a kind it does not know.
fn is_a(v: &Val, kind: &str) -> Option<bool> {
    // An empty field is no number, as in HyperTalk.
    let number = numeric(v).filter(|n| n.is_finite());
    Some(match kind.to_ascii_lowercase().as_str() {
        "number" => number.is_some(),
        "integer" => number.is_some_and(|n| n.fract() == 0.0),
        "text" | "string" => number.is_none(),
        "empty" => to_text(v).is_empty(),
        _ => return None,
    })
}

fn eval_binary(op: &str, left: &Expr, right: &Expr, op_at: usize, lookup: &dyn Fn(&str) -> Option<Val>) -> Result<Val, FormulaError> {
    let a = eval(left, lookup)?;
    let b = eval(right, lookup)?;
    match op {
        "&" => Ok(Val::Text(format!("{}{}", to_text(&a), to_text(&b)))),
        // HyperTalk's, capitals aside as in the other comparisons (added to the Crew's operators).
        "contains" => Ok(Val::Bool(to_text(&a).to_lowercase().contains(&to_text(&b).to_lowercase()))),
        "isin" => Ok(Val::Bool(to_text(&b).to_lowercase().contains(&to_text(&a).to_lowercase()))),
        "isa" => is_a(&a, &to_text(&b)).map(Val::Bool).ok_or_else(|| error(op_at, "`is a` knows: number, integer, text, empty")),
        "and" => Ok(Val::Bool(truthy(&a) && truthy(&b))),
        "or" => Ok(Val::Bool(truthy(&a) || truthy(&b))),
        "=" | "<>" | "<" | ">" | "<=" | ">=" => {
            if let (Some(na), Some(nb)) = (numeric(&a), numeric(&b)) {
                let result = match op {
                    "=" => na == nb,
                    "<>" => na != nb,
                    "<" => na < nb,
                    ">" => na > nb,
                    "<=" => na <= nb,
                    _ => na >= nb,
                };
                Ok(Val::Bool(result))
            } else {
                let ta = to_text(&a).to_lowercase();
                let tb = to_text(&b).to_lowercase();
                let result = match op {
                    "=" => ta == tb,
                    "<>" => ta != tb,
                    "<" => ta < tb,
                    ">" => ta > tb,
                    "<=" => ta <= tb,
                    _ => ta >= tb,
                };
                Ok(Val::Bool(result))
            }
        }
        "+" | "-" | "*" | "/" | "mod" | "div" | "^" => {
            let na = read_number(&a, left.at)?;
            let nb = read_number(&b, right.at)?;
            match op {
                "+" => Ok(Val::Num(na + nb)),
                "-" => Ok(Val::Num(na - nb)),
                "*" => Ok(Val::Num(na * nb)),
                "/" | "mod" | "div" => {
                    if nb == 0.0 {
                        Err(error(op_at, "division by zero"))
                    } else if op == "/" {
                        Ok(Val::Num(na / nb))
                    } else if op == "div" {
                        Ok(Val::Num((na / nb).trunc()))
                    } else {
                        Ok(Val::Num(na % nb))
                    }
                }
                _ => Ok(Val::Num(na.powf(nb))),
            }
        }
        _ => Err(error(op_at, "unexpected operator")),
    }
}

/// The functions of the Crew's contract, for whoever has to name them all.
const FIRST: [&str; 10] = ["round", "abs", "len", "upper", "lower", "trim", "min", "max", "sum", "avg"];

/// Functions added to those, and how many arguments each takes. `random(6)` is a whole number from 1 to 6;
/// `fixed(2.5, 2)` is `2.50`, for money.
const MORE: [(&str, usize); 13] = [
    ("random", 1),
    ("fixed", 2),
    ("floor", 1),
    ("ceil", 1),
    ("trunc", 1),
    ("sqrt", 1),
    ("sin", 1),
    ("cos", 1),
    ("length", 1),
    ("offset", 2),
    ("replace", 3),
    ("chartonum", 1),
    ("numtochar", 1),
];

/// Every function a formula and a script can call, `if` included.
pub fn functions() -> Vec<&'static str> {
    FIRST.into_iter().chain(["if"]).chain(MORE.iter().map(|(name, _)| *name)).collect()
}

/// The functions of one argument that a script may also write as `the random of 6`.
pub fn function_of(name: &str) -> bool {
    ["round", "abs", "upper", "lower", "trim", "len"].contains(&name) || MORE.contains(&(name, 1))
}

/// Whether `src` can be worked out at all, whatever its names stand for: it reads as a formula, and every function
/// in it is there and is given as many values as it takes.
pub fn check(src: &str) -> Result<(), FormulaError> {
    fn calls(e: &Expr) -> Result<(), FormulaError> {
        match &e.kind {
            ExprKind::Num(_) | ExprKind::Text(_) | ExprKind::Bool(_) | ExprKind::Name(_) => Ok(()),
            ExprKind::Unary(_, a) => calls(a),
            ExprKind::Binary(_, a, b, _) => calls(a).and_then(|()| calls(b)),
            ExprKind::Call(name, args) => {
                if !functions().contains(&name.as_str()) {
                    let all = functions().join(", ");
                    return Err(FormulaError { at: e.at, message: format!("there is no function `{name}`; there are {all}") });
                }
                arity(name, args.len(), e.at)?;
                args.iter().try_for_each(calls)
            }
        }
    }
    calls(&parse(src)?)
}

fn arity(name: &str, given: usize, at: usize) -> Result<(), FormulaError> {
    let wrong = |what: &str| Err(FormulaError { at, message: format!("{name} takes {what}") });
    match name {
        "round" if !(1..=2).contains(&given) => wrong("1 or 2 arguments"),
        "abs" | "len" | "upper" | "lower" | "trim" if given != 1 => wrong("1 arguments"),
        "min" | "max" | "sum" | "avg" if given == 0 => wrong("at least 1 argument"),
        "if" if given != 3 => wrong("3 arguments"),
        _ => match MORE.iter().find(|(n, _)| *n == name) {
            Some((_, takes)) if *takes != given => wrong(&format!("{takes} {}", if *takes == 1 { "argument" } else { "arguments" })),
            _ => Ok(()),
        },
    }
}

/// The value of one of [`MORE`].
fn eval_more(name: &str, args: &[Expr], at: usize, lookup: &dyn Fn(&str) -> Option<Val>) -> Result<Val, FormulaError> {
    let values = args.iter().map(|a| eval(a, lookup)).collect::<Result<Vec<_>, _>>()?;
    let number = |i: usize| read_number(&values[i], args[i].at);
    let text = |i: usize| to_text(&values[i]);
    let found = match name {
        "random" => {
            let most = number(0)?.floor();
            if most < 1.0 {
                return Err(error(at, "random takes a number from 1 up"));
            }
            let chance = lookup("random").and_then(|v| numeric(&v)).ok_or_else(|| error(at, "there is no chance here"))?;
            (chance * most).floor() + 1.0
        }
        "fixed" => {
            let places = number(1)?;
            if places.fract() != 0.0 || !(0.0..=10.0).contains(&places) {
                return Err(error(args[1].at, "fixed: places must be an integer from 0 to 10"));
            }
            // Rounded as `round` does it (2.675 is 2.68), and no `-0.00`.
            let factor = 10_f64.powi(places as i32);
            let x = (number(0)? * factor * (1.0 + f64::EPSILON)).round() / factor;
            return Ok(Val::Text(format!("{:.*}", places as usize, if x == 0.0 { 0.0 } else { x })));
        }
        "floor" => number(0)?.floor(),
        "ceil" => number(0)?.ceil(),
        "trunc" => number(0)?.trunc(),
        "sqrt" => {
            let x = number(0)?;
            if x < 0.0 {
                return Err(error(args[0].at, "sqrt: a number below 0 has none"));
            }
            x.sqrt()
        }
        "sin" => number(0)?.sin(),
        "cos" => number(0)?.cos(),
        "length" => text(0).chars().count() as f64,
        "offset" => {
            let (what, within) = (text(0).to_lowercase(), text(1).to_lowercase());
            within.find(&what).map_or(0.0, |i| within[..i].chars().count() as f64 + 1.0)
        }
        "chartonum" => text(0).chars().next().map_or(0.0, |c| f64::from(u32::from(c))),
        "numtochar" => {
            let c = Some(number(0)?).filter(|n| *n >= 1.0).and_then(|n| char::from_u32(n as u32));
            return c.map(|c| Val::Text(c.to_string())).ok_or_else(|| error(args[0].at, "numToChar: no character has that number"));
        }
        // "replace"
        _ => return Ok(Val::Text(if text(1).is_empty() { text(0) } else { text(0).replace(&text(1), &text(2)) })),
    };
    Ok(Val::Num(found))
}

fn eval_call(name: &str, args: &[Expr], at: usize, lookup: &dyn Fn(&str) -> Option<Val>) -> Result<Val, FormulaError> {
    // A29: recognition and arity are checked before evaluating any argument.
    if MORE.iter().any(|(n, _)| *n == name) {
        arity(name, args.len(), at)?;
        return eval_more(name, args, at, lookup);
    }
    match name {
        "round" => {
            if args.is_empty() || args.len() > 2 {
                return Err(error(at, "round takes 1 or 2 arguments"));
            }
        }
        "abs" | "len" | "upper" | "lower" | "trim" => {
            if args.len() != 1 {
                return Err(FormulaError { at, message: format!("{} takes 1 arguments", name) });
            }
        }
        "min" | "max" | "sum" | "avg" => {
            if args.is_empty() {
                return Err(FormulaError { at, message: format!("{} takes at least 1 argument", name) });
            }
        }
        "if" => {
            if args.len() != 3 {
                return Err(error(at, "if takes 3 arguments"));
            }
        }
        _ => {
            return Err(FormulaError { at, message: format!("unknown function: {}", name) });
        }
    }

    match name {
        "round" => {
            let value = eval(&args[0], lookup)?;
            let x = read_number(&value, args[0].at)?;
            let places = if args.len() == 2 {
                let value = eval(&args[1], lookup)?;
                let p = read_number(&value, args[1].at)?;
                if !p.is_finite() || p.fract() != 0.0 || !(0.0..=10.0).contains(&p) {
                    return Err(FormulaError { at: args[1].at, message: "round: places must be an integer from 0 to 10".into() });
                }
                p as i32
            } else {
                0
            };
            let factor = 10_f64.powi(places);
            Ok(Val::Num((x * factor).round() / factor))
        }
        "abs" => {
            let value = eval(&args[0], lookup)?;
            Ok(Val::Num(read_number(&value, args[0].at)?.abs()))
        }
        "min" | "max" | "sum" | "avg" => {
            let numbers = eval_numbers(args, lookup)?;
            let mut result = numbers[0];
            if name == "min" {
                for n in numbers.iter().skip(1) {
                    if *n < result {
                        result = *n;
                    }
                }
            } else if name == "max" {
                for n in numbers.iter().skip(1) {
                    if *n > result {
                        result = *n;
                    }
                }
            } else {
                result = numbers.iter().sum::<f64>();
                if name == "avg" {
                    result /= numbers.len() as f64;
                }
            }
            Ok(Val::Num(result))
        }
        "len" | "upper" | "lower" | "trim" => {
            let value = eval(&args[0], lookup)?;
            let text = to_text(&value);
            match name {
                "len" => Ok(Val::Num(text.chars().count() as f64)),
                "upper" => Ok(Val::Text(text.to_uppercase())),
                "lower" => Ok(Val::Text(text.to_lowercase())),
                _ => Ok(Val::Text(text.trim().into())),
            }
        }
        _ => {
            // A34 evaluates exactly one selected branch.
            let condition = eval(&args[0], lookup)?;
            if truthy(&condition) { eval(&args[1], lookup) } else { eval(&args[2], lookup) }
        }
    }
}

fn eval_numbers(args: &[Expr], lookup: &dyn Fn(&str) -> Option<Val>) -> Result<Vec<f64>, FormulaError> {
    let mut numbers = Vec::with_capacity(args.len());
    for arg in args {
        let value = eval(arg, lookup)?;
        numbers.push(read_number(&value, arg.at)?);
    }
    Ok(numbers)
}

fn collect_references(expr: &Expr, names: &mut Vec<String>, seen: &mut HashSet<String>) {
    match &expr.kind {
        ExprKind::Name(name) => {
            if seen.insert(name.clone()) {
                names.push(name.clone());
            }
        }
        ExprKind::Unary(_, operand) => collect_references(operand, names, seen),
        ExprKind::Binary(_, left, right, _) => {
            collect_references(left, names, seen);
            collect_references(right, names, seen);
        }
        ExprKind::Call(_, args) => {
            for arg in args {
                collect_references(arg, names, seen);
            }
        }
        ExprKind::Num(_) | ExprKind::Text(_) | ExprKind::Bool(_) => {}
    }
}
