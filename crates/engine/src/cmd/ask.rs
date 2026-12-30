//! Requests to agents about the plan (`crate::asks`): asking, reading what was asked, answering, and taking or
//! leaving the parts of an answer. Only the person asks, takes and leaves; an agent answers.

use hs_doc::CardId;
use hs_doc::ask::{Answer, Ask, Stage, Wish};
use serde_json::{Value as Json, json};

use super::CommandSpec;
use super::params::{opt_bool, opt_str, parse, req_u64};
use crate::{EngineError, Result, Session, asks, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "plan.ask",
            "Ask an agent",
            "{wish: \"look\"|\"fill\"|\"design\"|\"build\"|\"notes\", words?: what it should know, cards?: [card id] (default all), whole?: true to ask for all of it at once} (the person asks: look the plan over, fill in what is missing, make the design, build it, logic too, or do what the open notes on those cards say. Building more than three cards is asked in stages, the look first and then the logic of a few at a time; plan.next goes on. Returns {ask, stages}. The answer comes in parts and changes nothing until the person takes them)",
            false,
            ask
        ),
        spec!(
            "plan.asked",
            "Read what is asked",
            "{ask?: number} (what the person asks of agents: {asks: [{ask, wish, words, cards, notes, answered, parts: [{title, fate}], request: all of it in words, with the plan, the commands and how to answer}], elsewhere: [copies of this stack that have a request waiting: open one with file.open]})",
            false,
            asked
        ),
        spec!(
            "plan.answer",
            "Answer what is asked",
            "{ask: number, says?: all of it in a few words, parts: [{title, says?, card?: id, name or $name, notes?: [number of a note it is for], run?: [{do: command, with?: its parameters, as?: name}]}]} (as the request says. Every part is tried on a copy first, and refused with what does not work; then it waits for the person, who takes or leaves each part. Returns {parts, sent?: the file it went to})",
            false,
            answer
        ),
        spec!("plan.take", "Take a part", "{ask, part: its place in the answer, from 0} (the person's: does what the part says)", true, take),
        spec!("plan.leave", "Leave a part", "{ask, part, back?: true puts it back} (the person's)", true, leave),
        spec!(
            "plan.next",
            "Ask for what comes next",
            "{ask} (the person's: is done with a request that is one of several stages, and asks for the next. Returns {ask})",
            false,
            next
        ),
        spec!("plan.unask", "Take a request back", "{ask} (the person's; also when it is done with. What was taken from it stays)", false, unask),
    ]
}

fn number(cmd: &'static str, p: &Json) -> Result<u32> {
    let n = req_u64(cmd, p, "ask")?;
    u32::try_from(n).map_err(|_| EngineError::NotFound(format!("request {n}")))
}

fn part(cmd: &'static str, p: &Json) -> Result<usize> {
    let n = req_u64(cmd, p, "part")?;
    usize::try_from(n).map_err(|_| EngineError::NotFound(format!("part {n}")))
}

fn persons(s: &Session) -> Result<()> {
    if s.is_agent() {
        return Err(EngineError::Refused("that is the person's to decide".into()));
    }
    Ok(())
}

fn ask(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "plan.ask";
    persons(s)?;
    let wish: Wish = parse(ID, "wish", p.get("wish").unwrap_or(&Json::Null))?;
    let words = opt_str(ID, p, "words")?.unwrap_or_default().trim().to_string();
    let cards: Vec<CardId> = p.get("cards").filter(|v| !v.is_null()).map(|v| parse(ID, "cards", v)).transpose()?.unwrap_or_default();
    if let Some(gone) = cards.iter().find(|c| s.stack().card(**c).is_none()) {
        return Err(EngineError::NotFound(gone.to_string()));
    }
    if wish == Wish::Notes {
        return ask_notes(s, words, &cards);
    }
    let whole = wish != Wish::Build || opt_bool(ID, p, "whole")?.unwrap_or(false);
    let mut stages = if whole { vec![Stage { wish, cards }] } else { hs_doc::ask::stages(s.stack(), &cards) };
    let (n, count) = (asks::next(&s.stack().asks), stages.len());
    let Stage { wish, cards } = stages.remove(0);
    s.stack_mut().asks.push(Ask { words, cards, next: stages, ..Ask::new(n, wish) });
    s.dirty = true;
    Ok(json!({"ask": n, "stages": count}))
}

/// Asks for what the open notes on `cards` say (none: on all cards).
fn ask_notes(s: &mut Session, words: String, cards: &[CardId]) -> Result<Json> {
    let st = s.stack_mut();
    let about = |c: &CardId| cards.is_empty() || cards.contains(c);
    let on: Vec<(CardId, Vec<u32>)> = st
        .cards
        .iter()
        .filter(|c| about(&c.id))
        .map(|c| (c.id, st.open_notes(c.id).map(|x| x.n).collect::<Vec<_>>()))
        .filter(|(_, notes)| !notes.is_empty())
        .collect();
    if on.is_empty() {
        return Err(EngineError::Refused("there is no note to do here: pin one to what should change first".into()));
    }
    let n = asks::next(&st.asks);
    let (cards, notes): (Vec<CardId>, Vec<Vec<u32>>) = on.into_iter().unzip();
    st.asks.push(Ask { words, cards, notes: notes.concat(), ..Ask::new(n, Wish::Notes) });
    s.dirty = true;
    Ok(json!({"ask": n, "stages": 1}))
}

