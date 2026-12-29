//! Keeping a running stack where there are no files (the web page): the player hands the whole
//! stack, as a .stack file's bytes, to a [`Keeper`] soon after each change.
//!
//! The first change is kept at once, so closing the page right after a click loses nothing; after
//! that at most twice a second, and less often for a stack that takes long to write, so a game
//! that changes every frame does not spend its time saving.
//!
//! Words still being typed into a field are in the copy too, though the stack itself only takes
//! them (and its handlers only hear `change`) when the person leaves the field: a page is often
//! closed in mid-sentence. So is what a rule or script that waits has still to do: a page closed
//! while something is hidden "for two seconds" must not open again with it hidden for good.

use std::borrow::Cow;

use hs_doc::{CardId, Owner, Value, WidgetId};
use hs_format::StackFile;
use web_time::{Duration, Instant};

use crate::app::EditorApp;

/// The least time between two copies.
const PAUSE: Duration = Duration::from_millis(500);
/// Writing copies takes at most one part in this many of the time.
const SHARE: u32 = 20;

/// Takes one copy: a .stack file's bytes.
type Save = Box<dyn FnMut(&[u8])>;

/// Where a running stack's copies go.
pub struct Keeper {
    save: Save,
    /// The next copy is made no sooner than this.
    next: Instant,
    /// The unfinished words the last copy held, and their field.
    typed: Option<(WidgetId, String)>,
}

impl Keeper {
    pub fn new(save: impl FnMut(&[u8]) + 'static) -> Keeper {
        Keeper { save: Box::new(save), next: Instant::now(), typed: None }
    }
}

impl EditorApp {
    /// Gives this player a [`Keeper`].
    #[must_use]
    pub fn keeping(mut self, keeper: Keeper) -> EditorApp {
        self.keeper = Some(keeper);
        self
    }

    /// Each frame of the player: hands a changed stack to the keeper when it is time.
    pub(crate) fn keep(&mut self, ctx: &egui::Context) {
        let typed = self.typing();
        let Some(keeper) = &mut self.keeper else { return };
        if !self.session.dirty && typed == keeper.typed {
            return;
        }
        let now = Instant::now();
        if now < keeper.next {
            ctx.request_repaint_after(keeper.next - now);
            return;
        }
        self.session.sync_database();
        let settled = hs_engine::settled(&mut self.session);
        let file = settled.as_ref().unwrap_or(&self.session.file);
        let file = match &typed {
            Some((id, text)) => Cow::Owned(with_text(file, self.session.current, *id, text)),
            None => Cow::Borrowed(file),
        };
        match hs_format::write(&file) {
            Ok(bytes) => {
                (keeper.save)(&bytes);
                self.session.dirty = false;
                keeper.typed = typed;
            }
            Err(e) => self.status = format!("Could not save: {e}"),
        }
        keeper.next = now + PAUSE.max(now.elapsed() * SHARE);
    }
}

