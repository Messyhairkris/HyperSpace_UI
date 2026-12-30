//! Asking an agent about the plan: the request, how it gets to an agent and its answer back, and the answer read
//! part by part. Nothing in it is done before the person takes the part it is in (`hs_engine::asks`).
//!
//! The answer is another program's to write. While one is waited for, the folder beside the stack is looked at
//! every two seconds.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use egui::{Color32, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
use hs_doc::ask::{Answer, Ask, Fate, Part, Wish};
use hs_engine::asks::{self, Preview};
use hs_engine::brief::brief;
use hs_engine::told::{Layer, Line};
use hs_render::DrawCmd;
use serde_json::json;

use crate::app::EditorApp;
use crate::notes::numbered;
use crate::paint::{self, View};
use crate::theme::Palette;

/// How often the folder is looked at.
const EVERY: Duration = Duration::from_secs(2);
/// How wide the window is, and the most a card in it takes up.
const WIDE: f32 = 520.0;
const PICTURE: egui::Vec2 = vec2(300.0, 230.0);

/// A file's modified time and length.
type Stamp = (Option<SystemTime>, u64);

/// A part as it would be if it were taken.
struct Seen {
    preview: Preview,
    /// The card then, when its design changes.
    card: Option<Vec<DrawCmd>>,
    /// The titles of the parts to take first.
    first: Vec<String>,
}

/// The parts of an answer in their order: none for one that does not wait, why for one that does not fit.
type Parts = Vec<Option<Result<Seen, String>>>;

#[derive(Default)]
pub(crate) struct Asking {
    /// The request that is open in the window.
    pub open: Option<u32>,
    /// What the agent should know, while it is typed.
    pub words: String,
    /// About all cards, or only the one shown; until it is chosen, what is looked at decides.
    all: Option<bool>,
    pasted: String,
    /// Why an answer could not be used, by its request.
    pub(crate) trouble: BTreeMap<u32, String>,
    /// The answers' files as last read.
    read: BTreeMap<u32, Stamp>,
    looked: Option<web_time::Instant>,
    /// What the part under the pointer is about, by name: lit up on the card.
    lit: Vec<String>,
    /// The canvas, as last drawn: the window stands at its left.
    pub canvas: Option<egui::Rect>,
    /// The command that starts the person's agent, while it is typed; and those that were started, by request.
    pub(crate) command: Option<String>,
    pub(crate) sent: BTreeMap<u32, crate::errands::Sent>,
    /// Each part of the open answer, for the session's revision.
    seen: Option<(u64, u32, Parts)>,
}

/// What the person asked for while the window was drawn.
enum Act {
    Copy(String, &'static str),
    Post,
    Paste(String),
    Take(usize),
    Leave(usize, bool),
    Unask,
    /// Start the person's agent on it, or stop it.
    Send(crate::errands::Send),
    /// Done with this one: on to the next stage.
    Next,
    /// All of it at once instead of in stages.
    Whole,
    Go(hs_doc::CardId),
}

fn parts(n: usize) -> String {
    if n == 1 { "1 part".into() } else { format!("{n} parts") }
}

fn explain(wish: Wish) -> &'static str {
    match wish {
        Wish::Look => "Reads the plan and says what is not clear, missing or odd. Its remarks can become notes",
        Wish::Fill => "Fills in what the plan does not say yet. It changes nothing on the cards",
        Wish::Design => "Makes the real things of what is planned, laid out and in one style. No rules yet",
        Wish::Build => "The design, and the rules and scripts that make it work",
        Wish::Notes => "Does what the notes say that you pinned in the design and the logic, a part for each",
    }
}

/// What the picture of a changed card shows: the card and everything on it.
fn picture(ui: &mut Ui, cmds: &[DrawCmd], size: hs_geom::Size, edge: Color32) {
    let zoom = (PICTURE.x / size.width.max(1.0) as f32).min(PICTURE.y / size.height.max(1.0) as f32);
    let (rect, _) = ui.allocate_exact_size(vec2(size.width as f32, size.height as f32) * zoom, Sense::hover());
    if ui.is_rect_visible(rect) {
        paint::paint(&ui.painter_at(rect), View { origin: rect.min, zoom }, cmds);
        ui.painter().rect_stroke(rect, 2.0, Stroke::new(1.0, edge), StrokeKind::Outside);
    }
}

