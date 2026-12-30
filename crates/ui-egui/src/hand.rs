//! A person's hands for tests: the whole editor, frame by frame, with the pointer pressed where
//! something is on the screen and keys typed one at a time. What a test does here a person can do,
//! and what a person cannot do fails here.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Vec2};
use hs_doc::{Widget, WidgetId};
use hs_engine::Session;
use serde_json::Value;

use crate::EditorApp;

pub(crate) struct Hand {
    pub ctx: egui::Context,
    pub app: EditorApp,
    time: f64,
    pub size: Vec2,
    last: egui::FullOutput,
    /// What was last put on the clipboard.
    pub copied: String,
    textures: crate::snapshot::Textures,
}

/// The revision of a session nothing has been done in.
pub(crate) fn fresh_revision() -> u64 {
    Session::untitled().revision()
}

/// A price list of so many rows as a PDF, twenty on a page with the names on top of each, made from cards.
pub fn price_list(name: &str, rows: usize) -> std::path::PathBuf {
    let mut s = Session::untitled();
    let all: Vec<usize> = (1..=rows).collect();
    let title = serde_json::json!({"kind": "text", "text": "What we sell this month", "x": 40, "y": 20, "width": 600, "height": 40, "style": {"fontSize": 24}});
    s.execute("widget.add", &title).unwrap();
    let mut binder = hs_pdf::write::binder(name);
    for (n, some) in all.chunks(20).enumerate() {
        if n > 0 {
            s.execute("card.new", &serde_json::json!({})).unwrap();
        }
        let mut say = |x: f64, y: f64, words: String| {
            let p = serde_json::json!({"kind": "text", "text": words, "x": x, "y": y, "width": 240, "height": 22, "style": {"fontSize": 13}});
            s.execute("widget.add", &p).unwrap();
        };
        for (x, head) in [(40.0, "No"), (100.0, "What"), (380.0, "Pieces"), (500.0, "Price")] {
            say(x, 80.0, head.into());
        }
        for (i, row) in some.iter().enumerate() {
            let y = 104.0 + 24.0 * i as f64;
            for (x, words) in
                [(40.0, row.to_string()), (100.0, format!("Bread of kind {row}")), (380.0, (row * 3).to_string()), (500.0, format!("{}.50", row + 2))]
            {
                say(x, y, words);
            }
        }
        binder.add(&crate::printed::page(&s, hs_engine::Show::Card(s.current)).unwrap()).unwrap();
    }
    let path = std::env::temp_dir().join(format!("{name}.pdf"));
    std::fs::write(&path, binder.finish().unwrap()).unwrap();
    path
}

impl Hand {
    /// The program as somebody finds it who has just started it.
    pub fn just_started() -> Hand {
        let mut hand = Hand::new(Session::untitled());
        hand.app.start.on = true;
        hand.rest(3);
        hand
    }

