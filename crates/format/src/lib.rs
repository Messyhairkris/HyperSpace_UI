//! L3: the `.stack` file.
//!
//! A ZIP container, written deterministically (the same [`StackFile`] always gives the same
//! bytes):
//!
//! | Entry | Compression | Contents |
//! |---|---|---|
//! | `mimetype` | stored, first | [`MIMETYPE`], so tools can sniff the file as EPUB and ODF readers do |
//! | `stack.json` | deflate | the [`Stack`], pretty-printed |
//! | `data.sqlite` | deflate | the stack's embedded database, when it has one |
//! | `media/<name>` | stored | images, sounds and other assets, in name order |
//!
//! Every entry carries the same fixed timestamp (1980-01-01) and permissions. Reading checks the
//! entry count before parsing (craft-zip), caps each entry's size, and refuses paths that could
//! escape `media/`.

mod base64;
pub mod bundle;
pub mod font;
pub mod svg_shapes;
pub mod svg_xml;
pub mod version;

pub use base64::base64;

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use hs_doc::{FORMAT_VERSION, Stack};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

/// The first entry of every `.stack` file.
pub const MIMETYPE: &str = "application/vnd.hyperspace.stack+zip";
/// The file extension, without the dot.
pub const EXTENSION: &str = "stack";
/// The extension of a stack that works with this computer: it may start programs and use files.
pub const TOOL_EXTENSION: &str = "toolstack";

/// The extension a file with `stack` in it has: what it may do can be told before it is opened.
pub fn extension_of(stack: &Stack) -> &'static str {
    if stack.works_with_computer { TOOL_EXTENSION } else { EXTENSION }
}

/// Which of the two extensions `path` has, if it is one of them.
fn ending(path: &Path) -> Option<&'static str> {
    let has = path.extension()?.to_str()?;
    [EXTENSION, TOOL_EXTENSION].into_iter().find(|e| has.eq_ignore_ascii_case(e))
}

/// Whether `path` is called as a stack's file is, of either kind.
pub fn is_stack_file(path: &Path) -> bool {
    ending(path).is_some()
}

/// Whether the name of the file says that the stack in it only plays inside HyperSpace.
pub fn says_it_only_plays(path: &Path) -> bool {
    ending(path) == Some(EXTENSION)
}

/// `path` with the extension that is right for `stack`, when it has the one for the other kind.
pub fn rightly_named(path: &Path, stack: &Stack) -> std::path::PathBuf {
    match ending(path) {
        Some(e) if e != extension_of(stack) => path.with_extension(extension_of(stack)),
        _ => path.to_path_buf(),
    }
}

const MAX_ENTRIES: u64 = 20_000;
const MAX_JSON_BYTES: u64 = 64 << 20;
const MAX_DATABASE_BYTES: u64 = 2 << 30;
const MAX_MEDIA_BYTES: u64 = 1 << 30;

/// Everything a `.stack` file holds.
#[derive(Clone, Debug, PartialEq)]
pub struct StackFile {
    pub stack: Stack,
    /// The bytes of `data.sqlite`, when the stack has a database.
    pub database: Option<Vec<u8>>,
    /// Assets by name (the part after `media/`), e.g. `click.wav`, `art/hero.png`.
    pub media: BTreeMap<String, Vec<u8>>,
}

impl StackFile {
    /// A file holding `stack` and nothing else.
    pub fn new(stack: Stack) -> StackFile {
        StackFile { stack, database: None, media: BTreeMap::new() }
    }
}

/// Why a `.stack` file could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    #[error("file: {0}")]
    Io(#[from] std::io::Error),
    #[error("zip: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("stack.json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("not a stack file: {0}")]
    NotAStack(String),
    #[error("stack.json is format {0}; this build reads up to {FORMAT_VERSION}")]
    TooNew(u32),
    #[error("entry `{0}` is larger than allowed")]
    TooLarge(String),
    #[error("entry name `{0}` is not allowed")]
    BadName(String),
}

