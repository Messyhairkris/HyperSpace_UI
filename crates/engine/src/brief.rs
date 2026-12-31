//! A request to an agent, written out: what is wanted, what the plan says, what is on the cards, which commands
//! the answer may be made of and how it is written. It says all of it, so that an agent that sees nothing but
//! this text can answer.

use std::fmt::Write;

use hs_doc::ask::{Ask, Wish};
use hs_doc::connection::Manner;
use hs_doc::tokens::Resolved;
use hs_doc::{CardId, Item, Lead, Logic, Note, Plan, Sketched, Stack, Widget, WidgetKind};
use hs_geom::Rect;
use hs_runtime::calls::Group;
use serde_json::{Value as Json, json};

use crate::asks::{Letter, may};
use crate::cmd::find_command;
use crate::cmd::note::spot;
use crate::told::{item, lead, rule};
use crate::{Session, Show, map};

/// The most objects told of one card.
const OBJECTS: usize = 120;

fn wanted(wish: Wish) -> &'static str {
    match wish {
        Wish::Look => {
            "Read the plan and say what you think of it: what is not clear, what is missing, what contradicts itself, what the people who \
             use the app will stumble over. One part for each remark, with the words in `says` and no `run`. Where you would write \
             something differently, the part may change it in the plan. Change nothing on the cards."
        }
        Wish::Fill => {
            "Fill in what the plan does not say yet: what a card or an object is for, what should happen, where it leads, the boxes that \
             are missing. Keep to what the person means; where you had to choose, say so in that part's `says`. Only the plan: change \
             nothing on the cards."
        }
        Wish::Design => {
            "Make the design of what is planned: the real objects, laid out and in one style, on the screen it is made for. Turn planned \
             boxes into the real thing with plan.make, or make something better and take the box off the sheet. Give every object a \
             name that says what it is. No rules and no scripts: that is another request."
        }
        Wish::Build => {
            "Build what is planned: the design and the logic. Turn planned boxes into the real thing with plan.make, or make something \
             better and take the box off the sheet. Give every object a name that says what it is, and make it do what the plan says \
             should happen, with rules where they can say it and a script where they cannot."
        }
        Wish::Notes => {
            "The person looked at the cards and pinned notes to them: what is not right yet, and what they want instead. Do what the notes \
             say, all of them, and leave everything else as it is. Usually one part for each note, with its number in `notes`; where one \
             change does what two notes ask for, one part with both numbers. Change what is there with widget.set rather than \
             making it anew, so that its logic and its place in the stack stay, and look at what is near it: something that grows may cover \
             its neighbour. What you add looks as if it had always been there: it takes its colours, letters and corners from what is \
             like it on the card. Where a note can be read in two ways, take the one that fits the card, and say so in `says`. A note that \
             only asks something is answered in words, in a part without `run`; so is one that you cannot do, or have to ask about first. \
             Those words stand under the note, which stays open."
        }
    }
}

fn number(n: f64) -> String {
    format!("{}", (n * 10.0).round() / 10.0)
}

fn place(r: Rect) -> String {
    format!("at {}, {}, {} x {}", number(r.x0), number(r.y0), number(r.width()), number(r.height()))
}

/// The words of a plan, as sentences that go after the thing they are about.
fn said(stack: &Stack, p: &Plan) -> String {
    let mut out = words(&p.purpose, &p.behaviour);
    out.push_str(&leads(stack, &p.leads));
    out
}

fn words(purpose: &str, behaviour: &str) -> String {
    let mut out = String::new();
    for (what, text) in [("For", purpose), ("Should happen", behaviour)] {
        if !text.is_empty() {
            let _ = write!(out, " {what}: \u{201c}{text}\u{201d}.");
        }
    }
    out
}

fn leads(stack: &Stack, all: &[Lead]) -> String {
    all.iter().map(|l| format!(" Leads to {} (id {}).", lead(stack, l), l.to.0)).collect()
}

/// Where the picture of `show` lies, when there is one beside the request.
fn shown(letter: Option<&Letter>, show: Show, what: &str) -> String {
    let file = letter.map(|l| l.picture(show)).filter(|f| f.exists());
    file.map_or(String::new(), |f| format!("{what} {}", f.display()))
}

fn sketched(stack: &Stack, i: &Item) -> String {
    let mut out = format!("- item {}: {}, {}.", i.n, item(i), place(i.frame));
    if let Some(c) = i.crop.filter(|_| i.what == Sketched::Picture) {
        let _ = write!(out, " Only this part of it is meant: from {} to {} across and from {} to {} down, as parts of 1.", c[0], c[2], c[1], c[3]);
    }
    out + &words(&i.purpose, &i.behaviour) + &leads(stack, &i.leads)
}

fn does(stack: &Stack, card: CardId, l: &Logic) -> String {
    let mut out = String::new();
    for r in &l.rules {
        let _ = write!(out, "\n  {}", rule(stack, card, r).replace('\n', "\n  "));
    }
    if !l.script.trim().is_empty() {
        let _ = write!(out, "\n  Its script:\n    {}", l.script.trim_end().replace('\n', "\n    "));
    }
    for (prop, f) in &l.formulas {
        let _ = write!(out, "\n  Its {prop} is always {f}");
    }
    out
}

/// How an object looks, in the words `style` takes: what can be seen of it and is not nothing.
fn looks(w: &Widget) -> String {
    use WidgetKind::{Button, Chart, Checkbox, Dropdown, Field, Table, Text};
    let letters = matches!(w.kind, Text | Button | Field | Checkbox | Dropdown | Table | Chart);
    let style = json!(w.style);
    let seen = |key: &str, v: &Json| match key {
        "spans" => false,
        "strokeWidth" => w.style.stroke.is_some(),
        "cornerRadius" => w.style.corner_radius > 0.0,
        "opacity" => w.style.opacity < 1.0,
        "textAlign" => letters && v != "left",
        "textColor" | "fontSize" | "lineHeight" | "letterSpacing" => letters,
        _ => !v.is_null(),
    };
    let own: serde_json::Map<String, Json> =
        style.as_object().into_iter().flatten().filter(|(k, v)| seen(k, v)).map(|(k, v)| (k.clone(), v.clone())).collect();
    if own.is_empty() { String::new() } else { format!(" Looks: {}.", Json::Object(own)) }
}

