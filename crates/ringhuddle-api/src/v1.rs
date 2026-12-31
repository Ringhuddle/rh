//! Request and response bodies of `/api/v1`.
//!
//! The server serializes these and clients deserialize them, so the two
//! can't disagree about a field. Within v1 changes are additive only: new
//! optional request fields, new response fields, new error codes. Clients
//! ignore response fields they don't know.
//!
//! Requests carry their own [`Check`]: the server runs it at the boundary,
//! and a client can run it before sending.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

mod invoices;
pub use invoices::*;

/// One rejected request field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldError {
    pub field: &'static str,
    pub message: String,
}

impl FieldError {
    pub fn new(field: &'static str, message: impl Into<String>) -> Self {
        Self {
            field,
            message: message.into(),
        }
    }
}

/// The checks a request body must pass that don't need the database.
pub trait Check {
    fn check(&self) -> Result<(), FieldError>;
}

fn no_nul(field: &'static str, s: &str) -> Result<(), FieldError> {
    if s.contains('\0') {
        return Err(FieldError::new(field, "contains a NUL byte"));
    }
    Ok(())
}

// ─── Account ────────────────────────────────────────────────────────────────

/// `GET /api/v1/me`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Me {
    pub user_id: String,
    pub email: String,
    pub api_key: ApiKeyInfo,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ApiKeyInfo {
    pub id: String,
    pub name: String,
    /// Comma-separated, e.g. `"read,write"`.
    pub scopes: String,
    pub created_at: DateTime<Utc>,
    /// `null`: full access. A list: the only ring groups this key can see
    /// or change, including any it started.
    #[serde(default)]
    pub ring_group_ids: Option<Vec<String>>,
}

/// `GET /api/v1/balance`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Balance {
    pub user_id: String,
    /// Bought minutes left (the account's pool).
    pub minute_pool: i64,
    pub auto_reload_enabled: bool,
}

// ─── Ring groups ────────────────────────────────────────────────────────────

/// `GET /api/v1/ring-groups`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RingGroupList {
    pub ring_groups: Vec<RingGroupSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RingGroupSummary {
    pub id: String,
    pub name: String,
    /// The RingHuddle number callers dial, E.164.
    pub phone_number: String,
    pub is_active: bool,
    pub voicemail_guard: bool,
    /// Forwarded calls show the caller's number instead of the group's; a
    /// withheld or malformed caller number still shows the group's.
    #[serde(default)]
    pub show_caller_number: bool,
    /// Only the group's own phones may call into its conferences: a call from
    /// any other number, or a withheld one, is turned away. Without a
    /// `conference` step in the call flow it does nothing.
    #[serde(default)]
    pub conference_members_only: bool,
    /// Its conferences go on until the last person hangs up. When false, one
    /// ends for everyone when the first caller hangs up. Without a
    /// `conference` step in the call flow it does nothing.
    #[serde(default)]
    pub conference_until_last: bool,
    /// When the number first took a call. `None` for a new number that
    /// carriers may not route yet.
    #[serde(default)]
    pub first_call_at: Option<DateTime<Utc>>,
    pub timezone: String,
    pub minute_balance: i64,
    /// The account's auto-reload: one setting for every ring group (as in
    /// [`Balance`]).
    pub auto_reload_enabled: bool,
}

/// `GET /api/v1/ring-groups/{ring_group_id}`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RingGroup {
    pub id: String,
    pub name: String,
    pub phone_number: String,
    pub is_active: bool,
    pub voicemail_guard: bool,
    /// Forwarded calls show the caller's number instead of the group's; a
    /// withheld or malformed caller number still shows the group's.
    #[serde(default)]
    pub show_caller_number: bool,
    /// Only the group's own phones may call into its conferences: a call from
    /// any other number, or a withheld one, is turned away. Without a
    /// `conference` step in the call flow it does nothing.
    #[serde(default)]
    pub conference_members_only: bool,
    /// Its conferences go on until the last person hangs up. When false, one
    /// ends for everyone when the first caller hangs up. Without a
    /// `conference` step in the call flow it does nothing.
    #[serde(default)]
    pub conference_until_last: bool,
    /// When the number first took a call. `None` for a new number that
    /// carriers may not route yet.
    #[serde(default)]
    pub first_call_at: Option<DateTime<Utc>>,
    pub timezone: String,
    pub forward_numbers: Vec<ForwardNumber>,
    /// The call flow's steps, in the order a call goes through them, each
    /// with its own dialing mode and ring time. A number's `tier` is the
    /// step it rings in.
    #[serde(default)]
    pub steps: Vec<Step>,
    /// The call flow as text (see [`CallFlowText`]).
    pub dsl: String,
    /// Things about the group worth telling its owner, such as a phone that
    /// keeps sending calls to voicemail. Empty when there is nothing to say.
    #[serde(default)]
    pub warnings: Vec<RingGroupWarning>,
}

/// One step of a ring group's call flow. A call starts at step 1 and goes
/// to the next step when no one in this one answers within
/// `timeout_seconds`. How a step rings and for how long are settings of that
/// step alone: a ring group has no dialing mode or timeout of its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Step {
    pub step: u32,
    /// How the step's phones ring: `simultaneous` (all at once),
    /// `sequential` (one after another, in their order) or `conference`.
    /// `keypad` is a step that has gate codes and no phones: the caller
    /// enters a code.
    pub mode: StepDialMode,
    /// Seconds the step rings before the call goes to the next step (in a
    /// `sequential` step, seconds each phone rings); for a `keypad` step,
    /// seconds it waits for a code.
    pub timeout_seconds: u32,
}

/// One of [`RingGroup::warnings`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RingGroupWarning {
    /// What kind of warning: one of [`WARNING_KINDS`]. A client that doesn't
    /// know a kind shows `message`.
    pub kind: String,
    /// The forwarding number it is about, when it is about one.
    #[serde(default)]
    pub forward_number_id: Option<String>,
    /// What is wrong and why it matters, in English.
    pub message: String,
    /// `voicemail_streak`: the calls that went to its voicemail, of
    /// `recent_calls`.
    #[serde(default)]
    pub voicemail_calls: Option<u32>,
    /// `voicemail_streak`: its most recent calls looked at (up to 10, from
    /// the last 30 days).
    #[serde(default)]
    pub recent_calls: Option<u32>,
}

/// A forwarding number's voicemail picked up on most of its recent calls
/// (it is off, on Do Not Disturb, or sends calls straight to voicemail):
/// each such call uses a minute, and the voicemail guard's wait holds up the
/// next phone. Snooze or remove it.
pub const WARNING_VOICEMAIL_STREAK: &str = "voicemail_streak";

/// Every [`RingGroupWarning::kind`].
pub const WARNING_KINDS: &[&str] = &[WARNING_VOICEMAIL_STREAK];

pub use crate::dsl::{gate_open_digits_ok, StepDialMode, GATE_OPEN_DIGITS, MAX_GATE_OPEN_DIGITS};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ForwardNumber {
    pub id: String,
    pub phone_number: String,
    pub label: Option<String>,
    /// The call-flow step it rings in.
    pub tier: i64,
    /// One of [`SCHEDULE_TYPES`].
    pub schedule_type: String,
    /// For a `custom` schedule: the days it rings, bit 0 Monday to bit 6 Sunday.
    #[serde(default = "all_days")]
    pub custom_days_mask: i32,
    /// For a `custom` schedule: minutes after midnight, in the group's timezone.
    #[serde(default)]
    pub start_time_minutes: i32,
    #[serde(default = "end_of_day")]
    pub end_time_minutes: i32,
    pub is_snoozed: bool,
    pub snoozed_until: Option<DateTime<Utc>>,
}

fn all_days() -> i32 {
    ALL_DAYS
}
fn end_of_day() -> i32 {
    MINUTES_PER_DAY
}

/// `PATCH /api/v1/ring-groups/{ring_group_id}`. Absent fields are left as
/// they are.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct UpdateRingGroup {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voicemail_guard: Option<bool>,
    /// Show the caller's number on forwarded calls instead of the group's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_caller_number: Option<bool>,
    /// Let only the group's own phones call into its conferences, to start one
    /// or to join one. A phone may call in whatever its hours or snooze. Caller
    /// ID can be faked, so this keeps out strangers and wrong numbers, not
    /// someone determined to get in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conference_members_only: Option<bool>,
    /// Let the group's conferences go on until the last person hangs up,
    /// instead of ending for everyone when the first caller does. Everyone on
    /// the line uses minutes until they hang up, even someone left there
    /// alone. A conference already running keeps the setting it started with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conference_until_last: Option<bool>,
    /// An IANA zone, e.g. `America/Los_Angeles`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    /// False pauses the ring group: callers are turned away until it's resumed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_active: Option<bool>,
}

pub const MAX_NAME_CHARS: usize = 80;

impl Check for UpdateRingGroup {
    fn check(&self) -> Result<(), FieldError> {
        if let Some(name) = &self.name {
            name_ok(name)?;
        }
        if let Some(tz) = &self.timezone {
            no_nul("timezone", tz)?;
            if tz.is_empty() || tz.len() > 64 {
                return Err(FieldError::new("timezone", "Invalid timezone"));
            }
        }
        Ok(())
    }
}

