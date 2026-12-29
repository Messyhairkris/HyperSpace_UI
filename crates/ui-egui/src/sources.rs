//! Live data sources (`hs_engine::cmd::data`) in the editor and the player.
//!
//! When Browse mode starts every source is fetched, then each one with `every` again that many
//! seconds after; File > Data sources fetches one at once in either mode. A request runs on its
//! own thread (the engine checks the permission and the stack's hosts before it starts), so a
//! slow or silent server never stalls the app; its reply goes back through `data.receive`, which
//! fills the table and tells the card (`dataChanged`). One that fails five times in a row is left
//! alone until it is asked for, changed or signed in to, or Browse mode starts again. A source
//! that lacks a key asks the person for it (`crate::sign_in`).

use std::collections::{BTreeMap, BTreeSet};

use egui::{RichText, Ui};
use hs_engine::Mode;
use hs_engine::cmd::data::GIVE_UP;
use hs_engine::cmd::sign_in::exposed;
use hs_runtime::Capability;
use hs_runtime::host::{HttpJob, HttpResponse};
use serde_json::{Value, json};

use crate::app::EditorApp;
use crate::components_ui::text_row;
use crate::sign_in::{Question, Wishes, exchange, request_rows, secret_rows};

type Reply = Result<HttpResponse, String>;

/// The sources' timers and requests in flight, and the window's state.
#[derive(Default)]
pub(crate) struct Feeds {
    /// File > Data sources is open.
    pub(crate) open: bool,
    /// When each source is next due (egui time, in seconds); one missing here is due now.
    due: BTreeMap<String, f64>,
    /// Browse mode was on last frame: starting it fetches every source.
    browsing: bool,
    /// Sources to fetch now, whatever the mode (the window's Refresh buttons).
    pub(crate) asked: Vec<String>,
    /// Asking the person for what a source signs in with.
    pub(crate) question: Option<Question>,
    /// Sources the person would not sign in to for now: not asked about, nor fetched on a timer.
    pub(crate) declined: BTreeSet<String>,
    /// Requests running on their threads.
    #[cfg(not(target_arch = "wasm32"))]
    running: Vec<(String, std::sync::mpsc::Receiver<Reply>)>,
    /// Replies waiting to go into their tables.
    ready: Vec<(String, Reply)>,
    /// The window's new source: its name and address.
    new_name: String,
    new_url: String,
}

impl Feeds {
    /// Starts afresh for another stack. A reply still on its way belongs to the stack that asked:
    /// it must not fill this one's tables, though a source here may have the same name.
    pub(crate) fn another_stack(&mut self) {
        *self = Feeds { open: self.open, ..Feeds::default() };
    }

    fn is_running(&self, name: &str) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.running.iter().any(|(n, _)| n == name) {
            return true;
        }
        self.ready.iter().any(|(n, _)| n == name)
    }

    pub(crate) fn busy(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if !self.running.is_empty() {
            return true;
        }
        !self.ready.is_empty()
    }

    /// Runs `job` on a thread of its own.
    #[cfg(not(target_arch = "wasm32"))]
    fn start(&mut self, name: String, job: HttpJob) {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(job().map_err(|e| e.to_string()));
        });
        self.running.push((name, rx));
    }

    /// No threads in a browser: the job runs now (the web host refuses the network anyway).
    #[cfg(target_arch = "wasm32")]
    fn start(&mut self, name: String, job: HttpJob) {
        self.ready.push((name, job().map_err(|e| e.to_string())));
    }

    /// Moves finished requests to `ready`.
    fn collect(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        for (name, rx) in std::mem::take(&mut self.running) {
            match rx.try_recv() {
                Ok(reply) => self.ready.push((name, reply)),
                Err(std::sync::mpsc::TryRecvError::Empty) => self.running.push((name, rx)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.ready.push((name, Err("the request stopped without a reply".into()))),
            }
        }
    }
}

