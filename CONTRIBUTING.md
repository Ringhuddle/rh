# Contributing to `rh`

Thanks for helping. Issues and pull requests are welcome.

## Building and testing

You need a stable Rust toolchain. From the repository root:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI runs the same three on every pull request, and builds on Linux, macOS and
Windows.

The tests need no RingHuddle account and no network: `crates/rh/tests` run
`rh` against a stand-in server on `127.0.0.1`. RingHuddle's own tests also run
each released version of `rh` against the real server.

## How the two crates fit

- `crates/ringhuddle-api` is the API's vocabulary: request and reply types,
  error codes, the call-flow text format and the field rules. The RingHuddle
  server uses this crate too, so a change here is a change to what the API
  means. Within `/api/v1` changes are additive only: a field, an operation or
  an enum value can be added, never removed, renamed or made required.
  The server's description of the API,
  <https://ringhuddle.com/api/v1/openapi.json>, is generated from these
  types; a change here must agree with it.
- `crates/rh` is the command line. It stays a thin client: anything the server
  decides, `rh` asks the server; anything a client can check before sending,
  it checks with `ringhuddle-api`.

## Pull requests

- One change per pull request, with tests that fail without it.
- Keep `rh`'s output stable for scripts: the exit codes, `--json` and the
  `error` codes in the README are a promise.
- By submitting a contribution you agree that it is licensed as the README's
  "Licence" section says (MIT or Apache-2.0, at the user's option).
