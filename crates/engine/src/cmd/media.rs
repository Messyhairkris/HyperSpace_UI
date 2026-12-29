//! Media commands: the sounds, pictures and payloads a stack carries inside its `.stack` file.
//!
//! Media live beside the stack document, not in it, so adding or removing one is not an undo step
//! (it marks the stack unsaved instead).

use std::path::Path;

use serde_json::{Value, json};

use super::CommandSpec;
use super::params::{opt_str, req_str};
use crate::{EngineError, Result, Session, spec};

/// The largest file `media.add` takes in.
pub const MAX_MEDIA_BYTES: u64 = 256 << 20;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!("media.list", "List media", "{} (every media entry: name, bytes, kind sound|image|archive|font|other)", false, list),
        spec!(
            "media.add",
            "Import media",
            "{path, name?} (copies the file into the stack as media `name`, default its file name; replaces one of the same name; returns {name, bytes})",
            false,
            add
        ),
        spec!("media.remove", "Remove media", "{name}", false, remove),
        spec!(
            "media.play",
            "Play sound",
            "{name} (plays one of the stack's sounds, by name with or without its extension; `stop` stops them all)",
            false,
            play
        ),
    ]
}

/// What a media entry is, from its extension.
pub fn kind_of(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "wav" | "ogg" | "oga" | "flac" | "mp3" => "sound",
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" => "image",
        "zip" => "archive",
        "ttf" | "otf" | "ttc" | "otc" => "font",
        _ => "other",
    }
}

fn list(s: &mut Session, _: &Value) -> Result<Value> {
    Ok(Value::Array(s.file.media.iter().map(|(name, bytes)| json!({"name": name, "bytes": bytes.len(), "kind": kind_of(name)})).collect()))
}

fn add(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "media.add";
    let path = Path::new(req_str(ID, p, "path")?);
    let name = match opt_str(ID, p, "name")? {
        Some(n) => n.trim().to_string(),
        None => path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
    };
    hs_format::check_media_name(&name).map_err(|_| EngineError::BadParams { cmd: ID, msg: format!("`{name}` is not a usable media name") })?;
    let size = std::fs::metadata(path).map_err(|e| EngineError::Refused(format!("{}: {e}", path.display())))?.len();
    if size > MAX_MEDIA_BYTES {
        return Err(EngineError::Refused(format!("{} is {} MB; media may be at most {} MB", path.display(), size >> 20, MAX_MEDIA_BYTES >> 20)));
    }
    let bytes = std::fs::read(path).map_err(|e| EngineError::Refused(format!("{}: {e}", path.display())))?;
    let n = bytes.len();
    s.file.media.insert(name.clone(), bytes);
    s.dirty = true;
    Ok(json!({"name": name, "bytes": n}))
}

fn remove(s: &mut Session, p: &Value) -> Result<Value> {
    let name = req_str("media.remove", p, "name")?;
    s.file.media.remove(name).ok_or_else(|| EngineError::NotFound(format!("media `{name}` in this stack")))?;
    s.dirty = true;
    Ok(Value::Null)
}

fn play(s: &mut Session, p: &Value) -> Result<Value> {
    let name = req_str("media.play", p, "name")?.to_string();
    if !name.trim().eq_ignore_ascii_case("stop") && crate::script::media_named(&s.file.media, &name).is_none() {
        return Err(EngineError::NotFound(format!("a sound named `{name}` in this stack")));
    }
    crate::script::play(s, &name)?;
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn media_are_added_listed_played_and_removed() {
        let dir = std::env::temp_dir().join(format!("hs-media-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("Chime.wav");
        std::fs::write(&wav, b"RIFF....WAVE").unwrap();
        let mut s = Session::untitled();
        let r = s.execute("media.add", &json!({"path": wav.to_str().unwrap()})).unwrap();
        assert_eq!(r, json!({"name": "Chime.wav", "bytes": 12}));
        assert!(s.dirty);
        s.execute("media.add", &json!({"path": wav.to_str().unwrap(), "name": "sounds/two.wav"})).unwrap();
        assert!(s.execute("media.add", &json!({"path": wav.to_str().unwrap(), "name": "../x.wav"})).is_err());
        assert!(s.execute("media.add", &json!({"path": dir.join("missing.wav").to_str().unwrap()})).is_err());
        let list = s.execute("media.list", &json!({})).unwrap();
        assert_eq!(list[0], json!({"name": "Chime.wav", "bytes": 12, "kind": "sound"}));
        // DenyAll has no sound: playing is silent, not an error; an unknown sound is.
        s.execute("media.play", &json!({"name": "chime"})).unwrap();
        s.execute("media.play", &json!({"name": "stop"})).unwrap();
        assert!(s.execute("media.play", &json!({"name": "Gong"})).is_err());
        s.execute("media.remove", &json!({"name": "sounds/two.wav"})).unwrap();
        assert!(s.execute("media.remove", &json!({"name": "sounds/two.wav"})).is_err());
        assert_eq!(s.file.media.len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn scripts_find_media_by_name_without_extension() {
        let mut s = Session::untitled();
        s.file.media.insert("Chime.wav".into(), vec![1, 2, 3]);
        assert_eq!(crate::script::media_named(&s.file.media, "CHIME").map(|(n, _)| n), Some("Chime.wav"));
        assert_eq!(crate::script::media_named(&s.file.media, "Chime.wav").map(|(n, _)| n), Some("Chime.wav"));
        assert!(crate::script::media_named(&s.file.media, "Chim").is_none());
        // `play` with no sound output is silent; `play` of a sound the stack lacks goes to the host
        // (DenyAll refuses it, which is silent too).
        s.execute("script.run", &json!({"code": "play \"Chime\"\nplay stop\nplay sound \"Gong\"\nbeep"})).unwrap();
    }
}
