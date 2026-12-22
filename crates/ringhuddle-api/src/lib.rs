//! The RingHuddle API's vocabulary, shared by the server and its clients
//! (the `rh` CLI, and any app or agent integration).
//!
//! This crate stays small on purpose: no database, no web framework, no
//! server code. A client that depends on it gets the API's types and the
//! rules a client can check for itself, and nothing that only the server
//! needs.
//!
//! - [`v1`]: the request and response bodies of `/api/v1`.
//! - [`error`]: the error body every API failure returns.
//! - [`dsl`]: the call-flow text format `rh export` writes and `rh apply`
//!   sends, parsed the same way on both ends.
//! - [`lookup`]: finding a ring group by id or name, for `rh` and MCP.
//! - [`phone`] and [`text`]: the rules for forwarding numbers, names and
//!   labels, so a client refuses what the server would.
//!
//! # Versions
//!
//! The API grows by addition within `/api/v1`: new operations, new fields,
//! new enum values. This crate follows it, so a minor release may add any of
//! those:
//!
//! - The values the server sends that can grow ([`error::ErrorCode`],
//!   [`v1::CalendarKind`], [`v1::LegOutcome`], [`dsl::StepDialMode`],
//!   [`dsl::CodeHours`]) are `#[non_exhaustive]`: a `match` on one needs a
//!   `_` arm, and a new value is not a breaking change.
//! - The errors of this crate's own checks ([`phone::PhoneValidationError`],
//!   [`text::SanitizationError`], [`text::LabelError`],
//!   [`dsl::CallFlowDslError`], [`dsl::CodeLabelError`],
//!   [`v1::AddressProblem`]) aren't marked, so a
//!   client that explains each one (the server does, in two languages) is
//!   told by the compiler when a rule is added. A new variant there is a
//!   breaking release. So are closed sets (a move is `Up` or `Down`; a
//!   lookup finds one, none or many).
//! - [`v1::KeyPermission`], a value a client sends, is marked as well, so
//!   one can be added to it.
//! - The structs aren't marked, so they can still be built with a literal,
//!   but a new field may arrive in a minor release. A client that builds a
//!   reply type (in a test, say) should use `..Default::default()` where it
//!   can, or expect to add the field when it upgrades.
//!
//! Removing or renaming anything is a breaking change, and so is a new
//! required request field. Before 1.0, Cargo treats each 0.x as breaking
//! anyway; the rules above are the ones 1.0 will promise.
//!
//! With the `schema` feature (the server's), the types also derive
//! `schemars::JsonSchema`, from which the server builds its API reference.

pub mod dsl;
pub mod error;
pub mod lookup;
pub mod phone;
pub mod text;
pub mod v1;
