//! Host functions: everything a stack can do outside itself, behind permissions.
//!
//! A stack's logic never calls the OS directly. It asks the [`Host`], and every method checks the
//! matching [`Capability`] first. The desktop app grants capabilities per stack (the user
//! confirms an installer's file access once); a stack opened from the internet starts with none.

use std::path::{Path, PathBuf};

use hs_doc::Value;

use crate::shortcut::Shortcut;

/// A kind of access a stack may be granted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Capability {
    /// Read and write files, copy them, extract archives.
    Files,
    /// HTTP requests.
    Network,
    /// The stack's own `data.sqlite`.
    Database,
    /// Play sounds.
    Audio,
    /// Start the programs the person has allowed, one by one.
    Programs,
    /// See which programs run and which windows are open ([`crate::calls::KNOWN`]).
    Look,
    /// Bring windows of other programs to the front, move, size, minimize and close them.
    Windows,
    /// Hear shortcuts while another program is in front ([`crate::shortcut`]).
    Shortcuts,
}

impl Capability {
    pub fn name(self) -> &'static str {
        match self {
            Capability::Files => "files",
            Capability::Network => "network",
            Capability::Database => "database",
            Capability::Audio => "audio",
            Capability::Programs => "programs",
            Capability::Look => "other programs and windows",
            Capability::Windows => "other programs' windows",
            Capability::Shortcuts => "shortcuts",
        }
    }
}

/// What a stack has been allowed to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Permissions {
    pub files: bool,
    pub network: bool,
    pub database: bool,
    pub audio: bool,
    pub programs: bool,
    pub look: bool,
    pub windows: bool,
    pub shortcuts: bool,
}

impl Permissions {
    /// A stack's own database and sound; no files, no network.
    pub const SAFE: Permissions = Permissions { database: true, audio: true, ..Permissions::NONE };
    /// Nothing at all.
    pub const NONE: Permissions =
        Permissions { files: false, network: false, database: false, audio: false, programs: false, look: false, windows: false, shortcuts: false };

    pub fn allows(self, c: Capability) -> bool {
        match c {
            Capability::Files => self.files,
            Capability::Network => self.network,
            Capability::Database => self.database,
            Capability::Audio => self.audio,
            Capability::Programs => self.programs,
            Capability::Look => self.look,
            Capability::Windows => self.windows,
            Capability::Shortcuts => self.shortcuts,
        }
    }

    /// `Ok` when `c` is allowed, else [`HostError::Denied`].
    pub fn check(self, c: Capability) -> Result<(), HostError> {
        if self.allows(c) { Ok(()) } else { Err(HostError::Denied(c)) }
    }
}

/// Why a host function failed.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum HostError {
    #[error("this stack is not allowed {} access", .0.name())]
    Denied(Capability),
    #[error("{0}")]
    Failed(String),
    #[error("not available on this platform: {0}")]
    Unsupported(&'static str),
}

/// The result rows of a query: column names, then one row of values per result row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rows {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
}

/// An HTTP response.
#[derive(Clone, Debug, PartialEq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

/// An HTTP request. It has no `Debug`: its headers, address and body may hold a person's secrets.
#[derive(Clone)]
pub struct HttpRequest {
    /// `GET`, `POST`, `PUT`, `PATCH` or `DELETE`.
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub follow: Follow,
}

/// Whether a request goes on to another address when the server says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Follow {
    Anywhere,
    /// Only to these hosts ([`host_allowed`]): a stack that lists the hosts it may reach is not
    /// sent elsewhere by one of them.
    Within(Vec<String>),
    /// For a request that carries a secret: the secret would go along, to a server the person did
    /// not give it for.
    Never,
}

impl Follow {
    /// How a request without secrets goes on, for a stack that lists `hosts` (none: any).
    pub fn for_hosts(hosts: &[String]) -> Follow {
        if hosts.is_empty() { Follow::Anywhere } else { Follow::Within(hosts.to_vec()) }
    }
}

impl HttpRequest {
    /// A request with no headers of its own.
    pub fn plain(method: &str, url: &str, body: &str) -> HttpRequest {
        HttpRequest { method: method.into(), url: url.into(), headers: Vec::new(), body: body.into(), follow: Follow::Anywhere }
    }
}

