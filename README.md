# `rh`, the RingHuddle command line

`rh` manages a [RingHuddle](https://ringhuddle.com) account from a terminal or
a script: call flows as text files, snoozes, gate codes, calendars, webhooks,
invoices and the account, over the RingHuddle API (`/api/v1`).

It is a thin client. The request and reply types, the call-flow parser and the
field checks come from [`ringhuddle-api`](crates/ringhuddle-api), the same
crate the RingHuddle server uses, so `rh` can't disagree with the server about
what a request means.

This repository holds both:

| Crate | What it is |
| --- | --- |
| [`ringhuddle-cli`](crates/rh) | The `rh` binary |
| [`ringhuddle-api`](crates/ringhuddle-api) | The API's request and reply types, error codes and call-flow text format, for any Rust client |

The API's OpenAPI description is served by the server, always current:
<https://ringhuddle.com/api/v1/openapi.json>. The reference and guides are at
<https://ringhuddle.com/developers>.

## Installing

On macOS and Linux:

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/Ringhuddle/rh/releases/latest/download/ringhuddle-cli-installer.sh | sh
```

On Windows, in PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/Ringhuddle/rh/releases/latest/download/ringhuddle-cli-installer.ps1 | iex"
```

The [releases page](https://github.com/Ringhuddle/rh/releases) has the
archives behind them, with checksums, for macOS (Apple silicon and Intel),
Linux (x86-64 and ARM64, glibc and musl) and Windows.

With a Rust toolchain:

```sh
cargo install ringhuddle-cli
```

Either way the command is `rh`.

## Signing in

Make an API key on your RingHuddle account page, then:

```sh
rh login                      # shows a code to approve on the site, then saves the key
rh login --read-only          # the same, for a key that can look and change nothing
rh login --paste              # or paste a key from the account page; rh checks it first
rh login --profile other --base-url https://other.example < key.txt
rh profiles                   # which profiles are saved; * is the one in use
rh logout                     # forget the saved key (revoke it on the site to stop it working)
```

The key is read from stdin, never from the command line, so it stays out of
shell history. Profiles are saved in `$RH_CONFIG`, else
`$XDG_CONFIG_HOME/ringhuddle/config.json`, else
`~/.config/ringhuddle/config.json`, readable by the owner only.

On the page that approves `rh login` you choose what the key reaches and
whether it is read-only. `rh login --read-only` asks for a read-only key up
front: the page then offers no other kind, and the key has the `read` scope
alone. Asking can only narrow the key. If the key that comes back can write
all the same (a server from before this request ignores it), `rh` saves
nothing, revokes that key and exits 1 with `not_read_only`.

What applies, first match wins:

| | Flag | Environment | Saved | Default |
| --- | --- | --- | --- | --- |
| Profile | `--profile` | `RH_PROFILE` | the last `rh login` | `default` |
| Server | `--base-url` | `RH_BASE_URL` | the profile's | `https://ringhuddle.com` |
| API key | | `RH_API_KEY` | the profile's | |

In CI, set `RH_API_KEY` and skip `rh login`.

## Commands

| Command | What it does |
| --- | --- |
| `rh whoami` | The account and the key in use |
| `rh balance` | Bought minutes left, and whether auto-reload is on |
| `rh minutes buy [--dry-run]` | Prints a Stripe Checkout page for a 500-minute pack; charges nothing itself |
| `rh auto-reload off [--dry-run]` | Stop buying a pack on the saved card whenever a ring group's minutes plus the pool drop below 20 (one setting for the account). `on` is refused (`confirm_on_site`, exit 3) with the dashboard page where you turn it on yourself |
| `rh card` | Prints the page where you add or change the card, behind two-step verification |
| `rh sessions list` | The browsers and devices signed in, most recently active first |
| `rh sessions revoke <id>\|--all [--dry-run]` | Sign out one session, or every one |
| `rh login [--paste] [--device] [--read-only] [--name]` | Sign in: in a terminal, shows a code to approve on the site and saves the key it gets; `--read-only` asks for a key that can only read; `--paste` (or a key piped in) saves a key made on the account page |
| `rh keys list` | The account's API keys (name, prefix, scopes, full access or which ring groups, last use), marking the one rh uses |
| `rh activity [--key <id>] [--limit] [--cursor]` | What the account's keys changed in the last 90 days, refused ones and dry runs included |
| `rh keys revoke <id> [--dry-run]` | Revoke a key, rh's own included; new keys are made on the site |
| `rh calls [--group <group>] [--limit 1-200] [--cursor <c>]` | Calls, newest first; a full page ends with the command for the next |
| `rh ledger [--limit 1-200] [--cursor <c>]` | Charges, purchases, refunds and minutes used, newest first |
| `rh groups list` | The account's ring groups, with their ids |
| `rh groups get <group>` | One group's settings, steps and forwarding numbers, with their ids, then its warnings (a phone that keeps sending calls to voicemail) and the `rh` command that deals with each |
| `rh groups update <group> [--name] [--voicemail-guard true\|false] [--show-caller-number true\|false] [--conference-members-only true\|false] [--conference-until-last true\|false] [--timezone] [--dry-run]` | Change a group's settings |
| `rh available-numbers <area code> [--contains GATE]` | RingHuddle numbers for sale |
| `rh groups create <phone> --name <name> [service address] [--dry-run]` | Prints the Stripe Checkout page for a new group's subscription; the group appears once it's paid. The service address (the flags of `rh service-address set`) is optional, and printed on its invoices from the first |
| `rh groups delete <group>` | Prints the link to confirm the delete on the site; deletes nothing itself |
| `rh groups pause <group> [--dry-run]` / `rh groups resume <group> [--dry-run]` | Turn callers away until it's resumed / take calls again |
| `rh now <group>` | What a call to the group does right now, and when that next changes |
| `rh export <group> [-o file]` | The group's call flow as text |
| `rh apply <group> -f <file\|-> [--dry-run]` | Replace the group's call flow with the file's; prints what changes |
| `rh snooze <group> [--number <id>] [-d 24h\|7d\|14d\|off] [--dry-run]` | Stop one number, or the whole group, ringing for a while |
| `rh steps move <group> <step> up\|down [--dry-run]` | Move a whole step (its phones or codes and its settings); steps stay numbered 1…N |
| `rh steps set <group> <step> [--mode simultaneous\|sequential\|conference] [--timeout 5-120] [--dry-run]` | Change how one step rings: all its phones at once or one after another, and for how many seconds before the next step. The phones stay in the step |
| `rh numbers add <group> <phone> [--label] [--step N [--new-step]] [--dry-run]` | Add a phone at the end of a step; `--new-step` makes a new step N for it (the steps from N on move down) |
| `rh numbers update <group> <number> [--phone] [--label] [--step N [--new-step]] [--schedule always\|weekdays\|after_hours\|custom [--days mon-fri] [--from 09:00] [--to 17:00]] [--dry-run]` | Change a phone; `--label ""` removes its label |
| `rh numbers remove <group> <number> [--dry-run]` | Remove a phone |
| `rh numbers move <group> <number> up\|down [--dry-run]` | Move a phone within its step's ring order |
| `rh codes list <group>` | Gate codes and whether each still works (no PINs) |
| `rh codes add <group> --step N [--new-step] [--pin 4-8 digits] [--label] [--for 2h \| --until <time>] [--max-uses N] [--schedule always\|weekdays\|after_hours\|custom [--days mon-fri] [--from 09:00] [--to 17:00]] [--dry-run]` | Add a gate code to keypad step N (one with codes, or an empty step); prints its PIN |
| `rh codes update <group> <code> --step N [--new-step] [--pin] [--label] [--for 2h \| --until <time>] [--max-uses N] [--schedule …] [--dry-run]` | Change a gate code: the expiry, use limit and hours given replace its own (left out: none, always); its PIN and name stay unless given |
| `rh codes remove <group> <code> [--dry-run]` | Remove a gate code |
| `rh codes log <group> [--limit N]` | Keypad entries, newest first |
| `rh calendar list <group>` | The group's calendars (never their addresses), and how a call reads the events of the next 7 days |
| `rh calendar preview <group> <url\|-> [--airbnb [--check-in HH:MM] [--check-out HH:MM]]` | Fetch a calendar's iCal address and show how a call would read its events; saves nothing |
| `rh calendar add <group> <url\|-> [--name] [--airbnb [--check-in HH:MM] [--check-out HH:MM]] [--dry-run]` | Add a calendar; the server fetches it first and refuses an address that gives no calendar. `--airbnb`: an Airbnb listing's calendar, each stay's guest code the guest phone's last 4 digits, from check-in (default 15:00) to check-out (default 11:00) |
| `rh calendar update <group> <calendar> [--check-in HH:MM] [--check-out HH:MM] [--dry-run]` | Change an Airbnb calendar's times (one left out stays as it is); it syncs again so the stays move |
| `rh calendar sync <group> <calendar> [--dry-run]` | Fetch a calendar again now (the server does every 30 minutes) |
| `rh calendar remove <group> <calendar> [--dry-run]` | Remove a calendar and its events |
| `rh webhooks list` | The account's webhooks and how each last delivered |
| `rh webhooks add <https url> --event call.completed\|minutes.low [--event …] [--dry-run]` | Add a webhook; prints its signing secret once |
| `rh webhooks test <id> [--dry-run]` | Queue a `ping` to it |
| `rh webhooks rotate <id> [--dry-run]` | Give it a new signing secret, printed once; the old one also signs for 24 hours |
| `rh webhooks remove <id> [--dry-run]` | Remove it and what was waiting to be sent |
| `rh invoice-details get` | The name and postal address the account's invoices are billed to ("Bill to") |
| `rh invoice-details set [--name] [--line1 --city --country [--line2] [--state] [--postal-code]] [--dry-run]` | Set them, from the next invoice; they may differ from the card's. Replaces both: a name or address left out is cleared |
| `rh invoice-details clear [--dry-run]` | Clear the name and address |
| `rh service-address get <group>` | Where the group's number is used, printed with the number on its invoices |
| `rh service-address set <group> --line1 --city --country [--address-name] [--line2] [--state] [--postal-code] [--dry-run]` | Set it, from the next invoice. `--address-name` is who or what is there ("Smith Auto Repair"), printed first; the whole, on one line, fits in 140 characters. Replaces the whole address: what is left out is cleared |
| `rh service-address clear <group> [--dry-run]` | Clear it: its invoices show the number alone |
| `rh invoices list <group>` | The group's paid invoices, newest first |
| `rh invoices get <group> <invoice> [-o file.pdf]` | Links to one invoice's PDF and its Stripe page, fetched fresh (they expire); `-o` saves the PDF |
| `rh check <file\|->` | Check a call-flow file without sending anything, and print it as `rh` would send it |

### Naming a ring group

Wherever a command takes `<group>` (and `rh calls --group`), give the
group's id or its name:

```sh
rh now "Front gate"
rh apply 7f3c1a2b-… -f flow.txt
```

- An argument shaped like an id (a UUID, as `rh groups list` shows) is used
  as it is.
- Anything else is a name. `rh` lists the groups the key can see (one
  `GET /ring-groups`) and looks for a group whose name is the same, ignoring
  case and spaces around it.
- One group with that name: that group. None: exit 4, `not_found`, and
  `rh groups list` shows what there is.
- Names can repeat. Two or more groups with that name: exit 5,
  `ambiguous_name`, listing each one's name, number and id (`matches` in
  `--json`), and nothing is sent. Use the id. `rh` never picks one.

A name has to be typed whole: `rh now front` doesn't find "Front gate",
even when it's the only group starting that way. A prefix that's unique
today can stop being unique, or start meaning another group, when a group
is added or renamed, and these commands replace call flows and pause
groups. A script should fail loudly then, not change a different group. For
scripts that must keep working through renames, use ids.

RingHuddle's MCP tools take a name by the same rules; the matching is
`rh_api::lookup` in `ringhuddle-api`, shared by both.

### Call flows as files

```sh
rh export 7f3c… -o front-gate.txt
$EDITOR front-gate.txt
rh apply 7f3c… -f front-gate.txt --dry-run   # the diff, checked by the server, nothing saved
rh apply 7f3c… -f front-gate.txt
```

```text
# Step 1 (simultaneous, 20s)
+14155550101 (Front Desk)
+14155550102 (Manager)

# Step 2 (sequential, 30s)
+14155550103 (Backup)
```

A step's settings are a dialing mode (`simultaneous`, `sequential` or
`conference`) and a timeout of 5 to 120 seconds. Anything else is refused,
so a typo can't quietly change how a step rings.