fn next(s: &mut Session, p: &Json) -> Result<Json> {
    persons(s)?;
    let n = number("plan.next", p)?;
    let to = asks::next(&s.stack().asks);
    let Some(ask) = s.stack_mut().asks.iter_mut().find(|a| a.n == n) else { return Err(EngineError::NotFound(format!("request {n}"))) };
    if ask.next.is_empty() {
        return Err(EngineError::Refused("nothing comes after that request".into()));
    }
    let Stage { wish, cards } = ask.next.remove(0);
    // A card may be gone since.
    let new = Ask { words: ask.words.clone(), cards, next: std::mem::take(&mut ask.next), ..Ask::new(to, wish) };
    let st = s.stack_mut();
    st.asks.retain(|a| a.n != n);
    let there: Vec<CardId> = st.cards.iter().map(|c| c.id).collect();
    let cards = new.cards.iter().copied().filter(|c| there.contains(c)).collect();
    st.asks.push(Ask { cards, ..new });
    s.dirty = true;
    Ok(json!({"ask": to}))
}

fn asked(s: &mut Session, p: &Json) -> Result<Json> {
    let only = super::params::opt_u64("plan.asked", p, "ask")?;
    let one = |a: &Ask| {
        let parts: Vec<Json> = a.answer.iter().flat_map(|a| &a.parts).map(|p| json!({"title": p.title, "fate": p.fate})).collect();
        json!({"ask": a.n, "wish": a.wish, "words": a.words, "cards": a.cards, "notes": a.notes, "answered": a.answer.is_some(), "parts": parts,
            "request": crate::brief::brief(s, a, s.path.as_deref().map(|path| asks::letter(path, a.n)).as_ref())})
    };
    let all: Vec<Json> = s.stack().asks.iter().filter(|a| only.is_none_or(|n| u64::from(a.n) == n)).map(one).collect();
    let here = s.path.as_deref();
    let elsewhere: Vec<String> =
        here.map(asks::posted).unwrap_or_default().iter().filter(|p| Some(p.as_path()) != here).map(|p| p.display().to_string()).collect();
    Ok(json!({"asks": all, "elsewhere": elsewhere}))
}

fn answer(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "plan.answer";
    let n = number(ID, p)?;
    let bad = |msg: String| EngineError::BadParams { cmd: ID, msg };
    let answer: Answer = serde_json::from_value(p.clone()).map_err(|e| bad(e.to_string()))?;
    let Some(asked) = s.stack().asks.iter().find(|a| a.n == n) else {
        let more = if s.path.is_some() { "; plan.asked says where the copies of this stack with a request are" } else { "" };
        return Err(EngineError::NotFound(format!("request {n} in this stack{more}")));
    };
    // The person has the stack open in the editor: it goes there, not into this copy of it.
    let path = s.path.clone().filter(|_| s.is_agent());
    let Some(path) = path else {
        let parts = asks::receive(s, n, answer).map_err(EngineError::Refused)?;
        return Ok(json!({"parts": parts}));
    };
    asks::check(s, asked, &answer).map_err(bad)?;
    let to = asks::letter(&path, n).answer;
    let text = serde_json::to_string_pretty(&answer).map_err(|e| bad(e.to_string()))?;
    let write = || {
        std::fs::create_dir_all(asks::mailbox(&path))?;
        // All at once: the editor may look at any moment.
        let half = to.with_extension("tmp");
        std::fs::write(&half, text)?;
        std::fs::rename(&half, &to)
    };
    write().map_err(|e: std::io::Error| EngineError::Format(e.into()))?;
    Ok(json!({"parts": answer.parts.len(), "sent": to.display().to_string()}))
}

fn take(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "plan.take";
    persons(s)?;
    let (n, i) = (number(ID, p)?, part(ID, p)?);
    asks::take(s, n, i)
}

fn leave(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "plan.leave";
    persons(s)?;
    let (n, i) = (number(ID, p)?, part(ID, p)?);
    asks::leave(s, n, i, opt_bool(ID, p, "back")?.unwrap_or(false))?;
    Ok(Json::Null)
}

fn unask(s: &mut Session, p: &Json) -> Result<Json> {
    persons(s)?;
    let n = number("plan.unask", p)?;
    if !s.stack().asks.iter().any(|a| a.n == n) {
        return Err(EngineError::NotFound(format!("request {n}")));
    }
    s.stack_mut().asks.retain(|a| a.n != n);
    s.dirty = true;
    Ok(Json::Null)
}

