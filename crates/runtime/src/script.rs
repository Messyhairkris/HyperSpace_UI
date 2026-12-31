//! HyperSpace's script language, a HyperTalk subset, parsed into handlers and statements.
//!
//! ```text
//! on mouseUp
//!   put field "count" * field "price" into field "total"
//!   if the text of field "total" > 100 then answer "That is a lot"
//!   repeat with i = 1 to 3
//!     add i to total
//!   end repeat
//!   go to the next card
//! end mouseUp
//! ```
//!
//! Expressions are the formula language (`crate::formula`): the parser takes object references
//! (`field "total"`, `the label of me`, `me`) out of an expression's source and puts placeholder
//! names (`__o0`) in their place, so the evaluator only ever sees names. The interpreter (in the
//! engine, which owns the stack) reads those places when it evaluates. The tokens come from
//! [`crate::script_lex`].

use std::fmt;

use crate::script_lex::{Tok, Token, lex};

/// A parsed script: its handlers in source order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Script {
    pub handlers: Vec<Handler>,
}

impl Script {
    /// The handler for `message` (case-insensitive; `on cardOpen` takes `openCard`): an `on`, or else a `function`.
    pub fn handler(&self, message: &str) -> Option<&Handler> {
        let one = |kind| self.handlers.iter().find(move |h: &&Handler| h.kind == kind && crate::message::same_message(&h.name, message));
        one(HandlerKind::On).or_else(|| one(HandlerKind::Function))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandlerKind {
    /// `on name ... end name`: runs when the message arrives.
    On,
    /// `function name ... end name`: the same, written for one that gives a value back.
    Function,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Handler {
    pub kind: HandlerKind,
    pub name: String,
    pub params: Vec<String>,
    pub body: Vec<Line>,
    pub line: usize,
}

/// A statement and the line it starts on.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub line: usize,
    pub stmt: Stmt,
    /// Its values call functions of the app's own, which are run before it.
    pub calls: bool,
}

impl Line {
    fn new(line: usize, stmt: Stmt) -> Line {
        let (values, places, objects) = stmt.pieces();
        let calls = values.iter().any(|e| e.calls()) || places.iter().any(|p| p.calls()) || objects.iter().any(|o| o.calls());
        Line { line, stmt, calls }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ScriptError {}

/// An expression: formula source, with the objects it reads taken out as placeholder names.
#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub src: String,
    /// Placeholder name (`__o0`) and the place its value comes from.
    pub refs: Vec<(String, Place)>,
    pub line: usize,
}

impl Expr {
    fn literal(text: &str, line: usize) -> Expr {
        Expr { src: format!("\"{}\"", text.replace('"', "\"\"")), refs: Vec::new(), line }
    }

    /// The one bare word this is (`button wanted`): a variable's name, or else the object's own.
    pub fn bare(&self) -> Option<&str> {
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        (self.refs.is_empty() && self.src.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && self.src.chars().all(word))
            .then_some(&*self.src)
    }
}

impl Expr {
    /// Whether it calls a function of the app's own.
    pub fn calls(&self) -> bool {
        self.refs.iter().any(|(_, p)| p.calls())
    }

    /// Calls `f` on every call of a function of the app's own in it, those among the values it is given first.
    pub fn each_call<E>(&mut self, f: &mut impl FnMut(&mut Call) -> Result<(), E>) -> Result<(), E> {
        self.refs.iter_mut().try_for_each(|(_, p)| p.each_call(f))
    }
}

/// A function of the app's own in a value: `clockTime(left)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub name: String,
    pub args: Vec<Expr>,
    /// What it gave back, once it has run.
    pub gave: Option<hs_doc::Value>,
}

impl Obj {
    fn calls(&self) -> bool {
        match self {
            Obj::Named { name, .. } | Obj::Whole { name: Some(name), .. } => name.calls(),
            Obj::Me | Obj::Whole { name: None, .. } => false,
        }
    }

    pub fn each_call<E>(&mut self, f: &mut impl FnMut(&mut Call) -> Result<(), E>) -> Result<(), E> {
        match self {
            Obj::Named { name, .. } | Obj::Whole { name: Some(name), .. } => name.each_call(f),
            Obj::Me | Obj::Whole { name: None, .. } => Ok(()),
        }
    }
}

impl Place {
    fn calls(&self) -> bool {
        match self {
            Place::Call(_) => true,
            Place::Var(_) => false,
            Place::Obj(obj) | Place::Prop { obj, .. } => obj.calls(),
            Place::Chunk { from, to, of, .. } => from.calls() || to.as_ref().is_some_and(|to| to.calls()) || of.calls(),
            Place::Count { of, .. } => of.calls(),
            Place::Value(e) => e.calls(),
            Place::Touches(a, b) => a.calls() || b.calls(),
        }
    }

    pub fn each_call<E>(&mut self, f: &mut impl FnMut(&mut Call) -> Result<(), E>) -> Result<(), E> {
        match self {
            Place::Call(call) => {
                call.args.iter_mut().try_for_each(|a| a.each_call(f))?;
                f(call)
            }
            Place::Var(_) => Ok(()),
            Place::Obj(obj) | Place::Prop { obj, .. } => obj.each_call(f),
            Place::Chunk { from, to, of, .. } => {
                from.each_call(f)?;
                to.iter_mut().try_for_each(|to| to.each_call(f))?;
                of.each_call(f)
            }
            Place::Count { of, .. } => of.each_call(f),
            Place::Value(e) => e.each_call(f),
            Place::Touches(a, b) => {
                a.each_call(f)?;
                b.each_call(f)
            }
        }
    }
}

/// A widget a script names.
#[derive(Clone, Debug, PartialEq)]
pub enum Obj {
    /// The widget whose script is running.
    Me,
    /// `field "total"`, `button "OK"`, `widget 12`: a name, or a number taken as a widget id.
    Named { kind: String, name: Box<Expr> },
    /// `card`, `card "Steps"`, `background`, `stack`: only something to send to.
    Whole { what: String, name: Option<Box<Expr>> },
}

/// Something a value is read from or put into.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// A local variable, or a global the handler declared.
    Var(String),
    /// A widget's main value: a field's text, a checkbox's checked, a slider's value.
    Obj(Obj),
    /// `the label of button "OK"`.
    Prop { prop: String, obj: Obj },
    /// `word 2 of x`, `item 1 to 3 of field "Tags"`: part of another place's text (read only).
    Chunk { kind: ChunkKind, from: Box<Expr>, to: Option<Box<Expr>>, of: Box<Place> },
    /// `the number of words in x` (read only).
    Count { kind: ChunkKind, of: Box<Place> },
    /// A literal or expression a chunk is taken from: `word 1 of "a b"`.
    Value(Box<Expr>),
    /// `ellipse "Ball" touches rectangle "Paddle"`: true or false.
    Touches(Obj, Obj),
    /// What a function of the app's own gives back.
    Call(Call),
}

/// The pieces HyperTalk text divides into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChunkKind {
    /// One character.
    Char,
    /// Runs of characters between spaces, tabs and line ends.
    Word,
    /// Separated by commas.
    Item,
    /// Separated by line ends.
    Line,
}

impl ChunkKind {
    fn from_word(w: &str) -> Option<ChunkKind> {
        Some(match w {
            "char" | "character" | "chars" | "characters" => ChunkKind::Char,
            "word" | "words" => ChunkKind::Word,
            "item" | "items" => ChunkKind::Item,
            "line" | "lines" => ChunkKind::Line,
            _ => return None,
        })
    }

    /// The pieces of `text`, in order.
    pub fn split(self, text: &str) -> Vec<String> {
        match self {
            ChunkKind::Char => text.chars().map(String::from).collect(),
            ChunkKind::Word => text.split_whitespace().map(str::to_string).collect(),
            ChunkKind::Item => text.split(',').map(str::to_string).collect(),
            ChunkKind::Line => text.lines().map(str::to_string).collect(),
        }
    }

