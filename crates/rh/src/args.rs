//! `rh`'s command line.
//!
//! Each command that acts on the account is listed by its operation in
//! the server's list of operations (as `"groups update"`, say), and the
//! server's tests fail when a command and that list disagree. The commands
//! that only touch this machine (`login`, `logout`, `profiles`, `check`)
//! are named here as `LOCAL_COMMANDS`.

use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "rh",
    version,
    about = "RingHuddle from the command line: call flows as text, snoozes, and your account.",
    after_help = "Exit codes: 0 ok, 1 failed, 2 usage, 3 not signed in or not allowed, \
                  4 not found, 5 refused as written, 6 rate limited, 7 server unreachable."
)]
pub struct Cli {
    /// Saved profile to use (default: the one `rh login` saved last, else "default").
    /// Also RH_PROFILE.
    #[arg(long, global = true)]
    pub profile: Option<String>,

    /// Server to talk to (default: the profile's, else https://ringhuddle.com).
    /// Also RH_BASE_URL.
    #[arg(long, global = true)]
    pub base_url: Option<String>,

    /// Print the API's reply as JSON on stdout, and failures as JSON on stderr.
    #[arg(long, global = true)]
    pub json: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Sign in and save an API key to a profile. In a terminal, shows a code
    /// to approve on the site; with --paste (or a key piped in), reads a key
    /// you made on your account page. RH_API_KEY overrides the saved key.
    Login(LoginArgs),

    /// Remove the profile's saved API key.
    Logout,

    /// List saved profiles.
    Profiles,

    /// Check a call-flow file without sending it, and print it as rh would send it.
    Check(CheckArgs),

    /// Who this API key belongs to.
    Whoami,

    /// Minutes left, and whether auto-reload is on.
    Balance,

    /// Buy minutes: prints a Stripe Checkout page to pay on.
    #[command(subcommand)]
    Minutes(MinutesCommand),

    /// Turn auto-reload (buying a pack on the saved card when minutes run
    /// low) off. `on` is refused with the page where you turn it on
    /// yourself: a key can't set the card up to be charged.
    AutoReload(AutoReloadArgs),

    /// Prints the page where you add or change the card (asks for two-step
    /// verification there).
    Card,

    /// RingHuddle numbers for sale in an area code, for `rh groups create`.
    AvailableNumbers(AvailableNumbersArgs),

    /// Ring groups.
    #[command(subcommand)]
    Groups(GroupsCommand),

    /// What a call to a ring group does right now, and when that next changes.
    Now(NowArgs),

    /// Print a ring group's call flow as text.
    Export(ExportArgs),

    /// Replace a ring group's call flow with the one in a file; shows what changes.
    Apply(ApplyArgs),

    /// The steps of a ring group's call flow, numbered 1…N.
    #[command(subcommand)]
    Steps(StepsCommand),

    /// The phones a ring group rings.
    #[command(subcommand)]
    Numbers(NumbersCommand),

    /// Gate codes: PINs a caller keys in at a keypad step to open the gate.
    #[command(subcommand)]
    Codes(CodesCommand),

    /// Calendars: events with a `ringhuddle:` line change who rings, add
    /// gate codes or mute the group while they run.
    #[command(subcommand)]
    Calendar(CalendarCommand),

    /// Calls the ring groups took, newest first.
    Calls(CallsArgs),

    /// Charges, purchases, refunds and minutes used, newest first.
    Ledger(PageArgs),

    /// Stop one phone, or the whole ring group, ringing for a while.
    Snooze(SnoozeArgs),

    /// HTTPS addresses that are sent events (a call ended, minutes low),
    /// signed. Needs a full-access key.
    #[command(subcommand)]
    Webhooks(WebhooksCommand),

    /// Where the account is signed in, and signing devices out.
    #[command(subcommand)]
    Sessions(SessionsCommand),

    /// The account's API keys. New keys are made on the site.
    #[command(subcommand)]
    Keys(KeysCommand),

    /// What the account's API keys changed in the last 90 days, newest first.
    Activity(ActivityArgs),