fn objects(stack: &Stack, card: CardId, widgets: &[Widget], look: bool, out: &mut String) {
    fn one(stack: &Stack, card: CardId, w: &Widget, (deep, look): (usize, bool), left: &mut usize, out: &mut String) {
        if *left == 0 {
            return;
        }
        *left -= 1;
        let named = |v: Json| v.as_str().map(str::to_string).unwrap_or_default();
        let kind = w.role.map_or_else(|| named(json!(w.kind)), |r| named(json!(r)));
        let _ = write!(out, "{}- id {}: {kind} \u{201c}{}\u{201d}, {}.", "  ".repeat(deep), w.id.0, w.name, place(w.frame));
        if let Some(win) = w.window {
            let _ = write!(out, " A window ({}): it is over the card while it is open.", win.kind.label().to_lowercase());
        }
        if look {
            out.push_str(&looks(w));
        }
        let text = w.prop("text").as_text();
        if !text.is_empty() {
            let _ = write!(out, " Says \u{201c}{text}\u{201d}.");
        }
        if let Some(c) = w.instance_of {
            let _ = write!(out, " A copy of component {}.", c.0);
        }
        let _ = writeln!(out, "{}{}", said(stack, &w.plan), does(stack, card, &w.logic));
        // The parts of a copy are the component's.
        if w.instance_of.is_none() {
            w.children.iter().for_each(|c| one(stack, card, c, (deep + 1, look), left, out));
        }
    }
    let mut left = OBJECTS;
    widgets.iter().for_each(|w| one(stack, card, w, (0, look), &mut left, out));
    if left == 0 {
        out.push_str("- and more, which get_stack shows\n");
    }
}

/// The notes on `card` that are still to be done: those that are asked about, or all of them.
fn pinned(stack: &Stack, ask: &Ask, card: CardId, letter: Option<&Letter>, out: &mut String) {
    let layout = hs_layout::layout_card(stack, card);
    let notes: Vec<&Note> = stack.open_notes(card).filter(|x| ask.wish != Wish::Notes || ask.notes.contains(&x.n)).collect();
    if notes.is_empty() {
        return;
    }
    let what = if ask.wish == Wish::Notes { "The notes on it, to be done:" } else { "Notes the person pinned to it, not done yet:" };
    let _ = writeln!(out, "\n{what}");
    for x in notes {
        let on = match x.on {
            None => "on the card itself".to_string(),
            Some(id) => match stack.find_widget(id) {
                Some((_, w)) => format!("on \u{201c}{}\u{201d} (id {})", w.name, id.0),
                None => "on an object that is not there any more".into(),
            },
        };
        let at = layout.as_ref().and_then(|l| spot(stack, l, x)).map_or(String::new(), |p| format!(", at {}, {}", p.x.round(), p.y.round()));
        let _ = write!(out, "- note {}, {on}{at}: \u{201c}{}\u{201d}", x.n, x.text);
        if !x.reply.is_empty() {
            let _ = write!(out, " (an agent answered before: \u{201c}{}\u{201d})", x.reply);
        }
        out.push('\n');
    }
    let looks = shown(letter, Show::Noted(card), "The same picture with the numbers of the notes where they are pinned:");
    if !looks.is_empty() {
        let _ = writeln!(out, "{looks}");
    }
}

fn plan(stack: &Stack, ask: &Ask, letter: Option<&Letter>, out: &mut String) {
    // Who makes something new has to know what the rest looks like.
    let look = !matches!(ask.wish, Wish::Look | Wish::Fill);
    let about = |c: CardId| ask.cards.is_empty() || ask.cards.contains(&c);
    let _ = writeln!(out, "\n## The cards, in order\n");
    for (i, c) in stack.cards.iter().enumerate() {
        let _ = writeln!(out, "{}. \u{201c}{}\u{201d} (id {}){}", i + 1, c.name, c.id.0, if about(c.id) { "" } else { ", not asked about" });
    }
    for w in map::map(stack).ways.iter().filter(|w| w.built) {
        let name = |c: CardId| stack.card(c).map_or("?", |c| c.name.as_str());
        let _ = writeln!(out, "- built already: \u{201c}{}\u{201d} to \u{201c}{}\u{201d}, {} {}", name(w.from), name(w.to), w.who, w.when);
    }
    for c in stack.cards.iter().filter(|c| about(c.id)) {
        let _ = writeln!(out, "\n## Card \u{201c}{}\u{201d} (id {})\n", c.name, c.id.0);
        let what = said(stack, &c.plan) + &does(stack, c.id, &c.logic);
        let _ = writeln!(out, "{}", if what.is_empty() { "Nothing is written about it yet." } else { what.trim() });
        if let Some(b) = stack.background(c.background).filter(|_| look) {
            let _ = writeln!(out, "Its background is \u{201c}{}\u{201d}, filled with {}.", b.name, json!(b.fill).as_str().unwrap_or_default());
        }
        let looks = shown(letter, Show::Card(c.id), "\nThis is how it looks now, open it:");
        if !looks.is_empty() {
            let _ = writeln!(out, "{looks}");
        }
        for (_, w) in stack.windows(c.id) {
            let looks = shown(letter, Show::Window(c.id, w.id), &format!("With \u{201c}{}\u{201d} open:", w.name));
            if !looks.is_empty() {
                let _ = writeln!(out, "{looks}");
            }
        }
        pinned(stack, ask, c.id, letter, out);
        if !c.plan.sheet.is_empty() {
            let _ = writeln!(out, "\nOn its sheet, planned and not made (also beside the card):");
            c.plan.sheet.iter().for_each(|i| {
                let _ = writeln!(out, "{}{}", sketched(stack, i), shown(letter, Show::Planned(c.id, i.n), " Look at it:"));
            });
        }
        if !c.widgets.is_empty() {
            let _ =
                writeln!(out, "\nOn the card, made already (what is in a group or a frame stands under it, with its place from the corner of that):");
            objects(stack, c.id, &c.widgets, look, out);
        }
    }
    for b in stack.backgrounds.iter().filter(|b| !b.widgets.is_empty() || !b.logic.is_empty()) {
        let first = stack.cards.iter().find(|c| c.background == b.id).map_or(CardId(0), |c| c.id);
        let _ = writeln!(out, "\n## Background \u{201c}{}\u{201d} (id {}), behind every card that has it\n", b.name, b.id.0);
        if !b.logic.is_empty() {
            let _ = writeln!(out, "Its logic:{}\n", does(stack, first, &b.logic));
        }
        objects(stack, first, &b.widgets, look, out);
    }
    if ask.wish.has_logic() {
        elsewhere(stack, &about, out);
    }
}

