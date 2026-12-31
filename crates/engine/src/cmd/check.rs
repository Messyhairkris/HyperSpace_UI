//! `stack.check`: what a stack will need and what will not work, before it is built or shared.
//!
//! Problems stop `stack-cli build`: a broken structure, a script or condition that does not
//! parse, or that names what is not there ([`super::names`]). Warnings do not: access the stack uses but does not ask for, a sound, archive or card
//! named in a script or block that the stack lacks, an agent's proposal nobody approved, a
//! plain-English rule still waiting for actions, a message of the stack's own that nothing hears
//! or nothing sends (most often a name spelt two ways), a key that looks written into the stack,
//! what will not work on the screen the stack is made for: too small to press, under its clock,
//! and words that are cut off or lie over others ([`super::fit`]).
//! The secrets its data sources need are listed: whoever uses the stack is asked for them.

use std::collections::BTreeSet;

use hs_doc::{Action, CardRef, Logic, ObjectRef, Stack};
use hs_runtime::script::{self as ast, Expr, GoTo, Line, Obj, Opens, Repeat, Stmt};
use hs_runtime::calls::Group;
use hs_runtime::shortcut::Shortcut;
use hs_runtime::{Target, is_event, is_key_message, same_message};
use serde_json::{Value, json};

use super::CommandSpec;
use super::browse::describe;
use crate::{Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "stack.try",
            "Try everything",
            "{seconds?: at most, default 5} (uses the stack as a person would, in a copy that reaches no file, no address and no sound: opens its cards, types in its fields, presses what can be pressed and lets time go by; returns {cards, pressed, cutShort, failed: [{card, when, why}]}; the stack itself stays as it is)",
            false,
            try_everything
        ),
        spec!(
            "stack.check",
            "Check stack",
            "{} (before building or sharing: {problems: [{object, message, id?: the widget, card?: the card}], warnings: [..], uses: [capability], asks: [capability], secrets: [{source, name, server}] each person using the stack gives on their own computer, programs: [{name, command, manner}] each person is asked to allow}; problems stop a build)",
            false,
            check
        ),
    ]
}

fn try_everything(s: &mut Session, p: &Value) -> Result<Value> {
    let most = super::params::opt_f64("stack.try", p, "seconds")?.unwrap_or(5.0).clamp(0.1, 60.0);
    let went = crate::tryout::try_out(s, s.file.clone(), std::time::Duration::from_secs_f64(most));
    let failed: Vec<Value> = went.faults.iter().map(|f| json!({"card": f.card, "when": f.when, "why": f.why})).collect();
    Ok(json!({"cards": went.cards, "pressed": went.pressed, "cutShort": went.cut_short, "failed": failed}))
}

#[derive(Default)]
struct Report {
    problems: Vec<Value>,
    warnings: Vec<Value>,
    /// capability -> the first object that uses it
    uses: Vec<(&'static str, String)>,
    /// Which object is meant by the words it is called here.
    whose: std::collections::BTreeMap<String, Target>,
}

/// Marks what is about looks and places, not about what is done.
fn of_looks(entry: &mut Value) {
    entry["layer"] = json!("design");
}

impl Report {
    /// What `t` is called, remembered.
    fn name(&mut self, stack: &Stack, t: Target) -> String {
        let who = if t == Target::Stack { "stack".to_string() } else { describe(stack, t) };
        self.whose.insert(who.clone(), t);
        who
    }

    fn entry(&self, object: &str, message: String) -> Value {
        let mut out = json!({"object": object, "message": message});
        match self.whose.get(object.split(", rule ").next().unwrap_or(object)) {
            Some(Target::Widget(id)) => out["id"] = json!(id.0),
            Some(Target::Card(id)) => out["card"] = json!(id.0),
            _ => {}
        }
        out
    }