/// The file's bytes.
pub fn write(file: &StackFile) -> Result<Vec<u8>, FormatError> {
    write_with(file, None)
}

/// [`write`], with `version.json` second when it is a kept version ([`version`]).
fn write_with(file: &StackFile, version: Option<&[u8]>) -> Result<Vec<u8>, FormatError> {
    for name in file.media.keys() {
        check_media_name(name)?;
    }
    let base = SimpleFileOptions::default().last_modified_time(DateTime::default()).unix_permissions(0o644);
    let stored = base.compression_method(CompressionMethod::Stored);
    let deflated = base.compression_method(CompressionMethod::Deflated);

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("mimetype", stored)?;
    zip.write_all(MIMETYPE.as_bytes())?;
    if let Some(info) = version {
        zip.start_file(version::ENTRY, stored)?;
        zip.write_all(info)?;
    }
    zip.start_file("stack.json", deflated)?;
    let mut json = serde_json::to_vec_pretty(&file.stack)?;
    json.push(b'\n');
    zip.write_all(&json)?;
    if let Some(db) = &file.database {
        zip.start_file("data.sqlite", deflated)?;
        zip.write_all(db)?;
    }
    for (name, bytes) in &file.media {
        zip.start_file(format!("media/{name}"), stored)?;
        zip.write_all(bytes)?;
    }
    Ok(zip.finish()?.into_inner())
}

/// Reads a `.stack` file from its bytes.
pub fn read(bytes: &[u8]) -> Result<StackFile, FormatError> {
    craft_zip::check_entry_count(bytes, MAX_ENTRIES).map_err(|e| FormatError::NotAStack(e.to_string()))?;
    let mut zip = ZipArchive::new(Cursor::new(bytes))?;
    let first = zip.name_for_index(0).and_then(Result::ok);
    if zip.is_empty() || first.as_deref() != Some("mimetype") {
        return Err(FormatError::NotAStack("the first entry is not `mimetype`".into()));
    }
    let mime = read_entry(&mut zip, "mimetype", 256)?;
    if mime != MIMETYPE.as_bytes() {
        return Err(FormatError::NotAStack(format!("mimetype is `{}`", String::from_utf8_lossy(&mime))));
    }
    let json = read_entry(&mut zip, "stack.json", MAX_JSON_BYTES)?;
    let stack = parse_stack(&json)?;
    let database = if zip.index_for_name("data.sqlite").is_some() { Some(read_entry(&mut zip, "data.sqlite", MAX_DATABASE_BYTES)?) } else { None };
    let mut media_names = Vec::new();
    for name in zip.file_names() {
        let name = name?;
        if let Some(rest) = name.strip_prefix("media/")
            && !rest.is_empty()
            && !rest.ends_with('/')
        {
            media_names.push(rest.to_string());
        }
    }
    let mut media = BTreeMap::new();
    for name in media_names {
        check_media_name(&name)?;
        let bytes = read_entry(&mut zip, &format!("media/{name}"), MAX_MEDIA_BYTES)?;
        media.insert(name, bytes);
    }
    Ok(StackFile { stack, database, media })
}

/// Parses `stack.json`, refusing a format newer than this build.
pub fn parse_stack(json: &[u8]) -> Result<Stack, FormatError> {
    #[derive(serde::Deserialize)]
    struct Head {
        format: u32,
    }
    let head: Head = serde_json::from_slice(json)?;
    if head.format > FORMAT_VERSION {
        return Err(FormatError::TooNew(head.format));
    }
    Ok(serde_json::from_slice(json)?)
}

/// Writes `file` to `path` through a temporary file beside it, so a failed save never leaves a
/// half-written stack.
pub fn save(path: &Path, file: &StackFile) -> Result<(), FormatError> {
    let bytes = write(file)?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    Ok(())
}

/// Reads the `.stack` file at `path`.
pub fn load(path: &Path) -> Result<StackFile, FormatError> {
    read(&std::fs::read(path)?)
}