    /// The name and postal address the account's invoices are billed to
    /// ("Bill to"). They may differ from the card's.
    #[command(subcommand)]
    InvoiceDetails(InvoiceDetailsCommand),

    /// Where a ring group's number is used: printed with the number on the
    /// group's invoices.
    #[command(subcommand)]
    ServiceAddress(ServiceAddressCommand),

    /// A ring group's paid invoices, and each one's PDF.
    #[command(subcommand)]
    Invoices(InvoicesCommand),
}

#[derive(Args, Debug)]
pub struct LoginArgs {
    /// Read a key from stdin instead of approving a code on the site.
    #[arg(long, conflicts_with = "device")]
    pub paste: bool,
    /// Approve a code on the site even when stdin isn't a terminal.
    #[arg(long)]
    pub device: bool,
    /// Ask for a key that can only read: you approve a code on the site,
    /// which then offers no other kind of key.
    #[arg(long, conflicts_with = "paste")]
    pub read_only: bool,
    /// What to call this key (default: "rh on <this computer>").
    #[arg(long)]
    pub name: Option<String>,
}

#[derive(Args, Debug)]
pub struct ActivityArgs {
    /// Only this key's activity (an id from `rh keys list`).
    #[arg(long)]
    pub key: Option<String>,
    #[command(flatten)]
    pub page: PageArgs,
}

#[derive(Subcommand, Debug)]
pub enum SessionsCommand {
    /// The browsers and devices signed in, most recently active first.
    List,
    /// Sign out one session (an id from `rh sessions list`), or `--all`.
    Revoke(RevokeSessionArgs),
}

#[derive(Args, Debug)]
pub struct RevokeSessionArgs {
    /// Session id, from `rh sessions list`.
    #[arg(required_unless_present = "all", conflicts_with = "all")]
    pub session: Option<String>,
    /// Sign out every browser and device.
    #[arg(long)]
    pub all: bool,
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Subcommand, Debug)]
pub enum KeysCommand {
    /// The account's API keys, without their secrets.
    List,
    /// Revoke a key (an id from `rh keys list`), this one included.
    Revoke(RevokeKeyArgs),
}

#[derive(Args, Debug)]
pub struct RevokeKeyArgs {
    /// API key id, from `rh keys list`.
    pub key: String,
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Subcommand, Debug)]
pub enum NumbersCommand {
    /// Add a phone at the end of a step.
    Add(AddNumberArgs),
    /// Change a phone's number, label, step or the hours it rings.
    Update(UpdateNumberArgs),
    /// Remove a phone from the ring group.
    Remove(RemoveNumberArgs),
    /// Move a phone up or down the ring order within its step.
    Move(MoveNumberArgs),
}

#[derive(Args, Debug)]
pub struct AddNumberArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// The phone to add, in any common format.
    pub phone: String,
    #[arg(long)]
    pub label: Option<String>,
    /// The call-flow step it rings in (default 1).
    #[arg(long)]
    pub step: Option<i64>,
    /// Make a new step at --step for it; that step and the ones after it
    /// move down one.
    #[arg(long, requires = "step")]
    pub new_step: bool,
    /// Have the server check the add without saving it.
    #[arg(long)]
    pub dry_run: bool,
    /// Send this Idempotency-Key, so re-running the command after an unclear
    /// failure can't add the phone twice. Default: a fresh one each run.
    #[arg(long)]
    pub idempotency_key: Option<String>,
}