#[cfg(test)]
mod tests {
    use hs_doc::ask::{Fate, Wish};
    use hs_doc::{Sketched, WidgetId};
    use serde_json::{Value, json};

    use crate::asks::{letter, mailbox, may, needs, post, preview, read_answer, receive, withdraw};
    use crate::cmd::find_command;
    use crate::cmd::release::for_release;
    use crate::told::Layer;
    use crate::{Session, Show, brief};

    fn run(s: &mut Session, cmd: &str, p: Value) -> Value {
        s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"))
    }

    #[test]
    fn building_many_cards_is_asked_in_stages() {
        let mut s = Session::untitled();
        for _ in 0..4 {
            run(&mut s, "card.new", json!({}));
        }
        let ids: Vec<u64> = s.stack().cards.iter().map(|c| c.id.0).collect();
        assert_eq!(run(&mut s, "plan.ask", json!({"wish": "build", "words": "Quiet colours"})), json!({"ask": 1, "stages": 3}));
        let now = |s: &Session| {
            let a = &s.stack().asks[0];
            (a.n, a.wish, a.cards.iter().map(|c| c.0).collect::<Vec<_>>(), a.words.clone())
        };
        assert_eq!(now(&s), (1, Wish::Design, vec![], "Quiet colours".into()));
        run(&mut s, "plan.next", json!({"ask": 1}));
        assert_eq!(now(&s), (2, Wish::Build, ids[..3].to_vec(), "Quiet colours".into()));
        run(&mut s, "plan.next", json!({"ask": 2}));
        assert_eq!((now(&s).2, s.stack().asks.len()), (ids[3..].to_vec(), 1));
        assert!(s.execute("plan.next", &json!({"ask": 3})).is_err());
        // Three at most are one request, and so is everything for whoever wants it.
        assert_eq!(run(&mut s, "plan.ask", json!({"wish": "build", "cards": ids[..3]}))["stages"], 1);
        assert_eq!(run(&mut s, "plan.ask", json!({"wish": "build", "whole": true}))["stages"], 1);
        assert_eq!(run(&mut s, "plan.ask", json!({"wish": "design"}))["stages"], 1);
    }

    fn refused(s: &mut Session, cmd: &str, p: Value) -> String {
        let before = s.stack().clone();
        let e = s.execute(cmd, &p).map(|v| panic!("{cmd} {p} gave {v}")).unwrap_err().to_string();
        assert_eq!(s.stack(), &before, "{e}");
        e
    }

    /// A card with a title, a planned button, and what is written about both.
    fn planned() -> Session {
        let mut s = Session::untitled();
        run(&mut s, "card.rename", json!({"name": "Start"}));
        run(&mut s, "widget.add", json!({"kind": "text", "name": "Title", "props": {"text": "Lost Lighthouse"}}));
        run(&mut s, "plan.set", json!({"purpose": "The first thing people see"}));
        run(
            &mut s,
            "plan.draw",
            json!({"what": "box", "x": 90, "y": 400, "width": 200, "height": 50, "name": "Begin", "is": "button", "behaviour": "The map slides in"}),
        );
        s
    }

    fn building() -> Value {
        json!({
            "says": "A map to go to, and a button that goes there.",
            "parts": [
                {"title": "The map", "says": "A card of its own.", "run": [
                    {"do": "card.new", "as": "map"},
                    {"do": "card.rename", "with": {"id": "$map", "name": "Map"}},
                    {"do": "widget.add", "with": {"kind": "text", "name": "Heading", "props": {"text": "$$5 to enter"}}}]},
                {"title": "Begin works", "card": "Start", "run": [
                    {"do": "plan.make", "with": {"item": 1, "card": "Start"}, "as": "begin"},
                    {"do": "widget.set", "with": {"id": "$begin.Back", "style": {"fill": "#8a5a00"}}},
                    {"do": "logic.set", "with": {"target": "$begin", "rules": [
                        {"event": "mouseUp", "actions": [{"do": "goToCard", "target": {"card": "id", "id": "$map"}}]}]}}]},
                {"title": "Is it night?", "says": "The plan does not say.", "card": "Start"}
            ]
        })
    }

    fn fates(s: &Session) -> Vec<Fate> {
        s.stack().asks[0].answer.iter().flat_map(|a| &a.parts).map(|p| p.fate).collect()
    }

    #[test]
    fn what_an_answer_may_do_is_there_and_grows_with_the_wish() {
        for wish in Wish::ALL {
            for id in may(wish) {
                let c = find_command(id).unwrap_or_else(|| panic!("{id} is no command"));
                assert!(c.history || ["card.go", "widget.select"].contains(&id), "{id} is no step to undo");
            }
        }
        assert!(!may(Wish::Fill).contains(&"widget.add") && !may(Wish::Design).contains(&"logic.set") && may(Wish::Build).contains(&"logic.set"));
        for never in ["file.open", "file.save", "media.add", "script.run", "stack.set", "logic.switch", "logic.try", "data.source.set", "plan.take"] {
            assert!(!may(Wish::Build).contains(&never), "{never}");
        }
    }

