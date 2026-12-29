//! Signing in to web services: what File > Data sources shows of a source's request, the rows
//! where the person gives its keys and passwords, and the question a running stack asks for one it
//! lacks.
//!
//! What is typed here goes to [`hs_engine::Session::keep_secret`] and nowhere else: not into a
//! command, the stack, its undo steps or the Message Box. A field forgets it once it is kept.

use egui::{RichText, Ui};
use hs_engine::cmd::sign_in::{Need, missing};
use serde_json::{Value, json};

use crate::app::EditorApp;
use crate::components_ui::text_row;

/// What a source's part of the window asks for, done once the window is drawn.
#[derive(Default)]
pub(crate) struct Wishes {
    pub(crate) commands: Vec<(&'static str, Value)>,
    /// Secrets to keep: server, name, value.
    pub(crate) keep: Vec<(String, String, String)>,
    /// Secrets to remove from this computer: server, name.
    pub(crate) forget: Vec<(String, String)>,
    /// Sources to fetch now.
    pub(crate) refresh: Vec<String>,
}

/// A running stack's question for the secrets one source lacks.
pub(crate) struct Question {
    source: String,
    needs: Vec<Need>,
    typed: Vec<String>,
    /// The server would not have what it was sent.
    refused: bool,
    /// Why what was typed could not be kept.
    problem: String,
}

impl Question {
    fn new(source: &str, needs: Vec<Need>, refused: bool) -> Question {
        let typed = vec![String::new(); needs.len()];
        Question { source: source.to_string(), needs, typed, refused, problem: String::new() }
    }
}

fn set(name: &str, key: &str, value: Value) -> (&'static str, Value) {
    let mut params = json!({"name": name});
    params[key] = value;
    ("data.source.set", params)
}

/// The secrets of one source: whether this computer has each, with a box to give it and a button
/// to remove it.
pub(crate) fn secret_rows(ui: &mut Ui, needs: &[Value], muted: egui::Color32, warn: egui::Color32, wishes: &mut Wishes) {
    for need in needs {
        let (name, server) = (need["name"].as_str().unwrap_or_default(), need["server"].as_str().unwrap_or_default());
        let kept = need["kept"].as_bool().unwrap_or(false);
        ui.horizontal(|ui| {
            ui.label(RichText::new(name).small().strong()).on_hover_text(format!("{{{{{name}}}}} in this source is sent to {server} only"));
            let (word, colour) = if kept { ("kept", muted) } else { ("not given", warn) };
            ui.label(RichText::new(word).small().color(colour));
            let id = egui::Id::unique(("secret", server, name));
            let mut typed = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_default();
            let hint = if kept { "another one" } else { "type or paste it" };
            let r = ui.add(egui::TextEdit::singleline(&mut typed).password(true).hint_text(hint).desired_width(150.0));
            let entered = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let keep = ui.add_enabled(!typed.trim().is_empty(), egui::Button::new("Keep").small()).clicked();
            if keep || (entered && !typed.trim().is_empty()) {
                wishes.keep.push((server.to_string(), name.to_string(), std::mem::take(&mut typed)));
            }
            if typed.is_empty() {
                ui.data_mut(|d| d.remove::<String>(id));
            } else {
                ui.data_mut(|d| d.insert_temp(id, typed));
            }
            if kept && ui.small_button("Forget").on_hover_text("Remove it from this computer").clicked() {
                wishes.forget.push((server.to_string(), name.to_string()));
            }
        });
    }
}

/// How a source asks and signs in: its method and body, its way of signing in, its headers.
pub(crate) fn request_rows(ui: &mut Ui, source: &Value, muted: egui::Color32, wishes: &mut Wishes) {
    let name = source["name"].as_str().unwrap_or_default();
    // The name its first secret gets: the person sees and gives it, and need not write braces.
    let own = |what: &str| {
        let plain: String = name.to_lowercase().chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.')).take(50).collect();
        format!("{{{{{}}}}}", format!("{} {what}", plain.trim()).trim())
    };
    let sign_in = &source["signIn"];
    let kind = sign_in["kind"].as_str().unwrap_or("none");
    ui.horizontal(|ui| {
        ui.label(RichText::new("Sign in").small());
        let words = |k: &str| match k {
            "bearer" => "with a token",
            "basic" => "with a name and password",
            _ => "not needed",
        };
        egui::ComboBox::from_id_salt(("sign-in", name)).selected_text(words(kind)).show_ui(ui, |ui| {
            for k in ["none", "bearer", "basic"] {
                if ui.selectable_label(kind == k, words(k)).clicked() && kind != k {
                    let value = match k {
                        "bearer" => json!({"kind": k, "token": own("token")}),
                        "basic" => json!({"kind": k, "user": "", "password": own("password")}),
                        _ => Value::Null,
                    };
                    wishes.commands.push(set(name, "signIn", value));
                }
            }
        });
        ui.label(RichText::new("Ask with").small());
        let method = source["method"].as_str().unwrap_or("GET");
        egui::ComboBox::from_id_salt(("method", name)).selected_text(method).width(70.0).show_ui(ui, |ui| {
            for m in ["GET", "POST"] {
                if ui.selectable_label(method == m, m).clicked() && method != m {
                    wishes.commands.push(set(name, "method", json!(m)));
                }
            }
        });
    });
    if kind == "basic"
        && let Some(user) = text_row(
            ui,
            ("source-user", name),
            "Name",
            sign_in["user"].as_str().unwrap_or_default(),
            "the name you sign in with; it is saved in the stack",
            200.0,
        )
    {
        wishes.commands.push(set(name, "signIn", json!({"kind": "basic", "user": user, "password": sign_in["password"]})));
    }
    if source["method"] == "POST" {
        body_box(ui, name, source["body"].as_str().unwrap_or_default(), wishes);
    }
    header_rows(ui, source, &own("key"), wishes);
    ui.label(
        RichText::new("A key some services want in a header or the address goes there by name, like {{my key}}. The key itself is given below.")
            .small()
            .color(muted),
    );
}

fn body_box(ui: &mut Ui, name: &str, current: &str, wishes: &mut Wishes) {
    let id = egui::Id::unique(("source-body", name));
    let mut text = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| current.to_string());
    ui.label(RichText::new("Body").small());
    let r = ui.add(egui::TextEdit::multiline(&mut text).code_editor().desired_rows(3).desired_width(f32::INFINITY).hint_text("{\"query\": \"…\"}"));
    if r.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(id));
        if text != current {
            wishes.commands.push(set(name, "body", json!(text)));
        }
    } else if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
    }
}