For accounts with gate codes turned on, a step can hold gate codes instead
of phone numbers. A step with codes is a keypad step: the caller keys in one
of its codes, then `#`.

```text
# Step 1 (sequential, 20s)
+14155550101 (Front Desk)

# Step 2 (15s)
code 4821 (Master)
code 1357 (Packages, until 2026-12-01)
code 2468 (Cleaners, 10 uses, Mon Wed 9:00-17:00)
```

- A step holds phone numbers or codes, never both: mixing them is refused
  with "a step can hold phone numbers or gate codes, not both".
- A keypad step takes no dialing mode. Its timeout is how long it listens
  (default 15s), and `no prompt` listens without asking for the code:
  `# Step 2 (no prompt, 10s)`.
- A code line is `code <PIN> (<name>, <options>)`. The PIN is 4 to 8 digits
  and unique in the group. The name has no commas (default "Access code").
  The options, in any order and each at most once:
  - `until 2026-12-01` (works through that day) or `until 2026-12-01 18:00`,
    in the group's timezone;
  - `5 uses` (or `1 use`);
  - hours, as a phone's: `weekdays` (Mon-Fri 8:00-18:00), `after hours`
    (the rest), or days and times such as `Mon-Fri 9:00-17:00`,
    `Sat Sun 10:00-14:00` or `daily 22:00-06:00` (overnight). Without hours a
    code works always.