    #[test]
    fn nothing_changes_until_the_person_takes_a_part() {
        let mut s = planned();
        let n = run(&mut s, "plan.ask", json!({"wish": "build", "words": "Like a picture book"}))["ask"].as_u64().unwrap();
        let before = s.stack().clone();
        let mut a = building();
        a["ask"] = json!(n);
        assert_eq!(run(&mut s, "plan.answer", a), json!({"parts": 3}));
        assert_eq!((s.stack().cards.as_slice(), fates(&s)), (before.cards.as_slice(), vec![Fate::Waiting; 3]));

        // What a part would do is told beforehand, with the part it goes on from.
        let p = preview(&s, 1, 1).unwrap();
        let logic: Vec<&str> = p.lines.iter().filter(|l| l.layer == Layer::Logic).map(|l| l.says.as_str()).collect();
        assert!(matches!(logic.as_slice(), [one] if one.starts_with("When clicked:\n  go to card ")), "{logic:?}");
        assert_eq!(needs(s.stack().asks[0].answer.as_ref().unwrap(), 1), [0]);
        assert_eq!(s.stack().cards, before.cards);

        assert!(refused(&mut s, "plan.take", json!({"ask": 1, "part": 1})).contains("take “The map” first"));
        run(&mut s, "plan.take", json!({"ask": 1, "part": 0}));
        let map = &s.stack().cards[1];
        assert_eq!((map.name.as_str(), map.widgets[0].prop("text").as_text().as_str()), ("Map", "$5 to enter"));
        run(&mut s, "plan.take", json!({"ask": 1, "part": 1}));
        let start = &s.stack().cards[0];
        let begin = start.widgets.iter().find(|w| w.name == "Begin").unwrap();
        // The person has read the rule and taken it: it is no proposal any more.
        assert!(start.plan.sheet.is_empty() && begin.logic.rules[0].enabled && !begin.logic.rules[0].proposed);
        assert_eq!(begin.plan.behaviour, "The map slides in");
        let part = |name: &str| begin.children.iter().find(|c| c.name == name).unwrap();
        assert_eq!((part("Label").prop("text").as_text().as_str(), part("Back").style.fill.map(|c| c.to_hex())), ("Begin", Some("#8a5a00".into())));
        // A remark is kept as a note beside the card.
        run(&mut s, "plan.take", json!({"ask": 1, "part": 2}));
        let note = &s.stack().cards[0].plan.sheet[0];
        assert_eq!((note.what, note.text.as_str(), note.by_agent), (Sketched::Note, "Is it night?\nThe plan does not say.", true));
        assert!(note.frame.x0 > s.stack().card_size.width);
        assert_eq!(fates(&s), [Fate::Taken; 3]);
        assert!(refused(&mut s, "plan.take", json!({"ask": 1, "part": 2})).contains("already"));
        // An app that is built knows nothing of it.
        assert!(for_release(&s.file).stack.asks.is_empty());
    }

    #[test]
    fn an_answer_may_call_things_by_their_names() {
        let mut s = planned();
        run(&mut s, "plan.ask", json!({"wish": "build"}));
        let parts = json!([
            {"title": "A lamp", "card": "$current", "run": [
                {"do": "widget.add", "with": {"kind": "ellipse", "name": "Lamp"}},
                {"do": "widget.add", "with": {"kind": "text", "name": "Sign", "text": "It is dark"}},
                {"do": "widget.set", "with": {"id": "$Lamp", "style": {"fill": "#8a5a00"}}},
                {"do": "card.rename", "with": {"id": "Start", "name": "Hall"}}]},
            {"title": "It goes out", "card": "Hall", "run": [
                {"do": "logic.set", "with": {"target": "Lamp", "script": "global lit\non mouseUp\n  put false into lit\n  hide me\nend mouseUp"}},
                {"do": "widget.arrange", "with": {"id": "$Lamp", "to": "back"}}]}
        ]);
        run(&mut s, "plan.answer", json!({"ask": 1, "parts": parts}));
        for part in 0..2 {
            run(&mut s, "plan.take", json!({"ask": 1, "part": part}));
        }
        let lamp = s.stack().cards[0].widgets[0].clone();
        assert!(s.stack().cards[0].widgets.iter().any(|w| w.prop("text").as_text() == "It is dark"));
        assert_eq!((lamp.name.as_str(), lamp.style.fill.map(|c| c.to_hex()).as_deref()), ("Lamp", Some("#8a5a00")));
        run(&mut s, "message.send", json!({"target": lamp.id.0, "message": "mouseUp"}));
        assert_eq!(s.globals["lit"], hs_doc::Value::Bool(false));
        // Handlers given in two steps are both there; one of the same name is the new one.
        run(&mut s, "plan.ask", json!({"wish": "build"}));
        let give = |script: &str| json!({"do": "logic.set", "with": {"target": "$card", "script": script}});
        let two = [give("on one\n  beep\nend one"), give("on two\n  one\nend two"), give("on ONE\n  put 1 into x\nend ONE")];
        run(&mut s, "plan.answer", json!({"ask": 2, "parts": [{"title": "x", "run": two}]}));
        run(&mut s, "plan.take", json!({"ask": 2, "part": 0}));
        assert_eq!(s.stack().cards[0].logic.script, "on ONE\n  put 1 into x\nend ONE\n\non two\n  one\nend two");
        // What names nothing is still refused, with what there is.
        run(&mut s, "plan.ask", json!({"wish": "build"}));
        let wrong = json!([{"title": "x", "run": [{"do": "widget.set", "with": {"id": "$Candle", "x": 1}}]}]);
        assert!(refused(&mut s, "plan.answer", json!({"ask": 3, "parts": wrong})).contains("called $Candle"));
        // A word that is only in what is said of a command is no parameter of it.
        let wrong = json!([{"title": "x", "run": [{"do": "widget.add", "with": {"kind": "text", "text": "x", "outline": 1}}]}]);
        assert!(refused(&mut s, "plan.answer", json!({"ask": 3, "parts": wrong})).contains("it takes no `outline`"));
    }

