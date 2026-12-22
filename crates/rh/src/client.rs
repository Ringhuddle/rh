//! The `/api/v1` client: sends a request, and reads the reply as its
//! `rh_api::v1` type or the failure as its error body.
//!
//! The HTTP status decides the [`Exit`] code; the body's `error` code and
//! message are passed through unchanged, so a script sees what the server said.

use crate::{Exit, Failure, Outcome};
use reqwest::{Method, RequestBuilder, StatusCode};
use serde::de::DeserializeOwned;
use serde::Serialize;

pub struct Client {
    http: reqwest::Client,
    base_url: String,
    api_key: String,
}

/// The exit code for a status the API failed with.
pub fn exit_for(status: StatusCode) -> Exit {
    match status.as_u16() {
        401 | 403 => Exit::Auth,
        404 => Exit::NotFound,
        429 => Exit::RateLimited,
        400..=499 => Exit::Refused,
        _ => Exit::Failed,
    }
}

impl Client {
    pub fn new(base_url: &str, api_key: &str) -> Self {
        let http = reqwest::Client::builder()
            .user_agent(concat!("rh/", env!("CARGO_PKG_VERSION")))
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("an HTTP client with no custom TLS builds");
        Self {
            http,
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key: api_key.to_string(),
        }
    }

    /// A client with no key, for the requests that take none (device-code
    /// login).
    pub fn anonymous(base_url: &str) -> Self {
        Self::new(base_url, "")
    }

    fn request(&self, method: Method, path: &str, dry_run: bool) -> RequestBuilder {
        let req = self
            .http
            .request(method, format!("{}/api/v1{path}", self.base_url));
        let req = if self.api_key.is_empty() {
            req
        } else {
            req.bearer_auth(&self.api_key)
        };
        if dry_run {
            req.query(&[("dry_run", "true")])
        } else {
            req
        }
    }

    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Outcome<T> {
        self.send(self.request(Method::GET, path, false)).await
    }

    pub async fn get_query<Q: Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        query: &Q,
    ) -> Outcome<T> {
        self.send(self.request(Method::GET, path, false).query(query))
            .await
    }

    pub async fn send_json<B: Serialize, T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: &B,
        dry_run: bool,
    ) -> Outcome<T> {
        self.send(self.request(method, path, dry_run).json(body))
            .await
    }

    pub async fn delete<T: DeserializeOwned>(&self, path: &str, dry_run: bool) -> Outcome<T> {
        self.send(self.request(Method::DELETE, path, dry_run)).await
    }

    /// The file at `url`, an address the server gave (an invoice's PDF, at
    /// Stripe), read without the API key: the key is for the API alone.
    /// Only an https address is fetched, or one on the API's own host (a
    /// server on this machine, in tests).
    pub async fn download(&self, url: &str) -> Outcome<Vec<u8>> {
        let refused = || {
            Failure::new(
                Exit::Failed,
                "bad_reply",
                format!("{} gave a link rh won't follow: {url}", self.base_url),
            )
        };
        let parsed = reqwest::Url::parse(url).map_err(|_| refused())?;
        let api = reqwest::Url::parse(&self.base_url).ok();
        let same_host = api.as_ref().is_some_and(|a| {
            a.scheme() == parsed.scheme()
                && a.host_str() == parsed.host_str()
                && a.port_or_known_default() == parsed.port_or_known_default()
        });
        if parsed.scheme() != "https" && !same_host {
            return Err(refused());
        }
        let res = self.http.get(parsed).send().await.map_err(|e| {
            Failure::new(
                Exit::Unreachable,
                "unreachable",
                format!("Couldn't download {url}: {e}"),
            )
        })?;
        let status = res.status();
        if !status.is_success() {
            return Err(Failure::new(
                Exit::Failed,
                "bad_reply",
                format!("{url} answered {status}. Run the command again for a fresh link."),
            ));
        }
        let bytes = res.bytes().await.map_err(|e| {
            Failure::new(
                Exit::Unreachable,
                "unreachable",
                format!("The download from {url} broke: {e}"),
            )
        })?;
        Ok(bytes.to_vec())
    }

    /// For a request that isn't idempotent: sends it with `idempotency_key`,
    /// and if the connection failed or the server failed, sends it once more
    /// with the same key. The server acts on the key at most once, so the
    /// retry can't add or move anything twice.
    pub async fn send_json_once<B: Serialize, T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: &B,
        dry_run: bool,
        idempotency_key: &str,
    ) -> Outcome<T> {
        let attempt = || {
            self.send(
                self.request(method.clone(), path, dry_run)
                    .header("Idempotency-Key", idempotency_key)
                    .json(body),
            )
        };
        match attempt().await {
            Err(f) if retryable(&f) => {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                attempt().await
            }
            other => other,
        }
    }

    async fn send<T: DeserializeOwned>(&self, req: RequestBuilder) -> Outcome<T> {
        let res = req.send().await.map_err(|e| {
            Failure::new(
                Exit::Unreachable,
                "unreachable",
                format!("Couldn't reach {}: {e}", self.base_url),
            )
        })?;
        let status = res.status();
        let retry_after = res
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok());
        let bytes = res.bytes().await.map_err(|e| {
            Failure::new(
                Exit::Unreachable,
                "unreachable",
                format!("The connection to {} broke: {e}", self.base_url),
            )
        })?;
        if status.is_success() {
            return serde_json::from_slice(&bytes).map_err(|e| {
                Failure::new(
                    Exit::Failed,
                    "bad_reply",
                    format!(
                        "{} sent a reply rh can't read ({e}). Is rh up to date?",
                        self.base_url
                    ),
                )
            });
        }
        Err(failure_from(status, &bytes, retry_after, &self.base_url))
    }
}

