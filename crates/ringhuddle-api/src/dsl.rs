//! Declarative Call Flow Domain-Specific Language (DSL).
//!
//! Provides formal parsing, lossless round-trip serialization, and validation
//! for text-based call flows (step numbers, dialing modes, timeouts, forward
//! numbers, gate codes and labels).
//!
//! # Format Specification
//!
//! ```text
//! # Step 1 (sequential, 20s)
//! +14155550101 (Front desk)
//! +14155550102 (Manager)
//!
//! # Step 2 (15s)
//! code 4821 (Master)
//! code 1357 (Packages, until 2026-12-01, 5 uses, Mon-Fri 9:00-17:00)
//! ```
//!
//! A step holds phone numbers or gate codes, never both. A step with codes is
//! a keypad step: the caller hears "enter your access code", and any of the
//! step's codes opens the gate (the server checks it). A wrong code,
//! `#` or no digits goes on to the next step. Where it sits says what it does:
//! alone, the gate takes only codes; after the phones, a person answers first;
//! first with `no prompt` (`# Step 1 (no prompt, 10s)`), it listens for a code
//! without asking before the phones ring. A keypad step has no dialing mode,
//! and listens 15 seconds unless it says otherwise. A right code sends the
//! intercom 9 (most open on it), or the step's own tone: `sends 9w9`, 1 to
//! 20 of 0-9, `*`, `#` and `w` (a half-second pause). Codes that need a
//! different tone go in a step of their own.
//!
//! A code line is `code <PIN> (<name>, <settings>)`: a PIN of 4 to 8 digits,
//! then a name (no commas; "Access code" when left out) and any of, in any
//! order (written back in this one):
//!
//! - `until 2026-12-01` (through the end of that day) or
//!   `until 2026-12-01 18:00` (up to that time), in the group's timezone;
//! - `5 uses` (`1 use`): stops working after that many entries;
//! - when in the week it works, as a phone's hours: `weekdays` (Monday to
//!   Friday, 8:00 to 18:00), `after hours` (the rest of the week), or days
//!   and hours such as `Mon-Fri 9:00-17:00`, `Tue Thu 10:00-14:00` or
//!   `daily 22:00-6:00` (overnight). Without one it works at any hour.

use crate::phone::{PhoneValidationError, ValidatedForwardNumber};
use crate::text::{optional_label, LabelError};
use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use thiserror::Error;

pub const MAX_CALLFLOW_NUMBERS: usize = 10;
/// The most gate codes one ring group has.
pub const MAX_CALLFLOW_CODES: usize = 50;
/// Steps are numbered 1 to this.
pub const MAX_STEP: u32 = 10;
pub const MIN_STEP_TIMEOUT_SECS: u32 = 5;
pub const MAX_STEP_TIMEOUT_SECS: u32 = 120;
pub const DEFAULT_STEP_TIMEOUT_SECS: u32 = 20;
/// How long a keypad step listens when it doesn't say.
pub const DEFAULT_KEYPAD_TIMEOUT_SECS: u32 = 15;
/// Digits in a gate PIN.
pub const PIN_DIGITS: std::ops::RangeInclusive<usize> = 4..=8;
/// The name of a code given none.
pub const DEFAULT_CODE_LABEL: &str = "Access code";
/// What a keypad step sends the intercom when a right code is entered, when
/// its header doesn't say (`sends 9w9`). Most intercoms open on 9.
pub const DEFAULT_SENDS: &str = "9";
/// The characters an open tone is made of: tones, and `w` for a half-second
/// pause.
pub const GATE_OPEN_DIGITS: &str = "0123456789*#w";
pub const MAX_GATE_OPEN_DIGITS: usize = 20;

/// Whether `digits` is an open tone: 1 to 20 of [`GATE_OPEN_DIGITS`] with
/// at least one tone, such as `9`, `9999`, `*9` or `9w9`.
pub fn gate_open_digits_ok(digits: &str) -> bool {
    (1..=MAX_GATE_OPEN_DIGITS).contains(&digits.len())
        && digits.chars().all(|c| GATE_OPEN_DIGITS.contains(c))
        && digits.chars().any(|c| c != 'w')
}
/// The most uses a code can be limited to.
pub const MAX_CODE_USES: u32 = 100_000;

#[derive(Debug, Error, PartialEq, Eq, Clone)]
pub enum CallFlowDslError {
    #[error("Line {line}: Invalid step number '{raw}'")]
    UnreadableStepNumber { line: usize, raw: String },

    #[error("Line {line}: '{raw}' — {error}")]
    InvalidPhone {
        line: usize,
        raw: String,
        error: PhoneValidationError,
    },

    #[error("Line {line}: {error}")]
    InvalidLabel { line: usize, error: LabelError },

    #[error("Line {line}: Duplicate phone number '{phone}' cannot appear multiple times in the same ring group")]
    DuplicatePhone { line: usize, phone: String },

    #[error("Maximum of {max} phone numbers allowed per group (got {actual})")]
    MaxNumbersExceeded { max: usize, actual: usize },

    #[error("Invalid step number {step}: step must be between 1 and 10")]
    InvalidStepNumber { step: i64 },

    #[error("Line {line}: '{setting}' isn't a step setting. Write a dialing mode (simultaneous, sequential or conference) and a timeout such as 20s; a step with gate codes can also say no prompt and sends 9w9")]
    UnknownStepSetting { line: usize, setting: String },

    #[error("Line {line}: a step rings for 5 to 120 seconds (got {seconds}s)")]
    StepTimeoutOutOfRange { line: usize, seconds: u32 },

    #[error("Line {line}: a step can hold phone numbers or gate codes, not both")]
    MixedStep { line: usize },

    #[error("Line {line}: step {step} has gate codes, so it listens for a code: leave out the dialing mode")]
    ModeOnKeypadStep { line: usize, step: u32 },

    #[error("Line {line}: only a step with gate codes can skip the prompt or send a tone")]
    NoPromptWithoutCodes { line: usize },

    #[error("Line {line}: step {step} has keypad settings but no gate codes: add a code, such as code 4821 (Front gate)")]
    KeypadWithoutCodes { line: usize, step: u32 },

    #[error("Line {line}: '{raw}' isn't an open tone: write sends and 1 to 20 of 0-9, * and #, with w for a half-second pause (such as sends 9 or sends 9w9)")]
    InvalidSends { line: usize, raw: String },

