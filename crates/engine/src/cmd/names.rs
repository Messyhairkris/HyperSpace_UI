//! For `stack.check`: what a script, a rule or a formula names that is not there. The language finds that out
//! only when the line runs, which may be the day after the app was given away; here every expression is looked at
//! beforehand: whether it can be worked out, whether each name in it means something where it stands, and whether
//! the objects it is about are on the card.

use std::collections::{BTreeMap, BTreeSet};

use hs_doc::{Action, CardId, Logic, ObjectRef, Owner, Stack, Widget};
use hs_runtime::script::{self as ast, Expr, Line, Obj, Place, Repeat, Stmt};
use hs_runtime::{Target, formula};

/// The names of all objects by card, in small letters, and every global the stack's scripts declare.
pub(super) struct Names {
    cards: BTreeMap<CardId, BTreeSet<String>>,
    all: BTreeSet<String>,
    globals: BTreeSet<String>,
    /// The handlers its scripts have, in small letters.
    pub(super) handlers: BTreeSet<String>,
    /// What can be called besides ([`crate::calls`]), in small letters.
    pub(super) calls: BTreeSet<String>,
}

/// What a handler, or a block of statements, has of its own.
#[derive(Default)]
struct Own {
    variables: BTreeSet<String>,
    globals: BTreeSet<String>,
    /// It goes to another card: what comes after may be about objects there.
    goes: bool,
    /// It may read every global: a condition or an action's value, which have no place to declare one.
    any_global: bool,
}

/// Calls `f` on every statement in `lines`, those inside others too.
pub(super) fn each_line(lines: &[Line], f: &mut impl FnMut(&Line)) {
    for l in lines {
        f(l);
        match &l.stmt {
            Stmt::If { then, otherwise, .. } => {
                each_line(then, f);
                each_line(otherwise, f);
            }
            Stmt::Repeat { body, .. } => each_line(body, f),
            _ => {}
        }
    }
}

/// The variable a place is, or is a part of.
fn variable(p: &Place) -> Option<&str> {
    match p {
        Place::Var(name) => Some(name),
        Place::Chunk { of, .. } => variable(of),
        _ => None,
    }
}

/// The name an object is given by when it is written there: `button "Go"`, and `button Go`.
fn written(name: &Expr) -> Option<String> {
    if let Some(bare) = name.bare() {
        return Some(bare.to_ascii_lowercase());
    }
    match formula::evaluate(&name.src, &|_| None) {
        Ok(formula::Val::Text(t)) if name.refs.is_empty() => Some(t.to_ascii_lowercase()),
        _ => None,
    }
}

/// The objects a formula is about, by name in small letters: those it names plainly and those it calls
/// `field "Price"`. It is worked out after them.
pub(crate) fn read_by(src: &str) -> Vec<String> {
    fn places(e: &Expr, out: &mut Vec<String>) {
        out.extend(formula::references(&e.src).unwrap_or_default().into_iter().filter(|n| !n.starts_with("__o")));
        e.refs.iter().for_each(|(_, p)| place(p, out));
    }
    fn place(p: &Place, out: &mut Vec<String>) {
        match p {
            Place::Var(name) => out.push(name.clone()),
            Place::Obj(Obj::Named { name, .. }) | Place::Prop { obj: Obj::Named { name, .. }, .. } => out.extend(written(name)),
            Place::Chunk { of, from, .. } => {
                places(from, out);
                place(of, out);
            }
            Place::Count { of, .. } => place(of, out),
            Place::Value(e) => places(e, out),
            Place::Touches(a, b) => {
                place(&Place::Obj(a.clone()), out);
                place(&Place::Obj(b.clone()), out);
            }
            Place::Call(c) => c.args.iter().for_each(|e| places(e, out)),
            _ => {}
        }
    }
    let inner = src.trim_start().strip_prefix('=').unwrap_or(src);
    let mut out = Vec::new();
    match ast::parse_statements(&format!("get {inner}")).as_deref() {
        Ok([Line { stmt: Stmt::Get(e), .. }]) => places(e, &mut out),
        _ => out = formula::references(src).unwrap_or_default(),
    }
    out
}

