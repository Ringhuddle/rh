//! The error body every `/api/v1` failure returns.
//!
//! ```json
//! { "error": "not_found", "message": "Ring group not found" }
//! ```
//!
//! `error` is a stable code from [`ErrorCode`]: clients branch on it, never
//! on `message`, which is for people and may be reworded. Some codes carry
//! more fields alongside (`new_number_limit` has `limit` and `window_days`);
//! they arrive in [`ErrorBody::details`]. The HTTP status says which kind of
//! failure it is: 4xx the request, 5xx the server.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ErrorCode {
    /// 401: no API key sent.
    Unauthorized,
    /// 401: the key is unknown, revoked or expired.
    InvalidApiKey,
    /// 403: the key lacks the scope this operation needs.
    InsufficientScope,
    /// 403: the key is limited to some ring groups, and this operation is
    /// about the whole account (listing keys, buying minutes, the account's
    /// activity).
    KeyLimitedToGroups,
    /// 404: no such route, or nothing of that id in this account.
    NotFound,
    /// 405: the route exists but not with this method.
    MethodNotAllowed,
    /// 400: the body isn't JSON, or doesn't have the expected shape.
    MalformedJson,
    /// 400: the body contains a NUL byte.
    NullByteDetected,
    /// 413: the body is over 64 KB.
    PayloadTooLarge,
    /// 422: a field is out of range; `fields` names which.
    ValidationFailed,
    /// 422: the call-flow text doesn't parse.
    DslParseError,
    /// 422: a number can't be forwarded to (e.g. it's one of the account's
    /// own RingHuddle numbers).
    InvalidForwardNumber,
    /// 422: the person at `phone_number` asked not to receive forwarded calls.
    DoNotForward,
    /// 422: the account added `limit` new numbers in `window_days` days.
    NewNumberLimit,
    /// 422: the ring group already has its maximum of `max` numbers.
    TooManyNumbers,
    /// 422: the ring group already has the number at `phone_number`.
    DuplicateNumber,
    /// 422: this `Idempotency-Key` was used for a different request.
    IdempotencyKeyReused,
    /// 409: a request with this `Idempotency-Key` is still being handled.
    IdempotencyKeyInUse,
    /// 403: the feature (e.g. the `conference` strategy) isn't enabled for
    /// this account.
    FeatureNotEnabled,
    /// 422: the ring group's subscription was canceled, so it can't be
    /// resumed; start a new one on the site.
    SubscriptionCanceled,
    /// 403: the account's email address isn't verified yet; verify it on
    /// the site first.
    EmailNotVerified,
    /// 409: another ring group already has the number at `phone_number`;
    /// search again.
    NumberTaken,
    /// 503: a provider (the phone carrier, or Stripe) didn't answer. Safe to
    /// retry.
    ProviderUnavailable,
    /// 403: buying minutes and auto-reload need a ring group first; minutes
    /// are for its calls.
    NoRingGroup,
    /// 400: device-code login: the person hasn't approved the code yet; poll
    /// again after the interval (RFC 8628).
    AuthorizationPending,
    /// 400: device-code login: polled too soon; add 5 seconds to the interval.
    SlowDown,
    /// 400: device-code login: the codes ran out (10 minutes), or were used;
    /// start again.
    ExpiredToken,
    /// 400: device-code login: the person declined.
    AccessDenied,
    /// 422: the account already has its maximum of `max` webhooks.
    TooManyWebhooks,
    /// 422: the calendar address gave no calendar, so nothing was stored.
    /// `problem` says which: `refused` (not a public https address),
    /// `unreachable`, `status` (it answered, but not 2xx), `too_large` (over
    /// 2 MB) or `not_ical`.
    CalendarUnusable,
    /// 502: the calendar couldn't be fetched or read this time. Its events
    /// from the last sync stay, and the calendar's `last_error` says why.
    CalendarSyncFailed,
    /// 429: too many requests; wait the `Retry-After` header's seconds.
    TooManyRequests,
    /// 403: the account is suspended: every request is refused until it's
    /// lifted. Write to support@ringhuddle.com to dispute it.
    AccountSuspended,
    /// 403: this would let RingHuddle charge the saved card later (turning
    /// auto-reload on), so a person does it on the site, signed in, after
    /// confirming it's them. No API key or connected app can, whatever its
    /// access. `confirm_url` is the site page where it's done.
    ConfirmOnSite,
    /// 500: the server failed. Safe to retry an idempotent request.
    InternalError,
    /// A code this client version doesn't know; treat by HTTP status.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ErrorBody {
    pub error: ErrorCode,
    pub message: String,
    #[serde(flatten)]
    pub details: serde_json::Map<String, serde_json::Value>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn codes_and_their_details_read_from_the_wire() {
        let body: ErrorBody = serde_json::from_value(json!({
            "error": "new_number_limit",
            "message": "You've added 15 new phone numbers…",
            "limit": 15,
            "window_days": 30
        }))
        .unwrap();
        assert_eq!(body.error, ErrorCode::NewNumberLimit);
        assert_eq!(body.details["limit"], 15);
        assert_eq!(body.details["window_days"], 30);
    }

    #[test]
    fn a_code_this_version_does_not_know_still_reads() {
        let body: ErrorBody =
            serde_json::from_value(json!({ "error": "added_later", "message": "m" })).unwrap();
        assert_eq!(body.error, ErrorCode::Unknown);
    }

    #[test]
    fn codes_are_written_in_snake_case() {
        assert_eq!(
            serde_json::to_value(ErrorCode::InsufficientScope).unwrap(),
            "insufficient_scope"
        );
        assert_eq!(
            serde_json::to_value(ErrorCode::ConfirmOnSite).unwrap(),
            "confirm_on_site"
        );
    }
}
