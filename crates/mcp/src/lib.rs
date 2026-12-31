//! L6: the stdio MCP server, so agents can inspect and build stacks alongside the user.
//!
//! The protocol is craft-mcp-server's (JSON-RPC over newline-delimited stdio, shared by the Craft
//! apps). The tools are thin: `list_commands` and `run_command` reach every engine command, so a
//! new command is available to agents the moment it is registered, and `get_stack` returns the
//! document. Each `run_command` is one undo step, exactly as if the user had done it.

use craft_mcp_server::{Effect, Info, Server, Tools, image_result, object, string, text_result, tool};
use hs_engine::{Session, Show, all_commands};
use serde_json::{Value, json};

/// Who the server says it is.
pub const INFO: Info = Info { name: "hyperspace", title: "HyperSpace stacks", version: env!("CARGO_PKG_VERSION"), max_line: 8 << 20 };

/// The commands a read-only server runs: they look, never change anything.
pub const READS: &[&str] = hs_engine::cmd::LOOKS;

/// The MCP tools over one editing session.
pub struct StackTools {
    pub session: Session,
    /// Only [`READS`] run (`stack-cli mcp --read-only`).
    pub read_only: bool,
}

impl StackTools {
    /// Tools over `session`, which from now on counts as driven by an agent: rules written
    /// through it wait for the person's approval.
    pub fn new(mut session: Session) -> StackTools {
        session.set_agent(true);
        StackTools { session, read_only: false }
    }

    /// Tools that can look at `session` but change nothing.
    pub fn read_only(session: Session) -> StackTools {
        StackTools { read_only: true, ..StackTools::new(session) }
    }

    fn run(&mut self, args: &Value) -> Value {
        let Some(id) = args.get("id").and_then(Value::as_str) else { return text_result("`id` is required", true) };
        if self.read_only && !READS.contains(&id) {
            return text_result(format!("this server is read-only (stack-cli mcp --read-only): it runs only {}", READS.join(", ")), true);
        }
        // Optimistic concurrency: an agent that read the stack at one revision does not change it
        // unknowingly at another.
        if let Some(expected) = args.get("expectRevision").and_then(Value::as_u64)
            && expected != self.session.revision()
        {
            return text_result(
                format!(
                    "the stack has changed since revision {expected} (it is at {} now): call get_stack and decide again",
                    self.session.revision()
                ),
                true,
            );
        }
        let params = args.get("params").cloned().unwrap_or(Value::Null);
        match self.session.execute_written(id, &params) {
            Ok(v) => text_result(json!({"result": v, "revision": self.session.revision()}).to_string(), false),
            Err(e) => text_result(e.to_string(), true),
        }
    }

    /// A card as it is now, as a picture.
    fn see_card(&self, args: &Value) -> Value {
        let stack = self.session.stack();
        let card = match &args["card"] {
            Value::Null => Some(self.session.current),
            Value::Number(n) => n.as_u64().map(hs_doc::CardId),
            v => v.as_str().and_then(|n| stack.cards.iter().find(|c| c.name.eq_ignore_ascii_case(n.trim()))).map(|c| c.id),
        };
        let Some(card) = card.and_then(|c| stack.card(c)) else {
            let all: Vec<String> = stack.cards.iter().map(|c| format!("\u{201c}{}\u{201d}", c.name)).collect();
            return text_result(format!("there is no such card; there are {}", all.join(", ")), true);
        };
        let size = args["size"].as_f64().unwrap_or(1000.0);
        let (show, state) = match &args["window"] {
            Value::Null => (Show::Card(card.id), "as it is now".to_string()),
            v => match hs_engine::cmd::windows::named(stack, card.id, v) {
                Ok(id) => (Show::Window(card.id, id), format!("with its window {v} open")),
                Err(e) => return text_result(e.to_string(), true),
            },
        };
        match self.session.painter.and_then(|paint| paint(&self.session, show, size)) {
            Some(png) => image_result(&png, "image/png", format!("The card \u{201c}{}\u{201d} (id {}), {state}", card.name, card.id.0)),
            None => text_result("nothing here can draw a card", true),
        }
    }
}