fn name_ok(name: &str) -> Result<(), FieldError> {
    no_nul("name", name)?;
    if name.trim().is_empty() {
        return Err(FieldError::new("name", "Name cannot be empty"));
    }
    if name.trim().chars().count() > MAX_NAME_CHARS {
        return Err(FieldError::new(
            "name",
            format!("Name is longer than {MAX_NAME_CHARS} characters"),
        ));
    }
    Ok(())
}

// ─── Starting and ending a ring group ──────────────────────────────────────

/// `GET /api/v1/available-numbers?area_code=510[&contains=GATE]`: RingHuddle
/// numbers that can be bought now. Letters in `contains` match keypad digits.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct NumberSearch {
    pub area_code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contains: Option<String>,
}

/// The most characters `contains` may have.
pub const MAX_CONTAINS_CHARS: usize = 15;

/// A US or Canadian area code: three digits.
pub fn area_code_ok(area_code: &str) -> bool {
    area_code.len() == 3 && area_code.chars().all(|c| c.is_ascii_digit())
}

impl Check for NumberSearch {
    fn check(&self) -> Result<(), FieldError> {
        if !area_code_ok(&self.area_code) {
            return Err(FieldError::new("area_code", "An area code is three digits"));
        }
        if let Some(c) = &self.contains {
            if c.chars().count() > MAX_CONTAINS_CHARS
                || !c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '*')
            {
                return Err(FieldError::new(
                    "contains",
                    format!("Up to {MAX_CONTAINS_CHARS} letters, digits or *"),
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AvailableNumber {
    pub phone_number: String,
    #[serde(default)]
    pub locality: Option<String>,
    #[serde(default)]
    pub region: Option<String>,
}

/// A nearby or overlay area code that currently has numbers available,
/// suggested when the requested area code has none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SuggestedAreaCode {
    pub area_code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default)]
    pub is_overlay: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AvailableNumbers {
    pub area_code: String,
    pub numbers: Vec<AvailableNumber>,
    /// Nearby or overlay area codes with available numbers right now,
    /// populated when `numbers` is empty for an area-code search.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggested_area_codes: Vec<SuggestedAreaCode>,
}

/// `POST /api/v1/ring-groups`: start a ring group on a number from
/// `GET /available-numbers`. The API never charges a card: the reply is a
/// Stripe Checkout page for the yearly subscription, and the ring group
/// appears once it's paid there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CreateRingGroup {
    pub name: String,
    pub phone_number: String,
    /// Where the number will be used, optional: printed with it on the
    /// group's invoices, the first one included. Set or change it later
    /// with `PUT /ring-groups/{ring_group_id}/service-address`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_address: Option<PostalAddress>,
}

impl CreateRingGroup {
    /// The number's area code, once [`Check::check`] has passed.
    pub fn area_code(&self) -> &str {
        &self.phone_number[2..5]
    }

    /// The service address as checked and stored: trimmed, and `None` when
    /// blank.
    pub fn service_address(&self) -> Option<PostalAddress> {
        ServiceAddress {
            address: self.service_address.clone(),
        }
        .normalized()
        .address
    }

    /// The service address's checks, those of `service_address.set`.
    pub fn check_service_address(&self) -> Result<(), AddressError> {
        ServiceAddress {
            address: self.service_address.clone(),
        }
        .check_service_address()
    }
}

impl Check for CreateRingGroup {
    fn check(&self) -> Result<(), FieldError> {
        name_ok(&self.name)?;
        let p = self.phone_number.as_str();
        if !(p.len() == 12 && p.starts_with("+1") && p[2..].chars().all(|c| c.is_ascii_digit())) {
            return Err(FieldError::new(
                "phone_number",
                "Use a number from /available-numbers, like +15105550123",
            ));
        }
        self.check_service_address().map_err(|e| {
            // `name` alone would read as the group's.
            let field = match e.field {
                "name" => "service_address.name",
                other => other,
            };
            AddressError { field, ..e }.into()
        })
    }
}

/// The reply to `POST /api/v1/ring-groups`. `checkout_url` is absent on a
/// dry run. `ring_group_id` is the id the group will have once it's paid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CheckoutStarted {
    pub ok: bool,
    pub ring_group_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout_url: Option<String>,
    #[serde(default)]
    pub dry_run: bool,
}

/// The reply to `DELETE /api/v1/ring-groups/{id}`. Deleting gives the
/// number up for good, so the API doesn't do it: `confirm_url` opens the
/// site's delete dialog for this group, which shows the refund and asks for
/// the account's second factor if it has one.
///
/// Take the number out of any call box or call forwarding first. Once the
/// group is deleted its number answers no calls, and after
/// `number_held_days` days it goes back to the carrier, who may give it to
/// someone else; `warning` says this in words, to show a person.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DeleteConfirmation {
    pub ok: bool,
    pub ring_group_id: String,
    pub confirm_url: String,
    #[serde(default)]
    pub dry_run: bool,
    /// How long a deleted group's number is held, answering no calls, before
    /// it is released for good.
    #[serde(default)]
    pub number_held_days: i64,
    /// What deleting does to the number, to show before confirming.
    #[serde(default)]
    pub warning: String,
}

/// The reply to a write. `dry_run` is true when the request asked for
/// `?dry_run=true`: everything was checked and nothing was changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Updated {
    pub ok: bool,
    pub ring_group_id: String,
    #[serde(default)]
    pub dry_run: bool,
}

// ─── Gate access codes ──────────────────────────────────────────────────────

/// Digits in a gate PIN.
pub const PIN_DIGITS: std::ops::RangeInclusive<usize> = crate::dsl::PIN_DIGITS;

/// `POST /api/v1/ring-groups/{id}/access-codes` (send an `Idempotency-Key`).
/// A code belongs to a keypad step of the call flow: a caller keys the PIN
/// in at that step. A step holds phones or codes, so `step` names a step
/// with codes, or one with nothing yet (the code makes it a keypad step).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CreateAccessCode {
    /// The keypad step (1 to 10) the code opens the gate at. Required.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
    /// Who or what the code is for, without commas. Absent: "Access code".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// 4 to 8 digits, not already a code of this ring group. Absent: the
    /// server picks 6 random digits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<String>,
    /// Stops working at this time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<DateTime<Utc>>,
    /// Stops working after this many entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_uses: Option<i32>,
    /// When in the week it works, as a phone's hours. Absent: always.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Schedule>,
    /// Make a new step at `step` for it: the step there and the ones after
    /// it move down one. Absent: false, it joins the step there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub new_step: bool,
}

impl Check for CreateAccessCode {
    fn check(&self) -> Result<(), FieldError> {
        match self.step {
            None => {
                return Err(FieldError::new(
                    "step",
                    "Name the keypad step the code belongs to",
                ))
            }
            Some(s) => step_in_range("step", i64::from(s))?,
        }
        if let Some(l) = &self.label {
            no_nul("label", l)?;
            crate::dsl::code_label(Some(l)).map_err(|e| FieldError::new("label", e.to_string()))?;
        }
        if let Some(pin) = &self.pin {
            if !crate::dsl::is_pin(pin) {
                return Err(FieldError::new("pin", "A PIN is 4 to 8 digits"));
            }
        }
        if self
            .max_uses
            .is_some_and(|m| m < 1 || m as u32 > crate::dsl::MAX_CODE_USES)
        {
            return Err(FieldError::new("max_uses", "Between 1 and 100000"));
        }
        if let Some(s) = &self.schedule {
            s.check()?;
        }
        Ok(())
    }
}

/// Whether a code opens the gate now: `active`, or why not: `expired` (past
/// `expires_at`), `used_up` (`use_count` reached `max_uses`) or `off_hours`
/// (outside its schedule).
pub const ACCESS_CODE_STATUSES: [&str; 4] = ["active", "expired", "used_up", "off_hours"];

/// A gate code. Its PIN is only in the reply that made it: a key that can
/// read the account can't learn how to open the gate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AccessCode {
    pub id: String,
    /// The keypad step it opens the gate at.
    pub step: u32,
    pub label: String,
    #[serde(default)]
    pub expires_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub max_uses: Option<i32>,
    pub use_count: i32,
    /// When in the week it works: one of [`SCHEDULE_TYPES`], and for
    /// `custom` the days (bit 0 Monday to bit 6 Sunday) and minutes after
    /// midnight in the group's timezone.
    pub schedule: Schedule,
    /// One of [`ACCESS_CODE_STATUSES`].
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AccessCodes {
    pub ring_group_id: String,
    pub codes: Vec<AccessCode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AccessCodeCreated {
    pub ok: bool,
    pub ring_group_id: String,
    pub code: AccessCode,
    /// The PIN, shown this once.
    pub pin: String,
    #[serde(default)]
    pub dry_run: bool,
}

/// `PUT /api/v1/ring-groups/{id}/access-codes/{code_id}`: the code as it
/// now is (or would be, on a dry run).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AccessCodeChanged {
    pub ok: bool,
    pub ring_group_id: String,
    pub code: AccessCode,
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AccessCodeRemoved {
    pub ok: bool,
    pub ring_group_id: String,
    pub access_code_id: String,
    #[serde(default)]
    pub dry_run: bool,
}

/// `GET /api/v1/ring-groups/{id}/access-codes/log?limit=20[&before=…]`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EntryLogQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<i64>,
    /// `next_before` from the previous page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<DateTime<Utc>>,
}