    /// What joins pieces back together.
    pub fn joiner(self) -> &'static str {
        match self {
            ChunkKind::Char => "",
            ChunkKind::Word => " ",
            ChunkKind::Item => ",",
            ChunkKind::Line => "\n",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prep {
    Into,
    After,
    Before,
}

#[derive(Clone, Debug, PartialEq)]
pub enum GoTo {
    Next,
    Previous,
    First,
    Last,
    Back,
    /// A card name or id.
    Card(Expr),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Repeat {
    Forever,
    Times(Expr),
    While(Expr),
    Until(Expr),
    With { var: String, from: Expr, to: Expr, down: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArithOp {
    Add,
    Subtract,
    Multiply,
    Divide,
}

/// What is done with a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opens {
    Open,
    Close,
    /// Open one that is closed, close one that is open.
    Either,
}

/// What `start program`, `run program` and `stop program` do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    /// Starts it, and goes on.
    Start,
    /// Starts it, and goes on when it has ended.
    Run,
    Stop,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    /// `put value [into|after|before place]`; with no place, into the Message Box.
    Put {
        value: Expr,
        into: Option<(Prep, Place)>,
    },
    /// `set [the] prop of obj to value`.
    Set {
        place: Place,
        value: Expr,
    },
    /// `get value`: into `it`.
    Get(Expr),
    Go(GoTo),
    /// `send message [to obj]`; without `to`, to the object whose script runs.
    Send {
        message: Expr,
        to: Option<Obj>,
    },
    /// `send message to everyone`: to every object of the card that listens for it.
    Broadcast(Expr),
    /// `wait [for] n seconds` (or `ticks`, sixtieths of a second): the rest runs later.
    Wait {
        time: Expr,
        ticks: bool,
    },
    /// `wait until condition`: the rest runs once it holds, looked at a few times a second.
    WaitUntil(Expr),
    /// `pass message`: ends the handler and lets the message go on up the path.
    Pass,
    /// `exit handler` / `exit to hypercard`.
    ExitHandler,
    ExitRepeat,
    NextRepeat,
    Return(Option<Expr>),
    If {
        cond: Expr,
        then: Vec<Line>,
        otherwise: Vec<Line>,
    },
    Repeat {
        kind: Repeat,
        body: Vec<Line>,
    },
    Global(Vec<String>),
    /// `answer value`: a dialog. `answer value with "Yes" or "No"` waits for the choice, which goes into `it`.
    Answer(Expr, Vec<Expr>),
    /// `ask value [with value]`: a dialog with a box to type in, and what stands in it at first. What was typed goes
    /// into `it`; the rest is not done after *Cancel*.
    Ask {
        question: Expr,
        given: Option<Expr>,
    },
    /// `show obj` / `hide obj`.
    Visible {
        obj: Obj,
        show: bool,
    },
    /// `open window "Menu"`, `close window "Menu"`, `open or close window "Menu"`; `close window` is the one the
    /// script is in, or the front-most.
    Window {
        obj: Option<Obj>,
        does: Opens,
    },
    /// `add v to place`, `subtract v from place`, `multiply place by v`, `divide place by v`.
    Arith {
        op: ArithOp,
        value: Expr,
        place: Place,
    },
    /// `delete item 2 of x`: a piece of a text, and what parted it from the next.
    Delete(Place),
    /// `play [sound] name`.
    Play(Expr),
    Beep,
    /// `refresh [data] [name]`: fetch a data source again, or every one.
    Refresh(Option<Expr>),
    /// `start program "Player"`, `run program "Backup"` (what it said goes into `it`), `stop program "Player"`: one of
    /// the stack's connections, by its name.
    Program {
        does: Does,
        name: Expr,
    },
    /// `send "pause" to program "Player"`: a line, as if it were typed.
    Tell {
        text: Expr,
        program: Expr,
    },
    /// `extract [archive] path to folder`; `media:name` extracts one of the stack's own media.
    Extract {
        archive: Expr,
        to: Expr,
    },
    /// `copy [file] from to to`.
    CopyFile {
        from: Expr,
        to: Expr,
    },
    /// `write text to file path`.
    WriteFile {
        text: Expr,
        path: Expr,
    },
    /// `read file path`: into `it`.
    ReadFile(Expr),
    /// `query sql [with a, b] [into place]`: the stack's database; rows into a table widget, or
    /// as text (tab between cells, a line per row) into another place, or into `it`.
    Query {
        sql: Expr,
        args: Vec<Expr>,
        into: Option<Place>,
    },
    /// `get url address`: the response body into `it`.
    GetUrl(Expr),
    /// `name arg, arg`: sends `name` with arguments, starting at the running object.
    Call {
        name: String,
        args: Vec<Expr>,
    },
}

impl Stmt {
    /// The values and the places a statement is made of, without those of the lines inside it.
    pub fn pieces(&self) -> (Vec<&Expr>, Vec<&Place>, Vec<&Obj>) {
        let (mut values, mut places, mut objects) = (Vec::new(), Vec::new(), Vec::new());
        match self {
            Stmt::Put { value, into } => {
                values.push(value);
                places.extend(into.iter().map(|(_, p)| p));
            }
            Stmt::Set { place, value } | Stmt::Arith { place, value, .. } => {
                values.push(value);
                places.push(place);
            }
            Stmt::Delete(place) => places.push(place),
            Stmt::Get(e)
            | Stmt::Go(GoTo::Card(e))
            | Stmt::Broadcast(e)
            | Stmt::Wait { time: e, .. }
            | Stmt::WaitUntil(e)
            | Stmt::Return(Some(e))
            | Stmt::If { cond: e, .. }
            | Stmt::Refresh(Some(e))
            | Stmt::Program { name: e, .. }
            | Stmt::ReadFile(e)
            | Stmt::GetUrl(e) => values.push(e),
            Stmt::Answer(e, more) => {
                values.push(e);
                values.extend(more);
            }
            Stmt::Ask { question, given } => {
                values.push(question);
                values.extend(given);
            }
            Stmt::Play(e) if !e.src.trim().eq_ignore_ascii_case("stop") => values.push(e),
            Stmt::Send { message, to } => {
                values.push(message);
                objects.extend(to);
            }
            Stmt::Repeat { kind, .. } => match kind {
                Repeat::Times(e) | Repeat::While(e) | Repeat::Until(e) => values.push(e),
                Repeat::With { from, to, .. } => values.extend([from, to]),
                Repeat::Forever => {}
            },
            Stmt::Visible { obj, .. } => objects.push(obj),
            Stmt::Window { obj, .. } => objects.extend(obj),
            Stmt::Extract { archive: a, to: b }
            | Stmt::CopyFile { from: a, to: b }
            | Stmt::WriteFile { text: a, path: b }
            | Stmt::Tell { text: a, program: b } => values.extend([a, b]),
            Stmt::Query { sql, args, into } => {
                values.push(sql);
                values.extend(args);
                places.extend(into);
            }
            Stmt::Call { args, .. } => values.extend(args),
            _ => {}
        }
        (values, places, objects)
    }

    /// Calls `f` on every call of a function of the app's own in it, but for the condition of a `repeat` or a
    /// `wait until`, which is worked out anew each time round.
    pub fn each_call<E>(&mut self, f: &mut impl FnMut(&mut Call) -> Result<(), E>) -> Result<(), E> {
        match self {
            Stmt::Put { value, into } => {
                value.each_call(f)?;
                into.iter_mut().try_for_each(|(_, p)| p.each_call(f))
            }
            Stmt::Set { place, value } | Stmt::Arith { place, value, .. } => {
                value.each_call(f)?;
                place.each_call(f)
            }
            Stmt::Delete(place) => place.each_call(f),
            Stmt::Get(e)
            | Stmt::Go(GoTo::Card(e))
            | Stmt::Broadcast(e)
            | Stmt::Wait { time: e, .. }
            | Stmt::Return(Some(e))
            | Stmt::If { cond: e, .. }
            | Stmt::Refresh(Some(e))
            | Stmt::Program { name: e, .. }
            | Stmt::ReadFile(e)
            | Stmt::GetUrl(e)
            | Stmt::Play(e)
            | Stmt::Repeat { kind: Repeat::Times(e), .. } => e.each_call(f),
            Stmt::Answer(e, more) => {
                e.each_call(f)?;
                more.iter_mut().try_for_each(|e| e.each_call(f))
            }
            Stmt::Ask { question, given } => {
                question.each_call(f)?;
                given.iter_mut().try_for_each(|e| e.each_call(f))
            }
            Stmt::Send { message, to } => {
                message.each_call(f)?;
                to.iter_mut().try_for_each(|o| o.each_call(f))
            }
            Stmt::Repeat { kind: Repeat::With { from: a, to: b, .. }, .. }
            | Stmt::Extract { archive: a, to: b }
            | Stmt::CopyFile { from: a, to: b }
            | Stmt::WriteFile { text: a, path: b }
            | Stmt::Tell { text: a, program: b } => {
                a.each_call(f)?;
                b.each_call(f)
            }
            Stmt::Visible { obj, .. } => obj.each_call(f),
            Stmt::Window { obj, .. } => obj.iter_mut().try_for_each(|o| o.each_call(f)),
            Stmt::Query { sql, args, into } => {
                sql.each_call(f)?;
                args.iter_mut().try_for_each(|e| e.each_call(f))?;
                into.iter_mut().try_for_each(|p| p.each_call(f))
            }
            Stmt::Call { args, .. } => args.iter_mut().try_for_each(|e| e.each_call(f)),
            _ => Ok(()),
        }
    }
}

/// Words of an expression that may stand before a parenthesis and call nothing.
const NO_CALL: [&str; 11] = ["and", "or", "not", "is", "in", "contains", "mod", "div", "the", "isin", "isa"];

/// Words that name a kind of widget in an object reference. Not `line`, which is a chunk word
/// (`line 2 of field "Notes"`): a line object is `widget "Divider"`.
const KINDS: [&str; 16] = [
    "field",
    "button",
    "widget",
    "checkbox",
    "slider",
    "dropdown",
    "image",
    "frame",
    "group",
    "table",
    "text",
    "rectangle",
    "ellipse",
    "polygon",
    "star",
    "path",
];

/// Words that name a kind too, but only before a name in quotes or in parentheses: people also call a
/// variable `list` or `input`.
const KINDS_BEFORE_A_NAME: [&str; 10] = ["window", "chart", "list", "toggle", "textinput", "input", "object", "shape", "link", "label"];

/// Parses a whole script: `on` and `function` handlers.
pub fn parse(source: &str) -> Result<Script, ScriptError> {
    let mut p = Parser::new(source)?;
    let mut handlers: Vec<Handler> = Vec::new();
    // `global score` above the handlers counts for each of them.
    let mut everywhere = Vec::new();
    while let Some(line) = p.lines.get(p.at) {
        let first = word(&line[0]);
        let kind = match first.as_deref() {
            Some("on") => HandlerKind::On,
            Some("function") => HandlerKind::Function,
            Some("global") => {
                everywhere.push(p.statement()?);
                continue;
            }
            _ => return Err(p.error(&line[0], "expected `on` or `function` to start a handler: every other line belongs inside one")),
        };
        handlers.push(p.handler(kind)?);
    }
    for h in handlers.iter_mut().filter(|_| !everywhere.is_empty()) {
        h.body.splice(0..0, everywhere.iter().cloned());
    }
    Ok(Script { handlers })
}

/// Parses statements with no handler around them: the Message Box and `Script` action blocks.
pub fn parse_statements(source: &str) -> Result<Vec<Line>, ScriptError> {
    let mut p = Parser::new(source)?;
    let body = p.block(&[])?;
    match p.lines.get(p.at) {
        Some(line) => Err(p.error(&line[0], "unexpected `end` or `else`")),
        None => Ok(body),
    }
}

/// The lower-cased word a token is, if it is one.
fn word(t: &Token) -> Option<String> {
    match &t.tok {
        Tok::Word(w) => Some(w.to_ascii_lowercase()),
        _ => None,
    }
}

fn is_word(t: Option<&Token>, w: &str) -> bool {
    t.is_some_and(|t| matches!(&t.tok, Tok::Word(x) if x.eq_ignore_ascii_case(w)))
}

struct Parser<'a> {
    src: &'a str,
    lines: Vec<Vec<Token>>,
    at: usize,
    /// The handlers of this script, in small letters: one may be called like a word of the language.
    own: Vec<String>,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Result<Self, ScriptError> {
        let tokens = lex(src).map_err(|e| ScriptError { line: e.line, message: e.message })?;
        let mut lines = Vec::new();
        let mut line = Vec::new();
        for t in tokens {
            if t.tok == Tok::Newline {
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                }
            } else {
                line.push(t);
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        let own = lines.iter().filter(|l| is_word(l.first(), "on")).filter_map(|l| l.get(1).and_then(word)).collect();
        Ok(Parser { src, lines, at: 0, own })
    }

    fn error(&self, t: &Token, message: &str) -> ScriptError {
        ScriptError { line: t.line, message: message.to_string() }
    }

    fn text(&self, t: &Token) -> &'a str {
        self.src.get(t.start..t.end).unwrap_or("")
    }

    fn handler(&mut self, kind: HandlerKind) -> Result<Handler, ScriptError> {
        let line = self.lines[self.at].clone();
        if line.get(1).and_then(word).is_none() {
            return Err(self.error(&line[0], "expected a handler name after `on`"));
        }
        let name = self.text(&line[1]).to_string();
        let params = split_commas(&line[2..])
            .into_iter()
            .map(|p| match p {
                [t] if word(t).is_some() => Ok(self.text(t).to_ascii_lowercase()),
                _ => Err(ScriptError { line: line[0].line, message: "parameters must be names separated by commas".into() }),
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.at += 1;
        let body = self.block(&["end"])?;
        let Some(end) = self.lines.get(self.at) else {
            return Err(ScriptError { line: line[0].line, message: format!("missing `end {name}`") });
        };
        if !is_word(end.get(1), &name) || end.len() != 2 || !is_word(end.first(), "end") {
            return Err(self.error(&end[0], &format!("expected `end {name}`")));
        }
        self.at += 1;
        Ok(Handler { kind, name, params, body, line: line[0].line })
    }

    /// Statements up to (not including) a line starting with one of `stops`, or the end.
    fn block(&mut self, stops: &[&str]) -> Result<Vec<Line>, ScriptError> {
        let mut out = Vec::new();
        while let Some(line) = self.lines.get(self.at) {
            let first = word(&line[0]).unwrap_or_default();
            if stops.contains(&first.as_str()) || first == "end" || first == "else" {
                break;
            }
            out.push(self.statement()?);
        }
        Ok(out)
    }

    fn statement(&mut self) -> Result<Line, ScriptError> {
        let toks = self.lines[self.at].clone();
        match word(&toks[0]).as_deref() {
            Some("if") => self.if_stmt(toks),
            Some("repeat") => self.repeat(&toks),
            _ => {
                self.at += 1;
                Ok(Line::new(toks[0].line, self.simple(&toks)?))
            }
        }
    }

    fn if_stmt(&mut self, toks: Vec<Token>) -> Result<Line, ScriptError> {
        let line = toks[0].line;
        let k = find_word(&toks, 1, &["then"]).ok_or_else(|| self.error(&toks[0], "expected `then` after the condition"))?;
        let cond = self.expr(&toks[1..k], &toks[0])?;
        if k + 1 == toks.len() {
            self.at += 1;
            let then = self.block(&[])?;
            let otherwise = self.else_part(line)?;
            return Ok(Line::new(line, Stmt::If { cond, then, otherwise }));
        }
        let then = vec![Line::new(line, self.simple(&toks[k + 1..])?)];
        self.at += 1;
        // An `else` that stands further out than this line is that of an `if` around it.
        let mine = |next: &[Token]| next.first().is_some_and(|e| self.indent(e) >= self.indent(&toks[0]));
        let otherwise = match self.lines.get(self.at) {
            Some(next) if is_word(next.first(), "else") && mine(next) => {
                let next = next.clone();
                if is_word(next.get(1), "if") {
                    self.lines[self.at] = next[1..].to_vec();
                    vec![self.if_stmt(next[1..].to_vec())?]
                } else if next.len() == 1 {
                    self.at += 1;
                    let body = self.block(&[])?;
                    self.end_of("if", line)?;
                    body
                } else {
                    self.at += 1;
                    vec![Line::new(next[0].line, self.simple(&next[1..])?)]
                }
            }
            _ => Vec::new(),
        };
        Ok(Line::new(line, Stmt::If { cond, then, otherwise }))
    }

    /// How far the line `t` is on is moved in.
    fn indent(&self, t: &Token) -> usize {
        let before = self.src.get(..t.start).unwrap_or("");
        let line = before.rfind(['\n', '\r']).map_or(before, |i| &before[i + 1..]);
        line.len() - line.trim_start().len()
    }

    /// After an `if` block: `end if`, `else` + block + `end if`, `else stmt` + `end if`, or
    /// `else if ...` (which ends with the same `end if`).
    fn else_part(&mut self, line: usize) -> Result<Vec<Line>, ScriptError> {
        let Some(next) = self.lines.get(self.at).cloned() else {
            return Err(ScriptError { line, message: "missing `end if`".into() });
        };
        if is_word(next.first(), "end") {
            self.end_of("if", line)?;
            return Ok(Vec::new());
        }
        // `else`
        if is_word(next.get(1), "if") {
            self.lines[self.at] = next[1..].to_vec();
            return Ok(vec![self.if_stmt(next[1..].to_vec())?]);
        }
        self.at += 1;
        let body = if next.len() == 1 { self.block(&[])? } else { vec![Line::new(next[0].line, self.simple(&next[1..])?)] };
        self.end_of("if", line)?;
        Ok(body)
    }

    /// Consumes `end <what>`.
    fn end_of(&mut self, what: &str, line: usize) -> Result<(), ScriptError> {
        match self.lines.get(self.at) {
            Some(end) if end.len() == 2 && is_word(end.first(), "end") && is_word(end.get(1), what) => {
                self.at += 1;
                Ok(())
            }
            Some(other) => Err(self.error(&other[0], &format!("expected `end {what}`"))),
            None => Err(ScriptError { line, message: format!("missing `end {what}`") }),
        }
    }

    fn repeat(&mut self, toks: &[Token]) -> Result<Line, ScriptError> {
        let line = toks[0].line;
        let rest = if is_word(toks.get(1), "for") { &toks[2..] } else { &toks[1..] };
        let kind = match rest.first().and_then(word).as_deref() {
            None if rest.is_empty() => Repeat::Forever,
            Some("forever") if rest.len() == 1 => Repeat::Forever,
            Some("while") => Repeat::While(self.expr(&rest[1..], &toks[0])?),
            Some("until") => Repeat::Until(self.expr(&rest[1..], &toks[0])?),
            Some("with") => {
                let var = rest.get(1).and_then(word).ok_or_else(|| self.error(&toks[0], "expected a variable after `repeat with`"))?;
                if !matches!(rest.get(2).map(|t| &t.tok), Some(Tok::Op(o)) if o == "=") {
                    return Err(self.error(&toks[0], "expected `=` after the variable"));
                }
                let to = find_word(rest, 3, &["to"]).ok_or_else(|| self.error(&toks[0], "expected `to` in `repeat with`"))?;
                let down = to > 3 && is_word(rest.get(to - 1), "down");
                let from_end = if down { to - 1 } else { to };
                Repeat::With { var, from: self.expr(&rest[3..from_end], &toks[0])?, to: self.expr(&rest[to + 1..], &toks[0])?, down }
            }
            _ => {
                let end = if is_word(rest.last(), "times") { rest.len() - 1 } else { rest.len() };
                Repeat::Times(self.expr(&rest[..end], &toks[0])?)
            }
        };
        self.at += 1;
        let body = self.block(&[])?;
        self.end_of("repeat", line)?;
        Ok(Line::new(line, Stmt::Repeat { kind, body }))
    }

    /// `open window "X"`, `close window`, `open or close window "X"`. A handler of the stack's own may be called `open`
    /// or `close`: these are about a window only with that word.
    fn window(&self, toks: &[Token]) -> Result<Option<Stmt>, ScriptError> {
        let (head, rest) = (&toks[0], &toks[1..]);
        let either = is_word(rest.first(), "or") && is_word(rest.get(1), "close");
        let (does, from) = match word(head).as_deref() {
            Some("open") if either => (Opens::Either, 2),
            Some("open") => (Opens::Open, 0),
            Some("close") => (Opens::Close, 0),
            _ => return Ok(None),
        };
        let named = rest.get(from..).unwrap_or_default();
        if !is_word(named.first(), "window") {
            return Ok(None);
        }
        let obj = if named.len() > 1 { Some(self.obj_all(named, head)?) } else { None };
        if obj.is_none() && does != Opens::Close {
            return Err(self.error(head, "expected `open window \"name\"`"));
        }
        Ok(Some(Stmt::Window { obj, does }))
    }

    /// `wait 2 seconds`, `wait for 30 ticks`, `wait until x > 3`.
    fn wait(&self, toks: &[Token]) -> Result<Stmt, ScriptError> {
        let (head, first) = (&toks[0], toks.get(1));
        if is_word(first, "until") && toks.len() > 2 {
            return Ok(Stmt::WaitUntil(self.expr(&toks[2..], head)?));
        }
        let from = if is_word(first, "for") { 2 } else { 1 };
        let ticks = match toks.last().and_then(word).unwrap_or_default().as_str() {
            "second" | "seconds" | "sec" | "secs" => false,
            "tick" | "ticks" => true,
            _ => return Err(self.error(head, "expected `wait <number> seconds`, `wait <number> ticks` or `wait until <condition>`")),
        };
        Ok(Stmt::Wait { time: self.expr(toks.get(from..toks.len() - 1).unwrap_or_default(), head)?, ticks })
    }

    fn simple(&self, toks: &[Token]) -> Result<Stmt, ScriptError> {
        let head = &toks[0];
        let rest = &toks[1..];
        let need = |what: &str| self.error(head, what);
        // `show` by itself shows nothing: it is the script's own `on show`.
        if rest.is_empty() && word(head).is_some_and(|w| self.own.contains(&w) && !["pass", "beep"].contains(&w.as_str())) {
            return Ok(Stmt::Call { name: self.text(head).to_string(), args: Vec::new() });
        }
        if let Some(window) = self.window(toks)? {
            return Ok(window);
        }
        Ok(match word(head).as_deref() {
            Some("put") => match find_word(toks, 1, &["into", "after", "before"]) {
                Some(k) => {
                    let prep = match word(&toks[k]).as_deref() {
                        Some("after") => Prep::After,
                        Some("before") => Prep::Before,
                        _ => Prep::Into,
                    };
                    Stmt::Put { value: self.expr(&toks[1..k], head)?, into: Some((prep, self.place(&toks[k + 1..], head)?)) }
                }
                None => Stmt::Put { value: self.expr(rest, head)?, into: None },
            },
            Some("set") => {
                let of = find_word(toks, 1, &["of"]).unwrap_or(1);
                let k = find_word(toks, of, &["to"]).ok_or_else(|| need("expected `set the <property> of <object> to <value>`"))?;
                Stmt::Set { place: self.place(&toks[1..k], head)?, value: self.expr(&toks[k + 1..], head)? }
            }
            Some("get") if is_word(rest.first(), "url") => Stmt::GetUrl(self.expr(&toks[2..], head)?),
            Some("get") => Stmt::Get(self.expr(rest, head)?),
            Some("read") if is_word(rest.first(), "file") => Stmt::ReadFile(self.expr(&toks[2..], head)?),
            Some(w @ ("extract" | "copy")) => {
                let skip = usize::from(is_word(rest.first(), if w == "extract" { "archive" } else { "file" }));
                let k = find_word(toks, 1 + skip, &["to"]).ok_or_else(|| need(&format!("expected `{w} <path> to <path>`")))?;
                let (a, b) = (self.expr(&toks[1 + skip..k], head)?, self.expr(&toks[k + 1..], head)?);
                if w == "extract" { Stmt::Extract { archive: a, to: b } } else { Stmt::CopyFile { from: a, to: b } }
            }
            Some("write") => {
                let k = find_word(toks, 1, &["to"])
                    .filter(|&k| is_word(toks.get(k + 1), "file"))
                    .ok_or_else(|| need("expected `write <text> to file <path>`"))?;
                Stmt::WriteFile { text: self.expr(&toks[1..k], head)?, path: self.expr(&toks[k + 2..], head)? }
            }
            Some("query") => {
                // `with` and `into` in either order; each part goes to where the other begins.
                let (with_at, into_at) = (find_word(toks, 1, &["with"]), find_word(toks, 1, &["into"]));
                let end = |at: usize| [with_at, into_at].into_iter().flatten().filter(|&k| k > at).min().unwrap_or(toks.len());
                let sql = self.expr(&toks[1..end(0)], head)?;
                let args = match with_at {
                    Some(w) => split_commas(&toks[w + 1..end(w)]).into_iter().map(|a| self.expr(a, head)).collect::<Result<_, _>>()?,
                    None => Vec::new(),
                };
                let into = into_at.map(|k| self.place(&toks[k + 1..end(k)], head)).transpose()?;
                Stmt::Query { sql, args, into }
            }
            Some("go") => Stmt::Go(self.go(rest, head)?),
            Some("send") => {
                let k = find_word(toks, 1, &["to"]).unwrap_or(toks.len());
                let message = match &toks[1..k] {
                    [t] if word(t).is_some() => Expr::literal(self.text(t), head.line),
                    m => self.expr(m, head)?,
                };
                if matches!(toks.get(k + 1..), Some([t]) if is_word(Some(t), "everyone") || is_word(Some(t), "all")) {
                    return Ok(Stmt::Broadcast(message));
                }
                if is_word(toks.get(k + 1), "program") && toks.len() > k + 2 {
                    return Ok(Stmt::Tell { text: message, program: self.expr(&toks[k + 2..], head)? });
                }
                let to = if k < toks.len() {
                    Some(self.whole(&toks[k + 1..], head)?.map_or_else(|| self.obj_all(&toks[k + 1..], head), Ok)?)
                } else {
                    None
                };
                Stmt::Send { message, to }
            }
            // A handler of one's own may be called `start` or `run`: only before `program` do they mean this.
            Some(w @ ("start" | "run" | "stop")) if is_word(rest.first(), "program") && rest.len() > 1 => {
                let does = match w {
                    "start" => Does::Start,
                    "run" => Does::Run,
                    _ => Does::Stop,
                };
                Stmt::Program { does, name: self.expr(&toks[2..], head)? }
            }
            Some("wait") => self.wait(toks)?,
            Some("pass") => Stmt::Pass,
            Some("exit") if is_word(rest.first(), "repeat") => Stmt::ExitRepeat,
            Some("exit") => Stmt::ExitHandler,
            Some("next") if is_word(rest.first(), "repeat") => Stmt::NextRepeat,
            Some("return") => Stmt::Return(if rest.is_empty() { None } else { Some(self.expr(rest, head)?) }),
            Some("global") => Stmt::Global(
                split_commas(rest)
                    .into_iter()
                    .map(|g| match g {
                        [t] if word(t).is_some() => Ok(self.text(t).to_ascii_lowercase()),
                        _ => Err(need("`global` takes names separated by commas")),
                    })
                    .collect::<Result<_, _>>()?,
            ),
            Some("answer") => {
                let end = find_word(toks, 1, &["with"]).unwrap_or(toks.len());
                // `with "Yes" or "No"`, and `with "Yes", "No"`.
                let mut choices = Vec::new();
                for some in split_commas(toks.get(end + 1..).unwrap_or_default()) {
                    let mut from = 0;
                    while from < some.len() {
                        let to = find_word(some, from, &["or"]).unwrap_or(some.len());
                        choices.push(self.expr(&some[from..to], head)?);
                        from = to + 1;
                    }
                }
                Stmt::Answer(self.expr(&toks[1..end], head)?, choices)
            }
            Some("ask") if !self.own.iter().any(|n| n == "ask") => {
                let end = find_word(toks, 1, &["with"]).unwrap_or(toks.len());
                let given = if end < toks.len() { Some(self.expr(&toks[end + 1..], head)?) } else { None };
                Stmt::Ask { question: self.expr(&toks[1..end], head)?, given }
            }
            Some(w @ ("show" | "hide")) => Stmt::Visible { obj: self.obj_all(rest, head)?, show: w == "show" },
            Some(w @ ("add" | "subtract")) => {
                let k = find_word(toks, 1, &[if w == "add" { "to" } else { "from" }])
                    .ok_or_else(|| need(&format!("expected `{w} <value> {} <container>`", if w == "add" { "to" } else { "from" })))?;
                let op = if w == "add" { ArithOp::Add } else { ArithOp::Subtract };
                Stmt::Arith { op, value: self.expr(&toks[1..k], head)?, place: self.place(&toks[k + 1..], head)? }
            }
            Some(w @ ("multiply" | "divide")) => {
                let k = find_word(toks, 1, &["by"]).ok_or_else(|| need(&format!("expected `{w} <container> by <value>`")))?;
                let op = if w == "multiply" { ArithOp::Multiply } else { ArithOp::Divide };
                Stmt::Arith { op, value: self.expr(&toks[k + 1..], head)?, place: self.place(&toks[1..k], head)? }
            }
            Some("delete") => match self.chunk_at(rest, 0, head)? {
                Some((part @ Place::Chunk { .. }, used)) if used == rest.len() => Stmt::Delete(part),
                _ => return Err(need("expected `delete <char, word, item or line> <number> of <container>`")),
            },
            Some("play") => {
                let from = if is_word(rest.first(), "sound") { 2 } else { 1 };
                Stmt::Play(self.expr(&toks[from..], head)?)
            }
            Some("beep") => Stmt::Beep,
            Some("refresh") => {
                let from = if is_word(rest.first(), "data") { 2 } else { 1 };
                Stmt::Refresh(if toks.len() > from { Some(self.expr(&toks[from..], head)?) } else { None })
            }
            // `call drawBoard 3` is `drawBoard 3`.
            Some("call") if rest.first().and_then(word).is_some() => return self.simple(rest),
            Some(_) => {
                let args = split_commas(rest).into_iter().map(|a| self.expr(a, head)).collect::<Result<_, _>>()?;
                Stmt::Call { name: self.text(head).to_string(), args }
            }
            None => return Err(need("expected a command such as `put`, `set`, `go` or a handler name")),
        })
    }

    fn go(&self, rest: &[Token], head: &Token) -> Result<GoTo, ScriptError> {
        let mut i = 0;
        while rest.get(i).is_some_and(|t| is_word(Some(t), "to") || is_word(Some(t), "the")) {
            i += 1;
        }
        let words: Vec<String> = rest[i..].iter().filter_map(word).collect();
        let only = |w: &[&str]| words.len() == rest.len() - i && words.iter().map(String::as_str).eq(w.iter().copied());
        Ok(match words.first().map(String::as_str) {
            Some("next") if only(&["next"]) || only(&["next", "card"]) => GoTo::Next,
            Some("prev" | "previous") if words.len() <= 2 && words.get(1).is_none_or(|w| w == "card") => GoTo::Previous,
            Some("first") if only(&["first"]) || only(&["first", "card"]) => GoTo::First,
            Some("last") if only(&["last"]) || only(&["last", "card"]) => GoTo::Last,
            Some("back") if words.len() == 1 => GoTo::Back,
            Some("card") => match &rest[i + 1..] {
                [t] if word(t).is_some() => GoTo::Card(Expr::literal(self.text(t), head.line)),
                e => GoTo::Card(self.expr(e, head)?),
            },
            _ if rest.len() > i => GoTo::Card(self.expr(&rest[i..], head)?),
            _ => return Err(self.error(head, "expected where to go: next, previous, first, last, back or card <name>")),
        })
    }

    /// A place that takes all of `toks`.
    fn place(&self, toks: &[Token], head: &Token) -> Result<Place, ScriptError> {
        if let Some((part @ Place::Chunk { .. }, used)) = self.chunk_at(toks, 0, head)?
            && used == toks.len()
        {
            return Ok(part);
        }
        if let Some((place, used)) = self.place_at(toks, 0, head)?
            && used == toks.len()
        {
            return Ok(place);
        }
        match toks {
            [t] if word(t).is_some() => Ok(Place::Var(self.text(t).to_ascii_lowercase())),
            _ => Err(self.error(head, "expected a container: a variable, field \"name\" or the <property> of <object>")),
        }
    }

    /// `the number of <chunks> in|of <source>` or `<chunk> n [to m] of <source>` at `toks[i]`.
    fn chunk_at(&self, toks: &[Token], i: usize, head: &Token) -> Result<Option<(Place, usize)>, ScriptError> {
        // the number of words in x
        if is_word(toks.get(i), "the")
            && is_word(toks.get(i + 1), "number")
            && is_word(toks.get(i + 2), "of")
            && let Some(kind) = toks.get(i + 3).and_then(word).and_then(|w| ChunkKind::from_word(&w))
            && (is_word(toks.get(i + 4), "in") || is_word(toks.get(i + 4), "of"))
            && let Some((of, used)) = self.source_at(toks, i + 5, head)?
        {
            return Ok(Some((Place::Count { kind, of: Box::new(of) }, 5 + used)));
        }
        let Some(kind) = toks.get(i).and_then(word).and_then(|w| ChunkKind::from_word(&w)) else { return Ok(None) };
        // A number, a name, or anything in parentheses: `item (i + 1) of x`. Gives where it ends.
        let index = |at: usize| match toks.get(at).map(|t| &t.tok) {
            Some(Tok::Number(_) | Tok::Word(_)) => Some(at + 1),
            Some(Tok::Op(o)) if o == "(" => group_end(toks, at).map(|end| end + 1),
            _ => None,
        };
        let Some(after) = index(i + 1) else { return Ok(None) };
        let from = self.expr(&toks[i + 1..after], head)?;
        let (to, of_at) = match index(after + 1).filter(|_| is_word(toks.get(after), "to")) {
            Some(end) => (Some(Box::new(self.expr(&toks[after + 1..end], head)?)), end),
            None => (None, after),
        };
        if !is_word(toks.get(of_at), "of") {
            return Ok(None);
        }
        let Some((of, used)) = self.source_at(toks, of_at + 1, head)? else { return Ok(None) };
        Ok(Some((Place::Chunk { kind, from: Box::new(from), to, of: Box::new(of) }, of_at + 1 - i + used)))
    }

    /// What a chunk is taken from: another chunk, an object or property, a text, or a variable.
    fn source_at(&self, toks: &[Token], i: usize, head: &Token) -> Result<Option<(Place, usize)>, ScriptError> {
        if let Some(found) = self.chunk_at(toks, i, head)? {
            return Ok(Some(found));
        }
        if let Some(found) = self.place_at(toks, i, head)? {
            return Ok(Some(found));
        }
        // `word 2 of the target`: what an expression would make of it.
        if is_word(toks.get(i), "the") && toks.get(i + 1).and_then(word).is_some() {
            return Ok(Some((Place::Value(Box::new(self.expr(&toks[i..i + 2], head)?)), 2)));
        }
        Ok(match toks.get(i).map(|t| &t.tok) {
            Some(Tok::Text(_) | Tok::Number(_)) => Some((Place::Value(Box::new(self.expr(&toks[i..i + 1], head)?)), 1)),
            Some(Tok::Word(w)) => Some((Place::Var(w.to_ascii_lowercase()), 1)),
            _ => None,
        })
    }

    /// A property or object reference starting at `toks[i]`, and how many tokens it took.
    fn place_at(&self, toks: &[Token], i: usize, head: &Token) -> Result<Option<(Place, usize)>, ScriptError> {
        let the = usize::from(is_word(toks.get(i), "the"));
        let p = i + the;
        if let Some(prop) = toks.get(p).and_then(word)
            && is_word(toks.get(p + 1), "of")
            && let Some((obj, used)) = self.obj_at(toks, p + 2, head)?.or_else(|| self.named_alone(toks, p + 2, head))
        {
            return Ok(Some((Place::Prop { prop, obj }, the + 2 + used)));
        }
        Ok(self.obj_at(toks, i, head)?.map(|(obj, used)| (Place::Obj(obj), used)))
    }

    /// `[this] card`, `card "Steps"`, `[this] background`, `[this] stack`: all of `toks`.
    fn whole(&self, toks: &[Token], head: &Token) -> Result<Option<Obj>, ScriptError> {
        let toks = &toks[usize::from(is_word(toks.first(), "this") || is_word(toks.first(), "the"))..];
        let Some(what) = toks.first().and_then(word).filter(|w| ["card", "background", "stack"].contains(&w.as_str())) else { return Ok(None) };
        Ok(match &toks[1..] {
            [] => Some(Obj::Whole { what, name: None }),
            [t] if what == "card" && matches!(t.tok, Tok::Text(_)) => Some(Obj::Whole { what, name: Some(Box::new(self.expr(&toks[1..], head)?)) }),
            _ => None,
        })
    }

    /// An object that takes all of `toks`.
    fn obj_all(&self, toks: &[Token], head: &Token) -> Result<Obj, ScriptError> {
        match self.obj_at(toks, 0, head)?.or_else(|| self.named_alone(toks, 0, head)) {
            Some((obj, used)) if used == toks.len() => Ok(obj),
            _ => Err(self.error(head, "expected an object: me, field \"name\", button \"name\" ...")),
        }
    }

    fn obj_at(&self, toks: &[Token], i: usize, head: &Token) -> Result<Option<(Obj, usize)>, ScriptError> {
        if is_word(toks.get(i), "me") {
            return Ok(Some((Obj::Me, 1)));
        }
        // `card field "x"` and `bg field "x"` name the same widgets as `field "x"`.
        let skip = usize::from(
            ["card", "bg", "background", "cd"].iter().any(|w| is_word(toks.get(i), w))
                && toks.get(i + 1).and_then(word).is_some_and(|k| KINDS.contains(&k.as_str())),
        );
        let k = i + skip;
        let Some(kind) = toks.get(k).and_then(word) else { return Ok(None) };
        let (known, near) = (KINDS.contains(&kind.as_str()), KINDS_BEFORE_A_NAME.contains(&kind.as_str()));
        if !known && !near {
            return Ok(None);
        }
        let (name, used) = match toks.get(k + 1).map(|t| &t.tok) {
            Some(Tok::Text(s)) => (Expr::literal(s, head.line), 1),
            // `button ("Card " & i)`: a name that is worked out.
            Some(Tok::Op(o)) if o == "(" => match group_end(toks, k + 1) {
                Some(end) => (self.expr(&toks[k + 1..=end], head)?, end - k),
                None => return Ok(None),
            },
            Some(Tok::Word(w)) if known && !is_word(toks.get(k + 2), "of") => (Expr { src: w.clone(), refs: Vec::new(), line: head.line }, 1),
            Some(Tok::Number(_)) if known => (self.expr(&toks[k + 1..k + 2], head)?, 1),
            _ => return Ok(None),
        };
        Ok(Some((Obj::Named { kind, name: Box::new(name) }, skip + 1 + used)))
    }

    /// An object given by its name alone, where nothing but an object can stand: `the width of "Circle"`,
    /// `hide the target`.
    fn named_alone(&self, toks: &[Token], i: usize, head: &Token) -> Option<(Obj, usize)> {
        if is_word(toks.get(i), "the") && is_word(toks.get(i + 1), "target") {
            let name = Expr { src: "target".into(), refs: Vec::new(), line: head.line };
            return Some((Obj::Named { kind: "object".into(), name: Box::new(name) }, 2));
        }
        let Some(Tok::Text(name)) = toks.get(i).map(|t| &t.tok) else { return None };
        Some((Obj::Named { kind: "object".into(), name: Box::new(Expr::literal(name, head.line)) }, 1))
    }

    /// `the random of 6`, `length of field "Name"`: a function of one value, as HyperTalk writes it. Gives the
    /// call as the formula writes it, and how many tokens it took; the places it reads go into `refs`.
    fn function_at(&self, toks: &[Token], i: usize, head: &Token, refs: &mut Vec<(String, Place)>) -> Result<Option<(String, usize)>, ScriptError> {
        let f = i + usize::from(is_word(toks.get(i), "the"));
        let Some(name) = toks.get(f).and_then(word).filter(|w| crate::formula::function_of(w) && is_word(toks.get(f + 1), "of")) else {
            return Ok(None);
        };
        let from = f + 2;
        let end = match toks.get(from).map(|t| &t.tok) {
            Some(Tok::Op(o)) if o == "(" => group_end(toks, from).map(|end| end + 1),
            Some(_) => match self.chunk_at(toks, from, head)? {
                Some((_, used)) => Some(from + used),
                None => Some(from + self.place_at(toks, from, head)?.map_or(1, |(_, used)| used)),
            },
            None => None,
        };
        let Some(end) = end else { return Ok(None) };
        let of = self.expr(&toks[from..end], head)?;
        Ok(Some((format!("{name}({})", adopt(of, refs)), end - i)))
    }

    /// `ellipse "Ball" touches rectangle "Paddle"`, `me is touching button "Go"`: both objects, and how many tokens it took.
    fn touches(&self, toks: &[Token], i: usize, head: &Token) -> Result<Option<(Obj, Obj, usize)>, ScriptError> {
        let object = |at: usize| Ok::<_, ScriptError>(self.obj_at(toks, at, head)?.or_else(|| self.named_alone(toks, at, head)));
        let Some((a, used)) = object(i)? else { return Ok(None) };
        let at = i + used;
        let from = if is_word(toks.get(at), "touches") {
            at + 1
        } else if is_word(toks.get(at), "is") && is_word(toks.get(at + 1), "touching") {
            at + 2
        } else {
            return Ok(None);
        };
        let Some((b, more)) = object(from)? else { return Err(self.error(head, "expected an object after `touches`")) };
        Ok(Some((a, b, from + more - i)))
    }

    /// `the target is [not] button "Plus"`: which object it is, never what the object says. Gives the
    /// comparison, the object and how many tokens it took.
    fn target_is(&self, toks: &[Token], i: usize, head: &Token) -> Result<Option<(&'static str, Obj, usize)>, ScriptError> {
        let the = usize::from(is_word(toks.get(i), "the"));
        if !is_word(toks.get(i + the), "target") {
            return Ok(None);
        }
        let at = i + the + 1;
        let (same, from) = match toks.get(at).map(|t| &t.tok) {
            Some(Tok::Word(w)) if w.eq_ignore_ascii_case("is") && is_word(toks.get(at + 1), "not") => ("<>", at + 2),
            Some(Tok::Word(w)) if w.eq_ignore_ascii_case("is") => ("=", at + 1),
            Some(Tok::Op(o)) if o == "=" => ("=", at + 1),
            Some(Tok::Op(o)) if o == "<>" || o == "!=" => ("<>", at + 1),
            _ => return Ok(None),
        };
        Ok(self.obj_at(toks, from, head)?.map(|(obj, used)| (same, obj, from + used - i)))
    }

    /// An expression from `toks`, object references replaced by placeholders.
    fn expr(&self, toks: &[Token], head: &Token) -> Result<Expr, ScriptError> {
        if toks.is_empty() {
            return Err(self.error(head, "expected a value"));
        }
        let mut src = String::new();
        let mut refs: Vec<(String, Place)> = Vec::new();
        let mut i = 0;
        while i < toks.len() {
            if !src.is_empty() {
                src.push(' ');
            }
            if let Some((call, used)) = self.function_at(toks, i, head, &mut refs)? {
                src.push_str(&call);
                i += used;
                continue;
            }
            if let Some((a, b, used)) = self.touches(toks, i, head)? {
                let name = format!("__o{}", refs.len());
                src.push_str(&name);
                refs.push((name, Place::Touches(a, b)));
                i += used;
                continue;
            }
            if let Some((same, obj, used)) = self.target_is(toks, i, head)? {
                let name = format!("__o{}", refs.len());
                src.push_str(&format!("target {same} {name}"));
                refs.push((name, Place::Prop { prop: "name".into(), obj }));
                i += used;
                continue;
            }
            if let Some((place, used)) = self.chunk_at(toks, i, head)?.map_or_else(|| self.place_at(toks, i, head), |c| Ok(Some(c)))? {
                let name = format!("__o{}", refs.len());
                src.push_str(&name);
                refs.push((name, place));
                i += used;
                continue;
            }
            // `clockTime(left)`: one of the app's own functions, as no other has that name.
            if toks.get(i).and_then(word).is_some_and(|w| !NO_CALL.contains(&w.as_str()) && !crate::formula::functions().contains(&w.as_str()))
                && matches!(toks.get(i + 1).map(|t| &t.tok), Some(Tok::Op(o)) if o == "(")
                && let Some(end) = group_end(toks, i + 1)
            {
                let args =
                    split_commas(&toks[i + 2..end]).into_iter().filter(|a| !a.is_empty()).map(|a| self.expr(a, head)).collect::<Result<_, _>>()?;
                let stands_in = format!("__o{}", refs.len());
                src.push_str(&stands_in);
                refs.push((stands_in, Place::Call(Call { name: self.text(&toks[i]).to_string(), args, gave: None })));
                i = end + 1;
                continue;
            }
            // HyperTalk's `is` and `is not` are the formula's `=` and `<>`; `is in` and `is a` have
            // operators of their own there.
            if is_word(toks.get(i), "is") {
                let not = is_word(toks.get(i + 1), "not");
                i += if not { 2 } else { 1 };
                let a_kind = |t: Option<&Token>| t.and_then(word).filter(|w| ["number", "integer", "text", "string"].contains(&w.as_str()));
                let (op, used) = if is_word(toks.get(i), "in") {
                    ("isin", 1)
                } else if let Some(kind) = a_kind(toks.get(i + 1)).filter(|_| is_word(toks.get(i), "a") || is_word(toks.get(i), "an")) {
                    // `(x isa "number") = false` reads the same whatever comes after it.
                    src.push_str(&format!("isa \"{kind}\"{}", if not { " = false" } else { "" }));
                    i += 2;
                    continue;
                } else {
                    (if not { "<>" } else { "=" }, 0)
                };
                i += used;
                if used == 0 {
                    src.push_str(op);
                    continue;
                }
                // `a is not in b`: what follows is one value, so the `not` can go after it.
                let end = value_end(toks, i);
                src.push_str(op);
                src.push(' ');
                let within = self.expr(&toks[i..end], head)?;
                src.push_str(&adopt(within, &mut refs));
                if not {
                    src.push_str(" = false");
                }
                i = end;
                continue;
            }
            // HyperTalk's `&&` joins with a space between; `!=` is `<>`.
            let op_at = |i: usize, o: &str| matches!(toks.get(i).map(|t| &t.tok), Some(Tok::Op(x)) if x == o);
            if op_at(i, "&") && op_at(i + 1, "&") {
                src.push_str("& \" \" &");
                i += 2;
                continue;
            }
            if op_at(i, "!=") {
                src.push_str("<>");
                i += 1;
                continue;
            }
            // `the date` reads the name `date`.
            if is_word(toks.get(i), "the") && toks.get(i + 1).and_then(word).is_some() {
                i += 1;
            }
            src.push_str(self.text(&toks[i]));
            i += 1;
        }
        Ok(Expr { src, refs, line: head.line })
    }
}

/// Where the group ends that the `(` at `toks[at]` opens.
fn group_end(toks: &[Token], at: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, t) in toks.iter().enumerate().skip(at) {
        match &t.tok {
            Tok::Op(o) if o == "(" => depth += 1,
            Tok::Op(o) if o == ")" => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Where the value that starts at `toks[from]` ends: at the next `and` or `or`, a comma, or a `)` that closes
/// something before it.
fn value_end(toks: &[Token], from: usize) -> usize {
    let mut depth = 0usize;
    for (i, t) in toks.iter().enumerate().skip(from) {
        match &t.tok {
            Tok::Op(o) if o == "(" => depth += 1,
            Tok::Op(o) if o == ")" && depth == 0 => return i,
            Tok::Op(o) if o == ")" => depth -= 1,
            Tok::Op(o) if o == "," && depth == 0 => return i,
            Tok::Word(w) if depth == 0 && (w.eq_ignore_ascii_case("and") || w.eq_ignore_ascii_case("or")) => return i,
            _ => {}
        }
    }
    toks.len()
}

/// The source of `e` as a part of a bigger expression: the places it reads get the next free names in `refs`.
fn adopt(e: Expr, refs: &mut Vec<(String, Place)>) -> String {
    let Ok(tokens) = lex(&e.src) else { return e.src };
    let mut out = String::new();
    for t in tokens.iter().filter(|t| t.tok != Tok::Newline) {
        if !out.is_empty() {
            out.push(' ');
        }
        let raw = e.src.get(t.start..t.end).unwrap_or("");
        match e.refs.iter().find(|(name, _)| name == raw) {
            Some((_, place)) => {
                let name = format!("__o{}", refs.len());
                out.push_str(&name);
                refs.push((name, place.clone()));
            }
            None => out.push_str(raw),
        }
    }
    out
}

/// The index of the first word in `words` at or after `from`, outside parentheses.
fn find_word(toks: &[Token], from: usize, words: &[&str]) -> Option<usize> {
    let mut depth = 0usize;
    for (i, t) in toks.iter().enumerate().skip(from) {
        match &t.tok {
            Tok::Op(o) if o == "(" => depth += 1,
            Tok::Op(o) if o == ")" => depth = depth.saturating_sub(1),
            Tok::Word(w) if depth == 0 && words.iter().any(|x| w.eq_ignore_ascii_case(x)) => return Some(i),
            _ => {}
        }
    }
    None
}

/// `toks` split at commas outside parentheses; nothing for no tokens.
fn split_commas(toks: &[Token]) -> Vec<&[Token]> {
    if toks.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let (mut depth, mut start) = (0usize, 0);
    for (i, t) in toks.iter().enumerate() {
        match &t.tok {
            Tok::Op(o) if o == "(" => depth += 1,
            Tok::Op(o) if o == ")" => depth = depth.saturating_sub(1),
            Tok::Op(o) if o == "," && depth == 0 => {
                out.push(&toks[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&toks[start..]);
    out
}

#[cfg(test)]
mod tests {
    use super::{ArithOp, Does, GoTo, Obj, Place, Prep, Repeat, Stmt, parse, parse_statements};

    #[test]
    fn handlers_statements_and_object_references() {
        let src = r#"
on mouseUp
  put field "count" * the price of me into field "total"
  set the label of button "OK" to "Done"
  if total > 10 then
    answer "big"
  else if total > 5 then
    beep
  else
    go to the next card
  end if
  repeat with i = 1 to 3
    add i to total
  end repeat
  doThing 1, "two"
end mouseUp

function double x
  return x * 2
end double
"#;
        let script = parse(src).unwrap();
        assert_eq!(script.handlers.len(), 2);
        let body = &script.handler("MOUSEUP").unwrap().body;
        let Stmt::Put { value, into: Some((Prep::Into, Place::Obj(Obj::Named { kind, .. }))) } = &body[0].stmt else { panic!("{:?}", body[0]) };
        assert_eq!(kind, "field");
        assert_eq!(value.src, "__o0 * __o1");
        assert!(matches!(&value.refs[1].1, Place::Prop { prop, obj: Obj::Me } if prop == "price"));
        assert!(matches!(&body[1].stmt, Stmt::Set { place: Place::Prop { prop, .. }, value } if prop == "label" && value.src == "\"Done\""));
        let Stmt::If { otherwise, .. } = &body[2].stmt else { panic!() };
        let Stmt::If { otherwise: inner, .. } = &otherwise[0].stmt else { panic!() };
        assert!(matches!(inner[0].stmt, Stmt::Go(GoTo::Next)));
        assert!(
            matches!(&body[3].stmt, Stmt::Repeat { kind: Repeat::With { var, down: false, .. }, body } if var == "i" && matches!(body[0].stmt, Stmt::Arith { op: ArithOp::Add, .. }))
        );
        assert!(matches!(&body[4].stmt, Stmt::Call { name, args } if name == "doThing" && args.len() == 2));
        assert_eq!(body[4].line, 15);
    }

    #[test]
    fn single_line_if_else_and_statements_without_handlers() {
        let lines = parse_statements("if x then put 1 into y\nelse put 2 into y\nput y\ngo card \"Results\"\nhide me").unwrap();
        assert_eq!(lines.len(), 4);
        assert!(matches!(&lines[0].stmt, Stmt::If { then, otherwise, .. } if then.len() == 1 && otherwise.len() == 1));
        assert!(matches!(&lines[1].stmt, Stmt::Put { into: None, .. }));
        assert!(matches!(&lines[2].stmt, Stmt::Go(GoTo::Card(e)) if e.src == "\"Results\""));
        assert!(matches!(&lines[3].stmt, Stmt::Visible { obj: Obj::Me, show: false }));
    }

    #[test]
    fn waiting_and_telling_everyone() {
        let lines = parse_statements(
            "wait 2 seconds\nwait for n * 2 ticks\nsend \"Ball kicked\" to everyone\nsend ballKicked to all\nsend mouseUp to button \"All\"",
        )
        .unwrap();
        assert!(matches!(&lines[0].stmt, Stmt::Wait { time, ticks: false } if time.src == "2"));
        assert!(matches!(&lines[1].stmt, Stmt::Wait { time, ticks: true } if time.src == "n * 2"));
        let until = parse_statements("wait until isRunning(\"a.exe\") or n > 3").unwrap();
        assert!(until[0].calls && matches!(&until[0].stmt, Stmt::WaitUntil(e) if e.calls()), "{until:?}");
        assert!(matches!(&lines[2].stmt, Stmt::Broadcast(m) if m.src == "\"Ball kicked\""));
        assert!(matches!(&lines[3].stmt, Stmt::Broadcast(m) if m.src == "\"ballKicked\""));
        assert!(matches!(&lines[4].stmt, Stmt::Send { to: Some(Obj::Named { .. }), .. }));
        for bad in ["wait", "wait 2", "wait seconds"] {
            assert!(parse_statements(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn programs_are_started_told_and_stopped_by_name() {
        let lines = parse_statements(
            "start program \"Player\"\nrun program which & \"x\"\nsend \"seek \" & 3 to program \"Player\"\nstop program \"Player\"\nstart 3\nsend \"Go\" to everyone",
        )
        .unwrap();
        assert!(matches!(&lines[0].stmt, Stmt::Program { does: Does::Start, name } if name.src == "\"Player\""));
        assert!(matches!(&lines[1].stmt, Stmt::Program { does: Does::Run, name } if name.src == "which & \"x\""));
        assert!(matches!(&lines[2].stmt, Stmt::Tell { text, program } if text.src == "\"seek \" & 3" && program.src == "\"Player\""));
        assert!(matches!(&lines[3].stmt, Stmt::Program { does: Does::Stop, .. }));
        assert!(matches!(&lines[4].stmt, Stmt::Call { name, .. } if name == "start"), "a handler of one's own");
        assert!(matches!(&lines[5].stmt, Stmt::Broadcast(_)));
    }

    #[test]
    fn one_object_touches_another() {
        let lines = parse_statements(
            "if ellipse \"Ball\" touches rectangle \"Paddle\" and vy > 0 then beep\nget not (me is touching button (\"Brick \" & i))",
        )
        .unwrap();
        let Stmt::If { cond, .. } = &lines[0].stmt else { panic!("{:?}", lines[0]) };
        assert_eq!(cond.src, "__o0 and vy > 0");
        assert!(matches!(&cond.refs[0].1, Place::Touches(Obj::Named { kind, .. }, Obj::Named { .. }) if kind == "ellipse"));
        assert!(matches!(&lines[1].stmt, Stmt::Get(e) if matches!(&e.refs[0].1, Place::Touches(Obj::Me, _))));
        assert!(parse_statements("get me touches 3").is_err());
    }

    #[test]
    fn repeat_counts_with_and_without_the_word_times() {
        let lines = parse_statements("repeat 3\nbeep\nend repeat\nrepeat 3 times\nbeep\nend repeat\nrepeat n\nbeep\nend repeat\nrepeat\nexit repeat\nend repeat\nrepeat forever\nexit repeat\nend repeat").unwrap();
        let kind = |i: usize| match &lines[i].stmt {
            Stmt::Repeat { kind, .. } => kind.clone(),
            other => panic!("{other:?}"),
        };
        for (i, times) in ["3", "3", "n"].into_iter().enumerate() {
            assert!(matches!(kind(i), Repeat::Times(e) if e.src == times), "{:?}", kind(i));
        }
        assert!(matches!((kind(3), kind(4)), (Repeat::Forever, Repeat::Forever)));
    }

    #[test]
    fn a_query_takes_its_values_and_its_place_in_either_order() {
        for code in ["query \"select 1\" with a, \"b\" into found", "query \"select 1\" into found with a, \"b\""] {
            let lines = parse_statements(code).unwrap();
            assert!(
                matches!(&lines[0].stmt, Stmt::Query { sql, args, into: Some(Place::Var(v)) } if v == "found" && args.len() == 2 && sql.src == "\"select 1\""),
                "{code}: {:?}",
                lines[0]
            );
        }
    }

    #[test]
    fn the_target_is_an_object_and_not_its_words() {
        let lines = parse_statements(
            "get the target is button \"Plus\" and x > 1\nget the target is not me\nget the target is \"Plus\"\nhide the target\nset the label of the target to \"Ok\"",
        )
        .unwrap();
        let get = |i: usize| match &lines[i].stmt {
            Stmt::Get(e) => e.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!(get(0).src, "target = __o0 and x > 1");
        assert!(matches!(&get(0).refs[0].1, Place::Prop { prop, obj: Obj::Named { kind, .. } } if prop == "name" && kind == "button"));
        assert_eq!(get(1).src, "target <> __o0");
        assert_eq!(get(2).src, "target = \"Plus\"");
        assert!(matches!(&lines[3].stmt, Stmt::Visible { obj: Obj::Named { name, .. }, show: false } if name.src == "target"));
        assert!(matches!(&lines[4].stmt, Stmt::Set { place: Place::Prop { obj: Obj::Named { name, .. }, .. }, .. } if name.src == "target"));
    }

    #[test]
    fn is_and_is_not_compare() {
        let lines = parse_statements("get field \"Name\" is not empty\nget x is 5 and y is not 6").unwrap();
        assert!(matches!(&lines[0].stmt, Stmt::Get(e) if e.src == "__o0 <> empty"));
        assert!(matches!(&lines[1].stmt, Stmt::Get(e) if e.src == "x = 5 and y <> 6"));
    }

    #[test]
    fn host_statements() {
        let lines = parse_statements(
            "extract \"media:app.zip\" to dest\ncopy file \"a\" to \"b\"\nwrite \"x\" & return to file dest & \"/log.txt\"\nquery \"SELECT * FROM t WHERE n = ?1\" with name, 2 into table \"Items\"\nquery \"DELETE FROM t\"\nget url \"https://example.com\"\nread file \"notes.txt\"",
        )
        .unwrap();
        assert!(matches!(&lines[0].stmt, Stmt::Extract { archive, .. } if archive.src == "\"media:app.zip\""));
        assert!(matches!(&lines[1].stmt, Stmt::CopyFile { .. }));
        assert!(matches!(&lines[2].stmt, Stmt::WriteFile { path, .. } if path.src == "dest & \"/log.txt\""));
        assert!(matches!(&lines[3].stmt, Stmt::Query { args, into: Some(Place::Obj(_)), .. } if args.len() == 2));
        assert!(matches!(&lines[4].stmt, Stmt::Query { args, into: None, .. } if args.is_empty()));
        assert!(matches!(&lines[5].stmt, Stmt::GetUrl(_)));
        assert!(matches!(&lines[6].stmt, Stmt::ReadFile(_)));
        assert!(parse_statements("write \"x\" to \"y\"").is_err());
    }

    #[test]
    fn errors_name_the_line() {
        assert_eq!(parse("on a\n put 1 into\nend a").unwrap_err().line, 2);
        assert_eq!(parse("on a\n if x\nend a").unwrap_err().message, "expected `then` after the condition");
        assert_eq!(parse("on a\n repeat 3\n end b").unwrap_err().message, "expected `end repeat`");
        assert_eq!(parse("on a\n put 1").unwrap_err().message, "missing `end a`");
        assert!(parse("put 1").unwrap_err().message.starts_with("expected `on` or `function` to start a handler"));
        // Whose `else` it is, is seen from how far it is moved in; an `else if` chain stays one.
        let body = |src: &str| parse(src).unwrap_or_else(|e| panic!("{src}: {e}")).handlers.remove(0).body;
        let nested = body("on a\n  if x then\n    if y then put 1 into z\n  else\n    put 2 into z\n  end if\n  put 3 into z\nend a");
        assert!(matches!(&nested[0].stmt, Stmt::If { then, otherwise, .. } if then.len() == 1 && otherwise.len() == 1) && nested.len() == 2);
        let chain = body("on a\n  if x then put 1 into z\n  else if y then put 2 into z\n  else put 3 into z\nend a");
        assert!(
            matches!(&chain[0].stmt, Stmt::If { otherwise, .. } if matches!(&otherwise[0].stmt, Stmt::If { otherwise, .. } if otherwise.len() == 1))
        );
        assert!(matches!(&body("on a\n  call b 1, 2\nend a")[0].stmt, Stmt::Call { name, args } if name == "b" && args.len() == 2));
        let script = parse("on openCard\n  show\nend openCard\non show\n  show me\nend show").unwrap();
        assert!(matches!(&script.handlers[0].body[0].stmt, Stmt::Call { name, .. } if name == "show"));
        assert!(matches!(&script.handlers[1].body[0].stmt, Stmt::Visible { obj: Obj::Me, show: true }));
        // A global above the handlers is every handler's.
        let script = parse("global a, b\non one\n put 1 into a\nend one\non two\nend two").unwrap();
        assert!(script.handlers.iter().all(|h| matches!(&h.body[0].stmt, Stmt::Global(names) if names == &["a", "b"])));
        assert!(parse_statements("end if").is_err());
    }
}