#[derive(Args, Debug)]
pub struct UpdateNumberArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// Forwarding number id (from `rh groups get`).
    pub number: String,
    /// A new phone number.
    #[arg(long)]
    pub phone: Option<String>,
    /// A new label; "" removes it.
    #[arg(long)]
    pub label: Option<String>,
    /// Move it to this call-flow step.
    #[arg(long)]
    pub step: Option<i64>,
    /// Make a new step at --step for it; that step and the ones after it
    /// move down one.
    #[arg(long, requires = "step")]
    pub new_step: bool,
    /// When it rings: always, weekdays, after_hours or custom.
    #[arg(long)]
    pub schedule: Option<String>,
    /// For a custom schedule: the days, e.g. mon-fri or sat,sun (default every day).
    #[arg(long, requires = "schedule")]
    pub days: Option<String>,
    /// For a custom schedule: from this time, HH:MM in the group's timezone (default 00:00).
    #[arg(long, requires = "schedule")]
    pub from: Option<String>,
    /// For a custom schedule: until this time, HH:MM (default 24:00).
    #[arg(long, requires = "schedule")]
    pub to: Option<String>,
    /// Have the server check the change without saving it.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct RemoveNumberArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// Forwarding number id.
    pub number: String,
    /// Have the server check the removal without saving it.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct MoveNumberArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// Forwarding number id.
    pub number: String,
    /// up or down.
    #[arg(value_parser = ["up", "down"])]
    pub direction: String,
    /// Have the server check the move without saving it.
    #[arg(long)]
    pub dry_run: bool,
    /// Send this Idempotency-Key (see `rh numbers add --help`).
    #[arg(long)]
    pub idempotency_key: Option<String>,
}

#[derive(Subcommand, Debug)]
pub enum GroupsCommand {
    /// List the account's ring groups.
    List,
    /// One ring group's settings, numbers and warnings.
    Get {
        /// Ring group: its id (from `rh groups list`), or its name when no other group has that name.
        group: String,
    },
    /// Change a ring group's settings.
    Update(UpdateArgs),
    /// Start a ring group on a number from `rh available-numbers`. Prints the
    /// Stripe Checkout page for its yearly subscription; it appears once paid.
    Create(CreateArgs),
    /// Delete a ring group. Prints the link to confirm it on the site, which
    /// shows the refund. Take the number out of any call box or call
    /// forwarding first: once deleted it answers no calls for 30 days, then is
    /// released for good.
    Delete(PauseArgs),
    /// Stop a ring group taking calls: callers are turned away until it's resumed.
    Pause(PauseArgs),
    /// Let a paused ring group take calls again.
    Resume(PauseArgs),
}

#[derive(Args, Debug)]
pub struct AvailableNumbersArgs {
    /// Three-digit area code, e.g. 510.
    pub area_code: String,
    /// Only numbers containing these digits or letters (keypad letters match).
    #[arg(long)]
    pub contains: Option<String>,
}

#[derive(Args, Debug)]
pub struct CreateArgs {
    /// The number to buy, e.g. +15105550123.
    pub phone_number: String,
    /// The ring group's name.
    #[arg(long)]
    pub name: String,
    /// Have the server check it without opening a Checkout page.
    #[arg(long)]
    pub dry_run: bool,
    /// Where the number will be used, optional: printed with it on the
    /// group's invoices, the first one included.
    #[command(flatten)]
    pub service_address: ServiceAddressArgs,
}

#[derive(Args, Debug)]
pub struct PauseArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// Have the server check it without saving it.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct UpdateArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    #[arg(long)]
    pub name: Option<String>,
    /// Hang up on calls a voicemail answers (true or false).
    #[arg(long)]
    pub voicemail_guard: Option<bool>,
    /// Show the caller's number on forwarded calls instead of the group's
    /// (true or false). A withheld caller still shows the group's.
    #[arg(long)]
    pub show_caller_number: Option<bool>,
    /// Let only the group's own phones call into its conferences (true or
    /// false). Does nothing without a conference step.
    #[arg(long)]
    pub conference_members_only: Option<bool>,
    /// Let the group's conferences go on until the last person hangs up, not
    /// until the first caller does (true or false). Does nothing without a
    /// conference step.
    #[arg(long)]
    pub conference_until_last: Option<bool>,
    /// IANA timezone, e.g. America/Los_Angeles.
    #[arg(long)]
    pub timezone: Option<String>,
    /// Have the server check the change without saving it.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct CheckArgs {
    /// Call-flow file ('-' reads stdin).
    pub file: String,
}

