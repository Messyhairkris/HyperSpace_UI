//! What an action needs, shown under it once it is picked: which card, which object, what to say. What the
//! stack has can be picked from a list; what it does not have can be typed.

use egui::{Align, ComboBox, Id, Layout, RichText, TextEdit, Ui};
use hs_doc::{Action, CardRef, ObjectRef, Owner, WidgetId};
use hs_engine::Session;
use hs_engine::cmd::browse::object_named;
use hs_engine::cmd::check::messages;
use hs_engine::cmd::media::kind_of;
use hs_engine::cmd::switch::listed;
use hs_runtime::calls::Group;

use crate::formulas::properties;

/// The rule these are for.
pub(crate) struct Around<'a> {
    pub session: &'a Session,
    /// The object it belongs to; none for a card, a background or the stack.
    pub me: Option<WidgetId>,
}

/// The properties to offer for an object that is not on this card.
const ANY: [(&str, &str); 10] = [
    ("text", "Words"),
    ("label", "Words of a button"),
    ("checked", "Checked"),
    ("value", "Value"),
    ("visible", "Shown"),
    ("left", "From the left"),
    ("top", "From the top"),
    ("width", "Width"),
    ("height", "Height"),
    ("rotation", "Turned"),
];

impl Around<'_> {
    /// Whether it is the logic of a window.
    pub(crate) fn on_window(&self) -> bool {
        self.me.and_then(|id| self.session.stack().find_widget(id)).is_some_and(|(_, w)| w.is_window())
    }

    fn widget(&self, r: &ObjectRef) -> Option<WidgetId> {
        match r {
            ObjectRef::Me => self.me,
            ObjectRef::Widget { id } => Some(*id),
            ObjectRef::Named { name } => object_named(self.session, name),
        }
    }

    /// The names of what is on the card and its background; only tables, when `tables`.
    fn objects(&self, tables: bool) -> Vec<String> {
        let stack = self.session.stack();
        let background = stack.card(self.session.current).map(|c| c.background);
        let owners = [Some(Owner::Card(self.session.current)), background.map(Owner::Background)];
        let is_table = |id| stack.find_widget(id).is_some_and(|(_, w)| w.kind.holds_rows());
        let all = owners.into_iter().flatten().flat_map(|o| listed(stack, o)).filter(|l| !l.name.trim().is_empty());
        all.filter(|l| !tables || is_table(l.id)).map(|l| l.name).collect()
    }

    /// The windows of the card and its background.
    fn windows(&self) -> Vec<String> {
        self.session.stack().windows(self.session.current).into_iter().map(|(_, w)| w.name.clone()).filter(|n| !n.trim().is_empty()).collect()
    }

    fn media(&self, kind: &str) -> Vec<String> {
        self.session.file.media.keys().filter(|n| kind_of(n) == kind).cloned().collect()
    }

    fn sounds(&self) -> Vec<String> {
        let stem = |n: String| n.rsplit_once('.').map_or(n.clone(), |(stem, _)| stem.to_string());
        self.media("sound").into_iter().map(stem).chain(["beep".into(), "stop".into()]).collect()
    }
}

/// A row laid out from the right: a button first, then a field in whatever room is left. (A field
/// given a width that only just does not fit widens the panel a little on every frame.)
pub(crate) fn beside<R>(ui: &mut Ui, row: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), row).inner).inner
}

/// A list to choose from, in the room that is left: a long name is cut off, not the panel made wider.
pub(crate) fn dropdown(ui: &Ui, salt: impl std::hash::Hash + std::fmt::Debug, shown: impl Into<String>) -> ComboBox<'static> {
    ComboBox::from_id_salt(salt).selected_text(shown.into()).height(320.0).width(ui.available_width()).truncate()
}

