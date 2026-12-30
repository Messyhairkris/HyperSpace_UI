//! Asking an agent: what it may do for each wish, whether its answer works, what a part would change, and taking
//! a part. An answer is a list of commands, tried on a copy when it comes in and run only when the person takes
//! the part they are in.
//!
//! The agent is another program, so a request goes out as a letter: into a folder beside the stack
//! (`Lighthouse.asks`), where the answer is put too, or by hand, copied and pasted.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use hs_doc::ask::{Answer, Ask, Fate, Part, Wish};
use hs_doc::{CardId, Item, Sketched, Stack};
use hs_format::StackFile;
use hs_geom::{Point, Rect, Size};
use serde_json::{Value as Json, json};

use crate::cmd::find_command;
use crate::told::{Line, told};
use crate::{EngineError, Result, Session, Show};

/// What changes a plan and nothing else.
const PLAN: &[&str] = &["plan.set", "plan.draw", "plan.change", "plan.erase", "plan.lead", "plan.place", "card.new", "card.rename"];

/// What makes a design.
const DESIGN: &[&str] = &[
    "plan.make",
    "card.go",
    "card.duplicate",
    "card.move",
    "card.transition",
    "background.new",
    "background.set",
    "widget.add",
    "widget.prebuilt",
    "widget.set",
    "widget.delete",
    "widget.duplicate",
    "widget.select",
    "widget.group",
    "widget.ungroup",
    "widget.reparent",
    "widget.arrange",
    "widget.align",
    "widget.distribute",
    "widget.space",
    "widget.scale",
    "widget.role",
    "widget.path",
    "widget.shapes",
    "svg.import",
    "token.set",
    "token.starter",
    "component.create",
    "component.instance",
    "component.property",
    "component.variant",
    "instance.set",
];

/// What makes it work.
const LOGIC: &[&str] = &["logic.set", "logic.english"];

/// The most an answer has: more is not read by anybody.
const PARTS: usize = 60;
const STEPS: usize = 300;

/// The commands an answer to `wish` may be made of. What reaches outside the stack, or decides for the person
/// (files, permissions, versions, data from the web, switching logic on), is in none of them.
pub fn may(wish: Wish) -> Vec<&'static str> {
    let all: &[&[&str]] = match wish {
        Wish::Look | Wish::Fill => &[PLAN],
        Wish::Design => &[PLAN, DESIGN],
        Wish::Build | Wish::Notes => &[PLAN, DESIGN, LOGIC],
    };
    all.concat()
}

/// The name in `$name` or `$name.key`, and the key.
fn name_in(text: &str) -> Option<(&str, Option<&str>)> {
    let said = text.strip_prefix('$')?;
    let (name, key) = said.split_once('.').map_or((said, None), |(n, k)| (n, Some(k)));
    let word = |w: &str| w.starts_with(|c: char| c.is_ascii_alphabetic()) && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    (word(name) && key.is_none_or(word)).then_some((name, key))
}

/// Calls `f` on every text in `v`.
fn each_text<'a>(v: &'a Json, f: &mut impl FnMut(&'a str)) {
    match v {
        Json::String(t) => f(t),
        Json::Array(all) => all.iter().for_each(|v| each_text(v, f)),
        Json::Object(all) => all.values().for_each(|v| each_text(v, f)),
        _ => {}
    }
}

/// `v` with every `$name` in the place of what was made under that name; `$$` begins a text with a `$`.
fn filled(v: &Json, names: &BTreeMap<String, Json>) -> std::result::Result<Json, String> {
    Ok(match v {
        Json::String(t) if t.starts_with("$$") => json!(&t[1..]),
        Json::String(t) => match name_in(t) {
            None => v.clone(),
            Some((name, key)) => {
                let made = names.get(name).ok_or_else(|| format!("nothing before it is called ${name} (for the words themselves write $${name})"))?;
                let found = match key {
                    Some(key) => made.get(key).or_else(|| made.get("parts")?.get(key)),
                    None => ["id", "item", "component", "card"].iter().find_map(|k| made.get(*k)),
                };
                found.cloned().ok_or_else(|| format!("{t} is not in what was made there: {made}"))?
            }
        },
        Json::Array(all) => Json::Array(all.iter().map(|v| filled(v, names)).collect::<std::result::Result<_, _>>()?),
        Json::Object(all) => Json::Object(all.iter().map(|(k, v)| Ok((k.clone(), filled(v, names)?))).collect::<std::result::Result<_, String>>()?),
        _ => v.clone(),
    })
}