    #[test]
    fn what_an_agent_draws_says_so_on_whichever_card_it_is() {
        let mut s = planned();
        run(&mut s, "plan.lead", json!({"new": "Map"}));
        run(&mut s, "plan.ask", json!({"wish": "fill"}));
        let draw = |card: Value| json!({"do": "plan.draw", "with": {"what": "box", "x": 0, "y": 0, "name": "Boat", "card": card}});
        let id = s.stack().cards[1].id.0;
        run(&mut s, "plan.answer", json!({"ask": 1, "parts": [{"title": "Boats", "run": [draw(json!("Map")), draw(json!(id))]}]}));
        run(&mut s, "plan.take", json!({"ask": 1, "part": 0}));
        let sheet = &s.stack().cards[1].plan.sheet;
        assert!(sheet.len() == 2 && sheet.iter().all(|i| i.by_agent), "{sheet:?}");
        assert!(!s.stack().cards[0].plan.sheet[0].by_agent, "what the person drew is theirs");
    }

    #[test]
    fn taking_a_part_is_one_step_and_undo_keeps_the_answer() {
        let mut s = planned();
        run(&mut s, "plan.ask", json!({"wish": "build"}));
        let (_, a) = read_answer(&building().to_string()).unwrap();
        receive(&mut s, 1, a).unwrap();
        run(&mut s, "plan.take", json!({"ask": 1, "part": 0}));
        run(&mut s, "plan.take", json!({"ask": 1, "part": 1}));
        run(&mut s, "plan.leave", json!({"ask": 1, "part": 2}));
        assert_eq!(fates(&s), [Fate::Taken, Fate::Taken, Fate::Left]);
        assert!(s.undo() && s.undo());
        assert_eq!((fates(&s), s.stack().cards.len()), (vec![Fate::Taken, Fate::Waiting, Fate::Waiting], 2));
        assert!(s.undo());
        assert_eq!((fates(&s), s.stack().cards.len()), (vec![Fate::Waiting; 3], 1));
        // Even what was done before the answer came is undone without losing it.
        assert!(s.undo());
        assert!(s.stack().cards[0].plan.sheet.is_empty());
        assert_eq!(fates(&s), [Fate::Waiting; 3]);
        // It does not fit now, and says why.
        assert!(preview(&s, 1, 1).unwrap_err().contains("item 1"));
        assert!(s.redo() && s.redo());
        assert_eq!((fates(&s)[0], s.stack().cards.len()), (Fate::Taken, 2));
        // Left, and put back.
        run(&mut s, "plan.leave", json!({"ask": 1, "part": 2}));
        assert!(refused(&mut s, "plan.take", json!({"ask": 1, "part": 2})).contains("put it back"));
        run(&mut s, "plan.leave", json!({"ask": 1, "part": 2, "back": true}));
        assert_eq!(fates(&s)[2], Fate::Waiting);
        run(&mut s, "plan.unask", json!({"ask": 1}));
        assert!(s.stack().asks.is_empty() && s.stack().cards.len() == 2, "what was taken stays");
    }

