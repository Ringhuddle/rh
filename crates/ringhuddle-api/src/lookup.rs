//! Finding a ring group by its id or its name, for the front ends that let
//! a person type either: `rh` and the MCP tools.
//!
//! The REST API itself takes ids only. A name is resolved against the
//! account's list (`GET /api/v1/ring-groups`), so it only ever finds a group
//! the key can reach. The rules, in order:
//!
//! 1. An argument shaped like a group id (a hyphenated UUID, which is what
//!    the server makes) is an id, and is used without listing anything.
//! 2. Otherwise it is matched against the list: an argument equal to a
//!    group's id is that group (ids made before they were UUIDs, if any),
//!    else names are compared exactly after trimming, NFC and lowercasing.
//! 3. Exactly one match is used. None, or more than one, is refused: names
//!    aren't unique, and picking one of two "Front gate"s would change the
//!    wrong gate.
//!
//! Not done: matching a unique prefix ("front" for "Front gate"). A prefix
//! that is unique today stops being unique, or starts meaning another
//! group, when a group is added, renamed or removed, and the commands that
//! take a group replace call flows and pause groups. A script that worked
//! yesterday should fail loudly, not quietly change a different group, so
//! a name must be typed whole. Case and surrounding spaces don't change
//! what a person means, so those are forgiven.
//!
//! This module only matches; each front end words the refusal with its own
//! way to list groups (`rh groups list`, the `ring_group_list` tool).

use crate::v1::RingGroupSummary;
use unicode_normalization::UnicodeNormalization;

/// The error code for a name more than one group has. `rh` and the MCP
/// tools use it; the REST API never returns it, since it takes ids only.
pub const AMBIGUOUS_NAME: &str = "ambiguous_name";

/// Whether `arg` is shaped like a ring group id: a hyphenated UUID
/// (8-4-4-4-12 hex digits). A name can't be confused for one in practice,
/// and treating it as an id saves listing the account's groups.
pub fn is_group_id(arg: &str) -> bool {
    let parts: Vec<&str> = arg.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(p, len)| p.len() == len && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// A name as compared: trimmed, NFC, lowercase.
fn folded(name: &str) -> String {
    name.trim().nfc().collect::<String>().to_lowercase()
}

/// What an argument found among the groups.
#[derive(Debug, PartialEq)]
pub enum Found<'a> {
    One(&'a RingGroupSummary),
    NoMatch,
    /// Every group with that name, in the list's order.
    Ambiguous(Vec<&'a RingGroupSummary>),
}

/// The group `arg` names: by id, else by name (see the module notes).
pub fn find_group<'a>(groups: &'a [RingGroupSummary], arg: &str) -> Found<'a> {
    let arg = arg.trim();
    if arg.is_empty() {
        return Found::NoMatch;
    }
    if let Some(g) = groups.iter().find(|g| g.id.eq_ignore_ascii_case(arg)) {
        return Found::One(g);
    }
    let want = folded(arg);
    let mut named: Vec<&RingGroupSummary> =
        groups.iter().filter(|g| folded(&g.name) == want).collect();
    match named.len() {
        0 => Found::NoMatch,
        1 => Found::One(named.remove(0)),
        _ => Found::Ambiguous(named),
    }
}

/// The matches, one line each (name, number, id), for a refusal.
pub fn match_lines(matches: &[&RingGroupSummary]) -> String {
    matches
        .iter()
        .map(|g| format!("  {}  {}  {}\n", g.name, g.phone_number, g.id))
        .collect()
}

/// The matches as JSON, for the error body's `matches`.
pub fn match_details(matches: &[&RingGroupSummary]) -> serde_json::Value {
    matches
        .iter()
        .map(|g| serde_json::json!({ "id": g.id, "name": g.name, "phone_number": g.phone_number }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(id: &str, name: &str, phone: &str) -> RingGroupSummary {
        RingGroupSummary {
            id: id.into(),
            name: name.into(),
            phone_number: phone.into(),
            is_active: true,
            voicemail_guard: false,
            show_caller_number: false,
            conference_members_only: false,
            conference_until_last: false,
            first_call_at: None,
            timezone: "America/Los_Angeles".into(),
            minute_balance: 0,
            auto_reload_enabled: false,
        }
    }

    const A: &str = "7f3c1a2b-0000-4000-8000-000000000001";
    const B: &str = "7f3c1a2b-0000-4000-8000-000000000002";
    const C: &str = "7f3c1a2b-0000-4000-8000-000000000003";

    fn groups() -> Vec<RingGroupSummary> {
        vec![
            group(A, "Front gate", "+15105550121"),
            group(B, "Front gate", "+15105550122"),
            group(C, "Café", "+15105550123"),
            group("rg-legacy", "Back door", "+15105550124"),
        ]
    }

    #[test]
    fn a_uuid_is_an_id_and_nothing_else_is() {
        assert!(is_group_id(A));
        assert!(is_group_id(&A.to_uppercase()));
        for not in [
            "",
            "Front gate",
            "7f3c1a2b00004000800000000000001",
            "7f3c1a2b-0000-4000-8000-00000000000g",
            "7f3c1a2b-0000-4000-8000-0000000000011",
            "7f3c1a2b0-000-4000-8000-000000000001",
            "rg-legacy",
        ] {
            assert!(!is_group_id(not), "{not:?}");
        }
    }

    #[test]
    fn one_name_is_found_whatever_its_case_and_spaces() {
        let g = groups();
        for arg in ["Back door", "back DOOR", "  Back door\t"] {
            assert_eq!(find_group(&g, arg), Found::One(&g[3]), "{arg:?}");
        }
        // NFC: "Café" typed with a combining accent is the same name.
        assert_eq!(find_group(&g, "cafe\u{301}"), Found::One(&g[2]));
    }

    #[test]
    fn an_id_in_the_list_is_that_group() {
        let g = groups();
        assert_eq!(find_group(&g, "rg-legacy"), Found::One(&g[3]));
        assert_eq!(find_group(&g, B), Found::One(&g[1]));
    }

    #[test]
    fn a_name_two_groups_have_is_never_picked() {
        let g = groups();
        assert_eq!(
            find_group(&g, "front gate"),
            Found::Ambiguous(vec![&g[0], &g[1]])
        );
    }

    #[test]
    fn a_prefix_or_a_near_miss_finds_nothing() {
        let g = groups();
        for arg in ["Back", "Back doo", "Back door 2", "", "  "] {
            assert_eq!(find_group(&g, arg), Found::NoMatch, "{arg:?}");
        }
        assert_eq!(find_group(&[], "Back door"), Found::NoMatch);
    }

    #[test]
    fn matches_are_listed_with_name_number_and_id() {
        let g = groups();
        let both = [&g[0], &g[1]];
        assert_eq!(
            match_lines(&both),
            format!("  Front gate  +15105550121  {A}\n  Front gate  +15105550122  {B}\n")
        );
        assert_eq!(
            match_details(&both),
            serde_json::json!([
                { "id": A, "name": "Front gate", "phone_number": "+15105550121" },
                { "id": B, "name": "Front gate", "phone_number": "+15105550122" },
            ])
        );
    }
}