    fn problem(&mut self, object: &str, message: String) {
        self.problems.push(self.entry(object, message));
    }
    fn warn(&mut self, object: &str, message: String) {
        self.warnings.push(self.entry(object, message));
    }
    fn uses(&mut self, capability: &'static str, object: &str) {
        if !self.uses.iter().any(|(c, _)| *c == capability) {
            self.uses.push((capability, object.to_string()));
        }
    }
}

/// The text of `e` when it is one string literal (`"Chime"`), else `None`.
fn literal(e: &Expr) -> Option<&str> {
    let s = e.src.trim();
    let inner = s.strip_prefix('"')?.strip_suffix('"')?;
    (e.refs.is_empty() && !inner.contains('"')).then_some(inner)
}

/// The stack's own messages, as its rules name them: those sent and those listened for, each once.
/// The editor offers them when a person names one.
pub fn messages(stack: &Stack) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut add = |l: &Logic| {
        for r in &l.rules {
            let sent = r.actions.iter().filter_map(|a| match a {
                Action::SendMessage { message, .. } if !message.trim_start().starts_with('=') => Some(message),
                _ => None,
            });
            for name in sent.chain([&r.event]) {
                if !name.trim().is_empty() && !is_event(name) && !names.iter().any(|n| same_message(n, name)) {
                    names.push(name.trim().to_string());
                }
            }
        }
    };
    add(&stack.logic);
    for b in &stack.backgrounds {
        add(&b.logic);
        b.widgets.iter().for_each(|w| w.walk(&mut |w| add(&w.logic)));
    }
    for c in &stack.cards {
        add(&c.logic);
        c.widgets.iter().for_each(|w| w.walk(&mut |w| add(&w.logic)));
    }
    names.sort_by_key(|n| n.to_lowercase());
    names
}

struct Checker<'a> {
    stack: &'a Stack,
    names: super::names::Names,
    media: &'a std::collections::BTreeMap<String, Vec<u8>>,
    report: Report,
    /// Messages sent by name, and by whom.
    sent: Vec<(String, String)>,
    /// Messages rules listen for, and whose rules.
    heard: Vec<(String, String)>,
    /// Handlers scripts have.
    handlers: Vec<String>,
    /// Something sends a message whose name is worked out as it runs.
    sends_any: bool,
    /// The connections something starts, tells or stops; and whether one is meant whose name is worked out.
    programs: Vec<String>,
    any_program: bool,
}

