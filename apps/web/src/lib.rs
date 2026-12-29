//! The web player: a stack running in a browser. `stack-cli build --target web` packs this crate
//! (built for WebAssembly, with its JavaScript from wasm-bindgen) and a stack into one HTML file
//! that runs from a disk or a web server with nothing installed. It plays the stack as the desktop
//! player does - Browse mode, the card fitted to the window - with no access to files, the
//! network, a database or sound. What people change is kept by the page in their own browser
//! (`apps/cli/src/page.html`) and nowhere else; [`resume`] says what the page opens with next time.

pub mod resume;

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::*;

    use crate::resume::{Resumed, resume};

    #[wasm_bindgen]
    extern "C" {
        /// The page's side of saving: the class `Store` in `apps/cli/src/page.html`.
        pub type Store;
        /// Keeps a copy of the stack (a .stack file's bytes).
        #[wasm_bindgen(method)]
        fn save(this: &Store, stack: &[u8]);
        /// Sets the copy the page opened with apart: another version's, or unreadable.
        #[wasm_bindgen(method, js_name = putAside)]
        fn put_aside(this: &Store);
    }

    /// Plays `stack` (a .stack file's bytes) on the canvas with id `canvas_id`, going on from the
    /// copy `kept` with the build `kept_build`, and hands `store` a copy after each change.
    #[wasm_bindgen]
    pub async fn start(canvas_id: String, stack: Vec<u8>, kept: Option<Vec<u8>>, kept_build: Option<String>, store: Store) -> Result<(), JsValue> {
        let kept = kept.as_deref().zip(kept_build.as_deref());
        let (file, how) = resume(&stack, kept).map_err(|e| JsValue::from_str(&format!("not a HyperSpace stack: {e}")))?;
        if matches!(how, Resumed::Carried | Resumed::Unreadable) {
            store.put_aside();
        }
        let session = crate::session(file);
        let canvas = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id(&canvas_id))
            .ok_or_else(|| JsValue::from_str("no canvas"))?
            .dyn_into::<web_sys::HtmlCanvasElement>()?;
        let keeper = hs_ui_egui::Keeper::new(move |bytes| store.save(bytes));
        eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(move |cc| Ok(Box::new(hs_ui_egui::player_app(&cc.egui_ctx, session).keeping(keeper)))),
            )
            .await
    }
}

/// A session playing `file`, allowed nothing: `startUp`, then Browse mode on its first card, as the
/// desktop player starts one. What opening it changes is not a change of the person's to keep.
pub fn session(file: hs_format::StackFile) -> hs_engine::Session {
    let mut s = hs_engine::Session::untitled();
    s.replace_file(file, None);
    if let Err(e) = s.execute("message.send", &serde_json::json!({"message": "startUp"}))
        && !e.was_told()
    {
        s.output.push(hs_engine::Output::Failed(format!("startUp: {}", e.reason())));
    }
    let _ = s.execute("mode.set", &serde_json::json!({"mode": "browse"}));
    s.dirty = false;
    s
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn a_stack_plays_in_browse_mode_on_its_first_card() {
        let mut s = hs_engine::Session::untitled();
        s.execute("card.new", &json!({})).unwrap();
        let bytes = hs_format::write(&s.file).unwrap();
        let played = super::session(hs_format::read(&bytes).unwrap());
        assert_eq!(played.mode, hs_engine::Mode::Browse);
        assert_eq!(played.current, played.stack().cards[0].id);
    }

    #[test]
    fn start_up_runs_and_opening_is_no_change_to_keep() {
        let mut s = hs_engine::Session::untitled();
        s.execute("widget.add", &json!({"kind": "text", "name": "Said"})).unwrap();
        s.execute("logic.set", &json!({"target": "stack", "script": "on startUp\n  put \"ready\" into text \"Said\"\nend startUp"})).unwrap();
        let played = super::session(s.file);
        assert_eq!(played.stack().cards[0].widgets[0].prop("text").as_text(), "ready");
        assert!(!played.dirty);
    }

    #[test]
    fn a_start_up_that_fails_is_told_or_said() {
        let mut s = hs_engine::Session::untitled();
        s.execute("widget.add", &json!({"kind": "text", "name": "Said"})).unwrap();
        let mut play = |script: &str| {
            s.execute("logic.set", &json!({"target": "stack", "script": script})).unwrap();
            super::session(s.file.clone())
        };
        let failing = "on startUp\n  go to card \"Nowhere\"\nend startUp";
        let played = play(failing);
        assert!(matches!(played.output.as_slice(), [hs_engine::Output::Failed(t)] if t.starts_with("startUp: ") && t.contains("Nowhere")));
        let played = play(&format!("{failing}\n\non error what, where\n  put where into text \"Said\"\nend error"));
        assert_eq!((played.stack().cards[0].widgets[0].prop("text").as_text().as_str(), played.output.len()), ("stack", 0));
    }
}
