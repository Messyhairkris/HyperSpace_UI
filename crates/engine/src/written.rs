//! A rule's actions written in the script language, and what is written read back into actions: the two ways to
//! say the same thing that *Write it instead* goes between.
//!
//! Neither way guesses. [`write`] reads what it wrote before it hands it over, and names the action that would
//! not come back the same. [`read`] makes blocks only when every line is one that a block says fully; else all of
//! it stays one script, because lines may lean on each other (`it`, variables, `exit`).

use hs_doc::{Action, CardId, CardRef, ObjectRef, Role, Stack, Widget, WidgetKind};
use hs_runtime::formula::{self, Val};
use hs_runtime::script::{self as ast, ChunkKind, Does, Expr, GoTo, Line, Obj, Opens, Place, Prep, ScriptError, Stmt};
use hs_runtime::script_lex::{Tok, lex};

use crate::cmd::browse::find_named;

/// The card a rule is on, where the objects it names are looked up.
#[derive(Clone, Copy)]
pub struct On<'a> {
    pub stack: &'a Stack,
    pub card: CardId,
}

impl On<'_> {
    fn widget(&self, r: &ObjectRef) -> Option<&Widget> {
        let id = match r {
            ObjectRef::Me => return None,
            ObjectRef::Widget { id } => *id,
            ObjectRef::Named { name } => find_named(self.stack, self.card, name)?,
        };
        self.stack.find_widget(id).map(|(_, w)| w)
    }

    /// Whether `put ... into` it changes its words and nothing else.
    fn holds_words(&self, r: &ObjectRef) -> bool {
        self.widget(r)
            .is_some_and(|w| w.role == Some(Role::TextInput) || (w.role.is_none() && matches!(w.kind, WidgetKind::Text | WidgetKind::Field)))
    }

    /// Whether it is written `window "Menu"`.
    fn is_window(&self, r: &ObjectRef) -> bool {
        matches!(r, ObjectRef::Named { .. }) && self.widget(r).is_some_and(Widget::is_window)
    }

    fn is_table(&self, r: &ObjectRef) -> bool {
        self.widget(r).is_some_and(|w| w.kind.holds_rows())
    }

    fn object(&self, r: &ObjectRef) -> Option<String> {
        Some(match r {
            ObjectRef::Me => "me".into(),
            ObjectRef::Widget { id } => format!("widget {}", id.0),
            ObjectRef::Named { name } if name.trim().is_empty() || name.contains(['"', '\n', '\r']) => return None,
            ObjectRef::Named { name } => {
                let kind = match self.widget(r).map(|w| w.kind) {
                    _ if self.widget(r).is_some_and(Widget::is_window) => "window",
                    _ if self.holds_words(r) => "field",
                    Some(WidgetKind::Button) => "button",
                    Some(WidgetKind::Checkbox) => "checkbox",
                    Some(WidgetKind::Slider) => "slider",
                    Some(WidgetKind::Dropdown) => "dropdown",
                    Some(WidgetKind::Image) => "image",
                    Some(WidgetKind::Table) => "table",
                    Some(WidgetKind::Chart) => "chart",
                    Some(WidgetKind::Group) => "group",
                    _ => "widget",
                };
                format!("{kind} \"{name}\"")
            }
        })
    }

    /// The statement that gives `r` other words.
    fn say(&self, r: &ObjectRef, value: &str) -> Option<String> {
        let object = self.object(r)?;
        Some(if self.holds_words(r) { format!("put {value} into {object}") } else { format!("set the text of {object} to {value}") })
    }

    fn line(&self, a: &Action) -> Option<String> {
        Some(match a {
            Action::GoToCard { target } => match target {
                CardRef::Next => "go to the next card".into(),
                CardRef::Previous => "go to the previous card".into(),
                CardRef::First => "go to the first card".into(),
                CardRef::Last => "go to the last card".into(),
                CardRef::Id { id } => format!("go to card {}", id.0),
                CardRef::Named { name } => format!("go to card {}", quoted(name)?),
            },
            Action::SetProperty { target, property, value: v } if property.eq_ignore_ascii_case("text") => self.say(target, &value(v)?)?,
            Action::SetProperty { target, property, value: v } => {
                let word = property.starts_with(|c: char| c.is_ascii_alphabetic()) && property.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                word.then(|| Some(format!("set the {property} of {} to {}", self.object(target)?, value(v)?)))??
            }
            Action::SetVisible { target, visible } => format!("{} {}", if *visible { "show" } else { "hide" }, self.object(target)?),
            Action::OpenWindow { window, toggle } if self.is_window(window) => {
                format!("open {}{}", if *toggle { "or close " } else { "" }, self.object(window)?)
            }
            Action::CloseWindow { window: None } => "close window".into(),
            Action::CloseWindow { window: Some(window) } if self.is_window(window) => format!("close {}", self.object(window)?),
            Action::OpenWindow { .. } | Action::CloseWindow { .. } => return None,
            Action::ShowMessage { text } => format!("answer {}", value(text)?),
            Action::Ask { question, given, into } => {
                let with = if given.is_empty() { String::new() } else { format!(" with {}", value(given)?) };
                let ask = format!("ask {}{with}", value(question)?);
                match into {
                    Some(to) => format!("{ask}\n{}", self.say(to, "it")?),
                    None => ask,
                }
            }
            Action::SendMessage { message, to } => {
                let to = to.as_ref().map_or_else(|| Some("everyone".to_string()), |to| self.object(to))?;
                format!("send {} to {to}", value(message)?)
            }
            Action::Wait { seconds } => {
                let n = seconds.trim();
                let plain = !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == '.');
                format!("wait {} seconds", if plain { n.to_string() } else { formula_of(n)? })
            }
            Action::WaitUntil { condition } => format!("wait until {}", spoken(&expression(without_sign(condition))?)?),
            Action::Call { call, give } => {
                let is_name = |n: &str| n.starts_with(|c: char| c.is_ascii_alphabetic()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                let last = give.iter().rposition(|g| !g.is_empty()).map_or(0, |n| n + 1);
                let values = give[..last].iter().map(|g| value(g)).collect::<Option<Vec<_>>>()?.join(", ");
                is_name(call.trim()).then(|| format!("{} {values}", call.trim()).trim_end().to_string())?
            }
            Action::PlaySound { media } if media.trim().eq_ignore_ascii_case("stop") => "play stop".into(),
            Action::PlaySound { media } => format!("play {}", value(media)?),
            Action::RunQuery { sql, into: None } => format!("query {}", quoted(sql)?),
            Action::RunQuery { sql, into: Some(to) } if self.is_table(to) => format!("query {} into {}", quoted(sql)?, self.object(to)?),
            Action::RefreshData { source } if source.trim().is_empty() => "refresh data".into(),
            Action::RefreshData { source } => format!("refresh data {}", value(source)?),
            Action::HttpRequest { method, url, body, into } if method.eq_ignore_ascii_case("GET") && body.is_empty() => {
                let get = format!("get url {}", value(url)?);
                match into {
                    Some(to) => format!("{get}\n{}", self.say(to, "it")?),
                    None => get,
                }
            }
            Action::CopyFile { from, to } => format!("copy file {} to {}", value(from)?, value(to)?),
            Action::ExtractArchive { archive, to } => format!("extract archive {} to {}", value(archive)?, value(to)?),
            Action::StartProgram { .. } | Action::TellProgram { .. } | Action::StopProgram { .. } => return program(a),
            Action::RunQuery { .. } | Action::HttpRequest { .. } => return None,
            Action::Script { code } => return ast::parse_statements(code).is_ok().then(|| code.trim_end().to_string()),
        })
    }

    /// The object, the property and the value of a statement that sets one.
    fn setting<'e>(&self, s: &'e Stmt) -> Result<Option<(ObjectRef, String, &'e Expr)>, ScriptError> {
        let (place, value) = match s {
            Stmt::Set { place, value } | Stmt::Put { value, into: Some((Prep::Into, place)) } => (place, value),
            _ => return Ok(None),
        };
        Ok(match place {
            Place::Prop { prop, obj } => object_of(obj)?.map(|of| (of, prop.clone(), value)),
            Place::Obj(obj) => object_of(obj)?.filter(|of| self.holds_words(of)).map(|of| (of, "text".into(), value)),
            _ => None,
        })
    }

    /// Where the second of `lines` puts `it`, what the first brought, and how many lines that makes of the two.
    fn it_goes_to(&self, lines: &[Line]) -> Result<(Option<ObjectRef>, usize), ScriptError> {
        let next = lines.get(1).map_or(Ok(None), |l| self.setting(&l.stmt))?;
        Ok(match next {
            Some((of, prop, v)) if prop == "text" && v.refs.is_empty() && v.src.trim().eq_ignore_ascii_case("it") => (Some(of), 2),
            _ => (None, 1),
        })
    }

    /// The action that says what the first of `lines` does, and how many of them it takes; none when no
    /// block says it.
    fn action(&self, lines: &[Line]) -> Result<Option<(Action, usize)>, ScriptError> {
        let Some(first) = lines.first() else { return Ok(None) };
        let one = |a: Option<Action>| Ok(a.map(|a| (a, 1)));
        match &first.stmt {
            Stmt::Go(to) => one(match to {
                GoTo::Next => Some(CardRef::Next),
                GoTo::Previous => Some(CardRef::Previous),
                GoTo::First => Some(CardRef::First),
                GoTo::Last => Some(CardRef::Last),
                GoTo::Back => None,
                GoTo::Card(e) => match constant(e)? {
                    Some(Val::Text(name)) => Some(CardRef::Named { name }),
                    Some(Val::Num(n)) if n >= 1.0 && n.fract() == 0.0 => Some(CardRef::Id { id: CardId(n as u64) }),
                    _ => None,
                },
            }
            .map(|target| Action::GoToCard { target })),
            Stmt::Set { .. } | Stmt::Put { .. } => {
                let Some((target, property, v)) = self.setting(&first.stmt)? else { return Ok(None) };
                one(value_of(v)?.map(|value| Action::SetProperty { target, property, value }))
            }
            Stmt::Visible { obj, show } => one(object_of(obj)?.map(|target| Action::SetVisible { target, visible: *show })),
            Stmt::Window { obj: None, .. } => one(Some(Action::CloseWindow { window: None })),
            Stmt::Window { obj: Some(obj), does } => one(object_of(obj)?.map(|window| match does {
                Opens::Close => Action::CloseWindow { window: Some(window) },
                Opens::Open | Opens::Either => Action::OpenWindow { window, toggle: *does == Opens::Either },
            })),
            Stmt::Answer(e, choices) if choices.is_empty() => one(value_of(e)?.map(|text| Action::ShowMessage { text })),
            Stmt::Ask { question, given } => {
                let given = given.as_ref().map_or(Ok(Some(String::new())), value_of)?;
                let Some((question, given)) = value_of(question)?.zip(given) else { return Ok(None) };
                let (into, lines) = self.it_goes_to(lines)?;
                Ok(Some((Action::Ask { question, given, into }, lines)))
            }
            Stmt::Broadcast(e) => one(value_of(e)?.map(|message| Action::SendMessage { message, to: None })),
            Stmt::Send { message, to: Some(to) } => {
                let (message, to) = (value_of(message)?, object_of(to)?);
                one(message.zip(to).map(|(message, to)| Action::SendMessage { message, to: Some(to) }))
            }
            Stmt::Wait { time, ticks: false } => one(match constant(time)? {
                Some(Val::Num(_)) => Some(time.src.trim().to_string()),
                _ => value_of(time)?,
            }
            .map(|seconds| Action::Wait { seconds })),
            Stmt::WaitUntil(e) => one(spoken(e).map(|condition| Action::WaitUntil { condition })),
            Stmt::Call { name, args } => {
                let give = args.iter().map(value_of).collect::<Result<Option<Vec<_>>, _>>()?;
                one(give.map(|give| Action::Call { call: name.clone(), give }))
            }
            Stmt::Play(e) if e.src.trim().eq_ignore_ascii_case("stop") => one(Some(Action::PlaySound { media: "stop".into() })),
            Stmt::Play(e) => one(value_of(e)?.map(|media| Action::PlaySound { media })),
            Stmt::Refresh(None) => one(Some(Action::RefreshData { source: String::new() })),
            Stmt::Refresh(Some(e)) => one(value_of(e)?.map(|source| Action::RefreshData { source })),
            Stmt::Program { does, name } => one(value_of(name)?.map(|program| match does {
                Does::Stop => Action::StopProgram { program },
                _ => Action::StartProgram { program, wait: *does == Does::Run },
            })),
            Stmt::Tell { text, program } => one(value_of(text)?.zip(value_of(program)?).map(|(text, program)| Action::TellProgram { program, text })),
            Stmt::Extract { archive, to } => one(value_of(archive)?.zip(value_of(to)?).map(|(archive, to)| Action::ExtractArchive { archive, to })),
            Stmt::CopyFile { from, to } => one(value_of(from)?.zip(value_of(to)?).map(|(from, to)| Action::CopyFile { from, to })),
            Stmt::Query { sql, args, into } if args.is_empty() => {
                let Some(Val::Text(sql)) = constant(sql)? else { return Ok(None) };
                one(match into {
                    None => Some(None),
                    Some(Place::Obj(obj)) => object_of(obj)?.filter(|of| self.is_table(of)).map(Some),
                    Some(_) => None,
                }
                .map(|into| Action::RunQuery { sql, into }))
            }
            Stmt::GetUrl(url) => {
                let Some(url) = value_of(url)? else { return Ok(None) };
                let get = |into| Action::HttpRequest { method: "GET".into(), url, body: String::new(), into };
                let (into, lines) = self.it_goes_to(lines)?;
                Ok(Some((get(into), lines)))
            }
            _ => Ok(None),
        }
    }
}