#[derive(Args, Debug)]
pub struct NowArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
}

#[derive(Args, Debug)]
pub struct ExportArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// Write to this file instead of stdout.
    #[arg(short, long)]
    pub out: Option<PathBuf>,
}

#[derive(Args, Debug)]
pub struct ApplyArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// Call-flow file ('-' reads stdin).
    #[arg(short, long)]
    pub file: String,
    /// Show the change and have the server check it, without saving it.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct SnoozeArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// Forwarding number id (from `rh groups get`); without it the whole group is snoozed.
    #[arg(long)]
    pub number: Option<String>,
    /// 24h, 7d or 14d; or off to stop snoozing.
    #[arg(short, long, default_value = "24h")]
    pub duration: String,
    /// Have the server check the snooze without saving it.
    #[arg(long)]
    pub dry_run: bool,
}

/// Commands that only touch this machine, so no operation in the server's
/// list names them.
pub const LOCAL_COMMANDS: &[&str] = &["logout", "profiles", "check"];

#[derive(Subcommand, Debug)]
pub enum MinutesCommand {
    /// A Checkout page for one pack. Nothing is charged until you pay there.
    Buy {
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Args, Debug)]
pub struct AutoReloadArgs {
    #[arg(value_parser = ["on", "off"])]
    pub state: String,
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct PageArgs {
    /// How many (1 to 200, default 50).
    #[arg(long)]
    pub limit: Option<i64>,
    /// Start after this point (printed at the end of the previous page).
    #[arg(long)]
    pub cursor: Option<String>,
}

#[derive(Args, Debug)]
pub struct CallsArgs {
    /// Only this ring group's calls: its id, or its name when no other group has that name.
    #[arg(long)]
    pub group: Option<String>,
    #[command(flatten)]
    pub page: PageArgs,
}

#[derive(Subcommand, Debug)]
pub enum WebhooksCommand {
    /// The account's webhooks and how each last delivered.
    List,
    /// Add a webhook; prints its signing secret, this once.
    Add(AddWebhookArgs),
    /// Send a webhook a ping (within a few minutes; `rh webhooks list` then
    /// shows how it went).
    Test(WebhookIdArgs),
    /// Give a webhook a new signing secret, printed this once. The old one
    /// also signs for 24 hours, so the receiver can switch over.
    Rotate(RotateWebhookArgs),
    /// Remove a webhook and what was waiting to be sent to it.
    Remove(WebhookIdArgs),
}

#[derive(Args, Debug)]
pub struct AddWebhookArgs {
    /// The https:// address to POST events to.
    pub url: String,
    /// An event to send; repeat for more: call.completed, minutes.low.
    #[arg(long = "event", required = true)]
    pub events: Vec<String>,
    #[arg(long)]
    pub dry_run: bool,
    /// Send this Idempotency-Key, so re-running the command after an unclear
    /// failure can't add the webhook twice. Default: a fresh one each run.
    #[arg(long)]
    pub idempotency_key: Option<String>,
}

#[derive(Args, Debug)]
pub struct WebhookIdArgs {
    /// Webhook id (from `rh webhooks list`).
    pub webhook: String,
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct RotateWebhookArgs {
    /// Webhook id (from `rh webhooks list`).
    pub webhook: String,
    #[arg(long)]
    pub dry_run: bool,
    /// Send this Idempotency-Key, so re-running the command after an unclear
    /// failure can't rotate twice (and retire the secret the receiver has).
    /// Default: a fresh one each run.
    #[arg(long)]
    pub idempotency_key: Option<String>,
}

#[derive(Subcommand, Debug)]
pub enum CodesCommand {
    /// A ring group's gate codes, by step, and whether each works now. PINs
    /// aren't shown (`rh export` shows them in the flow text).
    List {
        /// Ring group: its id, or its name when no other group has that name.
        group: String,
    },
    /// Add a gate code to a keypad step. Its PIN is printed.
    Add(AddCodeArgs),
    /// Change a gate code: what you give replaces what it had (its name and
    /// PIN stay unless given). Moving a step's last code takes the step away.
    Update(UpdateCodeArgs),
    /// Remove a gate code.
    Remove(RemoveCodeArgs),
    /// Keypad entries, newest first.
    Log {
        /// Ring group: its id, or its name when no other group has that name.
        group: String,
        /// How many (1 to 100, default 20).
        #[arg(long)]
        limit: Option<i64>,
    },
}

#[derive(Args, Debug)]
pub struct AddCodeArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// The keypad step (1 to 10): one with codes, or one with nothing yet,
    /// which the code makes a keypad step. A step with phones can't take one.
    #[arg(long)]
    pub step: u32,
    /// Make a new step at --step for it; that step and the ones after it
    /// move down one.
    #[arg(long)]
    pub new_step: bool,
    /// 4 to 8 digits, not already one of the group's. Without it the server picks 6.
    #[arg(long)]
    pub pin: Option<String>,
    /// Who or what it's for.
    #[arg(long)]
    pub label: Option<String>,
    /// Works from now for this long, e.g. 2h, 30m, 7d.
    #[arg(long = "for", id = "for_", conflicts_with = "until")]
    pub for_: Option<String>,
    /// Works until this time (RFC 3339, e.g. 2026-11-20T18:00:00Z).
    #[arg(long)]
    pub until: Option<String>,
    /// Stops working after this many entries.
    #[arg(long)]
    pub max_uses: Option<i32>,
    /// When it works, as a phone's hours: always, weekdays, after_hours or
    /// custom (default always).
    #[arg(long)]
    pub schedule: Option<String>,
    /// For a custom schedule: the days, e.g. mon-fri or sat,sun (default every day).
    #[arg(long, requires = "schedule")]
    pub days: Option<String>,
    /// For a custom schedule: from this time, HH:MM in the group's timezone (default 00:00).
    #[arg(long, requires = "schedule")]
    pub from: Option<String>,
    /// For a custom schedule: until this time, HH:MM (default 24:00).
    #[arg(long, requires = "schedule")]
    pub to: Option<String>,
    /// Have the server check it without saving it.
    #[arg(long)]
    pub dry_run: bool,
    /// Makes running this command again safe: the server adds one code per key.
    #[arg(long)]
    pub idempotency_key: Option<String>,
}

#[derive(Args, Debug)]
pub struct UpdateCodeArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// Gate code id (from `rh codes list`).
    pub code: String,
    /// The keypad step it's in, or moves to.
    #[arg(long)]
    pub step: u32,
    /// Make a new step at --step for it.
    #[arg(long)]
    pub new_step: bool,
    /// A new PIN, 4 to 8 digits (default: keep it).
    #[arg(long)]
    pub pin: Option<String>,
    /// A new name (default: keep it).
    #[arg(long)]
    pub label: Option<String>,
    /// Works from now for this long, e.g. 2h, 30m, 7d (default: no expiry).
    #[arg(long = "for", id = "for_", conflicts_with = "until")]
    pub for_: Option<String>,
    /// Works until this time (RFC 3339).
    #[arg(long)]
    pub until: Option<String>,
    /// Stops working after this many entries (default: no limit).
    #[arg(long)]
    pub max_uses: Option<i32>,
    /// When it works: always, weekdays, after_hours or custom (default always).
    #[arg(long)]
    pub schedule: Option<String>,
    /// For a custom schedule: the days, e.g. mon-fri or sat,sun.
    #[arg(long, requires = "schedule")]
    pub days: Option<String>,
    /// For a custom schedule: from this time, HH:MM.
    #[arg(long, requires = "schedule")]
    pub from: Option<String>,
    /// For a custom schedule: until this time, HH:MM.
    #[arg(long, requires = "schedule")]
    pub to: Option<String>,
    /// Have the server check it without saving it.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Subcommand, Debug)]
pub enum CalendarCommand {
    /// A ring group's calendars (never their addresses), and how a call
    /// reads the events of the next 7 days.
    List {
        /// Ring group: its id, or its name when no other group has that name.
        group: String,
    },
    /// Fetch a calendar's address and show how a call would read its
    /// events. Nothing is saved.
    Preview(PreviewCalendarArgs),
    /// Add a calendar. The server fetches it first and refuses an address
    /// that gives no calendar.
    Add(AddCalendarArgs),
    /// Fetch a calendar again now (the server does every 30 minutes).
    Sync(CalendarIdArgs),
    /// Set an Airbnb calendar's check-in and check-out times (its guests'
    /// codes work from check-in to check-out). It syncs again.
    Update(UpdateCalendarArgs),
    /// Remove a calendar and its events.
    Remove(CalendarIdArgs),
}

#[derive(Args, Debug)]
pub struct PreviewCalendarArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// The calendar's iCal address (https:// or webcal://), or - to read it
    /// from stdin, which keeps a secret address out of shell history.
    pub url: String,
    #[command(flatten)]
    pub stays: StayArgs,
}

