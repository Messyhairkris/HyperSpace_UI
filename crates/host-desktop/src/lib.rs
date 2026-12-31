//! L6: the desktop [`Host`]: what a stack may do outside itself on Windows (and any desktop OS),
//! each call checked against the stack's [`Permissions`] first.
//!
//! - Files: read, write and copy, relative paths against the stack's folder.
//! - Archives: ZIP extraction for installers, refusing entries that would land outside the
//!   destination (zip-slip).
//! - Database: the stack's own `data.sqlite`, opened from the bytes in the `.stack` file into a
//!   private temporary file; [`Host::database`] hands the bytes back when the stack is saved.
//! - HTTP: `ureq` with rustls. A request that carries a secret never goes on to another address, and
//!   one from a stack that lists its hosts only to one of them.
//! - Secrets: [`secret_store`], Windows Credential Manager.
//! - Programs: [`programs`], started from the file they are, listened to and ended; [`grant_store`] keeps what the
//!   person has allowed.
//! - Calls: [`look`], what AutoHotkey can tell about other programs and windows and do with those, a stack's own
//!   functions in it, and shortcuts heard while another program is in front.
//! - Sound: rodio on its own thread ([`audio`]): the stack's WAV, MP3, Ogg Vorbis and FLAC media, a
//!   sound file's path (with the files permission too), and `beep`.

#[cfg(feature = "audio")]
pub mod audio;
#[cfg(not(feature = "audio"))]
#[path = "no_audio.rs"]
pub mod audio;
mod grants;
mod look;
mod programs;
mod vault;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub use grants::grant_store;
use hs_doc::Value;
use hs_runtime::host::{Follow, HttpJob, HttpRequest, HttpResponse, Launch, Rows, Running, host_allowed, needed_for, next_address};
use hs_runtime::shortcut::Shortcut;
use hs_runtime::{Capability, Host, HostError, Permissions};
pub use vault::secret_store;

/// The desktop host for one open stack.
pub struct DesktopHost {
    permissions: Permissions,
    base: PathBuf,
    database: Database,
    audio: audio::Audio,
    calls: look::Calls,
}

/// The engine's host factory for desktop front ends: `session.set_host_factory(hs_host_desktop::factory)`.
/// A stack not saved yet resolves relative paths against the current folder.
pub fn factory(permissions: Permissions, base: Option<&Path>, database: Vec<u8>) -> Box<dyn Host + Send> {
    let base = base.map(Path::to_path_buf).or_else(|| std::env::current_dir().ok()).unwrap_or_default();
    Box::new(DesktopHost::new(permissions, base, database))
}

impl DesktopHost {
    /// A host for a stack in folder `base` (relative paths resolve there), with its database's
    /// bytes (empty: no database yet; one is created on first use).
    pub fn new(permissions: Permissions, base: PathBuf, database: Vec<u8>) -> DesktopHost {
        DesktopHost { permissions, base, database: Database::new(database), audio: audio::Audio::default(), calls: look::Calls::default() }
    }

    pub fn set_permissions(&mut self, permissions: Permissions) {
        self.permissions = permissions;
    }

    fn path(&self, p: &str) -> PathBuf {
        let p = Path::new(p);
        if p.is_absolute() { p.to_path_buf() } else { self.base.join(p) }
    }

    /// Runs `f` on the sound output; no output on this machine is [`HostError::Unsupported`],
    /// which the engine treats as silence.
    fn sound(&mut self, f: impl FnOnce(&mut audio::Audio) -> Result<(), audio::AudioError>) -> Result<(), HostError> {
        f(&mut self.audio).map_err(|e| match e {
            audio::AudioError::NoOutput => HostError::Unsupported("sound output (none found)"),
            audio::AudioError::NotASound(why) => HostError::Failed(why),
        })
    }
}

fn failed(what: &str, e: impl std::fmt::Display) -> HostError {
    HostError::Failed(format!("{what}: {e}"))
}

impl Host for DesktopHost {
    fn permissions(&self) -> Permissions {
        self.permissions
    }

    fn read_text(&mut self, path: &str) -> Result<String, HostError> {
        self.permissions.check(Capability::Files)?;
        fs::read_to_string(self.path(path)).map_err(|e| failed(path, e))
    }