pub const MAX_LOG_PAGE: i64 = 100;

impl Check for EntryLogQuery {
    fn check(&self) -> Result<(), FieldError> {
        if self.limit.is_some_and(|l| !(1..=MAX_LOG_PAGE).contains(&l)) {
            return Err(FieldError::new("limit", "Between 1 and 100"));
        }
        Ok(())
    }
}

/// One try at the keypad. `entered_digits` is only given for a wrong code:
/// for a right one it would be the PIN.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Entry {
    pub at: DateTime<Utc>,
    pub granted: bool,
    #[serde(default)]
    pub access_code_id: Option<String>,
    #[serde(default)]
    pub entered_digits: Option<String>,
    #[serde(default)]
    pub caller_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EntryLog {
    pub ring_group_id: String,
    pub entries: Vec<Entry>,
    /// Pass as `before` for the next page; absent on the last one.
    #[serde(default)]
    pub next_before: Option<DateTime<Utc>>,
    /// Seconds until the keypad takes codes again, after too many wrong ones.
    #[serde(default)]
    pub locked_out_seconds: Option<u32>,
}

// ─── Calendars ──────────────────────────────────────────────────────────────
//
// A ring group's calendar feeds (iCal addresses), whose events with a
// `ringhuddle:` line change the call while they run. A feed's address is a
// password to the calendar, so it goes in once and never comes back out:
// replies give only its host.

/// The longest calendar address accepted.
pub const MAX_CALENDAR_URL_CHARS: usize = 2048;
/// The longest calendar name.
pub const MAX_CALENDAR_NAME_CHARS: usize = 60;

/// An address the server can fetch: `https://` or `webcal://` (read as
/// https). Whether it is on the public internet and gives a calendar, only
/// the server can say.
fn calendar_url(url: &str) -> Result<(), FieldError> {
    no_nul("url", url)?;
    let url = url.trim();
    let has_host = ["https://", "webcal://"].iter().any(|s| {
        url.get(..s.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(s))
            && url.len() > s.len()
    });
    if !has_host || url.chars().count() > MAX_CALENDAR_URL_CHARS {
        return Err(FieldError::new(
            "url",
            format!(
                "The calendar's iCal address, starting with https:// or webcal://, \
                 of at most {MAX_CALENDAR_URL_CHARS} characters"
            ),
        ));
    }
    Ok(())
}

/// How a calendar's events are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CalendarKind {
    /// An event changes the call only with a `ringhuddle:` line.
    #[default]
    Ical,
    /// An Airbnb hosting calendar: each booking gives a guest gate code, the
    /// guest phone's last 4 digits, from its check-in time on the first day
    /// to its check-out time on the last; blocked nights change nothing.
    Airbnb,
}

/// An Airbnb calendar's check-in time when none is given.
pub const DEFAULT_CHECK_IN: &str = "15:00";
/// An Airbnb calendar's check-out time when none is given.
pub const DEFAULT_CHECK_OUT: &str = "11:00";

/// A time of day, `HH:MM` (24-hour).
fn time_of_day(field: &'static str, t: &str) -> Result<(), FieldError> {
    let ok = t.split_once(':').is_some_and(|(h, m)| {
        h.len() <= 2
            && m.len() == 2
            && h.parse::<u8>().is_ok_and(|h| h < 24)
            && m.parse::<u8>().is_ok_and(|m| m < 60)
    });
    if ok {
        Ok(())
    } else {
        Err(FieldError::new(field, "A time of day, HH:MM (24-hour)"))
    }
}

/// An Airbnb calendar's times, when given: only for an Airbnb calendar.
fn stay_times(
    kind: Option<CalendarKind>,
    check_in: Option<&str>,
    check_out: Option<&str>,
) -> Result<(), FieldError> {
    for (field, t) in [("check_in", check_in), ("check_out", check_out)] {
        let Some(t) = t else { continue };
        if kind != Some(CalendarKind::Airbnb) {
            return Err(FieldError::new(
                field,
                "Only an Airbnb calendar (\"kind\": \"airbnb\") has check-in and check-out times",
            ));
        }
        time_of_day(field, t.trim())?;
    }
    Ok(())
}

/// `POST /api/v1/ring-groups/{id}/calendars/preview`: fetch an address and
/// read it as adding it would, storing nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PreviewCalendar {
    /// The calendar's iCal address (`https://` or `webcal://`).
    pub url: String,
    /// How to read it; absent: `ical`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<CalendarKind>,
    /// An Airbnb calendar's check-in time, `HH:MM` in the group's
    /// timezone; absent: 15:00.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_in: Option<String>,
    /// An Airbnb calendar's check-out time, `HH:MM`; absent: 11:00.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_out: Option<String>,
}

impl Check for PreviewCalendar {
    fn check(&self) -> Result<(), FieldError> {
        calendar_url(&self.url)?;
        stay_times(
            self.kind,
            self.check_in.as_deref(),
            self.check_out.as_deref(),
        )
    }
}

/// `POST /api/v1/ring-groups/{id}/calendars` (send an `Idempotency-Key`).
/// The server fetches the address itself and refuses one that gives no
/// calendar (`calendar_unusable`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AddCalendar {
    /// What to call it. Absent or blank: the calendar's own name, else
    /// "Calendar".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The calendar's iCal address (`https://` or `webcal://`): its secret
    /// address, for a calendar that isn't public.
    pub url: String,
    /// How to read it; absent: `ical`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<CalendarKind>,
    /// An Airbnb calendar's check-in time, `HH:MM` in the group's
    /// timezone; absent: 15:00.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_in: Option<String>,
    /// An Airbnb calendar's check-out time, `HH:MM`; absent: 11:00.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_out: Option<String>,
}

impl Check for AddCalendar {
    fn check(&self) -> Result<(), FieldError> {
        if let Some(name) = &self.name {
            no_nul("name", name)?;
            if name.trim().chars().count() > MAX_CALENDAR_NAME_CHARS {
                return Err(FieldError::new(
                    "name",
                    format!("At most {MAX_CALENDAR_NAME_CHARS} characters"),
                ));
            }
        }
        calendar_url(&self.url)?;
        stay_times(
            self.kind,
            self.check_in.as_deref(),
            self.check_out.as_deref(),
        )
    }
}

/// `PUT /api/v1/ring-groups/{id}/calendars/{calendar_id}`: an Airbnb
/// calendar's check-in and check-out times. The server syncs it again, so
/// its stays move with them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct UpdateCalendar {
    /// `HH:MM`, in the group's timezone; absent: as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_in: Option<String>,
    /// `HH:MM`, in the group's timezone; absent: as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_out: Option<String>,
}

impl Check for UpdateCalendar {
    fn check(&self) -> Result<(), FieldError> {
        stay_times(
            Some(CalendarKind::Airbnb),
            self.check_in.as_deref(),
            self.check_out.as_deref(),
        )
    }
}

/// A calendar feed. Never its address: only its host.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Calendar {
    pub id: String,
    pub name: String,
    pub host: String,
    pub created_at: DateTime<Utc>,
    /// The latest sync, whether it worked or not; absent before the first.
    #[serde(default)]
    pub last_synced_at: Option<DateTime<Utc>>,
    /// Why the latest sync failed; the events from the one before stay.
    #[serde(default)]
    pub last_error: Option<String>,
    /// Events the latest sync left out and why, in English, for people
    /// ("Pool: its time zone Mars/Olympus isn't one we know").
    #[serde(default)]
    pub left_out: Vec<String>,
    #[serde(default)]
    pub kind: CalendarKind,
    /// An Airbnb calendar's check-in time, `HH:MM` in the group's timezone.
    #[serde(default)]
    pub check_in: Option<String>,
    /// An Airbnb calendar's check-out time.
    #[serde(default)]
    pub check_out: Option<String>,
}

/// An event's occurrence, and how a call reads it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CalendarEvent {
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    /// A whole-day event: midnight to midnight in the group's timezone.
    pub all_day: bool,
    pub summary: String,
    /// In English: "rings Alice and Bob; gate code 1357 (Smith)", or
    /// "ignored: …" and why.
    pub reads: String,
    /// It changes nothing (no `ringhuddle:` line, or one a call can't follow).
    pub ignored: bool,
    /// Another event saying who rings runs at the same time; the one that
    /// started latest wins.
    pub overlaps: bool,
}

/// `GET /api/v1/ring-groups/{id}/calendars`: the feeds, and the events of
/// the next 7 days (at most 30) from all of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Calendars {
    pub ring_group_id: String,
    pub calendars: Vec<Calendar>,
    pub events: Vec<CalendarEvent>,
    /// Events of the next 7 days past the 30 listed.
    pub more_events: usize,
}

/// What an address gives now, read against the group's flow. Nothing is
/// stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CalendarPreview {
    pub ring_group_id: String,
    /// How it was read.
    #[serde(default)]
    pub kind: CalendarKind,
    /// The address's host: all of the address a reply carries.
    pub host: String,
    /// The calendar's own name, if it gives one.
    #[serde(default)]
    pub calendar_name: Option<String>,
    /// Its events from now to 90 days ahead.
    pub event_count: usize,
    /// How many of those have a `ringhuddle:` line; for an Airbnb calendar,
    /// how many are stays with a guest code.
    pub marked: usize,
    /// The first 10 of them.
    pub events: Vec<CalendarEvent>,
    /// Those past the first 10.
    pub more_events: usize,
    /// Events it would leave out, and why (English, for people).
    pub left_out: Vec<String>,
    /// It has events but none has a description: the service is likely
    /// sending only busy times, so no `ringhuddle:` line can be read.
    pub no_details: bool,
}