/// A single-line field; `true` when editing it ended (commit then). The first that finds `keys` takes them.
pub(crate) fn text(ui: &mut Ui, label: &str, value: &mut String, hint: &str, keys: &mut bool) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
        let r = ui.add(TextEdit::singleline(value).hint_text(hint).desired_width(f32::INFINITY));
        if std::mem::take(keys) {
            r.request_focus();
        }
        r.lost_focus()
    })
    .inner
}

/// What can be asked about other programs, in words and as it is written in a condition.
fn questions(s: &Session) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = [
        ("a program is running", "isRunning(\"notepad.exe\")"),
        ("a program is not running", "not isRunning(\"notepad.exe\")"),
        ("a window is open", "windowOpen(\"Notepad\")"),
        ("a window is in front", "windowInFront(\"Notepad\")"),
    ]
    .map(|(words, code)| (words.to_string(), code.to_string()))
    .into();
    all.extend(s.stack().connections.iter().map(|c| (format!("{} is running", c.name), format!("isRunning(\"{}\")", c.name))));
    let own = hs_engine::calls::own(s).unwrap_or_default();
    all.extend(own.iter().map(|c| {
        let given = c.takes.iter().map(|t| format!("\"{t}\"")).collect::<Vec<_>>().join(", ");
        (c.name.clone(), format!("{}({given})", c.name))
    }));
    all
}

/// A condition; in a stack that works with this computer with what can be asked about other programs beside it.
pub(crate) fn condition(ui: &mut Ui, label: &str, value: &mut String, hint: &str, around: &Around<'_>, keys: &mut bool) -> bool {
    if !around.session.stack().works_with_computer {
        return text(ui, label, value, hint, keys);
    }
    let mut done = false;
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let list = |ui: &mut Ui| {
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for (words, code) in questions(around.session) {
                        if ui.button(words).on_hover_text(&code).clicked() {
                            let before = value.trim();
                            *value = if before.is_empty() { code } else { format!("{before} and {code}") };
                            done = true;
                            ui.close();
                        }
                    }
                });
            };
            ui.menu_button("Ask", list).response.on_hover_text("Ask about other programs and their windows");
            let r = ui.add(TextEdit::singleline(value).hint_text(hint).desired_width(ui.available_width()));
            if std::mem::take(keys) {
                r.request_focus();
            }
            done |= r.lost_focus();
        });
    });
    done
}

/// A call by its name, with a field for each thing it is given.
fn call(ui: &mut Ui, called: &mut String, give: &mut Vec<String>, around: &Around<'_>, keys: &mut bool) -> bool {
    let s = around.session;
    if !s.stack().works_with_computer && hs_runtime::calls::known(called).is_some() {
        ui.horizontal_wrapped(|ui| {
            ui.label("This stack plays inside HyperSpace, and sees no other programs.");
            if ui.small_button("Connections\u{2026}").on_hover_text("Where it can be made one that works with this computer").clicked() {
                ui.data_mut(|d| d.insert_temp(Id::unique(crate::connections::WANTED), true));
            }
        });
    }
    let all = || {
        let own = hs_engine::calls::own(s).unwrap_or_default().into_iter().map(|c| c.name);
        hs_runtime::calls::KNOWN.iter().map(|l| l.name.to_string()).chain(own).collect()
    };
    let mut here = called.is_empty() && std::mem::take(keys);
    let mut done = name(ui, &Asks { label: "call", hint: "its name", none: "", id: None }, called, &mut here, all);
    let known = hs_runtime::calls::known(called);
    let takes: Vec<(String, &str)> = match known {
        Some(l) => l.takes.iter().zip(l.such_as).map(|(t, such_as)| ((*t).to_string(), *such_as)).collect(),
        None => {
            let own = hs_engine::calls::own(s).unwrap_or_default().into_iter().find(|c| c.name.eq_ignore_ascii_case(called.trim()));
            own.map_or_else(|| give.iter().map(|_| ("with".to_string(), "")).collect(), |c| c.takes.into_iter().map(|t| (t, "")).collect())
        }
    };
    let mut values = give.clone();
    values.resize(takes.len(), String::new());
    let before = values.clone();
    for (n, ((what, such_as), value)) in takes.iter().zip(&mut values).enumerate() {
        if known.is_some_and(|l| l.name == "windowSnap") && n == 1 {
            done |= part_of_the_screen(ui, what, value);
            continue;
        }
        let hint = if such_as.is_empty() { "a value, or = formula".to_string() } else { format!("such as {such_as}, or = formula") };
        done |= text(ui, what, value, &hint, keys);
    }
    if done || values != before {
        *give = values;
    }
    let after = match known {
        Some(l) if l.group == Group::Windows => format!("{} = the result is true when it is done.", l.says),
        _ => "= the result is the answer.".to_string(),
    };
    ui.label(RichText::new(after).small().weak());
    done
}