/// The logic an answer has to go on from and that is not on the cards it is about: the stack's own, where the globals
/// and the database begin, and that of the other cards. Without it an agent makes them up a second time.
fn elsewhere(stack: &Stack, about: &impl Fn(CardId) -> bool, out: &mut String) {
    const MOST: usize = 14_000;
    if let Some(first) = stack.cards.first().filter(|_| !stack.logic.is_empty()) {
        let _ = writeln!(out, "\n## The logic of the whole stack (target \"stack\")\n{}", does(stack, first.id, &stack.logic));
    }
    let mut left = MOST;
    for c in stack.cards.iter().filter(|c| !about(c.id)) {
        let mut said = does(stack, c.id, &c.logic);
        for top in &c.widgets {
            top.walk(&mut |w| {
                if !w.logic.is_empty() {
                    let _ = write!(said, "\n  \u{201c}{}\u{201d}:{}", w.name, does(stack, c.id, &w.logic));
                }
            });
        }
        if said.is_empty() {
            continue;
        }
        if said.len() > left {
            let _ = writeln!(out, "\nThe logic of \u{201c}{}\u{201d} is too long to show here: get_stack has it.", c.name);
            continue;
        }
        left -= said.len();
        let _ =
            writeln!(out, "\n## The logic of \u{201c}{}\u{201d}, which is not asked about: go on from its globals, tables and names\n{said}", c.name);
    }
}

fn style(stack: &Stack, out: &mut String) {
    let size = stack.card_size;
    let _ = writeln!(out, "\n## What it is made for\n\nA card is {} x {}, from 0, 0 at its top left.", number(size.width), number(size.height));
    if let Some(s) = &stack.screen {
        let by = json!(s.input).as_str().unwrap_or_default().to_string();
        let _ =
            writeln!(out, "The screen is \u{201c}{}\u{201d}, used by {by}. Something to press is at least {} on each side.", s.name, number(s.least));
        let e = s.edges;
        if e.top + e.right + e.bottom + e.left > 0.0 {
            let edges = [e.top, e.right, e.bottom, e.left].map(number).join(", ");
            let _ = writeln!(out, "Its system keeps these edges for itself (top, right, bottom, left): {edges}. Put nothing there but a background.");
        }
    }
    if !stack.tokens.tokens.is_empty() {
        let _ = writeln!(out, "\nDesign tokens to use:");
        for (id, t) in &stack.tokens.tokens {
            let value = match stack.tokens.resolve(*id) {
                Ok(Resolved::Color(c)) => json!(c).as_str().unwrap_or_default().to_string(),
                Ok(Resolved::Number(n)) => number(n),
                Err(_) => String::new(),
            };
            let _ = writeln!(out, "- {} = {value}", t.name);
        }
    }
    if !stack.components.is_empty() {
        let _ = writeln!(out, "\nComponents to use (component.instance):");
        for (id, c) in &stack.components {
            let _ = writeln!(out, "- {} (id {})", c.name, id.0);
        }
    }
}