impl EditorApp {
    /// Each frame: starts the sources that are due, and files the replies that came back.
    pub(crate) fn feeds(&mut self, ctx: &egui::Context) {
        // Not while the person is still being asked whether the stack may use the network.
        if self.ask_permissions {
            return;
        }
        let now = ctx.input(|i| i.time);
        let browsing = self.session.mode == Mode::Browse;
        if browsing && !self.feeds.browsing {
            self.feeds.due.clear();
            self.feeds.declined.clear();
            self.session.retry_sources();
        }
        if !browsing {
            self.feeds.question = None;
        }
        self.feeds.browsing = browsing;
        let sources: Vec<(String, u32)> = self.session.stack().sources.iter().map(|d| (d.name.clone(), d.every)).collect();
        let mut start = std::mem::take(&mut self.feeds.asked);
        if browsing {
            for (name, _) in &sources {
                let status = self.session.sources.get(name);
                let left_alone = status.is_some_and(|st| st.stopped() || self.feeds.declined.contains(name));
                if !left_alone && self.feeds.due.get(name).is_none_or(|t| now >= *t) && !start.contains(name) {
                    start.push(name.clone());
                }
            }
        }
        for name in start {
            if self.feeds.is_running(&name) {
                continue;
            }
            if browsing && self.session.host.permissions().allows(Capability::Network) && self.ask_for_secrets(&name) {
                // It is fetched once the person has answered.
                self.feeds.asked.push(name);
                continue;
            }
            let every = sources.iter().find(|(n, _)| *n == name).map_or(0, |(_, e)| *e);
            self.feeds.due.insert(name.clone(), if every > 0 { now + f64::from(every) } else { f64::INFINITY });
            match hs_engine::cmd::data::source_job(&mut self.session, &name) {
                Ok((name, job)) => self.feeds.start(name, job),
                // Not allowed, or not an address: noted as the source's outcome, and said.
                Err(e) => self.feeds.ready.push((name, Err(e.reason()))),
            }
        }
        self.feeds.collect();
        for (name, reply) in std::mem::take(&mut self.feeds.ready) {
            let params = match reply {
                Ok(r) => json!({"name": name, "text": r.body, "status": r.status}),
                Err(e) => json!({"name": name, "error": e}),
            };
            self.run("data.receive", params);
            let status = self.session.sources.get(&name);
            let (refused, gave_up) = status.map_or((false, false), |st| (st.refused(), st.failures == GIVE_UP));
            if gave_up {
                self.status = format!("\u{201c}{name}\u{201d} failed {GIVE_UP} times in a row and is left alone for now. {}", self.status);
            }
            if browsing && refused {
                self.ask_after_refusal(&name);
            }
            // The player has a notice for these, with a button; its red line would only repeat it.
            let allowed = self.session.host.permissions().allows(Capability::Network);
            if self.player && allowed && (gave_up || self.feeds.declined.contains(&name)) {
                self.status.clear();
            }
        }
        // Frames keep coming while a timer runs or a reply is awaited.
        if (browsing && sources.iter().any(|(_, e)| *e > 0)) || self.feeds.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    /// Lets the sources that failed try again at once: what they lacked may be allowed now.
    pub(crate) fn retry_failed(&mut self) {
        let failed: Vec<String> = self.session.sources.iter().filter(|(_, st)| st.outcome.is_err()).map(|(n, _)| n.clone()).collect();
        for name in failed {
            self.feeds.due.remove(&name);
        }
    }

    /// File > Data sources: each source's address, table, path and timer, how it signs in, how its
    /// last refresh went, and a way to add one.
    pub(crate) fn sources_window(&mut self, ctx: &egui::Context) {
        if !self.feeds.open {
            return;
        }
        let mut open = true;
        let list = self.session.execute("data.source.list", &Value::Null).ok().and_then(|v| v["sources"].as_array().cloned()).unwrap_or_default();
        let open_way: Vec<Option<String>> = self.session.stack().sources.iter().map(exposed).collect();
        let place = self.session.secret_place();
        let network = self.session.host.permissions().allows(Capability::Network);
        let look = Look { muted: self.palette.text_muted, warn: egui::Color32::from_rgb(0xE8, 0xA0, 0x50) };
        let mut wishes = Wishes::default();
        let mut add = false;
        let height = ctx.content_rect().height() - 220.0;
        egui::Window::new("Data sources").open(&mut open).collapsible(false).default_width(470.0).show(ctx, |ui| {
            if !network {
                ui.label(RichText::new("This stack may not use the network yet: allow it in File > Permissions….").color(look.warn));
            }
            if list.is_empty() {
                ui.label(RichText::new("None yet. A data source is a web address answering JSON or CSV; its rows fill a table.").color(look.muted));
            }
            egui::ScrollArea::vertical().max_height(height.max(200.0)).show(ui, |ui| {
                for (s, exposed) in list.iter().zip(&open_way) {
                    ui.group(|ui| source_group(ui, s, exposed.as_deref(), look, &mut wishes));
                }
            });
            if list.iter().any(|s| s["needs"].as_array().is_some_and(|n| !n.is_empty())) {
                let words = format!("Keys and passwords are kept {place}, each for one server. They are never in the stack, so whoever you give it to is asked for their own.");
                ui.label(RichText::new(words).small().color(look.muted));
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.feeds.new_name).hint_text("name").desired_width(90.0));
                ui.add(egui::TextEdit::singleline(&mut self.feeds.new_url).hint_text("https://…").desired_width(250.0));
                add = ui.button("Add").clicked();
            });
            ui.label(
                RichText::new(
                    "Each refresh fills the table afresh and sends dataChanged to the card in Browse mode: \
                     a rule on dataChanged that runs SQL SELECT * FROM the table into a table object shows it live. \
                     The first time one fails the card gets error, so a rule on error can say so.",
                )
                .small()
                .color(look.muted),
            );
        });
        for (id, params) in std::mem::take(&mut wishes.commands) {
            self.run(id, params);
        }
        self.keep_secrets(&mut wishes);
        self.feeds.asked.extend(wishes.refresh);
        if add {
            let (name, url) = (self.feeds.new_name.trim().to_string(), self.feeds.new_url.trim().to_string());
            if self.run("data.source.set", json!({"name": name, "url": url})).is_some() {
                self.feeds.new_name.clear();
                self.feeds.new_url.clear();
                self.feeds.asked.push(name);
            }
        }
        self.feeds.open = open;
    }
}

