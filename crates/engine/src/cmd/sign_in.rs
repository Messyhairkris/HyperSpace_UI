//! How a data source's request is put together, and what of it may be seen.
//!
//! The stack names its secrets (`{{weather key}}`, see [`hs_doc::source`]); the person gives them
//! to this computer ([`Session::keep_secret`], never a command) for one server each. They meet only
//! in [`request`], as the request is sent. Everything said about it afterwards - an error, the
//! request and reply shown when one fails, the trace - goes through [`mask`] first.

use hs_doc::DataSource;
use hs_doc::source::{Header, Method, SignIn, fill, pieces, same_secret};
use hs_runtime::host::{Follow, HttpRequest};
use hs_runtime::secrets::{origin, travels_open};
use serde_json::Value as Json;

use super::params::opt_str;
use crate::{EngineError, Result, Session};

/// What stands in for a secret wherever text is shown.
const HIDDEN: &str = "\u{2022}\u{2022}\u{2022}\u{2022}";

/// One secret a source needs, and whether this computer has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    pub name: String,
    /// The server it is for (`https://api.example.com`).
    pub origin: String,
    pub kept: bool,
}

/// The secrets `src` needs, with whether this computer has each for this stack and server.
pub fn needs(s: &mut Session, src: &DataSource) -> Vec<Need> {
    let Some(origin) = origin(&src.url) else { return Vec::new() };
    let names = src.secrets();
    names
        .into_iter()
        .map(|name| {
            let kept = s.secret(&origin, &name).is_ok_and(|v| v.is_some());
            Need { name, origin: origin.clone(), kept }
        })
        .collect()
}

/// The secrets the source called `name` still lacks here; none when there is no such source.
pub fn missing(s: &mut Session, name: &str) -> Vec<Need> {
    let found = s.stack().sources.iter().find(|d| d.name.eq_ignore_ascii_case(name.trim())).cloned();
    found.map(|src| needs(s, &src).into_iter().filter(|n| !n.kept).collect()).unwrap_or_default()
}

/// Text for the part of an address after the server's name: everything but letters, digits and
/// `-._~` as `%XX`, so a secret can change nothing else in it.
fn percent(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Text for the inside of a JSON string.
fn json_inside(text: &str) -> String {
    let quoted = Json::from(text).to_string();
    quoted.get(1..quoted.len().saturating_sub(1)).unwrap_or_default().to_string()
}

/// What a body is, when the stack does not say with a `Content-Type` header.
fn kind_of(body: &str) -> &'static str {
    match body.trim_start().chars().next() {
        Some('{' | '[') => "application/json",
        _ if body.contains('=') && !body.trim().contains(char::is_whitespace) => "application/x-www-form-urlencoded",
        _ => "text/plain; charset=utf-8",
    }
}

fn header<'a>(src: &'a DataSource, name: &str) -> Option<&'a str> {
    src.headers.iter().find(|h| h.name.trim().eq_ignore_ascii_case(name)).map(|h| h.value.as_str())
}

/// The body's kind as it will be sent.
fn body_kind(src: &DataSource) -> String {
    header(src, "Content-Type").map_or_else(|| kind_of(&src.body).to_string(), str::to_string)
}

/// The request `src` makes, its secrets put in where they are named: as they are in headers, and
/// written so that they stay one value in an address, a JSON body and a form.
pub(crate) fn request(s: &mut Session, src: &DataSource) -> Result<HttpRequest> {
    let origin = origin(&src.url).ok_or_else(|| EngineError::Refused(format!("`{}` is not an http or https address", src.url)))?;
    let mut held: Vec<(String, String)> = Vec::new();
    let mut lacking = Vec::new();
    for name in src.secrets() {
        match s.secret(&origin, &name).map_err(EngineError::Refused)? {
            Some(value) => held.push((name, value)),
            None => lacking.push(format!("\u{201c}{name}\u{201d}")),
        }
    }
    if !lacking.is_empty() {
        return Err(EngineError::Refused(format!(
            "it needs {} to sign in to {origin}, which this computer does not have for this stack",
            lacking.join(" and ")
        )));
    }
    let value = |name: &str| held.iter().find(|(n, _)| same_secret(n, name)).map(|(_, v)| v.clone()).unwrap_or_default();
    let mut headers: Vec<(String, String)> = Vec::new();
    match &src.sign_in {
        Some(SignIn::Bearer { token }) => headers.push(("Authorization".into(), format!("Bearer {}", fill(token, value)))),
        Some(SignIn::Basic { user, password }) => {
            let pair = format!("{}:{}", fill(user, value), fill(password, value));
            headers.push(("Authorization".into(), format!("Basic {}", hs_format::base64(pair.as_bytes()))));
        }
        None => {}
    }
    headers.extend(src.headers.iter().map(|h| (h.name.trim().to_string(), fill(&h.value, value))));
    let mut body = String::new();
    if src.method == Method::Post {
        let kind = body_kind(src).to_ascii_lowercase();
        if header(src, "Content-Type").is_none() {
            headers.push(("Content-Type".into(), kind.clone()));
        }
        body = fill(&src.body, |name| {
            if kind.contains("json") {
                json_inside(&value(name))
            } else if kind.contains("form-urlencoded") {
                percent(&value(name))
            } else {
                value(name)
            }
        });
    }
    let url = fill(src.url.trim(), |name| percent(&value(name)));
    let follow = if held.is_empty() { Follow::for_hosts(&s.stack().hosts) } else { Follow::Never };
    Ok(HttpRequest { method: src.method.name().into(), url, headers, body, follow })
}

