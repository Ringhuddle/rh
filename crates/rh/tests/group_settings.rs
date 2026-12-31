//! `rh groups update` sends the settings its flags name and no others,
//! against a stand-in server on 127.0.0.1 that records each request.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

const GROUP: &str = "7f3c1a2b-0000-4000-8000-000000000001";

/// The request lines and bodies a server has seen.
type Seen = Arc<Mutex<Vec<(String, String)>>>;

/// A server that accepts every change, and its base URL.
fn serve() -> (String, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen = Seen::default();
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
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            log.lock()
                .unwrap()
                .push((line.trim().to_string(), String::from_utf8(body).unwrap()));
            let reply = serde_json::json!({ "ok": true, "ring_group_id": GROUP, "dry_run": false })
                .to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                reply.len()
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
            concat!(
                env!("CARGO_TARGET_TMPDIR"),
                "/group-settings-no-config.json"
            ),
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
async fn a_conference_setting_is_sent_alone_when_given_alone() {
    let (base, seen) = serve();
    for (flag, field) in [
        ("--conference-members-only", "conference_members_only"),
        ("--conference-until-last", "conference_until_last"),
    ] {
        for value in ["true", "false"] {
            let (code, out, err) = rh(&base, &["groups", "update", GROUP, flag, value]).await;
            assert_eq!(code, 0, "{out}{err}");
            let (line, body) = seen.lock().unwrap().pop().unwrap();
            assert_eq!(line, format!("PATCH /api/v1/ring-groups/{GROUP} HTTP/1.1"));
            assert_eq!(body, format!(r#"{{"{field}":{value}}}"#));
        }
    }

    let (code, out, err) = rh(&base, &["groups", "update", GROUP]).await;
    assert_ne!(code, 0, "{out}");
    for flag in ["--conference-members-only", "--conference-until-last"] {
        assert!(err.contains(flag), "{err}");
    }
    assert!(seen.lock().unwrap().is_empty(), "nothing to send");
}
