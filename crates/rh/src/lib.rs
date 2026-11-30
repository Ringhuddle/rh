//! `rh`, the RingHuddle command line, as a library.
//!
//! `rh` is a thin client of `/api/v1`: the request and reply types, the
//! call-flow parser and the field checks all come from `rh_api`, the same
//! crate the server uses, so `rh` can't disagree with the server about what a
//! request means. The binary (`src/main.rs`) only hands [`run`] the process's
//! arguments, environment and standard streams; tests hand it their own, and
//! RingHuddle's own tests run it against a real server in-process.
//!
//! What a script can rely on (README, "For scripts"): the [`Exit`] codes, `--json`
//! printing the API's reply types on stdout, and every failure printed as an
//! error body with a stable `error` code.

pub mod args;
mod client;
mod commands;
pub mod config;
pub mod diff;

use clap::Parser;
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::{BufRead, Write};

pub use args::Cli;

/// Where `rh` talks to when nothing says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://ringhuddle.com";

/// `rh`'s exit codes. Stable: scripts branch on them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Exit {
    Ok = 0,
    /// Anything not covered below, including a server error.
    Failed = 1,
    /// The command line didn't parse.
    Usage = 2,
    /// No API key, or the key is invalid or lacks the scope.
    Auth = 3,
    /// No such ring group or number in this account.
    NotFound = 4,
    /// The request was refused as written: a call flow that doesn't parse, a
    /// value out of range, a number that can't be forwarded to.
    Refused = 5,
    /// Too many requests; the message says how long to wait.
    RateLimited = 6,
    /// The server couldn't be reached.
    Unreachable = 7,
}

/// A failed command: the exit code, and the error body printed for it.
///
/// Failures the server reports carry its `rh_api::error::ErrorBody` code;
/// failures `rh` finds first use the same codes where one fits
/// (`dsl_parse_error`, `validation_failed`) and its own otherwise
/// (`not_signed_in`, `config_error`, `file_error`, `unreachable`,
/// `bad_reply`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Failure {
    #[serde(skip)]
    pub exit: Exit,
    pub error: String,
    pub message: String,
    #[serde(flatten)]
    pub details: serde_json::Map<String, serde_json::Value>,
}

impl Failure {
    pub fn new(exit: Exit, error: &str, message: impl Into<String>) -> Self {
        Self {
            exit,
            error: error.into(),
            message: message.into(),
            details: Default::default(),
        }
    }
}

pub type Outcome<T = ()> = Result<T, Failure>;

/// What `rh` runs with: its environment and standard streams.
pub struct Io<'a> {
    pub env: BTreeMap<String, String>,
    pub stdin: &'a mut dyn BufRead,
    /// Whether stdin is a terminal, so `rh login` knows to prompt.
    pub stdin_is_terminal: bool,
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
}

impl Io<'_> {
    pub fn var(&self, name: &str) -> Option<&str> {
        self.env
            .get(name)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }
}

/// Runs one `rh` command line and returns its exit code.
pub async fn run<I, S>(args: I, io: &mut Io<'_>) -> i32
where
    I: IntoIterator<Item = S>,
    S: Into<std::ffi::OsString> + Clone,
{
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => {
            // --help and --version are "errors" that succeed.
            let text = e.render().to_string();
            if e.use_stderr() {
                let _ = write!(io.err, "{text}");
            } else {
                let _ = write!(io.out, "{text}");
            }
            return e.exit_code();
        }
    };
    let json = cli.json;
    match commands::dispatch(cli, io).await {
        Ok(()) => Exit::Ok as i32,
        Err(f) => {
            if json {
                let _ = writeln!(
                    io.err,
                    "{}",
                    serde_json::to_string(&f).unwrap_or_else(|_| f.message.clone())
                );
            } else {
                let _ = writeln!(io.err, "error: {}", f.message);
            }
            f.exit as i32
        }
    }
}