/// What a part changes, a line for each thing under the name of what it is about.
fn changes(ui: &mut Ui, lines: &[Line], palette: &Palette) {
    let mut about = None;
    for l in lines {
        let ink = match l.layer {
            Layer::Plan => palette.plan,
            Layer::Design => palette.accent,
            Layer::Logic => palette.logic,
        };
        if about != Some((l.layer, &l.who)) {
            ui.add_space(2.0);
            ui.label(RichText::new(&l.who).size(12.0).color(ink));
            about = Some((l.layer, &l.who));
        }
        if l.says.is_empty() {
            continue;
        }
        let words = RichText::new(&l.says).size(12.0);
        ui.indent("says", |ui| ui.label(if l.layer == Layer::Logic { words.family(egui::FontFamily::Monospace) } else { words }));
    }
}

impl EditorApp {
    /// The cards an ask is about, by name.
    fn asked_about(&self, ask: &Ask) -> String {
        let stack = self.session.stack();
        let names: Vec<&str> = ask.cards.iter().filter_map(|c| stack.card(*c)).map(|c| c.name.as_str()).collect();
        let on = if names.is_empty() { "all cards".into() } else { names.join(", ") };
        if ask.notes.is_empty() { on } else { format!("{} on {on}", numbered(&ask.notes)) }
    }

    /// In the plan's panel: the four things to ask, and what was asked already.
    pub(crate) fn ask_section(&mut self, ui: &mut Ui) {
        ui.add_space(12.0);
        ui.label(RichText::new("Ask an agent").strong());
        let hint = "Anything it should know, if you like";
        ui.add(egui::TextEdit::multiline(&mut self.asking.words).id_salt("ask words").hint_text(hint).desired_rows(2).desired_width(f32::INFINITY));
        let mut all = self.asking.all.unwrap_or(self.sheet.map);
        ui.horizontal(|ui| {
            ui.label("About");
            for (which, word) in [(false, "this card"), (true, "all cards")] {
                if ui.selectable_label(all == which, word).clicked() {
                    all = which;
                    self.asking.all = Some(which);
                }
            }
        });
        let mut wish = None;
        ui.horizontal_wrapped(|ui| {
            let stack = self.session.stack();
            let noted = stack.notes.iter().any(|x| !x.done && (all || x.card == self.session.current));
            for w in Wish::ALL {
                let r = ui.add_enabled(w != Wish::Notes || noted, egui::Button::new(w.label()));
                let r = r.on_disabled_hover_text("There is no note yet: in the design, press N and click what should change");
                if r.on_hover_text(format!("{}. It waits for you, part by part", explain(w))).clicked() {
                    wish = Some(w);
                }
            }
        });
        if let Some(w) = wish {
            self.ask(w, all);
        }
        self.asks_list(ui, None);
    }

    /// What was asked already, or what of it has the wish `only`, and whether there is something to read.
    pub(crate) fn asks_list(&mut self, ui: &mut Ui, only: Option<Wish>) {
        let asks: Vec<(u32, String, String)> = {
            let state = |a: &Ask| match (&a.answer, a.waiting()) {
                (None, _) => "no answer yet".to_string(),
                (Some(_), 0) => "read".to_string(),
                (Some(_), n) => format!("{} to read", parts(n)),
            };
            let asks = self.session.stack().asks.iter().filter(|a| only.is_none_or(|w| w == a.wish));
            asks.map(|a| (a.n, format!("{}: {}", a.wish.label(), self.asked_about(a)), state(a))).collect()
        };
        for (n, what, state) in asks {
            ui.add_space(4.0);
            if ui.add(egui::Button::new(what).frame(false).truncate()).on_hover_text("Open it").clicked() {
                self.open_ask(n);
            }
            ui.label(RichText::new(state).small().color(self.palette.plan));
        }
    }