fn header_rows(ui: &mut Ui, source: &Value, key: &str, wishes: &mut Wishes) {
    let name = source["name"].as_str().unwrap_or_default();
    let headers = source["headers"].as_array().cloned().unwrap_or_default();
    let mut changed = None;
    for (i, h) in headers.iter().enumerate() {
        ui.horizontal(|ui| {
            for (part, label, hint, width) in
                [("name", "Header", "its name, like X-API-Key", 120.0), ("value", "is", "its value; {{a name}} where a key goes", 170.0)]
            {
                if let Some(text) = text_row(ui, ("source-header", name, i, part), label, h[part].as_str().unwrap_or_default(), hint, width) {
                    let mut list = headers.clone();
                    list[i][part] = json!(text);
                    changed = Some(list);
                }
            }
            if ui.small_button("×").on_hover_text("Delete the header").clicked() {
                let mut list = headers.clone();
                list.remove(i);
                changed = Some(list);
            }
        });
    }
    ui.horizontal(|ui| {
        let named = |n: &str| headers.iter().any(|h| h["name"].as_str().is_some_and(|x| x.eq_ignore_ascii_case(n)));
        if !named("X-API-Key")
            && ui.small_button("+ Key in a header").on_hover_text("A header X-API-Key; change its name to the one the service wants").clicked()
        {
            let mut list = headers.clone();
            list.push(json!({"name": "X-API-Key", "value": key}));
            changed = Some(list);
        }
        if !named("X-Header") && ui.small_button("+ Header").clicked() {
            let mut list = headers.clone();
            list.push(json!({"name": "X-Header", "value": ""}));
            changed = Some(list);
        }
    });
    if let Some(list) = changed {
        wishes.commands.push(set(name, "headers", json!(list)));
    }
}