impl Tools for StackTools {
    fn instructions(&self) -> String {
        "HyperSpace builds HyperCard-style apps: a stack of cards on shared backgrounds, holding widgets \
         with attached logic. Call list_commands for every command and its parameters, then run_command \
         to make changes (each is one undo step). see_card shows you a card as a picture: look at each one you made \
         or changed, and put right what overlaps, is cut off or cannot be read. get_stack returns the whole document as JSON with its \
         revision; pass expectRevision to run_command so a change is refused if the stack moved on. Save \
         with run_command {id: \"file.save\", params: {path}}: it is refused if the person (or anyone) \
         saved that file since you opened it - say so rather than forcing it. Before a large change to a \
         stack that has a file, version.keep {name, note} keeps it as it is, for the person to go back to; \
         version.compare shows what is different from one. \
         Components and tokens shared between stacks come from a library, another stack: library.list \
         says which this one uses and whether any has news, library.compare what is different, part by \
         part, and library.import takes it, leaving alone (and naming in `left`) what was changed here \
         too; only ask for such a part by name when the person wants the library's in its place. \
         Plain-English rules: logic.english {sentence} turns a sentence in a small fixed grammar into a \
         rule offline (\"When the Next button is clicked, go to the next card\"). People also describe \
         behaviour beyond it in a sentence on a Logic Card; run_command \
         {id: \"logic.pending\"} lists every rule still waiting for actions, with its object and index. Turn \
         each into an event, an optional `condition` (a script expression such as field \"Name\" is not \
         empty, or a formula starting with =) and action blocks (goToCard, setProperty, setVisible, \
         openWindow {window, toggle?}, closeWindow {window?}, showMessage, ask {question, given?, into?}, sendMessage {message, to?}, wait {seconds}, runQuery, refreshData, startProgram {program, wait?}, tellProgram {program, text}, stopProgram {program}, copyFile, \
         extractArchive, httpRequest, playSound, script) and write the \
         object's whole rule list back with logic.set \
         {target, rules}, keeping the sentence in `english`. Events: mouseUp, mouseDown, change, \
         keyDown and keyUp (with `key`: Space, Left, A; none for any), shortcut (with `key`: Ctrl+Alt+H; heard in any program, in a stack that works with this computer), timer (with `every`, in \
         seconds), openCard, closeCard, openWindow and closeWindow (of a window), startUp, dataChanged, programSaid and programDone (with `key`: only this connection; `= the result` is what it said), error, tick, or a message name of the stack's \
         own (\"Ball kicked\") that a sendMessage block sends to everyone on the card, or to one \
         object; stack.check reports one that nothing hears or sends. `error` goes to the object whose \
         logic failed in Browse mode, then up to its card, background and stack, after the failed rule is \
         put back: a rule for it can say `= the errorMessage` and `= the errorPlace`, so an app says in its \
         own words what went wrong. data.look {path} says what is in an Excel, OpenDocument, CSV or JSON file, and data.take takes it \
         into the stack's database; data.show puts it on the card as a table or a chart, and rows.make makes a card, a \
         picture or a PDF page for each row of a card with places like {{Name}}. To try keys and time without \
         a person, go to Browse mode and run browse.key {key}, browse.shortcut {shortcut} and browse.clock {dt}; a script or rule that asks \
         something waits until browse.reply {text} answers; watch.add keeps a \
         value in sight on the card for the person, and watch.list reads them all. logic.try \
         {target, rule, action?} or {target, handler} runs one rule, action or script handler now, also in \
         Edit mode, as one undo step (edit.undo puts the stack back; `outside` in its result names what \
         undo cannot); it refuses a proposal. A data source that signs in (data.source.set signIn, \
         headers) names its key in double braces, {{weather key}}: you can neither read nor give a key, \
         so never ask the person to tell you one; they give it in File > Data sources, where it stays on \
         their computer. A stack that works with this computer (stack.info worksWithComputer; only the person \
         can make it one) can start programs: connection.set names one and what it is given, with places like \
         {{Folder}} for what an object holds. You can start none yourself: the person is asked for each, \
         and sees the command as you wrote it, so keep it plain and say why it is needed. Every rule you add or change arrives switched \
         off as a proposal (`proposed` true): the person reads its blocks and switches it on, so tell them \
         what you proposed and where. Scripts are \
         HyperTalk-style (on mouseUp ... end mouseUp); script.run runs statements to try things. \
         logic.list says where the logic of a card is and whether it runs; the person can switch off \
         an object or a card (`off`), and only they switch it on again, so do not work round it. A copy \
         of a component has the component's logic: change it on the main. plan.get {all: true} \
         reads what the person wrote about each card and object, in plain words: what it is for and what \
         should happen. Read it before you design or write rules, follow it, and say where the stack \
         does something else; plan.set fills in what is empty. plan.asked reads what the person asks of \
         you (look the plan over, fill in what is missing, make the design, build it, do what the notes say that they \
         pinned to the cards), with the whole \
         request in words. Do not do it with commands of your own: answer with plan.answer, in parts the \
         person takes or leaves one by one. note.list reads the notes; ticking one off is the person's. You \
         cannot change a stack's permissions: only the person can."
            .into()
    }