    fn write_text(&mut self, path: &str, text: &str) -> Result<(), HostError> {
        self.permissions.check(Capability::Files)?;
        let p = self.path(path);
        if let Some(dir) = p.parent() {
            fs::create_dir_all(dir).map_err(|e| failed(path, e))?;
        }
        fs::write(p, text).map_err(|e| failed(path, e))
    }

    fn copy_file(&mut self, from: &str, to: &str) -> Result<(), HostError> {
        self.permissions.check(Capability::Files)?;
        let dest = self.path(to);
        if let Some(dir) = dest.parent() {
            fs::create_dir_all(dir).map_err(|e| failed(to, e))?;
        }
        fs::copy(self.path(from), dest).map(|_| ()).map_err(|e| failed(&format!("copy {from} to {to}"), e))
    }

    fn extract_archive(&mut self, archive: &str, to: &str) -> Result<u64, HostError> {
        self.permissions.check(Capability::Files)?;
        extract_zip(&self.path(archive), &self.path(to)).map_err(|e| failed(&format!("extract {archive}"), e))
    }

    fn extract_archive_bytes(&mut self, archive: &[u8], to: &str) -> Result<u64, HostError> {
        self.permissions.check(Capability::Files)?;
        extract_zip_from(io::Cursor::new(archive), &self.path(to)).map_err(|e| failed("extract", e))
    }

    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Rows, HostError> {
        self.permissions.check(Capability::Database)?;
        self.database.query(sql, params)
    }

    fn http(&mut self, method: &str, url: &str, body: &str) -> Result<HttpResponse, HostError> {
        self.permissions.check(Capability::Network)?;
        http(&HttpRequest::plain(method, url, body))
    }

    fn http_job(&mut self, request: HttpRequest) -> Result<HttpJob, HostError> {
        self.permissions.check(Capability::Network)?;
        Ok(Box::new(move || http(&request)))
    }

    fn play_sound(&mut self, media: &str) -> Result<(), HostError> {
        self.permissions.check(Capability::Audio)?;
        if media.eq_ignore_ascii_case("beep") {
            return self.sound(|a| a.beep());
        }
        // Not one of the stack's media: a sound file on disk, which needs the files permission too.
        let missing = || HostError::Failed(format!("no sound named \"{media}\" in this stack"));
        if !self.permissions.allows(Capability::Files) {
            return Err(missing());
        }
        let bytes = fs::read(self.path(media)).map_err(|_| missing())?;
        self.play_media(media, &bytes)
    }

    fn play_media(&mut self, name: &str, bytes: &[u8]) -> Result<(), HostError> {
        self.permissions.check(Capability::Audio)?;
        if let Err(audio::AudioError::NotASound(why)) = audio::check(bytes) {
            return Err(HostError::Failed(format!("\"{name}\" is not a sound this player can play (WAV, MP3, Ogg Vorbis or FLAC): {why}")));
        }
        self.sound(|a| a.play(bytes))
    }

    fn stop_sounds(&mut self) {
        self.audio.stop();
    }

    fn find_program(&self, program: &str, beside: &Path) -> Option<PathBuf> {
        programs::find(program, beside)
    }

    fn start(&mut self, launch: &Launch) -> Result<Option<Box<dyn Running>>, HostError> {
        self.permissions.check(Capability::Programs)?;
        programs::start(launch)
    }

    fn can_call(&self) -> bool {
        look::is_there()
    }

    fn call(&mut self, own: Option<&Path>, name: &str, give: &[String]) -> Result<String, HostError> {
        self.permissions.check(needed_for(own, name))?;
        self.calls.call(own, name, give)
    }

    fn hear(&mut self, shortcuts: &[Shortcut]) -> Result<Vec<(Shortcut, String)>, HostError> {
        if !shortcuts.is_empty() {
            self.permissions.check(Capability::Shortcuts)?;
        }
        self.calls.hear(shortcuts)
    }

    fn pressed(&mut self) -> Result<Vec<Shortcut>, HostError> {
        self.calls.pressed()
    }

    fn own_calls(&self, file: &Path) -> Result<String, HostError> {
        look::own_calls(file, &self.base)
    }

    fn database(&mut self) -> Option<Vec<u8>> {
        self.database.bytes()
    }
}

/// Extracts the ZIP at `archive` into `to`; returns the number of files written. An entry whose
/// path would leave `to` (absolute, or with `..`) is an error, and nothing after it is written.
pub fn extract_zip(archive: &Path, to: &Path) -> io::Result<u64> {
    extract_zip_from(fs::File::open(archive)?, to)
}

