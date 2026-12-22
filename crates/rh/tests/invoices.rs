//! The invoice commands (`rh invoice-details`, `rh service-address`,
//! `rh invoices`, and `rh groups create` with a service address), against a
//! stand-in server on 127.0.0.1 that records each request: its line, its
//! bearer token and its body.
//!
//! What these pin down: the body each command sends (a `set` replaces the
//! whole, so what is left out goes as `null`; `clear` sends `null`), that
//! what `rh_api` refuses is never sent, and that saving an invoice's PDF
//! reads the link the server gave without the API key, and only a link rh
//! is willing to follow. RingHuddle's own tests run the same commands
//! against the real server.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

const GROUP: &str = "7f3c1a2b-0000-4000-8000-000000000001";
const KEY: &str = "rh_test_key";

/// One request the stand-in saw.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    line: String,
    bearer: Option<String>,
    body: String,
}

impl Seen {
    fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).unwrap()
    }
}

fn invoice(id: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id, "number": "RH-0001", "date": "2026-12-17T18:00:00Z",
        "amount_paid_cents": 3500, "currency": "usd",
    })
}

/// A server with one ring group, `GROUP`, and its invoices. Returns its
/// base URL and what it has seen.
fn serve() -> (String, Arc<Mutex<Vec<Seen>>>) {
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
            let body = String::from_utf8(body).unwrap();
            let mut parts = line.split_whitespace();
            let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
            log.lock().unwrap().push(Seen {
                line: format!("{method} {target}"),
                bearer,
                body: body.clone(),
            });
            let path = target.split('?').next().unwrap_or("");
            let dry_run = target.contains("dry_run=true");
            let sent: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
            let group = format!("/api/v1/ring-groups/{GROUP}");
            let (status, kind, reply) = match (method, path) {
                ("GET", "/api/v1/invoice-details") => (
                    "200 OK",
                    "application/json",
                    serde_json::json!({
                        "name": "Acme LLC",
                        "address": {"line1": "1 Main St", "city": "Oakland",
                                    "state": "CA", "postal_code": "94612", "country": "US"},
                    })
                    .to_string(),
                ),
                ("PUT", "/api/v1/invoice-details") => (
                    "200 OK",
                    "application/json",
                    serde_json::json!({
                        "ok": true, "name": sent["name"], "address": sent["address"],
                        "dry_run": dry_run,
                    })
                    .to_string(),
                ),
                ("GET", p) if p == format!("{group}/service-address") => (
                    "200 OK",
                    "application/json",
                    serde_json::json!({ "address": null }).to_string(),
                ),
                ("PUT", p) if p == format!("{group}/service-address") => (
                    "200 OK",
                    "application/json",
                    serde_json::json!({
                        "ok": true, "ring_group_id": GROUP, "address": sent["address"],
                        "dry_run": dry_run,
                    })
                    .to_string(),
                ),
                ("GET", p) if p == format!("{group}/invoices") => (
                    "200 OK",
                    "application/json",
                    serde_json::json!({
                        "ring_group_id": GROUP, "invoices": [invoice("in_1")],
                    })
                    .to_string(),
                ),
                ("GET", p) if p.starts_with(&format!("{group}/invoices/")) => {
                    let id = p.rsplit('/').next().unwrap();
                    let pdf_url = match id {
                        // A link to somewhere rh won't go: not https, not the API's host.
                        "in_away" => "http://elsewhere.invalid/in_away.pdf".to_string(),
                        "in_html" => format!("{site}/files/in_html.pdf"),
                        _ => format!("{site}/files/{id}.pdf"),
                    };
                    (
                        "200 OK",
                        "application/json",
                        serde_json::json!({
                            "ring_group_id": GROUP, "invoice": invoice(id),
                            "pdf_url": pdf_url,
                            "page_url": format!("https://invoice.stripe.example/i/{id}"),
                        })
                        .to_string(),
                    )
                }
                ("GET", "/files/in_html.pdf") => {
                    ("200 OK", "text/html", "<html>sign in</html>".to_string())
                }
                ("GET", p) if p.starts_with("/files/") => {
                    ("200 OK", "application/pdf", format!("%PDF-1.7 {p}"))
                }
                ("POST", "/api/v1/ring-groups") => (
                    "200 OK",
                    "application/json",
                    serde_json::json!({
                        "ok": true, "ring_group_id": GROUP,
                        "checkout_url": "https://checkout.stripe.example/c/1",
                        "dry_run": dry_run,
                    })
                    .to_string(),
                ),
                _ => (
                    "404 Not Found",
                    "application/json",
                    serde_json::json!({ "error": "not_found", "message": "No such route." })
                        .to_string(),
                ),
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                reply.len()
            );
        }
    });
    (base, seen)
}