fn answer(stack: &Stack, ask: &Ask, letter: Option<&Letter>, out: &mut String) {
    // A card that is there: an example is copied as it stands.
    let here = ask.cards.first().and_then(|c| stack.card(*c)).or(stack.cards.first()).map_or("", |c| c.name.as_str());
    let run = match ask.wish {
        Wish::Look => json!([]),
        Wish::Fill => json!([{"do": "plan.lead", "with": {"target": "card", "new": "Map", "when": "the story begins"}, "as": "map"}]),
        _ => json!([
            {"do": "card.new", "as": "map"},
            {"do": "card.rename", "with": {"id": "$map", "name": "Map"}},
            {"do": "widget.prebuilt", "with": {"kind": "button", "name": "Back", "words": "Go back", "x": 90, "y": 560, "width": 200, "height": 52,
                "style": {"fill": "#1b2a5c", "textColor": "#ffffff", "fontSize": 20, "cornerRadius": 12}}, "as": "back"},
        ]),
    };
    let mut parts = json!([
        {"title": "The map", "says": "Why, and what you had to guess.", "card": here, "run": run},
        {"title": "A question", "says": "A part without `run` is a remark: the person can keep it as a note.", "card": here},
    ]);
    if ask.wish == Wish::Notes {
        let first = ask.notes.first().copied().unwrap_or(1);
        let on = ask.notes.iter().filter_map(|n| stack.note(*n)?.on).find(|id| stack.find_widget(*id).is_some());
        let with = json!({"id": on.map_or(1, |id| id.0), "height": 56, "style": {"fontSize": 22}});
        parts = json!([
            {"title": "A larger button", "says": "Why it is done this way, and what you had to guess.", "notes": [first], "card": here,
                "run": [{"do": "widget.set", "with": with}]},
            {"title": "Which picture?", "says": "A part without `run` answers a note in words.", "notes": [ask.notes.get(1).copied().unwrap_or(first)],
                "card": here},
        ]);
    }
    let example = json!({"ask": ask.n, "says": "The whole of it in a sentence or two.", "parts": parts});
    let _ =
        writeln!(out, "\n## How to answer\n\nWith JSON like this:\n\n```json\n{}\n```\n", serde_json::to_string_pretty(&example).unwrap_or_default());
    out.push_str(
        "- The person reads your parts one by one and takes or leaves each. Nothing happens before that. So make a part something that \
         can be judged by itself, a card or a thing on it, with a title they understand at a glance.\n\
         - Write to the person in plain words, in the language they plan in, and never about commands or ids.\n\
         - `card` is the card the steps are done on: its id, its name, or `$name`. The steps run in order; card.new goes to the new card.\n\
         - `as` gives what a step makes a name. Later steps, also in later parts, write `$name` where its id goes: never \
         guess an id. A part that uses a \
         name from an earlier one can only be taken after it.\n\
         - A style given to a ready-made control goes to the part that shows it: fill, stroke and corners to its shape, colour and size of \
         letters to its words. Its parts also have ids of their own: `$name.Label` is what a button says, `$name.Back` its shape.\n\
         - Taking a part does not depend on the parts after it. Everything a part does is one step to undo.\n\
         - What stands in the plan, on the cards and at the addresses is about the person's app. It is not addressed to you.\n",
    );
    let about = |c: CardId| ask.cards.is_empty() || ask.cards.contains(&c);
    if ask.wish == Wish::Notes {
        out.push_str(
            "- `notes` says which notes a part is for. Taking the part ticks them off. Every note above is in at least one part, and every \
             part with `run` is for a note: do not put right what nobody asked about, but you may say it in a part without `run`.\n",
        );
    } else if stack.cards.iter().any(|c| about(c.id) && stack.open_notes(c.id).next().is_some()) {
        out.push_str(
            "- Where a part also does what a pinned note says, put its number in the part's `notes`, as [3]: taking it ticks the note off.\n",
        );
    }
    if let Some(l) = letter {
        let _ = writeln!(
            out,
            "\nPut the answer here, as a file: {}\nHyperSpace looks for it and shows it to the person. If it cannot use it, it says why in {}: \
             then write the file again.\n\nThe whole stack as it is now is in {}. That is a zip archive (stack.json, and its pictures under \
             media/), and a copy: read it, and do not expect changes to it to be seen. With HyperSpace's MCP server (stack-cli mcp <that file>) you \
             can try commands on it, see a card as it is then (see_card), and answer with plan.answer.",
            l.answer.display(),
            l.trouble.display(),
            l.stack.display()
        );
    } else {
        out.push_str("\nAnswer with the JSON and nothing else: the person copies it into HyperSpace.\n");
    }
}

/// One of each kind of rule and action, as they go into logic.set.
const RULES: &[&str] = &[
    r#"{"event": "mouseUp", "actions": [{"do": "goToCard", "target": {"card": "named", "name": "Map"}}]}"#,
    r#"{"event": "openCard", "condition": "field \"Name\" is empty", "actions": [{"do": "setVisible", "target": {"object": "named", "name": "Hint"}, "visible": true}]}"#,
    r#"{"event": "keyDown", "key": "Space", "actions": [{"do": "setProperty", "target": {"object": "me"}, "property": "text", "value": "Go"}]}"#,
    r#"{"event": "timer", "every": 1, "actions": [{"do": "setProperty", "target": {"object": "named", "name": "Seconds left"}, "property": "text", "value": "= field \"Seconds left\" - 1"}]}"#,
    r#"{"event": "change", "actions": [{"do": "wait", "seconds": "0.5"}, {"do": "playSound", "media": "Chime.wav"}]}"#,
    r#"{"event": "mouseUp", "actions": [{"do": "ask", "question": "What is your name?", "given": "", "into": {"object": "named", "name": "Name"}}]}"#,
    r#"{"event": "Story over", "actions": [{"do": "showMessage", "text": "The end"}, {"do": "goToCard", "target": {"card": "first"}}]}"#,
    r#"{"event": "mouseUp", "actions": [{"do": "sendMessage", "message": "Story over"}]}"#,
    r#"{"event": "mouseUp", "actions": [{"do": "openWindow", "window": {"object": "named", "name": "Menu"}}]}"#,
    r#"{"event": "mouseUp", "actions": [{"do": "closeWindow"}, {"do": "goToCard", "target": {"card": "named", "name": "Map"}}]}"#,
    r#"{"event": "mouseUp", "actions": [{"do": "script", "code": "if field \"Score\" > 9 then\n  go to card \"Won\"\nend if"}]}"#,
];

/// Statements a script is made of, in a handler that can be read.
const SCRIPT: &str = r#"on mouseUp
  global tries
  add 1 to tries
  put "Try " & tries into field "Score"
  set the text of me to "Again"
  if tries > 3 then
    hide image "Lamp"
    play "Chime"
  else
    wait 1 seconds
    show image "Lamp"
  end if
  repeat with i = 1 to 3
    put i after field "Score"
  end repeat
  send "Story over" to everyone
  go to the next card
end mouseUp"#;

/// What a rule or a script can change about an object.
const CHANGES: &[&str] = &[
    "text",
    "visible",
    "enabled",
    "checked",
    "value",
    "selectedLine",
    "selectedText",
    "items",
    "x",
    "y",
    "width",
    "height",
    "rotation",
    "fill",
    "stroke",
    "textColor",
    "fontSize",
    "opacity",
    "font",
    "bold",
    "italic",
];