impl Checker<'_> {
    fn sound(&mut self, who: &str, name: &str) {
        let n = name.trim();
        if !n.eq_ignore_ascii_case("beep") && !n.eq_ignore_ascii_case("stop") && crate::script::media_named(self.media, n).is_none() {
            self.report.warn(who, format!("plays \"{n}\", which is not among the stack's media"));
        }
    }

    fn archive(&mut self, who: &str, name: &str) {
        if let Some(m) = name.strip_prefix("media:")
            && !self.media.contains_key(m)
        {
            self.report.warn(who, format!("extracts media \"{m}\", which the stack does not have"));
        }
    }

    fn card(&mut self, who: &str, name: &str) {
        let known = self.stack.cards.iter().any(|c| c.name.eq_ignore_ascii_case(name))
            || name.parse::<u64>().is_ok_and(|id| self.stack.cards.iter().any(|c| c.id.0 == id));
        if !known {
            self.report.warn(who, format!("goes to card \"{name}\", which does not exist"));
        }
    }

    /// Something opens `name`: it has to be a window somewhere.
    fn window(&mut self, who: &str, name: &str) {
        let mut called = Vec::new();
        let tops = self.stack.cards.iter().map(|c| &c.widgets).chain(self.stack.backgrounds.iter().map(|b| &b.widgets));
        tops.flatten().for_each(|w| w.walk(&mut |w| called.extend(w.name.eq_ignore_ascii_case(name).then_some(w.is_window()))));
        if !called.is_empty() && !called.contains(&true) {
            self.report.problem(who, format!("opens \"{name}\", which is no window: make its frame one, or show and hide it"));
        }
    }

    /// Something starts, tells or stops the program of the connection `name`, or of one whose name is worked out.
    fn program(&mut self, who: &str, name: Option<&str>) {
        self.report.uses("programs", who);
        let Some(name) = name else {
            self.any_program = true;
            return;
        };
        self.programs.push(name.trim().to_string());
        if name.trim().is_empty() {
            self.report.problem(who, "it does not say yet which program is meant".into());
        } else if self.stack.connection(name).is_none() {
            self.report.problem(who, format!("means the program \"{}\", and the stack has no connection of that name", name.trim()));
        }
    }

    /// The connections, and whether the stack is of the kind that may have them.
    fn connections(&mut self) -> Vec<Value> {
        let stack = self.stack;
        let mut found = Vec::new();
        for c in &stack.connections {
            let who = format!("connection \"{}\"", c.name);
            self.report.uses("programs", &who);
            found.push(json!({"name": c.name, "command": c.command(), "manner": c.manner}));
            if c.into.is_some_and(|id| stack.find_widget(id).is_none()) {
                self.report.problem(&who, "the object that shows what it says is not there any more".into());
            }
            if c.takes_orders() {
                let why = "it does whatever it is told, and some of that comes from the app: whoever uses the app can make it do anything on their computer";
                self.report.warn(&who, why.into());
            }
            for blank in c.blanks().into_iter().filter(|b| !self.names.known_anywhere(b)) {
                self.report.warn(&who, format!("is given {{{{{blank}}}}}, and nothing in the stack is called that"));
            }
            let used = c.at_start || c.every > 0 || self.any_program || self.programs.iter().any(|n| n.eq_ignore_ascii_case(c.name.trim()));
            if !used {
                self.report.warn(&who, "nothing starts it: let a button do it, with Start a program, or let it start with the app".into());
            }
        }
        if stack.works_with_computer {
            return found;
        }
        for (cap, who) in self.report.uses.clone() {
            let what = match cap {
                "files" | "programs" => format!("uses {cap}"),
                "look" => "asks about other programs".to_string(),
                "windows" => "takes windows of other programs in hand".to_string(),
                "shortcuts" => "waits for shortcuts in other programs".to_string(),
                _ => continue,
            };
            self.report.problem(&who, format!("{what}, and this stack plays inside HyperSpace, where there are none: in File > Connections you can make it one that works with this computer"));
        }
        found
    }

    fn lines(&mut self, who: &str, lines: &[Line]) {
        for l in lines {
            match &l.stmt {
                Stmt::Window { obj: Some(Obj::Named { name, .. }), does: Opens::Open | Opens::Either } => {
                    if let Some(n) = literal(name) {
                        self.window(who, n);
                    }
                }
                Stmt::If { then, otherwise, .. } => {
                    self.lines(who, then);
                    self.lines(who, otherwise);
                }
                Stmt::Repeat { kind, body } => {
                    if matches!(kind, Repeat::Forever) {
                        self.report.warn(who, format!("line {}: `repeat forever` stops only at `exit repeat` (or the runtime's limit)", l.line));
                    }
                    self.lines(who, body);
                }
                Stmt::Play(e) => {
                    self.report.uses("audio", who);
                    if let Some(n) = literal(e) {
                        self.sound(who, n);
                    }
                }
                Stmt::Beep => self.report.uses("audio", who),
                Stmt::Send { message, .. } | Stmt::Broadcast(message) => match literal(message) {
                    Some(m) => self.sent.push((who.to_string(), m.to_string())),
                    None => self.sends_any = true,
                },
                Stmt::Call { name, .. } => self.sent.push((who.to_string(), name.clone())),
                Stmt::Refresh(None) if self.names.handlers.contains("refresh") => {}
                Stmt::Refresh(_) => {
                    self.report.uses("network", who);
                    self.report.uses("database", who);
                }
                Stmt::Extract { archive, .. } => {
                    self.report.uses("files", who);
                    if let Some(a) = literal(archive) {
                        self.archive(who, a);
                    }
                }
                Stmt::CopyFile { .. } | Stmt::WriteFile { .. } | Stmt::ReadFile(_) => self.report.uses("files", who),
                Stmt::Program { name, .. } | Stmt::Tell { program: name, .. } => self.program(who, literal(name)),
                Stmt::Query { .. } => self.report.uses("database", who),
                Stmt::GetUrl(_) => self.report.uses("network", who),
                Stmt::Go(GoTo::Card(e)) => {
                    if let Some(n) = literal(e) {
                        self.card(who, n);
                    }
                }
                _ => {}
            }
        }
    }

    fn script(&mut self, who: &str, code: &str, whole: bool) {
        if code.trim().is_empty() {
            return;
        }
        let parsed = if whole {
            ast::parse(code).map(|s| {
                self.handlers.extend(s.handlers.iter().map(|h| h.name.clone()));
                s.handlers.into_iter().flat_map(|h| h.body).collect::<Vec<_>>()
            })
        } else {
            ast::parse_statements(code)
        };
        match parsed {
            Ok(lines) => self.lines(who, &lines),
            Err(e) => self.report.problem(who, format!("script line {}: {}", e.line, e.message)),
        }
    }

    fn logic(&mut self, at: Target, who: &str, logic: &Logic) {
        for (group, cap) in [(Group::Look, "look"), (Group::Windows, "windows")] {
            if crate::calls::uses(self.stack, logic, group) {
                self.report.uses(cap, who);
            }
        }
        self.shortcuts(who, logic);
        self.script(who, &logic.script, true);
        if let Ok(script) = ast::parse(&logic.script) {
            for (line, why) in self.names.script(self.stack, at, &script) {
                self.report.problem(who, format!("script line {line}: {why}"));
            }
        }
        for (prop, src) in &logic.formulas {
            for why in self.names.formula(self.stack, at, src) {
                self.report.problem(who, format!("the formula of its {prop}, `{}`: {why}", src.trim()));
            }
        }
        let place = at;
        for (i, rule) in logic.rules.iter().enumerate() {
            let at = format!("{who}, rule {}", i + 1);
            if rule.actions.is_empty() && !rule.english.trim().is_empty() {
                self.report.warn(&at, format!("\"{}\" is still waiting for actions: it does nothing", rule.english.trim()));
                continue;
            }
            if rule.proposed {
                self.report.warn(&at, "an agent's proposal that has not been approved: it does not run".into());
            } else if !rule.enabled {
                continue;
            }
            if same_message(&rule.event, "timer") && rule.every <= 0.0 {
                self.report.problem(&at, "a timer with no number of seconds: it never runs".into());
            }
            if is_key_message(&rule.event) && !rule.key.trim().is_empty() && !hs_runtime::message::is_key(&rule.key) {
                self.report.problem(&at, format!("waits for a key called \"{}\", which no keyboard has", rule.key.trim()));
            }
            if super::screen::has_no_key_for(self.stack, &rule.event) {
                let on = self.stack.screen.as_ref().map_or("the screen", |s| s.name.as_str());
                self.report.warn(&at, format!("waits for a key, and {on} has no keyboard"));
            }
            if rule.event.trim().is_empty() {
                self.report.warn(&at, "listens for a message that has no name yet".into());
            } else if !is_event(&rule.event) {
                self.heard.push((at.clone(), rule.event.trim().to_string()));
            }
            for why in self.names.rule(self.stack, place, rule) {
                self.report.problem(&at, why);
            }
            for a in &rule.actions {
                self.action(&at, a);
            }
        }
    }

    /// What it hears of shortcuts: each rule names one, and a script hears what rules name.
    fn shortcuts(&mut self, who: &str, logic: &Logic) {
        let mut any = false;
        for (i, r) in logic.rules.iter().enumerate().filter(|(_, r)| r.enabled && same_message(&r.event, "shortcut")) {
            any = true;
            let at = format!("{who}, rule {}", i + 1);
            match Shortcut::parse(&r.key) {
                _ if r.key.trim().is_empty() => self.report.problem(&at, "does not say yet which shortcut it waits for".into()),
                Err(why) => self.report.problem(&at, why),
                Ok(k) if k.is_everyday() => {
                    self.report.warn(&at, format!("waits for {k}, which most programs use: while this app is open it does nothing in them any more"));
                }
                Ok(_) => {}
            }
        }
        if any {
            self.report.uses("shortcuts", who);
        } else if crate::script::has_handler(&logic.script, "shortcut") && crate::shortcuts::named(self.stack).is_empty() {
            self.report.warn(who, "its script waits for shortcuts, and no rule names one: only those that a rule names are heard".into());
        }
    }

    fn action(&mut self, who: &str, a: &Action) {
        match a {
            Action::CopyFile { .. } => self.report.uses("files", who),
            Action::ExtractArchive { archive, .. } => {
                self.report.uses("files", who);
                if !archive.starts_with('=') {
                    self.archive(who, archive);
                }
            }
            Action::HttpRequest { .. } => self.report.uses("network", who),
            Action::RefreshData { source } => {
                self.report.uses("network", who);
                self.report.uses("database", who);
                if !source.is_empty() && !self.stack.sources.iter().any(|d| d.name.eq_ignore_ascii_case(source)) {
                    self.report.problem(who, format!("refreshes data source \"{source}\", which this stack does not have"));
                }
            }
            Action::SendMessage { message, .. } => {
                if message.trim_start().starts_with('=') {
                    self.sends_any = true;
                } else if message.trim().is_empty() {
                    self.report.problem(who, "a Send message block has no message to send".into());
                } else {
                    self.sent.push((who.to_string(), message.trim().to_string()));
                }
            }
            Action::StartProgram { program, .. } | Action::TellProgram { program, .. } | Action::StopProgram { program } => {
                self.program(who, (!program.trim_start().starts_with('=')).then_some(program));
            }
            Action::RunQuery { .. } => self.report.uses("database", who),
            Action::PlaySound { media } => {
                self.report.uses("audio", who);
                if !media.starts_with('=') {
                    self.sound(who, media);
                }
            }
            Action::GoToCard { target: CardRef::Named { name } } => self.card(who, name),
            Action::OpenWindow { window: ObjectRef::Named { name }, .. } => self.window(who, name),
            Action::Script { code } => self.script(who, code, false),
            _ => {}
        }
    }

    /// The data sources: a refresh needs the network and the database; returns the secrets they need.
    fn sources(&mut self) -> Vec<Value> {
        let mut secrets = Vec::new();
        for src in &self.stack.sources {
            let who = format!("data source \"{}\"", src.name);
            self.report.uses("network", &who);
            self.report.uses("database", &who);
            for place in super::sign_in::written_keys(src) {
                self.report.warn(
                    &who,
                    format!("{place} looks like a key written into the stack, where everyone who gets the stack can read it: write a name for it, like {{{{my key}}}}, and give the key itself in File > Data sources"),
                );
            }
            if let Some(why) = super::sign_in::exposed(src) {
                self.report.warn(&who, why);
            }
            let server = hs_runtime::secrets::origin(&src.url).unwrap_or_default();
            secrets.extend(src.secrets().into_iter().map(|name| json!({"source": src.name, "name": name, "server": server})));
        }
        secrets
    }

    /// Messages sent that nothing hears, and rules for messages nothing sends.
    fn messages(&mut self) {
        let (sent, heard) = (std::mem::take(&mut self.sent), std::mem::take(&mut self.heard));
        for (who, name) in &sent {
            let known = is_event(name)
                || self.names.calls.contains(&name.to_ascii_lowercase())
                || heard.iter().any(|(_, h)| same_message(h, name))
                || self.handlers.iter().any(|h| same_message(h, name));
            if !known {
                self.report.warn(who, format!("sends \"{name}\", which nothing in the stack listens for"));
            }
        }
        for (who, name) in heard.iter().filter(|_| !self.sends_any) {
            if !sent.iter().any(|(_, s)| same_message(s, name)) {
                self.report.warn(who, format!("listens for \"{name}\", which nothing in the stack sends"));
            }
        }
    }
}