    pub(crate) fn ask(&mut self, wish: Wish, all: bool) {
        let cards = if all { json!([]) } else { json!([self.session.current.0]) };
        let words = std::mem::take(&mut self.asking.words);
        let Some(r) = self.run("plan.ask", json!({"wish": wish, "words": words, "cards": cards})) else { return };
        self.begin_ask(&r);
    }

    /// Opens the request a command made, and puts it beside a stack that has a file.
    fn begin_ask(&mut self, made: &serde_json::Value) {
        let n = made["ask"].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or_default();
        self.open_ask(n);
        if self.session.path.is_some() {
            self.post_ask(n);
        }
    }

    pub(crate) fn open_ask(&mut self, n: u32) {
        self.asking.open = Some(n);
        self.asking.pasted.clear();
        // The card and the window side by side: the answer is about what is on the card.
        if !self.sheet.map {
            self.view_request = Some(crate::viewport::ViewRequest::Beside(WIDE + 40.0));
        }
    }

    /// Lights up on the card what the part under the pointer is about.
    pub(crate) fn paint_part(&self, painter: &egui::Painter, view: View, layout: &hs_layout::CardLayout) {
        let stack = self.session.stack();
        let of = |id| stack.find_widget(id).map_or("", |(_, w)| w.name.as_str());
        for p in layout.placed.iter().filter(|p| self.asking.lit.iter().any(|n| n.eq_ignore_ascii_case(of(p.id)))) {
            crate::turn::paint_quad(painter, view, p.corners(), Stroke::new(5.0, Color32::from_white_alpha(200)));
            crate::turn::paint_quad(painter, view, p.corners(), Stroke::new(2.5, self.palette.logic));
        }
    }

    /// The request in stages, in words: `the look of all cards, then the logic of Start, Map and Cave`.
    fn stages_in_words(&self, next: &[hs_doc::ask::Stage]) -> String {
        let stack = self.session.stack();
        let one = |s: &hs_doc::ask::Stage| {
            let names: Vec<&str> = s.cards.iter().filter_map(|c| stack.card(*c)).map(|c| c.name.as_str()).collect();
            let what = if s.wish == Wish::Design { "the look" } else { "the logic" };
            if names.is_empty() { format!("{what} of all cards") } else { format!("{what} of {}", names.join(", ")) }
        };
        next.iter().map(one).collect::<Vec<_>>().join("; then ")
    }

    /// Puts the request into the folder beside the stack, which gets a file first if it has none.
    fn post_ask(&mut self, n: u32) {
        if self.session.path.is_none() && !self.save_as() {
            return;
        }
        self.status = match asks::post(&self.session, n) {
            Ok(_) => "The request is in a folder beside the stack".into(),
            Err(e) => format!("The request could not be put beside the stack: {}", e.reason()),
        };
    }

    /// Where the request `n` lies, if it was put beside the stack.
    fn posted(&self, n: u32) -> Option<asks::Letter> {
        self.session.path.as_deref().map(|p| asks::letter(p, n)).filter(|l| l.request.exists())
    }

    /// Looks for answers now and then, while one may come.
    pub(crate) fn watch_asks(&mut self, ctx: &egui::Context) {
        self.hear_errands(ctx);
        let open = |a: &Ask| a.answer.as_ref().is_none_or(|x| a.waiting() == x.parts.len());
        if self.session.path.is_none() || !self.session.stack().asks.iter().any(open) {
            return;
        }
        let since = self.asking.looked.map(|t| t.elapsed());
        if let Some(wait) = since.and_then(|s| EVERY.checked_sub(s)).filter(|w| !w.is_zero()) {
            ctx.request_repaint_after(wait);
            return;
        }
        self.look_for_answers();
        ctx.request_repaint_after(EVERY);
    }