async fn rh(base: &str, args: &[&str]) -> (i32, String, String) {
    let env: BTreeMap<String, String> = [
        ("RH_API_KEY", KEY),
        ("RH_BASE_URL", base),
        (
            "RH_CONFIG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/invoices-no-config.json"),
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

fn lines(seen: &Arc<Mutex<Vec<Seen>>>) -> Vec<String> {
    seen.lock()
        .unwrap()
        .iter()
        .map(|s| s.line.clone())
        .collect()
}

#[tokio::test]
async fn the_bill_to_is_read_and_set_whole() {
    let (base, seen) = serve();
    let (code, out, err) = rh(&base, &["invoice-details", "get"]).await;
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("Acme LLC"), "{out}");
    assert!(out.contains("1 Main St, Oakland, CA 94612, US"), "{out}");

    let (code, out, err) = rh(
        &base,
        &[
            "invoice-details",
            "set",
            "--name",
            "Acme LLC",
            "--line1",
            "1 Main St",
            "--city",
            "Oakland",
            "--country",
            "us",
            "--dry-run",
        ],
    )
    .await;
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.starts_with("Dry run"), "{out}");
    let put = seen.lock().unwrap().last().unwrap().clone();
    assert_eq!(put.line, "PUT /api/v1/invoice-details?dry_run=true");
    assert_eq!(put.bearer.as_deref(), Some(KEY));
    assert_eq!(
        put.json(),
        serde_json::json!({
            "name": "Acme LLC",
            "address": {"line1": "1 Main St", "city": "Oakland", "country": "us"},
        })
    );

    // A name alone replaces both: the address goes as null, and the reply
    // shows there is none.
    let (code, out, _) = rh(&base, &["invoice-details", "set", "--name", "Acme"]).await;
    assert_eq!(code, 0);
    assert!(out.contains("Address: (none)"), "{out}");
    let put = seen.lock().unwrap().last().unwrap().clone();
    assert_eq!(put.line, "PUT /api/v1/invoice-details");
    assert_eq!(
        put.json(),
        serde_json::json!({ "name": "Acme", "address": null })
    );

    let (code, _, _) = rh(&base, &["--json", "invoice-details", "clear"]).await;
    assert_eq!(code, 0);
    assert_eq!(
        seen.lock().unwrap().last().unwrap().json(),
        serde_json::json!({ "name": null, "address": null })
    );
}

#[tokio::test]
async fn an_address_rh_api_refuses_is_never_sent() {
    let (base, seen) = serve();
    // No city.
    let (code, _, err) = rh(
        &base,
        &[
            "--json",
            "invoice-details",
            "set",
            "--line1",
            "1 Main St",
            "--country",
            "US",
        ],
    )
    .await;
    assert_eq!(code, 5, "{err}");
    let body: serde_json::Value = serde_json::from_str(err.trim()).unwrap();
    assert_eq!(body["error"], "validation_failed");
    assert_eq!(body["fields"][0]["field"], "city");

    // Too long for the one invoice field it prints in.
    let long = "x".repeat(100);
    let (code, _, err) = rh(
        &base,
        &[
            "service-address",
            "set",
            GROUP,
            "--address-name",
            "Smith Auto Repair",
            "--line1",
            &long,
            "--line2",
            "Suite 4000",
            "--city",
            "Oakland",
            "--country",
            "US",
        ],
    )
    .await;
    assert_eq!(code, 5, "{err}");
    assert!(err.contains("140"), "{err}");

    // Nothing given is a usage error; blank values are not a way to clear.
    let (code, _, _) = rh(&base, &["invoice-details", "set"]).await;
    assert_eq!(code, 2);
    let (code, _, err) = rh(&base, &["service-address", "set", GROUP, "--city", " "]).await;
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("rh service-address clear"), "{err}");
    let (code, _, err) = rh(&base, &["invoice-details", "set", "--name", ""]).await;
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("rh invoice-details clear"), "{err}");

    assert!(lines(&seen).is_empty(), "{:?}", lines(&seen));
}

#[tokio::test]
async fn a_service_address_is_set_with_its_name_line_and_cleared() {
    let (base, seen) = serve();
    let (code, out, err) = rh(&base, &["service-address", "get", GROUP]).await;
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("No service address"), "{out}");

    let (code, out, err) = rh(
        &base,
        &[
            "service-address",
            "set",
            GROUP,
            "--address-name",
            "Smith Auto Repair",
            "--line1",
            "1550 Passion Vine Cir",
            "--city",
            "Weston",
            "--state",
            "FL",
            "--postal-code",
            "33326",
            "--country",
            "US",
        ],
    )
    .await;
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("Smith Auto Repair, 1550 Passion Vine Cir, Weston, FL 33326, US"),
        "{out}"
    );
    let put = seen.lock().unwrap().last().unwrap().clone();
    assert_eq!(
        put.line,
        format!("PUT /api/v1/ring-groups/{GROUP}/service-address")
    );
    assert_eq!(put.json()["address"]["name"], "Smith Auto Repair");
    assert_eq!(put.json()["address"]["postal_code"], "33326");

    let (code, out, _) = rh(&base, &["service-address", "clear", GROUP, "--dry-run"]).await;
    assert_eq!(code, 0);
    assert!(out.starts_with("Dry run"), "{out}");
    let put = seen.lock().unwrap().last().unwrap().clone();
    assert_eq!(
        put.line,
        format!("PUT /api/v1/ring-groups/{GROUP}/service-address?dry_run=true")
    );
    assert_eq!(put.json(), serde_json::json!({ "address": null }));
}