#[derive(Clone, Copy)]
struct Look {
    muted: egui::Color32,
    warn: egui::Color32,
}

/// One source in the window.
fn source_group(ui: &mut Ui, s: &Value, exposed: Option<&str>, look: Look, wishes: &mut Wishes) {
    let name = s["name"].as_str().unwrap_or_default().to_string();
    ui.horizontal(|ui| {
        ui.label(RichText::new(&name).strong());
        if ui.small_button("Refresh now").on_hover_text("Fetch it now, in the background").clicked() {
            wishes.refresh.push(name.clone());
        }
        if ui.small_button("×").on_hover_text("Delete the source; its table stays").clicked() {
            wishes.commands.push(("data.source.delete", json!({"name": name})));
        }
    });
    for (key, label, hint) in [
        ("url", "Address", "https://… answering JSON or CSV"),
        ("table", "Table", "the table its rows fill"),
        ("path", "Rows at", "in a JSON reply, like data.items; empty: the reply"),
    ] {
        let current = s[key].as_str().unwrap_or_default();
        if let Some(text) = text_row(ui, ("source", name.as_str(), key), label, current, hint, 360.0) {
            wishes.commands.push(("data.source.set", json!({"name": name, key: text})));
        }
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("Every").small());
        let mut every = s["every"].as_u64().unwrap_or(0);
        let r = ui.add(egui::DragValue::new(&mut every).range(0..=86_400).suffix(" s"));
        if (r.changed() && !r.dragged()) || r.drag_stopped() {
            wishes.commands.push(("data.source.set", json!({"name": name, "every": every})));
        }
        ui.label(RichText::new("0: when Browse mode starts, and when asked").small().color(look.muted));
    });
    let needs = s["needs"].as_array().cloned().unwrap_or_default();
    let special = !needs.is_empty() || s["method"] == "POST" || s["headers"].as_array().is_some_and(|h| !h.is_empty());
    egui::CollapsingHeader::new(RichText::new("Signing in, headers and body").small())
        .id_salt(("request", name.as_str()))
        .default_open(special)
        .show(ui, |ui| request_rows(ui, s, look.muted, wishes));
    secret_rows(ui, &needs, look.muted, look.warn, wishes);
    if let Some(why) = exposed {
        ui.label(RichText::new(why).small().color(look.warn));
    }
    ui.label(outcome(&s["status"], look));
    exchange(ui, &name, &s["status"], look.muted);
}

/// How a source's last refresh went, in a line.
fn outcome(st: &Value, look: Look) -> RichText {
    let clock = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let ago = st["at"].as_f64().map(|t| format!("{} s ago", (clock - t).max(0.0).round()));
    match (ago, st["rows"].as_u64(), st["error"].as_str()) {
        (Some(ago), Some(rows), _) => RichText::new(format!("Refreshed {ago}: {rows} rows")).small().color(look.muted),
        (Some(_), _, Some(e)) if st["stopped"] == true => {
            RichText::new(format!("Left alone after failing {} times in a row: {e}. Refresh now tries again.", st["failures"]))
                .small()
                .color(look.warn)
        }
        (Some(ago), _, Some(e)) => RichText::new(format!("Failed {ago}: {e}")).small().color(look.warn),
        _ => RichText::new("Not fetched yet").small().color(look.muted),
    }
}

#[cfg(test)]
mod tests {
    use hs_doc::Value;
    use hs_runtime::host::{HttpJob, HttpRequest, HttpResponse, Rows};
    use hs_runtime::{Host, HostError, Permissions};
    use serde_json::json;

    use crate::EditorApp;

    const API: &str = "https://api.example.com";

    type Did<T> = Result<T, HostError>;

    /// Allowed the network, though nothing ever answers.
    struct Silent;