/// The line for an action about a program.
fn program(a: &Action) -> Option<String> {
    Some(match a {
        Action::StartProgram { program, wait } => format!("{} program {}", if *wait { "run" } else { "start" }, value(program)?),
        Action::TellProgram { program, text } => format!("send {} to program {}", value(text)?, value(program)?),
        Action::StopProgram { program } => format!("stop program {}", value(program)?),
        _ => return None,
    })
}

/// `actions` in the script language, a line or more for each; else the place of the first that it has no
/// words for.
pub fn write(on: On<'_>, actions: &[Action]) -> Result<String, usize> {
    let mut all = Vec::new();
    for (n, a) in actions.iter().enumerate() {
        let line = on.line(a).ok_or(n)?;
        if !matches!(a, Action::Script { .. }) {
            let back = read(on, &line, &[]).map_err(|_| n)?;
            if !matches!(back.as_slice(), [one] if alike(one, a)) {
                return Err(n);
            }
        }
        if !line.trim().is_empty() {
            all.push(line);
        }
    }
    Ok(all.join("\n"))
}

/// What `code` does, as actions: a block for each line when blocks can say all of it, else one script. An
/// action that is among those `before` keeps the words it had.
pub fn read(on: On<'_>, code: &str, before: &[Action]) -> Result<Vec<Action>, ScriptError> {
    let lines = ast::parse_statements(code)?;
    if code.trim().is_empty() {
        return Ok(Vec::new());
    }
    let whole = || vec![Action::Script { code: code.trim_end().to_string() }];
    if lines.is_empty() || code.lines().any(has_remark) {
        return Ok(whole());
    }
    let (mut all, mut left) = (Vec::new(), lines.as_slice());
    while !left.is_empty() {
        let Some((action, used)) = on.action(left)? else { return Ok(whole()) };
        all.push(before.iter().find(|b| alike(b, &action)).cloned().unwrap_or(action));
        left = &left[used..];
    }
    Ok(all)
}