    #[error("Line {line}: a gate code's PIN is 4 to 8 digits (got '{raw}')")]
    InvalidPin { line: usize, raw: String },

    #[error("Line {line}: the PIN {pin} is already a code of this ring group")]
    DuplicatePin { line: usize, pin: String },

    #[error("Line {line}: {error}")]
    InvalidCodeLabel { line: usize, error: CodeLabelError },

    #[error("Line {line}: '{setting}' isn't a code setting. Write until 2026-12-01, 5 uses, weekdays, after hours, or days and hours such as Mon-Fri 9:00-17:00")]
    UnknownCodeSetting { line: usize, setting: String },

    #[error(
        "Line {line}: '{raw}' isn't a date: write until 2026-12-01, or until 2026-12-01 18:00"
    )]
    InvalidCodeExpiry { line: usize, raw: String },

    #[error("Line {line}: a code is used 1 to 100000 times (got '{raw}')")]
    InvalidCodeUses { line: usize, raw: String },

    #[error("Line {line}: '{raw}': {reason}")]
    InvalidCodeHours {
        line: usize,
        raw: String,
        reason: &'static str,
    },

    #[error("Line {line}: a code can have one expiry, one use limit and one set of hours")]
    RepeatedCodeSetting { line: usize },

    #[error("Maximum of {max} gate codes allowed per group (got {actual})")]
    MaxCodesExceeded { max: usize, actual: usize },
}

/// Why a gate code's name isn't taken.
#[derive(Debug, Error, PartialEq, Eq, Clone)]
pub enum CodeLabelError {
    #[error("{0}")]
    Label(LabelError),
    #[error("a gate code's name can't contain a comma")]
    Comma,
}

/// A gate code's name: a label without commas (in the flow text, a comma
/// starts the code's settings). Blank is [`DEFAULT_CODE_LABEL`].
pub fn code_label(raw: Option<&str>) -> Result<String, CodeLabelError> {
    let label = optional_label(raw).map_err(CodeLabelError::Label)?;
    match label {
        Some(l) if l.contains(',') => Err(CodeLabelError::Comma),
        Some(l) => Ok(l),
        None => Ok(DEFAULT_CODE_LABEL.to_string()),
    }
}

/// Whether `pin` is a gate PIN: 4 to 8 digits.
pub fn is_pin(pin: &str) -> bool {
    PIN_DIGITS.contains(&pin.len()) && pin.chars().all(|c| c.is_ascii_digit())
}

/// Dialing strategy for a specific escalation step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum StepDialMode {
    #[default]
    Simultaneous,
    Sequential,
    Conference,
    /// A step with gate codes: the caller enters one. Not written in the
    /// text: a step is a keypad because it has codes.
    Keypad,
}

impl StepDialMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Simultaneous => "simultaneous",
            Self::Sequential => "sequential",
            Self::Conference => "conference",
            Self::Keypad => "keypad",
        }
    }
}

impl fmt::Display for StepDialMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for StepDialMode {
    type Err = String;

    /// The dialing modes a step header names. `keypad` isn't one: a step is
    /// a keypad because it has gate codes.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_lowercase().as_str() {
            "simultaneous" | "blast" => Ok(Self::Simultaneous),
            "sequential" | "cascade" => Ok(Self::Sequential),
            "conference" | "huddle" => Ok(Self::Conference),
            other => Err(format!(
                "Unknown step dialing mode '{other}'. Expected 'simultaneous', 'sequential' or 'conference'"
            )),
        }
    }
}

/// A single forward number within a step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CallFlowNumber {
    pub phone_number: String,
    pub label: Option<String>,
    pub tier: i64,
}

/// When in the week a gate code works, as a phone's hours are set
/// (`schedule_type` on a forwarding number). Days are a mask, Monday bit 0
/// to Sunday bit 6; minutes are after midnight in the group's timezone, and
/// a start after the end runs overnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum CodeHours {
    #[default]
    Always,
    /// Monday to Friday, 8:00 to 18:00.
    Weekdays,
    /// Outside Monday to Friday 8:00 to 18:00.
    AfterHours,
    Custom {
        days_mask: u8,
        start_minute: u16,
        end_minute: u16,
    },
}

/// All seven days in [`CodeHours::Custom`]'s mask.
pub const ALL_DAYS_MASK: u8 = 127;
const DAY_NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MINUTES_PER_DAY: u16 = 1440;

impl CodeHours {
    /// As a phone's schedule is stored: `(schedule_type, custom_days_mask,
    /// start_time_minutes, end_time_minutes)`.
    pub fn to_schedule(self) -> (&'static str, i32, i32, i32) {
        match self {
            Self::Always => ("always", 127, 0, 1440),
            Self::Weekdays => ("weekdays", 127, 0, 1440),
            Self::AfterHours => ("after_hours", 127, 0, 1440),
            Self::Custom {
                days_mask,
                start_minute,
                end_minute,
            } => (
                "custom",
                i32::from(days_mask),
                i32::from(start_minute),
                i32::from(end_minute),
            ),
        }
    }

    /// From a stored schedule. An unknown type works at any hour, as a
    /// phone's does.
    pub fn from_schedule(schedule_type: &str, days_mask: i32, start: i32, end: i32) -> Self {
        match schedule_type {
            "weekdays" => Self::Weekdays,
            "after_hours" => Self::AfterHours,
            "custom" => Self::Custom {
                days_mask: days_mask.clamp(0, 127) as u8,
                start_minute: start.clamp(0, 1440) as u16,
                end_minute: end.clamp(0, 1440) as u16,
            },
            _ => Self::Always,
        }
    }

    /// The setting as the flow text writes it; `None` for [`Self::Always`].
    pub fn to_text(self) -> Option<String> {
        match self {
            Self::Always => None,
            Self::Weekdays => Some("weekdays".into()),
            Self::AfterHours => Some("after hours".into()),
            Self::Custom {
                days_mask,
                start_minute,
                end_minute,
            } => Some(format!(
                "{} {}-{}",
                days_text(days_mask),
                clock(start_minute),
                clock(end_minute)
            )),
        }
    }

