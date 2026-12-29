//! L6: syncing `.stack` files between devices through cloud storage.
//!
//! [`CloudSyncProvider`] is the whole contract: list the stacks in a remote place, pull one, push
//! one guarded by the revision it was based on (so two devices cannot silently overwrite each
//! other). Network access goes through [`Transport`], which the platform supplies (desktop: an
//! HTTP client; Android: the platform's), so the adapters themselves stay testable and portable.
//!
//! Status: the trait and [`MemoryProvider`] work; [`GitHubProvider`] and [`GoogleDriveProvider`]
//! are stubs that describe their endpoints and report [`SyncError::NotConfigured`] until a
//! transport and credentials are supplied.

use std::collections::BTreeMap;

/// A stack stored remotely.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteStack {
    /// Provider-specific location: a repository path, a Drive file id.
    pub key: String,
    /// Display name, e.g. `inventory.stack`.
    pub name: String,
    /// The revision the provider reports: a git blob SHA, a Drive version number.
    pub revision: String,
}

/// Why a sync operation failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SyncError {
    #[error("{provider} is not set up: {what}")]
    NotConfigured { provider: &'static str, what: &'static str },
    #[error("the remote copy changed (now {remote}); pull and merge first")]
    Conflict { remote: String },
    #[error("not found: {0}")]
    NotFound(String),
    #[error("network: {0}")]
    Network(String),
}

/// A place stacks can be synced with.
pub trait CloudSyncProvider {
    /// A stable id, e.g. `github`, `gdrive`.
    fn id(&self) -> &'static str;
    /// The stacks stored remotely.
    fn list(&mut self) -> Result<Vec<RemoteStack>, SyncError>;
    /// The bytes of a remote stack and their revision.
    fn pull(&mut self, key: &str) -> Result<(Vec<u8>, String), SyncError>;
    /// Uploads `bytes` as `name`. `base` is the revision the local copy came from (`None` for a new
    /// stack); a different remote revision is a [`SyncError::Conflict`]. Returns the new revision.
    fn push(&mut self, name: &str, bytes: &[u8], base: Option<&str>) -> Result<String, SyncError>;
}

/// An HTTP request a provider needs made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Makes HTTP requests for providers; supplied by the platform layer.
pub trait Transport {
    /// Status code and body.
    fn send(&mut self, request: &Request) -> Result<(u16, Vec<u8>), SyncError>;
}

/// An in-memory provider: tests, and the reference for the push/conflict rules.
#[derive(Clone, Debug, Default)]
pub struct MemoryProvider {
    files: BTreeMap<String, (Vec<u8>, u64)>,
}

impl CloudSyncProvider for MemoryProvider {
    fn id(&self) -> &'static str {
        "memory"
    }

    fn list(&mut self) -> Result<Vec<RemoteStack>, SyncError> {
        Ok(self.files.iter().map(|(k, (_, rev))| RemoteStack { key: k.clone(), name: k.clone(), revision: rev.to_string() }).collect())
    }

    fn pull(&mut self, key: &str) -> Result<(Vec<u8>, String), SyncError> {
        self.files.get(key).map(|(b, r)| (b.clone(), r.to_string())).ok_or_else(|| SyncError::NotFound(key.into()))
    }

    fn push(&mut self, name: &str, bytes: &[u8], base: Option<&str>) -> Result<String, SyncError> {
        let current = self.files.get(name).map(|(_, r)| r.to_string());
        if current.as_deref() != base {
            return Err(SyncError::Conflict { remote: current.unwrap_or_else(|| "absent".into()) });
        }
        let rev = self.files.get(name).map_or(1, |(_, r)| r + 1);
        self.files.insert(name.into(), (bytes.to_vec(), rev));
        Ok(rev.to_string())
    }
}

/// Stacks in a GitHub repository folder, through the REST contents API
/// (`GET/PUT /repos/{owner}/{repo}/contents/{path}`, the blob SHA as the revision).
pub struct GitHubProvider {
    pub owner: String,
    pub repo: String,
    /// Folder inside the repository, e.g. `stacks`.
    pub folder: String,
    pub branch: String,
    transport: Option<Box<dyn Transport>>,
    token: Option<String>,
}

impl GitHubProvider {
    pub fn new(owner: impl Into<String>, repo: impl Into<String>, folder: impl Into<String>) -> GitHubProvider {
        GitHubProvider { owner: owner.into(), repo: repo.into(), folder: folder.into(), branch: "main".into(), transport: None, token: None }
    }