/// When a source failed: what was sent, and what came back.
pub(crate) fn exchange(ui: &mut Ui, name: &str, status: &Value, muted: egui::Color32) {
    let Some(sent) = status["sent"].as_str() else { return };
    egui::CollapsingHeader::new(RichText::new("What was sent, and what came back").small()).id_salt(("exchange", name)).default_open(true).show(
        ui,
        |ui| {
            ui.label(RichText::new(sent).small().monospace());
            ui.separator();
            match (status["reply"]["status"].as_u64(), status["reply"]["text"].as_str()) {
                (Some(code), Some(text)) => {
                    ui.label(RichText::new(format!("The server answered {code}:")).small().color(muted));
                    egui::ScrollArea::vertical().id_salt(("reply", name)).max_height(120.0).show(ui, |ui| {
                        let text = if text.trim().is_empty() { "(nothing)" } else { text };
                        ui.label(RichText::new(text).small().monospace());
                    });
                }
                _ => {
                    ui.label(RichText::new("Nothing came back.").small().color(muted));
                }
            }
        },
    );
}

impl EditorApp {
    /// Does what the window's secret rows asked for.
    pub(crate) fn keep_secrets(&mut self, wishes: &mut Wishes) {
        for (server, name, value) in std::mem::take(&mut wishes.keep) {
            match self.session.keep_secret(&server, &name, &value) {
                Ok(()) => {
                    self.status = format!("\u{201c}{name}\u{201d} is kept {}", self.session.secret_place());
                    self.fetch_again(&server);
                }
                Err(e) => self.status = e.to_string(),
            }
        }
        for (server, name) in std::mem::take(&mut wishes.forget) {
            match self.session.forget_secret(&server, &name) {
                Ok(()) => self.status = format!("\u{201c}{name}\u{201d} is no longer on this computer"),
                Err(e) => self.status = e.to_string(),
            }
        }
    }

    /// Asks for the sources of `server` again, now that it has been given a secret; those still
    /// lacking another one wait.
    fn fetch_again(&mut self, server: &str) {
        let names: Vec<String> = self
            .session
            .stack()
            .sources
            .iter()
            .filter(|d| !d.secrets().is_empty() && hs_runtime::secrets::origin(&d.url).as_deref() == Some(server))
            .map(|d| d.name.clone())
            .collect();
        for name in names {
            if missing(&mut self.session, &name).is_empty() {
                self.feeds.declined.remove(&name);
                self.feeds.asked.push(name);
            }
        }
    }

    /// Asks the person for what the source `name` lacks. `false` when there is nothing to ask, or
    /// the person said not now.
    pub(crate) fn ask_for_secrets(&mut self, name: &str) -> bool {
        if self.feeds.declined.contains(name) {
            return false;
        }
        let needs = missing(&mut self.session, name);
        if needs.is_empty() {
            return false;
        }
        if self.feeds.question.is_none() {
            self.feeds.question = Some(Question::new(name, needs, false));
        }
        true
    }

    /// Asks again for a source's secrets, when the server would not have them.
    pub(crate) fn ask_after_refusal(&mut self, name: &str) {
        if self.feeds.question.is_some() || self.feeds.declined.contains(name) {
            return;
        }
        let Some(src) = self.session.stack().sources.iter().find(|d| d.name == name).cloned() else { return };
        let needs = hs_engine::cmd::sign_in::needs(&mut self.session, &src);
        if !needs.is_empty() {
            self.feeds.question = Some(Question::new(name, needs, true));
        }
    }