/// Where `windowSnap` puts a window. Whatever is worked out as it runs is typed.
fn part_of_the_screen(ui: &mut Ui, label: &str, value: &mut String) -> bool {
    const PARTS: [&str; 9] = ["left", "right", "top", "bottom", "top left", "top right", "bottom left", "bottom right", "whole"];
    let mut done = false;
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let list = |ui: &mut Ui| {
                for part in PARTS {
                    if ui.selectable_label(value.trim() == part, part).clicked() {
                        *value = part.to_string();
                        done = true;
                        ui.close();
                    }
                }
            };
            ui.menu_button("Pick", list).response.on_hover_text("The parts of a screen");
            let r = ui.add(TextEdit::singleline(value).hint_text("such as left, or = formula").desired_width(ui.available_width()));
            done |= r.lost_focus();
        });
    });
    done
}

/// What a [`name`] field is: its label, what it says while it is empty, and what its list says when it is.
struct Asks<'a> {
    label: &'a str,
    hint: &'a str,
    none: &'a str,
    id: Option<Id>,
}

/// A name: typed, or picked from `all` there are, which is asked only when the list is open. `true` when to
/// commit.
fn name(ui: &mut Ui, asks: &Asks<'_>, value: &mut String, keys: &mut bool, all: impl FnOnce() -> Vec<String>) -> bool {
    let mut done = false;
    ui.horizontal(|ui| {
        if !asks.label.is_empty() {
            ui.label(asks.label);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let list = |ui: &mut Ui| {
                let all = all();
                if all.is_empty() {
                    ui.label(asks.none);
                }
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for n in all {
                        if ui.button(&n).clicked() {
                            *value = n;
                            done = true;
                            ui.close();
                        }
                    }
                });
            };
            ui.menu_button("Pick", list).response.on_hover_text("Pick from what this stack has");
            let mut field = TextEdit::singleline(value).hint_text(asks.hint).desired_width(ui.available_width());
            if let Some(id) = asks.id {
                field = field.id(id);
            }
            let r = ui.add(field);
            if std::mem::take(keys) {
                r.request_focus();
            }
            done |= r.lost_focus();
        });
    });
    done
}

/// A message's name, with the names the stack already uses to pick from; `true` when to commit.
pub(crate) fn message(ui: &mut Ui, id: Id, value: &mut String, s: &Session, keys: &mut bool) -> bool {
    let none = "No messages in this stack yet: type a name of your own.";
    name(ui, &Asks { label: "", hint: "a name, like Ball kicked", none, id: Some(id) }, value, keys, || messages(s.stack()))
}

/// An object as its field shows it, and back: `me`, `#12`, or its name.
fn shown(r: &ObjectRef) -> String {
    match r {
        ObjectRef::Me => "me".into(),
        ObjectRef::Named { name } => name.clone(),
        ObjectRef::Widget { id } => format!("#{}", id.0),
    }
}

fn meant(text: &str) -> Option<ObjectRef> {
    let text = text.trim();
    let id = text.strip_prefix('#').and_then(|n| n.parse().ok());
    Some(match (text, id) {
        ("", _) => return None,
        (_, Some(id)) => ObjectRef::Widget { id: WidgetId(id) },
        _ if text.eq_ignore_ascii_case("me") => ObjectRef::Me,
        _ => ObjectRef::Named { name: text.to_string() },
    })
}

