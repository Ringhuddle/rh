//! `rh` takes a ring group's name wherever it takes its id
//! (`rh_api::lookup`), against a stand-in server on 127.0.0.1 that answers
//! canned replies and records each request line.
//!
//! What these pin down, beyond the matching rules unit-tested in
//! `rh_api::lookup`: an id is sent as it is, without listing the groups; a
//! name is resolved with one `GET /ring-groups` and the request goes to that
//! group's id; a name that finds nothing or more than one group sends
//! nothing else, and says why. RingHuddle's own tests cover the same against
//! the real server.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

const GATE_1: &str = "7f3c1a2b-0000-4000-8000-000000000001";
const GATE_2: &str = "7f3c1a2b-0000-4000-8000-000000000002";
const DOOR: &str = "7f3c1a2b-0000-4000-8000-000000000003";

fn summary(id: &str, name: &str, phone: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id, "name": name, "phone_number": phone,
        "is_active": true,
        "voicemail_guard": false, "timezone": "America/Los_Angeles",
        "minute_balance": 0, "auto_reload_enabled": false,
    })
}

/// A server answering `GET /api/v1/ring-groups` with two "Front gate"s and
/// a "Back door", and any group's `/now`. Returns its base URL and the
/// request lines it has seen.
fn serve() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut length = 0;
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                if h.trim().is_empty() {
                    break;
                }
                if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap();
                }
            }
            reader.read_exact(&mut vec![0; length]).unwrap();
            let target = line.split_whitespace().nth(1).unwrap_or("").to_string();
            log.lock().unwrap().push(line.trim().to_string());
            let body = if target == "/api/v1/ring-groups" {
                serde_json::json!({ "ring_groups": [
                    summary(GATE_1, "Front gate", "+15105550121"),
                    summary(GATE_2, "Front gate", "+15105550122"),
                    summary(DOOR, "Back door", "+15105550123"),
                ]})
            } else if let Some(id) = target
                .strip_prefix("/api/v1/ring-groups/")
                .and_then(|r| r.strip_suffix("/now"))
            {
                serde_json::json!({
                    "ring_group_id": id, "timezone": "America/Los_Angeles",
                    "now": format!("Now: rings {id}."), "next_at": null,
                    "next": "Nothing scheduled changes it.",
                })
            } else {
                serde_json::json!({ "error": "not_found", "message": "No such route." })
            };
            let status = if body.get("error").is_some() {
                "404 Not Found"
            } else {
                "200 OK"
            };
            let body = body.to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (base, seen)
}

async fn rh(base: &str, args: &[&str]) -> (i32, String, String) {
    let env: BTreeMap<String, String> = [
        ("RH_API_KEY", "rh_test_key"),
        ("RH_BASE_URL", base),
        (
            "RH_CONFIG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/group-names-no-config.json"),
        ),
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

#[tokio::test]
async fn an_id_is_sent_as_it_is_without_listing_the_groups() {
    let (base, seen) = serve();
    let (code, out, err) = rh(&base, &["now", GATE_2]).await;
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains(GATE_2), "{out}");
    assert_eq!(
        *seen.lock().unwrap(),
        [format!("GET /api/v1/ring-groups/{GATE_2}/now HTTP/1.1")]
    );
}

#[tokio::test]
async fn a_name_one_group_has_is_that_group() {
    let (base, seen) = serve();
    let (code, out, err) = rh(&base, &["now", "  back DOOR "]).await;
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains(DOOR), "{out}");
    assert_eq!(
        *seen.lock().unwrap(),
        [
            "GET /api/v1/ring-groups HTTP/1.1".to_string(),
            format!("GET /api/v1/ring-groups/{DOOR}/now HTTP/1.1"),
        ]
    );
}

#[tokio::test]
async fn a_name_two_groups_have_is_refused_with_both_listed() {
    let (base, seen) = serve();
    let (code, out, err) = rh(&base, &["now", "front gate"]).await;
    assert_eq!(code, 5, "{out}{err}");
    for want in [GATE_1, GATE_2, "+15105550121", "+15105550122", "use its id"] {
        assert!(err.contains(want), "{want}: {err}");
    }
    assert_eq!(
        *seen.lock().unwrap(),
        ["GET /api/v1/ring-groups HTTP/1.1"],
        "nothing is sent to either group"
    );

    let (code, _, err) = rh(&base, &["--json", "now", "Front gate"]).await;
    assert_eq!(code, 5);
    let body: serde_json::Value = serde_json::from_str(err.trim()).unwrap();
    assert_eq!(body["error"], "ambiguous_name");
    assert_eq!(body["matches"][0]["id"], GATE_1);
    assert_eq!(body["matches"][1]["phone_number"], "+15105550122");
}

#[tokio::test]
async fn a_name_no_group_has_is_not_found_and_says_how_to_list_them() {
    let (base, seen) = serve();
    // A prefix of a unique name isn't accepted either (rh_api::lookup).
    let (code, out, err) = rh(&base, &["now", "Back"]).await;
    assert_eq!(code, 4, "{out}{err}");
    assert!(err.contains("\"Back\""), "{err}");
    assert!(err.contains("rh groups list"), "{err}");
    assert_eq!(*seen.lock().unwrap(), ["GET /api/v1/ring-groups HTTP/1.1"]);
}

#[tokio::test]
async fn calls_take_a_name_for_their_group_filter() {
    let (base, seen) = serve();
    let _ = rh(&base, &["calls", "--group", "Back door"]).await;
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0], "GET /api/v1/ring-groups HTTP/1.1");
    assert!(
        seen[1].starts_with(&format!("GET /api/v1/calls?ring_group_id={DOOR}")),
        "{seen:?}"
    );
}
