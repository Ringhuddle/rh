//! `rh login` by device code, against a stand-in server on 127.0.0.1 that
//! approves at once and records each request: its line, its bearer token
//! and its body.
//!
//! What these pin down: a plain `rh login` sends the program's name and
//! nothing else, so a server from before `permission` sees the request it
//! knows; `--read-only` sends `"permission": "read"` and uses the device
//! flow even with stdin piped; and if the key that comes back can write
//! all the same (a server that ignored the field), `rh` saves nothing,
//! revokes the key and says so. RingHuddle's own tests cover the approval
//! page and the real server.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

const KEY: &str = "rh_live_from_the_stand_in";
const KEY_ID: &str = "key-1";

/// One request the stand-in saw.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    line: String,
    bearer: Option<String>,
    body: String,
}

/// A server whose device login is approved at once, with a key of
/// `scopes`. Returns its base URL and what it has seen.
fn serve(scopes: &'static str) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let site = base.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let (mut length, mut bearer) = (0, None);
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                if h.trim().is_empty() {
                    break;
                }
                let lower = h.to_ascii_lowercase();
                if let Some(v) = lower.strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap();
                }
                if lower.starts_with("authorization: bearer ") {
                    bearer = Some(h["authorization: bearer ".len()..].trim().to_string());
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let mut parts = line.split_whitespace();
            let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
            log.lock().unwrap().push(Seen {
                line: format!("{method} {target}"),
                bearer,
                body: String::from_utf8(body).unwrap(),
            });
            let key = serde_json::json!({
                "id": KEY_ID, "name": "rh", "scopes": scopes,
                "created_at": "2026-01-01T00:00:00Z", "ring_group_ids": null,
            });
            let reply = match (method, target) {
                ("POST", "/api/v1/device-logins") => serde_json::json!({
                    "device_code": "rhd_stand_in", "user_code": "BKTW-QHZM",
                    "verification_uri": format!("{site}/dashboard/device"),
                    "verification_uri_complete":
                        format!("{site}/dashboard/device?code=BKTW-QHZM"),
                    "expires_in": 600, "interval": 0,
                }),
                ("POST", "/api/v1/device-logins/token") => {
                    serde_json::json!({ "api_key": KEY, "key": key })
                }
                ("GET", "/api/v1/me") => serde_json::json!({
                    "user_id": "u1", "email": "owner@example.com", "api_key": key,
                }),
                ("DELETE", t) if t == format!("/api/v1/api-keys/{KEY_ID}") => serde_json::json!({
                    "ok": true, "api_key_id": KEY_ID, "revoked_this_key": true,
                    "dry_run": false,
                }),
                _ => serde_json::json!({ "error": "not_found", "message": "No such route." }),
            };
            let status = if reply.get("error").is_some() {
                "404 Not Found"
            } else {
                "200 OK"
            };
            let reply = reply.to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                reply.len()
            );
        }
    });
    (base, seen)
}

/// Runs `rh` with stdin piped and empty, and its config at `config` (under
/// the test's own directory, removed first).
async fn rh(base: &str, config: &str, args: &[&str]) -> (i32, String, String) {
    let env: BTreeMap<String, String> = [
        ("RH_BASE_URL", base),
        ("RH_CONFIG", config),
        ("HOSTNAME", "laptop"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let (mut input, mut out, mut err) = (&b""[..], Vec::new(), Vec::new());
    let mut io = rh_cli::Io {
        env,
        stdin: &mut input,
        stdin_is_terminal: false,
        out: &mut out,
        err: &mut err,
    };
    let code = rh_cli::run(std::iter::once("rh").chain(args.iter().copied()), &mut io).await;
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn config(name: &str) -> String {
    let path = format!("{}/login-{name}.json", env!("CARGO_TARGET_TMPDIR"));
    let _ = std::fs::remove_file(&path);
    path
}

fn lines(seen: &Mutex<Vec<Seen>>) -> Vec<String> {
    seen.lock()
        .unwrap()
        .iter()
        .map(|s| s.line.clone())
        .collect()
}

#[tokio::test]
async fn a_plain_login_sends_its_name_and_asks_for_nothing() {
    let (base, seen) = serve("read,write");
    let config = config("plain");
    let (code, out, err) = rh(&base, &config, &["login", "--device"]).await;
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        seen.lock().unwrap()[0],
        Seen {
            line: "POST /api/v1/device-logins".into(),
            bearer: None,
            body: r#"{"client_name":"rh on laptop"}"#.into(),
        }
    );
    assert!(std::fs::read_to_string(&config).unwrap().contains(KEY));
}

#[tokio::test]
async fn read_only_asks_for_a_key_that_only_reads_and_saves_it() {
    let (base, seen) = serve("read");
    let config = config("read-only");
    // No --device, and stdin isn't a terminal: --read-only can only mean
    // the device flow, so it never waits for a pasted key.
    let (code, out, err) = rh(
        &base,
        &config,
        &["login", "--read-only", "--name", "reader"],
    )
    .await;
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        seen.lock().unwrap()[0].body,
        r#"{"client_name":"reader","permission":"read"}"#
    );
    assert_eq!(
        lines(&seen),
        [
            "POST /api/v1/device-logins",
            "POST /api/v1/device-logins/token",
            "GET /api/v1/me",
        ]
    );
    assert!(out.contains("Signed in as owner@example.com"), "{out}");
    assert!(std::fs::read_to_string(&config).unwrap().contains(KEY));
}

#[tokio::test]
async fn a_key_that_can_write_is_not_kept_when_read_only_was_asked() {
    // A server that doesn't know the field ignores it and hands out a key
    // that writes.
    let (base, seen) = serve("read,write");
    let config = config("not-read-only");
    let (code, out, err) = rh(&base, &config, &["--json", "login", "--read-only"]).await;
    assert_eq!(code, 1, "{out}{err}");
    let body: serde_json::Value = serde_json::from_str(err.lines().last().unwrap()).unwrap();
    assert_eq!(body["error"], "not_read_only", "{err}");
    assert_eq!(body["scopes"], "read,write");
    assert_eq!(body["revoked"], true);
    assert!(out.is_empty(), "{out}");
    // Nothing saved, and the key revoked with itself.
    assert!(!std::path::Path::new(&config).exists(), "a key was saved");
    let seen = seen.lock().unwrap();
    assert_eq!(
        seen.last().unwrap(),
        &Seen {
            line: format!("DELETE /api/v1/api-keys/{KEY_ID}"),
            bearer: Some(KEY.into()),
            body: String::new(),
        }
    );
    assert!(!seen.iter().any(|s| s.line == "GET /api/v1/me"));
}

#[tokio::test]
async fn read_only_and_a_pasted_key_cannot_be_combined() {
    let (base, seen) = serve("read");
    let (code, _, err) = rh(
        &base,
        &config("paste"),
        &["login", "--read-only", "--paste"],
    )
    .await;
    assert_eq!(code, 2, "{err}");
    assert!(seen.lock().unwrap().is_empty(), "nothing is sent");
}