impl Names {
    pub(super) fn new(stack: &Stack) -> Names {
        let names = |widgets: &[Widget], out: &mut BTreeSet<String>| {
            widgets.iter().for_each(|w| {
                w.walk(&mut |w| {
                    out.insert(w.name.to_ascii_lowercase());
                });
            });
        };
        let mut cards = BTreeMap::new();
        for c in &stack.cards {
            let mut here = BTreeSet::new();
            names(&c.widgets, &mut here);
            if let Some(b) = stack.background(c.background) {
                names(&b.widgets, &mut here);
            }
            cards.insert(c.id, here);
        }
        let mut globals = BTreeSet::new();
        let mut declared = |lines: &[Line]| {
            each_line(lines, &mut |l| {
                if let Stmt::Global(names) = &l.stmt {
                    globals.extend(names.iter().cloned());
                }
            });
        };
        let mut handlers = BTreeSet::new();
        let mut logic = |l: &Logic| {
            if let Ok(script) = ast::parse(&l.script) {
                script.handlers.iter().for_each(|h| declared(&h.body));
                handlers.extend(script.handlers.iter().map(|h| h.name.to_ascii_lowercase()));
            }
            for a in l.rules.iter().flat_map(|r| &r.actions) {
                if let Action::Script { code } = a
                    && let Ok(lines) = ast::parse_statements(code)
                {
                    declared(&lines);
                }
            }
        };
        logic(&stack.logic);
        for (l, widgets) in stack.backgrounds.iter().map(|b| (&b.logic, &b.widgets)).chain(stack.cards.iter().map(|c| (&c.logic, &c.widgets))) {
            logic(l);
            widgets.iter().for_each(|w| w.walk(&mut |w| logic(&w.logic)));
        }
        let calls = hs_runtime::calls::KNOWN.iter().map(|l| l.name.to_ascii_lowercase()).collect();
        Names { all: cards.values().flatten().cloned().collect(), cards, globals, handlers, calls }
    }

    /// Whether an object on any card, or a global, is called `name`.
    pub(super) fn known_anywhere(&self, name: &str) -> bool {
        let name = name.trim().to_ascii_lowercase();
        self.all.contains(&name) || self.globals.contains(&name)
    }

    /// Whether `name` is an object that logic of `at` can reach on the card shown: `Err` says why not.
    fn object(&self, stack: &Stack, at: Target, name: &str, goes: bool) -> Result<(), String> {
        let card = match at {
            Target::Card(c) => Some(c),
            Target::Widget(id) => match stack.find_widget(id) {
                Some((Owner::Card(c), _)) => Some(c),
                _ => None,
            },
            _ => None,
        };
        let here = card.and_then(|c| self.cards.get(&c)).filter(|_| !goes).unwrap_or(&self.all);
        // An object given by its number.
        if here.contains(name) || name.parse::<u64>().is_ok() {
            return Ok(());
        }
        let there = self.cards.iter().find(|(_, names)| names.contains(name)).and_then(|(c, _)| stack.card(*c));
        Err(match there {
            Some(c) => format!("\"{name}\" is on the card \"{}\", and only what is on the card shown can be reached: keep it in a global", c.name),
            None => format!("there is no object called \"{name}\""),
        })
    }

    fn value(&self, stack: &Stack, at: Target, own: &Own, e: &Expr, out: &mut Vec<String>) {
        if let Err(why) = formula::check(&e.src) {
            out.push(self.plain(e, &why.message));
        } else {
            for name in formula::references(&e.src).unwrap_or_default().iter().filter(|n| !n.starts_with("__o")) {
                let known = own.variables.contains(name)
                    || own.globals.contains(name)
                    || (own.any_global && self.globals.contains(name))
                    || crate::script::always_there(name)
                    || self.object(stack, at, name, own.goes).is_ok();
                if !known {
                    out.push(if self.handlers.contains(name) {
                        format!("`{name}` is a handler: write `{name}()` for what it gives back, with what it takes between the parentheses")
                    } else if self.globals.contains(name) {
                        format!("`{name}` is a global: declare it here as well, with `global {name}`")
                    } else {
                        format!("nothing here is called `{name}`: no variable that was put into, and no object")
                    });
                }
            }
        }
        for (_, p) in &e.refs {
            self.place(stack, at, own, p, out);
        }
    }