/// The names a part uses that it does not make itself, before it uses them.
fn borrows(part: &Part) -> BTreeSet<&str> {
    let (mut own, mut out) = (BTreeSet::new(), BTreeSet::new());
    let mut look = |v, own: &BTreeSet<&str>| {
        each_text(v, &mut |t| {
            if let Some((name, _)) = name_in(t).filter(|(name, _)| !own.contains(name)) {
                out.insert(name);
            }
        });
    };
    look(&part.card, &own);
    for step in &part.run {
        look(&step.with, &own);
        own.insert(step.name.as_str());
    }
    out
}

/// The parts that have to be taken before part `i`, in order: it goes on from what they make.
pub fn needs(answer: &Answer, i: usize) -> Vec<usize> {
    let mut found = BTreeSet::new();
    let mut open = vec![i];
    while let Some(at) = open.pop() {
        let Some(part) = answer.parts.get(at) else { continue };
        for name in borrows(part) {
            let maker = answer.parts.iter().take(at).rposition(|p| p.run.iter().any(|s| s.name == name));
            if let Some(m) = maker.filter(|m| answer.parts[*m].fate != Fate::Taken && !found.contains(m)) {
                found.insert(m);
                open.push(m);
            }
        }
    }
    found.into_iter().collect()
}

/// The card a part is about, when it says one that is there.
fn card_of(stack: &Stack, card: &Json) -> std::result::Result<Option<CardId>, String> {
    let found = match card {
        Json::Null => return Ok(None),
        Json::Number(n) => stack.cards.iter().find(|c| n.as_u64() == Some(c.id.0)),
        Json::String(name) => stack.cards.iter().find(|c| c.name.eq_ignore_ascii_case(name.trim())),
        _ => None,
    };
    let all = || stack.cards.iter().map(|c| format!("\"{}\"", c.name)).collect::<Vec<_>>().join(", ");
    found.map(|c| Some(c.id)).ok_or_else(|| format!("there is no card {card}; there are {}", all()))
}

/// Whether the parameters of a command, as they are told, have one called `key`: as in `{key, key?, key: ..}`, and
/// not only a word like it somewhere in what is said of them.
pub(crate) fn takes(told: &str, key: &str) -> bool {
    let begins = |c: Option<char>| c.is_some_and(|c| c == ' ' || c == '{');
    let ends = |c: Option<char>| c.is_some_and(|c| matches!(c, '?' | ':' | ',' | '}'));
    told.match_indices(key).any(|(at, _)| begins(told[..at].chars().next_back()) && ends(told[at + key.len()..].chars().next()))
}

/// What is wrong with the parameters of a step before it is run: a name the command does not know would be passed
/// over in silence, and logic can come with an object that is only to be designed.
fn unfit(wish: Wish, told: &str, with: &Json) -> std::result::Result<(), String> {
    let Some(with) = with.as_object() else { return Err("`with` is an object of parameters".into()) };
    if let Some(key) = with.keys().find(|k| !takes(told, k)) {
        let hint = if key == "text" && takes(told, "props") {
            ": what an object says goes into `props`, as {\"text\": ..}"
        } else {
            "; the request says what it takes"
        };
        return Err(format!("it takes no `{key}`{hint}"));
    }
    match with.keys().find(|k| !wish.has_logic() && ["rules", "script", "formulas"].contains(&k.as_str())) {
        Some(key) => Err(format!("`{key}` is logic, and not a part of \u{201c}{}\u{201d}", wish.label())),
        None => Ok(()),
    }
}