#[tokio::test]
async fn invoices_are_listed_and_a_pdf_is_saved_without_the_api_key() {
    let (base, seen) = serve();
    let (code, out, err) = rh(&base, &["invoices", "list", GROUP]).await;
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("2026-12-17  $35.00  RH-0001  in_1"), "{out}");
    assert!(out.contains("rh invoices get"), "{out}");

    // Without -o: the links, fetched fresh.
    let (code, out, _) = rh(&base, &["invoices", "get", GROUP, "in_1"]).await;
    assert_eq!(code, 0);
    assert!(
        out.contains(&format!("PDF:  {base}/files/in_1.pdf")),
        "{out}"
    );
    assert!(
        out.contains("Page: https://invoice.stripe.example/i/in_1"),
        "{out}"
    );
    assert_eq!(seen.lock().unwrap().len(), 2, "no download without -o");

    let file = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("rh-invoice-in_2.pdf");
    let _ = std::fs::remove_file(&file);
    let (code, out, err) = rh(
        &base,
        &[
            "invoices",
            "get",
            GROUP,
            "in_2",
            "-o",
            file.to_str().unwrap(),
        ],
    )
    .await;
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("Saved invoice RH-0001"), "{out}");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "%PDF-1.7 /files/in_2.pdf"
    );
    let seen_now = seen.lock().unwrap().clone();
    let download = seen_now.last().unwrap();
    assert_eq!(download.line, "GET /files/in_2.pdf");
    assert_eq!(download.bearer, None, "the API key goes to the API alone");

    // Not a PDF: refused, nothing written.
    let html = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("rh-invoice-in_html.pdf");
    let _ = std::fs::remove_file(&html);
    let (code, _, err) = rh(
        &base,
        &[
            "invoices",
            "get",
            GROUP,
            "in_html",
            "-o",
            html.to_str().unwrap(),
        ],
    )
    .await;
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("isn't a PDF"), "{err}");
    assert!(!html.exists());

    // A plain-http link to another host isn't followed.
    let before = seen.lock().unwrap().len();
    let (code, _, err) = rh(
        &base,
        &[
            "--json",
            "invoices",
            "get",
            GROUP,
            "in_away",
            "-o",
            html.to_str().unwrap(),
        ],
    )
    .await;
    assert_eq!(code, 1, "{err}");
    let body: serde_json::Value = serde_json::from_str(err.trim()).unwrap();
    assert_eq!(body["error"], "bad_reply");
    assert_eq!(
        seen.lock().unwrap().len(),
        before + 1,
        "only the API was asked"
    );
    assert!(!html.exists());

    // An id that isn't one is refused before anything is sent.
    let before = seen.lock().unwrap().len();
    let (code, _, _) = rh(&base, &["invoices", "get", GROUP, "../me"]).await;
    assert_eq!(code, 4);
    assert_eq!(seen.lock().unwrap().len(), before);
}

#[tokio::test]
async fn a_new_group_takes_a_service_address() {
    let (base, seen) = serve();
    let (code, out, err) = rh(
        &base,
        &["groups", "create", "+15105550100", "--name", "Front gate"],
    )
    .await;
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        seen.lock().unwrap().last().unwrap().json(),
        serde_json::json!({ "name": "Front gate", "phone_number": "+15105550100" }),
        "no service_address unless given"
    );

    let (code, out, err) = rh(
        &base,
        &[
            "groups",
            "create",
            "+15105550100",
            "--name",
            "Front gate",
            "--address-name",
            "Smith Auto Repair",
            "--line1",
            "1 Main St",
            "--city",
            "Oakland",
            "--country",
            "US",
        ],
    )
    .await;
    assert_eq!(code, 0, "{out}{err}");
    let body = seen.lock().unwrap().last().unwrap().json();
    assert_eq!(body["name"], "Front gate");
    assert_eq!(body["service_address"]["name"], "Smith Auto Repair");
    assert_eq!(body["service_address"]["city"], "Oakland");

    // The address's name line, refused, is named as the address's.
    let before = seen.lock().unwrap().len();
    let long = "n".repeat(121);
    let (code, _, err) = rh(
        &base,
        &[
            "--json",
            "groups",
            "create",
            "+15105550100",
            "--name",
            "Front gate",
            "--address-name",
            &long,
            "--line1",
            "1 Main St",
            "--city",
            "Oakland",
            "--country",
            "US",
        ],
    )
    .await;
    assert_eq!(code, 5, "{err}");
    let body: serde_json::Value = serde_json::from_str(err.trim()).unwrap();
    assert_eq!(body["fields"][0]["field"], "service_address.name");
    assert_eq!(seen.lock().unwrap().len(), before);
}