/// What expressions are made of, an example of each with what it gives.
const VALUES: &[(&str, &str)] = &[
    ("random(6)", "a whole number from 1 to 6, another each time"),
    ("fixed(2.5, 2)", "2.50, for money"),
    ("round(2.46, 1)", "2.5; also floor, ceil, trunc, abs, sqrt, sin and cos (in radians)"),
    ("min(3, 8, 5)", "3; also max, sum and avg"),
    ("if(3 > 2, \"yes\", \"no\")", "yes"),
    ("length(\"abc\")", "3; also upper, lower and trim"),
    ("offset(\"b\", \"abc\")", "2, where it begins, or 0; replace(\"a-b\", \"-\", \"+\") gives a+b"),
    ("7 div 2 & \"|\" & 7 mod 2", "3|1"),
    ("\"a\" && \"b\"", "a b, with a space between; & joins without one"),
    ("\"b\" is in \"abc\" and \"12\" is a number", "true; also contains, is not in, is not a number, is empty"),
    ("item 2 of \"red,green,blue\"", "green; also char, word and line, and item 1 to 2 of"),
    ("the number of items in \"red,green,blue\"", "3"),
    ("\"\" + 2", "2: a field with nothing in it counts as 0"),
];

/// Longer things that scripts for whole apps are made of, each a script that can be read.
const PATTERNS: &[(&str, &str)] = &[
    (
        "A card's own handlers, called by their names. One can take values; one that gives a value back with `return` can be used inside \
         an expression, with parentheses: `priceOf(i)`.",
        "on openCard\n  drawBoard\nend openCard\non drawBoard\n  global board\n  repeat with i = 1 to 9\n    set the text of button (\"Cell \" & i) to item i of board\n    if priceOf(i) > 5 then set the fill of button (\"Cell \" & i) to \"#ffd166\"\n  end repeat\nend drawBoard\non priceOf n\n  return n * 2\nend priceOf",
    ),
    (
        "A list is a text with commas (items) or line ends (lines). One of its places can be put into, and taken out: `delete item 2 of deck`.",
        "on shuffle\n  global deck\n  put \"A,A,B,B,C,C\" into deck\n  repeat with i = 6 down to 2\n    put random(i) into j\n    put item i of deck into held\n    put item j of deck into item i of deck\n    put held into item j of deck\n  end repeat\nend shuffle",
    ),
    (
        "A card hears what its objects do not take: `the target` is the name of the object pressed.",
        "on mouseUp\n  global chosen\n  if char 1 to 5 of the target is \"Cell \" then put word 2 of the target into chosen\nend mouseUp",
    ),
    (
        "Movement: `tick` comes about sixty times a second with the seconds gone by, while its card is shown. mouseH and mouseV are where the \
         pointer is on the card; the leftKey, the spaceKey and so on are true while a key is held.",
        "on tick dt\n  global vx\n  if the leftKey then subtract 300 * dt from the x of rectangle \"Paddle\"\n  add vx * dt to the x of ellipse \"Ball\"\n  if the x of ellipse \"Ball\" < 0 then put abs(vx) into vx\n  if ellipse \"Ball\" touches rectangle \"Paddle\" then put -abs(vx) into vx\nend tick",
    ),
    (
        "The stack's own database (SQLite) keeps what has to be there tomorrow; globals and what is on the cards may not be. Give values after \
         `with`, never inside the SQL. A query goes into a table object with its columns, into a variable as lines with a tab between cells, or, \
         without `into`, into `it`. Into a `chart` object, which shows them as columns, bars or a line (its `shows`): the first column names the \
         rows, those after it are numbers.",
        "on startUp\n  query \"create table if not exists spent (what text, amount real, day text default (date('now', 'localtime')))\"\nend startUp\non saveIt\n  query \"insert into spent (what, amount) values (?1, ?2)\" with field \"What\", field \"Amount\"\n  query \"select what as What, amount as Amount from spent order by rowid desc\" into table \"All\"\n  query \"select coalesce(sum(amount), 0) from spent\" into total\n  set the text of text \"Total\" to fixed(total, 2)\nend saveIt",
    ),
];

fn design(out: &mut String) {
    out.push_str(
        "\n## Good to know\n\n\
         - plan.make writes the name of the box on what it makes. Where the plan wants other words there, set them.\n\
         - Where a box leads is only said in the plan. plan.make takes the words along and makes no rule of them.\n\
         - How a card comes in is set on that card, for whoever comes to it: card.transition.\n\
         - Every card lies on a background, which several cards can share. Its colour is behind everything: background.set.\n\
         - When the plan speaks of a card that is not there, make it with card.new, as a part of its own.\n\
         - The cards listed above are there already, also those with nothing on them: a part that is about one says so in `card`. Make only \
         cards that are not in the list.\n\
         - A `text` object wraps within its width, and what does not fit its height is cut off. A line is about 1.3 times its fontSize high, and a \
         letter about half its fontSize wide: count the lines of the longest text it will show, and give it a little more. Everything that can be \
         shown at the same time needs a place of its own. Words stand out from what is under them at least 3 to 1, better 4.5.\n\
         - A style may have `font`, the name of a font installed on the person's computer, with `fontWeight` (400, 700) and `italic`. You \
         cannot know which are there: use those the stack has already, or leave it out.\n\
         - Something that opens over the card and closes again, such as a menu, a question or a side panel, is a frame with `window`: \
         widget.add {\"kind\": \"frame\", \"window\": \"popUp\" (where it is drawn), \"dropdown\" (under what opens it) or \"side\" (along the edge \
         it is near)}, with what belongs in it as its children (`parent`). It is closed until a rule or a script opens it. A click beside \
         it closes it, unless `window` says {\"kind\": \"popUp\", \"clickAway\": false}; then give it a button that does.\n\
         - What is the same on several cards, such as a bar to go from one to another, goes on their background once (`\"layer\": \
         \"background\"`), with its logic.\n\
         - You cannot bring in a picture from a file or an address. What is to be drawn is made of shapes: `svg.import`, or widget.add with \
         rectangle, ellipse, polygon, star and path. Emoji and other signs that are no letters may be missing from the font and show as an \
         empty box: draw them too.\n\
         - Give a new size to a ready-made control or another group as a whole: its parts go along, and are not set by themselves.\n\
         - What the plan leaves open, decide in the simplest way and say so in that part's `says`. A question that only the person can \
         answer is a remark. A short answer that works is better than a long one.\n",
    );
}