/// Whether `line` has a remark (`-- why`), which a block has no place for.
fn has_remark(line: &str) -> bool {
    line.split('"').step_by(2).any(|outside| outside.contains("--"))
}

/// Whether two actions say the same, whatever the spaces in their formulas and the capitals of a property.
fn alike(a: &Action, b: &Action) -> bool {
    let tidy = |v: &str| match v.trim_start().strip_prefix('=') {
        Some(f) => expression(f).and_then(|e| value_of(&e).ok().flatten()).unwrap_or_else(|| v.to_string()),
        None => v.to_string(),
    };
    fn each(v: &mut serde_json::Value, tidy: &dyn Fn(&str) -> String) {
        match v {
            serde_json::Value::String(s) => *s = tidy(s),
            serde_json::Value::Array(a) => {
                a.iter_mut().for_each(|v| each(v, tidy));
                // What is left empty at the end is not given.
                while a.last().is_some_and(|v| v == "") {
                    a.pop();
                }
            }
            serde_json::Value::Object(o) => o.iter_mut().for_each(|(k, v)| {
                each(v, tidy);
                if let (true, serde_json::Value::String(s)) = (k == "condition", &mut *v) {
                    *s = expression(without_sign(s)).and_then(|e| spoken(&e)).unwrap_or_default();
                }
                if let (true, serde_json::Value::String(s)) = (k == "property" || k == "method", &mut *v) {
                    *s = s.to_lowercase();
                }
                if let (true, serde_json::Value::String(s)) = (["seconds", "source", "media", "program", "call"].contains(&k.as_str()), &mut *v) {
                    *s = s.trim().to_string();
                }
            }),
            _ => {}
        }
    }
    let plain = |a: &Action| {
        let mut v = serde_json::to_value(a).unwrap_or_default();
        // A script is itself, not a value.
        if !matches!(a, Action::Script { .. }) {
            each(&mut v, &tidy);
        }
        v
    };
    plain(a) == plain(b)
}