    /// What the formula parser says, without the stand-ins an expression has for the objects it reads.
    fn plain(&self, e: &Expr, why: &str) -> String {
        let whole = crate::written::spoken(e).unwrap_or_else(|| e.src.clone());
        let stands_in = why.split_whitespace().find_map(|w| e.refs.iter().find(|(name, _)| name == w));
        let why = match stands_in {
            Some((name, place)) => why.replace(name, &crate::written::spoken_place(place).unwrap_or_default()),
            None => why.to_string(),
        };
        if !why.starts_with("unexpected") {
            return format!("in `{whole}`: {why}");
        }
        let conversion = ["number ", "integer ", "text ", "string "].iter().any(|w| whole.starts_with(w)) || whole.contains(" as ");
        let hint = if conversion {
            ". Nothing is converted here: a text that reads as a number counts as one, and a number as text"
        } else {
            ": between two values goes an operator, such as & or +"
        };
        format!("in `{whole}`: {why}{hint}")
    }

    fn named(&self, stack: &Stack, at: Target, own: &Own, obj: &Obj, out: &mut Vec<String>) {
        let Obj::Named { name, .. } = obj else { return };
        let is_variable = name.bare().map(str::to_ascii_lowercase).is_some_and(|b| own.variables.contains(&b) || own.globals.contains(&b));
        match written(name).filter(|_| !is_variable) {
            Some(name) => out.extend(self.object(stack, at, &name, own.goes).err()),
            None if is_variable => {}
            None => self.value(stack, at, own, name, out),
        }
    }

    fn place(&self, stack: &Stack, at: Target, own: &Own, p: &Place, out: &mut Vec<String>) {
        match p {
            Place::Var(_) => {}
            Place::Obj(obj) | Place::Prop { obj, .. } => self.named(stack, at, own, obj, out),
            Place::Chunk { from, to, of, .. } => {
                self.value(stack, at, own, from, out);
                to.iter().for_each(|to| self.value(stack, at, own, to, out));
                self.place(stack, at, own, of, out);
            }
            Place::Count { of, .. } => self.place(stack, at, own, of, out),
            Place::Value(e) => self.value(stack, at, own, e, out),
            Place::Call(c) => {
                let name = c.name.to_ascii_lowercase();
                if !self.handlers.contains(&name) && !self.calls.contains(&name) {
                    let all = formula::functions().join(", ");
                    out.push(format!("there is no function `{}`: not one of this app's own, and the others are {all}", c.name));
                }
                c.args.iter().for_each(|e| self.value(stack, at, own, e, out));
            }
            Place::Touches(a, b) => {
                self.named(stack, at, own, a, out);
                self.named(stack, at, own, b, out);
            }
        }
    }

    fn lines(&self, stack: &Stack, at: Target, mut own: Own, lines: &[Line]) -> Vec<(usize, String)> {
        own.variables.insert("it".into());
        each_line(lines, &mut |l| match &l.stmt {
            Stmt::Global(names) => own.globals.extend(names.iter().cloned()),
            Stmt::Go(_) => own.goes = true,
            Stmt::Repeat { kind: Repeat::With { var, .. }, .. } => {
                own.variables.insert(var.clone());
            }
            stmt => own.variables.extend(stmt.pieces().1.into_iter().filter_map(variable).map(str::to_string)),
        });
        let mut found = Vec::new();
        each_line(lines, &mut |l| {
            let (values, places, objects) = l.stmt.pieces();
            let mut here = Vec::new();
            values.iter().for_each(|e| self.value(stack, at, &own, e, &mut here));
            places.iter().for_each(|p| self.place(stack, at, &own, p, &mut here));
            objects.iter().for_each(|o| self.named(stack, at, &own, o, &mut here));
            here.dedup();
            found.extend(here.into_iter().map(|why| (l.line, why)));
        });
        found
    }

    /// What is wrong in the script of `at`, by line.
    pub(super) fn script(&self, stack: &Stack, at: Target, script: &ast::Script) -> Vec<(usize, String)> {
        let one = |h: &ast::Handler| self.lines(stack, at, Own { variables: h.params.iter().cloned().collect(), ..Own::default() }, &h.body);
        script.handlers.iter().flat_map(one).collect()
    }