    /// Reads [`Self::to_text`]'s forms. `Ok(None)`: not an hours setting.
    fn parse(raw: &str) -> Result<Option<Self>, &'static str> {
        let lower = raw.to_lowercase();
        match lower.as_str() {
            "weekdays" => return Ok(Some(Self::Weekdays)),
            "after hours" => return Ok(Some(Self::AfterHours)),
            _ => {}
        }
        let mut words: Vec<&str> = lower.split_whitespace().collect();
        let Some(range) = words.pop() else {
            return Ok(None);
        };
        let Some((start, end)) = range.split_once('-') else {
            return Ok(None);
        };
        let (Some(start), Some(end)) = (minute_of(start, false), minute_of(end, true)) else {
            // Days and a word that isn't a time range: say so only if the
            // rest names days.
            return if !words.is_empty() && days_mask(&words).is_some() {
                Err("write the hours as 9:00-17:00")
            } else {
                Ok(None)
            };
        };
        if words.is_empty() {
            return Err("name the days first, such as Mon-Fri 9:00-17:00 or daily 9:00-17:00");
        }
        let Some(mask) = days_mask(&words) else {
            return Ok(None);
        };
        if start == end {
            return Err("the hours start and end at the same time");
        }
        Ok(Some(Self::Custom {
            days_mask: mask,
            start_minute: start,
            end_minute: end,
        }))
    }
}

fn clock(minute: u16) -> String {
    format!("{}:{:02}", minute / 60, minute % 60)
}

/// `9:00` or `09:30` as minutes after midnight; `24:00` only as an end.
fn minute_of(raw: &str, is_end: bool) -> Option<u16> {
    let (h, m) = raw.split_once(':')?;
    if h.is_empty() || h.len() > 2 || m.len() != 2 {
        return None;
    }
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    let minute = h.checked_mul(60)?.checked_add(m)?;
    let ok = m < 60 && (minute < MINUTES_PER_DAY || (is_end && minute == MINUTES_PER_DAY));
    ok.then_some(minute)
}

fn day_index(name: &str) -> Option<usize> {
    DAY_NAMES.iter().position(|d| d.eq_ignore_ascii_case(name))
}

/// `daily`, or day names and ranges (`mon-fri`, `sat`, `fri-mon`).
fn days_mask(words: &[&str]) -> Option<u8> {
    if words == ["daily"] {
        return Some(ALL_DAYS_MASK);
    }
    let mut mask = 0u8;
    for word in words {
        match word.split_once('-') {
            Some((a, b)) => {
                let (a, b) = (day_index(a)?, day_index(b)?);
                let mut d = a;
                loop {
                    mask |= 1 << d;
                    if d == b {
                        break;
                    }
                    d = (d + 1) % 7;
                }
            }
            None => mask |= 1 << day_index(word)?,
        }
    }
    Some(mask)
}

/// The mask as the text writes it: `daily`, runs of three days or more as
/// ranges (`Mon-Fri`), the others by name.
fn days_text(mask: u8) -> String {
    if mask & ALL_DAYS_MASK == ALL_DAYS_MASK {
        return "daily".into();
    }
    let on = |d: usize| mask & (1 << d) != 0;
    let mut parts = Vec::new();
    let mut d = 0;
    while d < 7 {
        if !on(d) {
            d += 1;
            continue;
        }
        let start = d;
        while d + 1 < 7 && on(d + 1) {
            d += 1;
        }
        if d - start >= 2 {
            parts.push(format!("{}-{}", DAY_NAMES[start], DAY_NAMES[d]));
        } else {
            parts.extend((start..=d).map(|i| DAY_NAMES[i].to_string()));
        }
        d += 1;
    }
    parts.join(" ")
}

/// A gate code in a keypad step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CallFlowCode {
    /// 4 to 8 digits.
    pub pin: String,
    pub label: String,
    /// The first moment it no longer works, in the group's timezone.
    #[serde(default)]
    pub expires_local: Option<NaiveDateTime>,
    /// Stops working after this many entries.
    #[serde(default)]
    pub max_uses: Option<u32>,
    #[serde(default)]
    pub hours: CodeHours,
}

impl CallFlowCode {
    /// The line the flow text writes for it.
    pub fn to_line(&self) -> String {
        let mut settings = vec![self.label.clone()];
        if let Some(at) = self.expires_local {
            settings.push(format!("until {}", until_text(at)));
        }
        if let Some(n) = self.max_uses {
            settings.push(if n == 1 {
                "1 use".into()
            } else {
                format!("{n} uses")
            });
        }
        settings.extend(self.hours.to_text());
        format!("code {} ({})", self.pin, settings.join(", "))
    }
}

/// `until`'s date: a code ending at midnight works through the day before.
fn until_text(at: NaiveDateTime) -> String {
    if at.time() == NaiveTime::MIN {
        (at.date() - Duration::days(1))
            .format("%Y-%m-%d")
            .to_string()
    } else {
        format!(
            "{} {}:{:02}",
            at.date().format("%Y-%m-%d"),
            at.hour(),
            at.minute()
        )
    }
}

fn parse_until(raw: &str) -> Option<NaiveDateTime> {
    let mut parts = raw.split_whitespace();
    let date = NaiveDate::parse_from_str(parts.next()?, "%Y-%m-%d").ok()?;
    let at = match parts.next() {
        None => (date + Duration::days(1)).and_time(NaiveTime::MIN),
        Some(time) => {
            let minute = minute_of(time, false)?;
            date.and_time(NaiveTime::from_hms_opt(
                u32::from(minute / 60),
                u32::from(minute % 60),
                0,
            )?)
        }
    };
    parts.next().is_none().then_some(at)
}