/// The most files one extraction writes.
pub const MAX_EXTRACT_FILES: usize = 20_000;
/// The most bytes one extraction writes, all files together (a ZIP bomb stops here).
pub const MAX_EXTRACT_BYTES: u64 = 4 << 30;

/// [`extract_zip`] from any seekable reader (a file, or a stack's media in memory).
pub fn extract_zip_from(reader: impl io::Read + io::Seek, to: &Path) -> io::Result<u64> {
    extract_zip_limited(reader, to, MAX_EXTRACT_FILES, MAX_EXTRACT_BYTES)
}

fn extract_zip_limited(reader: impl io::Read + io::Seek, to: &Path, max_files: usize, max_bytes: u64) -> io::Result<u64> {
    let too_big = |what: String| io::Error::new(io::ErrorKind::InvalidData, what);
    let mut zip = zip::ZipArchive::new(reader).map_err(io::Error::other)?;
    if zip.len() > max_files {
        return Err(too_big(format!("the archive has {} entries; at most {max_files} are extracted", zip.len())));
    }
    let mut written = 0;
    let mut bytes = 0u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(io::Error::other)?;
        let Some(rel) = entry.enclosed_name() else {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!("entry {i} would extract outside the destination")));
        };
        let out = to.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(dir) = out.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut f = fs::File::create(&out)?;
        // Counted as written, not as the archive claims: a header can lie about sizes.
        let left = max_bytes - bytes;
        let n = io::copy(&mut io::Read::take(&mut entry, left + 1), &mut f)?;
        if n > left {
            drop(f);
            let _ = fs::remove_file(&out);
            return Err(too_big(format!("the archive unpacks to more than {} MB", max_bytes >> 20)));
        }
        bytes += n;
        written += 1;
    }
    Ok(written)
}

/// How often a request is sent on before it is given up.
#[cfg(feature = "http")]
const MOST_MOVES: u32 = 10;

#[cfg(feature = "http")]
fn http(request: &HttpRequest) -> Result<HttpResponse, HostError> {
    // A request never hangs a stack: 10 s to connect, 30 s in all. Bodies are read up to ureq's
    // 10 MB limit.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(if request.follow == Follow::Anywhere { MOST_MOVES } else { 0 })
        .timeout_connect(Some(std::time::Duration::from_secs(10)))
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .build()
        .into();
    let mut request = request.clone();
    for _ in 0..=MOST_MOVES {
        let mut response = send(&agent, &request)?;
        let status = response.status().as_u16();
        let to = matches!(status, 301 | 302 | 303 | 307 | 308).then(|| response.headers().get("location").and_then(|v| v.to_str().ok())).flatten();
        match (&request.follow, to) {
            (Follow::Never, Some(to)) => {
                return Err(HostError::Failed(format!(
                    "the server sends this address on to {to}; a secret is not sent on by itself, so if you trust that address, make it the source's"
                )));
            }
            (Follow::Within(hosts), Some(to)) => {
                let next = next_address(&request.url, to);
                let web = next.starts_with("http://") || next.starts_with("https://");
                if !web || !host_allowed(hosts, &next) {
                    return Err(HostError::Failed(format!(
                        "the server sends this address on to {next}, and this stack may only reach {}",
                        hosts.join(", ")
                    )));
                }
                request.url = next;
                // As browsers do: only 307 and 308 send the body again.
                if !matches!(status, 307 | 308) && request.method != "GET" {
                    request.method = "GET".into();
                    request.body.clear();
                    request.headers.retain(|(name, _)| !name.eq_ignore_ascii_case("content-type"));
                }
            }
            _ => {
                let body = response.body_mut().read_to_string().map_err(|e| failed(&request.url, e))?;
                return Ok(HttpResponse { status, body });
            }
        }
    }
    Err(HostError::Failed(format!("{}: sent on more than {MOST_MOVES} times", request.url)))
}