    /// Supplies the HTTP transport and a token (kept in memory only; the platform stores it).
    pub fn connect(&mut self, transport: Box<dyn Transport>, token: String) {
        self.transport = Some(transport);
        self.token = Some(token);
    }

    /// The contents-API URL for `name`.
    pub fn contents_url(&self, name: &str) -> String {
        format!("https://api.github.com/repos/{}/{}/contents/{}/{}?ref={}", self.owner, self.repo, self.folder.trim_matches('/'), name, self.branch)
    }

    fn ready(&self) -> Result<(), SyncError> {
        if self.transport.is_none() || self.token.is_none() {
            return Err(SyncError::NotConfigured { provider: "GitHub", what: "no transport or token" });
        }
        Err(SyncError::NotConfigured { provider: "GitHub", what: "the contents API adapter is not written yet" })
    }
}

impl CloudSyncProvider for GitHubProvider {
    fn id(&self) -> &'static str {
        "github"
    }
    fn list(&mut self) -> Result<Vec<RemoteStack>, SyncError> {
        self.ready().map(|()| Vec::new())
    }
    fn pull(&mut self, _key: &str) -> Result<(Vec<u8>, String), SyncError> {
        self.ready().map(|()| (Vec::new(), String::new()))
    }
    fn push(&mut self, _name: &str, _bytes: &[u8], _base: Option<&str>) -> Result<String, SyncError> {
        self.ready().map(|()| String::new())
    }
}

/// Stacks in a Google Drive folder, through the Drive v3 REST API (files.list with the folder as
/// parent, files.get `alt=media`, files.update with the version as the revision).
pub struct GoogleDriveProvider {
    pub folder_id: String,
    transport: Option<Box<dyn Transport>>,
    token: Option<String>,
}

impl GoogleDriveProvider {
    pub fn new(folder_id: impl Into<String>) -> GoogleDriveProvider {
        GoogleDriveProvider { folder_id: folder_id.into(), transport: None, token: None }
    }

    /// Supplies the HTTP transport and an OAuth access token.
    pub fn connect(&mut self, transport: Box<dyn Transport>, token: String) {
        self.transport = Some(transport);
        self.token = Some(token);
    }

    fn ready(&self) -> Result<(), SyncError> {
        if self.transport.is_none() || self.token.is_none() {
            return Err(SyncError::NotConfigured { provider: "Google Drive", what: "no transport or token" });
        }
        Err(SyncError::NotConfigured { provider: "Google Drive", what: "the Drive v3 adapter is not written yet" })
    }
}

impl CloudSyncProvider for GoogleDriveProvider {
    fn id(&self) -> &'static str {
        "gdrive"
    }
    fn list(&mut self) -> Result<Vec<RemoteStack>, SyncError> {
        self.ready().map(|()| Vec::new())
    }
    fn pull(&mut self, _key: &str) -> Result<(Vec<u8>, String), SyncError> {
        self.ready().map(|()| (Vec::new(), String::new()))
    }
    fn push(&mut self, _name: &str, _bytes: &[u8], _base: Option<&str>) -> Result<String, SyncError> {
        self.ready().map(|()| String::new())
    }
}

#[cfg(test)]
mod tests {
    use super::{CloudSyncProvider, GitHubProvider, GoogleDriveProvider, MemoryProvider, SyncError};

    #[test]
    fn memory_provider_guards_pushes_with_revisions() {
        let mut m = MemoryProvider::default();
        let r1 = m.push("a.stack", b"one", None).unwrap();
        assert!(matches!(m.push("a.stack", b"two", None), Err(SyncError::Conflict { .. })));
        let r2 = m.push("a.stack", b"two", Some(&r1)).unwrap();
        assert!(matches!(m.push("a.stack", b"three", Some(&r1)), Err(SyncError::Conflict { .. })));
        assert_eq!(m.pull("a.stack").unwrap(), (b"two".to_vec(), r2));
        assert_eq!(m.list().unwrap().len(), 1);
    }

    #[test]
    fn stubs_say_they_are_not_configured() {
        let mut g = GitHubProvider::new("me", "stacks", "shared/");
        assert_eq!(g.contents_url("a.stack"), "https://api.github.com/repos/me/stacks/contents/shared/a.stack?ref=main");
        assert!(matches!(g.list(), Err(SyncError::NotConfigured { .. })));
        assert!(matches!(GoogleDriveProvider::new("folder").pull("x"), Err(SyncError::NotConfigured { .. })));
    }
}
