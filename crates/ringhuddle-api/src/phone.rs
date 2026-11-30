//! Forwarding-number validation, shared by the server and its clients.
//!
//! Provides type-safe validation for telephone numbers to prevent toll fraud,
//! telephony abuse (such as North American 900/976 premium numbers and satellite services),
//! and malformed E.164 strings.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Errors returned when validating or parsing a telephone number.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PhoneValidationError {
    #[error("Phone number cannot be empty")]
    Empty,

    #[error("Phone number must contain at least 10 digits including area code")]
    TooShort,

    #[error("Phone number cannot exceed 15 digits (ITU E.164 maximum)")]
    TooLong,

    #[error("North American 900 numbers are premium toll services and are not supported")]
    PremiumNanp900,

    #[error("North American 976 exchange numbers are premium toll services and are not supported")]
    PremiumNanp976,

    #[error("High-cost satellite and global network destinations are not supported")]
    BlockedSatelliteOrGlobalNetwork,

    #[error("International forwarding is not enabled for this account")]
    InternationalNotAllowed,

    #[error("Emergency numbers (911, 988) and N11 municipal service codes are not supported")]
    EmergencyN11,

    #[error("Toll-free numbers (800, 888, 877, 866, 855, 844, 833) are not supported as forward destinations")]
    TollFreeProhibited,

    #[error("Directory assistance (555-1212) numbers are not supported")]
    DirectoryAssistance,
}

/// A validated forward phone number guaranteed to be formatted in E.164
/// and free of toll fraud / high-cost premium destinations.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ValidatedForwardNumber(String);

impl ValidatedForwardNumber {
    /// Normalizes and validates a phone number string.
    ///
    /// Rules:
    /// - Normalizes standard punctuation, whitespace, dashes, parens, and leading `+`.
    /// - 10-digit North American numbers without country code are prefixed with `+1`.
    /// - 11-digit North American numbers starting with `1` are prefixed with `+`.
    /// - E.164 length limits: 10 <= digits <= 15.
    /// - Premium North American rate numbers are rejected:
    ///     * Area code 900 (`+1900...`)
    ///     * Exchange 976 (`+1[NXX]976XXXX`, where area code is digits 2..5 and exchange is digits 5..8)
    /// - High-cost satellite and global numbering services are rejected:
    ///     * Inmarsat: `+870`
    ///     * Global Mobile Satellite System: `+881` (Iridium, Globalstar, etc.)
    ///     * International Networks: `+882`, `+883`
    ///     * Universal Personal Telecommunications: `+878`
    /// - If `allow_international` is `false`, any non-NANP number (`+1...`) is rejected.
    pub fn parse(raw: &str, allow_international: bool) -> Result<Self, PhoneValidationError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(PhoneValidationError::Empty);
        }

        let digits: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
        // Early check for 3-digit N11 short codes (e.g. 911, 988, 311) or 1+N11
        let is_n11_code = |s: &str| -> bool {
            (s.len() == 3 && (s.ends_with("11") || s == "988"))
                || (s.len() == 4 && s.starts_with('1') && (s.ends_with("11") || &s[1..] == "988"))
        };
        if is_n11_code(&digits) {
            return Err(PhoneValidationError::EmergencyN11);
        }

        if digits.len() < 10 {
            return Err(PhoneValidationError::TooShort);
        }
        if digits.len() > 15 {
            return Err(PhoneValidationError::TooLong);
        }

        let e164 = if trimmed.starts_with('+') {
            format!("+{}", digits)
        } else if digits.len() == 10 {
            // Standard 10-digit NANP number entered without country code: prepend +1
            format!("+1{}", digits)
        } else {
            // 11-digit NANP (e.g. 1415...) or international numbers entered without '+' prefix
            format!("+{}", digits)
        };

        // Satellite and high-cost global network prefix checks
        if e164.starts_with("+870")
            || e164.starts_with("+878")
            || e164.starts_with("+881")
            || e164.starts_with("+882")
            || e164.starts_with("+883")
        {
            return Err(PhoneValidationError::BlockedSatelliteOrGlobalNetwork);
        }

        // NANP specific validation
        if let Some(nanp_digits) = e164.strip_prefix("+1") {
            // NANP format: +1 [NXX] [NXX] [XXXX] (10 digits after +1)
            if nanp_digits.len() == 10 {
                let area_code = &nanp_digits[0..3];
                let exchange = &nanp_digits[3..6];

                if area_code == "900" {
                    return Err(PhoneValidationError::PremiumNanp900);
                }

                if exchange == "976" {
                    return Err(PhoneValidationError::PremiumNanp976);
                }

                // Emergency & N11 codes (911, 988, 211, 311, 411, 511, 611, 711, 811)
                let is_n11 = |code: &str| -> bool {
                    code.len() == 3 && (code.ends_with("11") || code == "988")
                };
                if is_n11(area_code) || is_n11(exchange) {
                    return Err(PhoneValidationError::EmergencyN11);
                }

                // Toll-free area codes (800, 888, 877, 866, 855, 844, 833)
                if matches!(
                    area_code,
                    "800" | "888" | "877" | "866" | "855" | "844" | "833"
                ) {
                    return Err(PhoneValidationError::TollFreeProhibited);
                }

                // Directory assistance (555-1212)
                let last4 = &nanp_digits[6..10];
                if exchange == "555" && last4 == "1212" {
                    return Err(PhoneValidationError::DirectoryAssistance);
                }
            }
        } else if !allow_international {
            return Err(PhoneValidationError::InternationalNotAllowed);
        }

        Ok(Self(e164))
    }

    /// Returns the inner E.164 string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Consumes the wrapper and returns the inner `String`.
    pub fn into_inner(self) -> String {
        self.0
    }
}