    /// What is wrong in a rule of `at`: its condition, and the values and objects of its actions.
    pub(super) fn rule(&self, stack: &Stack, at: Target, rule: &hs_doc::Rule) -> Vec<String> {
        let mut out = Vec::new();
        let mut goes = false;
        let expression = |src: &str, goes: bool, out: &mut Vec<String>| {
            let own = Own { any_global: true, goes, ..Own::default() };
            match ast::parse_statements(&format!("get {}", src.trim_start().strip_prefix('=').unwrap_or(src))).as_deref() {
                Ok([Line { stmt: Stmt::Get(e), .. }]) => self.value(stack, at, &own, e, out),
                Ok(_) => out.push(format!("`{}` is not a single value", src.trim())),
                Err(e) => out.push(format!("`{}`: {}", src.trim(), e.message)),
            }
        };
        if !rule.condition.trim().is_empty() {
            expression(&rule.condition, goes, &mut out);
        }
        for a in &rule.actions {
            let object = match a {
                Action::SetProperty { target, .. } | Action::SetVisible { target, .. } | Action::OpenWindow { window: target, .. } => Some(target),
                Action::SendMessage { to, .. } | Action::CloseWindow { window: to } => to.as_ref(),
                Action::RunQuery { into, .. } | Action::HttpRequest { into, .. } | Action::Ask { into, .. } => into.as_ref(),
                _ => None,
            };
            if let Some(ObjectRef::Named { name }) = object {
                out.extend(self.object(stack, at, &name.to_ascii_lowercase(), goes).err());
            }
            let values = match a {
                Action::SetProperty { value, .. } => vec![value],
                Action::Wait { seconds } => vec![seconds],
                Action::Call { give, .. } => give.iter().collect(),
                Action::ShowMessage { text } => vec![text],
                Action::SendMessage { message, .. } => vec![message],
                Action::StartProgram { program, .. } | Action::StopProgram { program } => vec![program],
                Action::TellProgram { program, text } => vec![program, text],
                Action::Ask { question, given, .. } => vec![question, given],
                _ => Vec::new(),
            };
            for v in values.into_iter().filter(|v| v.trim_start().starts_with('=')) {
                expression(v, goes, &mut out);
            }
            match a {
                Action::WaitUntil { condition } if condition.trim().is_empty() => out.push("it does not say yet what it waits for".into()),
                Action::WaitUntil { condition } => expression(condition, goes, &mut out),
                Action::Call { call, .. } => {
                    let name = call.trim().to_ascii_lowercase();
                    if name.is_empty() {
                        out.push("it does not say yet what is asked".into());
                    } else if !self.calls.contains(&name) && !self.handlers.contains(&name) {
                        out.push(format!("there is no call `{}`", call.trim()));
                    }
                }
                _ => {}
            }
            if let Action::Script { code } = a
                && let Ok(lines) = ast::parse_statements(code)
            {
                out.extend(
                    self.lines(stack, at, Own { goes, ..Own::default() }, &lines).into_iter().map(|(n, why)| format!("script line {n}: {why}")),
                );
            }
            goes |= matches!(a, Action::GoToCard { .. });
        }
        out
    }

