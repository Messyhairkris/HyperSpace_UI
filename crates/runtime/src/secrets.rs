//! Where a person's keys and passwords are kept: on their computer, apart from every stack.
//!
//! A secret belongs to one stack *and* one server. A stack that is changed to ask another server,
//! or another stack naming the same secret, does not get it: the person is asked again, and sees
//! for which server. Nothing here is a command, so no script, rule or agent can read one, give one
//! or send one elsewhere; only a front end does, when the person types it.

use std::collections::BTreeMap;

use crate::host::url_host;

/// Which secret: the stack (its file), the server it is sent to and its name, capitals aside.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SecretId {
    pub stack: String,
    /// As [`origin`] gives it.
    pub origin: String,
    pub name: String,
}

/// A place secrets are kept. Errors are words for the person.
pub trait Secrets {
    fn read(&mut self, id: &SecretId) -> Result<Option<String>, String>;
    fn keep(&mut self, id: &SecretId, value: &str) -> Result<(), String>;
    fn forget(&mut self, id: &SecretId) -> Result<(), String>;
    /// Where that is, to finish "Kept …".
    fn place(&self) -> &'static str;
}

/// Secrets held while the program runs, and nowhere else.
#[derive(Default)]
pub struct InMemory(BTreeMap<SecretId, String>);

impl Secrets for InMemory {
    fn read(&mut self, id: &SecretId) -> Result<Option<String>, String> {
        Ok(self.0.get(id).cloned())
    }

    fn keep(&mut self, id: &SecretId, value: &str) -> Result<(), String> {
        self.0.insert(id.clone(), value.to_string());
        Ok(())
    }

    fn forget(&mut self, id: &SecretId) -> Result<(), String> {
        self.0.remove(id);
        Ok(())
    }

    fn place(&self) -> &'static str {
        "in memory until the program closes"
    }
}

/// The server `url` speaks to: scheme, host, and the port when it is not the usual one, in small
/// letters (`https://api.example.com`, `http://127.0.0.1:8123`). `None` unless http or https.
pub fn origin(url: &str) -> Option<String> {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let usual = match scheme.as_str() {
        "http" => "80",
        "https" => "443",
        _ => return None,
    };
    let host = url_host(url)?.to_ascii_lowercase();
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let after = authority.get(host.len()..)?;
    let port = after.strip_prefix(':').filter(|p| !p.is_empty() && *p != usual);
    Some(match port {
        Some(p) => format!("{scheme}://{host}:{p}"),
        None => format!("{scheme}://{host}"),
    })
}

/// Whether what is sent to `origin` can be read on the way: plain http to another computer.
pub fn travels_open(origin: &str) -> bool {
    let Some(host) = origin.strip_prefix("http://").and_then(|_| url_host(origin)) else { return false };
    !(host == "localhost" || host == "[::1]" || host.starts_with("127.") || host.ends_with(".localhost"))
}

#[cfg(test)]
mod tests {
    use super::{InMemory, SecretId, Secrets, origin, travels_open};

    #[test]
    fn an_origin_is_scheme_host_and_an_unusual_port() {
        assert_eq!(origin("https://API.example.com/v1?key={{k}}").as_deref(), Some("https://api.example.com"));
        assert_eq!(origin("https://api.example.com:443/x").as_deref(), Some("https://api.example.com"));
        assert_eq!(origin("HTTP://127.0.0.1:8123/api").as_deref(), Some("http://127.0.0.1:8123"));
        assert_eq!(origin("https://me@api.example.com:8443").as_deref(), Some("https://api.example.com:8443"));
        assert_eq!(origin("https://good.example@evil.org/").as_deref(), Some("https://evil.org"));
        assert_eq!(origin("http://[::1]:99/").as_deref(), Some("http://[::1]:99"));
        for none in ["ftp://x.org", "x.org", "https:///nothing", ""] {
            assert_eq!(origin(none), None, "{none}");
        }
    }

    #[test]
    fn only_plain_http_to_another_computer_travels_open() {
        assert!(travels_open("http://homeassistant.local:8123"));
        assert!(travels_open("http://localhost.evil.org"));
        for closed in ["https://api.example.com", "http://127.0.0.1:80", "http://localhost:3000", "http://[::1]:99"] {
            assert!(!travels_open(closed), "{closed}");
        }
    }

    #[test]
    fn each_stack_and_server_has_its_own() {
        let id = |stack: &str, origin: &str| SecretId { stack: stack.into(), origin: origin.into(), name: "k".into() };
        let mut m = InMemory::default();
        m.keep(&id("a", "https://x"), "one").unwrap();
        assert_eq!(m.read(&id("a", "https://x")).unwrap().as_deref(), Some("one"));
        assert_eq!(m.read(&id("b", "https://x")).unwrap(), None);
        assert_eq!(m.read(&id("a", "https://y")).unwrap(), None);
        m.forget(&id("a", "https://x")).unwrap();
        assert_eq!(m.read(&id("a", "https://x")).unwrap(), None);
    }
}
