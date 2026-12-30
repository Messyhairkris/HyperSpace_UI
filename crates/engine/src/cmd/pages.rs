//! Cards as the pages of a PDF. Where a button leads to another card, a click on the page leads to that one's page, so
//! that somebody can go through a story or a plan for an app without the app.
//!
//! What is on a page comes from the front end ([`Session::pager`]), and the file from whoever binds pages
//! ([`Session::binder`]); neither is there in a finished app.

use std::path::Path;

use hs_doc::CardId;
use hs_render::page::Binder;
use serde_json::{Value as Json, json};

use super::CommandSpec;
use super::params::{opt_bool, req_str};
use crate::{EngineError, Result, Session, Show, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![spec!(
        "card.pdf",
        "Cards as a PDF",
        "{path: the PDF file, cards?: [id or name] (default all of them, in their order), replace?: bool} (each card is a page in its own size, its windows closed; words are letters that can be searched and copied, and a button that goes to another of these cards leads to its page; returns {path, pages, bytes})",
        false,
        pdf_cmd
    )]
}

/// A PDF of cards, which gets a page at a time.
pub(super) struct Book {
    pager: crate::session::Pager,
    binder: Box<dyn Binder>,
}

fn refused(why: impl Into<String>) -> EngineError {
    EngineError::Refused(why.into())
}

impl Book {
    /// Begins one for `path`, which is refused when there is a file and nobody said to `replace` it.
    pub(super) fn begin(s: &Session, path: &Path, replace: bool) -> Result<Book> {
        if path.exists() && !replace {
            return Err(refused(format!("{} is there already: choose another name, or replace it", path.display())));
        }
        let (Some(pager), Some(binder)) = (s.pager, s.binder) else { return Err(refused("nothing here can write a PDF")) };
        let title = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Book { pager, binder: binder(&title) })
    }

    /// One more page: `card` as `s` has it.
    pub(super) fn add(&mut self, s: &Session, card: CardId, links: Vec<(hs_geom::Rect, usize)>) -> Result<()> {
        let mut page = (self.pager)(s, Show::Card(card)).ok_or_else(|| refused("the card could not be drawn"))?;
        page.links = links;
        self.binder.add(&page).map_err(|e| refused(format!("a page could not be made: {e}")))
    }

    /// Writes the file; how big it is.
    pub(super) fn finish(self, path: &Path) -> Result<usize> {
        let bytes = self.binder.finish().map_err(|e| refused(format!("the PDF could not be made: {e}")))?;
        std::fs::write(path, &bytes).map_err(|e| refused(format!("{}: {e}", path.display())))?;
        Ok(bytes.len())
    }
}

/// The cards a command names, all of them when it names none.
fn asked(s: &Session, p: &Json) -> Result<Vec<CardId>> {
    let all = &s.stack().cards;
    let Some(some) = p.get("cards").filter(|c| !c.is_null()) else { return Ok(all.iter().map(|c| c.id).collect()) };
    let some = some.as_array().ok_or(EngineError::BadParams { cmd: "card.pdf", msg: "`cards` is a list of ids or names".into() })?;
    let one = |v: &Json| {
        let found = all.iter().find(|c| v.as_u64() == Some(c.id.0) || v.as_str().is_some_and(|n| n.trim().eq_ignore_ascii_case(&c.name)));
        found.map(|c| c.id).ok_or_else(|| EngineError::NotFound(format!("card {v}")))
    };
    let some = some.iter().map(one).collect::<Result<Vec<_>>>()?;
    if some.is_empty() { Err(refused("a PDF needs at least one card")) } else { Ok(some) }
}

