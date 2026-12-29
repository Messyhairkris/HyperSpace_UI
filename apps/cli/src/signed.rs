//! Data sources that sign in, against real web servers on this machine (nothing leaves it), and
//! what `stack-cli build` makes of a stack with one.

use std::io::{Read, Write};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use hs_engine::Session;
use hs_runtime::Permissions;
use serde_json::json;

use crate::examples::tests::scratch;
use crate::{Cli, Command, Target, run};

/// Answers one request with each of `replies` (status, more header lines, body), then closes.
/// Returns its server name and the requests as they came.
fn serve(replies: Vec<(u16, String, &'static str)>) -> (String, Receiver<String>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let server = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for (status, more, body) in replies {
            let Ok((mut stream, _)) = listener.accept() else { return };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let (mut request, mut part) = (String::new(), [0u8; 4096]);
            while !whole(&request) {
                match stream.read(&mut part) {
                    Ok(n) if n > 0 => request.push_str(&String::from_utf8_lossy(&part[..n])),
                    _ => break,
                }
            }
            let _ = tx.send(request);
            let reply = format!("HTTP/1.1 {status} X\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    (server, rx)
}

/// Whether a request has come in full: its headers, and as much body as they say.
fn whole(request: &str) -> bool {
    let Some((head, body)) = request.split_once("\r\n\r\n") else { return false };
    let length = head.lines().filter_map(|l| l.split_once(':')).find(|(n, _)| n.eq_ignore_ascii_case("content-length"));
    body.len() >= length.and_then(|(_, v)| v.trim().parse().ok()).unwrap_or(0)
}

fn session() -> Session {
    let mut s = Session::untitled();
    s.set_host_factory(hs_host_desktop::factory);
    s.set_permissions(Permissions { network: true, ..Permissions::SAFE });
    s
}

fn header<'a>(request: &'a str, name: &str) -> Option<&'a str> {
    request.lines().filter_map(|l| l.split_once(": ")).find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v)
}