impl AsRef<str> for ValidatedForwardNumber {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl std::ops::Deref for ValidatedForwardNumber {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl fmt::Display for ValidatedForwardNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// The digits after `+`, when `stored` is an E.164 number.
fn e164_digits(stored: &str) -> Option<&str> {
    let digits = stored.strip_prefix('+')?;
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then_some(digits)
}

/// How a stored number is shown to a person.
///
/// A US or Canadian number (`+1` and ten digits) reads `212-555-1010`: the
/// way people there write it, and grouped so a screen reader says it in
/// parts instead of as one twelve-digit value. Anything else is shown as
/// stored. Other countries group their digits differently, and showing a
/// foreign number the American way would misstate it.
///
/// For display only. Storage, the API, `rh` and MCP keep E.164.
pub fn display(stored: &str) -> String {
    match e164_digits(stored).and_then(|d| d.strip_prefix('1')) {
        Some(n) if n.len() == 10 => format!("{}-{}-{}", &n[..3], &n[3..6], &n[6..]),
        _ => stored.to_string(),
    }
}

/// `tel:+12125551010`, for a link that dials `stored`; `None` when it isn't
/// an E.164 number (a withheld caller ID, say).
pub fn tel_href(stored: &str) -> Option<String> {
    e164_digits(stored).map(|_| format!("tel:{stored}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_us_or_canadian_number_is_shown_dashed_without_the_country_code() {
        assert_eq!(display("+12125551010"), "212-555-1010");
        assert_eq!(display("+14165550199"), "416-555-0199");
    }

    #[test]
    fn any_other_number_is_shown_as_stored() {
        // Grouping a UK or Mexican number the American way would misstate it.
        for stored in [
            "+442079460958",
            "+525512345678",
            "+1212555101",   // +1 but nine digits
            "+121255510100", // +1 but eleven digits
            "12125551010",   // no `+`: not E.164
            "+1212555l010",  // not all digits
            "anonymous",
            "",
        ] {
            assert_eq!(display(stored), stored, "{stored:?}");
        }
    }

    #[test]
    fn only_an_e164_number_gets_a_tel_link() {
        assert_eq!(
            tel_href("+12125551010").as_deref(),
            Some("tel:+12125551010")
        );
        assert_eq!(
            tel_href("+442079460958").as_deref(),
            Some("tel:+442079460958")
        );
        for not_dialable in [
            "anonymous",
            "",
            "+",
            "12125551010",
            "+1 212 555 1010",
            "+1212\"onclick",
        ] {
            assert_eq!(tel_href(not_dialable), None, "{not_dialable:?}");
        }
    }

    #[test]
    fn accepts_valid_nanp_numbers() {
        let valid = [
            "(415) 555-0101",
            "415-555-0101",
            "415.555.0101",
            "4155550101",
            "14155550101",
            "1-415-555-0101",
            "+1 (415) 555-0101",
            "+14155550101",
        ];
        for num in valid {
            let res = ValidatedForwardNumber::parse(num, false);
            assert!(
                res.is_ok(),
                "Expected {} to be valid NANP, got {:?}",
                num,
                res
            );
            assert_eq!(res.unwrap().as_str(), "+14155550101");
        }
    }

    #[test]
    fn rejects_nanp_900_premium() {
        let bad = [
            "+19005550199",
            "19005550199",
            "900-555-0199",
            "(900) 555-0199",
        ];
        for num in bad {
            assert_eq!(
                ValidatedForwardNumber::parse(num, true),
                Err(PhoneValidationError::PremiumNanp900),
                "Number {} should be rejected as 900",
                num
            );
        }
    }

    #[test]
    fn rejects_nanp_976_premium() {
        let bad = [
            "+14159760199",
            "14159760199",
            "415-976-0199",
            "(415) 976-0199",
        ];
        for num in bad {
            assert_eq!(
                ValidatedForwardNumber::parse(num, true),
                Err(PhoneValidationError::PremiumNanp976),
                "Number {} should be rejected as 976",
                num
            );
        }
    }

    #[test]
    fn rejects_emergency_and_n11_numbers() {
        let bad = [
            "+19115550199",
            "+19885550199",
            "+12115550199",
            "+13115550199",
            "+14115550199",
            "+14159110199",
            "+14159880199",
            "+14152110199",
        ];
        for num in bad {
            assert_eq!(
                ValidatedForwardNumber::parse(num, true),
                Err(PhoneValidationError::EmergencyN11),
                "Number {} should be rejected as N11/emergency",
                num
            );
        }
    }

    #[test]
    fn rejects_toll_free_numbers() {
        let bad = [
            "+18005550199",
            "18005550199",
            "+18885550199",
            "+18775550199",
            "+18665550199",
            "+18555550199",
            "+18445550199",
            "+18335550199",
        ];
        for num in bad {
            assert_eq!(
                ValidatedForwardNumber::parse(num, true),
                Err(PhoneValidationError::TollFreeProhibited),
                "Number {} should be rejected as toll-free",
                num
            );
        }
    }

    #[test]
    fn rejects_directory_assistance() {
        let bad = [
            "+14155551212",
            "(415) 555-1212",
            "4155551212",
            "1-415-555-1212",
        ];
        for num in bad {
            assert_eq!(
                ValidatedForwardNumber::parse(num, true),
                Err(PhoneValidationError::DirectoryAssistance),
                "Number {} should be rejected as directory assistance",
                num
            );
        }
    }

    #[test]
    fn rejects_satellite_and_global_networks() {
        let bad = [
            "+870773123456", // Inmarsat
            "+881612345678", // Iridium
            "+882161234567", // International Networks
            "+878101234567", // UPT
        ];
        for num in bad {
            assert_eq!(
                ValidatedForwardNumber::parse(num, true),
                Err(PhoneValidationError::BlockedSatelliteOrGlobalNetwork),
                "Number {} should be rejected as satellite/global",
                num
            );
        }
    }

    #[test]
    fn international_handling() {
        // With allow_international = false
        assert_eq!(
            ValidatedForwardNumber::parse("+44 20 7946 0950", false),
            Err(PhoneValidationError::InternationalNotAllowed)
        );
        assert_eq!(
            ValidatedForwardNumber::parse("+52 55 1234 5678", false),
            Err(PhoneValidationError::InternationalNotAllowed)
        );

        // With allow_international = true
        assert_eq!(
            ValidatedForwardNumber::parse("+44 20 7946 0950", true)
                .unwrap()
                .as_str(),
            "+442079460950"
        );
        assert_eq!(
            ValidatedForwardNumber::parse("+52 55 1234 5678", true)
                .unwrap()
                .as_str(),
            "+525512345678"
        );
    }

    #[test]
    fn rejects_malformed_lengths() {
        assert_eq!(
            ValidatedForwardNumber::parse("", false),
            Err(PhoneValidationError::Empty)
        );
        assert_eq!(
            ValidatedForwardNumber::parse("   ", false),
            Err(PhoneValidationError::Empty)
        );
        assert_eq!(
            ValidatedForwardNumber::parse("555-0101", false),
            Err(PhoneValidationError::TooShort)
        );
        assert_eq!(
            ValidatedForwardNumber::parse("1234567890123456", false),
            Err(PhoneValidationError::TooLong)
        );

        // Exactly 15 digits (ITU-T E.164 maximum) must be accepted
        let max_len_num = ValidatedForwardNumber::parse("+441234567890123", true).unwrap();
        assert_eq!(max_len_num.as_str(), "+441234567890123");
        assert_eq!(max_len_num.as_ref(), "+441234567890123");
        assert_eq!(format!("{}", max_len_num), "+441234567890123");
        assert_eq!(max_len_num.into_inner(), "+441234567890123");

        // 11-digit international number without plus prefix not starting with 1
        let non_nanp_11 = ValidatedForwardNumber::parse("44207946012", true).unwrap();
        assert_eq!(non_nanp_11.as_str(), "+44207946012");
    }

    proptest::proptest! {
        #[test]
        fn proptest_arbitrary_strings_never_panic(s in "\\PC*") {
            let _ = ValidatedForwardNumber::parse(&s, true);
            let _ = ValidatedForwardNumber::parse(&s, false);
        }

        #[test]
        fn proptest_accepted_numbers_are_strictly_valid_e164(s in "\\PC*") {
            for allow_intl in [true, false] {
                if let Ok(num) = ValidatedForwardNumber::parse(&s, allow_intl) {
                    let text = num.as_str();
                    assert!(text.starts_with('+'), "Must start with +: {text}");
                    let digits = &text[1..];
                    assert!(digits.chars().all(|c| c.is_ascii_digit()), "Must be numeric: {text}");
                    assert!(digits.len() >= 10 && digits.len() <= 15, "Length violation: {text}");

                    // Toll fraud invariants
                    assert!(!digits.starts_with("1900"), "Prohibited NANP 900: {text}");
                    assert!(
                        !digits.starts_with("870")
                            && !digits.starts_with("878")
                            && !digits.starts_with("881")
                            && !digits.starts_with("882")
                            && !digits.starts_with("883"),
                        "Prohibited satellite/global prefix: {text}"
                    );
                    if digits.len() == 11 && digits.starts_with('1') {
                        assert_ne!(&digits[4..7], "976", "Prohibited NANP 976 exchange: {text}");
                        assert!(
                            !matches!(&digits[1..4], "800" | "888" | "877" | "866" | "855" | "844" | "833"),
                            "Prohibited toll-free: {text}"
                        );
                        assert!(
                            !digits[1..4].ends_with("11") && &digits[1..4] != "988",
                            "Prohibited N11 area code: {text}"
                        );
                        assert!(
                            !digits[4..7].ends_with("11") && &digits[4..7] != "988",
                            "Prohibited N11 exchange: {text}"
                        );
                        assert_ne!(&digits[4..11], "5551212", "Prohibited 555-1212: {text}");
                    }
                }
            }
        }
    }
}