fn read_entry(zip: &mut ZipArchive<Cursor<&[u8]>>, name: &str, max: u64) -> Result<Vec<u8>, FormatError> {
    let entry = zip.by_name(name)?;
    if entry.size() > max {
        return Err(FormatError::TooLarge(name.into()));
    }
    let mut out = Vec::new();
    entry.take(max + 1).read_to_end(&mut out)?;
    if out.len() as u64 > max {
        return Err(FormatError::TooLarge(name.into()));
    }
    Ok(out)
}

/// A media name must be a plain relative path: no traversal, no drive or root, no backslashes.
/// `Ok` when `name` may be a media entry: a relative path with `/` separators, no `..`, no drive or
/// backslash.
pub fn check_media_name(name: &str) -> Result<(), FormatError> {
    let ok = !name.is_empty() && !name.contains('\\') && !name.contains(':') && craft_zip::sanitize_path(name) == Some(name);
    if ok { Ok(()) } else { Err(FormatError::BadName(name.into())) }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use hs_doc::Stack;
    use zip::write::SimpleFileOptions;

    use super::{FormatError, MIMETYPE, StackFile, is_stack_file, read, rightly_named, says_it_only_plays, write};

    #[test]
    fn the_name_of_a_file_says_what_the_stack_in_it_may_do() {
        let (mut stack, path) = (Stack::new("S"), std::path::Path::new);
        assert_eq!(rightly_named(path("a/Backup.stack"), &stack), path("a/Backup.stack"));
        assert_eq!(rightly_named(path("Backup.v2.toolstack"), &stack), path("Backup.v2.stack"));
        stack.works_with_computer = true;
        assert_eq!(rightly_named(path("Backup.STACK"), &stack), path("Backup.toolstack"));
        assert_eq!(rightly_named(path("untitled.tmp"), &stack), path("untitled.tmp"), "another ending is somebody's own");
        assert!(says_it_only_plays(path("x.Stack")) && !says_it_only_plays(path("x.toolstack")) && !says_it_only_plays(path("x")));
        assert!(is_stack_file(path("x.toolstack")) && !is_stack_file(path("x.exe")));
    }

    fn sample() -> StackFile {
        let mut f = StackFile::new(Stack::new("Round trip"));
        f.database = Some(b"SQLite format 3\0 pretend".to_vec());
        f.media.insert("sounds/click.wav".into(), vec![1, 2, 3]);
        f.media.insert("art.png".into(), vec![9; 100]);
        f
    }

    #[test]
    fn round_trips() {
        let f = sample();
        assert_eq!(read(&write(&f).unwrap()).unwrap(), f);
    }

    #[test]
    fn writing_is_deterministic_with_mimetype_first_and_stored() {
        let a = write(&sample()).unwrap();
        let b = write(&sample()).unwrap();
        assert_eq!(a, b);
        // Local file header: name at offset 30, stored (method 0) at offset 8.
        assert_eq!(&a[30..38], b"mimetype");
        assert_eq!(u16::from_le_bytes([a[8], a[9]]), 0);
        assert_eq!(&a[38..38 + MIMETYPE.len()], MIMETYPE.as_bytes());
    }

    #[test]
    fn refuses_bad_media_names_and_foreign_zips() {
        let mut f = sample();
        f.media.insert("../escape.txt".into(), vec![]);
        assert!(matches!(write(&f), Err(FormatError::BadName(_))));

        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        z.start_file("hello.txt", SimpleFileOptions::default()).unwrap();
        z.write_all(b"hi").unwrap();
        let foreign = z.finish().unwrap().into_inner();
        assert!(matches!(read(&foreign), Err(FormatError::NotAStack(_))));
        assert!(read(b"not a zip at all").is_err());
    }

    #[test]
    fn refuses_newer_formats() {
        let mut f = sample();
        f.stack.format = 99;
        let bytes = write(&f).unwrap();
        assert!(matches!(read(&bytes), Err(FormatError::TooNew(99))));
    }
}
