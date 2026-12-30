//! Whole-stack commands.

use hs_doc::Size;
use serde_json::{Value, json};

use super::CommandSpec;
use super::params::{opt_f64, opt_str};
use crate::{EngineError, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "stack.info",
            "Stack info",
            "{} (name, card size, the screen it is made for, whether it works with this computer - only then can it start programs and use files, and only a person can make it so -, counts, current card, mode, dirty)",
            false,
            info
        ),
        spec!("stack.get", "Stack document", "{} (the whole stack.json document)", false, get),
        spec!(
            "stack.set",
            "Stack settings",
            "{name?, width?, height?, requests?: [\"files\"|\"network\"|\"database\"|\"audio\"], hosts?: [\"api.example.com\"|\"*.example.com\"], font?: the family of all words that have none of their own, \"\" for the usual letters} (rename the stack, change every card's size, say what access it will ask the person for when it opens - a request, never a grant, and \"files\" only counts in a stack that works with this computer - or limit the web hosts it may reach; an empty hosts list means any)",
            true,
            set
        ),
    ]
}

fn info(s: &mut Session, _: &Value) -> Result<Value> {
    let st = s.stack();
    Ok(json!({
        "name": st.name,
        "cardSize": {"width": st.card_size.width, "height": st.card_size.height},
        "screen": st.screen,
        "font": st.font,
        "worksWithComputer": st.works_with_computer,
        "cards": st.cards.len(),
        "backgrounds": st.backgrounds.len(),
        "currentCard": s.current.0,
        "currentIndex": st.card_index(s.current),
        "mode": s.mode,
        "dirty": s.dirty,
        "path": s.path.as_ref().map(|p| p.display().to_string()),
    }))
}

fn get(s: &mut Session, _: &Value) -> Result<Value> {
    serde_json::to_value(s.stack()).map_err(|e| EngineError::Refused(e.to_string()))
}

fn set(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "stack.set";
    let name = opt_str(ID, p, "name")?;
    let width = opt_f64(ID, p, "width")?;
    let height = opt_f64(ID, p, "height")?;
    let font = opt_str(ID, p, "font")?;
    for v in [width, height].into_iter().flatten() {
        check_side(ID, v)?;
    }
    let requests: Option<Vec<String>> = match p.get("requests") {
        Some(v) if !v.is_null() => Some(super::params::parse(ID, "requests", v)?),
        _ => None,
    };
    if let Some(bad) = requests.iter().flatten().find(|r| !["files", "network", "database", "audio"].contains(&r.as_str())) {
        return Err(EngineError::BadParams { cmd: ID, msg: format!("`requests` holds files, network, database or audio, not `{bad}`") });
    }
    let hosts: Option<Vec<String>> = match p.get("hosts") {
        Some(v) if !v.is_null() => Some(super::params::parse(ID, "hosts", v)?),
        _ => None,
    };
    let plain = |h: &str| {
        let name = h.strip_prefix("*.").unwrap_or(h);
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
    };
    if let Some(bad) = hosts.iter().flatten().find(|h| !plain(h.trim())) {
        return Err(EngineError::BadParams {
            cmd: ID,
            msg: format!("`hosts` holds host names such as api.example.com or *.example.com, not `{bad}`"),
        });
    }
    let st = s.stack_mut();
    if let Some(n) = name {
        st.name = n.to_string();
    }
    if let Some(f) = font {
        st.font = f.trim().to_string();
    }
    if let Some(r) = requests {
        st.requests = r;
    }
    if let Some(h) = hosts {
        st.hosts = h.iter().map(|h| h.trim().to_ascii_lowercase()).collect();
    }
    let new = Size::new(width.unwrap_or(st.card_size.width), height.unwrap_or(st.card_size.height));
    // Another size than the screen's own: still worked the same way, but no longer that model.
    if new != st.card_size
        && let Some(screen) = &mut st.screen
    {
        (screen.name, screen.edges) = (sized(new.width, new.height), hs_doc::Insets::default());
    }
    resize_cards(st, new);
    Ok(Value::Null)
}

/// Refuses a card side nobody could work with.
pub(super) fn check_side(cmd: &'static str, v: f64) -> Result<()> {
    if (16.0..=16384.0).contains(&v) { Ok(()) } else { Err(EngineError::BadParams { cmd, msg: "card sides must be 16 to 16384".into() }) }
}

/// A size as people write it.
pub(super) fn sized(width: f64, height: f64) -> String {
    format!("{width} × {height}")
}

/// Makes every card `new` in size; everything on the cards follows its pins there.
pub(super) fn resize_cards(st: &mut hs_doc::Stack, new: Size) {
    let old = std::mem::replace(&mut st.card_size, new);
    if old == new {
        return;
    }
    let lists = st.backgrounds.iter_mut().map(|b| &mut b.widgets).chain(st.cards.iter_mut().map(|c| &mut c.widgets));
    for w in lists.flatten() {
        let was = Size::new(w.frame.width(), w.frame.height());
        w.frame = hs_doc::pins::reflow(w.frame, w.pins, old, new);
        hs_doc::pins::follow(w, was);
    }
}