/// Whether a failed request may have been lost rather than refused, so that
/// sending it again (with the same idempotency key) is the way to find out.
fn retryable(f: &Failure) -> bool {
    f.exit == Exit::Unreachable || f.error == "internal_error"
}

fn failure_from(
    status: StatusCode,
    body: &[u8],
    retry_after: Option<u64>,
    base_url: &str,
) -> Failure {
    let exit = exit_for(status);
    // Read as the error body's shape with the code as text, so a code newer
    // than this rh still reaches the script exactly as the server sent it.
    #[derive(serde::Deserialize)]
    struct Body {
        error: String,
        message: String,
        #[serde(flatten)]
        details: serde_json::Map<String, serde_json::Value>,
    }
    let Ok(body) = serde_json::from_slice::<Body>(body) else {
        // Not the API's error body: a proxy, or not a RingHuddle server.
        return Failure::new(
            exit,
            "bad_reply",
            format!("{base_url} answered {status} without an API error body. Is the server address right?"),
        );
    };
    let mut message = body.message;
    if let (Exit::RateLimited, Some(secs)) = (exit, retry_after) {
        message = format!("{message} Try again in {secs}s.");
    }
    let mut f = Failure {
        exit,
        error: body.error,
        message,
        details: body.details,
    };
    if let Some(secs) = retry_after {
        f.details.insert("retry_after".into(), secs.into());
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_status_has_its_exit_code() {
        let e = |s: u16| exit_for(StatusCode::from_u16(s).unwrap());
        assert_eq!(e(401), Exit::Auth);
        assert_eq!(e(403), Exit::Auth);
        assert_eq!(e(404), Exit::NotFound);
        assert_eq!(e(422), Exit::Refused);
        assert_eq!(e(400), Exit::Refused);
        assert_eq!(e(429), Exit::RateLimited);
        assert_eq!(e(500), Exit::Failed);
        assert_eq!(e(502), Exit::Failed);
    }

    #[test]
    fn an_error_body_passes_through_with_its_details() {
        let body = br#"{"error":"do_not_forward","message":"No.","phone_number":"+14155550102"}"#;
        let f = failure_from(StatusCode::UNPROCESSABLE_ENTITY, body, None, "http://x");
        assert_eq!(f.exit, Exit::Refused);
        assert_eq!(f.error, "do_not_forward");
        assert_eq!(f.details["phone_number"], "+14155550102");

        // A code newer than this rh reaches the script as sent; the status
        // decides the exit code.
        let body = br#"{"error":"brand_new_code","message":"Hm."}"#;
        let f = failure_from(StatusCode::CONFLICT, body, None, "http://x");
        assert_eq!(
            (f.exit, f.error.as_str()),
            (Exit::Refused, "brand_new_code")
        );
    }

    #[test]
    fn a_rate_limit_says_how_long_to_wait() {
        let body = br#"{"error":"too_many_requests","message":"Slow down."}"#;
        let f = failure_from(StatusCode::TOO_MANY_REQUESTS, body, Some(7), "http://x");
        assert_eq!(f.exit, Exit::RateLimited);
        assert!(f.message.ends_with("Try again in 7s."), "{}", f.message);
        assert_eq!(f.details["retry_after"], 7);
    }

    #[test]
    fn only_a_lost_or_failed_request_is_sent_again() {
        let f = |exit, error: &str| Failure::new(exit, error, "");
        assert!(retryable(&f(Exit::Unreachable, "unreachable")));
        assert!(retryable(&f(Exit::Failed, "internal_error")));
        // A refusal is an answer: sending it again would get the same one.
        assert!(!retryable(&f(Exit::Refused, "duplicate_number")));
        assert!(!retryable(&f(Exit::Failed, "bad_reply")));
        assert!(!retryable(&f(Exit::RateLimited, "too_many_requests")));
    }

    #[test]
    fn a_reply_that_isnt_an_error_body_says_so() {
        let f = failure_from(StatusCode::BAD_GATEWAY, b"<html>", None, "http://x");
        assert_eq!((f.exit, f.error.as_str()), (Exit::Failed, "bad_reply"));
    }
}