/// `file` with `text` in the field `id`, as it shows on `card`.
fn with_text(file: &StackFile, card: CardId, id: WidgetId, text: &str) -> StackFile {
    let mut file = file.clone();
    let props = match file.stack.find_widget(id).map(|(owner, _)| owner) {
        Some(Owner::Background(_)) => file.stack.card_mut(card).map(|c| c.overrides.entry(id).or_default()),
        _ => file.stack.find_widget_mut(id).map(|w| &mut w.props),
    };
    if let Some(props) = props {
        props.insert("text".into(), Value::from(text));
    }
    file
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use serde_json::json;

    use super::Keeper;

    #[test]
    fn a_change_is_kept_at_once_and_the_next_after_a_pause() {
        let ctx = egui::Context::default();
        let mut session = hs_engine::Session::untitled();
        let id = session.execute("widget.add", &json!({"kind": "field", "name": "Note"})).unwrap()["id"].as_u64().unwrap();
        session.dirty = false;
        let kept: Rc<RefCell<Vec<Vec<u8>>>> = Rc::default();
        let into = Rc::clone(&kept);
        let mut app = crate::player_app(&ctx, session).keeping(Keeper::new(move |b| into.borrow_mut().push(b.to_vec())));
        app.keep(&ctx);
        assert!(kept.borrow().is_empty(), "nothing changed, nothing kept");

        let write = |app: &mut crate::EditorApp, text: &str| {
            app.session.execute("widget.set", &json!({"id": id, "props": {"text": text}})).unwrap();
            app.keep(&ctx);
        };
        write(&mut app, "one");
        assert_eq!(kept.borrow().len(), 1, "at once");
        assert!(!app.session.dirty);
        write(&mut app, "two");
        assert_eq!(kept.borrow().len(), 1, "not again so soon");
        assert!(app.session.dirty, "still to be kept");
        std::thread::sleep(std::time::Duration::from_millis(600));
        app.keep(&ctx);
        let last = hs_format::read(kept.borrow().last().unwrap()).unwrap();
        assert_eq!(last.stack.find_widget(hs_doc::WidgetId(id)).unwrap().1.prop("text").as_text(), "two");
        assert_eq!(kept.borrow().len(), 2);

        // Words still being typed are kept, and the stack has not taken them yet; given up with
        // Escape, the copy goes back to what the field held.
        let text = |b: &[u8]| hs_format::read(b).unwrap().stack.find_widget(hs_doc::WidgetId(id)).unwrap().1.prop("text").as_text();
        app.type_into(hs_doc::WidgetId(id), "two and a h");
        std::thread::sleep(std::time::Duration::from_millis(600));
        app.keep(&ctx);
        assert_eq!(text(kept.borrow().last().unwrap()), "two and a h");
        assert_eq!(app.session.stack().find_widget(hs_doc::WidgetId(id)).unwrap().1.prop("text").as_text(), "two");
        std::thread::sleep(std::time::Duration::from_millis(600));
        app.keep(&ctx);
        assert_eq!(kept.borrow().len(), 3, "the same words are not kept twice");
        app.stop_typing();
        app.keep(&ctx);
        assert_eq!(text(kept.borrow().last().unwrap()), "two");
        assert_eq!(kept.borrow().len(), 4);
    }

    #[test]
    fn a_copy_made_while_a_rule_waits_has_it_finished() {
        let ctx = egui::Context::default();
        let mut session = hs_engine::Session::untitled();
        let id = session.execute("widget.add", &json!({"kind": "rectangle", "name": "Gull"})).unwrap()["id"].as_u64().unwrap();
        let show = |visible: bool| json!({"do": "setVisible", "target": {"object": "me"}, "visible": visible});
        let rules = json!([{"event": "mouseUp", "actions": [show(false), {"do": "wait", "seconds": "2"}, show(true)]}]);
        session.execute("logic.set", &json!({"target": id, "rules": rules})).unwrap();
        session.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        let kept: Rc<RefCell<Vec<u8>>> = Rc::default();
        let into = Rc::clone(&kept);
        let mut app = crate::player_app(&ctx, session).keeping(Keeper::new(move |b| *into.borrow_mut() = b.to_vec()));
        app.session.execute("message.send", &json!({"target": id, "message": "mouseUp"})).unwrap();
        app.keep(&ctx);
        let seen = |s: &hs_doc::Stack| s.find_widget(hs_doc::WidgetId(id)).unwrap().1.visible;
        assert!(!seen(app.session.stack()), "hidden on the screen");
        assert!(seen(&hs_format::read(&kept.borrow()).unwrap().stack), "and shown in the copy");
        assert_eq!(hs_engine::next_due(&mut app.session), Some(2.0), "still waiting");
    }

    #[test]
    fn a_background_field_keeps_unfinished_words_on_its_own_card() {
        let ctx = egui::Context::default();
        let mut session = hs_engine::Session::untitled();
        let id = session.execute("widget.add", &json!({"kind": "field", "layer": "background"})).unwrap()["id"].as_u64().unwrap();
        let first = session.current;
        session.execute("card.new", &json!({})).unwrap();
        session.dirty = false;
        let kept: Rc<RefCell<Vec<u8>>> = Rc::default();
        let into = Rc::clone(&kept);
        let mut app = crate::player_app(&ctx, session).keeping(Keeper::new(move |b| *into.borrow_mut() = b.to_vec()));
        app.type_into(hs_doc::WidgetId(id), "here");
        app.keep(&ctx);
        let file = hs_format::read(&kept.borrow()).unwrap();
        let on = |card| file.stack.widget_value(card, hs_doc::WidgetId(id), "text").as_text();
        assert_eq!((on(app.session.current), on(first)), ("here".to_string(), String::new()));
    }
}
