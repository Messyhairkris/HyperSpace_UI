//! Data sources: web addresses whose replies fill tables of the stack's database, and how a
//! request signs in.
//!
//! A key or password is never part of the stack. Where one goes the stack holds its name between
//! double braces, `{{weather key}}`; the person using the stack gives the secret itself on their
//! own computer, and it is put in as the request is sent. So a stack given away carries no
//! secrets, and whoever opens it is asked for their own.

use serde::{Deserialize, Serialize};

/// How a source asks: a plain GET, or a POST with a body (a search, a GraphQL query).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    #[default]
    Get,
    Post,
}

impl Method {
    pub fn name(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
        }
    }

    fn is_get(&self) -> bool {
        *self == Method::Get
    }
}

/// One header sent with a request. Its value may name secrets.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Header {
    pub name: String,
    pub value: String,
}

/// The two usual ways to say who is asking. A key some services want in a header of their own is
/// a [`Header`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SignIn {
    /// `Authorization: Bearer <token>`.
    Bearer { token: String },
    /// `Authorization: Basic <user:password>`.
    Basic { user: String, password: String },
}

/// A web address whose data fills a table of the stack's database, refreshed while the stack is
/// used (the research's "connectors": a live REST source).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataSource {
    pub name: String,
    /// An `http` or `https` address answering CSV or JSON. What follows the server's name may
    /// name secrets.
    pub url: String,
    /// The table it fills, made afresh at each refresh.
    pub table: String,
    /// Where the rows are in a JSON reply: keys and list positions with dots between
    /// (`data.items`, `results.0.points`). Empty: the reply itself, or its first list of objects.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// Seconds between refreshes while the stack is in use (Browse mode, the player); 0: only when
    /// it starts and when asked.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub every: u32,
    #[serde(default, skip_serializing_if = "Method::is_get")]
    pub method: Method,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<Header>,
    /// What a POST sends; kept, and not sent, while the source asks with GET.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_in: Option<SignIn>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl DataSource {
    /// Every text of the request that may name secrets, as it is sent now.
    fn texts(&self) -> Vec<&str> {
        let mut out = vec![self.url.as_str()];
        match &self.sign_in {
            Some(SignIn::Bearer { token }) => out.push(token),
            Some(SignIn::Basic { user, password }) => out.extend([user.as_str(), password.as_str()]),
            None => {}
        }
        out.extend(self.headers.iter().map(|h| h.value.as_str()));
        if self.method == Method::Post {
            out.push(&self.body);
        }
        out
    }

    /// The secrets its request needs, by name, each once (case aside).
    pub fn secrets(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for piece in self.texts().into_iter().flat_map(pieces) {
            if let Piece::Secret(name) = piece
                && !names.iter().any(|n| same_secret(n, name))
            {
                names.push(name.to_string());
            }
        }
        names
    }
}

/// Whether two names mean one secret: capitals do not count.
pub fn same_secret(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// A run of a text that may name secrets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    Text(&'a str),
    /// `{{name}}`, without its braces.
    Secret(&'a str),
}

/// The longest name a secret can have, in characters.
pub const SECRET_NAME_MAX: usize = 60;

/// Whether `name` can stand between the braces: letters, digits, spaces, `-`, `_` and `.`.
pub fn is_secret_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty() && name.chars().count() <= SECRET_NAME_MAX && name.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
}

/// `text` as plain runs and the secrets it names. Braces round anything that is no name (the end
/// of a JSON body, say) are plain text.
pub fn pieces(text: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let (mut rest, mut from) = (text, 0);
    while let Some(open) = rest.get(from..).and_then(|t| t.find("{{")).map(|i| i + from) {
        let inside = &rest[open + 2..];
        let named = inside.find("}}").map(|end| (&inside[..end], end)).filter(|(name, _)| is_secret_name(name));
        let Some((name, end)) = named else {
            from = open + 1;
            continue;
        };
        if open > 0 {
            out.push(Piece::Text(&rest[..open]));
        }
        out.push(Piece::Secret(name.trim()));
        rest = &inside[end + 2..];
        from = 0;
    }
    if !rest.is_empty() {
        out.push(Piece::Text(rest));
    }
    out
}

/// `text` with each secret it names replaced by what `value` gives for it.
pub fn fill(text: &str, mut value: impl FnMut(&str) -> String) -> String {
    pieces(text)
        .into_iter()
        .map(|p| match p {
            Piece::Text(t) => t.to_string(),
            Piece::Secret(name) => value(name),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{DataSource, Header, Method, Piece, SignIn, fill, is_secret_name, pieces};

    #[test]
    fn names_in_double_braces_are_secrets_and_other_braces_are_text() {
        assert_eq!(pieces("a {{ my key }} b"), [Piece::Text("a "), Piece::Secret("my key"), Piece::Text(" b")]);
        assert_eq!(pieces("{{a}}{{b}}"), [Piece::Secret("a"), Piece::Secret("b")]);
        assert_eq!(pieces(""), []);
        for plain in [r#"{"a": {"b": {}}}"#, "{{", "}}", "{{}}", "{{a", "{{a\"b}}", "query {{ me { id } }}"] {
            assert_eq!(pieces(plain), [Piece::Text(plain)], "{plain}");
        }
        assert_eq!(pieces(r#"{"key":"{{k}}"}"#), [Piece::Text(r#"{"key":""#), Piece::Secret("k"), Piece::Text(r#""}"#)]);
        // Braces before a name are text, whatever their number.
        assert_eq!(pieces("{{{a}}"), [Piece::Text("{"), Piece::Secret("a")]);
        assert_eq!(pieces("{{é clé}}"), [Piece::Secret("é clé")]);
        assert_eq!(fill("k={{a}}&{{A}}!", |n| format!("<{n}>")), "k=<a>&<A>!");
        assert!(!is_secret_name(&"x".repeat(61)) && is_secret_name("api-key_2.b"));
    }

    #[test]
    fn a_source_needs_the_secrets_its_request_sends() {
        let mut d = DataSource {
            name: "W".into(),
            url: "https://api.example.com/now?appid={{Weather key}}".into(),
            headers: vec![Header { name: "X-Team".into(), value: "{{team}}".into() }],
            body: "{{search}}".into(),
            sign_in: Some(SignIn::Basic { user: "ada".into(), password: "{{weather KEY}}".into() }),
            ..DataSource::default()
        };
        assert_eq!(d.secrets(), ["Weather key", "team"], "a name counts once, and a GET sends no body");
        d.method = Method::Post;
        assert_eq!(d.secrets(), ["Weather key", "team", "search"]);
    }

    #[test]
    fn a_plain_source_is_written_as_it_always_was() {
        let d = DataSource { name: "W".into(), url: "https://x.org".into(), table: "t".into(), ..DataSource::default() };
        assert_eq!(serde_json::to_string(&d).unwrap(), r#"{"name":"W","url":"https://x.org","table":"t"}"#);
        let signed = r#"{"name":"W","url":"https://x.org","table":"t","method":"POST","body":"{}","signIn":{"kind":"bearer","token":"{{k}}"}}"#;
        let d: DataSource = serde_json::from_str(signed).unwrap();
        assert_eq!((d.method, d.sign_in.clone()), (Method::Post, Some(SignIn::Bearer { token: "{{k}}".into() })));
        assert_eq!(serde_json::to_string(&d).unwrap(), signed);
    }
}