/// `text` as the script language quotes it, which has no quotes and no line ends inside quotes.
fn quoted(text: &str) -> Option<String> {
    if text.contains('\r') {
        return None;
    }
    let mut parts = Vec::new();
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            parts.push("return".to_string());
        }
        for (j, plain) in line.split('"').enumerate() {
            if j > 0 {
                parts.push("quote".into());
            }
            if !plain.is_empty() {
                parts.push(format!("\"{plain}\""));
            }
        }
    }
    Some(if parts.is_empty() { "\"\"".into() } else { parts.join(" & ") })
}

/// The one expression `src` is.
fn expression(src: &str) -> Option<Expr> {
    match ast::parse_statements(&format!("get {src}")).ok()?.pop()? {
        Line { stmt: Stmt::Get(e), .. } => Some(e),
        _ => None,
    }
}

/// What comes after the = of a formula, when it can stand in a script.
fn formula_of(value: &str) -> Option<String> {
    let f = value.trim_start().strip_prefix('=')?.trim();
    (!f.is_empty() && !f.contains(['\n', '\r'])).then(|| f.to_string())
}

/// A condition without the sign of a formula, which it may have.
fn without_sign(condition: &str) -> &str {
    condition.trim_start().strip_prefix('=').unwrap_or(condition).trim()
}