/// Puts ids in the place of names, where a command wants an id and the answer gives what the object on the card,
/// or the card, is called: an agent knows them by name everywhere else.
fn by_name(s: &Session, cmd: &str, with: &mut Json) {
    let Some(with) = with.as_object_mut() else { return };
    let stack = s.stack();
    let object = |v: &Json| crate::cmd::browse::object_named(s, v.as_str()?.trim()).map(|id| json!(id.0));
    let card = |v: &Json| card_of(stack, &json!(v.as_str()?)).ok().flatten().map(|c| json!(c.0));
    for (key, v) in with.iter_mut() {
        let found = match key.as_str() {
            "id" | "after" if cmd.starts_with("card.") => card(v),
            "target" if ["card", "background", "stack"].contains(&v.as_str().unwrap_or_default()) => None,
            "id" | "target" | "parent" if ["widget.", "logic.", "plan.set", "plan.lead"].iter().any(|c| cmd.starts_with(c)) => object(v),
            "ids" if cmd.starts_with("widget.") => {
                v.as_array().map(|all| Json::Array(all.iter().map(|v| object(v).unwrap_or_else(|| v.clone())).collect()))
            }
            _ => None,
        };
        if let Some(found) = found {
            *v = found;
        }
    }
}

/// A script given to something that has one: the handlers it brings take the place of those of the same name, and
/// the others stay. An agent that gives a card its handlers in two steps would lose the first without a word.
fn keep_handlers(s: &Session, cmd: &str, with: &mut Json) {
    let key = if cmd == "logic.set" { "target" } else { "id" };
    if !["logic.set", "widget.set"].contains(&cmd) {
        return;
    }
    let Some(new) = with["script"].as_str().filter(|t| !t.trim().is_empty()) else { return };
    let Ok(target) = crate::cmd::browse::target_of("logic.set", s, &json!({"target": with[key]})) else { return };
    let Some(old) = crate::cmd::browse::logic_of(s.stack(), target).map(|l| l.script.as_str()) else { return };
    let (Ok(had), Ok(brings)) = (hs_runtime::script::parse(old), hs_runtime::script::parse(new)) else { return };
    let lines: Vec<&str> = old.lines().collect();
    let mut whole = new.trim_end().to_string();
    for h in had.handlers.iter().filter(|h| brings.handler(&h.name).is_none()) {
        let from = h.line - 1;
        let ends = |l: &&str| l.split_whitespace().map(str::to_ascii_lowercase).eq(["end".to_string(), h.name.to_ascii_lowercase()]);
        let to = lines[from..].iter().position(ends).map_or(lines.len(), |n| from + n + 1);
        whole.push_str("\n\n");
        whole.push_str(&lines[from..to].join("\n"));
    }
    with["script"] = json!(whole);
}

/// Runs the steps of `part`, with the names earlier ones made; gives back those it makes itself.
fn run(s: &mut Session, wish: Wish, part: &Part, mut names: BTreeMap<String, Json>) -> std::result::Result<BTreeMap<String, Json>, String> {
    let allowed = may(wish);
    let mut made = BTreeMap::new();
    // `$current` is the card the part is about: agents reach for it.
    for name in ["current", "card"] {
        names.entry(name.into()).or_insert_with(|| json!({"id": s.current.0}));
    }
    if let Some(card) = card_of(s.stack(), &filled(&part.card, &names)?)? {
        s.current = card;
        names.entry("current".into()).and_modify(|c| *c = json!({"id": card.0}));
        names.entry("card".into()).and_modify(|c| *c = json!({"id": card.0}));
    }
    for (n, step) in part.run.iter().enumerate() {
        let at = |why: &str| format!("step {} ({}): {why}", n + 1, step.cmd);
        let known = find_command(&step.cmd).ok_or_else(|| at("there is no such command"))?;
        if !allowed.contains(&known.id) {
            return Err(at(&format!("not a part of \u{201c}{}\u{201d}", wish.label())));
        }
        let mut with = if step.with.is_null() { json!({}) } else { filled(&step.with, &names).map_err(|why| at(&why))? };
        by_name(s, known.id, &mut with);
        keep_handlers(s, known.id, &mut with);
        unfit(wish, known.params, &with).map_err(|why| at(&why))?;
        let result = (known.run)(s, &with).map_err(|e| at(&e.reason()))?;
        s.follow();
        s.components_followed();
        if known.id == "plan.draw" {
            let card = card_of(s.stack(), &with["card"]).ok().flatten().unwrap_or(s.current);
            let item = result["item"].as_u64().and_then(|n| u32::try_from(n).ok());
            if let Some(i) = item.and_then(|n| s.stack_mut().card_mut(card)?.plan.item_mut(n)) {
                i.by_agent = true;
            }
        }
        // By what `as` calls it, and by its own name where that is a word: `$Lamp` is the object called Lamp.
        let own = with["name"].as_str().filter(|n| result.get("id").is_some() && name_in(&format!("${n}")).is_some() && !names.contains_key(*n));
        for name in own.into_iter().chain([step.name.as_str()]).filter(|n| !n.is_empty()) {
            names.insert(name.to_string(), result.clone());
            made.insert(name.to_string(), result.clone());
        }
    }
    Ok(made)
}