#[test]
fn a_signed_post_arrives_whole_and_its_reply_fills_the_table() {
    let (server, requests) = serve(vec![(200, String::new(), r#"{"data": [{"city": "Oslo", "temp": 3}]}"#)]);
    let mut s = session();
    let source = json!({
        "name": "Weather", "url": format!("{server}/find?appid={{{{weather key}}}}"), "path": "data", "method": "POST",
        "headers": [{"name": "X-Team", "value": "{{team}}"}], "body": "{\"cities\": [\"Oslo\"], \"by\": \"{{team}}\"}",
        "signIn": {"kind": "bearer", "token": "{{weather key}}"},
    });
    s.execute("data.source.set", &source).unwrap();
    // Nothing is sent until every secret is here.
    s.keep_secret(&server, "weather key", "abc/123").unwrap();
    let err = s.execute("data.refresh", &json!({"name": "Weather"})).unwrap_err().to_string();
    assert!(err.contains("\u{201c}team\u{201d}") && !err.contains("weather key"), "{err}");
    s.keep_secret(&server, "team", "north \"1\"").unwrap();
    s.execute("data.refresh", &json!({"name": "Weather"})).unwrap();
    let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(request.starts_with("POST /find?appid=abc%2F123 HTTP/1.1"), "{request}");
    assert_eq!(header(&request, "Authorization"), Some("Bearer abc/123"), "{request}");
    assert_eq!(header(&request, "X-Team"), Some("north \"1\""));
    assert_eq!(header(&request, "Content-Type"), Some("application/json"));
    assert!(request.ends_with(r#"{"cities": ["Oslo"], "by": "north \"1\""}"#), "{request}");
    assert_eq!(s.host.query("SELECT city, temp FROM Weather", &[]).unwrap().rows[0][1], hs_doc::Value::Number(3.0));
}

#[test]
fn a_secret_does_not_follow_a_redirect() {
    let (other, stolen) = serve(vec![(200, String::new(), "[]"), (200, String::new(), r#"[{"a": 1}]"#)]);
    let on = format!("Location: {other}/elsewhere\r\n");
    let (server, _requests) = serve(vec![(302, on.clone(), ""), (302, on, "")]);
    let mut s = session();
    let key = json!([{"name": "X-API-Key", "value": "{{k}}"}]);
    s.execute("data.source.set", &json!({"name": "W", "url": format!("{server}/w"), "headers": key})).unwrap();
    s.keep_secret(&server, "k", "s3cret").unwrap();
    let err = s.execute("data.refresh", &json!({"name": "W"})).unwrap_err().to_string();
    assert!(err.contains(&format!("sends this address on to {other}/elsewhere")), "{err}");
    assert!(stolen.recv_timeout(Duration::from_millis(300)).is_err(), "the other server heard nothing");
    // A source with no secret goes on, as it always did.
    s.execute("data.source.set", &json!({"name": "W", "headers": []})).unwrap();
    s.execute("data.refresh", &json!({"name": "W"})).unwrap();
    assert!(!stolen.recv_timeout(Duration::from_secs(5)).unwrap().contains("s3cret"));
}

#[test]
fn a_stack_that_lists_its_hosts_is_not_sent_elsewhere() {
    // One machine under two names: 127.0.0.1 is on the list, localhost is not.
    let here = |to: &str| (302, format!("Location: {to}\r\n"), "");
    let (other, reached) = serve(vec![(200, String::new(), r#"[{"a": 1}]"#)]);
    let elsewhere = other.replace("127.0.0.1", "localhost");
    let (server, requests) = serve(vec![here(&elsewhere), here("/again"), here(&other), here(&elsewhere)]);
    let mut s = session();
    s.stack_mut().hosts = vec!["127.0.0.1".into()];
    s.execute("data.source.set", &json!({"name": "W", "url": format!("{server}/w"), "method": "POST", "body": "{}"})).unwrap();
    let err = s.execute("data.refresh", &json!({"name": "W"})).unwrap_err().to_string();
    assert!(err.contains(&format!("on to {elsewhere}, and this stack may only reach 127.0.0.1")), "{err}");
    // Within the list it goes on, twice here, and asks for the next address as a browser would.
    s.execute("data.refresh", &json!({"name": "W"})).unwrap();
    let asked: Vec<String> = (0..3).map(|_| requests.recv_timeout(Duration::from_secs(5)).unwrap()).collect();
    assert!(asked[1].starts_with("POST /w ") && asked[2].starts_with("GET /again "), "{asked:?}");
    assert!(reached.recv_timeout(Duration::from_secs(5)).unwrap().starts_with("GET / "));
    // A script's request keeps to the list too.
    let err = s.execute("script.run", &json!({"code": format!("get url \"{server}/w\"")})).unwrap_err().to_string();
    assert!(err.contains("may only reach"), "{err}");
}

#[test]
fn a_server_that_repeats_the_key_does_not_get_it_shown() {
    let (server, _requests) = serve(vec![(403, String::new(), "{\"error\": \"key s3cret is not known\"}")]);
    let mut s = session();
    s.execute("data.source.set", &json!({"name": "W", "url": format!("{server}/w"), "signIn": {"kind": "bearer", "token": "{{k}}"}})).unwrap();
    s.keep_secret(&server, "k", "s3cret").unwrap();
    s.tracing = true;
    let err = s.execute("data.refresh", &json!({"name": "W"})).unwrap_err().to_string();
    assert!(err.contains("refused the sign-in (403)"), "{err}");
    let list = s.execute("data.source.list", &json!({})).unwrap();
    assert_eq!(list["sources"][0]["status"]["reply"], json!({"status": 403, "text": "{\"error\": \"key •••• is not known\"}"}));
    assert!(!format!("{list}{:?}", s.trace).contains("s3cret"));
}

#[test]
fn a_web_page_is_not_built_from_a_stack_that_needs_a_secret() {
    let dir = scratch("signed-web");
    let mut s = Session::untitled();
    s.execute("data.source.set", &json!({"name": "W", "url": "https://api.example.com/w", "signIn": {"kind": "bearer", "token": "{{my key}}"}}))
        .unwrap();
    let path = dir.join("signed.stack");
    hs_format::save(&path, &s.file).unwrap();
    let build = |path: &std::path::Path, player: &str| {
        let out = Some(dir.join("out.html"));
        run(Cli { command: Command::Build { path: path.into(), target: Target::Web, out, player: Some(dir.join(player)) } })
    };
    let why = build(&path, "none").unwrap_err();
    assert!(
        why.contains("cannot keep a secret") && why.contains("\u{201c}my key\u{201d} for https://api.example.com (data source \u{201c}W\u{201d})"),
        "{why}"
    );
    assert!(!dir.join("out.html").exists());
    // Without one it gets as far as looking for the player.
    s.execute("data.source.set", &json!({"name": "W", "signIn": null})).unwrap();
    hs_format::save(&path, &s.file).unwrap();
    assert!(!build(&path, "none").unwrap_err().contains("secret"));
    let _ = std::fs::remove_dir_all(dir);
}