/// The calendar as added (or as it would be, on a dry run), and how many of
/// its events were stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CalendarAdded {
    pub ok: bool,
    pub ring_group_id: String,
    pub calendar: Calendar,
    /// Occurrences from a day ago to 90 days ahead.
    pub events: usize,
    #[serde(default)]
    pub dry_run: bool,
}

/// `POST /api/v1/ring-groups/{id}/calendars/{calendar_id}/sync`. A dry run
/// fetches and reads the calendar and stores nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CalendarSynced {
    pub ok: bool,
    pub ring_group_id: String,
    pub calendar_id: String,
    /// Occurrences from a day ago to 90 days ahead.
    pub events: usize,
    /// Events left out (`Calendar::left_out` says which).
    pub left_out: usize,
    #[serde(default)]
    pub dry_run: bool,
}

/// An Airbnb calendar with its new times (or as it would be, on a dry
/// run), and how many events its sync found.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CalendarUpdated {
    pub ok: bool,
    pub ring_group_id: String,
    pub calendar: Calendar,
    /// Occurrences from a day ago to 90 days ahead.
    pub events: usize,
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CalendarRemoved {
    pub ok: bool,
    pub ring_group_id: String,
    pub calendar_id: String,
    #[serde(default)]
    pub dry_run: bool,
}

// ─── Sessions and API keys ──────────────────────────────────────────────────

/// Where the account is signed in. `id` is a handle for revoking it, not
/// the session's sign-in token.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Session {
    pub id: String,
    #[serde(default)]
    pub device: Option<String>,
    #[serde(default)]
    pub browser: Option<String>,
    #[serde(default)]
    pub ip_address: Option<String>,
    pub started_at: DateTime<Utc>,
    pub last_active_at: DateTime<Utc>,
}

/// `GET /api/v1/sessions`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Sessions {
    pub sessions: Vec<Session>,
}

/// `POST /api/v1/sessions/revoke`: one session (`session`, an `id` from the
/// list) or `all` of them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RevokeSessions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default)]
    pub all: bool,
}

impl Check for RevokeSessions {
    fn check(&self) -> Result<(), FieldError> {
        match (&self.session, self.all) {
            (Some(s), false) => no_nul("session", s),
            (None, true) => Ok(()),
            _ => Err(FieldError::new("session", "Give session or all, not both")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SessionsRevoked {
    pub ok: bool,
    pub revoked: u64,
    #[serde(default)]
    pub dry_run: bool,
}

/// An API key, without its secret. New keys are made on the site, after
/// two-step verification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ApiKey {
    pub id: String,
    pub name: String,
    /// The start of the key, to tell keys apart.
    pub key_prefix: String,
    pub scopes: Vec<String>,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub last_used_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub expires_at: Option<DateTime<Utc>>,
    /// `null`: full access. A list: the only ring groups this key can see
    /// or change, including any it started.
    #[serde(default)]
    pub ring_group_ids: Option<Vec<String>>,
    /// The key this request was made with.
    pub this_key: bool,
    /// An app connected through OAuth (to `/mcp`), not a key someone made:
    /// it has no secret to show, and revoking it disconnects the app.
    #[serde(default)]
    pub connected_app: bool,
}

/// `GET /api/v1/api-keys`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ApiKeys {
    pub api_keys: Vec<ApiKey>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ApiKeyRevoked {
    pub ok: bool,
    pub api_key_id: String,
    /// The request revoked its own key; the next one needs another.
    pub revoked_this_key: bool,
    #[serde(default)]
    pub dry_run: bool,
}

// ─── What API keys did ──────────────────────────────────────────────────────

/// `GET /api/v1/activity[?api_key_id=&limit=&cursor=]`: the changes the
/// account's API keys asked for in the last 90 days, newest first.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ActivityQuery {
    /// Only this key's activity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

impl Check for ActivityQuery {
    fn check(&self) -> Result<(), FieldError> {
        if let Some(k) = &self.api_key_id {
            no_nul("api_key_id", k)?;
        }
        page_ok(self.limit, self.cursor.as_deref())
    }
}

/// One change a key asked for: refused ones and dry runs too.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ActivityEntry {
    pub id: String,
    pub at: DateTime<Utc>,
    pub api_key_id: String,
    /// The key's name and prefix when it was used; they stay after it's revoked.
    pub key_name: String,
    pub key_prefix: String,
    /// The operation's id, e.g. `forward_number.add`.
    pub operation: String,
    /// What the operation does, in English.
    pub summary: String,
    #[serde(default)]
    pub ring_group_id: Option<String>,
    /// The reply's HTTP status.
    pub status: u16,
    /// It worked (a 2xx reply).
    pub ok: bool,
    /// Checked only; nothing was saved.
    pub dry_run: bool,
    /// Answered from an earlier request with the same `Idempotency-Key`,
    /// without acting again.
    pub replayed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Activity {
    pub entries: Vec<ActivityEntry>,
    /// Pass as `cursor` for the next page; absent on the last one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

// ─── Minutes and billing ────────────────────────────────────────────────────

/// `POST /api/v1/minute-packs`: a Stripe Checkout page for one pack. The API
/// never charges a card; the minutes arrive when the page is paid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MinutePackCheckout {
    pub ok: bool,
    pub minutes: i32,
    pub price_cents: i64,
    /// Absent on a dry run.
    #[serde(default)]
    pub checkout_url: Option<String>,
    #[serde(default)]
    pub dry_run: bool,
}

/// `PUT /api/v1/auto-reload`
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SetAutoReload {
    pub enabled: bool,
}

impl Check for SetAutoReload {
    fn check(&self) -> Result<(), FieldError> {
        Ok(())
    }
}

/// Auto-reload, one setting for the account: when on, the saved card is
/// charged `pack_price_cents` for `pack_minutes` whenever a live ring group's
/// minutes left (its included allowance plus the pool) drop below
/// `below_minutes`. The pack's minutes go into the pool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AutoReload {
    pub ok: bool,
    pub enabled: bool,
    /// Without a saved card nothing can be reloaded; `rh card` adds one.
    pub has_card: bool,
    pub below_minutes: i32,
    pub pack_minutes: i32,
    pub pack_price_cents: i64,
    #[serde(default)]
    pub dry_run: bool,
}

/// `POST /api/v1/card`: where a person adds or changes the card. It asks
/// for two-step verification on the site, then opens Stripe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CardLink {
    pub ok: bool,
    pub card_url: String,
}

// ─── Device-code login ──────────────────────────────────────────────────────

/// The most characters a program's name for itself may have.
pub const MAX_CLIENT_NAME_CHARS: usize = 64;

/// `POST /api/v1/device-logins`: a program asks for an API key. No key needed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct StartDeviceLogin {
    /// What the program calls itself, shown to the person approving, e.g.
    /// `"rh on laptop"`. Becomes the key's name unless they change it.
    pub client_name: String,
    /// `"read"` asks for a key that can only read. The approval page then
    /// says so and offers no other kind, and the key has the `read` scope
    /// alone. Left out, the person approving chooses. Any other value is
    /// refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission: Option<KeyPermission>,
}

/// What a program can ask for its key to be held to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum KeyPermission {
    /// Read only: the `read` scope alone.
    Read,
}

impl Check for StartDeviceLogin {
    fn check(&self) -> Result<(), FieldError> {
        let n = self.client_name.trim();
        if n.is_empty()
            || n.chars().count() > MAX_CLIENT_NAME_CHARS
            || n.chars().any(char::is_control)
        {
            return Err(FieldError::new(
                "client_name",
                format!("1 to {MAX_CLIENT_NAME_CHARS} characters, no control characters"),
            ));
        }
        Ok(())
    }
}

/// The reply: show `user_code` and `verification_uri` to the person, then poll
/// `POST /device-logins/token` every `interval` seconds with `device_code`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DeviceLogin {
    /// Secret: only the program polling should have it.
    pub device_code: String,
    /// For the person to type, e.g. `"BKTW-QHZM"`.
    pub user_code: String,
    pub verification_uri: String,
    /// The same page with the code filled in.
    pub verification_uri_complete: String,
    /// Seconds until the codes stop working.
    pub expires_in: u64,
    /// Seconds to wait between polls.
    pub interval: u64,
}

/// `POST /api/v1/device-logins/token`. No key needed. Until the person
/// decides, the reply is `400 authorization_pending` (or `slow_down`: add 5
/// seconds to the interval); then the key, `access_denied`, or, after 10
/// minutes, `expired_token`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FinishDeviceLogin {
    pub device_code: String,
}

impl Check for FinishDeviceLogin {
    fn check(&self) -> Result<(), FieldError> {
        no_nul("device_code", &self.device_code)?;
        if self.device_code.is_empty() || self.device_code.len() > 128 {
            return Err(FieldError::new("device_code", "1 to 128 characters"));
        }
        Ok(())
    }
}

/// The new key. Its secret is shown this once; it can't be read again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DeviceKey {
    /// The secret, for `Authorization: Bearer`.
    pub api_key: String,
    pub key: ApiKeyInfo,
}