/// The names made by the parts of `answer` that were taken.
fn made_so_far(answer: &Answer) -> BTreeMap<String, Json> {
    answer.parts.iter().filter(|p| p.fate == Fate::Taken).flat_map(|p| p.made.clone()).collect()
}

/// A session on a copy of the stack to try things in: without its data, and its media by name only.
fn scratch(s: &Session) -> Session {
    let media = s.file.media.keys().map(|name| (name.clone(), Vec::new())).collect();
    let mut copy = Session::new(StackFile { stack: s.stack().clone(), database: None, media });
    copy.current = s.current;
    copy
}

/// How part `i` is called when something is said about it.
fn called(i: usize, part: &Part) -> String {
    format!("part {} \u{201c}{}\u{201d}", i + 1, part.title)
}

/// What is wrong with the notes the parts of `answer` say they are for. When the notes are what was asked, each of
/// them is answered, and nothing is done that none of them asks for.
fn unanswered(stack: &Stack, ask: &Ask, answer: &Answer) -> Vec<String> {
    let mut wrong = Vec::new();
    let asked = ask.wish == Wish::Notes;
    for (i, part) in answer.parts.iter().enumerate() {
        if let Some(n) = part.notes.iter().find(|n| if asked { !ask.notes.contains(n) } else { stack.note(**n).is_none() }) {
            wrong.push(format!("{}: there is no note {n} among those asked about", called(i, part)));
        }
        if asked && part.notes.is_empty() && !part.run.is_empty() {
            wrong.push(format!("{}: say in `notes` which note it is for; what no note asks for stays as it is", called(i, part)));
        }
    }
    // One that the person has taken away or ticked off since needs no answer.
    let open = |n: &&u32| stack.note(**n).is_some_and(|x| !x.done);
    for n in ask.notes.iter().filter(open).filter(|n| !answer.parts.iter().any(|p| p.notes.contains(n))) {
        wrong.push(format!("nothing is said to note {n}: give it a part that does it, or one without `run` that says why not"));
    }
    wrong
}

/// Whether every part of `answer` to `ask` works, one after the other; else what does not, for whoever wrote it.
pub fn check(s: &Session, ask: &Ask, answer: &Answer) -> std::result::Result<(), String> {
    let wish = ask.wish;
    let steps: usize = answer.parts.iter().map(|p| p.run.len()).sum();
    if answer.parts.is_empty() && answer.says.trim().is_empty() {
        return Err("the answer is empty: give `parts`, or say something in `says`".into());
    }
    if answer.parts.len() > PARTS || steps > STEPS {
        return Err(format!("too much at once: at most {PARTS} parts and {STEPS} steps"));
    }
    let mut copy = scratch(s);
    let mut names = BTreeMap::new();
    let mut wrong = unanswered(s.stack(), ask, answer);
    // What a part that does not work would have made: that a later one lacks it says nothing new.
    let mut lacking: BTreeSet<&str> = BTreeSet::new();
    for (i, part) in answer.parts.iter().enumerate() {
        let at = |why: &str| format!("{}: {why}", called(i, part));
        if part.title.trim().is_empty() {
            wrong.push(at("give it a `title`"));
        }
        if part.run.is_empty() && part.says.trim().is_empty() {
            wrong.push(at("it has neither steps in `run` nor words in `says`"));
        }
        copy.current = s.current;
        match run(&mut copy, wish, part, names.clone()) {
            Ok(made) => names.extend(made),
            Err(why) => {
                if borrows(part).is_disjoint(&lacking) {
                    wrong.push(at(&why));
                }
                lacking.extend(part.run.iter().map(|s| s.name.as_str()).filter(|n| !n.is_empty()));
            }
        }
    }
    if wrong.is_empty() {
        wrong = missed(s, &copy);
    }
    if wrong.is_empty() && wish.has_logic() {
        wrong = failing(s, &copy);
    }
    if wrong.is_empty() { Ok(()) } else { Err(wrong.join("\n")) }
}