    /// What is wrong in a formula of `at`: it reads objects, and globals.
    pub(super) fn formula(&self, stack: &Stack, at: Target, src: &str) -> Vec<String> {
        let mut out = Vec::new();
        let inner = src.trim_start().strip_prefix('=').unwrap_or(src);
        match ast::parse_statements(&format!("get {inner}")).as_deref() {
            Ok([Line { stmt: Stmt::Get(e), .. }]) => {
                self.value(stack, at, &Own { any_global: true, ..Own::default() }, e, &mut out);
                if e.calls() {
                    out.push("only a rule or a script can call a function of the app's own, or ask about other programs: let one put the answer into the object, with a timer if it changes".into());
                }
            }
            Ok(_) => out.push("it is not a single value".into()),
            Err(e) => out.push(e.message.clone()),
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    fn problems(s: &mut Session) -> Vec<String> {
        let r = s.execute("stack.check", &json!({})).unwrap();
        r["problems"].as_array().unwrap().iter().map(|p| format!("{}: {}", p["object"], p["message"]).replace("\\\"", "'").replace('"', "")).collect()
    }

    fn field(s: &mut Session, name: &str) -> u64 {
        s.execute("widget.add", &json!({"kind": "field", "name": name})).unwrap()["id"].as_u64().unwrap()
    }

    #[test]
    fn what_a_script_would_fail_on_is_found_before_it_runs() {
        let mut s = Session::untitled();
        field(&mut s, "Bill");
        s.execute("card.new", &json!({})).unwrap();
        s.execute("card.rename", &json!({"name": "Evening"})).unwrap();
        field(&mut s, "Money");
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        let try_it = |s: &mut Session, code: &str| {
            s.execute("logic.set", &json!({"target": "card", "script": format!("on mouseUp\n{code}\nend mouseUp")})).unwrap();
            problems(s)
        };
        for (code, why) in [
            ("put double(3) into x", "there is no function `double`"),
            ("if the object is 3 then beep", "nothing here is called `object`"),
            ("put 3 as number into x", "in `3 as number`: unexpected as. Nothing is converted here"),
            ("put number field \"Bill\" into x", "in `number field 'Bill'`: unexpected field 'Bill'. Nothing"),
            ("set the text of field \"Tip\" to 3", "there is no object called 'tip'"),
            ("put 1 into field \"Money\"", "is on the card 'Evening'"),
            ("put round(1, 2, 3) into x", "round takes 1 or 2 arguments"),
            ("hide button \"Gone\"", "there is no object called 'gone'"),
        ] {
            let found = try_it(&mut s, code);
            assert!(found.len() == 1 && found[0].contains(why) && found[0].contains("line 2"), "{code}: {found:?}");
        }
        for fine in [
            "put random(6) + the random of 6 into x\nput x && the length of field \"Bill\" into field \"Bill\"",
            "go to card \"Evening\"\nput 1 into field \"Money\"",
            "repeat with i = 1 to 3\nhide widget (\"B\" & i)\nend repeat",
            "put \"Bill\" into which\nput 3 into field which\nput item 2 of which into item (1 + 1) of field \"Bill\"",
            "put mouseH + the ticks & the target & the leftKey & Bill into field \"Bill\"\nplay stop",
            "query \"select 1\" into x\nif x is a number and 3 is not in x then get it",
        ] {
            assert_eq!(try_it(&mut s, fine), Vec::<String>::new(), "{fine}");
        }
        let undeclared = "global score\nput 1 into score\nend mouseUp\non mouseDown\nput score + 1 into field \"Bill\"\nend mouseDown\non mouseUp2";
        s.execute("logic.set", &json!({"target": "card", "script": format!("on mouseUp\n{undeclared}\nend mouseUp2")})).unwrap();
        assert!(problems(&mut s)[0].contains("declare it here as well"));
    }

    #[test]
    fn rules_and_formulas_are_looked_at_too() {
        let mut s = Session::untitled();
        let bill = field(&mut s, "Bill");
        s.execute("logic.set", &json!({"target": "stack", "script": "on startUp\n  global tip\n  put 10 into tip\nend startUp"})).unwrap();
        let rules = json!([
            {"event": "openCard", "condition": "tip > 5", "actions": [{"do": "setProperty", "target": {"object": "named", "name": "Bill"}, "property": "text", "value": "= tip + 1"}]},
            {"event": "openCard", "condition": "tips > 5", "actions": [{"do": "setVisible", "target": {"object": "named", "name": "Hint"}, "visible": true}]}
        ]);
        s.execute("logic.set", &json!({"target": "card", "rules": rules})).unwrap();
        let found = problems(&mut s);
        assert!(found.len() == 2 && found[0].contains("`tips`") && found[1].contains("'hint'"), "{found:?}");
        s.execute("logic.set", &json!({"target": "card", "rules": []})).unwrap();
        for (formula, wrong) in [("= field \"Bill\" * tip", false), ("= bill * 2", false), ("= money(bill)", true), ("= cost * 2", true)] {
            let id = field(&mut s, "Total");
            s.execute("widget.set", &json!({"id": id, "formulas": {"text": formula}})).unwrap();
            assert_eq!(!problems(&mut s).is_empty(), wrong, "{formula}: {:?}", problems(&mut s));
            s.execute("widget.delete", &json!({"id": id})).unwrap();
        }
        assert!(bill > 0);
    }
}