    /// Takes in every answer that is new in the folder beside the stack.
    pub(crate) fn look_for_answers(&mut self) {
        self.asking.looked = Some(web_time::Instant::now());
        let Some(path) = self.session.path.clone() else { return };
        let waiting: Vec<(u32, bool)> = self.session.stack().asks.iter().map(|a| (a.n, a.answer.is_some())).collect();
        for (n, answered) in waiting {
            let l = asks::letter(&path, n);
            let Ok(m) = std::fs::metadata(&l.answer) else { continue };
            let stamp = (m.modified().ok(), m.len());
            let known = self.asking.read.insert(n, stamp);
            // One the stack has already was read before it was last saved.
            if known == Some(stamp) || (known.is_none() && answered) {
                continue;
            }
            let text = std::fs::read_to_string(&l.answer).map_err(|e| e.to_string());
            let taken = text.and_then(|t| self.take_in(n, &t));
            // The agent finds out by a file, as the person may not be there to tell it.
            let _ = match taken {
                Ok(()) => std::fs::remove_file(&l.trouble),
                Err(why) => std::fs::write(&l.trouble, why),
            };
        }
    }

    /// Reads what an agent wrote as the answer to ask `n`.
    fn take_in(&mut self, n: u32, text: &str) -> Result<(), String> {
        let read = asks::read_answer(text).and_then(|(to, answer)| match to {
            Some(other) if other != n => Err(format!("this is the answer to request {other}; this is request {n}")),
            _ => asks::receive(&mut self.session, n, answer),
        });
        self.asking.seen = None;
        match read {
            Ok(count) => {
                self.asking.trouble.remove(&n);
                let what = self.session.stack().asks.iter().find(|a| a.n == n).map_or("", |a| a.wish.label());
                self.status = format!("The answer to \u{201c}{what}\u{201d} is here: {} to read", parts(count));
                Ok(())
            }
            Err(why) => {
                self.status = "An answer came that does not work yet".into();
                self.asking.trouble.insert(n, why.clone());
                Err(why)
            }
        }
    }

    /// Works out what each part that waits would change.
    fn see_parts(&mut self, ask: &Ask) {
        let rev = self.session.revision();
        if self.asking.seen.as_ref().is_some_and(|(r, n, _)| (*r, *n) == (rev, ask.n)) {
            return;
        }
        let Some(answer) = &ask.answer else { return };
        let one = |(i, p): (usize, &Part)| {
            (p.fate == Fate::Waiting).then(|| -> Result<Seen, String> {
                let preview = asks::preview(&self.session, ask.n, i)?;
                let designs = preview.lines.iter().any(|l| l.layer == Layer::Design);
                let card = designs
                    .then(|| hs_layout::layout_card(&preview.after, preview.card))
                    .flatten()
                    .and_then(|layout| hs_render::render_card(&preview.after, preview.card, &layout));
                let first = asks::needs(answer, i).iter().filter_map(|m| answer.parts.get(*m)).map(|p| p.title.clone()).collect();
                Ok(Seen { preview, card, first })
            })
        };
        self.asking.seen = Some((rev, ask.n, answer.parts.iter().enumerate().map(one).collect()));
    }

    /// The window with one request: how to give it to an agent, or what the agent answered.
    pub(crate) fn asking_window(&mut self, ctx: &egui::Context) {
        let Some(n) = self.asking.open else { return };
        let Some(ask) = self.session.stack().asks.iter().find(|a| a.n == n).cloned() else {
            self.asking.open = None;
            return;
        };
        self.see_parts(&ask);
        let mut open = true;
        let mut act = None;
        let mut lit = Vec::new();
        let at = self.asking.canvas.map_or(egui::pos2(260.0, 60.0), |c| c.left_top() + vec2(10.0, 36.0));
        let high = (ctx.content_rect().height() - 170.0).max(200.0);
        let about = self.asked_about(&ask);
        egui::Window::new(ask.wish.label()).id(egui::Id::unique("asked")).default_pos(at).open(&mut open).collapsible(false).resizable(false).show(
            ctx,
            |ui| {
                ui.set_width(WIDE);
                ui.label(RichText::new(format!("About {about}")).color(self.palette.text_muted));
                if !ask.words.is_empty() {
                    ui.label(format!("\u{201c}{}\u{201d}", ask.words));
                }
                ui.separator();
                egui::ScrollArea::vertical().max_height(high).min_scrolled_height(high).show(ui, |ui| {
                    ui.set_width(WIDE - 12.0);
                    match &ask.answer {
                        None => self.hand_over(ui, &ask, &mut act),
                        Some(answer) => self.answered(ui, &ask, answer, (&mut act, &mut lit)),
                    }
                });
            },
        );
        self.asking.lit = lit;
        if !open {
            self.asking.open = None;
        }
        if let Some(act) = act {
            self.asked_for(ctx, n, act);
        }
    }