#[cfg(feature = "http")]
fn send(agent: &ureq::Agent, request: &HttpRequest) -> Result<ureq::http::Response<ureq::Body>, HostError> {
    fn with<B>(mut b: ureq::RequestBuilder<B>, headers: &[(String, String)]) -> ureq::RequestBuilder<B> {
        for (name, value) in headers {
            b = b.header(name.as_str(), value.as_str());
        }
        b
    }
    let HttpRequest { url, headers, body, .. } = request;
    let response = match request.method.to_ascii_uppercase().as_str() {
        "GET" => with(agent.get(url), headers).call(),
        "DELETE" => with(agent.delete(url), headers).call(),
        "POST" => with(agent.post(url), headers).send(body),
        "PUT" => with(agent.put(url), headers).send(body),
        "PATCH" => with(agent.patch(url), headers).send(body),
        other => return Err(HostError::Failed(format!("unsupported HTTP method {other}"))),
    };
    response.map_err(|e| failed(url, e))
}
#[cfg(not(feature = "http"))]
fn http(_: &HttpRequest) -> Result<HttpResponse, HostError> {
    Err(HostError::Unsupported("HTTP (built without the http feature)"))
}

/// The stack's SQLite database in a private temporary file while the stack is open.
struct Database {
    initial: Vec<u8>,
    #[cfg(feature = "sqlite")]
    open: Option<(PathBuf, rusqlite::Connection)>,
    dirty: bool,
}

impl Database {
    fn new(initial: Vec<u8>) -> Self {
        Database {
            initial,
            #[cfg(feature = "sqlite")]
            open: None,
            dirty: false,
        }
    }

    #[cfg(feature = "sqlite")]
    fn connection(&mut self) -> Result<&rusqlite::Connection, HostError> {
        if self.open.is_none() {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("hyperspace-{}-{n}.sqlite", std::process::id()));
            fs::write(&path, &self.initial).map_err(|e| failed("database", e))?;
            let conn = rusqlite::Connection::open(&path).map_err(|e| failed("database", e))?;
            self.open = Some((path, conn));
        }
        match &self.open {
            Some((_, conn)) => Ok(conn),
            None => Err(HostError::Failed("database did not open".into())),
        }
    }

    #[cfg(feature = "sqlite")]
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Rows, HostError> {
        // Anything but a plain SELECT may change the file (checked first: the connection borrows self).
        if !sql.trim_start().to_ascii_lowercase().starts_with("select") {
            self.dirty = true;
        }
        use rusqlite::types::{Value as Sql, ValueRef};
        let conn = self.connection()?;
        let mut stmt = conn.prepare(sql).map_err(|e| failed("SQL", e))?;
        let columns: Vec<String> = stmt.column_names().map(str::to_string).collect();
        let bind: Vec<Sql> = params
            .iter()
            .map(|v| match v {
                Value::Null => Sql::Null,
                Value::Bool(b) => Sql::Integer(i64::from(*b)),
                Value::Number(n) if n.fract() == 0.0 && n.abs() < 9e15 => Sql::Integer(*n as i64),
                Value::Number(n) => Sql::Real(*n),
                other => Sql::Text(other.as_text()),
            })
            .collect();
        let n = columns.len();
        let mut rows = stmt.query(rusqlite::params_from_iter(bind.iter())).map_err(|e| failed("SQL", e))?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(|e| failed("SQL", e))? {
            let mut cells = Vec::with_capacity(n);
            for i in 0..n {
                cells.push(match row.get_ref(i).map_err(|e| failed("SQL", e))? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(i) => Value::Number(i as f64),
                    ValueRef::Real(r) => Value::Number(r),
                    ValueRef::Text(t) => Value::Text(String::from_utf8_lossy(t).into_owned()),
                    ValueRef::Blob(b) => Value::Text(format!("<{} bytes>", b.len())),
                });
            }
            out.push(cells);
        }
        Ok(Rows { columns, rows: out })
    }

    #[cfg(not(feature = "sqlite"))]
    fn query(&mut self, _: &str, _: &[Value]) -> Result<Rows, HostError> {
        Err(HostError::Unsupported("SQLite (built without the sqlite feature)"))
    }

    /// The database's bytes when queries may have changed them.
    fn bytes(&mut self) -> Option<Vec<u8>> {
        if !self.dirty {
            return None;
        }
        #[cfg(feature = "sqlite")]
        if let Some((path, _)) = &self.open {
            return fs::read(path).ok();
        }
        None
    }
}