/// Which object an action is about.
fn object(ui: &mut Ui, label: &str, r: &mut ObjectRef, around: &Around<'_>, keys: &mut bool) -> bool {
    let mut value = shown(r);
    let hint = if around.me.is_some() { "me, or an object's name" } else { "an object's name" };
    let mine = around.me.map(|_| "me".to_string());
    // What it is about is mostly right already; the keys are for what is still empty.
    let mut here = value.is_empty() && std::mem::take(keys);
    let done = name(ui, &Asks { label, hint, none: "There is nothing on this card yet.", id: None }, &mut value, &mut here, || {
        mine.into_iter().chain(around.objects(false)).collect()
    });
    if done {
        let nobody = if around.me.is_some() { ObjectRef::Me } else { ObjectRef::Named { name: String::new() } };
        *r = meant(&value).unwrap_or(nobody);
    }
    done
}

/// An object that may be left out.
fn perhaps(ui: &mut Ui, asks: &Asks<'_>, r: &mut Option<ObjectRef>, all: impl FnOnce() -> Vec<String>) -> bool {
    let mut value = r.as_ref().map(shown).unwrap_or_default();
    let done = name(ui, asks, &mut value, &mut false, all);
    if done {
        *r = meant(&value);
    }
    done
}

/// Which property of `of` to change, by its name in words.
fn property(ui: &mut Ui, salt: (usize, usize), of: &ObjectRef, prop: &mut String, around: &Around<'_>, keys: &mut bool) -> bool {
    let mut changed = false;
    let known = around.widget(of).map(|id| properties(around.session.stack(), id));
    let all = known.unwrap_or_else(|| ANY.iter().map(|(p, n)| ((*p).to_string(), (*n).to_string())).collect());
    let now = all.iter().find(|(p, _)| p.eq_ignore_ascii_case(prop)).map(|(_, words)| words.clone());
    ui.horizontal(|ui| {
        ui.label("set");
        let list = dropdown(ui, ("property", salt), now.as_deref().unwrap_or("another\u{2026}"));
        // Beside it, the name of one that is not in the list.
        let list = if now.is_some() { list } else { list.width(96.0) };
        list.show_ui(ui, |ui| {
            for (p, words) in &all {
                if ui.selectable_label(p.eq_ignore_ascii_case(prop), words).clicked() {
                    prop.clone_from(p);
                    changed = true;
                }
            }
            if ui.selectable_label(now.is_none(), "another\u{2026}").clicked() && now.is_some() {
                prop.clear();
                changed = true;
            }
        });
        if now.is_none() {
            let r = ui.add(TextEdit::singleline(prop).hint_text("its name").desired_width(f32::INFINITY));
            if prop.is_empty() && std::mem::take(keys) {
                r.request_focus();
            }
            changed |= r.lost_focus();
        }
    });
    changed
}

/// Which card to go to: next to this one, or one by its name.
fn card(ui: &mut Ui, salt: (usize, usize), r: &mut CardRef, s: &Session) -> bool {
    const NEAR: [(CardRef, &str); 4] = [(CardRef::Next, "next"), (CardRef::Previous, "previous"), (CardRef::First, "first"), (CardRef::Last, "last")];
    let mut changed = false;
    let cards = &s.stack().cards;
    let is = |r: &CardRef, c: &hs_doc::Card| match r {
        CardRef::Named { name } => c.name.eq_ignore_ascii_case(name),
        CardRef::Id { id } => c.id == *id,
        _ => false,
    };
    let there = cards.iter().find(|c| is(r, c));
    let label = match (NEAR.iter().find(|(n, _)| n == r), there, &*r) {
        (Some((_, word)), ..) => (*word).to_string(),
        (_, Some(c), _) => c.name.clone(),
        (.., CardRef::Named { name }) if name.trim().is_empty() => "pick one\u{2026}".into(),
        (.., CardRef::Named { name }) => format!("{name} (not there)"),
        (.., CardRef::Id { id }) => format!("#{} (not there)", id.0),
        _ => String::new(),
    };
    ui.horizontal(|ui| {
        ui.label("card");
        dropdown(ui, ("card-ref", salt), label).show_ui(ui, |ui| {
            for (near, word) in NEAR {
                if ui.selectable_label(*r == near, word).clicked() {
                    *r = near;
                    changed = true;
                }
            }
            ui.separator();
            for c in cards.iter().filter(|c| !c.name.trim().is_empty()) {
                if ui.selectable_label(is(r, c), &c.name).clicked() {
                    *r = CardRef::Named { name: c.name.clone() };
                    changed = true;
                }
            }
        });
    });
    changed
}