/// An Airbnb calendar: each booking gives a guest gate code (the guest
/// phone's last 4 digits) from check-in to check-out.
#[derive(Args, Debug)]
pub struct StayArgs {
    /// Read it as an Airbnb hosting calendar.
    #[arg(long)]
    pub airbnb: bool,
    /// With --airbnb: check-in time, HH:MM in the group's timezone (default 15:00).
    #[arg(long, requires = "airbnb")]
    pub check_in: Option<String>,
    /// With --airbnb: check-out time, HH:MM (default 11:00).
    #[arg(long, requires = "airbnb")]
    pub check_out: Option<String>,
}

#[derive(Args, Debug)]
#[command(group(
    clap::ArgGroup::new("times")
        .required(true)
        .multiple(true)
        .args(["check_in", "check_out"])
))]
pub struct UpdateCalendarArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// Calendar id (from `rh calendar list`).
    pub calendar: String,
    /// Check-in time, HH:MM in the group's timezone (default: as it is).
    #[arg(long)]
    pub check_in: Option<String>,
    /// Check-out time, HH:MM (default: as it is).
    #[arg(long)]
    pub check_out: Option<String>,
    /// Have the server fetch and read it at the new times without saving.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct AddCalendarArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// The calendar's iCal address (https:// or webcal://), or - to read it
    /// from stdin, which keeps a secret address out of shell history.
    pub url: String,
    /// What to call it (default: the calendar's own name).
    #[arg(long)]
    pub name: Option<String>,
    #[command(flatten)]
    pub stays: StayArgs,
    /// Have the server fetch and check it without saving it.
    #[arg(long)]
    pub dry_run: bool,
    /// Makes running this command again safe: the server adds one calendar per key.
    #[arg(long)]
    pub idempotency_key: Option<String>,
}