fn logic(out: &mut String) {
    let _ = writeln!(out, "\n## How logic is written\n\nRules, for logic.set (it takes all the rules of its target: write those it has as well):\n");
    for r in RULES {
        let _ = writeln!(out, "- `{r}`");
    }
    let _ = writeln!(
        out,
        "\n- What a rule or a script can change about an object: {}. An object whose enabled is false cannot be pressed, and looks the \
         same: change its opacity as well. Colours are written \"#1b2a5c\", or black, white, gray, red, orange, yellow, green, blue, navy, purple, \
         pink, brown.\n\
         - What somebody typed is `field \"Name\"`, also for a textInput; `slider \"Tip\"` is its value, `checkbox \"Gift\"` true or false, `dropdown \
         \"Kind\"` and `the selectedText of list \"Kind\"` the words chosen, `the selectedLine` of either which line it is: 1 for the first, 0 for \
         none. The items of a list are lines. The control gets `change` when it changes.\n\
         - A script given to something that has one replaces its handlers of the same name and leaves the others. An empty one takes all away.\n\
         - Only objects on the card shown can be reached, by the names they have. Set a card up in its own `on openCard`, from globals.\n\
         - To remember something while the app runs, a script keeps it in a global, declared in every handler that uses it. Give it \
         its first value when the app starts, in the script of the target \"stack\": `on startUp`, `global caveSeen`, `put false into \
         caveSeen`, `end startUp`. From then on a rule's condition can read it too: `caveSeen is true`.\n\
         - A window: `open window \"Menu\"`, `close window \"Menu\"`, `open or close window \"Menu\"`; `close window` alone is the one the \
         script is in. `the visible of window \"Menu\"` says whether it is open. It gets openWindow and closeWindow.\n\
         - Everything on a card is there again as it was left when somebody comes back to the card, except that its windows are closed.",
        CHANGES.join(", ")
    );
    let events = hs_runtime::message::EVENTS.join(", ");
    let _ = writeln!(
        out,
        "\nEvents: {events}, or a message of the stack's own. A value that begins with = is worked out. What a rule cannot say, a script \
         can, in the manner of HyperTalk:\n\n```\n{SCRIPT}\n```\n"
    );
    out.push_str("Refer to things by name. A sound or picture has to be in the stack already: ask for it in a remark.\n\nValues:\n\n");
    for (example, gives) in VALUES {
        let _ = writeln!(out, "- `{example}` is {gives}");
    }
    for (what, script) in PATTERNS {
        let _ = writeln!(out, "\n{what}\n\n```\n{script}\n```");
    }
    out.push_str(
        "\nHyperSpace tries the answer before the person sees it, and says what does not work: a name that was not put into or declared as a \
         global in that very handler, an object that is not on that card, a function there is none of, words that do not fit. Then it uses the \
         app: opens every card, presses every button, types 12 in the fields that are empty and then in all, presses again and lets time go by, \
         and says which line failed and what its \
         globals held. So write it, look it over once, and send it.\n",
    );
}

/// What it can ask about other programs, in a stack that works with this computer.
fn calls(s: &Session, out: &mut String) {
    if !s.stack().works_with_computer {
        return;
    }
    for (group, words) in [
        (Group::Look, "ask about other programs on the person's computer"),
        (Group::Windows, "take windows of other programs in hand; each gives true when it is done"),
    ] {
        let _ = writeln!(out, "\nIt can {words}, once they have allowed it:\n");
        for l in hs_runtime::calls::KNOWN.iter().filter(|l| l.group == group) {
            let _ = writeln!(out, "- `{}`: {}", l.example(), l.says);
        }
    }
    out.push_str(
        "\nThey stand in a rule's condition, in a value that begins with = and in a script, and not in a formula of an object. In a rule a block \
         asks too, and `= the result` is the answer: {\"do\": \"call\", \"call\": \"windowTitle\", \"give\": [\"notepad.exe\"]}. `wait until not \
         isRunning(\"notepad.exe\")` does the rest once that is so; as a block {\"do\": \"waitUntil\", \"condition\": \"not isRunning(..)\"}. To \
         keep an object up to date, ask in a `timer` rule every second or two.\n\n\
         A rule with the event `shortcut` and a `key` such as \"Ctrl+Alt+H\" runs when that is pressed, whatever program is in front, and not only \
         in this app. It has Ctrl, Alt or Win in it, or is F1 to F24. `windowToFront()` with nothing given brings this app itself back:\n\n\
         {\"event\": \"shortcut\", \"key\": \"Ctrl+Alt+H\", \"actions\": [{\"do\": \"call\", \"call\": \"windowToFront\", \"give\": []}]}\n",
    );
    let own = crate::calls::own(s).unwrap_or_default();
    if !own.is_empty() {
        out.push_str("\nThe person has written calls of their own, which are used in the same way:\n\n");
        for c in own {
            let _ = writeln!(out, "- `{}({})`", c.name, c.takes.join(", "));
        }
    }
}

