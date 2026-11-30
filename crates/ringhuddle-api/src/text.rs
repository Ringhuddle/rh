//! Cleaning and checking the free text customers type: names and labels.
//!
//! Shared so a client rejects what the server would, with the same words.
//! The server's request validation wraps these with the field name.

use serde::Serialize;
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

/// Errors detected during string sanitization and control-character filtering.
#[derive(Debug, Error, PartialEq, Eq, Clone, Serialize)]
pub enum SanitizationError {
    #[error("Payload contains forbidden NULL byte (\\0)")]
    NullByteDetected,

    #[error("Input exceeds maximum allowed length of {max} characters (got {actual})")]
    ExceedsMaxLength { max: usize, actual: usize },

    #[error("Input cannot be empty")]
    Empty,
}

/// Sanitizes free text:
/// 1. Rejects NULL bytes
/// 2. Normalizes Unicode to NFC form
/// 3. Collapses malicious unprintable control characters (preserving benign whitespace like space, tab, newline)
/// 4. Strips leading and trailing whitespace
/// 5. Validates maximum character boundary if provided
pub fn sanitize_text(input: &str, max_len: Option<usize>) -> Result<String, SanitizationError> {
    if input.contains('\0') {
        return Err(SanitizationError::NullByteDetected);
    }

    // Normalize Unicode to NFC
    let normalized: String = input.nfc().collect();

    // Filter control characters (keep space, tab, newline, carriage return)
    let cleaned: String = normalized
        .chars()
        .filter(|&c| !c.is_control() || c == '\n' || c == '\r' || c == '\t' || c == ' ')
        .collect();

    let trimmed = cleaned.trim().to_string();

    if let Some(max) = max_len {
        let count = trimmed.chars().count();
        if count > max {
            return Err(SanitizationError::ExceedsMaxLength { max, actual: count });
        }
    }

    Ok(trimmed)
}

/// The longest a forwarding number's label may be.
pub const MAX_LABEL_CHARS: usize = 60;

/// Why a label was refused.
#[derive(Debug, Error, PartialEq, Eq, Clone)]
pub enum LabelError {
    #[error("{0}")]
    Sanitization(#[from] SanitizationError),
    #[error("Label cannot be empty or whitespace-only")]
    Empty,
    #[error("Label cannot contain HTML or bracket characters")]
    Brackets,
    #[error("Label contains invalid character: '{0}'")]
    InvalidCharacter(char),
}

/// A forwarding number's label, cleaned:
/// - Maximum 60 characters
/// - Whitelisted characters: alphanumeric, spaces, and safe punctuation (-, ', ., ,, _, /, (, ))
/// - Rejects HTML, script tags, brackets, and control characters
pub fn label(raw: &str) -> Result<String, LabelError> {
    let sanitized = sanitize_text(raw, Some(MAX_LABEL_CHARS))?;
    if sanitized.is_empty() {
        return Err(LabelError::Empty);
    }
    if sanitized.contains('<') || sanitized.contains('>') {
        return Err(LabelError::Brackets);
    }
    let allowed = |c: char| c.is_alphanumeric() || c.is_whitespace() || "-'.,_/()".contains(c);
    if let Some(c) = sanitized.chars().find(|&c| !allowed(c)) {
        return Err(LabelError::InvalidCharacter(c));
    }
    Ok(sanitized)
}

/// An optional label: blank means none.
pub fn optional_label(raw: Option<&str>) -> Result<Option<String>, LabelError> {
    match raw {
        Some(s) if !s.trim().is_empty() => label(s).map(Some),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_keep_safe_punctuation_and_refuse_the_rest() {
        assert_eq!(
            label("  Front Desk (Mom's) ").unwrap(),
            "Front Desk (Mom's)"
        );
        assert_eq!(label("<b>"), Err(LabelError::Brackets));
        assert_eq!(label("a;b"), Err(LabelError::InvalidCharacter(';')));
        assert_eq!(label("   "), Err(LabelError::Empty));
        assert!(matches!(
            label(&"x".repeat(61)),
            Err(LabelError::Sanitization(
                SanitizationError::ExceedsMaxLength { .. }
            ))
        ));
        assert_eq!(optional_label(Some(" ")), Ok(None));
    }

    #[test]
    fn text_is_normalized_and_control_characters_dropped() {
        assert_eq!(sanitize_text("e\u{301}\u{7}x", None).unwrap(), "\u{e9}x");
        assert_eq!(
            sanitize_text("a\0b", None),
            Err(SanitizationError::NullByteDetected)
        );
    }
}