#[derive(Args, Debug)]
pub struct CalendarIdArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// Calendar id (from `rh calendar list`).
    pub calendar: String,
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Subcommand, Debug)]
pub enum StepsCommand {
    /// Move a whole step up or down the call flow: its phones or codes and
    /// its settings go with it.
    Move(MoveStepArgs),
    /// Change how one step rings: its dialing mode, its ring time or both.
    /// Its phones stay in it.
    Set(SetStepArgs),
}

#[derive(Args, Debug)]
pub struct SetStepArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// The step's number.
    pub step: u32,
    /// simultaneous (all the step's phones at once), sequential (one after
    /// another, in their order) or conference.
    #[arg(long, value_parser = ["simultaneous", "sequential", "conference"])]
    pub mode: Option<String>,
    /// Seconds the step rings before the next step (5 to 120); in a
    /// sequential step, seconds each phone rings.
    #[arg(long)]
    pub timeout: Option<u32>,
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct MoveStepArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// The step's number.
    pub step: u32,
    /// up or down.
    #[arg(value_parser = ["up", "down"])]
    pub direction: String,
    #[arg(long)]
    pub dry_run: bool,
    /// Makes running this command again safe.
    #[arg(long)]
    pub idempotency_key: Option<String>,
}

#[derive(Args, Debug)]
pub struct RemoveCodeArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// Code id (from `rh codes list`).
    pub code: String,
    #[arg(long)]
    pub dry_run: bool,
}