/// The request as the stack has it, for a person to read: the names of its secrets, never them.
pub(crate) fn describe(src: &DataSource) -> String {
    let mut lines = vec![format!("{} {}", src.method.name(), src.url.trim())];
    match &src.sign_in {
        Some(SignIn::Bearer { token }) => lines.push(format!("Authorization: Bearer {token}")),
        Some(SignIn::Basic { user, password }) => lines.push(format!("Authorization: Basic {user}:{password}")),
        None => {}
    }
    lines.extend(src.headers.iter().map(|h| format!("{}: {}", h.name.trim(), h.value)));
    if src.method == Method::Post {
        if header(src, "Content-Type").is_none() {
            lines.push(format!("Content-Type: {}", body_kind(src)));
        }
        lines.push(String::new());
        lines.push(src.body.clone());
    }
    lines.join("\n")
}

/// `text` without any of `src`'s secrets, however the request wrote them: a server may repeat in
/// its reply what it was sent, and a failed request may name its address.
pub(crate) fn mask(s: &mut Session, src: &DataSource, text: &str) -> String {
    let Some(origin) = origin(&src.url) else { return text.to_string() };
    let mut values: Vec<(String, String)> = Vec::new();
    for name in src.secrets() {
        if let Ok(Some(v)) = s.secret(&origin, &name) {
            values.push((name, v));
        }
    }
    let mut shapes: Vec<String> = values.iter().flat_map(|(_, v)| [v.clone(), percent(v), json_inside(v)]).collect();
    if let Some(SignIn::Basic { user, password }) = &src.sign_in {
        let value = |name: &str| values.iter().find(|(n, _)| same_secret(n, name)).map(|(_, v)| v.clone()).unwrap_or_default();
        shapes.push(hs_format::base64(format!("{}:{}", fill(user, value), fill(password, value)).as_bytes()));
    }
    // The longest first, so none is left half shown because a shorter one was part of it.
    shapes.retain(|v| !v.is_empty());
    shapes.sort_by_key(|v| std::cmp::Reverse(v.len()));
    shapes.dedup();
    shapes.iter().fold(text.to_string(), |text, v| text.replace(v.as_str(), HIDDEN))
}

/// Where a key looks written into the stack itself, where everyone who gets the stack can read it:
/// a header or a part of the address whose name says key, token, password or the like, with a value
/// that names no secret.
pub(crate) fn written_keys(src: &DataSource) -> Vec<String> {
    let telling = |name: &str| {
        let n = name.to_ascii_lowercase();
        let n = n.trim().replace(['-', '_'], "");
        ["key", "token", "secret", "password", "authorization", "appid"].iter().any(|w| n.ends_with(w))
    };
    let literal = |value: &str| !value.trim().is_empty() && !pieces(value).iter().any(|p| matches!(p, hs_doc::source::Piece::Secret(_)));
    let mut out: Vec<String> =
        src.headers.iter().filter(|h| telling(&h.name) && literal(&h.value)).map(|h| format!("the header {}", h.name.trim())).collect();
    let query = src.url.split_once('?').map_or("", |(_, q)| q);
    out.extend(
        query
            .split('&')
            .filter_map(|part| part.split_once('='))
            .filter(|(k, v)| telling(k) && literal(v))
            .map(|(k, _)| format!("`{k}` in the address")),
    );
    let authority = src.url.split_once("://").map_or("", |(_, r)| r).split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        out.push("the name and password before the server's name".into());
    }
    out
}

/// Why `src`'s secrets would not be safe on the way, if they would not.
pub fn exposed(src: &DataSource) -> Option<String> {
    let origin = origin(&src.url).filter(|o| travels_open(o) && !src.secrets().is_empty())?;
    Some(format!("{origin} is http, not https: its secrets can be read by others on the network on their way there"))
}