    impl Host for Silent {
        fn permissions(&self) -> Permissions {
            Permissions { network: true, ..Permissions::SAFE }
        }
        fn read_text(&mut self, _: &str) -> Did<String> {
            Err(HostError::Unsupported("files"))
        }
        fn write_text(&mut self, _: &str, _: &str) -> Did<()> {
            Err(HostError::Unsupported("files"))
        }
        fn copy_file(&mut self, _: &str, _: &str) -> Did<()> {
            Err(HostError::Unsupported("files"))
        }
        fn extract_archive(&mut self, _: &str, _: &str) -> Did<u64> {
            Err(HostError::Unsupported("files"))
        }
        fn query(&mut self, _: &str, _: &[Value]) -> Did<Rows> {
            Ok(Rows::default())
        }
        fn http(&mut self, _: &str, _: &str, _: &str) -> Did<HttpResponse> {
            Err(HostError::Failed("no reply".into()))
        }
        fn http_job(&mut self, _: HttpRequest) -> Did<HttpJob> {
            Err(HostError::Failed("no reply".into()))
        }
        fn play_sound(&mut self, _: &str) -> Did<()> {
            Ok(())
        }
    }

    /// An editor allowed the network, with a source that signs in, in Browse mode.
    fn app(every: u32) -> (egui::Context, EditorApp) {
        let ctx = egui::Context::default();
        let mut s = hs_engine::Session::untitled();
        s.set_host_factory(|_, _, _| Box::new(Silent));
        let source = json!({"name": "W", "url": "https://api.example.com/now", "every": every, "signIn": {"kind": "bearer", "token": "{{k}}"}});
        s.execute("data.source.set", &source).unwrap();
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        let mut app = EditorApp::new(&ctx, s);
        app.ask_permissions = false;
        (ctx, app)
    }

    fn at(ctx: &egui::Context, app: &mut EditorApp, time: f64) {
        let input = egui::RawInput { time: Some(time), ..egui::RawInput::default() };
        let mut out = ctx.run_ui(input, |ui| app.feeds(ui.ctx()));
        out.textures_delta.clear();
    }

    fn failures(app: &EditorApp) -> Option<u32> {
        app.session.sources.get("W").map(|st| st.failures)
    }

    #[test]
    fn nothing_is_fetched_while_the_person_is_being_asked() {
        let (ctx, mut app) = app(0);
        app.ask_permissions = true;
        at(&ctx, &mut app, 0.0);
        assert!(app.feeds.question.is_none() && failures(&app).is_none(), "the permission comes first");
        app.ask_permissions = false;
        at(&ctx, &mut app, 1.0);
        assert!(app.feeds.question.is_some(), "then the key");
        at(&ctx, &mut app, 2.0);
        assert!(failures(&app).is_none(), "no request without it");
        // Not now: it fails once, says why, and is left alone, timer or not.
        app.feeds.question = None;
        app.feeds.declined.insert("W".into());
        at(&ctx, &mut app, 3.0);
        at(&ctx, &mut app, 4.0);
        assert_eq!(failures(&app), Some(1));
        assert!(app.status.contains("\u{201c}k\u{201d}"), "{}", app.status);
        assert!(app.feeds.question.is_none());
        // Back to Edit mode and into Browse again, it is asked for again.
        app.session.execute("mode.set", &json!({"mode": "edit"})).unwrap();
        at(&ctx, &mut app, 5.0);
        app.session.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        at(&ctx, &mut app, 6.0);
        assert!(app.feeds.question.is_some());
    }

    #[test]
    fn a_refused_key_is_asked_for_again_and_five_failures_stop_the_timer() {
        let (ctx, mut app) = app(1);
        app.session.keep_secret(API, "k", "wrong").unwrap();
        at(&ctx, &mut app, 0.0);
        assert!(app.feeds.question.is_none(), "it has a key");
        assert_eq!(app.status, "refused: data source \"W\": no reply");
        app.feeds.ready.push(("W".into(), Ok(HttpResponse { status: 401, body: "who?".into() })));
        app.feeds.due.insert("W".into(), 1e9);
        at(&ctx, &mut app, 1.0);
        assert!(app.feeds.question.is_some(), "the server would not have it");
        app.feeds.question = None;
        app.session.retry_sources();
        for n in 1..=5 {
            app.feeds.ready.push(("W".into(), Err("no reply".into())));
            at(&ctx, &mut app, f64::from(n) + 1.0);
            assert_eq!(failures(&app), Some(n as u32));
        }
        assert!(app.status.contains("5 times in a row"), "{}", app.status);
        app.feeds.due.clear();
        at(&ctx, &mut app, 60.0);
        assert_eq!(failures(&app), Some(5), "left alone, though due");
        app.feeds.asked.push("W".into());
        at(&ctx, &mut app, 61.0);
        assert_eq!(failures(&app), Some(6), "asked for, it is tried");
    }
}