/// A postal address, as flags. `--line1`, `--city` and `--country` are
/// required whenever an address is given.
#[derive(Args, Debug, Default)]
pub struct AddressArgs {
    /// Street address, PO box or company name.
    #[arg(long)]
    pub line1: Option<String>,
    /// Apartment, suite, unit or building.
    #[arg(long)]
    pub line2: Option<String>,
    /// City or town.
    #[arg(long)]
    pub city: Option<String>,
    /// State, province or region, e.g. CA.
    #[arg(long)]
    pub state: Option<String>,
    /// ZIP or postal code.
    #[arg(long)]
    pub postal_code: Option<String>,
    /// Two-letter country code, e.g. US.
    #[arg(long)]
    pub country: Option<String>,
}

/// A ring group's service address, as flags: an address, and optionally
/// who or what is there.
#[derive(Args, Debug, Default)]
#[command(next_help_heading = "Service address")]
pub struct ServiceAddressArgs {
    /// Who or what is at the address, printed first, like the addressee on
    /// an envelope (e.g. "Smith Auto Repair"). Never the ring group's name.
    #[arg(long)]
    pub address_name: Option<String>,
    #[command(flatten)]
    pub address: AddressArgs,
}

#[derive(Subcommand, Debug)]
pub enum InvoiceDetailsCommand {
    /// The name and address the account's invoices are billed to.
    Get,
    /// Set the name and address invoices are billed to, from the next
    /// invoice. Replaces both: a name or address left out is cleared.
    Set(SetInvoiceDetailsArgs),
    /// Clear the name and address invoices are billed to.
    Clear(DryRunArgs),
}

#[derive(Args, Debug)]
#[command(group(
    clap::ArgGroup::new("details")
        .required(true)
        .multiple(true)
        .args(["name", "line1", "line2", "city", "state", "postal_code", "country"])
))]
pub struct SetInvoiceDetailsArgs {
    /// A person's or business's name, e.g. "Acme Property Management LLC".
    #[arg(long)]
    pub name: Option<String>,
    #[command(flatten)]
    pub address: AddressArgs,
    /// Have the server check it without saving it.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct DryRunArgs {
    /// Have the server check it without saving it.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Subcommand, Debug)]
pub enum ServiceAddressCommand {
    /// A ring group's service address.
    Get {
        /// Ring group: its id, or its name when no other group has that name.
        group: String,
    },
    /// Set a ring group's service address, printed with its number on its
    /// invoices from the next one. Replaces the whole address, its name
    /// line included: what is left out is cleared.
    Set(SetServiceAddressArgs),
    /// Clear a ring group's service address: its invoices from the next one
    /// show its number alone.
    Clear(PauseArgs),
}

#[derive(Args, Debug)]
#[command(group(
    clap::ArgGroup::new("address")
        .required(true)
        .multiple(true)
        .args(["address_name", "line1", "line2", "city", "state", "postal_code", "country"])
))]
pub struct SetServiceAddressArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// Have the server check it without saving it.
    #[arg(long)]
    pub dry_run: bool,
    #[command(flatten)]
    pub address: ServiceAddressArgs,
}

#[derive(Subcommand, Debug)]
pub enum InvoicesCommand {
    /// A ring group's paid invoices, newest first.
    List {
        /// Ring group: its id, or its name when no other group has that name.
        group: String,
    },
    /// One invoice, with fresh links to its PDF and its page (they expire;
    /// run this again for new ones). -o saves the PDF.
    Get(GetInvoiceArgs),
}

#[derive(Args, Debug)]
pub struct GetInvoiceArgs {
    /// Ring group: its id, or its name when no other group has that name.
    pub group: String,
    /// Invoice id (in_…, from `rh invoices list`).
    pub invoice: String,
    /// Save the PDF to this file.
    #[arg(short, long)]
    pub out: Option<PathBuf>,
}