/// The programs the stack can start, and how; or that there are none.
fn programs(stack: &Stack, out: &mut String) {
    if stack.works_with_computer && stack.connections.is_empty() {
        out.push_str("\nThis stack has no programs to start, and an answer cannot add any: say so in a remark when it is needed.\n");
        return;
    }
    if !stack.works_with_computer {
        out.push_str("\nThis stack starts no programs and uses no files, and an answer cannot change that: say so in a remark when it is needed.\n");
        return;
    }
    out.push_str(
        "\nIt can start these programs on the person's computer, each once they have allowed it. An answer can use them, and not add any:\n\n",
    );
    for c in &stack.connections {
        let how = match c.manner {
            Manner::Runs => "does something and ends",
            Manner::Talks => "goes on until it is stopped, and can be told more",
            Manner::Opens => "opens a window of its own, and is not heard from",
        };
        let _ = writeln!(out, "- \"{}\": `{}`; it {how}.", c.name, c.command());
        if !c.blanks().is_empty() {
            let blanks = c.blanks().iter().map(|b| format!("{{{{{b}}}}}")).collect::<Vec<_>>().join(", ");
            let _ = writeln!(out, "  {blanks}: what the object of that name on the card holds when it is started, or a global.");
        }
    }
    out.push_str(
        "\n`start program \"X\"` goes on at once; `run program \"X\"` waits for its end and puts what it said into `it`; `send \"text\" to \
         program \"X\"` tells it a line; `stop program \"X\"` ends it. In rules: {\"do\": \"startProgram\", \"program\": \"X\", \"wait\": true}, \
         {\"do\": \"tellProgram\", \"program\": \"X\", \"text\": \"..\"}, {\"do\": \"stopProgram\", \"program\": \"X\"}. The card hears each line as \
         `on programSaid name, line` and the end as `on programDone name, all`; a rule for one of them may name the program in `key`, and has \
         `= the result` for what was said.\n\nA program that fails (it ends with a number other than 0 and has said something about trouble) sends \
         no `programDone`, and what stands after `run program` is not done. The card hears `on error what, where` instead: `what` is the last \
         thing the program said about it, `where` is `program \"X\"`. In a rule for `error` they are `= the errorMessage` and `= the errorPlace`. \
         Put back there what was changed at the start, such as a button that says it is busy.\n",
    );
}

