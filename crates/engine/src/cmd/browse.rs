//! Browse mode: messages along the message path, the action blocks of rules, and navigation that
//! tells cards they are opening and closing.
//!
//! A message goes to its target, then up the path [`message_path`] gives (widget, enclosing
//! frames and groups, card, background, stack). The first object with an enabled rule for the
//! message runs that rule's actions and takes the message; script handlers join in Step 4.
//! Actions that reach outside the stack (files, archives, SQL, HTTP, sound) go through the
//! session's [`hs_runtime::Host`], which checks the stack's permissions.
//!
//! Some messages are told rather than sent: a key, a tick, and a Send message block that names
//! nobody go to every object of the card that listens for them, not up one path. Time (timers, and
//! rules that wait) is in [`super::clock`].

use hs_doc::{Action, CardId, CardRef, Logic, ObjectRef, Owner, Stack, Value, Widget, WidgetId, WidgetKind};
use hs_runtime::shortcut::{Shortcut, same_shortcut};
use hs_runtime::{Target, is_key_message, is_program_message, key_name, message_path, same_message};
use serde_json::{Value as Json, json};

use super::CommandSpec;
use super::clock::{self, Pause};
use super::failures::alone;
use super::params::{opt_bool, opt_u64, req_str};
use super::switch::{own_logic, running, walk_running};
use super::tries::{Place, Step};
use crate::{EngineError, Mode, Result, Session, looks, spec};

/// How deeply handlers may send messages that start more handlers (a card that goes to itself on
/// `openCard`, say) before the runtime stops them.
pub const MAX_DEPTH: usize = 32;

/// Content properties of a background widget are kept per card, as HyperCard keeps background
/// field text: each card shows its own.
const PER_CARD: [&str; 6] = ["text", "checked", "value", "selected", "rows", "columns"];

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "message.send",
            "Send message",
            "{message, target?: widget id | \"card\" | \"background\" | \"stack\" | \"everyone\" (default the card), args?: [value]} (runs the first handler or rule on the message path; \"everyone\" tells every object of the card that listens for it, then the card, its background and the stack; returns {handled})",
            true,
            send_cmd
        ),
        spec!(
            "browse.set",
            "Change control value",
            "{id, value} (what a person does to a control in Browse mode: a field's text, a checkbox, a slider, a dropdown's option by text or index; a background widget's value is kept per card; then sends `change` to it)",
            true,
            browse_set
        ),
        spec!(
            "script.run",
            "Run statements",
            "{code, target?: widget id (what `me` means)} (script statements as in a handler body: put, set, go, send, answer ...; returns {output: [..]})",
            true,
            script_run
        ),
        spec!(
            "logic.set",
            "Change logic",
            "{target?: widget id | \"card\" | \"background\" | \"stack\" (default the card), script?, rules?: [Rule], formulas?: {prop: \"= expr\"|null}} (the Logic Card of any object; a script that does not parse is refused; from an agent, every rule it adds or changes arrives switched off as a proposal for the person to approve)",
            true,
            logic_set
        ),
        spec!(
            "logic.english",
            "Rule from a sentence",
            "{sentence, target?: as logic.set (default the card)} (understands a small fixed grammar offline - \"When the Next button is clicked, go to the next card\", \"When the card opens, hide the Spinner and play the sound Chime\" - and adds the rule to the object the sentence names; a sentence outside it is kept as a rule waiting for an agent (logic.pending). Returns {understood, target, at?, message?}: where and why it was not understood)",
            true,
            logic_english
        ),
        spec!(
            "logic.can",
            "What a rule can do",
            "{find?: a word or two, target?: as logic.set (what `me` is; default the card)} (everything a rule can do, or what fits the words, the best first, also by the names of this stack's cards, objects, sounds, sources and messages: {can: [{name, group, says, action}]}, each action as it goes into a rule's `actions` for logic.set, with what it needs still to be filled in)",
            false,
            crate::deeds::can
        ),
        spec!(
            "logic.pending",
            "Rules waiting for an agent",
            "{} (every rule written in plain English that has no actions yet: [{target, index, event, english}], target as logic.set takes it)",
            false,
            logic_pending
        ),
        spec!(
            "logic.get",
            "Read logic",
            "{target?: widget id | \"card\" | \"background\" | \"stack\"} (returns {script, rules, formulas, off: it is switched off itself, runs: neither it nor what it is in is})",
            false,
            logic_get
        ),
        spec!(
            "browse.tick",
            "Tick",
            "{dt: seconds, pointer?: [x, y] on the card, or null for elsewhere} (sends `tick dt` to every widget on the current card with a tick handler, then to the card; mouseH and mouseV are the pointer until it is given again; not an undo step)",
            false,
            tick
        ),
        spec!(
            "browse.key",
            "Press a key",
            "{key, down?: bool (default true)} (sends `keyDown key`, or `keyUp key`, to every object of the card that listens for that key, then to the card: what a person's key press does in Browse mode. Keys by name: Space, Left, Right, Up, Down, Enter, Escape, A, 1 ...; the key is held, for `the leftKey` in a tick, until it is sent with down: false; returns {handled}; not an undo step)",
            false,
            key_cmd
        ),
        spec!(
            "browse.shortcut",
            "Press a shortcut",
            "{shortcut: as Ctrl+Alt+N} (what happens in Browse mode when a person presses it, whatever program is in front: every object of the card with a `shortcut` rule for it, then the card, its background and the stack are told; returns {handled}; not an undo step)",
            false,
            shortcut_cmd
        ),
    ]
}