/// An action's value in the script language: a formula as it is, words in quotes.
fn value(v: &str) -> Option<String> {
    if v.trim_start().starts_with('=') { formula_of(v) } else { quoted(v) }
}

/// The value `e` always has, when it is about nothing.
fn constant(e: &Expr) -> Result<Option<Val>, ScriptError> {
    let named = |name: &str| {
        let text = match name {
            "empty" => "",
            "quote" => "\"",
            "space" => " ",
            "tab" => "\t",
            "return" | "cr" | "linefeed" => "\n",
            "comma" => ",",
            _ => return None,
        };
        Some(Val::Text(text.into()))
    };
    let names = formula::references(&e.src).map_err(|err| ScriptError { line: e.line, message: err.message })?;
    let fixed = e.refs.is_empty() && names.iter().all(|n| named(n).is_some());
    Ok(fixed.then(|| formula::evaluate(&e.src, &named).ok()).flatten())
}

/// `e` as an action's value: its words, or a formula. None for one that leans on the lines before it.
fn value_of(e: &Expr) -> Result<Option<String>, ScriptError> {
    if let Some(Val::Text(t)) = constant(e)?.filter(|v| !matches!(v, Val::Text(t) if t.trim_start().starts_with('='))) {
        return Ok(Some(t));
    }
    let Some(text) = spoken(e) else { return Ok(None) };
    let leans = lex(&text).is_ok_and(|all| all.iter().any(|t| matches!(&t.tok, Tok::Word(w) if w.eq_ignore_ascii_case("it"))));
    Ok((!leans).then(|| format!("= {text}")))
}

fn object_of(obj: &Obj) -> Result<Option<ObjectRef>, ScriptError> {
    Ok(match obj {
        Obj::Me => Some(ObjectRef::Me),
        Obj::Whole { .. } => None,
        Obj::Named { name, .. } => match constant(name)? {
            Some(Val::Text(name)) => Some(ObjectRef::Named { name }),
            _ if name.bare().is_some() => name.bare().map(|name| ObjectRef::Named { name: name.to_string() }),
            Some(Val::Num(n)) if n >= 1.0 && n.fract() == 0.0 => Some(ObjectRef::Widget { id: hs_doc::WidgetId(n as u64) }),
            _ => None,
        },
    })
}

/// An expression as somebody writes it, with the objects it reads back in their places.
pub(crate) fn spoken(e: &Expr) -> Option<String> {
    let mut out = String::new();
    // What came before: nothing, something that opens, an operator, a word, or a value.
    let mut tight = true;
    let mut after_value = false;
    let mut after_word = false;
    for t in lex(&e.src).ok()?.into_iter().filter(|t| t.tok != Tok::Newline) {
        let raw = &e.src[t.start..t.end];
        let put = match &t.tok {
            Tok::Word(w) => e.refs.iter().find(|(n, _)| n == w).map_or_else(|| Some(raw.to_string()), |(_, place)| spoken_place(place))?,
            _ => raw.to_string(),
        };
        let closes = matches!(raw, ")" | ",");
        let calls = raw == "(" && after_word;
        if !(tight || closes || calls || out.is_empty()) {
            out.push(' ');
        }
        out.push_str(&put);
        // A minus before a number belongs to it.
        tight = raw == "(" || (raw == "-" && !after_value);
        let logic = matches!(&t.tok, Tok::Word(w) if ["and", "or", "not", "mod"].iter().any(|k| w.eq_ignore_ascii_case(k)));
        after_word = matches!(t.tok, Tok::Word(_)) && !logic;
        after_value = raw == ")" || matches!(t.tok, Tok::Number(_) | Tok::Text(_)) || after_word;
    }
    Some(out)
}