    #[test]
    fn an_answer_that_does_not_work_is_refused_with_all_that_is_wrong() {
        let mut s = planned();
        run(&mut s, "plan.ask", json!({"wish": "design"}));
        let e = refused(
            &mut s,
            "plan.answer",
            json!({"ask": 1, "parts": [
                {"title": "Rules", "run": [{"do": "logic.set", "with": {"rules": []}}]},
                {"title": "Nowhere", "card": "Cellar", "run": [{"do": "widget.add", "with": {"kind": "text"}}]},
                {"title": "Lost", "run": [{"do": "widget.set", "with": {"id": "$lamp", "x": 3}}]},
                {"title": "Odd", "run": [{"do": "widget.add", "with": {"kind": "text"}}, {"do": "widget.paint"}]},
                {"title": "Wordy", "run": [{"do": "widget.add", "with": {"kind": "text", "colour": "red"}}]},
                {"title": "Sly", "run": [
                    {"do": "widget.add", "with": {"kind": "text"}, "as": "t"},
                    {"do": "widget.set", "with": {"id": "$t", "script": "on mouseUp\nend mouseUp"}}]},
                {"title": "", "says": ""}
            ]}),
        );
        for part in [
            "part 1 “Rules”: step 1 (logic.set): not a part of “Make the design”",
            "there is no card \"Cellar\"",
            "called $lamp",
            "step 2 (widget.paint)",
            "it takes no `colour`",
            "`script` is logic",
            "give it a `title`",
            "neither steps",
        ] {
            assert!(e.contains(part), "{part} is not in: {e}");
        }
        // What only follows from another fault is not told as one.
        let e = refused(
            &mut s,
            "plan.answer",
            json!({"ask": 1, "parts": [
                {"title": "First", "run": [{"do": "widget.add", "with": {"kind": "teapot"}, "as": "pot"}]},
                {"title": "Second", "run": [{"do": "widget.set", "with": {"id": "$pot", "x": 1}}]}
            ]}),
        );
        assert!(e.contains("teapot") && !e.contains("Second"), "{e}");
        assert!(refused(&mut s, "plan.answer", json!({"ask": 1, "parts": []})).contains("empty"));
        assert!(refused(&mut s, "plan.answer", json!({"ask": 4, "parts": []})).contains("request 4"));
        // One the person has begun with is not replaced.
        let one = |title: &str| json!({"ask": 1, "parts": [{"title": title, "says": "Yes"}]});
        run(&mut s, "plan.answer", one("A"));
        run(&mut s, "plan.answer", one("B"));
        run(&mut s, "plan.take", json!({"ask": 1, "part": 0}));
        assert!(refused(&mut s, "plan.answer", one("C")).contains("begun"));
    }

