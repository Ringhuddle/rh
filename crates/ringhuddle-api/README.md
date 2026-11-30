# ringhuddle-api

The [RingHuddle](https://ringhuddle.com) API's vocabulary, for Rust clients:
the request and reply bodies of `/api/v1`, the error body and its codes, the
call-flow text format, and the rules for phone numbers, names and labels, so
a client refuses what the server would.

The RingHuddle server uses this crate too, and so does
[`rh`](https://github.com/Ringhuddle/rh), the command line.

- `v1`: the request and reply types.
- `error`: the error body every API failure returns.
- `dsl`: the call-flow text format, parsed the same way on both ends.
- `lookup`: finding a ring group by id or name.
- `phone`, `text`: field rules.

The `schema` feature derives `schemars::JsonSchema` for the types (the server
builds its API reference from them); clients leave it off.

Licensed under either of Apache-2.0 or MIT, at your option.