/// Reads a `code <PIN> (<name>, <settings>)` line (`rest` follows `code`).
fn parse_code(line: usize, rest: &str) -> Result<CallFlowCode, CallFlowDslError> {
    let rest = rest.trim();
    let (pin, inner) = match rest.find('(') {
        Some(open) if rest.ends_with(')') => (rest[..open].trim(), &rest[open + 1..rest.len() - 1]),
        _ => (rest, ""),
    };
    if !is_pin(pin) {
        return Err(CallFlowDslError::InvalidPin {
            line,
            raw: pin.to_string(),
        });
    }
    let mut items = inner.split(',').map(str::trim);
    let label = code_label(items.next())
        .map_err(|error| CallFlowDslError::InvalidCodeLabel { line, error })?;
    let mut code = CallFlowCode {
        pin: pin.to_string(),
        label,
        expires_local: None,
        max_uses: None,
        hours: CodeHours::Always,
    };
    let (mut has_until, mut has_uses, mut has_hours) = (false, false, false);
    let repeated = |seen: &mut bool| {
        if std::mem::replace(seen, true) {
            Err(CallFlowDslError::RepeatedCodeSetting { line })
        } else {
            Ok(())
        }
    };
    for item in items.filter(|i| !i.is_empty()) {
        let lower = item.to_lowercase();
        if let Some(date) = lower.strip_prefix("until ") {
            repeated(&mut has_until)?;
            code.expires_local =
                Some(
                    parse_until(date).ok_or_else(|| CallFlowDslError::InvalidCodeExpiry {
                        line,
                        raw: item.to_string(),
                    })?,
                );
            continue;
        }
        if let Some(n) = lower
            .strip_suffix(" uses")
            .or_else(|| lower.strip_suffix(" use"))
        {
            repeated(&mut has_uses)?;
            code.max_uses = Some(
                n.trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|n| (1..=MAX_CODE_USES).contains(n))
                    .ok_or_else(|| CallFlowDslError::InvalidCodeUses {
                        line,
                        raw: item.to_string(),
                    })?,
            );
            continue;
        }
        match CodeHours::parse(item) {
            Ok(Some(hours)) => {
                repeated(&mut has_hours)?;
                code.hours = hours;
            }
            Ok(None) => {
                return Err(CallFlowDslError::UnknownCodeSetting {
                    line,
                    setting: item.to_string(),
                })
            }
            Err(reason) => {
                return Err(CallFlowDslError::InvalidCodeHours {
                    line,
                    raw: item.to_string(),
                    reason,
                })
            }
        }
    }
    Ok(code)
}

/// An escalation step containing targets, mode, and timeout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CallFlowStep {
    pub step: u32,
    /// [`StepDialMode::Keypad`] exactly when the step has codes.
    pub mode: StepDialMode,
    /// How long the step rings, or for a keypad step how long it listens.
    pub timeout_seconds: u32,
    pub numbers: Vec<CallFlowNumber>,
    /// A keypad step's gate codes; empty for a step that rings phones.
    #[serde(default)]
    pub codes: Vec<CallFlowCode>,
    /// A keypad step that listens without asking for the code.
    #[serde(default)]
    pub no_prompt: bool,
    /// What a keypad step sends the intercom for a right code; `None` is
    /// [`DEFAULT_SENDS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sends: Option<String>,
}

impl CallFlowStep {
    pub fn new(step: u32) -> Self {
        Self {
            step,
            mode: StepDialMode::Simultaneous,
            timeout_seconds: DEFAULT_STEP_TIMEOUT_SECS,
            numbers: Vec::new(),
            codes: Vec::new(),
            no_prompt: false,
            sends: None,
        }
    }

    /// What it sends the intercom for a right code.
    pub fn sends_or_default(&self) -> &str {
        self.sends.as_deref().unwrap_or(DEFAULT_SENDS)
    }

    /// A step with gate codes.
    pub fn is_keypad(&self) -> bool {
        !self.codes.is_empty()
    }
}

/// A complete multi-tier call flow configuration.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CallFlow {
    pub steps: Vec<CallFlowStep>,
}

/// What a step header said, for the checks made once the step's lines are read.
struct Header {
    line: usize,
    mode_written: bool,
    timeout_written: bool,
    sends_written: bool,
}

impl CallFlow {
    /// Total count of numbers across all steps.
    pub fn total_numbers(&self) -> usize {
        self.steps.iter().map(|s| s.numbers.len()).sum()
    }

    /// Whether any step is a keypad step.
    pub fn has_keypad(&self) -> bool {
        self.steps.iter().any(CallFlowStep::is_keypad)
    }

    /// Flattens all numbers into a sequential list.
    pub fn flattened_numbers(&self) -> Vec<CallFlowNumber> {
        self.steps.iter().flat_map(|s| s.numbers.clone()).collect()
    }

    /// Serializes the call flow into human-readable declarative DSL text.
    pub fn to_dsl(&self) -> String {
        let mut out = String::new();
        for (idx, step) in self.steps.iter().enumerate() {
            if idx > 0 {
                out.push('\n');
            }
            if step.is_keypad() {
                let no_prompt = if step.no_prompt { "no prompt, " } else { "" };
                let sends = step
                    .sends
                    .as_deref()
                    .map_or(String::new(), |s| format!(", sends {s}"));
                out.push_str(&format!(
                    "# Step {} ({no_prompt}{}s{sends})\n",
                    step.step, step.timeout_seconds
                ));
            } else {
                out.push_str(&format!(
                    "# Step {} ({}, {}s)\n",
                    step.step,
                    step.mode.as_str(),
                    step.timeout_seconds
                ));
            }
            for n in &step.numbers {
                if let Some(lbl) = &n.label {
                    out.push_str(&format!("{} ({})\n", n.phone_number, lbl));
                } else {
                    out.push_str(&format!("{}\n", n.phone_number));
                }
            }
            for c in &step.codes {
                out.push_str(&c.to_line());
                out.push('\n');
            }
        }
        out
    }