/// The address a reply from `from` sends on to with `Location: to`, which may be a whole address,
/// `//host/path`, `/path`, or a path beside `from`'s.
pub fn next_address(from: &str, to: &str) -> String {
    let (from, to) = (from.trim(), to.trim());
    let whole = to.split_once("://").is_some_and(|(scheme, _)| !scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphanumeric()));
    if whole {
        return to.to_string();
    }
    let Some((scheme, rest)) = from.split_once("://") else { return to.to_string() };
    if to.starts_with("//") {
        return format!("{scheme}:{to}");
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (server, path) = rest.split_at(end);
    let path = path.split(['?', '#']).next().unwrap_or_default();
    if to.starts_with('/') {
        return format!("{scheme}://{server}{to}");
    }
    if to.starts_with('?') {
        return format!("{scheme}://{server}{path}{to}");
    }
    let folder = path.rsplit_once('/').map_or("", |(f, _)| f);
    format!("{scheme}://{server}{folder}/{to}")
}

/// An HTTP request made ready to run on another thread ([`Host::http_job`]): the permission was
/// checked when it was made, and calling it does the request.
pub type HttpJob = Box<dyn FnOnce() -> Result<HttpResponse, HostError> + Send>;

/// A program to be started: its file, what it is given, one thing each, and the folder it works in. No shell
/// is between them, so nothing in what it is given means anything to anybody but the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    pub give: Vec<String>,
    pub folder: PathBuf,
    /// It has a window of its own and is left to the person: nobody listens to it, and it outlives the stack.
    pub on_its_own: bool,
}

/// Something heard from a program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    /// What it said, as it came: a line may come in pieces.
    Said(Vec<u8>),
    /// The same on the way programs have for what goes wrong.
    Trouble(Vec<u8>),
    /// It has ended, with this number; none when it was ended by force. Nothing comes after it.
    Ended(Option<i32>),
}

/// A program that was started. Dropping it ends the program, and whatever that has started.
pub trait Running: Send {
    /// What was heard since this was last asked; never waits for more.
    fn heard(&mut self) -> Vec<Heard>;
    /// Tells it `text`, as if it were typed. It is told as it listens; this does not wait for it.
    fn tell(&mut self, text: &str) -> Result<(), HostError>;
    /// There is nothing more to tell it. Many programs only begin then.
    fn no_more(&mut self);
    /// Ends it, and whatever it has started.
    fn stop(&mut self);
}