/// How long an answer is tried, at most: the person waits for it.
const TRIED: std::time::Duration = std::time::Duration::from_millis(1500);

/// What goes wrong when the app is used with all of an answer taken, and did not before: every card is opened in a
/// copy, and what is on it pressed ([`crate::tryout`]).
fn failing(before: &Session, after: &Session) -> Vec<String> {
    let with_database = |of: &Session| StackFile { database: before.file.database.clone(), ..of.file.clone() };
    let faults = crate::tryout::try_out(before, with_database(after), TRIED).faults;
    if faults.is_empty() {
        return Vec::new();
    }
    let known = crate::tryout::try_out(before, with_database(before), TRIED).faults;
    let new = faults.into_iter().filter(|f| !known.iter().any(|k| k.why == f.why));
    new.map(|f| format!("HyperSpace used the app with all parts taken, and {f}")).collect()
}

/// What `stack.check` finds wrong with the logic when all of an answer is taken, and did not before: a script
/// that names what is not there is refused now, and not found by the person who uses it.
fn missed(before: &Session, after: &Session) -> Vec<String> {
    // Of its warnings those that something is missing, a card, a sound, somebody who listens, and those about
    // words nobody could read.
    const MISSING: [&str; 5] = ["goes to card", "plays \"", "sends \"", "its words ", "another card has the same name"];
    let found = |s: &Session| {
        let r = crate::cmd::check::check_stack(s);
        let all = |of: &str| r[of].as_array().cloned().unwrap_or_default();
        let says = |v: &Json, of: &str| v[of].as_str().unwrap_or_default().to_string();
        let warned = all("warnings").into_iter().filter(|w| MISSING.iter().any(|m| says(w, "message").starts_with(m)));
        all("problems").into_iter().chain(warned).map(|p| format!("{}: {}", says(&p, "object"), says(&p, "message"))).collect::<Vec<_>>()
    };
    let known = found(before);
    found(after).into_iter().filter(|p| !known.contains(p)).map(|p| format!("with all parts taken this does not work: {p}")).collect()
}

/// What taking a part would do.
#[derive(Clone, Debug)]
pub struct Preview {
    /// What changes, in words.
    pub lines: Vec<Line>,
    /// The stack as it would be, and the card to look at.
    pub after: Stack,
    pub card: CardId,
}

/// What taking part `i` of ask `n` would change, after the parts it needs; or why it does not fit any more.
pub fn preview(s: &Session, n: u32, i: usize) -> std::result::Result<Preview, String> {
    let gone = || "it is not there any more".to_string();
    let ask = s.stack().asks.iter().find(|a| a.n == n).ok_or_else(gone)?;
    let answer = ask.answer.as_ref().ok_or_else(gone)?;
    let part = answer.parts.get(i).ok_or_else(gone)?;
    let mut copy = scratch(s);
    let mut names = made_so_far(answer);
    for m in needs(answer, i) {
        copy.current = s.current;
        names.extend(run(&mut copy, ask.wish, &answer.parts[m], names.clone())?);
    }
    copy.current = s.current;
    let before = copy.stack().clone();
    if part.run.is_empty() {
        let card = card_of(copy.stack(), &filled(&part.card, &names)?).ok().flatten().unwrap_or(s.current);
        return Ok(Preview { lines: Vec::new(), after: before, card });
    }
    run(&mut copy, ask.wish, part, names)?;
    let after = copy.stack().clone();
    Ok(Preview { lines: told(&before, &after), card: copy.current, after })
}

/// Where a remark goes that is kept: beside the card, under what is there already.
fn beside(stack: &Stack, card: CardId) -> Rect {
    const NOTE: Size = Size::new(220.0, 130.0);
    let x = stack.card_size.width + 30.0;
    let sheet = stack.card(card).map(|c| c.plan.sheet.as_slice()).unwrap_or_default();
    let y = sheet.iter().filter(|i| i.frame.x1 > x && i.frame.x0 < x + NOTE.width).map(|i| i.frame.y1 + 12.0).fold(0.0, f64::max);
    Rect::from_origin_size(Point::new(x, y), NOTE)
}