fn request(ui: &mut Ui, salt: (usize, usize), method: &mut String, url: &mut String, body: &mut String, keys: &mut bool) -> bool {
    let mut done = false;
    ui.horizontal(|ui| {
        ComboBox::from_id_salt(("method", salt)).selected_text(method.as_str()).width(70.0).show_ui(ui, |ui| {
            for m in ["GET", "POST", "PUT", "PATCH", "DELETE"] {
                if ui.selectable_label(method == m, m).clicked() {
                    *method = m.into();
                    done = true;
                }
            }
        });
        let r = ui.add(TextEdit::singleline(url).desired_width(f32::INFINITY));
        if std::mem::take(keys) {
            r.request_focus();
        }
        done |= r.lost_focus();
    });
    if method != "GET" && method != "DELETE" {
        done |= text(ui, "body", body, "what to send", keys);
    }
    done
}

/// A box for several lines of code.
fn code(ui: &mut Ui, code: &mut String, rows: usize, hint: &str, keys: &mut bool) -> bool {
    let r = ui.add(TextEdit::multiline(code).code_editor().desired_rows(rows).desired_width(f32::INFINITY).hint_text(hint));
    if std::mem::take(keys) {
        r.request_focus();
    }
    r.lost_focus()
}

/// The fields of one action; `true` when a change should be committed. With `keys`, the first that has something
/// to be typed takes them.
pub(crate) fn fields(ui: &mut Ui, salt: (usize, usize), a: &mut Action, around: &Around<'_>, keys: &mut bool) -> bool {
    let into = |ui: &mut Ui, r: &mut Option<ObjectRef>, tables: bool| {
        let none = if tables { "There is no table on this card yet." } else { "There is nothing on this card yet." };
        perhaps(ui, &Asks { label: "into", hint: "an object's name (optional)", none, id: None }, r, || around.objects(tables))
    };
    match a {
        Action::GoToCard { target } => card(ui, salt, target, around.session),
        Action::SetProperty { target, property: prop, value } => {
            let mut c = property(ui, salt, target, prop, around, keys);
            c |= object(ui, "of", target, around, keys);
            let hint = if prop == "checked" || prop == "visible" { "true or false" } else { "a value, or = the left of me + 10" };
            c | text(ui, "to", value, hint, keys)
        }
        Action::RunQuery { sql, into: to } => code(ui, sql, 2, "SELECT * FROM items", keys) | into(ui, to, true),
        Action::CopyFile { from, to } => text(ui, "from", from, "path", keys) | text(ui, "to", to, "path", keys),
        Action::ExtractArchive { archive, to } => {
            let asks = Asks { label: "archive", hint: "file.zip", none: "This stack carries no ZIP file (File > Media).", id: None };
            let inside = || around.media("archive").into_iter().map(|n| format!("media:{n}")).collect();
            name(ui, &asks, archive, keys, inside) | text(ui, "to", to, "folder", keys)
        }
        Action::HttpRequest { method, url, body, into: to } => request(ui, salt, method, url, body, keys) | into(ui, to, false),
        Action::SetVisible { target, visible } => {
            let mut c = false;
            ui.horizontal(|ui| {
                c |= ui.selectable_value(visible, true, "Show").changed();
                c |= ui.selectable_value(visible, false, "Hide").changed();
            });
            c | object(ui, "", target, around, keys)
        }
        Action::OpenWindow { window, toggle } => {
            let none = "No window on this card yet: draw a frame, and choose Pop-up, Dropdown or Side panel.";
            let mut value = shown(window);
            let mut here = value.is_empty() && std::mem::take(keys);
            let asks = Asks { label: "window", hint: "its name", none, id: None };
            let mut c = name(ui, &asks, &mut value, &mut here, || around.windows());
            if c {
                *window = meant(&value).unwrap_or(ObjectRef::Named { name: String::new() });
            }
            c |= ui.checkbox(toggle, "and close it when it is open").changed();
            c
        }
        Action::CloseWindow { window } => {
            let hint = "the one this is in, or the one in front";
            perhaps(ui, &Asks { label: "window", hint, none: "No window on this card yet.", id: None }, window, || around.windows())
        }
        Action::ShowMessage { text: said } => text(ui, "say", said, "what the box says, or = formula", keys),
        Action::Ask { question, given, into: to } => {
            let c =
                text(ui, "ask", question, "the question, or = formula", keys) | text(ui, "with", given, "what stands there already (optional)", keys);
            c | into(ui, to, false)
        }
        Action::SendMessage { message: name, to } => {
            let c = message(ui, ui.scope_id().with(("send-name", salt)), name, around.session, keys);
            let asks = Asks { label: "to", hint: "everyone here", none: "There is nothing on this card yet.", id: None };
            c | perhaps(ui, &asks, to, || around.objects(false))
        }
        Action::Wait { seconds } => text(ui, "seconds", seconds, "a number, or = formula", keys),
        Action::WaitUntil { condition: until } => condition(ui, "until", until, "score > 9", around, keys),
        Action::Call { call: called, give } => call(ui, called, give, around, keys),
        Action::PlaySound { media } => {
            let asks = Asks { label: "sound", hint: "one of the stack's sounds", none: "", id: None };
            name(ui, &asks, media, keys, || around.sounds())
        }
        Action::RefreshData { source } => {
            let none = "No data sources yet (File > Data sources).";
            let asks = Asks { label: "source", hint: "its name (empty: all of them)", none, id: None };
            let all = || around.session.stack().sources.iter().map(|s| s.name.clone()).collect();
            name(ui, &asks, source, keys, all)
        }
        Action::StartProgram { program: name, wait } => {
            let c = program(ui, name, around, keys);
            c | ui.checkbox(wait, "do the rest when it has ended").on_hover_text("Then = the result is what it said").changed()
        }
        Action::TellProgram { program: name, text: said } => program(ui, name, around, keys) | text(ui, "say", said, "a line, or = formula", keys),
        Action::StopProgram { program: name } => program(ui, name, around, keys),
        Action::Script { code: written } => code(ui, written, 3, "put 1 into field \"n\"", keys),
    }
}

/// One of the stack's connections, by name.
fn program(ui: &mut Ui, value: &mut String, around: &Around<'_>, keys: &mut bool) -> bool {
    let all = &around.session.stack().connections;
    if all.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label("This stack has no programs yet.");
            if ui.small_button("Connections\u{2026}").on_hover_text("Say which program it is, and what it is given").clicked() {
                ui.data_mut(|d| d.insert_temp(Id::unique(crate::connections::WANTED), true));
            }
        });
    }
    let asks = Asks { label: "program", hint: "the name of a connection", none: "No connections yet (File > Connections).", id: None };
    name(ui, &asks, value, keys, || all.iter().map(|c| c.name.clone()).collect())
}

/// Words under a rule, small.
pub(crate) fn aside(ui: &mut Ui, words: &str, colour: egui::Color32) {
    ui.label(RichText::new(words).small().color(colour));
}