// ─── Webhooks ───────────────────────────────────────────────────────────────

/// The events a webhook can ask for.
///
/// - `call.completed`: a call to a ring group ended (answered or not).
///   `data`: `{ id, at, ring_group_id, ring_group_name, caller_number,
///   answered_by, duration_seconds }`, as in [`Call`].
/// - `minutes.low`: a ring group has fewer than 20 minutes left (its
///   allowance plus the pool) and auto-reload is off; sent with the email,
///   at most once a day. `data`: `{ threshold_minutes }`.
///
/// `ping`, sent by `POST /webhooks/{id}/test`, goes to one webhook whatever
/// its events.
pub const WEBHOOK_EVENTS: [&str; 2] = ["call.completed", "minutes.low"];
/// The longest webhook address accepted.
pub const MAX_WEBHOOK_URL_CHARS: usize = 2048;

/// A webhook, without its secret.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Webhook {
    pub id: String,
    /// Where deliveries are POSTed: HTTPS, on the public internet.
    pub url: String,
    pub events: Vec<String>,
    pub created_at: DateTime<Utc>,
    /// The latest attempt to deliver to it, and its HTTP status (absent if
    /// it didn't connect).
    #[serde(default)]
    pub last_attempt_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub last_status: Option<u16>,
    #[serde(default)]
    pub last_error: Option<String>,
    /// After a rotation, until when deliveries are also signed with the
    /// secret it replaced.
    #[serde(default)]
    pub previous_secret_expires_at: Option<DateTime<Utc>>,
}

/// `GET /api/v1/webhooks`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Webhooks {
    pub webhooks: Vec<Webhook>,
}

/// `POST /api/v1/webhooks`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CreateWebhook {
    pub url: String,
    /// Some of [`WEBHOOK_EVENTS`].
    pub events: Vec<String>,
}

impl Check for CreateWebhook {
    fn check(&self) -> Result<(), FieldError> {
        no_nul("url", &self.url)?;
        let url = self.url.trim();
        if !url.starts_with("https://") || url.chars().count() > MAX_WEBHOOK_URL_CHARS {
            return Err(FieldError::new(
                "url",
                format!("An https:// address of at most {MAX_WEBHOOK_URL_CHARS} characters"),
            ));
        }
        if self.events.is_empty() {
            return Err(FieldError::new("events", "Choose at least one event"));
        }
        for (i, e) in self.events.iter().enumerate() {
            if !WEBHOOK_EVENTS.contains(&e.as_str()) {
                return Err(FieldError::new(
                    "events",
                    format!("Unknown event {e:?}; one of {}", WEBHOOK_EVENTS.join(", ")),
                ));
            }
            if self.events[..i].contains(e) {
                return Err(FieldError::new("events", format!("{e} is listed twice")));
            }
        }
        Ok(())
    }
}

/// The reply: the webhook, and its signing secret, shown this once (absent
/// on a dry run).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WebhookCreated {
    pub ok: bool,
    pub webhook: Webhook,
    #[serde(default)]
    pub secret: Option<String>,
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WebhookRemoved {
    pub ok: bool,
    pub webhook_id: String,
    #[serde(default)]
    pub dry_run: bool,
}

/// `POST /api/v1/webhooks/{id}/test`: a `ping` is queued; it's sent within
/// a few minutes, and the webhook's `last_status` then says how it went.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WebhookTestQueued {
    pub ok: bool,
    pub webhook_id: String,
    /// A dry run checks the webhook exists and queues nothing.
    #[serde(default)]
    pub dry_run: bool,
}

/// `POST /api/v1/webhooks/{id}/rotate-secret`: the webhook has a new
/// secret, shown this once (absent on a dry run). The one it replaced keeps
/// signing too until `previous_secret_expires_at` (24 hours), so the
/// receiver can switch without missing a delivery.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WebhookSecretRotated {
    pub ok: bool,
    pub webhook_id: String,
    #[serde(default)]
    pub secret: Option<String>,
    #[serde(default)]
    pub previous_secret_expires_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub dry_run: bool,
}

/// The JSON body of every delivery. Headers: `RingHuddle-Event` (the type),
/// `RingHuddle-Delivery` (this attempt's delivery id) and
/// `RingHuddle-Signature: t=<unix seconds>,v1=<hex HMAC-SHA256 of
/// "<t>.<body>" with the webhook's secret>`. For a day after the secret is
/// rotated there are two `v1=` entries, one per secret; accept either.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WebhookEvent {
    /// The same for every webhook and every retry of this event.
    pub id: String,
    #[serde(rename = "type")]
    pub event_type: String,
    pub created_at: DateTime<Utc>,
    pub data: serde_json::Value,
}

// ─── Call history and the ledger ────────────────────────────────────────────

/// A page of a list that grows: `limit` (default [`DEFAULT_PAGE`], at most
/// [`MAX_PAGE`]) and `cursor`, the previous page's `next_cursor`.
pub const DEFAULT_PAGE: i64 = 50;
pub const MAX_PAGE: i64 = 200;

fn page_ok(limit: Option<i64>, cursor: Option<&str>) -> Result<(), FieldError> {
    if limit.is_some_and(|l| !(1..=MAX_PAGE).contains(&l)) {
        return Err(FieldError::new(
            "limit",
            format!("Between 1 and {MAX_PAGE}"),
        ));
    }
    if let Some(c) = cursor {
        no_nul("cursor", c)?;
        if Cursor::parse(c).is_none() {
            return Err(FieldError::new(
                "cursor",
                "Not a cursor from a previous page",
            ));
        }
    }
    Ok(())
}

/// Where a page ends: the last row's time and id. Opaque to clients.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    pub at: DateTime<Utc>,
    pub id: String,
}

impl Cursor {
    pub fn encode(&self) -> String {
        format!("{}.{}", self.at.timestamp_micros(), self.id)
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let (micros, id) = raw.split_once('.')?;
        if id.is_empty() {
            return None;
        }
        Some(Self {
            at: DateTime::from_timestamp_micros(micros.parse().ok()?)?,
            id: id.to_string(),
        })
    }
}

/// `GET /api/v1/calls`: newest first, of every ring group or of one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CallsQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ring_group_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

impl Check for CallsQuery {
    fn check(&self) -> Result<(), FieldError> {
        if let Some(rg) = &self.ring_group_id {
            no_nul("ring_group_id", rg)?;
        }
        page_ok(self.limit, self.cursor.as_deref())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Call {
    pub id: String,
    pub at: DateTime<Utc>,
    pub ring_group_id: String,
    pub ring_group_name: String,
    pub caller_number: String,
    /// The forwarding number that joined the call; absent if no one did.
    #[serde(default)]
    pub answered_by: Option<String>,
    /// That number's name when the call ended, if it had one.
    #[serde(default)]
    pub answered_by_label: Option<String>,
    pub duration_seconds: i64,
    /// Minutes the call took from the pool: the caller's leg plus every
    /// leg's `minutes`.
    pub minutes: i64,
    /// Each forwarded phone the call rang, in the group's ringing order.
    /// Empty for calls from before 2026-11-21 that weren't conferences.
    #[serde(default)]
    pub legs: Vec<CallLeg>,
}

/// One forwarded phone on a [`Call`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CallLeg {
    pub phone_number: String,
    /// The number's name when the call ended, if it had one.
    #[serde(default)]
    pub label: Option<String>,
    pub outcome: LegOutcome,
    /// Minutes this phone took from the pool, beyond the caller's: a
    /// conference member's time, or the minute for picking up without
    /// pressing 1.
    pub minutes: i64,
    /// How long this phone was on the call; 0 when it only rang.
    #[serde(default)]
    pub duration_seconds: i64,
    /// When it started ringing and when it picked up. Missing for calls
    /// before 2026-11-23, and for any phone SignalWire didn't report them for.
    #[serde(default)]
    pub ringing_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub answered_at: Option<DateTime<Utc>>,
    /// When it stopped ringing or hung up.
    #[serde(default)]
    pub ended_at: Option<DateTime<Utc>>,
}

impl Call {
    /// When the call's first phone started ringing: where its ring timeline
    /// starts. `None` when no phone has a ringing time.
    pub fn rang_from(&self) -> Option<DateTime<Utc>> {
        self.legs.iter().filter_map(|l| l.ringing_at).min()
    }
}

/// A phone's place on its call's ring timeline, in seconds from
/// [`Call::rang_from`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegTimes {
    pub rang: i64,
    pub answered: Option<i64>,
    pub ended: Option<i64>,
}

impl CallLeg {
    /// Its times from `from`, or `None` when it has no ringing time. Never
    /// negative, and never out of order: clocks that disagree by a moment
    /// don't draw a phone hanging up before it rang.
    pub fn times_from(&self, from: DateTime<Utc>) -> Option<LegTimes> {
        let secs = |t: DateTime<Utc>| (t - from).num_seconds().max(0);
        let rang = secs(self.ringing_at?);
        let answered = self.answered_at.map(|t| secs(t).max(rang));
        let ended = self.ended_at.map(|t| secs(t).max(answered.unwrap_or(rang)));
        Some(LegTimes {
            rang,
            answered,
            ended,
        })
    }
}