fn bad(msg: String) -> EngineError {
    EngineError::BadParams { cmd: "data.source.set", msg }
}

fn names_a_secret(text: &str) -> bool {
    pieces(text).iter().any(|p| matches!(p, hs_doc::source::Piece::Secret(_)))
}

/// Puts `method`, `headers`, `body` and `signIn` of `data.source.set` into `src`, and checks them.
pub(crate) fn set(src: &mut DataSource, p: &Json) -> Result<()> {
    const ID: &str = "data.source.set";
    if let Some(m) = opt_str(ID, p, "method")? {
        src.method = match m.to_ascii_uppercase().as_str() {
            "GET" => Method::Get,
            "POST" => Method::Post,
            _ => return Err(bad(format!("`method` must be GET or POST, not `{m}`"))),
        };
    }
    if let Some(body) = opt_str(ID, p, "body")? {
        src.body = body.to_string();
    }
    if let Some(list) = p.get("headers").filter(|h| !h.is_null()) {
        let headers: Vec<Header> =
            serde_json::from_value(list.clone()).map_err(|e| bad(format!("`headers` must be a list of {{name, value}}: {e}")))?;
        for h in &headers {
            let name = h.name.trim();
            if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)) {
                return Err(bad(format!("`{name}` cannot be a header's name: letters, digits and dashes, no spaces")));
            }
            if h.value.contains(['\r', '\n']) {
                return Err(bad(format!("the header {name} has a line break in it")));
            }
        }
        src.headers = headers;
    }
    match p.get("signIn") {
        None => {}
        Some(Json::Null) => src.sign_in = None,
        Some(v) => {
            let sign_in: SignIn = serde_json::from_value(v.clone())
                .map_err(|e| bad(format!("`signIn` must be null, {{kind: \"bearer\", token}} or {{kind: \"basic\", user, password}}: {e}")))?;
            let (what, secret) = match &sign_in {
                SignIn::Bearer { token } => ("token", token),
                SignIn::Basic { password, .. } => ("password", password),
            };
            if !names_a_secret(secret) {
                return Err(bad(format!(
                    "a {what} is never written into the stack, where anyone it is given to could read it: write a name for it, like {{{{{} {what}}}}}; \
                     the person gives the {what} itself in File > Data sources",
                    src.name.to_lowercase()
                )));
            }
            if let SignIn::Basic { user, .. } = &sign_in
                && user.contains(':')
            {
                return Err(bad("a user name cannot have a colon in it".into()));
            }
            src.sign_in = Some(sign_in);
        }
    }
    let authority = src.url.split_once("://").map_or("", |(_, r)| r).split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains("{{") || authority.contains("}}") {
        return Err(bad("a secret cannot be part of the server's name: the server has to be known before anything is sent to it".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Follow, describe, mask, missing, needs, request, written_keys};
    use crate::Session;

    /// A session whose first source is made with `params`.
    fn with(params: serde_json::Value) -> Session {
        let mut s = Session::untitled();
        s.execute("data.source.set", &params).unwrap();
        s
    }

    fn built(s: &mut Session) -> hs_runtime::host::HttpRequest {
        let src = s.stack().sources[0].clone();
        request(s, &src).unwrap()
    }

    const API: &str = "https://api.example.com";

    #[test]
    fn a_token_is_put_in_only_as_the_request_is_made() {
        let mut s = with(json!({"name": "W", "url": "https://api.example.com/now", "signIn": {"kind": "bearer", "token": "{{weather key}}"}}));
        let src = s.stack().sources[0].clone();
        let why = request(&mut s, &src).err().unwrap().to_string();
        assert!(why.contains("\u{201c}weather key\u{201d}") && why.contains(API), "{why}");
        assert_eq!(missing(&mut s, "w").len(), 1);
        s.keep_secret(API, "Weather Key", "  s3cret/é\n").unwrap();
        assert!(missing(&mut s, "W").is_empty() && needs(&mut s, &src)[0].kept);
        let r = built(&mut s);
        assert_eq!(r.headers, [("Authorization".to_string(), "Bearer s3cret/é".to_string())], "trimmed, as a pasted key needs");
        assert_eq!(r.follow, Follow::Never, "a request with a secret does not go on to another address");
        // Not in the stack, its undo, or what is said of the request.
        assert!(!serde_json::to_string(s.stack()).unwrap().contains("s3cret"));
        assert_eq!(describe(&src), "GET https://api.example.com/now\nAuthorization: Bearer {{weather key}}");
        s.forget_secret(API, "weather key").unwrap();
        assert_eq!(missing(&mut s, "W").len(), 1);
    }

    #[test]
    fn secrets_stay_one_value_in_addresses_bodies_and_basic_sign_in() {
        let mut s = with(json!({
            "name": "W", "method": "post",
            "url": "https://api.example.com/find?appid={{k}}&q=a",
            "headers": [{"name": "X-Key", "value": "v1 {{k}}"}],
            "body": "{\"key\": \"{{k}}\"}",
            "signIn": {"kind": "basic", "user": "ada", "password": "{{k}}"},
        }));
        s.keep_secret(API, "k", "a&b=\"1\"").unwrap();
        let r = built(&mut s);
        assert_eq!(r.url, "https://api.example.com/find?appid=a%26b%3D%221%22&q=a");
        assert_eq!(r.body, "{\"key\": \"a&b=\\\"1\\\"\"}");
        assert_eq!(r.headers[0].1, format!("Basic {}", hs_format::base64(b"ada:a&b=\"1\"")));
        assert_eq!(r.headers[1], ("X-Key".into(), "v1 a&b=\"1\"".into()));
        assert_eq!(r.headers[2], ("Content-Type".into(), "application/json".into()));
        // However the request wrote it, no text shows it.
        let src = s.stack().sources[0].clone();
        let all = format!("{} {} {} {}", r.url, r.body, r.headers[0].1, r.headers[1].1);
        let shown = mask(&mut s, &src, &all);
        assert!(!shown.contains("a&b") && !shown.contains("a%26b") && !shown.contains(&hs_format::base64(b"ada:a&b=\"1\"")), "{shown}");
        // A form keeps it one value too.
        s.execute("data.source.set", &json!({"name": "W", "body": "key={{k}}&q=1", "signIn": null})).unwrap();
        let r = built(&mut s);
        assert_eq!((r.body.as_str(), r.headers[1].1.as_str()), ("key=a%26b%3D%221%22&q=1", "application/x-www-form-urlencoded"));
    }

    #[test]
    fn a_secret_is_only_for_the_server_it_was_given_for() {
        let mut s = with(json!({"name": "W", "url": "https://api.example.com/now", "signIn": {"kind": "bearer", "token": "{{k}}"}}));
        s.keep_secret(API, "k", "s3cret").unwrap();
        for elsewhere in ["https://evil.org/now", "http://api.example.com/now", "https://api.example.com:8443/now"] {
            s.execute("data.source.set", &json!({"name": "W", "url": elsewhere})).unwrap();
            assert_eq!(missing(&mut s, "W").len(), 1, "{elsewhere}");
        }
        s.execute("data.source.set", &json!({"name": "W", "url": "https://API.example.com/other"})).unwrap();
        assert!(missing(&mut s, "W").is_empty());
    }

    #[test]
    fn a_key_written_into_the_stack_is_refused_or_noticed() {
        let mut s = Session::untitled();
        let mut try_it = |p| s.execute("data.source.set", &p).map(|_| ()).map_err(|e| e.to_string());
        let why = try_it(json!({"name": "My W", "url": "https://x.org", "signIn": {"kind": "bearer", "token": "abc"}})).unwrap_err();
        assert!(why.contains("{{my w token}}"), "{why}");
        assert!(try_it(json!({"name": "W", "url": "https://x.org", "signIn": {"kind": "basic", "user": "a", "password": "b"}})).is_err());
        assert!(try_it(json!({"name": "W", "url": "https://{{k}}.org"})).unwrap_err().contains("server's name"));
        assert!(try_it(json!({"name": "W", "url": "https://x.org", "headers": [{"name": "X Key", "value": "1"}]})).is_err());
        assert!(try_it(json!({"name": "W", "url": "https://x.org", "headers": [{"name": "X", "value": "1\nEvil: 2"}]})).is_err());
        try_it(json!({"name": "W", "url": "https://u:p@x.org/?api_key=1&q=key&token={{t}}", "headers": [
            {"name": "X-API-Key", "value": "abc"}, {"name": "Accept", "value": "*/*"}, {"name": "Authorization", "value": "Key {{t}}"}
        ]}))
        .unwrap();
        let found = written_keys(&s.stack().sources[0]);
        assert_eq!(found, ["the header X-API-Key", "`api_key` in the address", "the name and password before the server's name"]);
    }

    #[test]
    fn a_secret_must_be_something_that_can_be_sent() {
        let mut s = Session::untitled();
        assert!(s.keep_secret(API, "k", "  ").is_err());
        assert!(s.keep_secret(API, "k", "two\nlines").is_err());
        assert!(s.keep_secret(API, "{{k}}", "x").is_err());
        assert!(s.keep_secret("example.com", "k", "x").is_err());
    }
}
