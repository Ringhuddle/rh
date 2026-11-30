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
//! With the `schema` feature (the server's), the types also derive
//! `schemars::JsonSchema`, from which the server builds its API reference.

pub mod dsl;
pub mod error;
pub mod lookup;
pub mod phone;
pub mod text;
pub mod v1;