/// Checks `s`'s stack; see the module documentation.
pub fn check_stack(s: &Session) -> Value {
    let stack = s.stack();
    let mut c = Checker {
        stack,
        names: super::names::Names::new(stack),
        media: &s.file.media,
        report: Report::default(),
        sent: Vec::new(),
        heard: Vec::new(),
        handlers: Vec::new(),
        sends_any: false,
        programs: Vec::new(),
        any_program: false,
    };
    match crate::calls::own(s) {
        Ok(all) => c.names.calls.extend(all.iter().map(|a| a.name.to_ascii_lowercase())),
        Err(why) => c.report.warn("stack", format!("its own calls cannot be read: {why}")),
    }
    for p in stack.problems() {
        c.report.problem("stack", p.to_string());
    }
    let mut look = |t: Target, logic: &Logic| {
        let who = c.report.name(stack, t);
        if logic.off {
            let words =
                if matches!(t, Target::Stack) { "its logic is switched off" } else { "its logic is switched off, and that of anything in it" };
            c.report.warn(&who, format!("{words}: none of it runs"));
        } else if !super::switch::is_silent(stack, t) {
            c.logic(t, &who, logic);
        }
    };
    look(Target::Stack, &stack.logic);
    for b in &stack.backgrounds {
        look(Target::Background(b.id), &b.logic);
        for w in &b.widgets {
            w.walk(&mut |w| look(Target::Widget(w.id), &w.logic));
        }
    }
    for card in &stack.cards {
        look(Target::Card(card.id), &card.logic);
        for w in &card.widgets {
            w.walk(&mut |w| look(Target::Widget(w.id), &w.logic));
        }
    }
    for (i, card) in stack.cards.iter().enumerate() {
        if stack.cards[..i].iter().any(|c| c.name.eq_ignore_ascii_case(&card.name)) {
            let who = c.report.name(stack, Target::Card(card.id));
            c.report.warn(&who, "another card has the same name: going there by name goes to the first".into());
        }
    }
    let behind = stack.backgrounds.iter().map(|b| &b.widgets);
    for w in stack.cards.iter().map(|c| &c.widgets).chain(behind).flatten().filter(|w| w.is_window()) {
        let (by, any) = super::windows::openers(stack, w.id);
        if by.is_empty() && !any {
            let who = c.report.name(stack, Target::Widget(w.id));
            c.report.warn(&who, "nothing opens this window: let a button do it, with Open a window".into());
        }
        if !super::windows::can_close(stack, w.id) {
            let who = c.report.name(stack, Target::Widget(w.id));
            c.report.warn(&who, "nothing closes this window once it is open: put a button in it that does, or let a click beside it close it".into());
        }
    }
    // An object on a background is seen on several cards, and said once.
    let mut said = BTreeSet::new();
    for r in stack.cards.iter().flat_map(|card| super::screen::remarks(stack, card.id)) {
        if said.insert((r.id, r.words.clone())) {
            let who = c.report.name(stack, Target::Widget(r.id));
            c.report.warn(&who, r.words);
            c.report.warnings.last_mut().map(of_looks);
        }
    }
    for (id, words) in stack.cards.iter().flat_map(|card| super::fit::remarks(&s.file, card.id)) {
        if said.insert((id, words.clone())) {
            let who = c.report.name(stack, Target::Widget(id));
            c.report.warn(&who, words);
            c.report.warnings.last_mut().map(of_looks);
        }
    }
    for family in crate::fonts::families(&s.file).iter().filter(|f| !f.here) {
        c.report.warn(
            "stack",
            format!("the font \"{}\" is not on this computer and not in the stack: its words are shown in the usual letters", family.name),
        );
        c.report.warnings.last_mut().map(of_looks);
    }
    c.messages();
    let secrets = c.sources();
    let programs = c.connections();
    let asks: BTreeSet<&str> = stack.requests.iter().map(String::as_str).collect();
    let mut report = c.report;
    for (cap, who) in report.uses.clone() {
        // A new stack has its own database and sound without asking; files and network it must ask for.
        if (cap == "network" || cap == "files" && stack.works_with_computer) && !asks.contains(cap) {
            report.warn(&who, format!("uses {cap} access, which the stack does not ask for (stack.set requests): it fails until the person allows it in File > Permissions"));
        }
    }
    json!({
        "problems": report.problems,
        "warnings": report.warnings,
        "uses": report.uses.iter().map(|(c, _)| *c).collect::<BTreeSet<_>>(),
        "asks": asks,
        "secrets": secrets,
        "programs": programs,
    })
}