/// Part `i` of ask `n`, while it waits.
fn waiting(s: &Session, n: u32, i: usize) -> Result<(Wish, Answer)> {
    let gone = || EngineError::NotFound(format!("part {} of request {n}", i + 1));
    let ask = s.stack().asks.iter().find(|a| a.n == n).ok_or_else(gone)?;
    let answer = ask.answer.clone().ok_or_else(gone)?;
    match answer.parts.get(i).ok_or_else(gone)?.fate {
        Fate::Waiting => Ok((ask.wish, answer)),
        Fate::Taken => Err(EngineError::Refused("this part is taken already".into())),
        Fate::Left => Err(EngineError::Refused("this part was left: put it back first".into())),
    }
}

fn part_mut(s: &mut Session, n: u32, i: usize) -> Option<&mut Part> {
    s.stack_mut().asks.iter_mut().find(|a| a.n == n)?.answer.as_mut()?.parts.get_mut(i)
}

/// Takes part `i` of ask `n`: its steps are run, and a remark becomes a note beside its card.
pub(crate) fn take(s: &mut Session, n: u32, i: usize) -> Result<Json> {
    let (wish, answer) = waiting(s, n, i)?;
    if let Some(first) = needs(&answer, i).first() {
        return Err(EngineError::Refused(format!("take \u{201c}{}\u{201d} first: this goes on from it", answer.parts[*first].title)));
    }
    let part = &answer.parts[i];
    let names = made_so_far(&answer);
    let made = if part.run.is_empty() && part.notes.iter().any(|n| s.stack().note(*n).is_some()) {
        // What it says is about the notes, and stands under them.
        for n in &part.notes {
            if let Some(note) = s.stack_mut().note_mut(*n) {
                note.reply = if part.says.trim().is_empty() { part.title.trim().into() } else { part.says.trim().into() };
                s.current = note.card;
            }
        }
        BTreeMap::new()
    } else if part.run.is_empty() {
        let card = filled(&part.card, &names).and_then(|c| card_of(s.stack(), &c)).ok().flatten().unwrap_or(s.current);
        let frame = beside(s.stack(), card);
        if let Some(c) = s.stack_mut().card_mut(card) {
            let mut note = Item::new(c.plan.next_item(), Sketched::Note, frame);
            note.text = if part.says.trim().is_empty() { part.title.clone() } else { format!("{}\n{}", part.title.trim(), part.says.trim()) };
            note.by_agent = true;
            c.plan.sheet.push(note);
        }
        s.current = card;
        BTreeMap::new()
    } else {
        run(s, wish, part, names).map_err(|why| EngineError::Refused(format!("it does not fit any more: {why}")))?
    };
    // The person goes on with the plan of the card, not with what was made last.
    s.selection.clear();
    if let Some(p) = part_mut(s, n, i) {
        (p.fate, p.made) = (Fate::Taken, made);
    }
    let done = tick_off(s, n, &answer.parts[i].notes);
    Ok(json!({"card": s.current.0, "done": done}))
}

/// Ticks off those of `notes` that ask `n` has done: something was taken for them, and nothing more waits. Gives
/// back which.
fn tick_off(s: &mut Session, n: u32, notes: &[u32]) -> Vec<u32> {
    let Some(answer) = s.stack().asks.iter().find(|a| a.n == n).and_then(|a| a.answer.as_ref()) else { return Vec::new() };
    let is = |note: u32, fate: Fate| answer.parts.iter().any(|p| p.notes.contains(&note) && !p.run.is_empty() && p.fate == fate);
    let done: Vec<u32> = notes.iter().copied().filter(|x| is(*x, Fate::Taken) && !is(*x, Fate::Waiting)).collect();
    let st = s.stack_mut();
    let ticked = |x: &u32| st.note_mut(*x).is_some_and(|note| !std::mem::replace(&mut note.done, true));
    done.into_iter().filter(ticked).collect()
}

/// Leaves part `i` of ask `n`, or puts it back.
pub(crate) fn leave(s: &mut Session, n: u32, i: usize, back: bool) -> Result<()> {
    let (from, to) = if back { (Fate::Left, Fate::Waiting) } else { (Fate::Waiting, Fate::Left) };
    let part = part_mut(s, n, i).ok_or_else(|| EngineError::NotFound(format!("part {} of request {n}", i + 1)))?;
    if part.fate != from {
        return Err(EngineError::Refused(if back { "this part was not left" } else { "this part does not wait any more" }.into()));
    }
    part.fate = to;
    let notes = part.notes.clone();
    if !back {
        tick_off(s, n, &notes);
    }
    Ok(())
}