    /// No answer yet: the ways to an agent and back.
    fn hand_over(&mut self, ui: &mut Ui, ask: &Ask, act: &mut Option<Act>) {
        let muted = self.palette.text_muted;
        let posted = self.posted(ask.n);
        if !ask.next.is_empty() {
            let words = format!("This is asked in steps, so that an agent has time to think. After this one: {}.", self.stages_in_words(&ask.next));
            ui.label(RichText::new(words).color(self.palette.plan));
            if ui.small_button("Ask for all of it at once").on_hover_text("For an agent that you know can do much in one go").clicked() {
                *act = Some(Act::Whole);
            }
            ui.add_space(6.0);
        }
        ui.label(RichText::new("Give it to an agent").strong());
        ui.add_space(2.0);
        if let Some(l) = &posted {
            let file = l.request.display().to_string();
            ui.label("One that works on this computer can read the request and put its answer beside it. Tell it:");
            let line = format!("Read \"{file}\" and do what it asks.");
            ui.horizontal(|ui| {
                if ui.button("Copy").clicked() {
                    *act = Some(Act::Copy(line.clone(), "Copied: paste it to the agent"));
                }
                ui.add(egui::Label::new(RichText::new(&line).small().monospace()).truncate()).on_hover_text(&line);
            });
            if let Some(send) = self.errand(ui, ask.n) {
                *act = Some(Act::Send(send));
            }
        } else {
            let words = if self.session.path.is_some() {
                "One that works on this computer can read the request beside the stack, and answer there."
            } else {
                "Once the stack is saved, one that works on this computer can read the request beside it, and answer there."
            };
            ui.label(words);
            if ui.button(if self.session.path.is_some() { "Put it beside the stack" } else { "Save the stack…" }).clicked() {
                *act = Some(Act::Post);
            }
        }
        ui.add_space(8.0);
        ui.label("Any other: paste the request into your conversation with it. It has all of the plan in words, so the pictures stay here.");
        if ui.button("Copy the request").clicked() {
            *act = Some(Act::Copy(brief(&self.session, ask, None), "The request is copied: paste it into your conversation"));
        }
        egui::CollapsingHeader::new("Read what the agent is told").id_salt("told").show(ui, |ui| {
            let text = brief(&self.session, ask, None);
            egui::ScrollArea::vertical().id_salt("told text").max_height(260.0).show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(text).size(12.0)).wrap().selectable(true));
            });
        });
        ui.add_space(12.0);
        ui.label(RichText::new("Its answer").strong());
        ui.label(if posted.is_some() { "It appears here by itself when it is beside the stack. Or paste it:" } else { "Paste it here:" });
        let hint = "The whole answer, with any words round it";
        let r = ui.add(
            egui::TextEdit::multiline(&mut self.asking.pasted).id_salt("ask answer").hint_text(hint).desired_rows(3).desired_width(f32::INFINITY),
        );
        if r.changed() && !self.asking.pasted.trim().is_empty() {
            *act = Some(Act::Paste(self.asking.pasted.clone()));
        }
        if let Some(why) = self.asking.trouble.get(&ask.n) {
            ui.add_space(4.0);
            ui.label(RichText::new("That answer does not work yet. The agent can put this right:").color(self.palette.action));
            ui.label(RichText::new(why).small());
            if ui.button("Copy what is wrong").clicked() {
                let text =
                    format!("Your answer to the HyperSpace request does not work yet. Please write all of it again with this put right:\n\n{why}");
                *act = Some(Act::Copy(text, "Copied: paste it to the agent"));
            }
        }
        ui.add_space(12.0);
        if ui.button("Take the request back").on_hover_text("Nothing was changed by it").clicked() {
            *act = Some(Act::Unask);
        }
        ui.label(RichText::new("Nothing in your stack changes before you have read the answer and taken a part of it.").small().color(muted));
    }

    fn answered(&self, ui: &mut Ui, ask: &Ask, answer: &Answer, (act, lit): (&mut Option<Act>, &mut Vec<String>)) {
        if !answer.says.is_empty() {
            ui.label(&answer.says);
            ui.add_space(6.0);
        }
        let seen = self.asking.seen.as_ref().map(|(_, _, all)| all.as_slice()).unwrap_or_default();
        for (i, part) in answer.parts.iter().enumerate() {
            ui.push_id(i, |ui| {
                let shown = seen.get(i).and_then(Option::as_ref);
                let r = egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.part(ui, i, part, shown, act);
                });
                if let Some(Ok(s)) = shown.filter(|_| r.response.contains_pointer()) {
                    lit.extend(s.preview.lines.iter().map(|l| l.who.trim_matches(['\u{201c}', '\u{201d}']).to_string()));
                }
            });
            ui.add_space(4.0);
        }
        ui.add_space(6.0);
        if !ask.next.is_empty() {
            let next = self.stages_in_words(&ask.next[..1]);
            if ui
                .button(format!("Go on: {next}"))
                .on_hover_text("Asks for the next step, with what you took from this one there already. Try it first")
                .clicked()
            {
                *act = Some(Act::Next);
            }
        }
        ui.horizontal(|ui| {
            let hint = "Takes the request off the list. What you took from it stays, and what you did not take is gone";
            if ui.button(if ask.next.is_empty() { "Done with it" } else { "Stop here" }).on_hover_text(hint).clicked() {
                *act = Some(Act::Unask);
            }
            ui.label(RichText::new("What you take is one step each: Undo takes it back.").small().color(self.palette.text_muted));
        });
    }

    fn part(&self, ui: &mut Ui, i: usize, part: &Part, seen: Option<&Result<Seen, String>>, act: &mut Option<Act>) {
        let muted = self.palette.text_muted;
        match part.fate {
            Fate::Waiting => {}
            Fate::Taken => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("taken").small().color(self.palette.logic));
                    ui.add(egui::Label::new(&part.title).truncate());
                });
                return;
            }
            Fate::Left => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("left").small().color(muted));
                    if ui.small_button("Put it back").clicked() {
                        *act = Some(Act::Leave(i, true));
                    }
                    ui.add(egui::Label::new(RichText::new(&part.title).color(muted)).truncate());
                });
                return;
            }
        }
        ui.label(RichText::new(&part.title).strong());
        if let Some(Ok(s)) = seen {
            let (stack, on) = (self.session.stack(), s.preview.card);
            // One that the part makes is not there to go to yet.
            if on != self.session.current
                && let Some(c) = stack.card(on)
                && ui.link(format!("On the card \u{201c}{}\u{201d}", c.name)).on_hover_text("Go there").clicked()
            {
                *act = Some(Act::Go(on));
            }
        }
        for x in part.notes.iter().filter_map(|n| self.session.stack().note(*n)) {
            ui.horizontal(|ui| {
                let (at, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                crate::notes::paint_pin(ui.painter(), at, x.n, 1.0);
                ui.add(egui::Label::new(RichText::new(format!("\u{201c}{}\u{201d}", x.text)).color(muted)).truncate()).on_hover_text(&x.text);
            });
        }
        if !part.says.is_empty() {
            ui.label(&part.says);
        }
        let remark = part.run.is_empty();
        let mut fits = true;
        match seen {
            Some(Ok(s)) => {
                if let Some(cmds) = &s.card {
                    ui.add_space(4.0);
                    picture(ui, cmds, s.preview.after.card_size, muted);
                    let name = s.preview.after.card(s.preview.card).map_or("", |c| c.name.as_str());
                    ui.label(RichText::new(format!("{name}, as it would be")).small().color(muted));
                }
                changes(ui, &s.preview.lines, &self.palette);
                if !remark && s.preview.lines.is_empty() {
                    ui.label(RichText::new("It changes nothing: all of it is so already.").small().color(muted));
                }
                if !s.first.is_empty() {
                    fits = false;
                    let first = s.first.iter().map(|t| format!("\u{201c}{t}\u{201d}")).collect::<Vec<_>>().join(" and ");
                    ui.label(RichText::new(format!("It goes on from {first}: take that first.")).size(12.0).color(self.palette.action));
                }
            }
            Some(Err(why)) => {
                fits = false;
                ui.label(RichText::new(format!("It does not fit any more: {why}")).size(12.0).color(self.palette.action));
            }
            None => {}
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let (word, hint) = match (remark, part.notes.is_empty()) {
                (true, true) => ("Keep it as a note", "On the sheet, beside its card"),
                (true, false) => ("Keep the answer", "It stands under your note, which stays open"),
                (false, true) => ("Take it", "Does what is written here"),
                (false, false) => ("Take it", "Does what is written here, and ticks the note off"),
            };
            if ui.add_enabled(fits, egui::Button::new(word)).on_hover_text(hint).clicked() {
                *act = Some(Act::Take(i));
            }
            if ui.button("Leave it").clicked() {
                *act = Some(Act::Leave(i, false));
            }
        });
    }

    fn asked_for(&mut self, ctx: &egui::Context, n: u32, act: Act) {
        match act {
            Act::Copy(text, done) => {
                ctx.copy_text(text);
                self.status = done.into();
            }
            Act::Send(what) => self.send(n, what),
            Act::Post => self.post_ask(n),
            Act::Paste(text) => {
                // Said in the window when it does not work.
                if self.take_in(n, &text).is_ok() {
                    self.asking.pasted.clear();
                }
            }
            Act::Take(part) => {
                self.commit_field();
                // What is being written about a note is not lost under what is said to it.
                self.end_note();
                if let Some(r) = self.run("plan.take", json!({"ask": n, "part": part})) {
                    let done: Vec<u32> = serde_json::from_value(r["done"].clone()).unwrap_or_default();
                    self.status = match numbered(&done) {
                        done if done.is_empty() => "Taken. Undo takes it back".into(),
                        done => format!("Taken, and {done} ticked off. Undo takes it back"),
                    };
                }
            }
            Act::Leave(part, back) => {
                self.run("plan.leave", json!({"ask": n, "part": part, "back": back}));
            }
            Act::Go(card) => {
                self.run("card.go", json!({"to": card.0}));
            }
            Act::Next => {
                if let Some(r) = self.run("plan.next", json!({"ask": n})) {
                    self.forget_ask(n);
                    self.begin_ask(&r);
                }
            }
            Act::Whole => {
                let Some(ask) = self.session.stack().asks.iter().find(|a| a.n == n).cloned() else { return };
                // As it was asked: all cards, or those of all its stages.
                let mut cards: Vec<u64> = ask.next.iter().flat_map(|s| &s.cards).chain(&ask.cards).map(|c| c.0).collect();
                cards.sort_unstable();
                cards.dedup();
                if cards.len() == self.session.stack().cards.len() {
                    cards.clear();
                }
                if self.run("plan.unask", json!({"ask": n})).is_some() {
                    self.forget_ask(n);
                    if let Some(r) = self.run("plan.ask", json!({"wish": Wish::Build, "words": ask.words, "cards": cards, "whole": true})) {
                        self.begin_ask(&r);
                    }
                }
            }
            Act::Unask => {
                if self.run("plan.unask", json!({"ask": n})).is_some() {
                    self.forget_ask(n);
                }
            }
        }
    }

    /// A request that is no more: its files beside the stack go too.
    fn forget_ask(&mut self, n: u32) {
        self.asking.trouble.remove(&n);
        self.asking.read.remove(&n);
        let path: Option<PathBuf> = self.session.path.clone();
        if let Some(path) = path {
            asks::withdraw(&path, n);
        }
    }
}