fn pdf_cmd(s: &mut Session, p: &Json) -> Result<Json> {
    const ID: &str = "card.pdf";
    let path = Path::new(req_str(ID, p, "path")?).to_path_buf();
    let cards = asked(s, p)?;
    let mut book = Book::begin(s, &path, opt_bool(ID, p, "replace")?.unwrap_or(false))?;
    let mut stack = s.stack().clone();
    stack.close_windows(|_| true);
    let copy = Session::new(hs_format::StackFile { stack, database: None, media: s.file.media.clone() });
    for card in &cards {
        let layout = hs_layout::layout_card(copy.stack(), *card);
        let page_of = |to: CardId| cards.iter().position(|c| *c == to);
        let link = |(who, to): (hs_doc::WidgetId, CardId)| {
            let placed = layout.as_ref()?.placed(who).filter(|p| p.visible)?;
            Some((placed.bounds(), page_of(to)?))
        };
        let links = crate::map::clicks(copy.stack(), *card).into_iter().filter_map(link).collect();
        book.add(&copy, *card, links)?;
    }
    let bytes = book.finish(&path)?;
    Ok(json!({"path": path, "pages": cards.len(), "bytes": bytes}))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use hs_render::page::{Binder, Page};
    use serde_json::{Value, json};

    use crate::{Session, Show};

    /// Writes down what it is given.
    struct Notes(String);

    impl Binder for Notes {
        fn add(&mut self, page: &Page) -> Result<(), String> {
            self.0 += &format!("{} {:?}\n", page.size.width, page.links);
            Ok(())
        }
        fn finish(self: Box<Self>) -> Result<Vec<u8>, String> {
            Ok(self.0.into_bytes())
        }
    }

    thread_local!(static SHOWN: RefCell<Vec<Show>> = const { RefCell::new(Vec::new()) });

    fn run(s: &mut Session, cmd: &str, p: Value) -> Value {
        s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd}: {e}"))
    }

    #[test]
    fn cards_become_pages_that_lead_to_each_other() {
        let mut s = Session::untitled();
        let to = std::env::temp_dir().join(format!("hyperspace-cards-{}.pdf", std::process::id()));
        let _ = std::fs::remove_file(&to);
        assert!(s.execute("card.pdf", &json!({"path": to})).unwrap_err().to_string().contains("nothing here can write"));
        s.pager = Some(|s, show| {
            SHOWN.with_borrow_mut(|all| all.push(show));
            Some(Page { size: s.stack().card_size, ..Page::default() })
        });
        s.binder = Some(|title| Box::new(Notes(format!("{title}\n"))));
        let first = s.current;
        for name in ["Cave", "End"] {
            run(&mut s, "card.new", json!({"name": name}));
        }
        run(&mut s, "card.go", json!({"to": "first"}));
        let go = |card: &str| json!([{"event": "mouseUp", "actions": [{"do": "script", "code": format!("go to card \"{card}\"")}]}]);
        run(&mut s, "widget.add", json!({"kind": "button", "name": "In", "x": 10, "y": 20, "width": 100, "height": 30, "rules": go("Cave")}));
        run(&mut s, "widget.add", json!({"kind": "button", "name": "Hidden", "visible": false, "rules": go("End")}));
        let steps = s.undo_steps();
        let made = run(&mut s, "card.pdf", json!({"path": to}));
        assert_eq!((made["pages"].as_u64(), s.undo_steps()), (Some(3), steps));
        let text = std::fs::read_to_string(&to).unwrap();
        let link = format!("800 [({:?}, 1)]", hs_doc::Rect::new(10.0, 20.0, 110.0, 50.0));
        assert_eq!(text.lines().skip(1).collect::<Vec<_>>(), [link.as_str(), "800 []", "800 []"]);
        // Some of them, in the order asked for; a card that does not go along is led to by nothing.
        let why = s.execute("card.pdf", &json!({"path": to, "cards": ["end", first.0]})).unwrap_err().to_string();
        assert!(why.contains("is there already"), "{why}");
        SHOWN.with_borrow_mut(Vec::clear);
        run(&mut s, "card.pdf", json!({"path": to, "cards": ["end", first.0], "replace": true}));
        assert_eq!(std::fs::read_to_string(&to).unwrap().lines().nth(2), Some("800 []"));
        assert_eq!(SHOWN.with_borrow(Vec::clone)[1], Show::Card(first));
        for wrong in [json!(["Nowhere"]), json!([]), json!("End")] {
            assert!(s.execute("card.pdf", &json!({"path": to, "cards": wrong, "replace": true})).is_err());
        }
        std::fs::remove_file(&to).unwrap();
    }
}