    /// Presses at `from`, moves to `to` and lets go.
    pub fn drag(&mut self, from: Pos2, to: Pos2) {
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![button(from, true)]);
        for i in 1..=4 {
            self.frame(vec![Event::PointerMoved(from + (to - from) * (i as f32 / 4.0))]);
        }
        self.frame(vec![button(to, false)]);
        self.rest(2);
    }

    /// Clicks on `text`, wherever it is: the first from the top.
    pub fn press_any(&mut self, text: &str) {
        let mut all: Vec<egui::Rect> = self.texts().into_iter().filter(|(t, _)| t == text).map(|(_, r)| r).collect();
        all.sort_by(|a, b| a.top().total_cmp(&b.top()));
        let at = all.first().map(egui::Rect::center);
        let at = at.unwrap_or_else(|| panic!("no `{text}`: {:?}", self.texts().into_iter().map(|(t, _)| t).collect::<Vec<_>>()));
        self.click_at(at, 1);
        self.rest(2);
    }

    /// The editor on a new stack that has its database, as the program has it.
    pub fn with_database() -> Hand {
        let mut session = Session::untitled();
        session.set_host_factory(hs_host_desktop::factory);
        Hand::new(session)
    }

    /// The editor open on `session`, drawn once.
    pub fn new(session: Session) -> Hand {
        let ctx = egui::Context::default();
        let mut app = EditorApp::new(&ctx, session);
        app.ask_permissions = false;
        app.check_recovery = false;
        let mut hand = Hand {
            ctx,
            app,
            time: 0.0,
            size: Vec2::new(1440.0, 1000.0),
            last: egui::FullOutput::default(),
            copied: String::new(),
            textures: crate::snapshot::Textures::default(),
        };
        hand.rest(3);
        hand
    }

    /// One frame with `events` in it.
    pub fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let screen_rect = Some(egui::Rect::from_min_size(Pos2::ZERO, self.size));
        let input = RawInput { time: Some(self.time), events, focused: true, screen_rect, ..RawInput::default() };
        let app = &mut self.app;
        self.last = self.ctx.run_ui(input, |ui| app.whole(ui));
        self.textures.take(&self.last.textures_delta);
        self.last.textures_delta.clear();
        for c in &self.last.platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = c {
                self.copied.clone_from(text);
            }
        }
    }

    /// What is on the screen now, as a picture in `target/photos/hand`: to be looked at, not compared.
    pub fn photo(&self, name: &str) {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/photos/hand");
        std::fs::create_dir_all(&dir).unwrap();
        let all = self.ctx.tessellate(self.last.shapes.clone(), self.last.pixels_per_point);
        let png = crate::snapshot::drawn(&self.textures, &all, [self.size.x as usize, self.size.y as usize]).unwrap();
        std::fs::write(dir.join(format!("{name}.png")), png).unwrap();
    }

    pub fn rest(&mut self, frames: usize) {
        (0..frames).for_each(|_| self.frame(vec![]));
    }

    /// A press and release at `pos`, `times` in quick succession.
    pub fn click_at(&mut self, pos: Pos2, times: usize) {
        self.frame(vec![Event::PointerMoved(pos)]);
        for _ in 0..times {
            for pressed in [true, false] {
                self.frame(vec![Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
            }
        }
        self.rest(1);
    }

    /// Everything written on the screen, with where it is.
    pub fn texts(&self) -> Vec<(String, egui::Rect)> {
        fn walk(shape: &egui::Shape, clip: egui::Rect, all: &mut Vec<(String, egui::Rect)>) {
            match shape {
                egui::Shape::Text(t) if clip.intersects(t.visual_bounding_rect()) => {
                    all.push((t.galley.text().to_string(), t.visual_bounding_rect()))
                }
                egui::Shape::Vec(list) => list.iter().for_each(|s| walk(s, clip, all)),
                _ => {}
            }
        }
        let mut all = Vec::new();
        self.last.shapes.iter().for_each(|s| walk(&s.shape, s.clip_rect, &mut all));
        all
    }

    /// Whether `text` is on the screen, whole.
    pub fn sees(&self, text: &str) -> bool {
        self.texts().iter().any(|(t, _)| t == text)
    }

    /// Clicks in the box to the right of the label `label` in the inspector.
    pub fn click_box(&mut self, label: &str) {
        let right = self.size.x - 320.0;
        let found = self.texts().into_iter().find(|(t, r)| t == label && r.left() > right).map(|(_, r)| r);
        let r =
            found.unwrap_or_else(|| panic!("no `{label}` in the inspector: {:?}", self.texts().iter().map(|(t, _)| t.clone()).collect::<Vec<_>>()));
        self.click_at(Pos2::new(self.size.x - 60.0, r.center().y), 1);
    }

    /// Where `text` is written in the inspector, from the top.
    pub fn in_panel(&self, text: &str) -> Vec<egui::Rect> {
        let right = self.size.x - 320.0;
        let mut all: Vec<egui::Rect> = self.texts().into_iter().filter(|(t, r)| t == text && r.left() > right).map(|(_, r)| r).collect();
        all.sort_by(|a, b| a.top().total_cmp(&b.top()));
        all
    }

    /// Clicks on `text` in the inspector, or in a menu it has opened: the first from the top.
    pub fn press(&mut self, text: &str) {
        let at = self.in_panel(text).first().map(egui::Rect::center);
        let at = at.unwrap_or_else(|| panic!("no `{text}` to press: {:?}", self.panel()));
        self.click_at(at, 1);
        self.rest(2);
    }

    /// [`Hand::press`] for the last one, which is where a menu just opened shows.
    pub fn press_last(&mut self, text: &str) {
        let at = self.in_panel(text).last().map(egui::Rect::center);
        let at = at.unwrap_or_else(|| panic!("no `{text}` to press: {:?}", self.panel()));
        self.click_at(at, 1);
        self.rest(2);
    }

    /// Everything written in the inspector, in order.
    pub fn panel(&self) -> Vec<String> {
        let right = self.size.x - 320.0;
        self.texts().into_iter().filter(|(_, r)| r.left() > right).map(|(t, _)| t).collect()
    }

    pub fn key(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
        }
    }

    /// Types `text`, a letter a frame, as a keyboard sends it: the key and then its letter.
    pub fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            let key = Key::from_name(&c.to_uppercase().to_string());
            let press = |pressed| key.map(|key| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
            self.frame(press(true).into_iter().chain([Event::Text(c.to_string())]).collect());
            self.frame(press(false).into_iter().collect());
        }
    }

    /// Puts `text` in place of everything in the box that has the keys.
    pub fn retype(&mut self, text: &str) {
        self.key(Key::A, Modifiers::COMMAND);
        self.type_text(text);
        self.key(Key::Enter, Modifiers::NONE);
        self.rest(2);
    }

    pub fn run(&mut self, cmd: &str, p: Value) -> Value {
        let r = self.app.session.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"));
        self.rest(2);
        r
    }

    pub fn widget(&self, id: u64) -> &Widget {
        self.app.session.stack().find_widget(WidgetId(id)).unwrap().1
    }

    /// The part `name` of the object `id`.
    pub fn part(&self, id: u64, name: &str) -> &Widget {
        self.widget(id).children.iter().find(|c| c.name == name).unwrap()
    }
}