/// Seconds as a clock reads them: `0:07`, `1:09`, `61:40`.
pub fn clock(secs: i64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// What a forwarded phone did on a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum LegOutcome {
    /// Joined the call: pressed 1 at the voicemail guard, or picked up with
    /// the guard off.
    Connected,
    /// Picked up at the voicemail guard and didn't press 1 (often its
    /// voicemail answering). Uses a minute.
    Declined,
    /// Only rang.
    NoAnswer,
}

impl LegOutcome {
    /// The wire name: `connected`, `declined` or `no_answer`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Connected => "connected",
            Self::Declined => "declined",
            Self::NoAnswer => "no_answer",
        }
    }

    /// From its wire name; anything else is `None`.
    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Connected, Self::Declined, Self::NoAnswer]
            .into_iter()
            .find(|o| o.as_str() == name)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Calls {
    pub calls: Vec<Call>,
    /// Absent on the last page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// `GET /api/v1/ledger`: every charge, purchase, refund and minute used,
/// newest first.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct LedgerQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

impl Check for LedgerQuery {
    fn check(&self) -> Result<(), FieldError> {
        page_ok(self.limit, self.cursor.as_deref())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct LedgerEntry {
    pub id: String,
    pub at: DateTime<Utc>,
    /// e.g. `minute_debit`, `minute_block`, `deposit`, `refund`.
    pub kind: String,
    /// In English, for people; branch on `kind` and `memo`.
    pub description: String,
    /// Money in (positive) or out (negative), in cents.
    pub amount_cents: i64,
    /// Minutes added to (positive) or taken from (negative) the pool.
    pub minutes_delta: i32,
    /// What the entry was for, with its details (`kind` inside says which);
    /// absent on old entries.
    #[serde(default)]
    pub memo: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Ledger {
    pub entries: Vec<LedgerEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

// ─── Forwarding numbers ─────────────────────────────────────────────────────

/// When a forwarding number rings.
pub const SCHEDULE_TYPES: [&str; 4] = ["always", "weekdays", "after_hours", "custom"];
/// Every day of the week, as a `custom_days_mask`.
pub const ALL_DAYS: i32 = 0b111_1111;
pub const MINUTES_PER_DAY: i32 = 1440;

fn step_in_range(field: &'static str, step: i64) -> Result<(), FieldError> {
    if (1..=i64::from(crate::dsl::MAX_STEP)).contains(&step) {
        Ok(())
    } else {
        Err(FieldError::new(
            field,
            format!("Step must be between 1 and {}", crate::dsl::MAX_STEP),
        ))
    }
}

fn label_ok(label: &Option<String>) -> Result<(), FieldError> {
    if let Some(l) = label {
        no_nul("label", l)?;
        crate::text::optional_label(Some(l))
            .map_err(|e| FieldError::new("label", e.to_string()))?;
    }
    Ok(())
}

fn phone_ok(phone: &str) -> Result<(), FieldError> {
    no_nul("phone_number", phone)?;
    crate::phone::ValidatedForwardNumber::parse(phone, true)
        .map(|_| ())
        .map_err(|e| FieldError::new("phone_number", e.to_string()))
}

/// `POST /api/v1/ring-groups/{ring_group_id}/numbers`: add a phone. Not
/// idempotent: send an `Idempotency-Key` to retry safely. The reply is the
/// new [`ForwardNumber`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AddForwardNumber {
    /// Any common format; stored as E.164.
    pub phone_number: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The call-flow step it rings in; 1 when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<i64>,
    /// Make a new step at `tier` for it: the step there and the ones after
    /// it move down one. Absent: false, it joins the step there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub new_step: bool,
}

impl Check for AddForwardNumber {
    fn check(&self) -> Result<(), FieldError> {
        phone_ok(&self.phone_number)?;
        label_ok(&self.label)?;
        if let Some(t) = self.tier {
            step_in_range("tier", t)?;
        }
        Ok(())
    }
}

/// When a number rings: one of [`SCHEDULE_TYPES`], and for `custom`, the
/// days and hours. Absent fields take the whole week and the whole day.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Schedule {
    pub schedule_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_days_mask: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_time_minutes: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_time_minutes: Option<i32>,
}

impl Check for Schedule {
    fn check(&self) -> Result<(), FieldError> {
        if !SCHEDULE_TYPES.contains(&self.schedule_type.as_str()) {
            return Err(FieldError::new(
                "schedule_type",
                format!("Schedule type must be one of {SCHEDULE_TYPES:?}"),
            ));
        }
        if let Some(m) = self.custom_days_mask {
            if !(0..=ALL_DAYS).contains(&m) {
                return Err(FieldError::new(
                    "custom_days_mask",
                    format!("Custom days mask must be between 0 and {ALL_DAYS}"),
                ));
            }
        }
        for (field, v) in [
            ("start_time_minutes", self.start_time_minutes),
            ("end_time_minutes", self.end_time_minutes),
        ] {
            if let Some(v) = v {
                if !(0..=MINUTES_PER_DAY).contains(&v) {
                    return Err(FieldError::new(
                        field,
                        format!("Must be between 0 and {MINUTES_PER_DAY} minutes"),
                    ));
                }
            }
        }
        Ok(())
    }
}

/// `PATCH /api/v1/ring-groups/{ring_group_id}/numbers/{number_id}`. Absent
/// fields are left as they are; an empty `label` removes the label. The
/// reply is the number as it now is ([`ForwardNumber`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct UpdateForwardNumber {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone_number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<i64>,
    /// Make a new step at `tier` for it: the step there and the ones after
    /// it move down one. Absent: false, it joins the step there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub new_step: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Schedule>,
}

impl Check for UpdateForwardNumber {
    fn check(&self) -> Result<(), FieldError> {
        if let Some(p) = &self.phone_number {
            phone_ok(p)?;
        }
        label_ok(&self.label)?;
        if let Some(t) = self.tier {
            step_in_range("tier", t)?;
        }
        if let Some(s) = &self.schedule {
            s.check()?;
        }
        Ok(())
    }
}

/// Which way a number moves in its step's ring order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Up,
    Down,
}

/// `POST /api/v1/ring-groups/{ring_group_id}/numbers/{number_id}/move`. Not
/// idempotent (two moves up go two places): send an `Idempotency-Key`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MoveForwardNumber {
    pub direction: Direction,
}

impl Check for MoveForwardNumber {
    fn check(&self) -> Result<(), FieldError> {
        Ok(())
    }
}

/// `POST /api/v1/ring-groups/{ring_group_id}/steps/{step}/move`: a whole
/// step trades places with the one above or below it, phones, codes and
/// settings together. Steps are always numbered 1…N. Not idempotent: send
/// an `Idempotency-Key`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MoveStep {
    pub direction: Direction,
}

impl Check for MoveStep {
    fn check(&self) -> Result<(), FieldError> {
        Ok(())
    }
}

/// `PATCH /api/v1/ring-groups/{ring_group_id}/steps/{step}`: change how one
/// step of the call flow rings. Absent fields are left as they are. To ring
/// a step's phones one after another instead of all at once, set its `mode`
/// to `sequential`; the phones stay in the step.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct UpdateStep {
    /// `simultaneous` (all the step's phones at once), `sequential` (one
    /// after another, in their order) or `conference`. Not `keypad`: a step
    /// is a keypad because it has gate codes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<StepDialMode>,
    /// Seconds the step rings before the next step, 5 to 120 (in a
    /// `sequential` step, seconds each phone rings); for a keypad step,
    /// seconds it waits for a code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_seconds: Option<u32>,
}

impl Check for UpdateStep {
    fn check(&self) -> Result<(), FieldError> {
        if self.mode.is_none() && self.timeout_seconds.is_none() {
            return Err(FieldError::new(
                "mode",
                "Nothing to change: give mode, timeout_seconds or both",
            ));
        }
        if self.mode == Some(StepDialMode::Keypad) {
            return Err(FieldError::new(
                "mode",
                "A step is a keypad because it has gate codes; choose simultaneous, sequential or conference",
            ));
        }
        if let Some(t) = self.timeout_seconds {
            if !(crate::dsl::MIN_STEP_TIMEOUT_SECS..=crate::dsl::MAX_STEP_TIMEOUT_SECS).contains(&t)
            {
                return Err(FieldError::new(
                    "timeout_seconds",
                    format!(
                        "Must be between {} and {} seconds",
                        crate::dsl::MIN_STEP_TIMEOUT_SECS,
                        crate::dsl::MAX_STEP_TIMEOUT_SECS
                    ),
                ));
            }
        }
        Ok(())
    }
}

/// The step as it now is (or would be, on a dry run).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct StepUpdated {
    pub ok: bool,
    pub ring_group_id: String,
    pub step: u32,
    pub mode: StepDialMode,
    pub timeout_seconds: u32,
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct StepMoved {
    pub ok: bool,
    pub ring_group_id: String,
    /// The step's number before the move.
    pub step: u32,
    /// False when it was already first (or last).
    pub moved: bool,
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Moved {
    pub ok: bool,
    pub ring_group_id: String,
    pub forward_number_id: String,
    /// False when the number was already first (or last) in its step.
    pub moved: bool,
    #[serde(default)]
    pub dry_run: bool,
}

/// `DELETE /api/v1/ring-groups/{ring_group_id}/numbers/{number_id}`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Removed {
    pub ok: bool,
    pub ring_group_id: String,
    pub forward_number_id: String,
    #[serde(default)]
    pub dry_run: bool,
}