    #[test]
    fn an_agent_answers_into_the_folder_beside_the_stack_and_takes_nothing() {
        let dir = std::env::temp_dir().join(format!("hyperspace-asks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Lighthouse.stack");
        let mut s = planned();
        run(&mut s, "plan.ask", json!({"wish": "build"}));
        assert!(post(&s, 1).unwrap_err().to_string().contains("save the stack"));
        run(&mut s, "file.save", json!({"path": path}));
        run(&mut s, "widget.add", json!({"kind": "text", "name": "Not saved"}));
        let request = std::fs::read_to_string(post(&s, 1).unwrap()).unwrap();
        let l = letter(&path, 1);
        assert_eq!((l.answer.clone(), mailbox(&l.stack)), (dir.join("Lighthouse.asks").join("1.answer.json"), dir.join("Lighthouse.asks")));
        assert!(request.contains(&l.answer.display().to_string()) && request.contains("Not saved"));

        // The agent has the stack's own file, is sent to the copy, and answers there.
        let mut agent = Session::new(hs_format::load(&path).unwrap());
        agent.path = Some(path.clone());
        agent.set_agent(true);
        let asked = run(&mut agent, "plan.asked", json!({}));
        assert_eq!(asked["elsewhere"], json!([l.stack.display().to_string()]));
        run(&mut agent, "file.open", json!({"path": l.stack}));
        let asked = run(&mut agent, "plan.asked", json!({"ask": 1}));
        assert!(asked["asks"][0]["request"].as_str().unwrap().contains("Not saved") && asked["elsewhere"] == json!([]), "{asked}");
        let mut a = building();
        a["ask"] = json!(1);
        let sent = run(&mut agent, "plan.answer", a);
        assert_eq!(sent["sent"], json!(l.answer.display().to_string()));
        for cmd in ["plan.take", "plan.leave", "plan.unask", "plan.ask"] {
            assert!(refused(&mut agent, cmd, json!({"ask": 1, "part": 0, "wish": "look"})).contains("the person's"), "{cmd}");
        }
        let (n, answer) = read_answer(&std::fs::read_to_string(&l.answer).unwrap()).unwrap();
        assert_eq!((n, receive(&mut s, 1, answer)), (None, Ok(3)));
        withdraw(&path, 1);
        assert!(!mailbox(&path).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Where something can draw, a request names pictures of its cards and of what is on their plans, and they lie beside it.
    #[test]
    fn a_request_goes_with_pictures() {
        let dir = std::env::temp_dir().join(format!("hyperspace-asks-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Lighthouse.stack");
        let mut s = planned();
        s.painter = Some(|_, show, _| Some(format!("{show:?}").into_bytes()));
        s.file.media.insert("Shore.png".into(), vec![1, 2, 3]);
        let item = run(&mut s, "plan.draw", json!({"what": "picture", "media": "Shore.png", "x": 10, "y": 10, "width": 200, "height": 100}))["item"]
            .as_u64()
            .unwrap();
        run(&mut s, "widget.add", json!({"kind": "text", "name": "Title"}));
        let card = s.current;
        run(&mut s, "file.save", json!({"path": path}));
        run(&mut s, "plan.ask", json!({"wish": "design", "cards": [card.0]}));
        let request = std::fs::read_to_string(post(&s, 1).unwrap()).unwrap();
        let l = letter(&path, 1);
        for show in [Show::Card(card), Show::Planned(card, item as u32)] {
            let file = l.picture(show);
            assert_eq!(std::fs::read(&file).unwrap(), format!("{show:?}").into_bytes());
            assert!(request.contains(&file.display().to_string()), "{request}");
        }
        // Pasted, it names none: the agent would have nothing to open.
        assert!(!brief::brief(&s, &s.stack().asks[0], None).contains("Look at it"));
        withdraw(&path, 1);
        assert!(!mailbox(&path).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Three notes on two cards: two on objects of the first, one on the second card itself.
    fn noted() -> (Session, [u64; 2]) {
        let mut s = Session::untitled();
        run(&mut s, "card.rename", json!({"name": "Start"}));
        let begin = run(&mut s, "widget.prebuilt", json!({"kind": "button", "name": "Begin", "x": 100, "y": 400, "width": 120, "height": 40}))["id"]
            .as_u64()
            .unwrap();
        let title =
            run(&mut s, "widget.add", json!({"kind": "text", "name": "Title", "text": "Lost Lighthouse", "x": 100, "y": 50}))["id"].as_u64().unwrap();
        run(&mut s, "note.pin", json!({"text": "Too small for my thumb", "on": begin, "x": 160, "y": 420}));
        run(&mut s, "note.pin", json!({"text": "Which lighthouse?", "on": title}));
        run(&mut s, "card.new", json!({"name": "Map"}));
        run(&mut s, "note.pin", json!({"text": "Say when you are here", "x": 10, "y": 10}));
        run(&mut s, "card.go", json!({"to": "first"}));
        (s, [begin, title])
    }

    #[test]
    fn what_the_notes_say_is_done_and_ticked_off_by_taking_it() {
        let (mut s, [begin, _]) = noted();
        let first = s.current.0;
        assert_eq!(run(&mut s, "plan.ask", json!({"wish": "notes", "cards": [first]})), json!({"ask": 1, "stages": 1}));
        run(&mut s, "plan.ask", json!({"wish": "notes"}));
        let asked = run(&mut s, "plan.asked", json!({}));
        assert_eq!((&asked["asks"][0]["notes"], &asked["asks"][1]["notes"]), (&json!([1, 2]), &json!([1, 2, 3])));
        let text = asked["asks"][0]["request"].as_str().unwrap();
        for part in [
            "# Do what my notes say".to_string(),
            format!("- note 1, on “Begin” (id {begin}), at 160, 420: “Too small for my thumb”"),
            "“Which lighthouse?”".into(),
            "`notes` says which notes a part is for".into(),
            "`logic.set`".into(),
            // What it looks like, for what is made to go with it.
            "Its background is “Background 1”, filled with #ffffff.".into(),
            "text “Title”, at 100, 50, 160 x 24. Looks: {\"fontSize\":14.0,\"textColor\":\"#000000\"}. Says “Lost Lighthouse”.".into(),
        ] {
            assert!(text.contains(&part), "{part} is not in:\n{text}");
        }
        assert!(!text.contains("Say when you are here"), "not asked about");
        // The example is one that works.
        let (_, example) = read_answer(text).unwrap();
        assert_eq!((example.parts[0].notes.as_slice(), example.parts[1].notes.as_slice()), (&[1][..], &[2][..]));
        receive(&mut s, 1, example).unwrap();

        let set = |id: u64, with: Value| {
            let mut with = with;
            with["id"] = json!(id);
            json!({"do": "widget.set", "with": with})
        };
        // Every note is answered, and nothing is done that no note asks for.
        let e = refused(
            &mut s,
            "plan.answer",
            json!({"ask": 1, "parts": [
                {"title": "Tidy", "run": [set(begin, json!({"x": 0}))]},
                {"title": "Map", "says": "Later", "note": 3}
            ]}),
        );
        for part in ["“Tidy”: say in `notes`", "“Map”: there is no note 3", "nothing is said to note 1", "nothing is said to note 2"] {
            assert!(e.contains(part), "{part} is not in: {e}");
        }
        let rule = json!([{"event": "mouseUp", "actions": [{"do": "goToCard", "target": {"card": "next"}}]}]);
        let parts = json!([
            {"title": "A larger button", "card": "Start", "notes": 1, "run": [set(begin, json!({"height": 60}))]},
            {"title": "And it leads on", "card": "Start", "notes": [1], "run": [{"do": "logic.set", "with": {"target": "Begin", "rules": rule}}]},
            {"title": "Which one?", "says": "The old one, or the new one?", "notes": [2]}
        ]);
        run(&mut s, "plan.answer", json!({"ask": 1, "parts": parts}));
        let state = |s: &Session| s.stack().notes.iter().map(|x| (x.done, x.reply.clone())).collect::<Vec<_>>();
        let open = (false, String::new());
        // Two parts are for the first note: it is done when neither waits any more.
        assert_eq!(run(&mut s, "plan.take", json!({"ask": 1, "part": 0}))["done"], json!([]));
        assert_eq!(state(&s), vec![open.clone(); 3]);
        assert_eq!(run(&mut s, "plan.take", json!({"ask": 1, "part": 1}))["done"], json!([1]));
        run(&mut s, "plan.take", json!({"ask": 1, "part": 2}));
        assert_eq!(state(&s), [(true, String::new()), (false, "The old one, or the new one?".into()), open.clone()]);
        assert!(s.stack().cards[0].plan.sheet.is_empty(), "what was said to a note stands under it, and not on the sheet");
        // Back again, the note is open and the parts wait.
        assert!(s.undo() && s.undo());
        assert_eq!((state(&s), fates(&s)), (vec![open.clone(); 3], vec![Fate::Taken, Fate::Waiting, Fate::Waiting]));
        // With the second one left the first is all there is to it.
        run(&mut s, "plan.leave", json!({"ask": 1, "part": 1}));
        assert!(state(&s)[0].0);

        // Those that are done are not asked again, and with none open there is nothing to ask.
        run(&mut s, "plan.ask", json!({"wish": "notes", "cards": [first]}));
        assert_eq!(s.stack().asks[2].notes, [2]);
        run(&mut s, "note.change", json!({"note": 2, "done": true}));
        assert!(refused(&mut s, "plan.ask", json!({"wish": "notes", "cards": [first]})).contains("no note"));
    }

    #[test]
    fn another_request_tells_of_the_notes_too_and_may_do_them() {
        let (mut s, [begin, _]) = noted();
        run(&mut s, "plan.ask", json!({"wish": "design"}));
        let text = brief::brief(&s, &s.stack().asks[0], None);
        assert!(text.contains("Notes the person pinned to it, not done yet:") && text.contains("“Say when you are here”"), "{text}");
        assert!(text.contains("put its number in the part's `notes`"));
        let part = |n: u32| json!([{"title": "Larger", "notes": [n], "run": [{"do": "widget.set", "with": {"id": begin, "height": 60}}]}]);
        assert!(refused(&mut s, "plan.answer", json!({"ask": 1, "parts": part(8)})).contains("no note 8"));
        run(&mut s, "plan.answer", json!({"ask": 1, "parts": part(1)}));
        assert_eq!(run(&mut s, "plan.take", json!({"ask": 1, "part": 0}))["done"], json!([1]));
    }

    #[test]
    fn a_request_says_all_there_is_to_know() {
        let mut s = planned();
        run(&mut s, "stack.screen", json!({"name": "iPhone 17"}));
        run(&mut s, "plan.draw", json!({"what": "note", "x": 900, "y": 0, "text": "Colder than the photo"}));
        run(&mut s, "plan.lead", json!({"new": "Map", "when": "it begins", "transition": {"kind": "dissolve"}}));
        let title = s.stack().cards[0].widgets[0].id;
        let rule = json!([{"event": "openCard", "actions": [{"do": "goToCard", "target": {"card": "next"}}]}]);
        run(&mut s, "logic.set", json!({"target": title.0, "rules": rule}));
        run(&mut s, "token.set", json!({"name": "color/sea", "kind": "color", "value": "#123456"}));
        let here = s.current.0;
        run(&mut s, "plan.ask", json!({"wish": "design", "words": "Dark, like the sea", "cards": [here]}));
        let text = brief::brief(&s, &s.stack().asks[0], None);
        for part in [
            "# Make the design: “Untitled”",
            "It is about “Start” only.",
            "The person adds: “Dark, like the sea”",
            "A card is 402 x 874",
            "used by touch",
            "(top, right, bottom, left): 62, 0, 34, 0",
            "- color/sea = #123456",
            "2. “Map” (id ",
            "not asked about",
            "For: “The first thing people see”. Leads to “Map”, when it begins, which dissolves",
            "- item 1: box “Begin”, to be a button, at 90, 400, 200 x 50. Should happen: “The map slides in”.",
            "note “Colder than the photo”",
            "Says “Lost Lighthouse”.\n  When it opens:\n    go to the next card",
            "- `plan.make` {item",
            "copies it into HyperSpace",
        ] {
            assert!(text.contains(part), "{part} is not in:\n{text}");
        }
        assert!(!text.contains("`logic.set`"));
        // The example in it is one that can be read.
        assert_eq!(read_answer(&text).unwrap().0, Some(1));
        assert!(read_answer("Sorry, I cannot").is_err());
        assert_eq!(s.stack().find_widget(WidgetId(title.0)).unwrap().1.name, "Title");
    }
}