pub(crate) fn spoken_place(place: &Place) -> Option<String> {
    let kind = |k: &ChunkKind| match k {
        ChunkKind::Char => "char",
        ChunkKind::Word => "word",
        ChunkKind::Item => "item",
        ChunkKind::Line => "line",
    };
    let object = |obj: &Obj| match obj {
        Obj::Me => Some("me".to_string()),
        Obj::Whole { what, name: None } => Some(what.clone()),
        Obj::Whole { what, name: Some(name) } => Some(format!("{what} {}", spoken(name)?)),
        Obj::Named { kind, name } => Some(format!("{kind} {}", spoken(name)?)),
    };
    Some(match place {
        Place::Var(name) => name.clone(),
        Place::Obj(obj) => object(obj)?,
        Place::Prop { prop, obj } => format!("the {prop} of {}", object(obj)?),
        Place::Chunk { kind: k, from, to, of } => {
            let to = to.as_ref().map_or_else(|| Some(String::new()), |to| Some(format!(" to {}", spoken(to)?)))?;
            format!("{} {}{to} of {}", kind(k), spoken(from)?, spoken_place(of)?)
        }
        Place::Count { kind: k, of } => format!("the number of {}s in {}", kind(k), spoken_place(of)?),
        Place::Value(e) => spoken(e)?,
        Place::Touches(a, b) => format!("{} touches {}", object(a)?, object(b)?),
        Place::Call(c) => format!("{}({})", c.name, c.args.iter().map(spoken).collect::<Option<Vec<_>>>()?.join(", ")),
    })
}

#[cfg(test)]
mod tests {
    use hs_doc::{Action, CardRef};
    use serde_json::{Value, json};

    use super::{On, read, write};
    use crate::Session;

    /// A card with something of each kind, and a second card.
    fn house() -> Session {
        let mut s = Session::untitled();
        let add = |s: &mut Session, p: Value| s.execute("widget.add", &p).unwrap()["id"].as_u64().unwrap();
        add(&mut s, json!({"kind": "text", "name": "Status", "props": {"text": "4"}}));
        add(&mut s, json!({"kind": "button", "name": "Go", "props": {"label": "Go"}}));
        add(&mut s, json!({"kind": "rectangle", "name": "Sea", "x": 10, "y": 20, "width": 30, "height": 40}));
        add(&mut s, json!({"kind": "table", "name": "Rows"}));
        add(&mut s, json!({"kind": "checkbox", "name": "Gift"}));
        s.execute("card.new", &json!({})).unwrap();
        s.execute("card.rename", &json!({"name": "Map"})).unwrap();
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        s
    }