/// The reply to adding or changing a number: the number as it now is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ForwardNumberChanged {
    pub ok: bool,
    pub ring_group_id: String,
    pub forward_number: ForwardNumber,
    #[serde(default)]
    pub dry_run: bool,
}

// ─── Call flow ──────────────────────────────────────────────────────────────

/// `GET /api/v1/ring-groups/{ring_group_id}/dsl`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CallFlowText {
    pub ring_group_id: String,
    pub dsl: String,
}

/// `GET /api/v1/ring-groups/{ring_group_id}/now`: what a call does right
/// now, and when that next changes, in words (the flow tab's "Now / Next").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CallFlowNow {
    pub ring_group_id: String,
    /// The timezone the times are in: the group's.
    pub timezone: String,
    /// "Now: rings Alice and Bob, then the keypad (codes that work: Master)."
    pub now: String,
    /// When that next changes; `null` when nothing on the schedule does.
    pub next_at: Option<DateTime<Utc>>,
    /// "From today 17:00: rings Bob.", or that nothing scheduled changes it.
    pub next: String,
}

/// `PUT /api/v1/ring-groups/{ring_group_id}/dsl`: replaces the group's steps
/// and numbers with the ones in `dsl`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ApplyCallFlow {
    pub dsl: String,
}

pub const MAX_DSL_BYTES: usize = 10_000;