fn check(s: &mut Session, _: &Value) -> Result<Value> {
    Ok(check_stack(s))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn a_message_spelt_two_ways_is_reported() {
        let mut s = Session::untitled();
        let b = s.execute("widget.add", &json!({"kind": "button", "name": "Kick", "props": {"label": "Kick"}})).unwrap()["id"].as_u64().unwrap();
        let send = |m: &str| json!([{"event": "mouseUp", "actions": [{"do": "sendMessage", "message": m}]}]);
        s.execute("logic.set", &json!({"target": b, "rules": send("Ball kickt")})).unwrap();
        s.execute("logic.set", &json!({"target": "card", "rules": [{"event": "Ball kicked", "actions": []}]})).unwrap();
        let r = s.execute("stack.check", &json!({})).unwrap();
        let said: Vec<&str> = r["warnings"].as_array().unwrap().iter().filter_map(|w| w["message"].as_str()).collect();
        assert_eq!(
            said,
            ["sends \"Ball kickt\", which nothing in the stack listens for", "listens for \"Ball kicked\", which nothing in the stack sends"]
        );
        assert_eq!(super::messages(s.stack()), ["Ball kicked", "Ball kickt"]);
        // Spelt alike, or heard by a script, there is nothing to say.
        s.execute("logic.set", &json!({"target": b, "rules": send("ball Kicked")})).unwrap();
        assert_eq!(s.execute("stack.check", &json!({})).unwrap()["warnings"], json!([]));
        s.execute("logic.set", &json!({"target": "card", "rules": [], "script": "on ballKicked\n  beep\nend ballKicked"})).unwrap();
        assert_eq!(s.execute("stack.check", &json!({})).unwrap()["warnings"], json!([]));
    }

    #[test]
    fn check_lists_secrets_and_notices_keys_written_into_the_stack() {
        let mut s = Session::untitled();
        s.execute(
            "data.source.set",
            &json!({"name": "W", "url": "http://house.local:8123/api", "headers": [{"name": "X-API-Key", "value": "{{my key}}"}]}),
        )
        .unwrap();
        s.execute("data.source.set", &json!({"name": "V", "url": "https://x.org/v?api_key=12345"})).unwrap();
        let r = s.execute("stack.check", &json!({})).unwrap();
        assert_eq!(r["secrets"], json!([{"source": "W", "name": "my key", "server": "http://house.local:8123"}]));
        assert_eq!((r["uses"].clone(), r["problems"].clone()), (json!(["database", "network"]), json!([])));
        let warned: Vec<String> = r["warnings"].as_array().unwrap().iter().map(|w| format!("{}: {}", w["object"], w["message"])).collect();
        assert_eq!(warned.len(), 2, "{warned:?}");
        assert!(warned[0].contains("W") && warned[0].contains("not https"), "{warned:?}");
        assert!(warned[1].contains("V") && warned[1].contains("`api_key` in the address") && warned[1].contains("{{my key}}"), "{warned:?}");
    }

    #[test]
    fn check_reports_what_a_stack_needs_and_lacks() {
        let mut s = Session::untitled();
        s.work_with_computer(true);
        let b = s.execute("widget.add", &json!({"kind": "button", "name": "Go"})).unwrap()["id"].as_u64().unwrap();
        s.execute(
            "logic.set",
            &json!({"target": b, "script": "on mouseUp\n  play \"Chime\"\n  if 1 then\n    extract \"media:payload.zip\" to \"out\"\n  end if\n  go to card \"Nowhere\"\nend mouseUp"}),
        )
        .unwrap();
        let rules = json!([
            {"event": "openCard", "english": "When the card opens, beep", "actions": [], "enabled": false},
            {"event": "openCard", "actions": [{"do": "httpRequest", "method": "GET", "url": "https://x"}]},
            {"event": "openCard", "condition": "x is (", "actions": []}
        ]);
        s.execute("logic.set", &json!({"target": "card", "rules": rules})).unwrap();
        let r = s.execute("stack.check", &json!({})).unwrap();
        let text = r.to_string();
        assert_eq!(r["uses"], json!(["audio", "files", "network"]));
        assert_eq!(r["problems"].as_array().unwrap().len(), 1, "{text}");
        assert!(text.contains("unexpected end of formula"), "{text}");
        for w in ["plays \\\"Chime\\\"", "media \\\"payload.zip\\\"", "card \\\"Nowhere\\\"", "uses files access", "uses network access"] {
            assert!(text.contains(w), "missing {w} in {text}");
        }
        assert!(text.contains("button \\\"Go\\\""));
        // Asking for files and network, and carrying the media, clears those warnings.
        s.execute("stack.set", &json!({"requests": ["files", "network"]})).unwrap();
        s.file.media.insert("chime.wav".into(), vec![0]);
        s.file.media.insert("payload.zip".into(), vec![0]);
        let again = s.execute("stack.check", &json!({})).unwrap().to_string();
        for w in ["Chime", "payload.zip", "uses files", "uses network"] {
            assert!(!again.contains(w), "{w} still in {again}");
        }
        // One that plays inside HyperSpace has no files, whatever it asks for.
        s.work_with_computer(false);
        let r = s.execute("stack.check", &json!({})).unwrap();
        assert!(r["problems"].to_string().contains("uses files, and this stack plays inside HyperSpace"), "{r}");
    }
}