/// Puts `answer` with the ask it is for, once every part of it works. A newer one takes the place of one the
/// person has not begun with.
pub fn receive(s: &mut Session, n: u32, mut answer: Answer) -> std::result::Result<usize, String> {
    let ask = s.stack().asks.iter().find(|a| a.n == n).ok_or_else(|| format!("there is no request {n} in this stack"))?;
    if ask.answer.iter().flat_map(|a| &a.parts).any(|p| p.fate != Fate::Waiting) {
        return Err("the person has begun with the answer that is there: it is not replaced".into());
    }
    for p in &mut answer.parts {
        (p.fate, p.made) = (Fate::Waiting, BTreeMap::new());
    }
    check(s, ask, &answer)?;
    let parts = answer.parts.len();
    if let Some(ask) = s.stack_mut().asks.iter_mut().find(|a| a.n == n) {
        ask.answer = Some(answer);
    }
    s.dirty = true;
    Ok(parts)
}

/// The answer in what an agent wrote: JSON, alone or somewhere in its words, and the request it says it is for.
pub fn read_answer(text: &str) -> std::result::Result<(Option<u32>, Answer), String> {
    let mut why = "there is no answer in it: it is JSON with `says` and `parts`".to_string();
    for (at, _) in text.match_indices('{') {
        let Some(Ok(v)) = serde_json::Deserializer::from_str(&text[at..]).into_iter::<Json>().next() else { continue };
        if v.get("parts").is_none() && v.get("says").is_none() {
            continue;
        }
        let n = v["ask"].as_u64().and_then(|n| u32::try_from(n).ok());
        match serde_json::from_value(v) {
            Ok(answer) => return Ok((n, answer)),
            Err(e) => why = format!("the answer cannot be read: {e}"),
        }
        break;
    }
    Err(why)
}

/// The folder beside the stack at `path` that requests go to and answers come from. The copy of a stack in such
/// a folder has that same one.
pub fn mailbox(path: &Path) -> PathBuf {
    match path.parent() {
        Some(dir) if dir.extension().is_some_and(|e| e == "asks") => dir.to_path_buf(),
        _ => path.with_extension("asks"),
    }
}

/// Where the parts of request `n` lie: the request in words, the stack as it was, the answer, and why an answer
/// could not be used.
#[derive(Clone, Debug)]
pub struct Letter {
    pub request: PathBuf,
    pub stack: PathBuf,
    pub answer: PathBuf,
    pub trouble: PathBuf,
}

/// So many pictures go along with a request, at most.
const PICTURES: usize = 12;
/// The longer side of one: enough to read small words, little to send.
const ACROSS: f64 = 1000.0;

impl Letter {
    /// The picture of a card, of one of its windows, or of a picture on its plan, that may lie beside the request.
    pub fn picture(&self, show: Show) -> PathBuf {
        let of = match show {
            Show::Card(c) => format!("card-{}.png", c.0),
            Show::Window(c, w) => format!("card-{}-window-{}.png", c.0, w.0),
            Show::Planned(c, item) => format!("card-{}-plan-{item}.png", c.0),
            Show::Noted(c) => format!("card-{}-notes.png", c.0),
        };
        self.request.with_extension(of)
    }
}

/// What a request is about that can be looked at: its cards that have something on them, and the pictures on their plans.
fn to_show(stack: &Stack, ask: &Ask) -> Vec<Show> {
    let mut out = Vec::new();
    for c in stack.cards.iter().filter(|c| ask.cards.is_empty() || ask.cards.contains(&c.id)) {
        let behind = stack.background(c.background).is_some_and(|b| !b.widgets.is_empty());
        out.extend((behind || !c.widgets.is_empty()).then_some(Show::Card(c.id)));
        out.extend((ask.wish == Wish::Notes && stack.open_notes(c.id).next().is_some()).then_some(Show::Noted(c.id)));
        out.extend(stack.windows(c.id).iter().map(|(_, w)| Show::Window(c.id, w.id)));
        out.extend(c.plan.sheet.iter().filter(|i| i.what == Sketched::Picture).map(|i| Show::Planned(c.id, i.n)));
    }
    out.truncate(PICTURES);
    out
}