    /// Parses declarative DSL text into a validated `CallFlow` struct.
    pub fn from_dsl(input: &str, default_step: u32) -> Result<Self, CallFlowDslError> {
        let clamped_default = default_step.clamp(1, 10);
        let mut steps: Vec<CallFlowStep> = Vec::new();
        let mut headers: std::collections::HashMap<u32, Header> = Default::default();
        let mut current_step_num = clamped_default;
        let mut total_count = 0;
        let mut total_codes = 0;
        let mut seen_numbers = std::collections::HashSet::new();
        let mut seen_pins = std::collections::HashSet::new();

        fn step_of(steps: &mut Vec<CallFlowStep>, n: u32) -> &mut CallFlowStep {
            if let Some(i) = steps.iter().position(|s| s.step == n) {
                return &mut steps[i];
            }
            steps.push(CallFlowStep::new(n));
            steps.last_mut().expect("just pushed")
        }

        for (line_idx, line) in input.lines().enumerate() {
            let line_num = line_idx + 1;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            // Check for step header: "# Step N (mode, timeout)", "Step N", "[Step N]"
            let lower = trimmed.to_lowercase();
            let step_prefix = lower
                .strip_prefix("# step ")
                .or_else(|| lower.strip_prefix("step "))
                .or_else(|| lower.strip_prefix("[step "));

            if let Some(rest) = step_prefix {
                let (num_part, meta_part) = match rest.split_once(|c: char| !c.is_ascii_digit()) {
                    Some((digits, remainder)) => (digits, remainder),
                    None => (rest, ""),
                };

                let step_val = num_part.parse::<u32>().map_err(|_| {
                    CallFlowDslError::UnreadableStepNumber {
                        line: line_num,
                        raw: num_part.to_string(),
                    }
                })?;

                if !(1..=MAX_STEP).contains(&step_val) {
                    return Err(CallFlowDslError::InvalidStepNumber {
                        step: step_val as i64,
                    });
                }

                current_step_num = step_val;

                // Parse optional parameters inside parentheses, e.g. "(simultaneous, 20s)"
                let mut mode = StepDialMode::Simultaneous;
                let mut timeout = DEFAULT_STEP_TIMEOUT_SECS;
                let mut no_prompt = false;
                let mut sends: Option<String> = None;
                let mut header = Header {
                    line: line_num,
                    mode_written: false,
                    timeout_written: false,
                    sends_written: false,
                };

                if let Some(open) = meta_part.find('(') {
                    if let Some(close) = meta_part[open + 1..].find(')') {
                        let inner = &meta_part[open + 1..open + 1 + close];
                        // Each setting is a dialing mode, a timeout or `no
                        // prompt`. Anything else is refused rather than
                        // ignored: a typo such as "sequentail" must not
                        // quietly ring everyone at once.
                        for token in inner.split(',') {
                            let t = token.trim();
                            if t.is_empty() {
                                continue;
                            }
                            if t.split_whitespace().eq(["no", "prompt"]) {
                                no_prompt = true;
                                continue;
                            }
                            let words: Vec<&str> = t.split_whitespace().collect();
                            if words
                                .first()
                                .is_some_and(|w| w.eq_ignore_ascii_case("sends"))
                            {
                                let digits = words[1..].concat().to_ascii_lowercase();
                                if words.len() != 2 || !gate_open_digits_ok(&digits) {
                                    return Err(CallFlowDslError::InvalidSends {
                                        line: line_num,
                                        raw: t.to_string(),
                                    });
                                }
                                sends = (digits != DEFAULT_SENDS).then_some(digits);
                                header.sends_written = true;
                                continue;
                            }
                            if let Ok(m) = t.parse::<StepDialMode>() {
                                mode = m;
                                header.mode_written = true;
                                continue;
                            }
                            let secs = t.strip_suffix('s').unwrap_or(t).trim();
                            match secs.parse::<u32>() {
                                Ok(sec)
                                    if (MIN_STEP_TIMEOUT_SECS..=MAX_STEP_TIMEOUT_SECS)
                                        .contains(&sec) =>
                                {
                                    timeout = sec;
                                    header.timeout_written = true;
                                }
                                Ok(sec) => {
                                    return Err(CallFlowDslError::StepTimeoutOutOfRange {
                                        line: line_num,
                                        seconds: sec,
                                    })
                                }
                                Err(_) => {
                                    return Err(CallFlowDslError::UnknownStepSetting {
                                        line: line_num,
                                        setting: t.to_string(),
                                    })
                                }
                            }
                        }
                    }
                }

                let step = step_of(&mut steps, current_step_num);
                step.mode = mode;
                step.timeout_seconds = timeout;
                step.no_prompt = no_prompt;
                step.sends = sends;
                headers.insert(current_step_num, header);
                continue;
            } else if trimmed.starts_with('#') || trimmed.starts_with("//") {
                // Comment line
                continue;
            }

            // A gate code: "code 4821 (Front gate, until 2026-12-01)".
            if let Some(rest) = lower
                .strip_prefix("code ")
                .map(|_| &trimmed["code ".len()..])
            {
                let code = parse_code(line_num, rest)?;
                total_codes += 1;
                if total_codes > MAX_CALLFLOW_CODES {
                    return Err(CallFlowDslError::MaxCodesExceeded {
                        max: MAX_CALLFLOW_CODES,
                        actual: total_codes,
                    });
                }
                if !seen_pins.insert(code.pin.clone()) {
                    return Err(CallFlowDslError::DuplicatePin {
                        line: line_num,
                        pin: code.pin,
                    });
                }
                let step = step_of(&mut steps, current_step_num);
                if !step.numbers.is_empty() {
                    return Err(CallFlowDslError::MixedStep { line: line_num });
                }
                step.codes.push(code);
                continue;
            }

            // Parse phone number and optional label
            let mut phone_raw = trimmed;
            let mut label_raw: Option<String> = None;

            if trimmed.ends_with(')') {
                if let Some(open_idx) = trimmed.rfind('(') {
                    let lbl = trimmed[open_idx + 1..trimmed.len() - 1].trim();
                    if !lbl.is_empty() {
                        label_raw = Some(lbl.to_string());
                    }
                    phone_raw = trimmed[..open_idx].trim();
                }
            } else if let Some(comma_idx) = trimmed.rfind(',') {
                let lbl = trimmed[comma_idx + 1..].trim();
                if !lbl.is_empty() {
                    label_raw = Some(lbl.to_string());
                }
                phone_raw = trimmed[..comma_idx].trim();
            } else if let Some(dash_idx) = trimmed.rfind(" - ") {
                let lbl = trimmed[dash_idx + 3..].trim();
                if !lbl.is_empty() {
                    label_raw = Some(lbl.to_string());
                }
                phone_raw = trimmed[..dash_idx].trim();
            }

            let validated_phone = ValidatedForwardNumber::parse(phone_raw, true)
                .map(|p| p.into_inner())
                .map_err(|error| CallFlowDslError::InvalidPhone {
                    line: line_num,
                    raw: phone_raw.to_string(),
                    error,
                })?;

            let validated_label = optional_label(label_raw.as_deref()).map_err(|error| {
                CallFlowDslError::InvalidLabel {
                    line: line_num,
                    error,
                }
            })?;

            total_count += 1;
            if total_count > MAX_CALLFLOW_NUMBERS {
                return Err(CallFlowDslError::MaxNumbersExceeded {
                    max: MAX_CALLFLOW_NUMBERS,
                    actual: total_count,
                });
            }

            if !seen_numbers.insert(validated_phone.clone()) {
                return Err(CallFlowDslError::DuplicatePhone {
                    line: line_num,
                    phone: validated_phone,
                });
            }

            let step = step_of(&mut steps, current_step_num);
            if !step.codes.is_empty() {
                return Err(CallFlowDslError::MixedStep { line: line_num });
            }

            step.numbers.push(CallFlowNumber {
                phone_number: validated_phone,
                label: validated_label,
                tier: current_step_num as i64,
            });
        }

        // Steps with codes are keypads: no dialing mode, their own default
        // timeout. `no prompt` is only for them.
        for step in &mut steps {
            let header = headers.get(&step.step);
            let line = header.map_or(0, |h| h.line);
            if step.is_keypad() {
                if header.is_some_and(|h| h.mode_written) {
                    return Err(CallFlowDslError::ModeOnKeypadStep {
                        line,
                        step: step.step,
                    });
                }
                step.mode = StepDialMode::Keypad;
                if !header.is_some_and(|h| h.timeout_written) {
                    step.timeout_seconds = DEFAULT_KEYPAD_TIMEOUT_SECS;
                }
            } else if step.no_prompt || header.is_some_and(|h| h.sends_written) {
                return Err(if step.numbers.is_empty() {
                    CallFlowDslError::KeypadWithoutCodes {
                        line,
                        step: step.step,
                    }
                } else {
                    CallFlowDslError::NoPromptWithoutCodes { line }
                });
            }
        }

        // Sort steps by step number
        steps.sort_by_key(|s| s.step);

        Ok(Self { steps })
    }
}