/// The outside world, as a stack sees it. Implementations check [`Host::permissions`] first.
pub trait Host {
    fn permissions(&self) -> Permissions;
    fn read_text(&mut self, path: &str) -> Result<String, HostError>;
    fn write_text(&mut self, path: &str, text: &str) -> Result<(), HostError>;
    fn copy_file(&mut self, from: &str, to: &str) -> Result<(), HostError>;
    /// Extracts a ZIP archive into `to`; returns the number of files written.
    fn extract_archive(&mut self, archive: &str, to: &str) -> Result<u64, HostError>;
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Rows, HostError>;
    fn http(&mut self, method: &str, url: &str, body: &str) -> Result<HttpResponse, HostError>;
    /// A request as a job for another thread, so a slow server never stalls the app (a live data
    /// source refreshing). The permission is checked now. By default the request is done now too,
    /// and the job only hands back its result; one with headers needs a host that can send them.
    fn http_job(&mut self, request: HttpRequest) -> Result<HttpJob, HostError> {
        if !request.headers.is_empty() {
            self.permissions().check(Capability::Network)?;
            return Err(HostError::Unsupported("signing in to a web service"));
        }
        let response = self.http(&request.method, &request.url, &request.body)?;
        Ok(Box::new(move || Ok(response)))
    }
    /// Plays a sound the stack does not hold: `beep`, or (with the files permission too) a sound
    /// file's path.
    fn play_sound(&mut self, media: &str) -> Result<(), HostError>;
    /// Plays one of the stack's own media, `name` holding `bytes` (a WAV, MP3, Ogg Vorbis or FLAC file).
    /// Sounds overlap; [`Host::stop_sounds`] ends them all.
    fn play_media(&mut self, _name: &str, _bytes: &[u8]) -> Result<(), HostError> {
        self.permissions().check(Capability::Audio)?;
        Err(HostError::Unsupported("sound"))
    }
    /// Stops every sound this stack started (`play stop`).
    fn stop_sounds(&mut self) {}
    /// Extracts a ZIP held in memory (one of the stack's media) into `to`.
    fn extract_archive_bytes(&mut self, _archive: &[u8], _to: &str) -> Result<u64, HostError> {
        self.permissions().check(Capability::Files)?;
        Err(HostError::Unsupported("extracting archives"))
    }
    /// The file of the program called `program`: a name this computer knows, or a path, from the folder `beside`
    /// when it is not a whole one. It starts nothing and says only whether it is there.
    fn find_program(&self, _program: &str, _beside: &Path) -> Option<PathBuf> {
        None
    }
    /// Starts a program. One that is on its own ([`Launch::on_its_own`]) is not given back.
    fn start(&mut self, _launch: &Launch) -> Result<Option<Box<dyn Running>>, HostError> {
        self.permissions().check(Capability::Programs)?;
        Err(HostError::Unsupported("starting programs"))
    }
    /// Whether calls can be made here at all: what they are written in is on this computer.
    fn can_call(&self) -> bool {
        false
    }
    /// Calls the function `name`, one of [`crate::calls::KNOWN`] or, with `own`, one in that file, and waits a moment for
    /// what it gives. A yes is `1`.
    fn call(&mut self, own: Option<&Path>, name: &str, _give: &[String]) -> Result<String, HostError> {
        self.permissions().check(needed_for(own, name))?;
        Err(HostError::Unsupported("asking about other programs"))
    }
    /// Hears these shortcuts from now on, whatever program is in front, and no others; with none, nothing. What cannot
    /// be heard comes back, each with why.
    fn hear(&mut self, shortcuts: &[Shortcut]) -> Result<Vec<(Shortcut, String)>, HostError> {
        if shortcuts.is_empty() {
            return Ok(Vec::new());
        }
        self.permissions().check(Capability::Shortcuts)?;
        Err(HostError::Unsupported("shortcuts in other programs"))
    }
    /// Those pressed since this was last asked; never waits. An error once nothing is heard any more.
    fn pressed(&mut self) -> Result<Vec<Shortcut>, HostError> {
        Ok(Vec::new())
    }
    /// What is written in the file of a stack's own calls. It is only read, to see which there are.
    fn own_calls(&self, _file: &Path) -> Result<String, HostError> {
        Err(HostError::Unsupported("calls of one's own"))
    }
    /// The stack database's bytes when queries may have changed them since it was opened, for
    /// saving into the `.stack` file; `None` when unchanged (or there is no database).
    fn database(&mut self) -> Option<Vec<u8>> {
        None
    }
}

/// What a person has to have allowed for a call ([`Host::call`]).
pub fn needed_for(own: Option<&Path>, name: &str) -> Capability {
    match (own, crate::calls::known(name).map(|c| c.group)) {
        (Some(_), _) => Capability::Programs,
        (None, Some(crate::calls::Group::Windows)) => Capability::Windows,
        (None, _) => Capability::Look,
    }
}