/// The object a `target` param names: a widget id, `card`, `background` or `stack` (default card).
pub(crate) fn target_of(cmd: &'static str, s: &Session, p: &Json) -> Result<Target> {
    let card = s.stack().card(s.current).ok_or_else(|| EngineError::NotFound(s.current.to_string()))?;
    Ok(match p.get("target") {
        Some(Json::Number(_)) => {
            // No two things in a stack have the same id: the id of a card is as good as {"card": id}.
            let n = super::params::req_u64(cmd, p, "target")?;
            let (card, background) = (hs_doc::CardId(n), hs_doc::BackgroundId(n));
            if s.stack().card(card).is_some() {
                Target::Card(card)
            } else if s.stack().background(background).is_some() {
                Target::Background(background)
            } else {
                s.stack().find_widget(WidgetId(n)).ok_or_else(|| EngineError::NotFound(WidgetId(n).to_string()))?;
                Target::Widget(WidgetId(n))
            }
        }
        // A particular card or background, not only the current one: {"card": 12}.
        Some(Json::Object(o)) if o.len() == 1 => {
            let n = |v: &Json| v.as_u64().ok_or_else(|| EngineError::BadParams { cmd, msg: "a card or background id is a number".into() });
            match o.iter().next() {
                Some((k, Json::String(name))) if k == "card" => {
                    let found = s.stack().cards.iter().find(|c| c.name.eq_ignore_ascii_case(name.trim()));
                    Target::Card(found.map(|c| c.id).ok_or_else(|| EngineError::NotFound(format!("card \"{name}\"")))?)
                }
                Some((k, v)) if k == "card" => {
                    let id = hs_doc::CardId(n(v)?);
                    s.stack().card(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
                    Target::Card(id)
                }
                Some((k, v)) if k == "background" => {
                    let id = hs_doc::BackgroundId(n(v)?);
                    s.stack().background(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
                    Target::Background(id)
                }
                _ => return Err(EngineError::BadParams { cmd, msg: "`target` object must be {\"card\": id} or {\"background\": id}".into() }),
            }
        }
        None | Some(Json::Null) => Target::Card(card.id),
        Some(Json::String(w)) if w == "card" => Target::Card(card.id),
        Some(Json::String(w)) if w == "background" => Target::Background(card.background),
        Some(Json::String(w)) if w == "stack" => Target::Stack,
        Some(other) => {
            return Err(EngineError::BadParams { cmd, msg: format!("`target` must be a widget id, card, background or stack, not {other}") });
        }
    })
}

pub(crate) fn logic_mut(s: &mut Session, t: Target) -> Option<&mut Logic> {
    let st = s.stack_mut();
    match t {
        Target::Widget(id) => st.find_widget_mut(id).map(|w| &mut w.logic),
        Target::Card(id) => st.card_mut(id).map(|c| &mut c.logic),
        Target::Background(id) => st.backgrounds.iter_mut().find(|b| b.id == id).map(|b| &mut b.logic),
        Target::Stack => Some(&mut st.logic),
    }
}

/// `t` as `logic.set` takes it back.
pub(crate) fn target_json(t: Target) -> Json {
    match t {
        Target::Widget(id) => json!(id.0),
        Target::Card(id) => json!({"card": id.0}),
        Target::Background(id) => json!({"background": id.0}),
        Target::Stack => json!("stack"),
    }
}

/// An agent's rule is a proposal: whatever it adds to or changes in `old` waits, switched off, for
/// the person to read and switch on. Rules it sends back unchanged keep their state.
pub(crate) fn propose(old: &[hs_doc::Rule], rules: &mut [hs_doc::Rule]) {
    for r in rules.iter_mut().filter(|r| !old.contains(r)) {
        r.enabled = false;
        r.proposed = true;
    }
}

/// [`own_logic`] for any target.
fn may_change(s: &Session, t: Target) -> Result<()> {
    widget_of(t).map_or(Ok(()), |id| own_logic(s.stack(), id))
}

/// The event a sentence the parser did not understand most likely means, until an agent decides.
fn guess_event(sentence: &str) -> &'static str {
    let s = sentence.to_ascii_lowercase();
    if s.contains("every tick") || s.contains("every frame") {
        "tick"
    } else if s.contains("card opens") || s.contains("card is opened") || s.contains("card appears") {
        "openCard"
    } else if s.contains("card closes") || s.contains("card is closed") {
        "closeCard"
    } else if s.contains("goes wrong") || s.contains("fails") || s.contains("an error") {
        "error"
    } else if s.contains(" key") && s.contains("press") {
        "keyDown"
    } else if s.contains("changes") {
        "change"
    } else {
        "mouseUp"
    }
}

/// One of the offline parser's actions as an action block.
fn english_action(a: hs_runtime::english::Act) -> Action {
    use hs_runtime::english::{Act, Card};
    let object = |name: String| if name.eq_ignore_ascii_case("me") { ObjectRef::Me } else { ObjectRef::Named { name } };
    match a {
        Act::GoTo(card) => Action::GoToCard {
            target: match card {
                Card::Next => CardRef::Next,
                Card::Previous => CardRef::Previous,
                Card::First => CardRef::First,
                Card::Last => CardRef::Last,
                Card::Named(name) => CardRef::Named { name },
            },
        },
        Act::Set { object: o, property, value } => {
            let value = if value.eq_ignore_ascii_case("what went wrong") { "= the errorMessage".into() } else { value };
            Action::SetProperty { target: object(o), property, value }
        }
        Act::Show(o) => Action::SetVisible { target: object(o), visible: true },
        Act::Hide(o) => Action::SetVisible { target: object(o), visible: false },
        Act::PlaySound(media) => Action::PlaySound { media },
        Act::Beep => Action::PlaySound { media: "beep".into() },
        Act::Send { message, to } => Action::SendMessage { message, to: to.map(object) },
        Act::Wait(seconds) => Action::Wait { seconds },
        Act::Say(text) => Action::ShowMessage { text },
    }
}

/// A plain-English sentence made into a rule offline, by the Crew's parser
/// (`hs_runtime::english`), and put on the object it names: the widget for a click or a change
/// (when this card has one by that name), the card for card events and ticks. A sentence outside
/// the parser's grammar is kept, as before, as a rule waiting for an agent.
fn logic_english(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "logic.english";
    let sentence = req_str(ID, p, "sentence")?.trim().to_string();
    if sentence.is_empty() {
        return Err(EngineError::BadParams { cmd: ID, msg: "`sentence` is empty".into() });
    }
    let given = target_of(ID, s, p)?;
    let agent = s.is_agent();
    match hs_runtime::english::parse_when(&sentence) {
        Ok((parsed, when)) => {
            let mut note = None;
            let target = match (parsed.event.as_str(), parsed.object.as_deref()) {
                ("mouseUp" | "change", Some(name)) => match find_named(s.stack(), s.current, name) {
                    Some(id) => Target::Widget(id),
                    None => {
                        note = Some(format!("this card has no widget named \"{name}\"; the rule is where it was typed"));
                        given
                    }
                },
                // The card's own events; keys, timers and messages reach any object, so a rule for
                // one stays where it was typed.
                ("openCard" | "closeCard" | "tick", None) if matches!(given, Target::Widget(_)) => Target::Card(s.current),
                _ => given,
            };
            let actions = parsed.actions.into_iter().map(english_action).collect();
            // Understood offline, so nothing was guessed; from an agent it is still a proposal.
            let rule = hs_doc::Rule {
                event: parsed.event,
                key: when.key,
                every: when.every,
                english: sentence,
                actions,
                enabled: !agent,
                proposed: agent,
                ..hs_doc::Rule::default()
            };
            may_change(s, target)?;
            logic_mut(s, target).ok_or_else(|| EngineError::NotFound("object".into()))?.rules.push(rule);
            Ok(json!({"understood": true, "target": target_json(target), "note": note}))
        }
        Err(not) => {
            let rule = hs_doc::Rule { event: guess_event(&sentence).into(), english: sentence, enabled: false, ..hs_doc::Rule::default() };
            may_change(s, given)?;
            logic_mut(s, given).ok_or_else(|| EngineError::NotFound("object".into()))?.rules.push(rule);
            Ok(json!({"understood": false, "at": not.at, "message": not.message, "target": target_json(given)}))
        }
    }
}

fn logic_set(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "logic.set";
    let t = target_of(ID, s, p)?;
    may_change(s, t)?;
    let script = super::params::opt_str(ID, p, "script")?.map(str::to_string);
    if let Some(code) = &script
        && !code.trim().is_empty()
    {
        hs_runtime::script::parse(code).map_err(|e| {
            let line = code.lines().nth(e.line.saturating_sub(1)).unwrap_or_default().trim();
            EngineError::Refused(format!("the script does not parse: {e}, in `{line}`"))
        })?;
    }
    let mut rules: Option<Vec<hs_doc::Rule>> = match p.get("rules") {
        Some(v) if !v.is_null() => Some(super::params::parse(ID, "rules", v)?),
        _ => None,
    };
    for (i, r) in rules.iter_mut().flatten().enumerate() {
        if same_message(&r.event, "shortcut") && !r.key.trim().is_empty() {
            let k = Shortcut::parse(&r.key).map_err(|why| EngineError::Refused(format!("rule {}: {why}", i + 1)))?;
            r.key = k.to_string();
        }
        if same_message(&r.event, "timer") && !(r.every.is_finite() && r.every > 0.0) {
            return Err(EngineError::Refused(format!("rule {}: a timer needs `every`, a number of seconds above 0", i + 1)));
        }
        if is_key_message(&r.event) && !r.key.trim().is_empty() && !hs_runtime::message::is_key(&r.key) {
            return Err(EngineError::Refused(format!("rule {}: there is no key called \"{}\" (Space, Left, Enter, A, 1 ...)", i + 1, r.key.trim())));
        }
    }
    let formulas: Option<serde_json::Map<String, Json>> = match p.get("formulas") {
        Some(Json::Object(m)) => Some(m.clone()),
        Some(Json::Null) | None => None,
        Some(_) => return Err(EngineError::BadParams { cmd: ID, msg: "`formulas` must be an object".into() }),
    };
    let agent = s.is_agent();
    let logic = logic_mut(s, t).ok_or_else(|| EngineError::NotFound("object".into()))?;
    if let Some(code) = script {
        logic.script = code;
    }
    if let Some(mut rules) = rules {
        if agent {
            propose(&logic.rules, &mut rules);
        }
        logic.rules = rules;
    }
    for (prop, f) in formulas.into_iter().flatten() {
        match f.as_str() {
            Some(src) if !src.trim().is_empty() => {
                logic.formulas.insert(prop, src.to_string());
            }
            _ => {
                logic.formulas.remove(&prop);
            }
        }
    }
    Ok(Json::Null)
}

fn logic_pending(s: &mut Session, _: &Json) -> Result<Json> {
    let st = s.stack();
    let mut out = Vec::new();
    let mut note = |target: Json, logic: &Logic| {
        for (index, r) in logic.rules.iter().enumerate() {
            if r.actions.is_empty() && !r.english.trim().is_empty() {
                out.push(json!({"target": target.clone(), "index": index, "event": r.event, "english": r.english}));
            }
        }
    };
    note(json!("stack"), &st.logic);
    for b in &st.backgrounds {
        note(json!({"background": b.id.0}), &b.logic);
        for w in &b.widgets {
            w.walk(&mut |w| note(json!(w.id.0), &w.logic));
        }
    }
    for c in &st.cards {
        note(json!({"card": c.id.0}), &c.logic);
        for w in &c.widgets {
            w.walk(&mut |w| note(json!(w.id.0), &w.logic));
        }
    }
    Ok(Json::Array(out))
}

fn logic_get(s: &mut Session, p: &Json) -> Result<Json> {
    let t = target_of("logic.get", s, p)?;
    let logic = logic_of(s.stack(), t).cloned().unwrap_or_default();
    let runs = !super::switch::is_silent(s.stack(), t);
    Ok(json!({"script": logic.script, "rules": logic.rules, "formulas": logic.formulas, "off": logic.off, "runs": runs}))
}

fn browse_set(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "browse.set";
    let id = WidgetId(super::params::req_u64(ID, p, "id")?);
    let value: Value = match p.get("value") {
        Some(v) => super::params::parse(ID, "value", v)?,
        None => return Err(EngineError::BadParams { cmd: ID, msg: "`value` is required".into() }),
    };
    crate::script::set_main_value(s, id, value)?;
    send(s, Target::Widget(id), "change", 0)?;
    Ok(Json::Null)
}

fn script_run(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "script.run";
    let code = req_str(ID, p, "code")?.to_string();
    let me = opt_u64(ID, p, "target")?.map(WidgetId);
    let before = s.output.len();
    if let Some(pause) = crate::script::run_statements(s, &code, me, 0)? {
        clock::park(s, pause, me, &[], None)?;
    }
    let said: Vec<String> = s.output[before..]
        .iter()
        .filter_map(|o| match o {
            crate::Output::Answer(t) | crate::Output::Message(t) | crate::Output::Failed(t) => Some(t.clone()),
            crate::Output::Front => None,
        })
        .collect();
    Ok(json!({"output": said}))
}

fn tick(s: &mut Session, p: &Json) -> Result<Json> {
    let dt = super::params::opt_f64("browse.tick", p, "dt")?.unwrap_or(1.0 / 60.0);
    // A front end says where the pointer is itself, every frame; from elsewhere it comes with the tick.
    if let Some(at) = p.get("pointer") {
        s.pointer = super::params::parse("browse.tick", "pointer", at)?;
    }
    tell_card(s, "tick", &[Value::Number(dt)])?;
    s.failures.worked("tick");
    Ok(Json::Null)
}

fn key_cmd(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "browse.key";
    let key = req_str(ID, p, "key")?.to_string();
    let down = opt_bool(ID, p, "down")?.unwrap_or(true);
    if down {
        s.keys.insert(key_name(&key));
    } else {
        s.keys.remove(&key_name(&key));
    }
    let message = if down { "keyDown" } else { "keyUp" };
    let handled = s.attempt(|s| tell_card(s, message, &[Value::Text(key)]))?;
    Ok(json!({"handled": handled}))
}

fn shortcut_cmd(s: &mut Session, p: &Json) -> Result<Json> {
    let k = Shortcut::parse(req_str("browse.shortcut", p, "shortcut")?).map_err(EngineError::Refused)?;
    let handled = s.attempt(|s| crate::shortcuts::press(s, k))?;
    Ok(json!({"handled": handled}))
}

/// The objects of the card shown whose logic runs and has `keep`, as they are drawn: the
/// background's, then the card's own.
fn objects_here(s: &Session, keep: impl Fn(&Logic) -> bool) -> Vec<Target> {
    let Some(card) = s.stack().card(s.current) else { return Vec::new() };
    let mut out = Vec::new();
    for owner in [Owner::Background(card.background), Owner::Card(card.id)] {
        walk_running(s.stack(), owner, &mut |w| {
            if keep(&w.logic) {
                out.push(Target::Widget(w.id));
            }
        });
    }
    out
}

/// Tells every object of the card that listens for `message`, then sends it up from the card, as
/// keys and ticks go: the card's own handler or rule comes before the background's and the stack's.
pub(crate) fn tell_card(s: &mut Session, message: &str, args: &[Value]) -> Result<bool> {
    let from = s.current;
    let mut taken = false;
    for obj in objects_here(s, |l| listens(l, message, args)) {
        // An object of a card the person has just been taken from is not told.
        if s.current == from {
            taken |= deliver(s, obj, message, args, 0)?;
        }
    }
    let card = Target::Card(s.current);
    Ok(send_with(s, card, message, args, 0)? || taken)
}

/// Tells `message` to everyone on the card: every object that listens for it, and then the card,
/// its background and the stack, each of them whether or not another took it. Once someone goes to
/// another card, only the stack is still told.
pub(crate) fn tell_everyone(s: &mut Session, message: &str, depth: usize) -> Result<bool> {
    not_too_deep(s, message, depth)?;
    let from = s.current;
    let listening = |l: &Logic| listens(l, message, &[]);
    let mut to = objects_here(s, listening);
    let rest = message_path(s.stack(), from, Target::Card(from));
    to.extend(rest.into_iter().filter(|t| running(s.stack(), *t).is_some_and(listening)));
    let (mut taken, mut missed) = (false, 0);
    for obj in to {
        if s.current != from && obj != Target::Stack {
            missed += 1;
        } else {
            taken |= deliver(s, obj, message, &[], depth)?;
        }
    }
    if missed > 0 {
        s.note(depth, || format!("{message}: {missed} more were not told, as the card changed"));
    } else if !taken {
        s.note(depth, || format!("{message}: nobody on this card listens for it"));
    }
    Ok(taken)
}

/// Whether anything on the card shown, the card itself, its background or the stack has `keep`.
fn anyone(s: &Session, keep: impl Fn(&Logic) -> bool) -> bool {
    let Some(card) = s.stack().card(s.current) else { return false };
    let pages = [Target::Card(card.id), Target::Background(card.background), Target::Stack];
    pages.into_iter().any(|t| running(s.stack(), t).is_some_and(&keep)) || !objects_here(s, keep).is_empty()
}

/// Whether anything on the current card handles `tick` (front ends run the clock only then).
pub fn wants_ticks(s: &Session) -> bool {
    anyone(s, |l| listens(l, "tick", &[]))
}

/// Whether anything on the current card handles a key (front ends send keys only then, and leave
/// a key the stack took alone).
pub fn wants_keys(s: &Session) -> bool {
    anyone(s, |l| {
        ["keyDown", "keyUp"].iter().any(|m| crate::script::has_handler(&l.script, m)) || l.rules.iter().any(|r| r.enabled && is_key_message(&r.event))
    })
}
fn send_cmd(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "message.send";
    let message = req_str(ID, p, "message")?.to_string();
    let card = s.stack().card(s.current).ok_or_else(|| EngineError::NotFound(s.current.to_string()))?;
    let target = match (opt_u64(ID, p, "target").ok().flatten(), p.get("target").and_then(Json::as_str)) {
        (Some(id), _) => Target::Widget(WidgetId(id)),
        (None, None | Some("card")) => Target::Card(card.id),
        (None, Some("background")) => Target::Background(card.background),
        (None, Some("stack")) => Target::Stack,
        (None, Some("everyone")) => return Ok(json!({"handled": tell_everyone(s, &message, 0)?})),
        (None, Some(other)) => {
            return Err(EngineError::BadParams {
                cmd: ID,
                msg: format!("`target` must be a widget id, card, background, stack or everyone, not `{other}`"),
            });
        }
    };
    if let Target::Widget(id) = target
        && s.stack().find_widget(id).is_none()
    {
        return Err(EngineError::NotFound(id.to_string()));
    }
    let args: Vec<Value> = match p.get("args") {
        Some(v) if !v.is_null() => super::params::parse(ID, "args", v)?,
        _ => Vec::new(),
    };
    let handled = send_with(s, target, &message, &args, 0)?;
    Ok(json!({"handled": handled}))
}

/// The logic attached to `t`.
pub fn logic_of(stack: &Stack, t: Target) -> Option<&Logic> {
    match t {
        Target::Widget(id) => stack.find_widget(id).map(|(_, w)| &w.logic),
        Target::Card(id) => stack.card(id).map(|c| &c.logic),
        Target::Background(id) => stack.background(id).map(|b| &b.logic),
        Target::Stack => Some(&stack.logic),
    }
}

/// Sends `message` to `target`; `true` when a handler took it.
pub(crate) fn send(s: &mut Session, target: Target, message: &str, depth: usize) -> Result<bool> {
    send_with(s, target, message, &[], depth)
}

fn not_too_deep(s: &mut Session, message: &str, depth: usize) -> Result<()> {
    if depth > MAX_DEPTH {
        s.failures.run_away();
        return Err(EngineError::Refused(format!("messages nested more than {MAX_DEPTH} deep (at `{message}`)")));
    }
    Ok(())
}

/// Whether the rule `r` is for `message`; a key rule also has to be for the key pressed, one about a program for that
/// connection, and one for a shortcut for that.
fn takes(r: &hs_doc::Rule, message: &str, args: &[Value]) -> bool {
    let only = |same: fn(&str, &str) -> bool| r.key.trim().is_empty() || args.first().is_some_and(|k| same(&k.as_text(), &r.key));
    r.enabled
        && same_message(&r.event, message)
        && if is_key_message(message) {
            only(|a, b| key_name(a) == key_name(b))
        } else if same_message(message, "shortcut") {
            !r.key.trim().is_empty() && only(same_shortcut)
        } else if is_program_message(message) {
            only(|a, b| a.trim().eq_ignore_ascii_case(b.trim()))
        } else {
            true
        }
}

/// Whether anything a message to the card shown passes by has a handler or a rule for it.
pub(crate) fn would_hear(s: &Session, message: &str, args: &[Value]) -> bool {
    message_path(s.stack(), s.current, Target::Card(s.current)).into_iter().any(|t| running(s.stack(), t).is_some_and(|l| listens(l, message, args)))
}

/// Whether an object with the logic `l` has a handler or a rule for `message`.
fn listens(l: &Logic, message: &str, args: &[Value]) -> bool {
    crate::script::has_handler(&l.script, message) || l.rules.iter().any(|r| takes(r, message, args))
}

/// [`send`] with arguments for the handler's parameters: up the path until an object takes it.
pub(crate) fn send_with(s: &mut Session, target: Target, message: &str, args: &[Value], depth: usize) -> Result<bool> {
    not_too_deep(s, message, depth)?;
    // What a person did it to stays `the target` for everything that comes of it.
    if depth == 0 {
        s.told = widget_of(target);
        if same_message(message, "startUp") {
            s.started = Some(s.stack().logic.clone());
        }
    }
    for obj in message_path(s.stack(), s.current, target) {
        if deliver(s, obj, message, args, depth)? {
            return Ok(true);
        }
    }
    if traced(message) {
        s.note(depth, || format!("{}: no handler or rule took it", called(message, args)));
    }
    Ok(false)
}

/// Whether a script on the way of a message to `target` has a handler for it.
pub(crate) fn has_handler_for(s: &Session, target: Target, message: &str) -> bool {
    let on_the_way = message_path(s.stack(), s.current, target);
    on_the_way.into_iter().any(|t| running(s.stack(), t).is_some_and(|l| crate::script::has_handler(&l.script, message)))
}

/// `tick` arrives sixty times a second; tracing it would bury everything else.
fn traced(message: &str) -> bool {
    !message.eq_ignore_ascii_case("tick")
}

/// A message as the trace names it: `mouseUp`, `keyDown Space`.
fn called(message: &str, args: &[Value]) -> String {
    match args.first() {
        Some(key) if is_key_message(message) => format!("{message} {}", key.as_text()),
        _ => message.to_string(),
    }
}

pub(crate) fn widget_of(obj: Target) -> Option<WidgetId> {
    match obj {
        Target::Widget(id) => Some(id),
        _ => None,
    }
}

/// Gives `message` to one object; `true` when it took it.
fn deliver(s: &mut Session, obj: Target, message: &str, args: &[Value], depth: usize) -> Result<bool> {
    let result = give(s, obj, message, args, depth);
    if result.is_err() {
        s.failures.mark(obj);
    }
    result
}

/// [`deliver`]: a script handler comes first (it may `pass` the message on), then the object's
/// rules.
fn give(s: &mut Session, obj: Target, message: &str, args: &[Value], depth: usize) -> Result<bool> {
    let Some(logic) = running(s.stack(), obj) else { return Ok(false) };
    if crate::script::has_handler(&logic.script, message) {
        let script = logic.script.clone();
        if traced(message) {
            let who = describe(s.stack(), obj);
            s.note(depth, || format!("{} \u{2192} {who}: script handler", called(message, args)));
        }
        let passed = crate::script::run_handler(s, &script, message, widget_of(obj), obj, args, depth)?;
        if passed && traced(message) {
            s.note(depth, || format!("{message}: passed on"));
        }
        return Ok(!passed);
    }
    // Every enabled rule for the message, in order; each runs only if its condition holds,
    // checked just before it runs. An object with such rules takes the message even when no
    // condition held.
    let rules: Vec<(usize, hs_doc::Rule)> =
        logic.rules.iter().enumerate().filter(|(_, r)| takes(r, message, args)).map(|(i, r)| (i, r.clone())).collect();
    for (i, rule) in &rules {
        run_one(s, obj, *i, rule, &called(message, args), depth)?;
    }
    Ok(!rules.is_empty())
}

/// Runs rule `index` of `obj`, if it is there and switched on (a timer's turn).
pub(crate) fn run_rule(s: &mut Session, obj: Target, index: usize, message: &str) -> Result<()> {
    let rule = running(s.stack(), obj).and_then(|l| l.rules.get(index)).filter(|r| r.enabled).cloned();
    let result = rule.map_or(Ok(()), |rule| run_one(s, obj, index, &rule, message, 0).map(|_| ()));
    if result.is_err() {
        s.failures.mark(obj);
    }
    result
}

/// Runs one rule for `message` if its condition holds, saying so in the trace; whether it did.
pub(crate) fn run_one(s: &mut Session, obj: Target, index: usize, rule: &hs_doc::Rule, message: &str, depth: usize) -> Result<bool> {
    let me = widget_of(obj);
    let holds = crate::script::condition_holds(s, me, &rule.condition)?;
    if traced(message) {
        let who = describe(s.stack(), obj);
        let condition = rule.condition.trim();
        let only_if = if condition.is_empty() { String::new() } else { format!(" (only if {condition}: {})", if holds { "yes" } else { "no" }) };
        s.note(depth, || format!("{message} \u{2192} {who}: rule {}{only_if}", index + 1));
    }
    // What a tick runs is neither traced nor lit up: it would never go out.
    let place = traced(message).then_some(Place { of: obj, rule: index, from: 0 });
    if holds {
        run_actions(s, me, &rule.actions, depth, place)?;
    } else if place.is_some() {
        s.note_ran(obj, Step::NotNow { rule: index }, false);
    }
    Ok(holds)
}

/// Runs a rule's actions in order; `place` is where they come from, to be traced and lit up. One
/// that waits parks those after it ([`clock::park`]).
pub(crate) fn run_actions(s: &mut Session, me: Option<WidgetId>, actions: &[Action], depth: usize, place: Option<Place>) -> Result<()> {
    for (n, action) in actions.iter().enumerate() {
        let step = place.map(|p| (p.of, Step::Action { rule: p.rule, action: p.from + n }));
        if let Some((of, step)) = &step {
            s.note(depth + 1, || summary(action));
            s.note_ran(*of, step.clone(), false);
        }
        let pause = match run_action(s, me, action, depth) {
            Ok(pause) => pause,
            Err(e) => {
                if let Some((of, step)) = step {
                    s.note_ran(of, step, true);
                }
                return Err(e);
            }
        };
        if let Some(pause) = pause {
            return clock::park(s, pause, me, &actions[n + 1..], place.map(|p| Place { from: p.from + n + 1, ..p }));
        }
    }
    Ok(())
}
/// An object as the trace names it: `button "Save"`, `card "Game"`, `stack`.
pub(crate) fn describe(stack: &Stack, t: Target) -> String {
    let named = |kind: &str, name: &str, id: u64| if name.is_empty() { format!("{kind} #{id}") } else { format!("{kind} \"{name}\"") };
    match t {
        Target::Widget(id) => match stack.find_widget(id) {
            Some((_, w)) => {
                let kind = serde_json::to_value(w.kind).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
                named(&kind, &w.name, id.0)
            }
            None => format!("widget #{}", id.0),
        },
        Target::Card(id) => named("card", stack.card(id).map_or("", |c| c.name.as_str()), id.0),
        Target::Background(id) => named("background", stack.background(id).map_or("", |b| b.name.as_str()), id.0),
        Target::Stack => "stack".into(),
    }
}

/// One action block in a line, for the trace.
fn summary(a: &Action) -> String {
    let obj = |r: &ObjectRef| match r {
        ObjectRef::Me => "me".to_string(),
        ObjectRef::Widget { id } => format!("#{}", id.0),
        ObjectRef::Named { name } => format!("\"{name}\""),
    };
    let short = |t: &str| {
        let line = t.lines().next().unwrap_or_default();
        if line.chars().count() > 48 { format!("{}\u{2026}", line.chars().take(47).collect::<String>()) } else { line.to_string() }
    };
    match a {
        Action::GoToCard { target } => match target {
            CardRef::Next => "go to the next card".into(),
            CardRef::Previous => "go to the previous card".into(),
            CardRef::First => "go to the first card".into(),
            CardRef::Last => "go to the last card".into(),
            CardRef::Id { id } => format!("go to card #{}", id.0),
            CardRef::Named { name } => format!("go to card \"{name}\""),
        },
        Action::SetProperty { target, property, value } => format!("set {property} of {} to {}", obj(target), short(value)),
        Action::SetVisible { target, visible } => format!("{} {}", if *visible { "show" } else { "hide" }, obj(target)),
        Action::OpenWindow { window, toggle } => format!("open {}{}", if *toggle { "or close " } else { "" }, obj(window)),
        Action::CloseWindow { window: Some(window) } => format!("close {}", obj(window)),
        Action::CloseWindow { window: None } => "close this window".into(),
        Action::ShowMessage { text } => format!("show message {}", short(text)),
        Action::Ask { question, .. } => format!("ask {}", short(question)),
        Action::RunQuery { sql, .. } => format!("run SQL {}", short(sql)),
        Action::CopyFile { from, to } => format!("copy file {} to {}", short(from), short(to)),
        Action::ExtractArchive { archive, to } => format!("extract {} to {}", short(archive), short(to)),
        Action::HttpRequest { method, url, .. } => format!("HTTP {method} {}", short(url)),
        Action::PlaySound { media } => format!("play {}", short(media)),
        Action::RefreshData { source } if source.is_empty() => "refresh all data sources".into(),
        Action::RefreshData { source } => format!("refresh data source \"{source}\""),
        Action::SendMessage { message, to: Some(to) } => format!("send \"{}\" to {}", short(message), obj(to)),
        Action::SendMessage { message, to: None } => format!("send \"{}\" to everyone on this card", short(message)),
        Action::Wait { seconds } => format!("wait {} s", short(seconds)),
        Action::WaitUntil { condition } => format!("wait until {}", short(condition)),
        Action::Call { call, give } => format!("ask {call} {}", short(&give.join(", "))),
        Action::StartProgram { program, wait } => format!("start \"{}\"{}", short(program), if *wait { " and wait for its end" } else { "" }),
        Action::TellProgram { program, text } => format!("tell \"{}\" {}", short(program), short(text)),
        Action::StopProgram { program } => format!("stop \"{}\"", short(program)),
        Action::Script { code } => format!("script: {}", short(code)),
    }
}

/// Shows card `id`. In Browse mode the card being left gets `closeCard` first and the new one
/// `openCard` after, as in HyperCard; one of them that fails does not keep the person from going
/// there ([`alone`]). In Edit mode nothing is sent.
pub(crate) fn arrive(s: &mut Session, id: CardId, depth: usize) -> Result<()> {
    if s.finishing {
        // The person has already chosen where to go.
        return Ok(());
    }
    if s.mode == Mode::Browse && id != s.current {
        super::windows::close_all(s, depth)?;
        alone(s, Target::Card(s.current), "closeCard", &[], depth + 1)?;
        clock::finish(s);
        s.current = id;
        alone(s, Target::Card(id), "openCard", &[], depth + 1)?;
    } else {
        if id != s.current {
            // Something tried on this card while editing does not stay half done either.
            clock::finish(s);
        }
        s.current = id;
    }
    Ok(())
}

/// The card `r` means while `current` is shown; next and previous wrap around.
pub(crate) fn card_of(stack: &Stack, current: CardId, r: &CardRef) -> Result<CardId> {
    let n = stack.cards.len();
    let here = stack.card_index(current).unwrap_or(0);
    let at = match r {
        CardRef::Next => (here + 1) % n.max(1),
        CardRef::Previous => (here + n.max(1) - 1) % n.max(1),
        CardRef::First => 0,
        CardRef::Last => n.saturating_sub(1),
        CardRef::Id { id } => stack.card_index(*id).ok_or_else(|| EngineError::NotFound(id.to_string()))?,
        CardRef::Named { name } => {
            stack.cards.iter().position(|c| c.name.eq_ignore_ascii_case(name)).ok_or_else(|| EngineError::NotFound(format!("card named `{name}`")))?
        }
    };
    stack.cards.get(at).map(|c| c.id).ok_or_else(|| EngineError::NotFound("card".into()))
}

/// The widget named `name` on the current card: the card's own widgets first, then its
/// background's; names compare case-insensitively.
pub(crate) fn find_named(stack: &Stack, current: CardId, name: &str) -> Option<WidgetId> {
    let card = stack.card(current)?;
    let bg = stack.background(card.background)?;
    let mut found = None;
    for list in [&card.widgets, &bg.widgets] {
        for w in list {
            w.walk(&mut |w| {
                if found.is_none() && w.name.eq_ignore_ascii_case(name) {
                    found = Some(w.id);
                }
            });
        }
        if found.is_some() {
            break;
        }
    }
    found
}

/// [`find_named`] on the card shown.
pub fn object_named(s: &Session, name: &str) -> Option<WidgetId> {
    find_named(s.stack(), s.current, name)
}

pub(crate) fn object_of(s: &Session, me: Option<WidgetId>, r: &ObjectRef) -> Result<WidgetId> {
    match r {
        ObjectRef::Me => me.ok_or_else(|| EngineError::Refused("`me` is not a widget here".into())),
        ObjectRef::Widget { id } => s.stack().find_widget(*id).map(|_| *id).ok_or_else(|| EngineError::NotFound(id.to_string())),
        ObjectRef::Named { name } => {
            find_named(s.stack(), s.current, name).ok_or_else(|| EngineError::NotFound(format!("no widget named `{name}` on this card")))
        }
    }
}

/// The value an action's text stands for: a formula when it starts with `=`, else the text.
pub(crate) fn value_of(s: &mut Session, me: Option<WidgetId>, text: &str) -> Result<Value> {
    match text.trim_start().strip_prefix('=') {
        Some(_) => crate::script::value_in_rule(s, me, text),
        None => Ok(Value::from(text)),
    }
}

/// Runs one action block; `Some` when the rest of the rule has to wait.
fn run_action(s: &mut Session, me: Option<WidgetId>, action: &Action, depth: usize) -> Result<Option<Pause>> {
    let host_err = |e: hs_runtime::HostError| EngineError::Refused(e.to_string());
    let done: Result<()> = match action {
        // Only Browse mode has a clock: while a stack is edited nothing waits.
        Action::Wait { seconds } => {
            let seconds = clock::seconds_of(&value_of(s, me, seconds)?)?;
            return Ok(clock::runs(s).then(|| Pause { seconds, ..Pause::default() }));
        }
        Action::Ask { question, given, into } => {
            let (text, given) = (value_of(s, me, question)?.as_text(), value_of(s, me, given)?.as_text());
            let question = clock::Question { text, given, choices: Vec::new() };
            if clock::runs(s) || s.finishing {
                return Ok(Some(Pause { question: Some(question), into: into.clone(), ..Pause::default() }));
            }
            s.result = question.unasked();
            match into {
                Some(to) => {
                    let id = object_of(s, me, to)?;
                    set_property(s, id, "text", question.unasked())
                }
                None => Ok(()),
            }
        }
        Action::Script { code } => return crate::script::run_statements(s, code, me, depth),
        Action::WaitUntil { condition } => return crate::script::wait_until(s, me, condition, depth),
        Action::Call { call, give } => {
            let (name, values) = (call.trim(), give.iter().map(|g| value_of(s, me, g)).collect::<Result<Vec<_>>>()?);
            if name.is_empty() {
                return Err(EngineError::Refused("this block does not say yet what is asked".into()));
            }
            let whose = me.map_or(Target::Card(s.current), Target::Widget);
            if !send_with(s, whose, name, &values, depth + 1)? {
                s.result = crate::calls::call(s, name, &values).unwrap_or_else(|| Err(EngineError::NotFound(format!("a call named `{name}`"))))?;
            }
            Ok(())
        }
        Action::StartProgram { program, wait } => {
            let name = value_of(s, me, program)?.as_text();
            if *wait {
                return crate::programs::run(s, &name);
            }
            crate::programs::start(s, &name, false)
        }
        Action::TellProgram { program, text } => {
            let (name, text) = (value_of(s, me, program)?.as_text(), value_of(s, me, text)?);
            crate::programs::tell(s, &name, &crate::script::text_of(&text))
        }
        Action::StopProgram { program } => {
            let name = value_of(s, me, program)?.as_text();
            crate::programs::stop(s, &name)
        }
        Action::SendMessage { message, to } => {
            let message = value_of(s, me, message)?.as_text();
            if message.trim().is_empty() {
                return Err(EngineError::Refused("a Send message block has no message to send".into()));
            }
            match to {
                Some(to) => {
                    let id = object_of(s, me, to)?;
                    send(s, Target::Widget(id), &message, depth + 1).map(|_| ())
                }
                None => tell_everyone(s, &message, depth + 1).map(|_| ()),
            }
        }
        Action::GoToCard { target } => {
            let id = card_of(s.stack(), s.current, target)?;
            arrive(s, id, depth)
        }
        Action::SetProperty { target, property, value } => {
            let id = object_of(s, me, target)?;
            let v = value_of(s, me, value)?;
            set_property(s, id, property, v)
        }
        Action::RunQuery { sql, into } => {
            let rows = crate::script::query(s, sql, &[]).map_err(host_err)?;
            if let Some(into) = into {
                let id = object_of(s, me, into)?;
                let columns = Value::List(rows.columns.into_iter().map(Value::Text).collect());
                let table = Value::List(rows.rows.into_iter().map(Value::List).collect());
                set_property(s, id, "columns", columns)?;
                set_property(s, id, "rows", table)?;
            }
            Ok(())
        }
        Action::CopyFile { from, to } => {
            let (from, to) = (value_of(s, me, from)?.as_text(), value_of(s, me, to)?.as_text());
            s.host.copy_file(&from, &to).map(|()| s.reached("files")).map_err(host_err)
        }
        Action::ExtractArchive { archive, to } => {
            let (archive, to) = (value_of(s, me, archive)?.as_text(), value_of(s, me, to)?.as_text());
            crate::script::extract(s, &archive, &to).map(|_| ())
        }
        Action::HttpRequest { method, url, body, into } => {
            let (url, body) = (value_of(s, me, url)?.as_text(), value_of(s, me, body)?.as_text());
            let response = crate::script::web(s, method, &url, &body).map_err(host_err)?;
            if let Some(into) = into {
                let id = object_of(s, me, into)?;
                set_property(s, id, "text", Value::Text(response.body))?;
            }
            Ok(())
        }
        Action::PlaySound { media } => {
            let what = value_of(s, me, media)?.as_text();
            crate::script::play(s, &what)
        }
        Action::RefreshData { source } => {
            let name = value_of(s, me, source)?.as_text();
            super::data::refresh(s, (!name.trim().is_empty()).then_some(name.trim()), depth).map(|_| ())
        }
        Action::ShowMessage { text } => {
            let text = value_of(s, me, text)?.as_text();
            s.say(crate::Output::Answer(text));
            Ok(())
        }
        Action::SetVisible { target, visible } => {
            let id = object_of(s, me, target)?;
            if super::windows::show(s, id, *visible, me, depth)? { Ok(()) } else { set_property(s, id, "visible", Value::Bool(*visible)) }
        }
        Action::OpenWindow { window, toggle } => {
            let id = object_of(s, me, window)?;
            super::windows::open(s, id, me, *toggle, depth)
        }
        Action::CloseWindow { window } => {
            let id = window.as_ref().map(|w| object_of(s, me, w)).transpose()?.or_else(|| super::windows::this_one(s, me));
            id.map_or(Ok(()), |id| super::windows::close(s, id, depth))
        }
    };
    done.map(|()| None)
}

/// A widget property as a handler reads it: the frame and flags by name, a background widget's
/// content for the current card, then its props.
pub(crate) fn get_property(s: &Session, id: WidgetId, prop: &str) -> Result<Value> {
    let (_, w) = s.stack().find_widget(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    let lower = prop.to_ascii_lowercase();
    Ok(match lower.as_str() {
        "visible" => Value::Bool(w.shows()),
        "name" => Value::Text(w.name.clone()),
        "left" | "x" => Value::Number(w.frame.x0),
        "top" | "y" => Value::Number(w.frame.y0),
        "width" => Value::Number(w.frame.width()),
        "height" => Value::Number(w.frame.height()),
        "rotation" => Value::Number(w.rotation),
        "id" => Value::Number(id.0 as f64),
        _ => {
            // An instance's component properties by name (`the Title of group "Card 1"`).
            if let Some(v) = hs_doc::components::property_value(s.stack(), id, prop) {
                return Ok(v);
            }
            if lower == "selectedtext" {
                return Ok(chosen(s, id, w).1);
            }
            if lower == "selectedline" {
                return Ok(chosen(s, id, w).0);
            }
            if let Some((part, own)) = looks::kept(w, &lower) {
                return if part == id { Ok(s.stack().widget_value(s.current, id, own)) } else { get_property(s, part, own) };
            }
            looks::look(w, &lower).unwrap_or_else(|| s.stack().widget_value(s.current, id, &lower))
        }
    })
}

/// The choice a list or dropdown is at: which line, from 1 as everything in a script is counted (`selected` itself
/// counts from 0), and its words. 0 and nothing for none.
fn chosen(s: &Session, id: WidgetId, w: &Widget) -> (Value, Value) {
    let dropdown = w.kind == WidgetKind::Dropdown;
    let all = crate::script::options(&s.stack().widget_value(s.current, id, if dropdown { "options" } else { "items" }));
    let at = s.stack().widget_value(s.current, id, "selected").as_number().unwrap_or(if dropdown { 0.0 } else { -1.0 });
    match all.get(at.max(0.0) as usize).filter(|_| at >= 0.0) {
        Some(words) => (Value::Number(at + 1.0), Value::Text(words.clone())),
        None => (Value::Number(0.0), Value::Text(String::new())),
    }
}

/// The properties every object has, which handlers read and set by these names before any other.
pub(crate) const BUILT_IN: [&str; 10] = ["visible", "name", "left", "x", "top", "y", "width", "height", "rotation", "id"];

/// Changes a widget property for a handler; see [`get_property`] for the names.
pub(crate) fn set_property(s: &mut Session, id: WidgetId, prop: &str, v: Value) -> Result<()> {
    let current = s.current;
    let lower = prop.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return Err(EngineError::Refused("it does not say yet what to change about the object".into()));
    }
    let st = s.stack_mut();
    let owner = st.find_widget(id).map(|(o, _)| o).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    // An instance's component property, by name, sets the part it names.
    if !BUILT_IN.contains(&lower.as_str()) && hs_doc::components::set_property_value(st, id, prop, v.clone()).map_err(EngineError::Refused)? {
        return Ok(());
    }
    let number = |v: &Value| v.as_number().ok_or_else(|| EngineError::Refused(format!("`{prop}` needs a number, not `{}`", v.as_text())));
    if lower == "selectedtext" {
        return crate::script::set_main_value(s, id, v);
    }
    if lower == "selectedline" {
        let at = number(&v)? - 1.0;
        return set_property(s, id, "selected", Value::Number(at.max(-1.0)));
    }
    let elsewhere = st.find_widget(id).and_then(|(_, w)| looks::kept(w, &lower));
    if let Some((part, own)) = elsewhere.filter(|(part, own)| *part != id || *own != lower) {
        return set_property(s, part, own, v);
    }
    // The choices of a list or dropdown given as a text are its lines.
    let v = match v {
        Value::Text(t) if ["items", "options"].contains(&lower.as_str()) => Value::List(t.lines().map(Value::from).collect()),
        v => v,
    };
    if looks::set_look(s, id, &lower, &v)? {
        return Ok(());
    }
    let st = s.stack_mut();
    if matches!(owner, Owner::Background(_)) && PER_CARD.contains(&lower.as_str()) {
        let card = st.card_mut(current).ok_or_else(|| EngineError::NotFound(current.to_string()))?;
        card.overrides.entry(id).or_default().insert(lower, v);
        return Ok(());
    }
    let w = st.find_widget_mut(id).ok_or_else(|| EngineError::NotFound(id.to_string()))?;
    match lower.as_str() {
        // Set like any other property, a window opens or closes without being told.
        "visible" if w.is_window() => {
            if v.is_truthy() && !w.shows() {
                st.open_window(id, None);
            } else if !v.is_truthy() {
                st.close_windows(|w| w.id == id);
            }
        }
        "visible" => w.visible = v.is_truthy(),
        "name" => w.name = v.as_text(),
        "left" | "x" => {
            let dx = number(&v)? - w.frame.x0;
            w.frame = w.frame + hs_geom::Vec2::new(dx, 0.0);
        }
        "top" | "y" => {
            let dy = number(&v)? - w.frame.y0;
            w.frame = w.frame + hs_geom::Vec2::new(0.0, dy);
        }
        "width" | "height" => {
            let (n, old) = (number(&v)?.max(1.0), hs_geom::Size::new(w.frame.width(), w.frame.height()));
            if lower == "width" {
                w.frame.x1 = w.frame.x0 + n;
            } else {
                w.frame.y1 = w.frame.y0 + n;
            }
            hs_doc::pins::follow(w, old);
        }
        "rotation" => match number(&v)? {
            d if d.is_finite() => w.rotation = hs_doc::normal_degrees(d),
            _ => return Err(EngineError::Refused("`rotation` needs a number of degrees".into())),
        },
        "id" => return Err(EngineError::Refused("a widget's id cannot change".into())),
        _ => {
            w.props.insert(lower, v);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use hs_doc::{Action, CardRef, ObjectRef, Rule, Value, WidgetId};
    use serde_json::json;

    use crate::Session;

    fn rule(event: &str, actions: Vec<Action>) -> serde_json::Value {
        serde_json::to_value(vec![Rule { event: event.into(), actions, ..Rule::default() }]).unwrap()
    }

    #[test]
    fn rules_run_on_the_message_path_and_navigation_opens_cards() {
        let mut s = Session::untitled();
        let first = s.current;
        let second = s.execute("card.new", &json!({"name": "Two"})).unwrap()["id"].as_u64().unwrap();
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        let button = s.execute("widget.add", &json!({"kind": "button", "name": "Next"})).unwrap()["id"].as_u64().unwrap();
        let label = s.execute("widget.add", &json!({"kind": "text", "name": "Status", "layer": "background"})).unwrap()["id"].as_u64().unwrap();
        s.execute("widget.set", &json!({"id": button, "rules": rule("mouseUp", vec![Action::GoToCard { target: CardRef::Next }])})).unwrap();
        // The second card sets the background text when it opens: kept for that card only.
        let set = Action::SetProperty { target: ObjectRef::Named { name: "status".into() }, property: "Text".into(), value: "arrived".into() };
        let mut card = s.stack().card(hs_doc::CardId(second)).unwrap().clone();
        card.logic.rules = serde_json::from_value(rule("openCard", vec![set])).unwrap();
        s.stack_mut().cards[1] = card;

        // Edit mode: a message sent on purpose runs, but navigation sends no openCard.
        assert_eq!(s.execute("message.send", &json!({"target": button, "message": "mouseUp"})).unwrap()["handled"], json!(true));
        assert_eq!(s.current.0, second);
        assert_eq!(s.stack().widget_value(s.current, WidgetId(label), "text"), Value::from("Text"));

        s.execute("card.go", &json!({"to": "first"})).unwrap();
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        s.execute("message.send", &json!({"target": button, "message": "mouseUp"})).unwrap();
        assert_eq!(s.current.0, second);
        assert_eq!(s.stack().widget_value(s.current, WidgetId(label), "text"), Value::from("arrived"));
        assert_eq!(s.stack().widget_value(first, WidgetId(label), "text"), Value::from("Text"));
        // One undo step takes back the navigation and what openCard did.
        assert!(s.undo());
        assert_eq!(s.current, first);

        // Unhandled messages are not errors; unknown targets are.
        assert_eq!(s.execute("message.send", &json!({"message": "nothingHere"})).unwrap()["handled"], json!(false));
        assert!(s.execute("message.send", &json!({"target": 999, "message": "mouseUp"})).is_err());
    }

    #[test]
    fn host_actions_are_refused_without_permission_and_change_nothing() {
        let mut s = Session::untitled();
        let b = s.execute("widget.add", &json!({"kind": "button"})).unwrap()["id"].as_u64().unwrap();
        let acts = vec![
            Action::SetProperty { target: ObjectRef::Me, property: "label".into(), value: "Copying".into() },
            Action::CopyFile { from: "a.txt".into(), to: "b.txt".into() },
        ];
        s.execute("widget.set", &json!({"id": b, "rules": rule("mouseUp", acts)})).unwrap();
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        let err = s.execute("message.send", &json!({"target": b, "message": "mouseUp"})).unwrap_err();
        assert!(err.to_string().contains("not allowed files access"), "{err}");
        assert_eq!(s.stack().widget_value(s.current, WidgetId(b), "label"), Value::from("Button"));
    }

    #[test]
    fn logic_set_and_get_on_any_object() {
        let mut s = Session::untitled();
        let bad = s.execute("logic.set", &json!({"target": "card", "script": "on openCard\n  put 1"}));
        assert!(bad.unwrap_err().to_string().contains("does not parse"));
        s.execute("logic.set", &json!({"target": "card", "script": "on openCard\n  answer 1\nend openCard"})).unwrap();
        s.execute("logic.set", &json!({"target": "stack", "rules": rule("startUp", vec![Action::GoToCard { target: CardRef::First }])})).unwrap();
        assert_eq!(s.stack().logic.rules.len(), 1);
        let got = s.execute("logic.get", &json!({})).unwrap();
        assert!(got["script"].as_str().unwrap().starts_with("on openCard"));
        assert!(s.execute("logic.set", &json!({"target": 999})).is_err());
        assert!(s.undo());
        assert!(s.stack().logic.rules.is_empty());
    }

    #[test]
    fn plain_english_rules_wait_for_an_agent() {
        let mut s = Session::untitled();
        let card = s.current.0;
        let b = s.execute("widget.add", &json!({"kind": "button"})).unwrap()["id"].as_u64().unwrap();
        let waiting = json!([{"event": "mouseUp", "english": "When clicked, go to the next card", "actions": [], "enabled": false}]);
        s.execute("logic.set", &json!({"target": b, "rules": waiting})).unwrap();
        s.execute("card.new", &json!({})).unwrap();
        let pending = s.execute("logic.pending", &json!({})).unwrap();
        assert_eq!(pending, json!([{"target": b, "index": 0, "event": "mouseUp", "english": "When clicked, go to the next card"}]));
        // The agent fills it in; a card is named by id even when another card is showing.
        let done = rule("mouseUp", vec![Action::GoToCard { target: CardRef::Next }]);
        s.execute("logic.set", &json!({"target": b, "rules": done})).unwrap();
        s.execute("logic.set", &json!({"target": {"card": card}, "script": "on openCard\n  beep\nend openCard"})).unwrap();
        assert!(s.stack().cards[0].logic.script.contains("beep"));
        assert_eq!(s.execute("logic.pending", &json!({})).unwrap(), json!([]));
        assert!(s.execute("logic.set", &json!({"target": {"card": 999}, "script": ""})).is_err());
    }

    #[test]
    fn an_agents_rules_wait_for_the_persons_approval() {
        let mut s = Session::untitled();
        let b = s.execute("widget.add", &json!({"kind": "button"})).unwrap()["id"].as_u64().unwrap();
        // The person's own rule, then an agent joins.
        let mine = rule("mouseUp", vec![Action::GoToCard { target: CardRef::Last }]);
        s.execute("logic.set", &json!({"target": b, "rules": mine})).unwrap();
        s.set_agent(true);
        let theirs = rule("mouseUp", vec![Action::GoToCard { target: CardRef::Next }]);
        let both = json!([mine[0].clone(), theirs[0].clone()]);
        s.execute("logic.set", &json!({"target": b, "rules": both})).unwrap();
        let rules = &s.stack().find_widget(WidgetId(b)).unwrap().1.logic.rules;
        assert!(rules[0].enabled && !rules[0].proposed, "the person's rule is untouched");
        assert!(!rules[1].enabled && rules[1].proposed, "the agent's rule waits");
        // Clicking runs only the person's rule.
        s.execute("card.new", &json!({})).unwrap();
        s.execute("card.new", &json!({})).unwrap();
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        s.execute("message.send", &json!({"target": b, "message": "mouseUp"})).unwrap();
        assert_eq!(s.current, s.stack().cards[2].id);
        // An agent cannot approve its own proposal by sending it back switched on.
        let sneaky = json!([mine[0].clone(), theirs[0].clone()]);
        s.execute("logic.set", &json!({"target": b, "rules": sneaky})).unwrap();
        assert!(s.stack().find_widget(WidgetId(b)).unwrap().1.logic.rules[1].proposed);
        // The person approves it (the inspector clears `proposed` and switches it on).
        s.set_agent(false);
        let approved = json!([mine[0].clone(), theirs[0].clone()]);
        s.execute("logic.set", &json!({"target": b, "rules": approved})).unwrap();
        assert!(s.stack().find_widget(WidgetId(b)).unwrap().1.logic.rules[1].enabled);
    }

    #[test]
    fn conditions_choose_which_rules_run() {
        // The outside review's example: when Save is clicked, check the name is not empty, show a
        // confirmation and go on; otherwise ask for a name.
        let mut s = Session::untitled();
        let name = s.execute("widget.add", &json!({"kind": "field", "name": "Name"})).unwrap()["id"].as_u64().unwrap();
        let saved = s.execute("widget.add", &json!({"kind": "text", "name": "Saved"})).unwrap()["id"].as_u64().unwrap();
        let save = s.execute("widget.add", &json!({"kind": "button", "name": "Save"})).unwrap()["id"].as_u64().unwrap();
        s.execute("script.run", &json!({"code": "hide text \"Saved\""})).unwrap();
        let rules = json!([
            {"event": "mouseUp", "condition": "field \"Name\" is empty", "actions": [{"do": "showMessage", "text": "Please enter a name."}]},
            {"event": "mouseUp", "condition": "field \"Name\" is not empty", "actions": [
                {"do": "setVisible", "target": {"object": "named", "name": "Saved"}, "visible": true},
                {"do": "showMessage", "text": "= \"Thanks, \" & Name"},
                {"do": "goToCard", "target": {"card": "next"}}
            ]},
            {"event": "mouseUp", "condition": "= 1 > 2", "actions": [{"do": "showMessage", "text": "never"}]}
        ]);
        s.execute("logic.set", &json!({"target": save, "rules": rules})).unwrap();
        s.execute("card.new", &json!({})).unwrap();
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        let first = s.current;
        let shown = |s: &Session| s.stack().find_widget(WidgetId(saved)).unwrap().1.visible;
        s.execute("message.send", &json!({"target": save, "message": "mouseUp"})).unwrap();
        assert_eq!(s.output, vec![crate::Output::Answer("Please enter a name.".into())]);
        assert_eq!(s.current, first);
        assert!(!shown(&s));
        s.output.clear();
        s.execute("browse.set", &json!({"id": name, "value": "Ada"})).unwrap();
        s.execute("message.send", &json!({"target": save, "message": "mouseUp"})).unwrap();
        assert_eq!(s.output, vec![crate::Output::Answer("Thanks, Ada".into())]);
        assert!(shown(&s));
        assert_ne!(s.current, first);
        // Traced, the same click says which rules ran and why.
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        s.tracing = true;
        s.execute("message.send", &json!({"target": save, "message": "mouseUp"})).unwrap();
        let lines: Vec<String> = s.trace.iter().map(|l| format!("{}{}", "  ".repeat(l.depth), l.text)).collect();
        assert_eq!(
            lines,
            vec![
                "mouseUp \u{2192} button \"Save\": rule 1 (only if field \"Name\" is empty: no)",
                "mouseUp \u{2192} button \"Save\": rule 2 (only if field \"Name\" is not empty: yes)",
                "  show \"Saved\"",
                "  show message = \"Thanks, \" & Name",
                "  go to the next card",
                "mouseUp \u{2192} button \"Save\": rule 3 (only if = 1 > 2: no)",
            ]
        );
        s.tracing = false;
        // A condition that does not parse is reported, not ignored.
        let bad = json!([{"event": "mouseUp", "condition": "field \"Name\" is (", "actions": []}]);
        s.execute("logic.set", &json!({"target": "card", "rules": bad})).unwrap();
        assert!(s.execute("message.send", &json!({"message": "mouseUp"})).is_err());
    }

    #[test]
    fn sentences_become_rules_offline_on_the_object_they_name() {
        let mut s = Session::untitled();
        let next = s.execute("widget.add", &json!({"kind": "button", "name": "Next"})).unwrap()["id"].as_u64().unwrap();
        let spinner = s.execute("widget.add", &json!({"kind": "image", "name": "Spinner"})).unwrap()["id"].as_u64().unwrap();
        s.execute("card.new", &json!({})).unwrap();
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        let first = s.current;
        // Typed on the card, about the Next button: the rule goes on the button.
        let r = s.execute("logic.english", &json!({"sentence": "When the Next button is clicked, go to the next card"})).unwrap();
        assert_eq!(r["understood"], json!(true));
        assert_eq!(r["target"], json!(next));
        let rule = &s.stack().find_widget(WidgetId(next)).unwrap().1.logic.rules[0];
        assert!(rule.enabled && !rule.proposed && rule.english.starts_with("When the Next"));
        // Typed on the button, about the card: the rule goes on the card.
        let r = s
            .execute("logic.english", &json!({"target": next, "sentence": "When the card opens, hide the Spinner and play the sound Chime."}))
            .unwrap();
        assert_eq!(r["target"], json!({"card": first.0}));
        assert_eq!(
            s.stack().card(first).unwrap().logic.rules[0].actions,
            vec![
                Action::SetVisible { target: ObjectRef::Named { name: "Spinner".into() }, visible: false },
                Action::PlaySound { media: "Chime".into() }
            ]
        );
        // And they run: the click goes on; coming back opens the card, which hides the Spinner.
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        s.execute("message.send", &json!({"target": next, "message": "mouseUp"})).unwrap();
        assert_ne!(s.current, first);
        s.execute("card.go", &json!({"to": "first"})).unwrap();
        assert!(!s.stack().find_widget(WidgetId(spinner)).unwrap().1.visible);
        // Outside the grammar: kept for an agent, with where and why.
        let r = s.execute("logic.english", &json!({"sentence": "When the Next button is clicked, jump"})).unwrap();
        assert_eq!(r["understood"], json!(false));
        assert_eq!(r["at"], json!(33));
        assert_eq!(r["message"], json!("did not understand \"jump\""));
        assert_eq!(s.execute("logic.pending", &json!({})).unwrap().as_array().unwrap().len(), 1);
        // From an agent, even an understood sentence is a proposal.
        s.set_agent(true);
        s.execute("logic.english", &json!({"sentence": "Every tick, beep"})).unwrap();
        let tick = s.stack().card(s.current).unwrap().logic.rules.last().unwrap().clone();
        assert!(tick.proposed && !tick.enabled && tick.event == "tick");
    }

    /// A text object that shows `text` when it hears `message`.
    fn listener(s: &mut Session, name: &str, message: &str, text: &str) -> WidgetId {
        let id = s.execute("widget.add", &json!({"kind": "text", "name": name, "props": {"text": ""}})).unwrap()["id"].as_u64().unwrap();
        let set = Action::SetProperty { target: ObjectRef::Me, property: "text".into(), value: text.into() };
        s.execute("logic.set", &json!({"target": id, "rules": rule(message, vec![set])})).unwrap();
        WidgetId(id)
    }

    fn shows(s: &Session, id: WidgetId) -> String {
        s.stack().widget_value(s.current, id, "text").as_text()
    }

    #[test]
    fn a_message_reaches_everyone_who_listens_or_just_one() {
        let mut s = Session::untitled();
        let ball = listener(&mut s, "Ball", "Ball kicked", "rolling");
        let cat = listener(&mut s, "Cat", "ball KICKED", "chasing");
        let dog = listener(&mut s, "Dog", "Dinner", "eating");
        // The card and the stack hear it too, the stack in a script: capitals and spaces do not count.
        s.execute("logic.set", &json!({"target": "card", "rules": rule("Ball kicked", vec![Action::ShowMessage { text: "Goal?".into() }])})).unwrap();
        s.execute("logic.set", &json!({"target": "stack", "script": "on ballKicked\n  answer \"stack\"\nend ballKicked"})).unwrap();
        let kick = s.execute("widget.add", &json!({"kind": "button", "name": "Kick"})).unwrap()["id"].as_u64().unwrap();
        let tell = Action::SendMessage { message: "Ball kicked".into(), to: None };
        s.execute("logic.set", &json!({"target": kick, "rules": rule("mouseUp", vec![tell])})).unwrap();
        s.tracing = true;
        s.execute("message.send", &json!({"target": kick, "message": "mouseUp"})).unwrap();
        assert_eq!((shows(&s, ball), shows(&s, cat), shows(&s, dog)), ("rolling".into(), "chasing".into(), String::new()));
        assert_eq!(s.output, vec![crate::Output::Answer("Goal?".into()), crate::Output::Answer("stack".into())]);
        let lines: Vec<&str> = s.trace.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(lines[1], "send \"Ball kicked\" to everyone on this card");
        assert_eq!(lines[2], "Ball kicked \u{2192} text \"Ball\": rule 1");
        // One undo step takes the whole exchange back.
        assert!(s.undo());
        assert_eq!((shows(&s, ball), shows(&s, cat)), (String::new(), String::new()));
        // To one object: nobody else hears it. A formula can name the message.
        let one = Action::SendMessage { message: "= \"Din\" & \"ner\"".into(), to: Some(ObjectRef::Named { name: "dog".into() }) };
        s.execute("logic.set", &json!({"target": kick, "rules": rule("mouseUp", vec![one])})).unwrap();
        s.execute("message.send", &json!({"target": kick, "message": "mouseUp"})).unwrap();
        assert_eq!((shows(&s, ball), shows(&s, dog)), (String::new(), "eating".into()));
        // Scripts tell everyone too, and agents through the command.
        s.execute("script.run", &json!({"code": "send \"Ball kicked\" to everyone"})).unwrap();
        assert_eq!(shows(&s, cat), "chasing");
        assert_eq!(s.execute("message.send", &json!({"target": "everyone", "message": "Nobody"})).unwrap()["handled"], json!(false));
        // Two that keep setting each other off are stopped, and nothing of it stays.
        let again = |m: &str| Action::SendMessage { message: m.into(), to: None };
        s.execute("logic.set", &json!({"target": ball.0, "rules": rule("Ping", vec![again("Pong")])})).unwrap();
        s.execute("logic.set", &json!({"target": cat.0, "rules": rule("Pong", vec![again("Ping")])})).unwrap();
        let err = s.execute("message.send", &json!({"target": "everyone", "message": "Ping"})).unwrap_err();
        assert!(err.to_string().contains("nested"), "{err}");
    }

    #[test]
    fn keys_reach_the_objects_that_want_them() {
        let mut s = Session::untitled();
        let ship = s.execute("widget.add", &json!({"kind": "rectangle", "name": "Ship", "x": 100.0, "y": 50.0})).unwrap()["id"].as_u64().unwrap();
        assert!(!crate::wants_keys(&s));
        let by = |n: i32| json!([{"do": "setProperty", "target": {"object": "me"}, "property": "left", "value": format!("= the left of me + {n}")}]);
        let rules = json!([
            {"event": "keyDown", "key": "Right", "actions": by(10)},
            {"event": "keyDown", "key": "left arrow", "actions": by(-10)},
            {"event": "keyUp", "key": "Space", "actions": [{"do": "showMessage", "text": "up"}]}
        ]);
        s.execute("logic.set", &json!({"target": ship, "rules": rules})).unwrap();
        s.execute(
            "logic.set",
            &json!({"target": "card", "script": "on keyDown key\n  if key is \"H\" then answer \"help\"\n  pass keyDown\nend keyDown"}),
        )
        .unwrap();
        assert!(crate::wants_keys(&s));
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        let left = |s: &Session| s.stack().find_widget(WidgetId(ship)).unwrap().1.frame.x0;
        let press =
            |s: &mut Session, key: &str, down: bool| s.execute("browse.key", &json!({"key": key, "down": down})).unwrap()["handled"] == json!(true);
        let steps = s.can_undo();
        assert!(press(&mut s, "Right", true) && press(&mut s, "Right", true));
        assert!(press(&mut s, "Left", true));
        assert_eq!(left(&s), 110.0);
        assert_eq!(s.can_undo(), steps);
        // A key nobody wants is left to the front end; the card's script passed it on.
        assert!(!press(&mut s, "Up", true));
        assert!(!press(&mut s, "H", true));
        assert_eq!(s.output, vec![crate::Output::Answer("help".into())]);
        assert!(press(&mut s, "Space", false) && !press(&mut s, "Space", true));
        // Held keys: `the rightKey` in a condition, here of a tick.
        let held = json!([{"event": "tick", "condition": "the rightKey", "actions": by(1)}]);
        s.execute("logic.set", &json!({"target": ship, "rules": held})).unwrap();
        press(&mut s, "Right", false);
        s.execute("browse.tick", &json!({"dt": 0.1})).unwrap();
        assert_eq!(left(&s), 110.0);
        press(&mut s, "Right", true);
        s.execute("browse.tick", &json!({"dt": 0.1})).unwrap();
        assert_eq!(left(&s), 111.0);
    }

    #[test]
    fn a_game_can_be_played_from_the_command_line() {
        let mut s = Session::untitled();
        let ball = s.execute("widget.add", &json!({"kind": "ellipse", "name": "Ball", "x": 100})).unwrap()["id"].as_u64().unwrap();
        let script = "on tick dt\n  if the leftKey then subtract 60 * dt from the x of ellipse \"Ball\"\n  if mouseH > 0 then set the y of ellipse \"Ball\" to mouseV\nend tick";
        s.execute("logic.set", &json!({"target": "card", "script": script})).unwrap();
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        let mut at = |cmd: &str, p: serde_json::Value| {
            s.execute(cmd, &p).unwrap();
            let f = s.stack().find_widget(WidgetId(ball)).unwrap().1.frame;
            (f.x0, f.y0)
        };
        at("browse.key", json!({"key": "Left"}));
        assert_eq!(at("browse.tick", json!({"dt": 0.5, "pointer": [10, 33]})), (70.0, 33.0));
        at("browse.key", json!({"key": "Left", "down": false}));
        assert_eq!(at("browse.tick", json!({"dt": 0.5, "pointer": null})), (70.0, 33.0));
    }

    #[test]
    fn a_failing_key_rule_is_put_back() {
        let mut s = Session::untitled();
        let id = listener(&mut s, "T", "keyDown", "half");
        let mut rules = serde_json::to_value(&s.stack().find_widget(id).unwrap().1.logic.rules).unwrap();
        rules[0]["actions"].as_array_mut().unwrap().push(json!({"do": "goToCard", "target": {"card": "named", "name": "Nowhere"}}));
        s.execute("logic.set", &json!({"target": id.0, "rules": rules})).unwrap();
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        assert!(s.execute("browse.key", &json!({"key": "Space"})).is_err());
        assert_eq!(shows(&s, id), "");
    }

    #[test]
    fn logic_set_wants_a_timers_seconds_and_a_real_key() {
        let mut s = Session::untitled();
        for (bad, why) in [
            (json!([{"event": "timer", "actions": []}]), "a timer needs `every`"),
            (json!([{"event": "keyDown", "key": "Banana", "actions": []}]), "no key called \"Banana\""),
        ] {
            let err = s.execute("logic.set", &json!({"target": "card", "rules": bad})).unwrap_err().to_string();
            assert!(err.contains(why), "{err}");
        }
        s.execute(
            "logic.set",
            &json!({"target": "card", "rules": [{"event": "keyDown", "actions": []}, {"event": "timer", "every": 5, "actions": []}]}),
        )
        .unwrap();
    }

    #[test]
    fn a_hosts_list_limits_web_requests() {
        let mut s = Session::untitled();
        assert!(s.execute("stack.set", &json!({"hosts": ["https://x.com/"]})).is_err());
        s.execute("stack.set", &json!({"hosts": ["API.example.com"]})).unwrap();
        assert_eq!(s.stack().hosts, vec!["api.example.com".to_string()]);
        let err = s.execute("script.run", &json!({"code": "get url \"https://evil.org/x\""})).unwrap_err();
        assert!(err.to_string().contains("may only reach api.example.com, not evil.org"), "{err}");
        // A listed host gets as far as the host, which here (DenyAll) refuses network access.
        let err = s.execute("script.run", &json!({"code": "get url \"https://api.example.com/x\""})).unwrap_err();
        assert!(err.to_string().contains("network"), "{err}");
    }

    #[test]
    fn a_card_that_reopens_itself_is_stopped() {
        let mut s = Session::untitled();
        s.execute("card.new", &json!({})).unwrap();
        for i in 0..2 {
            let mut c = s.stack().cards[i].clone();
            c.logic.rules = serde_json::from_value(rule("openCard", vec![Action::GoToCard { target: CardRef::Next }])).unwrap();
            s.stack_mut().cards[i] = c;
        }
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        let err = s.execute("card.go", &json!({"to": "next"})).unwrap_err();
        assert!(err.to_string().contains("nested"), "{err}");
    }
}