    fn list(&mut self) -> Vec<Value> {
        vec![
            tool(
                "list_commands",
                "List commands",
                "Every engine command: id, label, parameter documentation, and whether it is an undo step.",
                object(json!({}), &[]),
                Effect::ReadOnly,
            ),
            tool(
                "run_command",
                "Run a command",
                "Runs one engine command by id with a JSON object of parameters; returns {result, revision}. With \
                 expectRevision (from get_stack or the last result) it is refused if the stack changed since.",
                object(
                    json!({
                        "id": string("Command id, e.g. card.new"),
                        "params": {"type": "object", "description": "The command's parameters"},
                        "expectRevision": {"type": "integer", "description": "Refuse unless the stack is still at this revision"}
                    }),
                    &["id"],
                ),
                if self.read_only { Effect::ReadOnly } else { Effect::Files },
            ),
            tool(
                "get_stack",
                "Get the stack",
                "The open stack document (stack.json), the current card id and the revision.",
                object(json!({}), &[]),
                Effect::ReadOnly,
            ),
            tool(
                "see_card",
                "See a card",
                "A picture of a card as it is now, in its own fonts and colours: look at what you made before you say it is done. In Browse mode \
                 it shows what a person would see at that moment.",
                object(
                    json!({
                        "card": {"description": "Its name or id; without it the current card"},
                        "window": {"description": "The name or id of one of its windows, to see it open"},
                        "size": {"type": "number", "description": "The longer side in pixels, default 1000"}
                    }),
                    &[],
                ),
                Effect::ReadOnly,
            ),
        ]
    }

    fn call(&mut self, name: &str, args: &Value) -> Value {
        match name {
            "list_commands" => {
                let list: Vec<Value> =
                    all_commands().iter().map(|c| json!({"id": c.id, "label": c.label, "params": c.params, "undoable": c.history})).collect();
                text_result(Value::Array(list).to_string(), false)
            }
            "run_command" => self.run(args),
            "see_card" => self.see_card(args),
            "get_stack" => match serde_json::to_value(self.session.stack()) {
                Ok(stack) => text_result(
                    json!({"currentCard": self.session.current.0, "revision": self.session.revision(), "stack": stack}).to_string(),
                    false,
                ),
                Err(e) => text_result(e.to_string(), true),
            },
            other => text_result(format!("unknown tool `{other}`"), true),
        }
    }
}

