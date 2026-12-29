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
use crate::{EngineError, Result, Session};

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
        Wish::Build => &[PLAN, DESIGN, LOGIC],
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
    found.map(|c| Some(c.id)).ok_or_else(|| format!("there is no card {card}"))
}

/// Whether the parameters of a command, as they are told, have one called `key`.
fn takes(told: &str, key: &str) -> bool {
    let letter = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    told.match_indices(key).any(|(at, _)| !letter(told[..at].chars().next_back()) && !letter(told[at + key.len()..].chars().next()))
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
    match with.keys().find(|k| wish != Wish::Build && ["rules", "script", "formulas"].contains(&k.as_str())) {
        Some(key) => Err(format!("`{key}` is logic, and not a part of \u{201c}{}\u{201d}", wish.label())),
        None => Ok(()),
    }
}

/// Runs the steps of `part`, with the names earlier ones made; gives back those it makes itself.
fn run(s: &mut Session, wish: Wish, part: &Part, mut names: BTreeMap<String, Json>) -> std::result::Result<BTreeMap<String, Json>, String> {
    let allowed = may(wish);
    let mut made = BTreeMap::new();
    if let Some(card) = card_of(s.stack(), &filled(&part.card, &names)?)? {
        s.current = card;
    }
    for (n, step) in part.run.iter().enumerate() {
        let at = |why: &str| format!("step {} ({}): {why}", n + 1, step.cmd);
        let known = find_command(&step.cmd).ok_or_else(|| at("there is no such command"))?;
        if !allowed.contains(&known.id) {
            return Err(at(&format!("not a part of \u{201c}{}\u{201d}", wish.label())));
        }
        let with = if step.with.is_null() { json!({}) } else { filled(&step.with, &names).map_err(|why| at(&why))? };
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
        if !step.name.is_empty() {
            names.insert(step.name.clone(), result.clone());
            made.insert(step.name.clone(), result);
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

/// Whether every part of `answer` works, one after the other; else what does not, for whoever wrote it.
pub fn check(s: &Session, wish: Wish, answer: &Answer) -> std::result::Result<(), String> {
    let steps: usize = answer.parts.iter().map(|p| p.run.len()).sum();
    if answer.parts.is_empty() && answer.says.trim().is_empty() {
        return Err("the answer is empty: give `parts`, or say something in `says`".into());
    }
    if answer.parts.len() > PARTS || steps > STEPS {
        return Err(format!("too much at once: at most {PARTS} parts and {STEPS} steps"));
    }
    let mut copy = scratch(s);
    let mut names = BTreeMap::new();
    let mut wrong = Vec::new();
    // What a part that does not work would have made: that a later one lacks it says nothing new.
    let mut lacking: BTreeSet<&str> = BTreeSet::new();
    for (i, part) in answer.parts.iter().enumerate() {
        let at = |why: &str| format!("part {} \u{201c}{}\u{201d}: {why}", i + 1, part.title);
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
    if wrong.is_empty() { Ok(()) } else { Err(wrong.join("\n")) }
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
    let made = if part.run.is_empty() {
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
    Ok(json!({"card": s.current.0}))
}

/// Leaves part `i` of ask `n`, or puts it back.
pub(crate) fn leave(s: &mut Session, n: u32, i: usize, back: bool) -> Result<()> {
    let (from, to) = if back { (Fate::Left, Fate::Waiting) } else { (Fate::Waiting, Fate::Left) };
    let part = part_mut(s, n, i).ok_or_else(|| EngineError::NotFound(format!("part {} of request {n}", i + 1)))?;
    if part.fate != from {
        return Err(EngineError::Refused(if back { "this part was not left" } else { "this part does not wait any more" }.into()));
    }
    part.fate = to;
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
    check(s, ask.wish, &answer)?;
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
    std::fs::write(&to.request, crate::brief::brief(s, ask, Some(&to))).map_err(io)?;
    Ok(to.request)
}

/// Takes request `n` out of the folder beside the stack at `path`, and the folder too when it is empty.
pub fn withdraw(path: &Path, n: u32) {
    let l = letter(path, n);
    for file in [&l.request, &l.stack, &l.answer, &l.trouble] {
        let _ = std::fs::remove_file(file);
    }
    // Refused while anything is in it.
    let _ = std::fs::remove_dir(mailbox(path));
}

/// The copies of stacks with a request in the folder beside `path` that has no answer yet.
pub fn posted(path: &Path) -> Vec<PathBuf> {
    let Ok(dir) = std::fs::read_dir(mailbox(path)) else { return Vec::new() };
    let number = |p: &Path| p.file_stem()?.to_str()?.parse::<u32>().ok();
    let mut all: Vec<PathBuf> = dir.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.extension().is_some_and(|e| e == "stack")).collect();
    all.retain(|p| number(p).is_some_and(|n| !letter(path, n).answer.exists()));
    all.sort_by_key(|p| number(p));
    all
}

/// The number of a new ask.
pub(crate) fn next(asks: &[Ask]) -> u32 {
    asks.iter().map(|a| a.n).max().unwrap_or(0) + 1
}