/// Parses bulk forward number lines according to the formal DSL specification.
///
/// Returns flat `CallFlowNumber` entries matching the legacy `ParsedBulkLine` signature.
pub fn parse_bulk_number_lines(
    input: &str,
    default_tier: i64,
) -> Result<Vec<CallFlowNumber>, CallFlowDslError> {
    let flow = CallFlow::from_dsl(input, default_tier.clamp(1, 10) as u32)?;
    Ok(flow.flattened_numbers())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dsl_roundtrip_lossless() {
        let original_dsl = "# Step 1 (simultaneous, 20s)\n\
                            +14155550101 (Front Desk)\n\
                            +14155550102 (Manager)\n\
                            \n\
                            # Step 2 (sequential, 30s)\n\
                            +14155550103 (Backup Team)\n";

        let flow = CallFlow::from_dsl(original_dsl, 1).unwrap();
        assert_eq!(flow.steps.len(), 2);
        assert_eq!(flow.steps[0].step, 1);
        assert_eq!(flow.steps[0].mode, StepDialMode::Simultaneous);
        assert_eq!(flow.steps[0].timeout_seconds, 20);
        assert_eq!(flow.steps[0].numbers.len(), 2);

        assert_eq!(flow.steps[1].step, 2);
        assert_eq!(flow.steps[1].mode, StepDialMode::Sequential);
        assert_eq!(flow.steps[1].timeout_seconds, 30);
        assert_eq!(flow.steps[1].numbers.len(), 1);

        let serialized = flow.to_dsl();
        assert_eq!(serialized, original_dsl);

        // Re-parsing serialized text produces identical AST
        let reparsed = CallFlow::from_dsl(&serialized, 1).unwrap();
        assert_eq!(reparsed, flow);
    }

    #[test]
    fn a_step_setting_that_isnt_a_mode_or_a_timeout_is_refused() {
        let err =
            |header: &str| CallFlow::from_dsl(&format!("{header}\n+14155550101\n"), 1).unwrap_err();
        assert_eq!(
            err("# Step 1 (sequentail, 20s)"),
            CallFlowDslError::UnknownStepSetting {
                line: 1,
                setting: "sequentail".into()
            }
        );
        assert_eq!(
            err("# Step 1 (sequential, 20 seconds)"),
            CallFlowDslError::UnknownStepSetting {
                line: 1,
                setting: "20 seconds".into()
            }
        );
        assert_eq!(
            err("# Step 1 (sequential, 200s)"),
            CallFlowDslError::StepTimeoutOutOfRange {
                line: 1,
                seconds: 200
            }
        );
        assert_eq!(
            err("# Step 1 (4s)"),
            CallFlowDslError::StepTimeoutOutOfRange {
                line: 1,
                seconds: 4
            }
        );
        // The forms the site and the exporter write, and the aliases, still read.
        for ok in [
            "# Step 1 (cascade, 120s)",
            "# Step 1 (huddle, 5)",
            "# Step 1 ()",
            "Step 1",
        ] {
            assert!(
                CallFlow::from_dsl(&format!("{ok}\n+14155550101\n"), 1).is_ok(),
                "{ok}"
            );
        }
    }

    #[test]
    fn a_step_with_codes_is_a_keypad_and_round_trips() {
        let dsl = "# Step 1 (no prompt, 10s)\n\
                   code 2468 (Cleaner, weekdays)\n\
                   \n\
                   # Step 2 (sequential, 20s)\n\
                   +14155550101 (Front desk)\n\
                   \n\
                   # Step 3 (15s)\n\
                   code 4821 (Master)\n\
                   code 1357 (Packages, until 2026-12-01, 5 uses, Mon-Fri 9:00-17:00)\n\
                   code 99887766 (Night guard, until 2026-12-01 18:30, 1 use, daily 22:00-6:00)\n";
        let flow = CallFlow::from_dsl(dsl, 1).unwrap();
        assert_eq!(flow.steps.len(), 3);
        let (first, third) = (&flow.steps[0], &flow.steps[2]);
        assert!(first.is_keypad() && first.no_prompt);
        assert_eq!(first.mode, StepDialMode::Keypad);
        assert_eq!(first.timeout_seconds, 10);
        assert_eq!(first.codes[0].hours, CodeHours::Weekdays);
        assert!(!flow.steps[1].is_keypad());
        assert_eq!(third.codes.len(), 3);
        assert!(!third.no_prompt);
        let packages = &third.codes[1];
        assert_eq!(packages.label, "Packages");
        // Through the end of 1 December: it stops at midnight.
        assert_eq!(
            packages.expires_local,
            NaiveDate::from_ymd_opt(2026, 12, 2)
                .unwrap()
                .and_hms_opt(0, 0, 0)
        );
        assert_eq!(packages.max_uses, Some(5));
        assert_eq!(
            packages.hours,
            CodeHours::Custom {
                days_mask: 0b001_1111,
                start_minute: 540,
                end_minute: 1020
            }
        );
        let guard = &third.codes[2];
        assert_eq!(
            guard.expires_local,
            NaiveDate::from_ymd_opt(2026, 12, 1)
                .unwrap()
                .and_hms_opt(18, 30, 0)
        );
        assert_eq!(guard.max_uses, Some(1));
        assert!(flow.has_keypad());
        assert_eq!(flow.to_dsl(), dsl);
        assert_eq!(CallFlow::from_dsl(&flow.to_dsl(), 1).unwrap(), flow);
    }

    #[test]
    fn a_keypad_listens_15_seconds_and_writes_its_settings_one_way() {
        let flow = CallFlow::from_dsl("# Step 2\ncode 4821\n", 1).unwrap();
        assert_eq!(flow.steps[0].timeout_seconds, DEFAULT_KEYPAD_TIMEOUT_SECS);
        assert_eq!(flow.steps[0].codes[0].label, DEFAULT_CODE_LABEL);
        assert_eq!(flow.to_dsl(), "# Step 2 (15s)\ncode 4821 (Access code)\n");
        // Settings in any order, any case, come back in one order.
        let flow = CallFlow::from_dsl(
            "# Step 1 (No Prompt, 30s)\nCODE 1234 (Gate, TUE THU 10:00-14:00, 2 Uses, until 2026-12-01 0:00)\n",
            1,
        )
        .unwrap();
        assert_eq!(
            flow.to_dsl(),
            "# Step 1 (no prompt, 30s)\ncode 1234 (Gate, until 2026-11-30, 2 uses, Tue Thu 10:00-14:00)\n"
        );
        // Days wrap round the week, and seven of them are "daily".
        for (raw, text) in [
            ("fri-mon 9:00-17:00", "Mon Fri-Sun 9:00-17:00"),
            ("Mon-Sun 0:00-24:00", "daily 0:00-24:00"),
            ("sat sun 08:05-9:00", "Sat Sun 8:05-9:00"),
            ("after hours", "after hours"),
        ] {
            let flow = CallFlow::from_dsl(&format!("code 1234 (Gate, {raw})\n"), 1).unwrap();
            assert_eq!(
                flow.steps[0].codes[0].hours.to_text().unwrap(),
                text,
                "{raw}"
            );
        }
    }

    #[test]
    fn a_step_holds_phones_or_codes_never_both() {
        let mixed = CallFlowDslError::MixedStep { line: 3 };
        assert_eq!(
            CallFlow::from_dsl("# Step 1\n+14155550101\ncode 1234 (Gate)\n", 1).unwrap_err(),
            mixed
        );
        assert_eq!(
            CallFlow::from_dsl("# Step 1\ncode 1234 (Gate)\n+14155550101\n", 1).unwrap_err(),
            mixed
        );
        assert_eq!(
            mixed.to_string(),
            "Line 3: a step can hold phone numbers or gate codes, not both"
        );
        // The same step named again further down is still the same step.
        assert_eq!(
            CallFlow::from_dsl(
                "# Step 1\ncode 1234\n# Step 2\n+14155550101\n# Step 1\n+14155550102\n",
                1
            )
            .unwrap_err(),
            CallFlowDslError::MixedStep { line: 6 }
        );
    }

    #[test]
    fn a_keypad_step_sends_its_own_tone() {
        let flow = CallFlow::from_dsl(
            "# Step 1 (no prompt, 10s, sends 9W9)\ncode 1234 (Gate)\n# Step 2\ncode 5678 (Back)\n",
            1,
        )
        .unwrap();
        assert_eq!(flow.steps[0].sends.as_deref(), Some("9w9"));
        assert_eq!(flow.steps[0].sends_or_default(), "9w9");
        assert_eq!(flow.steps[1].sends, None);
        assert_eq!(flow.steps[1].sends_or_default(), DEFAULT_SENDS);
        let text = flow.to_dsl();
        assert!(
            text.contains("# Step 1 (no prompt, 10s, sends 9w9)"),
            "{text}"
        );
        assert!(text.contains("# Step 2 (15s)\n"), "{text}");
        assert_eq!(CallFlow::from_dsl(&text, 1).unwrap(), flow);
        // The default is left out.
        let nine = CallFlow::from_dsl("# Step 1 (sends 9)\ncode 1234\n", 1).unwrap();
        assert_eq!(nine.steps[0].sends, None);
        for bad in [
            "sends 9x",
            "sends",
            "sends w",
            "sends 9 9",
            "sends 123456789012345678901",
        ] {
            assert_eq!(
                CallFlow::from_dsl(&format!("# Step 1 ({bad})\ncode 1234\n"), 1).unwrap_err(),
                CallFlowDslError::InvalidSends {
                    line: 1,
                    raw: bad.to_string()
                },
                "{bad}"
            );
        }
        // Only a step with codes sends a tone.
        assert_eq!(
            CallFlow::from_dsl("# Step 1 (sends 9w9)\n+14155550101\n", 1).unwrap_err(),
            CallFlowDslError::NoPromptWithoutCodes { line: 1 }
        );
        assert_eq!(
            CallFlow::from_dsl("# Step 1 (sends 9w9)\n", 1).unwrap_err(),
            CallFlowDslError::KeypadWithoutCodes { line: 1, step: 1 }
        );
        assert!(gate_open_digits_ok("*9w#") && !gate_open_digits_ok("ww"));
    }

    #[test]
    fn a_keypad_has_no_mode_and_only_a_keypad_skips_the_prompt() {
        assert_eq!(
            CallFlow::from_dsl("# Step 2 (sequential, 15s)\ncode 1234\n", 1).unwrap_err(),
            CallFlowDslError::ModeOnKeypadStep { line: 1, step: 2 }
        );
        assert_eq!(
            CallFlow::from_dsl("# Step 1 (no prompt, 15s)\n+14155550101\n", 1).unwrap_err(),
            CallFlowDslError::NoPromptWithoutCodes { line: 1 }
        );
        let err = CallFlow::from_dsl("# Step 1 (no prompt, 10s)\n", 1).unwrap_err();
        assert_eq!(
            err,
            CallFlowDslError::KeypadWithoutCodes { line: 1, step: 1 }
        );
        assert!(err.to_string().contains("add a code"), "{err}");
        // There's no keypad mode and no "silent": the step's codes say it.
        for header in ["# Step 1 (keypad, 15s)", "# Step 1 (silent, 15s)"] {
            assert!(matches!(
                CallFlow::from_dsl(&format!("{header}\ncode 1234\n"), 1).unwrap_err(),
                CallFlowDslError::UnknownStepSetting { line: 1, .. }
            ));
        }
        assert!("keypad".parse::<StepDialMode>().is_err());
        // The same timeouts as any step.
        assert_eq!(
            CallFlow::from_dsl("# Step 1 (4s)\ncode 1234\n", 1).unwrap_err(),
            CallFlowDslError::StepTimeoutOutOfRange {
                line: 1,
                seconds: 4
            }
        );
    }

    #[test]
    fn a_code_line_that_cant_be_read_says_why() {
        let err = |line: &str| CallFlow::from_dsl(&format!("# Step 1\n{line}\n"), 1).unwrap_err();
        for pin in ["123", "123456789", "12a4", ""] {
            assert_eq!(
                err(&format!("code {pin} (Gate)")),
                CallFlowDslError::InvalidPin {
                    line: 2,
                    raw: pin.into()
                }
            );
        }
        assert_eq!(
            CallFlow::from_dsl("code 1234 (A)\n# Step 2\ncode 1234 (B)\n", 1).unwrap_err(),
            CallFlowDslError::DuplicatePin {
                line: 3,
                pin: "1234".into()
            }
        );
        assert!(matches!(
            err("code 1234 (<b>)"),
            CallFlowDslError::InvalidCodeLabel { line: 2, .. }
        ));
        // A comma starts the settings, so a name can't have one.
        assert_eq!(
            err("code 1234 (Front, Desk)"),
            CallFlowDslError::UnknownCodeSetting {
                line: 2,
                setting: "Desk".into()
            }
        );
        assert_eq!(code_label(Some("Front, Desk")), Err(CodeLabelError::Comma));
        assert_eq!(code_label(Some("  ")).unwrap(), DEFAULT_CODE_LABEL);
        for bad in [
            "until tomorrow",
            "until 2026-13-01",
            "until 2026-12-01 25:00",
            "until 2026-12-01 9:00 pm",
        ] {
            assert!(
                matches!(
                    err(&format!("code 1234 (Gate, {bad})")),
                    CallFlowDslError::InvalidCodeExpiry { .. }
                ),
                "{bad}"
            );
        }
        for bad in ["0 uses", "lots uses", "100001 uses"] {
            assert!(
                matches!(
                    err(&format!("code 1234 (Gate, {bad})")),
                    CallFlowDslError::InvalidCodeUses { .. }
                ),
                "{bad}"
            );
        }
        for (bad, reason) in [
            ("Mon-Fri 9-17", "write the hours as 9:00-17:00"),
            (
                "9:00-17:00",
                "name the days first, such as Mon-Fri 9:00-17:00 or daily 9:00-17:00",
            ),
            ("Mon 9:00-9:00", "the hours start and end at the same time"),
            ("Mon 24:00-9:00", "write the hours as 9:00-17:00"),
        ] {
            assert_eq!(
                err(&format!("code 1234 (Gate, {bad})")),
                CallFlowDslError::InvalidCodeHours {
                    line: 2,
                    raw: bad.into(),
                    reason
                }
            );
        }
        for unknown in ["Funday 9:00-17:00", "sometimes"] {
            assert!(
                matches!(
                    err(&format!("code 1234 (Gate, {unknown})")),
                    CallFlowDslError::UnknownCodeSetting { .. }
                ),
                "{unknown}"
            );
        }
        assert_eq!(
            err("code 1234 (Gate, 1 use, 2 uses)"),
            CallFlowDslError::RepeatedCodeSetting { line: 2 }
        );
        assert_eq!(
            err("code 1234 (Gate, weekdays, after hours)"),
            CallFlowDslError::RepeatedCodeSetting { line: 2 }
        );
        assert_eq!(
            err("code 1234 (Gate, until 2026-12-01, until 2026-12-02)"),
            CallFlowDslError::RepeatedCodeSetting { line: 2 }
        );
        let many: String = (0..=MAX_CALLFLOW_CODES)
            .map(|i| format!("code {:04}\n", 1000 + i))
            .collect();
        assert_eq!(
            CallFlow::from_dsl(&many, 1).unwrap_err(),
            CallFlowDslError::MaxCodesExceeded {
                max: MAX_CALLFLOW_CODES,
                actual: MAX_CALLFLOW_CODES + 1
            }
        );
    }

    #[test]
    fn code_hours_are_stored_as_a_phones_schedule_is() {
        for hours in [
            CodeHours::Always,
            CodeHours::Weekdays,
            CodeHours::AfterHours,
            CodeHours::Custom {
                days_mask: 0b100_0001,
                start_minute: 1320,
                end_minute: 360,
            },
        ] {
            let (t, mask, start, end) = hours.to_schedule();
            assert_eq!(CodeHours::from_schedule(t, mask, start, end), hours);
        }
        assert_eq!(
            CodeHours::from_schedule("whenever", 0, 0, 0),
            CodeHours::Always
        );
    }

    #[test]
    fn test_dsl_rejects_malicious_labels() {
        let input = "+14155550101 (<script>alert(1)</script>)";
        let err = CallFlow::from_dsl(input, 1).unwrap_err();
        assert!(err.to_string().contains("HTML or bracket"));
    }

    #[test]
    fn test_dsl_rejects_oversized_labels() {
        let oversized = "a".repeat(61);
        let input = format!("+14155550101 ({oversized})");
        let err = CallFlow::from_dsl(&input, 1).unwrap_err();
        assert!(err.to_string().contains("maximum allowed length"));
    }

    #[test]
    fn test_dsl_rejects_more_than_ten_numbers() {
        let mut input = String::new();
        for i in 0..11 {
            input.push_str(&format!("+141555501{:02}\n", i));
        }
        let err = CallFlow::from_dsl(&input, 1).unwrap_err();
        assert!(err
            .to_string()
            .contains("Maximum of 10 phone numbers allowed"));
    }

    #[test]
    fn test_dsl_conference_mode_parsing_and_serialization() {
        let dsl = "# Step 1 (conference, 45s)\n\
                   +14155550101 (Alice)\n\
                   +14155550102 (Bob)\n";

        let flow = CallFlow::from_dsl(dsl, 1).unwrap();
        assert_eq!(flow.steps[0].mode, StepDialMode::Conference);
        assert_eq!(flow.steps[0].timeout_seconds, 45);
        assert_eq!(flow.steps[0].mode.as_str(), "conference");
        assert_eq!(flow.to_dsl(), dsl);

        // Alias "huddle" parses to Conference
        assert_eq!(
            "huddle".parse::<StepDialMode>().unwrap(),
            StepDialMode::Conference
        );
    }
}