/// Serves MCP over stdin/stdout until stdin closes; `read_only` runs only [`READS`].
pub fn serve_stdio(session: Session, read_only: bool) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let tools = if read_only { StackTools::read_only(session) } else { StackTools::new(session) };
    Server::new(INFO, tools).serve(stdin.lock(), stdout.lock())
}

#[cfg(test)]
mod tests {
    use craft_mcp_server::Tools;
    use hs_engine::Session;
    use serde_json::json;

    use super::StackTools;

    fn text(v: &serde_json::Value) -> String {
        v["content"][0]["text"].as_str().unwrap_or_default().to_string()
    }

    #[test]
    fn tools_reach_the_engine() {
        let mut t = StackTools::new(Session::untitled());
        assert_eq!(t.list().len(), 4);
        let added = t.call("run_command", &json!({"id": "widget.add", "params": {"kind": "button"}}));
        assert_ne!(added["isError"], json!(true));
        assert!(text(&added).contains("\"id\""));
        let stack: serde_json::Value = serde_json::from_str(&text(&t.call("get_stack", &json!({})))).unwrap();
        assert_eq!(stack["stack"]["cards"][0]["widgets"][0]["kind"], json!("button"));
        assert_eq!(t.call("run_command", &json!({"id": "nope"}))["isError"], json!(true));
        assert!(text(&t.call("list_commands", &json!({}))).contains("card.new"));
    }

    #[test]
    fn an_agent_sees_a_card() {
        let mut session = Session::untitled();
        session.painter = Some(|_, show, _| Some(format!("{show:?}").into_bytes()));
        let name = session.stack().cards[0].name.clone();
        let mut t = StackTools::read_only(session);
        for args in [json!({}), json!({"card": name}), json!({"card": t.session.current.0, "size": 300})] {
            let seen = t.call("see_card", &args);
            assert_eq!((&seen["content"][0]["type"], &seen["content"][0]["mimeType"]), (&json!("image"), &json!("image/png")), "{seen}");
        }
        assert!(text(&t.call("see_card", &json!({"card": "Nowhere"}))).contains(&name));
    }

    #[test]
    fn read_only_servers_look_and_revisions_guard_changes() {
        let mut ro = StackTools::read_only(Session::untitled());
        let refused = ro.call("run_command", &json!({"id": "card.new"}));
        assert_eq!(refused["isError"], json!(true));
        assert!(text(&refused).contains("read-only"));
        assert_ne!(ro.call("run_command", &json!({"id": "stack.check"}))["isError"], json!(true));
        assert_eq!(ro.session.stack().cards.len(), 1);

        let mut t = StackTools::new(Session::untitled());
        let got: serde_json::Value = serde_json::from_str(&text(&t.call("get_stack", &json!({})))).unwrap();
        let rev = got["revision"].as_u64().unwrap();
        let ok = t.call("run_command", &json!({"id": "card.new", "expectRevision": rev}));
        assert_ne!(ok["isError"], json!(true), "{}", text(&ok));
        // The same stale revision again: the stack has moved on.
        let stale = t.call("run_command", &json!({"id": "card.new", "expectRevision": rev}));
        assert_eq!(stale["isError"], json!(true));
        assert!(text(&stale).contains("has changed since revision"));
        assert_eq!(t.session.stack().cards.len(), 2);
    }

    #[test]
    fn rules_from_an_agent_arrive_switched_off() {
        let mut t = StackTools::new(Session::untitled());
        let rule = json!([{"event": "mouseUp", "english": "When clicked, beep", "actions": [{"do": "playSound", "media": "beep"}]}]);
        let r = t.call("run_command", &json!({"id": "logic.set", "params": {"target": "card", "rules": rule}}));
        assert_ne!(r["isError"], json!(true), "{}", text(&r));
        let got = &t.session.stack().cards[0].logic.rules[0];
        assert!(got.proposed && !got.enabled);
    }
}