/// The host part of `url` (`https://user@Api.Example.com:8443/x?y` gives `Api.Example.com`).
pub fn url_host(url: &str) -> Option<&str> {
    let rest = url.trim().split_once("://").map_or(url.trim(), |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = if host.starts_with('[') { host.split_inclusive(']').next()? } else { host.split(':').next()? };
    (!host.is_empty()).then_some(host)
}

/// Whether a stack whose `hosts` list is `allowed` may reach `url`: an empty list allows any host;
/// otherwise the host must equal an entry, or end in `.example.com` for an entry `*.example.com`.
/// Case does not matter.
pub fn host_allowed(allowed: &[String], url: &str) -> bool {
    if allowed.is_empty() {
        return true;
    }
    let Some(host) = url_host(url).map(str::to_ascii_lowercase) else { return false };
    allowed.iter().map(|a| a.trim().to_ascii_lowercase()).any(|a| match a.strip_prefix("*.") {
        Some(domain) => host.ends_with(&format!(".{domain}")),
        None => host == a,
    })
}

/// A host that allows nothing: for tests, previews and untrusted stacks.
#[derive(Clone, Copy, Debug, Default)]
pub struct DenyAll;

impl Host for DenyAll {
    fn permissions(&self) -> Permissions {
        Permissions::default()
    }
    fn read_text(&mut self, _: &str) -> Result<String, HostError> {
        Err(HostError::Denied(Capability::Files))
    }
    fn write_text(&mut self, _: &str, _: &str) -> Result<(), HostError> {
        Err(HostError::Denied(Capability::Files))
    }
    fn copy_file(&mut self, _: &str, _: &str) -> Result<(), HostError> {
        Err(HostError::Denied(Capability::Files))
    }
    fn extract_archive(&mut self, _: &str, _: &str) -> Result<u64, HostError> {
        Err(HostError::Denied(Capability::Files))
    }
    fn query(&mut self, _: &str, _: &[Value]) -> Result<Rows, HostError> {
        Err(HostError::Denied(Capability::Database))
    }
    fn http(&mut self, _: &str, _: &str, _: &str) -> Result<HttpResponse, HostError> {
        Err(HostError::Denied(Capability::Network))
    }
    fn play_sound(&mut self, _: &str) -> Result<(), HostError> {
        Err(HostError::Denied(Capability::Audio))
    }
}

#[cfg(test)]
mod tests {
    use super::{Capability, DenyAll, Host, HostError, Permissions};

    #[test]
    fn permissions_gate_capabilities() {
        assert!(Permissions::SAFE.check(Capability::Database).is_ok());
        assert_eq!(Permissions::SAFE.check(Capability::Files), Err(HostError::Denied(Capability::Files)));
        assert_eq!(HostError::Denied(Capability::Network).to_string(), "this stack is not allowed network access");
        assert!(DenyAll.http("GET", "https://example.com", "").is_err());
    }

    #[test]
    fn a_reply_sends_on_to_whole_and_partial_addresses() {
        use super::next_address;
        let from = "https://api.example.com:8443/v1/now?city=Oslo";
        for (to, next) in [
            ("https://other.org/x", "https://other.org/x"),
            ("//other.org/x", "https://other.org/x"),
            ("/v2/now", "https://api.example.com:8443/v2/now"),
            ("later", "https://api.example.com:8443/v1/later"),
            ("?city=Rome", "https://api.example.com:8443/v1/now?city=Rome"),
            ("/go?to=http://x.org", "https://api.example.com:8443/go?to=http://x.org"),
        ] {
            assert_eq!(next_address(from, to), next, "{to}");
        }
        assert_eq!(next_address("http://x.org", "a"), "http://x.org/a");
        assert_eq!(next_address("http://x.org?q=a/b", "/c"), "http://x.org/c");
    }

    #[test]
    fn hosts_lists_limit_where_a_stack_reaches() {
        use super::{host_allowed, url_host};
        assert_eq!(url_host("https://user@Api.Example.com:8443/x?y"), Some("Api.Example.com"));
        assert_eq!(url_host("http://example.com"), Some("example.com"));
        assert_eq!(url_host("example.com/path"), Some("example.com"));
        assert_eq!(url_host("https:///nothing"), None);
        let list = vec!["api.example.com".to_string(), "*.cdn.net".to_string()];
        assert!(host_allowed(&[], "https://anywhere.org"));
        assert!(host_allowed(&list, "https://API.example.com/v1"));
        assert!(host_allowed(&list, "https://img.cdn.net/a.png"));
        assert!(!host_allowed(&list, "https://cdn.net/a.png"));
        assert!(!host_allowed(&list, "https://example.com"));
        assert!(!host_allowed(&list, "https://api.example.com.evil.org"));
        assert!(!host_allowed(&list, "https://evil.org/?https://api.example.com"));
        assert!(!host_allowed(&list, "https://api.example.com@evil.org/"));
    }
}