#[cfg(feature = "sqlite")]
impl Drop for Database {
    fn drop(&mut self) {
        if let Some((path, conn)) = self.open.take() {
            drop(conn);
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use hs_runtime::{Host, HostError, Permissions};

    use super::{DesktopHost, extract_zip};

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("hs-host-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn files_need_permission_and_resolve_against_the_stack_folder() {
        let dir = scratch("files");
        let mut host = DesktopHost::new(Permissions::SAFE, dir.clone(), Vec::new());
        assert!(matches!(host.write_text("a.txt", "hi"), Err(HostError::Denied(_))));
        host.set_permissions(Permissions { files: true, ..Permissions::SAFE });
        host.write_text("sub/a.txt", "hi").unwrap();
        host.copy_file("sub/a.txt", "b.txt").unwrap();
        assert_eq!(host.read_text("b.txt").unwrap(), "hi");
        assert!(dir.join("sub").join("a.txt").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn zip_extraction_writes_files_and_refuses_escapes() {
        let dir = scratch("zip");
        let good = dir.join("good.zip");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&good).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            z.start_file("app/readme.txt", opts).unwrap();
            z.write_all(b"hello").unwrap();
            z.start_file("app/bin/tool.txt", opts).unwrap();
            z.write_all(b"tool").unwrap();
            z.finish().unwrap();
        }
        assert_eq!(extract_zip(&good, &dir.join("out")).unwrap(), 2);
        assert_eq!(std::fs::read_to_string(dir.join("out/app/bin/tool.txt")).unwrap(), "tool");
        let bad = dir.join("bad.zip");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&bad).unwrap());
            z.start_file("../escape.txt", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"x").unwrap();
            z.finish().unwrap();
        }
        assert!(extract_zip(&bad, &dir.join("out2")).is_err());
        assert!(!dir.join("escape.txt").exists());
        // Limits: too many entries, or more bytes than allowed (the partial file is removed).
        let open = || std::fs::File::open(&good).unwrap();
        assert!(super::extract_zip_limited(open(), &dir.join("out3"), 1, 1 << 20).unwrap_err().to_string().contains("entries"));
        assert!(super::extract_zip_limited(open(), &dir.join("out4"), 10, 7).unwrap_err().to_string().contains("unpacks to more"));
        assert!(!dir.join("out4/app/bin/tool.txt").exists());
        assert_eq!(super::extract_zip_limited(open(), &dir.join("out5"), 10, 9).unwrap(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sounds_need_permission_and_must_be_sounds() {
        // None of these reach the sound output, so the test makes no noise.
        let dir = scratch("sound");
        let mut host = DesktopHost::new(Permissions::SAFE, dir.clone(), Vec::new());
        let err = host.play_sound("Gong").unwrap_err();
        assert!(err.to_string().contains("no sound named \"Gong\""), "{err}");
        assert!(matches!(host.play_media("x.wav", b"not a sound"), Err(HostError::Failed(m)) if m.contains("not a sound")));
        host.set_permissions(Permissions { files: true, ..Permissions::SAFE });
        assert!(host.play_sound("missing.wav").unwrap_err().to_string().contains("no sound named"));
        let mut deaf = DesktopHost::new(Permissions::default(), dir.clone(), Vec::new());
        assert!(matches!(deaf.play_sound("beep"), Err(HostError::Denied(_))));
        assert!(matches!(deaf.play_media("x.wav", b""), Err(HostError::Denied(_))));
        deaf.stop_sounds();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn the_stack_database_round_trips_through_bytes() {
        let mut host = DesktopHost::new(Permissions::SAFE, std::env::temp_dir(), Vec::new());
        assert_eq!(host.database(), None);
        host.query("CREATE TABLE items (name TEXT, qty INTEGER)", &[]).unwrap();
        host.query("INSERT INTO items VALUES (?1, ?2), ('bolt', 7)", &["nut".into(), hs_doc::Value::Number(3.0)]).unwrap();
        let rows = host.query("SELECT name, qty FROM items ORDER BY qty", &[]).unwrap();
        assert_eq!(rows.columns, vec!["name", "qty"]);
        assert_eq!(rows.rows[1], vec![hs_doc::Value::from("bolt"), hs_doc::Value::Number(7.0)]);
        let bytes = host.database().unwrap();
        assert!(bytes.starts_with(b"SQLite format 3"));
        // A new host on the saved bytes sees the rows.
        let mut again = DesktopHost::new(Permissions::SAFE, std::env::temp_dir(), bytes);
        assert_eq!(again.query("SELECT count(*) FROM items", &[]).unwrap().rows[0][0], hs_doc::Value::Number(2.0));
        let mut denied = DesktopHost::new(Permissions::default(), std::env::temp_dir(), Vec::new());
        assert!(matches!(denied.query("SELECT 1", &[]), Err(HostError::Denied(_))));
    }
}