pub fn letter(path: &Path, n: u32) -> Letter {
    let of = |rest: &str| mailbox(path).join(format!("{n}.{rest}"));
    Letter { request: of("md"), stack: of("stack"), answer: of("answer.json"), trouble: of("trouble.txt") }
}

/// Puts request `n` into the folder beside the stack, with a copy of the stack as it is now.
pub fn post(s: &Session, n: u32) -> Result<PathBuf> {
    let path = s.path.as_deref().ok_or_else(|| EngineError::Refused("save the stack first: the request goes into a folder beside it".into()))?;
    let ask = s.stack().asks.iter().find(|a| a.n == n).ok_or_else(|| EngineError::NotFound(format!("request {n}")))?;
    let to = letter(path, n);
    let io = |e: std::io::Error| EngineError::Format(e.into());
    std::fs::create_dir_all(mailbox(path)).map_err(io)?;
    // An answer to another request that had this number is not one to this.
    withdraw(path, n);
    std::fs::create_dir_all(mailbox(path)).map_err(io)?;
    hs_format::save(&to.stack, &s.file)?;
    if let Some(paint) = s.painter {
        for show in to_show(s.stack(), ask) {
            if let Some(png) = paint(s, show, ACROSS) {
                std::fs::write(to.picture(show), png).map_err(io)?;
            }
        }
    }
    std::fs::write(&to.request, crate::brief::brief(s, ask, Some(&to))).map_err(io)?;
    Ok(to.request)
}

/// Puts request `n` beside the stack for an agent that is about to start. `wrong` is what was wrong with the answer
/// before: it is said in the request, and the answer stays where it is, to be put right.
pub fn post_again(s: &Session, n: u32, wrong: Option<&str>) -> Result<Letter> {
    let l = letter(s.path.as_deref().unwrap_or(Path::new("")), n);
    if wrong.is_none() || !l.answer.exists() {
        post(s, n)?;
    }
    if let Some(why) = wrong {
        let before = std::fs::read_to_string(&l.request).unwrap_or_default();
        let text = before.split("\n\n# The answer before\n").next().unwrap_or_default();
        let there = if l.answer.exists() { format!("It is still in {}. ", l.answer.display()) } else { String::new() };
        let text = format!(
            "{text}\n\n# The answer before\n\nThere was one that does not work yet. {there}Put this right, and write all of it again:\n\n{why}\n"
        );
        std::fs::write(&l.request, text).map_err(|e| EngineError::Format(e.into()))?;
    }
    Ok(l)
}

/// Takes request `n` out of the folder beside the stack at `path`, and the folder too when it is empty.
pub fn withdraw(path: &Path, n: u32) {
    let l = letter(path, n);
    for file in [&l.request, &l.stack, &l.answer, &l.trouble] {
        let _ = std::fs::remove_file(file);
    }
    let pictures = format!("{n}.card-");
    for file in std::fs::read_dir(mailbox(path)).into_iter().flatten().flatten() {
        if file.file_name().to_str().is_some_and(|f| f.starts_with(&pictures) && f.ends_with(".png")) {
            let _ = std::fs::remove_file(file.path());
        }
    }
    // Refused while anything is in it.
    let _ = std::fs::remove_dir(mailbox(path));
}

/// The copies of stacks with a request in the folder beside `path` that has no answer yet.
pub fn posted(path: &Path) -> Vec<PathBuf> {
    let Ok(dir) = std::fs::read_dir(mailbox(path)) else { return Vec::new() };
    let number = |p: &Path| p.file_stem()?.to_str()?.parse::<u32>().ok();
    let mut all: Vec<PathBuf> = dir.filter_map(|e| Some(e.ok()?.path())).filter(|p| hs_format::is_stack_file(p)).collect();
    all.retain(|p| number(p).is_some_and(|n| !letter(path, n).answer.exists()));
    all.sort_by_key(|p| number(p));
    all
}

/// The number of a new ask.
pub(crate) fn next(asks: &[Ask]) -> u32 {
    asks.iter().map(|a| a.n).max().unwrap_or(0) + 1
}