impl Check for ApplyCallFlow {
    fn check(&self) -> Result<(), FieldError> {
        no_nul("dsl", &self.dsl)?;
        if self.dsl.trim().is_empty() {
            return Err(FieldError::new("dsl", "DSL cannot be empty"));
        }
        if self.dsl.len() > MAX_DSL_BYTES {
            return Err(FieldError::new(
                "dsl",
                "DSL exceeds maximum allowed length of 10,000 characters",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CallFlowApplied {
    pub ok: bool,
    pub ring_group_id: String,
    pub total_numbers: usize,
    /// The flow as stored, in canonical form.
    pub dsl: String,
    #[serde(default)]
    pub dry_run: bool,
}

// ─── Snooze ─────────────────────────────────────────────────────────────────

/// `POST /api/v1/ring-groups/{ring_group_id}/snooze`: stop one number, or
/// the whole group, ringing for a while, or end a snooze.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Snooze {
    /// The number to snooze; absent (or `"group"`) snoozes the whole group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward_number_id: Option<String>,
    /// One of [`SNOOZE_DURATIONS`] or [`SNOOZE_ENDS`].
    pub duration: String,
}

/// How long a snooze lasts.
pub const SNOOZE_DURATIONS: [&str; 3] = ["24h", "7d", "14d"];
/// Ways to say "stop snoozing".
pub const SNOOZE_ENDS: [&str; 5] = ["off", "cancel", "active", "resume", "none"];

impl Check for Snooze {
    fn check(&self) -> Result<(), FieldError> {
        if let Some(id) = &self.forward_number_id {
            no_nul("forward_number_id", id)?;
        }
        let d = self.duration.as_str();
        if !SNOOZE_DURATIONS.contains(&d) && !SNOOZE_ENDS.contains(&d) {
            return Err(FieldError::new(
                "duration",
                format!(
                    "Invalid snooze duration '{d}'. Must be one of: {:?}",
                    [&SNOOZE_DURATIONS[..], &SNOOZE_ENDS[..]].concat()
                ),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Snoozed {
    pub ok: bool,
    pub ring_group_id: String,
    /// Set when one number was snoozed rather than the group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward_number_id: Option<String>,
    /// `None` when the snooze was ended.
    pub snoozed_until: Option<DateTime<Utc>>,
    #[serde(default)]
    pub dry_run: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_795_000_000 + secs, 0).unwrap()
    }

    fn leg(rang: Option<i64>, answered: Option<i64>, ended: Option<i64>) -> CallLeg {
        CallLeg {
            phone_number: "+14155550101".into(),
            label: None,
            outcome: LegOutcome::NoAnswer,
            minutes: 0,
            duration_seconds: 0,
            ringing_at: rang.map(at),
            answered_at: answered.map(at),
            ended_at: ended.map(at),
        }
    }

    /// A call's timeline starts at its first ring, whichever phone that was.
    #[test]
    fn a_calls_timeline_starts_at_its_first_ring() {
        let call = |legs| Call {
            id: "cl".into(),
            at: at(100),
            ring_group_id: "rg".into(),
            ring_group_name: "Gate".into(),
            caller_number: "+13105550000".into(),
            answered_by: None,
            answered_by_label: None,
            duration_seconds: 0,
            minutes: 0,
            legs,
        };
        let c = call(vec![
            leg(Some(5), None, Some(30)),
            leg(None, None, Some(9)),
            leg(Some(3), None, Some(20)),
        ]);
        assert_eq!(c.rang_from(), Some(at(3)));
        assert_eq!(call(vec![leg(None, None, Some(9))]).rang_from(), None);
    }

    /// A phone's times count from the call's first ring, never go negative
    /// and never run backwards, and a phone with no ringing time has none.
    #[test]
    fn a_phones_times_count_from_the_first_ring_in_order() {
        assert_eq!(
            leg(Some(5), Some(12), Some(74)).times_from(at(3)),
            Some(LegTimes {
                rang: 2,
                answered: Some(9),
                ended: Some(71)
            })
        );
        assert_eq!(
            leg(Some(5), None, None).times_from(at(3)),
            Some(LegTimes {
                rang: 2,
                answered: None,
                ended: None
            })
        );
        // Clocks a moment apart: rang before the start, picked up before it
        // rang, ended before it picked up.
        assert_eq!(
            leg(Some(1), Some(4), Some(4)).times_from(at(3)),
            Some(LegTimes {
                rang: 0,
                answered: Some(1),
                ended: Some(1)
            })
        );
        assert_eq!(
            leg(Some(8), Some(6), Some(5)).times_from(at(3)),
            Some(LegTimes {
                rang: 5,
                answered: Some(5),
                ended: Some(5)
            })
        );
        assert_eq!(leg(None, Some(6), Some(9)).times_from(at(3)), None);
    }

    #[test]
    fn a_clock_reads_minutes_and_two_digit_seconds() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(7), "0:07");
        assert_eq!(clock(69), "1:09");
        assert_eq!(clock(3700), "61:40");
    }

    #[test]
    fn an_update_rejects_what_the_server_would() {
        let ok = UpdateRingGroup {
            name: Some("Front gate".into()),
            timezone: Some("America/Los_Angeles".into()),
            ..Default::default()
        };
        assert_eq!(ok.check(), Ok(()));
        let field = |u: UpdateRingGroup| u.check().unwrap_err().field;
        assert_eq!(
            field(UpdateRingGroup {
                name: Some("  ".into()),
                ..Default::default()
            }),
            "name"
        );
        assert_eq!(
            field(UpdateRingGroup {
                name: Some("x".repeat(81)),
                ..Default::default()
            }),
            "name"
        );
    }

    /// Left out, the conference settings aren't sent, so an update of
    /// something else can't change them; a server that doesn't send them reads
    /// as off.
    #[test]
    fn the_conference_settings_are_asked_for_by_name() {
        assert_eq!(
            serde_json::to_value(UpdateRingGroup::default()).unwrap(),
            serde_json::json!({})
        );
        let on = UpdateRingGroup {
            conference_members_only: Some(true),
            ..Default::default()
        };
        assert_eq!(on.check(), Ok(()));
        let wire = serde_json::json!({ "conference_members_only": true });
        assert_eq!(serde_json::to_value(&on).unwrap(), wire);
        assert_eq!(serde_json::from_value::<UpdateRingGroup>(wire).unwrap(), on);

        let mut group = serde_json::json!({
            "id": "rg_1", "name": "Family", "phone_number": "+13105550000",
            "is_active": true, "voicemail_guard": true, "timezone": "America/Los_Angeles",
            "forward_numbers": [], "dsl": "",
        });
        let read =
            |g: &serde_json::Value| -> RingGroup { serde_json::from_value(g.clone()).unwrap() };
        assert!(!read(&group).conference_members_only);
        group["conference_members_only"] = true.into();
        assert!(read(&group).conference_members_only);

        let last = UpdateRingGroup {
            conference_until_last: Some(true),
            ..Default::default()
        };
        assert_eq!(last.check(), Ok(()));
        let wire = serde_json::json!({ "conference_until_last": true });
        assert_eq!(serde_json::to_value(&last).unwrap(), wire);
        assert!(!read(&group).conference_until_last);
        group["conference_until_last"] = true.into();
        assert!(read(&group).conference_until_last);
    }

    #[test]
    fn a_step_change_names_a_dialing_mode_or_a_ring_time_in_range() {
        let field = |u: UpdateStep| u.check().unwrap_err().field;
        assert_eq!(
            UpdateStep {
                mode: Some(StepDialMode::Sequential),
                timeout_seconds: Some(120),
            }
            .check(),
            Ok(())
        );
        assert_eq!(field(UpdateStep::default()), "mode");
        assert_eq!(
            field(UpdateStep {
                mode: Some(StepDialMode::Keypad),
                timeout_seconds: None,
            }),
            "mode"
        );
        for t in [4, 121] {
            assert_eq!(
                field(UpdateStep {
                    mode: None,
                    timeout_seconds: Some(t),
                }),
                "timeout_seconds"
            );
        }
        let from_json: UpdateStep = serde_json::from_str(r#"{"mode":"sequential"}"#).unwrap();
        assert_eq!(from_json.mode, Some(StepDialMode::Sequential));
    }

    #[test]
    fn a_number_request_rejects_what_the_server_would() {
        let add = |phone: &str, tier: Option<i64>| AddForwardNumber {
            new_step: false,
            phone_number: phone.into(),
            label: Some("Desk".into()),
            tier,
        };
        assert_eq!(add("(415) 555-0101", Some(2)).check(), Ok(()));
        assert_eq!(add("911", None).check().unwrap_err().field, "phone_number");
        assert_eq!(
            add("4155550101", Some(11)).check().unwrap_err().field,
            "tier"
        );
        assert_eq!(
            add("4155550101", Some(0)).check().unwrap_err().field,
            "tier"
        );

        let sched = |t: &str, mask: Option<i32>, end: Option<i32>| UpdateForwardNumber {
            schedule: Some(Schedule {
                schedule_type: t.into(),
                custom_days_mask: mask,
                start_time_minutes: Some(540),
                end_time_minutes: end,
            }),
            ..Default::default()
        };
        assert_eq!(sched("custom", Some(0b0011111), Some(1020)).check(), Ok(()));
        assert_eq!(
            sched("sometimes", None, None).check().unwrap_err().field,
            "schedule_type"
        );
        assert_eq!(
            sched("custom", Some(128), None).check().unwrap_err().field,
            "custom_days_mask"
        );
        assert_eq!(
            sched("custom", None, Some(1441)).check().unwrap_err().field,
            "end_time_minutes"
        );
        let label = UpdateForwardNumber {
            label: Some("x".repeat(61)),
            ..Default::default()
        };
        assert_eq!(label.check().unwrap_err().field, "label");
        // An empty label is how a label is removed.
        let clear = UpdateForwardNumber {
            label: Some(String::new()),
            ..Default::default()
        };
        assert_eq!(clear.check(), Ok(()));
    }

    #[test]
    fn a_snooze_takes_a_duration_or_an_end() {
        let s = |d: &str| Snooze {
            forward_number_id: None,
            duration: d.into(),
        };
        assert_eq!(s("7d").check(), Ok(()));
        assert_eq!(s("off").check(), Ok(()));
        assert_eq!(s("3d").check().unwrap_err().field, "duration");
    }

    #[test]
    fn a_calendar_needs_an_https_or_webcal_address_and_a_short_name() {
        let add = |name: Option<&str>, url: &str| AddCalendar {
            name: name.map(str::to_string),
            url: url.into(),
            kind: None,
            check_in: None,
            check_out: None,
        };
        assert_eq!(
            add(None, "https://calendar.example.com/a.ics").check(),
            Ok(())
        );
        assert_eq!(
            add(Some("Rentals"), " WEBCAL://p01-caldav.icloud.com/x ").check(),
            Ok(())
        );
        for url in [
            "",
            "  ",
            "http://calendar.example.com/a.ics",
            "calendar.example.com/a.ics",
            "https://calendar.example.com/a\0.ics",
        ] {
            assert_eq!(add(None, url).check().unwrap_err().field, "url", "{url:?}");
        }
        let long = format!("https://example.com/{}", "a".repeat(MAX_CALENDAR_URL_CHARS));
        assert_eq!(add(None, &long).check().unwrap_err().field, "url");
        let name = "x".repeat(MAX_CALENDAR_NAME_CHARS + 1);
        assert_eq!(
            add(Some(&name), "https://example.com/a.ics")
                .check()
                .unwrap_err()
                .field,
            "name"
        );
        assert_eq!(
            add(Some("a\0b"), "https://example.com/a.ics")
                .check()
                .unwrap_err()
                .field,
            "name"
        );
        let preview = |url: &str| PreviewCalendar {
            url: url.into(),
            kind: None,
            check_in: None,
            check_out: None,
        };
        assert_eq!(preview("webcal://example.com/a.ics").check(), Ok(()));
        assert_eq!(
            preview("ftp://example.com").check().unwrap_err().field,
            "url"
        );
    }

    /// Times are an Airbnb calendar's only, each `HH:MM`.
    #[test]
    fn an_airbnb_calendar_takes_check_in_and_check_out_times() {
        let url = "https://www.airbnb.com/calendar/ical/1.ics?s=x";
        let add = |kind, check_in: Option<&str>, check_out: Option<&str>| AddCalendar {
            name: None,
            url: url.into(),
            kind,
            check_in: check_in.map(str::to_string),
            check_out: check_out.map(str::to_string),
        };
        let airbnb = Some(CalendarKind::Airbnb);
        assert_eq!(add(airbnb, None, None).check(), Ok(()), "the defaults");
        assert_eq!(add(airbnb, Some("16:30"), Some("9:00")).check(), Ok(()));
        assert_eq!(add(Some(CalendarKind::Ical), None, None).check(), Ok(()));
        for (kind, check_in, check_out, field) in [
            (None, Some("15:00"), None, "check_in"),
            (Some(CalendarKind::Ical), None, Some("11:00"), "check_out"),
            (airbnb, Some("24:00"), None, "check_in"),
            (airbnb, Some("3pm"), None, "check_in"),
            (airbnb, None, Some("11:5"), "check_out"),
            (airbnb, None, Some("11:60"), "check_out"),
            (airbnb, None, Some(""), "check_out"),
        ] {
            assert_eq!(
                add(kind, check_in, check_out).check().unwrap_err().field,
                field,
                "{check_in:?} {check_out:?}"
            );
        }
        let preview = PreviewCalendar {
            url: url.into(),
            kind: None,
            check_in: Some("15:00".into()),
            check_out: None,
        };
        assert_eq!(preview.check().unwrap_err().field, "check_in");
        let update = |i: Option<&str>, o: Option<&str>| UpdateCalendar {
            check_in: i.map(str::to_string),
            check_out: o.map(str::to_string),
        };
        assert_eq!(update(Some("15:00"), Some("11:00")).check(), Ok(()));
        assert_eq!(update(None, Some("10:00")).check(), Ok(()), "one of them");
        assert_eq!(
            update(Some("15:00"), Some("noon"))
                .check()
                .unwrap_err()
                .field,
            "check_out"
        );
        assert_eq!(
            serde_json::to_value(CalendarKind::Airbnb).unwrap(),
            serde_json::json!("airbnb")
        );
    }

    #[test]
    fn a_device_login_asks_for_a_read_only_key_or_says_nothing() {
        let plain = StartDeviceLogin {
            client_name: "rh on laptop".into(),
            permission: None,
        };
        // Nothing asked: the field isn't sent, so the request is the one a
        // server from before the field knows.
        let unsaid = r#"{"client_name":"rh on laptop"}"#;
        assert_eq!(serde_json::to_string(&plain).unwrap(), unsaid);
        assert_eq!(
            serde_json::from_str::<StartDeviceLogin>(unsaid).unwrap(),
            plain
        );
        let read_only = StartDeviceLogin {
            permission: Some(KeyPermission::Read),
            ..plain.clone()
        };
        let sent = r#"{"client_name":"rh on laptop","permission":"read"}"#;
        assert_eq!(serde_json::to_string(&read_only).unwrap(), sent);
        assert_eq!(
            serde_json::from_str::<StartDeviceLogin>(sent).unwrap(),
            read_only
        );
        assert_eq!(read_only.check(), Ok(()));
        // `read` is the only value: a request can narrow the key, never
        // widen it. Anything else doesn't parse, so the server refuses it
        // and never reads it as "the person chooses".
        for other in [
            r#""read_write""#,
            r#""read,write""#,
            r#""write""#,
            r#""Read""#,
            r#""*""#,
            r#""""#,
            "true",
            "1",
        ] {
            let body = format!(r#"{{"client_name":"rh","permission":{other}}}"#);
            assert!(
                serde_json::from_str::<StartDeviceLogin>(&body).is_err(),
                "{other} was accepted"
            );
        }
    }

    #[test]
    fn a_call_flow_must_have_text_within_the_size_limit() {
        let a = |d: String| ApplyCallFlow { dsl: d };
        assert_eq!(a("# Step 1\n+13105550100".into()).check(), Ok(()));
        assert!(a(" \n".into()).check().is_err());
        assert!(a("x".repeat(MAX_DSL_BYTES + 1)).check().is_err());
    }
}

#[cfg(test)]
mod cursor_tests {
    use super::*;

    #[test]
    fn a_cursor_reads_back_as_written_and_junk_is_refused() {
        let c = Cursor {
            at: DateTime::from_timestamp_micros(1_795_000_000_123_456).unwrap(),
            id: "call.with.dots".into(),
        };
        assert_eq!(Cursor::parse(&c.encode()), Some(c));
        for junk in ["", "abc", "123", "123.", ".id", "x.id"] {
            assert_eq!(Cursor::parse(junk), None, "{junk}");
        }
        let q = LedgerQuery {
            limit: Some(201),
            cursor: None,
        };
        assert_eq!(q.check().unwrap_err().field, "limit");
    }
}