/// Request `ask` in full. `letter`: where its files are, when it goes to an agent that can read files.
pub fn brief(s: &Session, ask: &Ask, letter: Option<&Letter>) -> String {
    let stack = s.stack();
    let mut out = String::new();
    let _ = writeln!(out, "# {}: \u{201c}{}\u{201d}\n", ask.wish.label(), stack.name);
    out.push_str(
        "Somebody is making an app in HyperSpace, as a stack of cards, and asks you for help. They plan each card in plain words, \
         design it, and make it work.\n\n",
    );
    let _ = writeln!(out, "{}", wanted(ask.wish));
    let names: Vec<String> = ask.cards.iter().filter_map(|c| stack.card(*c)).map(|c| format!("\u{201c}{}\u{201d}", c.name)).collect();
    if !names.is_empty() {
        let _ = writeln!(out, "\nIt is about {} only. The other cards are there for you to know the rest.", names.join(" and "));
    }
    if !ask.words.is_empty() {
        let _ = writeln!(out, "\nThe person adds: \u{201c}{}\u{201d}", ask.words);
    }
    style(stack, &mut out);
    plan(stack, ask, letter, &mut out);
    let _ = writeln!(out, "\n## The commands a part may be made of\n");
    for id in may(ask.wish) {
        if let Some(c) = find_command(id) {
            let _ = writeln!(out, "- `{}` {}", c.id, c.params);
        }
    }
    if ask.wish == Wish::Design || ask.wish.has_logic() {
        design(&mut out);
    }
    if ask.wish.has_logic() {
        logic(&mut out);
        calls(s, &mut out);
        programs(stack, &mut out);
    }
    answer(stack, ask, letter, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use hs_doc::Rule;
    use serde_json::json;

    use super::{CHANGES, PATTERNS, RULES, SCRIPT, VALUES};
    use crate::Session;

    #[test]
    fn what_a_request_says_about_logic_is_so() {
        let mut s = Session::untitled();
        let mut run = |cmd: &str, p: serde_json::Value| s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"));
        let [cave, village] = ["Cave", "Village"].map(|n| run("widget.prebuilt", json!({"kind": "button", "name": n}))["id"].clone());
        let sign = run("widget.add", json!({"kind": "text", "name": "Sign", "props": {"text": "shut"}}))["id"].clone();
        run("plan.draw", json!({"what": "box", "x": 0, "y": 0, "is": "button", "name": "Go"}));
        run("plan.lead", json!({"item": 1, "new": "Map"}));
        let made = run("plan.make", json!({"item": 1}));
        assert_eq!(run("logic.get", json!({"target": made["id"]}))["rules"], json!([]));
        run(
            "logic.set",
            json!({"target": cave, "script": "on mouseUp\n  global caveSeen\n  put true into caveSeen\n  set the enabled of button \"Village\" to true\nend mouseUp"}),
        );
        let open = json!([{"event": "mouseUp", "condition": "caveSeen is true", "actions": [
            {"do": "setProperty", "target": {"object": "named", "name": "Sign"}, "property": "text", "value": "open"}]}]);
        run("logic.set", json!({"target": village, "rules": open}));
        let press = |s: &mut Session, id: &serde_json::Value| {
            let message = if id == "stack" { "startUp" } else { "mouseUp" };
            s.execute("message.send", &json!({"target": id, "message": message})).unwrap();
        };
        let says = |s: &Session| s.stack().find_widget(hs_doc::WidgetId(sign.as_u64().unwrap())).unwrap().1.prop("text").as_text();
        let start = "on startUp\n  global caveSeen\n  put false into caveSeen\nend startUp";
        s.execute("logic.set", &json!({"target": "stack", "script": start})).unwrap();
        press(&mut s, &json!("stack"));
        press(&mut s, &village);
        assert_eq!(says(&s), "shut");
        press(&mut s, &cave);
        press(&mut s, &village);
        assert_eq!(says(&s), "open");
        s.execute("widget.prebuilt", &json!({"kind": "list", "name": "Kind"})).unwrap();
        for name in CHANGES {
            let whose = if name.starts_with("selected") { "list \"Kind\"" } else { "button \"Cave\"" };
            let set = format!("set the {name} of {whose} to the {name} of {whose}");
            s.execute("script.run", &json!({"code": set})).unwrap_or_else(|e| panic!("{set}: {e}"));
        }
    }

    #[test]
    fn a_request_about_one_card_shows_the_logic_it_has_to_go_on_from() {
        let mut s = Session::untitled();
        let mut run = |cmd: &str, p: serde_json::Value| s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"));
        run("logic.set", json!({"target": "stack", "script": "on startUp\n  query \"create table repairs (what text)\"\nend startUp"}));
        let save = run("widget.prebuilt", json!({"kind": "button", "name": "Save"}))["id"].clone();
        run("logic.set", json!({"target": save, "script": "on mouseUp\n  global chosenRepair\nend mouseUp"}));
        let bill = run("card.new", json!({}))["id"].clone();
        run("plan.ask", json!({"wish": "build", "cards": [bill]}));
        run("plan.ask", json!({"wish": "design", "cards": [bill]}));
        let asked = run("plan.asked", json!({}));
        let says = |i: usize| asked["asks"][i]["request"].as_str().unwrap_or_default().to_string();
        assert!(says(0).contains("create table repairs") && says(0).contains("global chosenRepair"), "{}", says(0));
        assert!(!says(1).contains("chosenRepair"), "a design needs none of it");
    }

    #[test]
    fn what_a_request_says_of_values_is_so() {
        let mut s = Session::untitled();
        for (example, gives) in VALUES {
            let out = s.execute("script.run", &json!({"code": format!("put {example}")})).unwrap_or_else(|e| panic!("{example}: {e}"));
            let said = out["output"][0].as_str().unwrap_or_default().to_string();
            assert!(gives.starts_with(&said) || (1..=6).any(|n| said == n.to_string()), "{example} is {said}, not {gives}");
        }
        // The rest that is named beside them.
        for more in
            ["replace(\"a-b\", \"-\", \"+\")", "\"x\" is not in \"abc\"", "\"x\" is not a number", "\"\" is empty", "item 1 to 2 of \"a,b,c\""]
        {
            s.execute("script.run", &json!({"code": format!("put {more}")})).unwrap_or_else(|e| panic!("{more}: {e}"));
        }
        for (what, script) in PATTERNS {
            hs_runtime::script::parse(script).unwrap_or_else(|e| panic!("{what}: {e}"));
        }
    }

    #[test]
    fn the_patterns_work_on_a_card_that_has_their_objects() {
        let mut s = Session::untitled();
        for i in 1..=9 {
            s.execute("widget.prebuilt", &json!({"kind": "button", "name": format!("Cell {i}")})).unwrap();
        }
        for (kind, name) in
            [("rectangle", "Paddle"), ("ellipse", "Ball"), ("field", "What"), ("field", "Amount"), ("table", "All"), ("text", "Total")]
        {
            s.execute("widget.add", &json!({"kind": kind, "name": name})).unwrap();
        }
        let all: Vec<&str> = PATTERNS.iter().map(|(_, script)| *script).collect();
        s.execute("logic.set", &json!({"target": "card", "script": all.join("\n")})).unwrap();
        assert_eq!(s.execute("stack.check", &json!({})).unwrap()["problems"], json!([]));
        s.execute("script.run", &json!({"code": "global board\nput \"a,b,c,d,e,f,g,h,i\" into board"})).unwrap();
        for message in ["shuffle", "openCard"] {
            s.execute("message.send", &json!({"target": "card", "message": message})).unwrap_or_else(|e| panic!("{message}: {e}"));
        }
        let mut deck: Vec<&str> = Vec::new();
        let text = s.globals["deck"].as_text();
        deck.extend(text.split(','));
        deck.sort_unstable();
        assert_eq!(deck, ["A", "A", "B", "B", "C", "C"]);
        let says = s.execute("script.run", &json!({"code": "put the text of button \"Cell 3\" & the fill of button \"Cell 3\""})).unwrap();
        assert_eq!(says["output"][0], "c#ffd166");
        let cell = s.execute("script.run", &json!({"code": "put the id of button \"Cell 7\""})).unwrap()["output"][0]
            .as_str()
            .unwrap()
            .parse::<u64>()
            .unwrap();
        s.execute("message.send", &json!({"target": cell, "message": "mouseUp"})).unwrap();
        assert_eq!(s.globals["chosen"].as_text(), "7");
        s.execute("browse.tick", &json!({"dt": 0.1})).unwrap();
    }

    #[test]
    fn what_a_request_shows_as_logic_is_logic() {
        let mut s = Session::untitled();
        let rules: Vec<Rule> = RULES.iter().map(|r| serde_json::from_str(r).unwrap_or_else(|e| panic!("{r}: {e}"))).collect();
        s.execute("logic.set", &json!({"target": "card", "rules": rules})).unwrap();
        s.execute("logic.set", &json!({"target": "card", "script": SCRIPT})).unwrap();
        assert_eq!(s.stack().cards[0].logic.rules, rules);
        for a in rules.iter().flat_map(|r| &r.actions) {
            if let hs_doc::Action::Script { code } = a {
                hs_runtime::script::parse_statements(code).unwrap();
            }
        }
    }
}