    fn on(s: &Session) -> On<'_> {
        On { stack: s.stack(), card: s.current }
    }

    fn act(v: Value) -> Action {
        serde_json::from_value(v).unwrap()
    }

    fn named(name: &str) -> Value {
        json!({"object": "named", "name": name})
    }

    fn set(of: Value, property: &str, value: &str) -> Action {
        act(json!({"do": "setProperty", "target": of, "property": property, "value": value}))
    }

    fn said() -> Vec<(Action, &'static str)> {
        let me = || json!({"object": "me"});
        vec![
            (Action::GoToCard { target: CardRef::Next }, "go to the next card"),
            (Action::GoToCard { target: CardRef::Previous }, "go to the previous card"),
            (Action::GoToCard { target: CardRef::First }, "go to the first card"),
            (Action::GoToCard { target: CardRef::Last }, "go to the last card"),
            (Action::GoToCard { target: CardRef::Named { name: "Map".into() } }, "go to card \"Map\""),
            (Action::GoToCard { target: CardRef::Named { name: "12".into() } }, "go to card \"12\""),
            (Action::GoToCard { target: CardRef::Id { id: hs_doc::CardId(12) } }, "go to card 12"),
            (set(named("Status"), "text", "Ready"), "put \"Ready\" into field \"Status\""),
            (set(named("Status"), "text", ""), "put \"\" into field \"Status\""),
            (set(named("Status"), "text", "5"), "put \"5\" into field \"Status\""),
            (set(named("Status"), "text", "= 5"), "put 5 into field \"Status\""),
            (
                set(named("Status"), "text", "He said \"no\"\nand left"),
                "put \"He said \" & quote & \"no\" & quote & return & \"and left\" into field \"Status\"",
            ),
            (set(named("Go"), "label", "Stop"), "set the label of button \"Go\" to \"Stop\""),
            (set(named("Gift"), "checked", "true"), "set the checked of checkbox \"Gift\" to \"true\""),
            (set(named("Elsewhere"), "text", "x"), "set the text of widget \"Elsewhere\" to \"x\""),
            (set(json!({"object": "widget", "id": 3}), "left", "= 10"), "set the left of widget 3 to 10"),
            (set(me(), "left", "= the left of me + 10"), "set the left of me to the left of me + 10"),
            (set(me(), "top", "= -(the top of widget \"Sea\") * 2"), "set the top of me to -(the top of widget \"Sea\") * 2"),
            (set(me(), "text", "= if(a > 1, \"yes\", \"no\")"), "set the text of me to if(a > 1, \"yes\", \"no\")"),
            (set(me(), "text", "= word 2 of field \"Status\""), "set the text of me to word 2 of field \"Status\""),
            (act(json!({"do": "setVisible", "target": named("Sea"), "visible": false})), "hide widget \"Sea\""),
            (act(json!({"do": "setVisible", "target": me(), "visible": true})), "show me"),
            (Action::ShowMessage { text: "Hello -- there".into() }, "answer \"Hello -- there\""),
            (Action::ShowMessage { text: "= \"Total: \" & total".into() }, "answer \"Total: \" & total"),
            (act(json!({"do": "sendMessage", "message": "Ball kicked"})), "send \"Ball kicked\" to everyone"),
            (act(json!({"do": "sendMessage", "message": "Ball kicked", "to": named("Go")})), "send \"Ball kicked\" to button \"Go\""),
            (Action::Wait { seconds: "1.5".into() }, "wait 1.5 seconds"),
            (Action::Ask { question: "Your name?".into(), given: String::new(), into: None }, "ask \"Your name?\""),
            (Action::Ask { question: "How many?".into(), given: "= n + 1".into(), into: None }, "ask \"How many?\" with n + 1"),
            (Action::Wait { seconds: "= pause * 2".into() }, "wait pause * 2 seconds"),
            (Action::PlaySound { media: "Fog horn".into() }, "play \"Fog horn\""),
            (Action::PlaySound { media: "stop".into() }, "play stop"),
            (act(json!({"do": "runQuery", "sql": "DELETE FROM t WHERE a = 'x to y'"})), "query \"DELETE FROM t WHERE a = 'x to y'\""),
            (act(json!({"do": "runQuery", "sql": "SELECT 1", "into": named("Rows")})), "query \"SELECT 1\" into table \"Rows\""),
            (Action::RefreshData { source: String::new() }, "refresh data"),
            (Action::RefreshData { source: "Weather".into() }, "refresh data \"Weather\""),
            (Action::WaitUntil { condition: "not isRunning(\"a.exe\")".into() }, "wait until not isRunning(\"a.exe\")"),
            (Action::Call { call: "isRunning".into(), give: vec!["a.exe".into()] }, "isRunning \"a.exe\""),
            (Action::Call { call: "mine".into(), give: vec!["= n + 1".into(), "b".into()] }, "mine n + 1, \"b\""),
            (Action::Call { call: "drawBoard".into(), give: Vec::new() }, "drawBoard"),
            (Action::StartProgram { program: "Player".into(), wait: false }, "start program \"Player\""),
            (Action::StartProgram { program: "Backup".into(), wait: true }, "run program \"Backup\""),
            (Action::TellProgram { program: "Player".into(), text: "= \"seek \" & n".into() }, "send \"seek \" & n to program \"Player\""),
            (Action::StopProgram { program: "= which".into() }, "stop program which"),
            (act(json!({"do": "httpRequest", "method": "GET", "url": "https://x.org"})), "get url \"https://x.org\""),
            (
                act(json!({"do": "httpRequest", "method": "GET", "url": "https://x.org", "into": named("Status")})),
                "get url \"https://x.org\"\nput it into field \"Status\"",
            ),
            (Action::CopyFile { from: "a.txt".into(), to: "= folder & \"/b.txt\"".into() }, "copy file \"a.txt\" to folder & \"/b.txt\""),
            (Action::ExtractArchive { archive: "media:x.zip".into(), to: "out".into() }, "extract archive \"media:x.zip\" to \"out\""),
        ]
    }

    #[test]
    fn each_action_has_words_and_comes_back_from_them() {
        let s = house();
        for (action, words) in said() {
            assert_eq!(write(on(&s), std::slice::from_ref(&action)).as_deref(), Ok(words), "{action:?}");
            let back = read(on(&s), words, &[]).unwrap();
            assert_eq!(back, [action], "{words}");
        }
        // All of them, one after another.
        let (actions, words): (Vec<Action>, Vec<&str>) = said().into_iter().unzip();
        assert_eq!(write(on(&s), &actions).unwrap(), words.join("\n"));
        assert_eq!(read(on(&s), &words.join("\n"), &[]).unwrap(), actions);
    }

    #[test]
    fn what_has_no_words_is_named() {
        let s = house();
        let next = || Action::GoToCard { target: CardRef::Next };
        for odd in [
            json!({"do": "httpRequest", "method": "POST", "url": "https://x.org", "body": "a"}),
            json!({"do": "runQuery", "sql": "SELECT 1", "into": named("Status")}),
            json!({"do": "setProperty", "target": {"object": "me"}, "property": "Title text", "value": "x"}),
            json!({"do": "setProperty", "target": {"object": "me"}, "property": "", "value": "x"}),
            json!({"do": "setVisible", "target": named("a \"b\""), "visible": true}),
            json!({"do": "setVisible", "target": named(""), "visible": true}),
            json!({"do": "showMessage", "text": "= 1 +"}),
            json!({"do": "wait", "seconds": "soon"}),
            // The first `to` in it would be taken for the one between the files.
            json!({"do": "copyFile", "from": "= item 1 to 2 of field \"Status\"", "to": "b"}),
            json!({"do": "script", "code": "repeat forever"}),
        ] {
            assert_eq!(write(on(&s), &[next(), act(odd.clone()), next()]), Err(1), "{odd}");
        }
        assert_eq!(write(on(&s), &[]).as_deref(), Ok(""));
    }

    #[test]
    fn lines_that_lean_on_each_other_stay_one_script() {
        let s = house();
        for code in [
            "put 1 into x\nset the text of me to x",
            "query \"SELECT 1\"\nanswer it",
            "get url \"https://x.org\"\nanswer it",
            "go to the next card\nexit mouseUp",
            "if 1 = 1 then beep",
            "-- why\ngo to the next card",
            "go to the next card -- why",
            "add 1 to field \"Status\"",
            "put \"x\" into button \"Go\"",
            "put \"x\" after field \"Status\"",
            "wait 3 ticks",
            "go back",
            "send hello",
            "-- only this",
        ] {
            assert_eq!(read(on(&s), code, &[]).unwrap(), [Action::Script { code: code.into() }], "{code}");
        }
        assert_eq!(read(on(&s), " \n", &[]).unwrap(), []);
        for (code, line) in [("go to the next card\nput into", 2), ("answer 1 +", 1), ("answer \"a", 1)] {
            assert_eq!(read(on(&s), code, &[]).unwrap_err().line, line, "{code}");
        }
    }

    /// What was not touched is not reworded.
    #[test]
    fn a_formula_keeps_the_words_it_had() {
        let s = house();
        let mine = vec![
            Action::ShowMessage { text: "=the errorMessage&\"!\"".into() },
            set(json!({"object": "me"}), "Left", "=the  left of me+10"),
            Action::Wait { seconds: " 2 ".into() },
        ];
        let words = write(on(&s), &mine).unwrap();
        assert_eq!(words, "answer the errorMessage&\"!\"\nset the Left of me to the  left of me+10\nwait 2 seconds");
        let after = read(on(&s), &format!("{words}\ngo to the next card"), &mine).unwrap();
        assert_eq!((&after[..3], after.len()), (mine.as_slice(), 4));
        // Read anew, it is said tidily.
        let anew = read(on(&s), &words, &[]).unwrap();
        assert_eq!(anew[1], set(json!({"object": "me"}), "left", "= the left of me + 10"));
    }

    /// The point of it: blocks and their words do the same to a stack.
    #[test]
    fn both_ways_do_the_same() {
        let outside = ["httpRequest", "copyFile", "extractArchive", "refreshData", "runQuery", "startProgram", "tellProgram", "stopProgram"];
        for (action, words) in said() {
            let kind = serde_json::to_value(&action).unwrap()["do"].as_str().unwrap().to_string();
            if outside.contains(&kind.as_str()) {
                continue;
            }
            let run = |actions: Value| {
                let mut s = house();
                let me =
                    s.execute("widget.add", &json!({"kind": "text", "name": "Mine", "x": 5, "props": {"text": "one two"}})).unwrap()["id"].clone();
                s.execute(
                    "logic.set",
                    &json!({"target": "card", "rules": [{"event": "Ball kicked", "actions": [
                    {"do": "setProperty", "target": named("Status"), "property": "text", "value": "heard"}]}]}),
                )
                .unwrap();
                s.execute("widget.set", &json!({"id": me, "rules": [{"event": "mouseUp", "actions": actions}]})).unwrap();
                let ended = s.execute("message.send", &json!({"target": me, "message": "mouseUp"})).map_err(|_| "failed").map(|_| ());
                let said = format!("{:?}", s.output);
                let mut stack = s.stack().clone();
                stack.find_widget_mut(serde_json::from_value(me).unwrap()).unwrap().logic = hs_doc::Logic::default();
                (ended, stack, s.current, said)
            };
            let (as_block, as_script) = (run(json!([action])), run(json!([{"do": "script", "code": words}])));
            assert!(as_block == as_script, "{words}: {:?} {:?}, {:?} {:?}", as_block.0, as_block.3, as_script.0, as_script.3);
        }
    }
}