    /// The question itself, over the running stack.
    pub(crate) fn secrets_question(&mut self, ctx: &egui::Context) {
        let Some(mut q) = self.feeds.question.take() else { return };
        let stack = self.session.stack().name.clone();
        let server = q.needs.first().map(|n| n.origin.clone()).unwrap_or_default();
        let place = self.session.secret_place();
        let (muted, warn) = (self.palette.text_muted, egui::Color32::from_rgb(0xE8, 0xA0, 0x50));
        let exposed = self.session.stack().sources.iter().find(|d| d.name == q.source).and_then(hs_engine::cmd::sign_in::exposed);
        let mut decided = None;
        egui::Modal::new(egui::Id::unique("secrets")).show(ctx, |ui| {
            ui.set_max_width(440.0);
            ui.heading(if q.refused { "The sign-in was refused" } else { "Sign in" });
            ui.label(if q.refused {
                format!("{server} did not accept what \u{201c}{stack}\u{201d} sent for \u{201c}{}\u{201d}. Give it again:", q.source)
            } else {
                format!("\u{201c}{stack}\u{201d} gets \u{201c}{}\u{201d} from {server}, which wants to know who is asking:", q.source)
            });
            ui.add_space(4.0);
            for (need, typed) in q.needs.iter().zip(&mut q.typed) {
                ui.horizontal(|ui| {
                    ui.label(&need.name);
                    ui.add(egui::TextEdit::singleline(typed).password(true).hint_text("type or paste it").desired_width(260.0));
                });
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "Kept {place}, and sent to {server} only. It is not saved in the stack: anyone you give the stack to is asked for their own."
                ))
                .small()
                .color(muted),
            );
            if let Some(why) = &exposed {
                ui.label(RichText::new(why).small().color(warn));
            }
            if !q.problem.is_empty() {
                ui.label(RichText::new(&q.problem).color(warn));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let all = q.typed.iter().all(|t| !t.trim().is_empty());
                let entered = all && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.add_enabled(all, egui::Button::new("Sign in")).clicked() || entered {
                    decided = Some(true);
                }
                if ui.button("Not now").clicked() {
                    decided = Some(false);
                }
            });
        });
        match decided {
            None => self.feeds.question = Some(q),
            Some(false) => {
                self.feeds.declined.insert(q.source.clone());
            }
            Some(true) => {
                for (need, typed) in q.needs.iter().zip(&q.typed) {
                    if let Err(e) = self.session.keep_secret(&need.origin, &need.name, typed) {
                        q.problem = format!("{}: {e}", need.name);
                        self.feeds.question = Some(q);
                        return;
                    }
                }
                self.fetch_again(&server);
            }
        }
    }

    /// The player has no File menu: a source that is not signed in, or that stopped, says so at the
    /// bottom right, with the button that puts it right.
    pub(crate) fn sources_notice(&mut self, ctx: &egui::Context) {
        if self.feeds.question.is_some() || !self.session.host.permissions().network {
            return;
        }
        let there = |n: &String| self.session.stack().sources.iter().any(|d| d.name == *n);
        let stopped: Vec<String> = self.session.sources.iter().filter(|(n, st)| st.stopped() && there(n)).map(|(n, _)| n.clone()).collect();
        let lacking: Vec<String> = self.feeds.declined.iter().filter(|n| there(n)).cloned().collect();
        if stopped.is_empty() && lacking.is_empty() {
            return;
        }
        let (mut sign_in, mut again) = (None, None);
        egui::Area::new(egui::Id::unique("sources-notice")).anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-8.0, -8.0)).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                for name in &lacking {
                    ui.horizontal(|ui| {
                        ui.label(format!("\u{201c}{name}\u{201d} is not signed in."));
                        if ui.button("Sign in…").clicked() {
                            sign_in = Some(name.clone());
                        }
                    });
                }
                for name in stopped.iter().filter(|n| !lacking.contains(n)) {
                    ui.horizontal(|ui| {
                        ui.label(format!("\u{201c}{name}\u{201d} could not be fetched, {} times in a row.", hs_engine::cmd::data::GIVE_UP));
                        if ui.button("Try again").clicked() {
                            again = Some(name.clone());
                        }
                    });
                }
            });
        });
        if let Some(name) = sign_in {
            self.feeds.declined.remove(&name);
            if !self.ask_for_secrets(&name) {
                self.ask_after_refusal(&name);
            }
        }
        if let Some(name) = again {
            if let Some(st) = self.session.sources.get_mut(&name) {
                st.failures = 0;
            }
            self.status.clear();
            self.feeds.asked.push(name);
        }
    }
}