- Any of a step's codes opens the gate; a code works only at its own step.
  A right code opens the gate and ends the call; a wrong one, or none, goes
  on to the next step. An expired, used-up or off-hours code is refused like
  a wrong one.

`rh export` writes codes with their PINs (the API's code listings never
carry them). Applying a flow matches codes by PIN, so a code that stays
keeps its use count.

`rh apply` checks the file the way the server will before sending it, reads
the group's current flow, and prints the change (`-` removed, `+` added). If
nothing changes it sends nothing. `--dry-run` has the server run every check,
including the ones that need the account (the new-number limit, the
do-not-forward list), and save nothing.

## For scripts

- `--json` prints the API's reply types (`rh_api::v1`) on stdout. `rh apply
  --json` prints `{"changed", "diff", "applied"}`, where `applied` is the
  server's reply, absent when nothing changed.
- Failures go to stderr. With `--json` they are an error body,
  `{"error": "<code>", "message": "…", …}`: the server's code and details as it
  sent them, or one of `rh`'s own (`not_signed_in`, `config_error`,
  `file_error`, `unreachable`, `bad_reply`, `nothing_to_change`, `no_key`,
  `ambiguous_name`, `not_read_only`).
  Branch on `error`, not `message`.
- A calendar's address is a password to it, so `rh calendar preview` and
  `rh calendar add` take `-` for the address and read it from the first
  line of stdin, which keeps it out of the shell's history
  (`rh calendar add <group> - < address.txt`). No reply carries it back.
- `rh invoices get -o` reads the PDF from the link the server gives (at
  Stripe) without sending the API key, and only from an `https` link (or
  the API's own host).
- `rh numbers add`, `rh numbers move`, `rh steps move`, `rh codes add` and
  `rh calendar add` aren't idempotent, so they send an `Idempotency-Key` and
  retry once with it if the connection or the server fails. Pass
  `--idempotency-key <key>` to make re-running the whole command safe too:
  the server acts on a key once in 24 hours.
- Exit codes:

| Code | Meaning |
| --- | --- |
| 0 | Done |
| 1 | Failed: a server error, an unreadable reply, a file or config problem |
| 2 | The command line didn't parse |
| 3 | No API key, or the key is invalid, lacks the scope, or is limited to ring groups and this is account-wide |
| 4 | No such ring group or number in this account, or no group of that name |
| 5 | Refused as written: a call flow that doesn't parse, a value out of range, a number that can't be forwarded to, a group name more than one group has |
| 6 | Rate limited; the message says how long to wait |
| 7 | The server couldn't be reached |

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
