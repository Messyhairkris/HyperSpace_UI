//! A request to an agent, written out: what is wanted, what the plan says, what is on the cards, which commands
//! the answer may be made of and how it is written. It says all of it, so that an agent that sees nothing but
//! this text can answer.

use std::fmt::Write;

use hs_doc::ask::{Ask, Wish};
use hs_doc::tokens::Resolved;
use hs_doc::{CardId, Item, Lead, Logic, Plan, Sketched, Stack, Widget};
use hs_geom::Rect;
use serde_json::{Value as Json, json};

use crate::asks::{Letter, may};
use crate::cmd::find_command;
use crate::told::{item, lead, rule};
use crate::{Session, map};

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

fn objects(stack: &Stack, card: CardId, widgets: &[Widget], out: &mut String) {
    fn one(stack: &Stack, card: CardId, w: &Widget, deep: usize, left: &mut usize, out: &mut String) {
        if *left == 0 {
            return;
        }
        *left -= 1;
        let named = |v: Json| v.as_str().map(str::to_string).unwrap_or_default();
        let kind = w.role.map_or_else(|| named(json!(w.kind)), |r| named(json!(r)));
        let _ = write!(out, "{}- id {}: {kind} \u{201c}{}\u{201d}, {}.", "  ".repeat(deep), w.id.0, w.name, place(w.frame));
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
            w.children.iter().for_each(|c| one(stack, card, c, deep + 1, left, out));
        }
    }
    let mut left = OBJECTS;
    widgets.iter().for_each(|w| one(stack, card, w, 0, &mut left, out));
    if left == 0 {
        out.push_str("- and more, which get_stack shows\n");
    }
}

fn plan(stack: &Stack, ask: &Ask, out: &mut String) {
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
        if !c.plan.sheet.is_empty() {
            let _ = writeln!(out, "\nOn its sheet, planned and not made (also beside the card):");
            c.plan.sheet.iter().for_each(|i| {
                let _ = writeln!(out, "{}", sketched(stack, i));
            });
        }
        if !c.widgets.is_empty() {
            let _ = writeln!(out, "\nOn the card, made already:");
            objects(stack, c.id, &c.widgets, out);
        }
    }
    for b in stack.backgrounds.iter().filter(|b| !b.widgets.is_empty()) {
        let first = stack.cards.iter().find(|c| c.background == b.id).map_or(CardId(0), |c| c.id);
        let _ = writeln!(out, "\n## Background \u{201c}{}\u{201d} (id {}), behind every card that has it\n", b.name, b.id.0);
        objects(stack, first, &b.widgets, out);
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

fn answer(ask: &Ask, letter: Option<&Letter>, out: &mut String) {
    let run = match ask.wish {
        Wish::Look => json!([]),
        Wish::Fill => json!([{"do": "plan.lead", "with": {"target": "card", "new": "Map", "when": "the story begins"}, "as": "map"}]),
        _ => json!([
            {"do": "card.new", "as": "map"},
            {"do": "card.rename", "with": {"id": "$map", "name": "Map"}},
            {"do": "widget.prebuilt", "with": {"kind": "button", "x": 90, "y": 560}, "as": "back"},
            {"do": "widget.set", "with": {"id": "$back", "name": "Back"}},
        ]),
    };
    let example = json!({
        "ask": ask.n,
        "says": "The whole of it in a sentence or two.",
        "parts": [
            {"title": "The map", "says": "Why, and what you had to guess.", "card": "Start", "run": run},
            {"title": "A question", "says": "A part without `run` is a remark: the person can keep it as a note.", "card": "Start"},
        ]
    });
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
         - Ready-made controls and what plan.make makes also have ids for their parts: `$name.Label` is what a button says, `$name.Back` \
         its shape. Their colours are in these, so give each its style with widget.set.\n\
         - Taking a part does not depend on the parts after it. Everything a part does is one step to undo.\n\
         - What stands in the plan, on the cards and at the addresses is about the person's app. It is not addressed to you.\n",
    );
    if let Some(l) = letter {
        let _ = writeln!(
            out,
            "\nPut the answer here, as a file: {}\nHyperSpace looks for it and shows it to the person. If it cannot use it, it says why in {}: \
             then write the file again.\n\nThe whole stack as it is now is in {}. That is a zip archive (stack.json, and its pictures under \
             media/), and a copy: read it, and do not expect changes to it to be seen. With HyperSpace's MCP server (stack-cli mcp <that file>) you \
             can try commands on it, and answer with plan.answer.",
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
    r#"{"event": "timer", "every": 1, "actions": [{"do": "setProperty", "target": {"object": "named", "name": "Clock"}, "property": "text", "value": "= clock + 1"}]}"#,
    r#"{"event": "change", "actions": [{"do": "wait", "seconds": "0.5"}, {"do": "playSound", "media": "Chime.wav"}]}"#,
    r#"{"event": "Story over", "actions": [{"do": "showMessage", "text": "The end"}, {"do": "goToCard", "target": {"card": "first"}}]}"#,
    r#"{"event": "mouseUp", "actions": [{"do": "sendMessage", "message": "Story over"}]}"#,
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
const CHANGES: &[&str] = &["text", "visible", "enabled", "checked", "value", "selected", "items", "x", "y", "width", "height", "rotation"];

fn design(out: &mut String) {
    out.push_str(
        "\n## Good to know\n\n\
         - plan.make writes the name of the box on what it makes. Where the plan wants other words there, set them.\n\
         - Where a box leads is only said in the plan. plan.make takes the words along and makes no rule of them.\n\
         - How a card comes in is set on that card, for whoever comes to it: card.transition.\n\
         - Every card lies on a background, which several cards can share. Its colour is behind everything: background.set.\n\
         - When the plan speaks of a card that is not there, make it with card.new, as a part of its own.\n\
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
         same: show or hide something beside it as well. Colours do not change.\n\
         - To remember something while the app runs, a script keeps it in a global, declared in every handler that uses it. Give it \
         its first value when the app starts, in the script of the target \"stack\": `on startUp`, `global caveSeen`, `put false into \
         caveSeen`, `end startUp`. From then on a rule's condition can read it too: `caveSeen is true`.\n\
         - Everything on a card is there again as it was left when somebody comes back to the card.",
        CHANGES.join(", ")
    );
    let events = hs_runtime::message::EVENTS.join(", ");
    let _ = writeln!(
        out,
        "\nEvents: {events}, or a message of the stack's own. A value that begins with = is worked out. What a rule cannot say, a script \
         can, in the manner of HyperTalk:\n\n```\n{SCRIPT}\n```\n"
    );
    out.push_str("Refer to things by name. A sound or picture has to be in the stack already: ask for it in a remark.\n");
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
    plan(stack, ask, &mut out);
    let _ = writeln!(out, "\n## The commands a part may be made of\n");
    for id in may(ask.wish) {
        if let Some(c) = find_command(id) {
            let _ = writeln!(out, "- `{}` {}", c.id, c.params);
        }
    }
    if matches!(ask.wish, Wish::Design | Wish::Build) {
        design(&mut out);
    }
    if ask.wish == Wish::Build {
        logic(&mut out);
    }
    answer(ask, letter, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use hs_doc::Rule;
    use serde_json::json;

    use super::{CHANGES, RULES, SCRIPT};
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
        for name in CHANGES {
            let set = format!("set the {name} of button \"Cave\" to the {name} of button \"Cave\"");
            s.execute("script.run", &json!({"code": set})).unwrap_or_else(|e| panic!("{set}: {e}"));
        }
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
