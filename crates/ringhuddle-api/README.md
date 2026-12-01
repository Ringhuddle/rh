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

The API grows by addition, and so does this crate: a minor release may add
operations, fields and values. The values the server sends that can grow
(error codes, calendar kinds, leg outcomes, dial modes, code hours) are
`#[non_exhaustive]`, so a `match` on one needs a `_` arm, and a struct may
gain a field. The errors of the crate's own checks aren't marked: a new rule
is a breaking release, so a client that explains each error hears about it
from the compiler. Removing or renaming anything is breaking too.

The `schema` feature derives `schemars::JsonSchema` for the types (the server
builds its API reference from them); clients leave it off.

Licensed under either of Apache-2.0 or MIT, at your option.
