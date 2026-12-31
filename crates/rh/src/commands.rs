//! What each `rh` command does.
//!
//! Every command that acts on the account is one `/api/v1` request (two for
//! `apply`, which reads the current flow to show the change). Requests are
//! checked here first with the same `rh_api` checks the server runs, so a
//! mistake is caught before anything is sent; the server checks again, and
//! has the last word.

use crate::args::{
    ActivityArgs, AddNumberArgs, AddWebhookArgs, ApplyArgs, AutoReloadArgs, AvailableNumbersArgs,
    CallsArgs, CheckArgs, Command, CreateArgs, ExportArgs, GroupsCommand, KeysCommand, LoginArgs,
    MinutesCommand, MoveNumberArgs, NowArgs, NumbersCommand, PageArgs, PauseArgs, RemoveNumberArgs,
    RevokeKeyArgs, RevokeSessionArgs, RotateWebhookArgs, SessionsCommand, SnoozeArgs, UpdateArgs,
    UpdateNumberArgs, WebhookIdArgs, WebhooksCommand,
};
use crate::args::{
    AddCalendarArgs, AddCodeArgs, CalendarCommand, CalendarIdArgs, CodesCommand, MoveStepArgs,
    PreviewCalendarArgs, RemoveCodeArgs, SetStepArgs, StayArgs, StepsCommand, UpdateCalendarArgs,
    UpdateCodeArgs,
};
use crate::args::{
    AddressArgs, DryRunArgs, GetInvoiceArgs, InvoiceDetailsCommand, InvoicesCommand,
    ServiceAddressArgs, ServiceAddressCommand, SetInvoiceDetailsArgs, SetServiceAddressArgs,
};
use crate::client::Client;
use crate::config::{self, Target};
use crate::{diff, Cli, Exit, Failure, Io, Outcome};
use reqwest::Method;
use rh_api::dsl::CallFlow;
use rh_api::lookup;
use rh_api::v1::{self, Check, FieldError};
use serde::Serialize;

pub async fn dispatch(cli: Cli, io: &mut Io<'_>) -> Outcome {
    let json = cli.json;
    if let Command::Check(args) = &cli.command {
        return check(args, json, io);
    }
    let cfg = config::load(io)?;
    let target = config::resolve(&cfg, cli.profile.as_deref(), cli.base_url.as_deref(), io);
    match cli.command {
        Command::Check(_) => unreachable!("handled above"),
        Command::Login(args) => login(cfg, args, &target, json, io).await,
        Command::Logout => logout(cfg, &target, io),
        Command::Profiles => profiles(&cfg, &target, json, io),
        Command::Whoami => {
            let me: v1::Me = client(&target)?.get("/me").await?;
            show(io, json, &me, |me| {
                format!(
                    "{}\nUser id:  {}\nAPI key:  {} (scopes: {})\nReaches:  {}\n",
                    me.email,
                    me.user_id,
                    me.api_key.name,
                    me.api_key.scopes,
                    reach(&me.api_key.ring_group_ids)
                )
            })
        }
        Command::Balance => {
            let b: v1::Balance = client(&target)?.get("/balance").await?;
            show(io, json, &b, |b| {
                format!(
                    "Bought minutes left: {}\nAuto-reload:         {}\n",
                    b.minute_pool,
                    on_off(b.auto_reload_enabled)
                )
            })
        }
        Command::Minutes(MinutesCommand::Buy { dry_run }) => {
            let c: v1::MinutePackCheckout = client(&target)?
                .send_json(
                    Method::POST,
                    "/minute-packs",
                    &serde_json::json!({}),
                    dry_run,
                )
                .await?;
            show(io, json, &c, |c| {
                let pack = format!(
                    "{} minutes for ${}.{:02}",
                    c.minutes,
                    c.price_cents / 100,
                    c.price_cents % 100
                );
                match &c.checkout_url {
                    Some(url) => {
                        format!("Pay for {pack} here; the minutes arrive when it's paid:\n{url}\n")
                    }
                    None => format!("Dry run: the server would open a Checkout page for {pack}.\n"),
                }
            })
        }
        Command::AutoReload(args) => auto_reload(args, &target, json, io).await,
        Command::Card => {
            let c: v1::CardLink = client(&target)?
                .send_json(Method::POST, "/card", &serde_json::json!({}), false)
                .await?;
            show(io, json, &c, |c| {
                format!(
                    "Add or change the card here (it asks for two-step verification):\n{}\n",
                    c.card_url
                )
            })
        }
        Command::Groups(GroupsCommand::List) => {
            let list: v1::RingGroupList = client(&target)?.get("/ring-groups").await?;
            show(io, json, &list, group_table)
        }
        Command::Groups(GroupsCommand::Get { group }) => {
            let rg: v1::RingGroup = client(&target)?
                .get(&format!(
                    "/ring-groups/{}",
                    group_id(&target, &group).await?
                ))
                .await?;
            show(io, json, &rg, group_detail)
        }
        Command::Groups(GroupsCommand::Update(args)) => update(args, &target, json, io).await,
        Command::AvailableNumbers(args) => available_numbers(args, &target, json, io).await,
        Command::Groups(GroupsCommand::Create(args)) => create(args, &target, json, io).await,
        Command::Groups(GroupsCommand::Delete(args)) => delete_group(args, &target, json, io).await,
        Command::Groups(GroupsCommand::Pause(args)) => pause(args, false, &target, json, io).await,
        Command::Groups(GroupsCommand::Resume(args)) => pause(args, true, &target, json, io).await,
        Command::Now(args) => now(args, &target, json, io).await,
        Command::Export(args) => export(args, &target, json, io).await,
        Command::Apply(args) => apply(args, &target, json, io).await,
        Command::Snooze(args) => snooze(args, &target, json, io).await,
        Command::Calls(args) => calls(args, &target, json, io).await,
        Command::Ledger(args) => ledger(args, &target, json, io).await,
        Command::Numbers(NumbersCommand::Add(args)) => add_number(args, &target, json, io).await,
        Command::Numbers(NumbersCommand::Update(args)) => {
            update_number(args, &target, json, io).await
        }
        Command::Numbers(NumbersCommand::Remove(args)) => {
            remove_number(args, &target, json, io).await
        }
        Command::Numbers(NumbersCommand::Move(args)) => move_number(args, &target, json, io).await,
        Command::Codes(CodesCommand::List { group }) => list_codes(&group, &target, json, io).await,
        Command::Codes(CodesCommand::Add(args)) => add_code(args, &target, json, io).await,
        Command::Codes(CodesCommand::Update(args)) => update_code(args, &target, json, io).await,
        Command::Steps(StepsCommand::Move(args)) => move_step(args, &target, json, io).await,
        Command::Steps(StepsCommand::Set(args)) => set_step(args, &target, json, io).await,
        Command::Codes(CodesCommand::Remove(args)) => remove_code(args, &target, json, io).await,
        Command::Codes(CodesCommand::Log { group, limit }) => {
            entry_log(&group, limit, &target, json, io).await
        }
        Command::Calendar(CalendarCommand::List { group }) => {
            list_calendars(&group, &target, json, io).await
        }
        Command::Calendar(CalendarCommand::Preview(args)) => {
            preview_calendar(args, &target, json, io).await
        }
        Command::Calendar(CalendarCommand::Add(args)) => {
            add_calendar(args, &target, json, io).await
        }
        Command::Calendar(CalendarCommand::Sync(args)) => {
            sync_calendar(args, &target, json, io).await
        }
        Command::Calendar(CalendarCommand::Update(args)) => {
            update_calendar(args, &target, json, io).await
        }
        Command::Calendar(CalendarCommand::Remove(args)) => {
            remove_calendar(args, &target, json, io).await
        }
        Command::Sessions(SessionsCommand::List) => list_sessions(&target, json, io).await,
        Command::Sessions(SessionsCommand::Revoke(args)) => {
            revoke_sessions(args, &target, json, io).await
        }
        Command::Keys(KeysCommand::List) => list_keys(&target, json, io).await,
        Command::Keys(KeysCommand::Revoke(args)) => revoke_key(args, &target, json, io).await,
        Command::Activity(args) => activity(args, &target, json, io).await,
        Command::InvoiceDetails(InvoiceDetailsCommand::Get) => {
            let d: v1::InvoiceDetails = client(&target)?.get("/invoice-details").await?;
            show(io, json, &d, |d| bill_to(&d.name, &d.address))
        }
        Command::InvoiceDetails(InvoiceDetailsCommand::Set(args)) => {
            set_invoice_details(args, &target, json, io).await
        }
        Command::InvoiceDetails(InvoiceDetailsCommand::Clear(args)) => {
            put_invoice_details(v1::InvoiceDetails::default(), args, &target, json, io).await
        }
        Command::ServiceAddress(ServiceAddressCommand::Get { group }) => {
            let path = format!(
                "/ring-groups/{}/service-address",
                group_id(&target, &group).await?
            );
            let a: v1::ServiceAddress = client(&target)?.get(&path).await?;
            show(io, json, &a, |a| service_address_line(&a.address))
        }
        Command::ServiceAddress(ServiceAddressCommand::Set(args)) => {
            set_service_address(args, &target, json, io).await
        }
        Command::ServiceAddress(ServiceAddressCommand::Clear(args)) => {
            put_service_address(&args.group, None, args.dry_run, &target, json, io).await
        }
        Command::Invoices(InvoicesCommand::List { group }) => {
            list_invoices(&group, &target, json, io).await
        }
        Command::Invoices(InvoicesCommand::Get(args)) => get_invoice(args, &target, json, io).await,
        Command::Webhooks(WebhooksCommand::List) => list_webhooks(&target, json, io).await,
        Command::Webhooks(WebhooksCommand::Add(args)) => add_webhook(args, &target, json, io).await,
        Command::Webhooks(WebhooksCommand::Test(args)) => {
            test_webhook(args, &target, json, io).await
        }
        Command::Webhooks(WebhooksCommand::Rotate(args)) => {
            rotate_webhook(args, &target, json, io).await
        }
        Command::Webhooks(WebhooksCommand::Remove(args)) => {
            remove_webhook(args, &target, json, io).await
        }
    }
}

// ─── Webhooks ───────────────────────────────────────────────────────────────

fn describe_webhook(w: &v1::Webhook) -> String {
    let last = match (w.last_attempt_at, w.last_status, &w.last_error) {
        (None, _, _) => "not sent to yet".to_string(),
        (Some(at), Some(s), None) => {
            format!("last sent {}: HTTP {s}", at.format("%Y-%m-%d %H:%M UTC"))
        }
        (Some(at), _, Some(e)) => format!(
            "last sent {}: failed ({e})",
            at.format("%Y-%m-%d %H:%M UTC")
        ),
        (Some(at), None, None) => format!("last sent {}", at.format("%Y-%m-%d %H:%M UTC")),
    };
    let previous = match w.previous_secret_expires_at {
        Some(until) if until > chrono::Utc::now() => format!(
            "  (the old secret also signs until {})",
            until.format("%Y-%m-%d %H:%M UTC")
        ),
        _ => String::new(),
    };
    format!(
        "{}  {}  [{}]  {last}{previous}",
        w.id,
        w.url,
        w.events.join(", ")
    )
}

async fn list_webhooks(target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let list: v1::Webhooks = client(target)?.get("/webhooks").await?;
    show(io, json, &list, |l| {
        if l.webhooks.is_empty() {
            return "No webhooks.\n".to_string();
        }
        l.webhooks
            .iter()
            .map(|w| format!("{}\n", describe_webhook(w)))
            .collect()
    })
}

async fn add_webhook(
    args: AddWebhookArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let req = v1::CreateWebhook {
        url: args.url,
        events: args.events,
    };
    req.check().map_err(refused)?;
    let made: v1::WebhookCreated = client(target)?
        .send_json_once(
            Method::POST,
            "/webhooks",
            &req,
            args.dry_run,
            &idempotency_key(args.idempotency_key),
        )
        .await?;
    show(io, json, &made, |m| {
        match &m.secret {
        None => format!(
            "Dry run: the server accepted {}. Nothing was saved.\n",
            m.webhook.url
        ),
        Some(secret) => format!(
            "Added {}. Its id is {}.\nSigning secret (shown this once; check RingHuddle-Signature with it):\n{secret}\n",
            m.webhook.url, m.webhook.id
        ),
    }
    })
}

async fn rotate_webhook(
    args: RotateWebhookArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let path = format!("/webhooks/{}/rotate-secret", segment(&args.webhook)?);
    let done: v1::WebhookSecretRotated = client(target)?
        .send_json_once(
            Method::POST,
            &path,
            &serde_json::json!({}),
            args.dry_run,
            &idempotency_key(args.idempotency_key),
        )
        .await?;
    show(io, json, &done, |d| {
        match (&d.secret, d.previous_secret_expires_at) {
        (Some(secret), Some(until)) => format!(
            "New signing secret for {} (shown this once):\n{secret}\nThe old one also signs until {}; switch the receiver to the new one before then.\n",
            d.webhook_id,
            until.format("%Y-%m-%d %H:%M UTC")
        ),
        _ => "Dry run: the webhook exists. Its secret is unchanged.\n".to_string(),
    }
    })
}

async fn test_webhook(
    args: WebhookIdArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let path = format!("/webhooks/{}/test", segment(&args.webhook)?);
    let done: v1::WebhookTestQueued = client(target)?
        .send_json(Method::POST, &path, &serde_json::json!({}), args.dry_run)
        .await?;
    show(io, json, &done, |d| {
        if d.dry_run {
            "Dry run: the webhook exists. Nothing was sent.\n".to_string()
        } else {
            format!(
                "A ping is on its way to {}; `rh webhooks list` shows how it went.\n",
                d.webhook_id
            )
        }
    })
}

async fn remove_webhook(
    args: WebhookIdArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let path = format!("/webhooks/{}", segment(&args.webhook)?);
    let done: v1::WebhookRemoved = client(target)?.delete(&path, args.dry_run).await?;
    show(io, json, &done, |d| {
        if d.dry_run {
            "Dry run: the server would remove it. Nothing was changed.\n".to_string()
        } else {
            format!("Removed {}.\n", d.webhook_id)
        }
    })
}

// ─── Invoices ───────────────────────────────────────────────────────────────

/// The address the flags give, or `None` when none of them is given.
fn address(a: AddressArgs, name: Option<String>) -> Option<v1::PostalAddress> {
    let given = name.is_some()
        || [
            &a.line1,
            &a.line2,
            &a.city,
            &a.state,
            &a.postal_code,
            &a.country,
        ]
        .iter()
        .any(|f| f.is_some());
    given.then(|| v1::PostalAddress {
        name,
        line1: a.line1.unwrap_or_default(),
        line2: a.line2,
        city: a.city.unwrap_or_default(),
        state: a.state,
        postal_code: a.postal_code,
        country: a.country.unwrap_or_default(),
    })
}

fn service_address(a: ServiceAddressArgs) -> Option<v1::PostalAddress> {
    address(a.address, a.address_name)
}

/// An address given as flags that are all blank would clear it: that is
/// `clear`, said on purpose, not a `set` with empty values.
fn not_blank(a: Option<v1::PostalAddress>, clear: &str) -> Outcome<Option<v1::PostalAddress>> {
    match a {
        Some(a) if a.is_blank() => Err(Failure::new(
            Exit::Usage,
            "nothing_to_change",
            format!("Every address field given is empty. To remove the address, use `{clear}`."),
        )),
        a => Ok(a),
    }
}

fn bill_to(name: &Option<String>, address: &Option<v1::PostalAddress>) -> String {
    format!(
        "Name:    {}\nAddress: {}\n",
        name.as_deref().unwrap_or("(none)"),
        address
            .as_ref()
            .map(v1::PostalAddress::one_line)
            .unwrap_or_else(|| "(none)".into())
    )
}

fn service_address_line(a: &Option<v1::PostalAddress>) -> String {
    match a {
        Some(a) => format!("Service address: {}\n", a.one_line()),
        None => "No service address: its invoices show its number alone.\n".into(),
    }
}

async fn set_invoice_details(
    args: SetInvoiceDetailsArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let req = v1::InvoiceDetails {
        address: not_blank(address(args.address, None), "rh invoice-details clear")?,
        name: args.name,
    };
    if req.address.is_none() && req.name.as_deref().is_some_and(|n| n.trim().is_empty()) {
        return Err(Failure::new(
            Exit::Usage,
            "nothing_to_change",
            "The name given is empty. To remove the name and address, use \
             `rh invoice-details clear`.",
        ));
    }
    put_invoice_details(
        req,
        DryRunArgs {
            dry_run: args.dry_run,
        },
        target,
        json,
        io,
    )
    .await
}

async fn put_invoice_details(
    req: v1::InvoiceDetails,
    args: DryRunArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    req.check().map_err(refused)?;
    let saved: v1::InvoiceDetailsSaved = client(target)?
        .send_json(Method::PUT, "/invoice-details", &req, args.dry_run)
        .await?;
    show(io, json, &saved, |s| {
        let head = if s.dry_run {
            "Dry run: the server accepted it. Nothing was saved. It would bill invoices to:"
        } else {
            "Saved. Invoices from the next one are billed to:"
        };
        format!("{head}\n{}", bill_to(&s.name, &s.address))
    })
}

async fn set_service_address(
    args: SetServiceAddressArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let a = not_blank(
        service_address(args.address),
        "rh service-address clear <group>",
    )?;
    put_service_address(&args.group, a, args.dry_run, target, json, io).await
}

async fn put_service_address(
    group: &str,
    address: Option<v1::PostalAddress>,
    dry_run: bool,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let req = v1::ServiceAddress { address };
    req.check().map_err(refused)?;
    let path = format!(
        "/ring-groups/{}/service-address",
        group_id(target, group).await?
    );
    let saved: v1::ServiceAddressSaved = client(target)?
        .send_json(Method::PUT, &path, &req, dry_run)
        .await?;
    show(io, json, &saved, |s| {
        let head = if s.dry_run {
            "Dry run: the server accepted it. Nothing was saved.\n".to_string()
        } else {
            format!(
                "Saved for {}; its invoices show it from the next one.\n",
                s.ring_group_id
            )
        };
        head + &service_address_line(&s.address)
    })
}

/// An amount in cents, as `$35.00` in dollars and `35.00 EUR` otherwise.
fn money(cents: i64, currency: &str) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let (whole, part) = (cents.abs() / 100, cents.abs() % 100);
    if currency.eq_ignore_ascii_case("usd") {
        format!("{sign}${whole}.{part:02}")
    } else {
        format!("{sign}{whole}.{part:02} {}", currency.to_ascii_uppercase())
    }
}

fn invoice_line(i: &v1::Invoice) -> String {
    format!(
        "{}  {}  {}  {}",
        i.date.get(..10).unwrap_or(&i.date),
        money(i.amount_paid_cents, &i.currency),
        i.number.as_deref().unwrap_or("(no number)"),
        i.id
    )
}

async fn list_invoices(group: &str, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let path = format!("/ring-groups/{}/invoices", group_id(target, group).await?);
    let list: v1::Invoices = client(target)?.get(&path).await?;
    show(io, json, &list, |l| {
        if l.invoices.is_empty() {
            return "No paid invoices for this ring group yet.\n".into();
        }
        let mut out: String = l.invoices.iter().map(|i| invoice_line(i) + "\n").collect();
        out.push_str(&format!(
            "The PDF: rh invoices get {} <id> -o invoice.pdf\n",
            l.ring_group_id
        ));
        out
    })
}

async fn get_invoice(
    args: GetInvoiceArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let path = format!(
        "/ring-groups/{}/invoices/{}",
        group_id(target, &args.group).await?,
        segment(args.invoice.trim())?
    );
    let api = client(target)?;
    let got: v1::InvoiceDownload = api.get(&path).await?;
    let Some(out) = &args.out else {
        return show(io, json, &got, |d| {
            let mut text = format!("{}\nPDF:  {}\n", invoice_line(&d.invoice), d.pdf_url);
            if let Some(page) = &d.page_url {
                text.push_str(&format!("Page: {page}\n"));
            }
            text + "The links stop working after a while: run this again for fresh ones.\n"
        });
    };
    if got.pdf_url.is_empty() {
        return Err(Failure::new(
            Exit::Failed,
            "bad_reply",
            format!("Stripe has no PDF for {} yet.", got.invoice.id),
        ));
    }
    let pdf = api.download(&got.pdf_url).await?;
    if !pdf.starts_with(b"%PDF-") {
        return Err(Failure::new(
            Exit::Failed,
            "bad_reply",
            format!(
                "{} isn't a PDF. Run the command again for a fresh link.",
                got.pdf_url
            ),
        ));
    }
    std::fs::write(out, &pdf).map_err(|e| {
        Failure::new(
            Exit::Failed,
            "file_error",
            format!("Can't write {}: {e}", out.display()),
        )
    })?;
    let msg = format!(
        "Saved invoice {} to {}.\n",
        got.invoice.number.as_deref().unwrap_or(&got.invoice.id),
        out.display()
    );
    show(io, json, &got, |_| msg)
}

// ─── Output ─────────────────────────────────────────────────────────────────

fn write_out(io: &mut Io<'_>, text: &str) -> Outcome {
    io.out
        .write_all(text.as_bytes())
        .and_then(|()| io.out.flush())
        .map_err(|e| {
            Failure::new(
                Exit::Failed,
                "file_error",
                format!("Can't write output: {e}"),
            )
        })
}

/// Prints `value` as JSON, or as `human` renders it.
fn show<T: Serialize>(
    io: &mut Io<'_>,
    json: bool,
    value: &T,
    human: impl FnOnce(&T) -> String,
) -> Outcome {
    let text = if json {
        serde_json::to_string_pretty(value).expect("reply types serialize") + "\n"
    } else {
        human(value)
    };
    write_out(io, &text)
}

fn on_off(b: bool) -> &'static str {
    if b {
        "on"
    } else {
        "off"
    }
}

fn group_table(list: &v1::RingGroupList) -> String {
    if list.ring_groups.is_empty() {
        return "No ring groups yet. Start one on the site.\n".into();
    }
    let mut out = format!(
        "{:<36}  {:<24}  {:<12}  {}\n",
        "ID", "NAME", "NUMBER", "ACTIVE"
    );
    for g in &list.ring_groups {
        out += &format!(
            "{:<36}  {:<24}  {:<12}  {}\n",
            g.id,
            g.name,
            g.phone_number,
            if g.is_active { "yes" } else { "paused" }
        );
    }
    out
}

fn group_detail(rg: &v1::RingGroup) -> String {
    let mut out = format!(
        "{}\nId:              {}\nNumber:          {}\n\
         Active:          {}\nFirst call:      {}\nVoicemail guard: {}\nCaller ID:       {}\nTimezone:        {}\n",
        rg.name,
        rg.id,
        rg.phone_number,
        if rg.is_active { "yes" } else { "paused" },
        rg.first_call_at.map_or_else(
            || "none yet (a new number can take hours to reach every carrier)".to_string(),
            |t| t.format("%Y-%m-%d %H:%M UTC").to_string()
        ),
        on_off(rg.voicemail_guard),
        if rg.show_caller_number { "the caller's number" } else { "the group's number" },
        rg.timezone,
    );
    let has_conference = rg
        .steps
        .iter()
        .any(|s| s.mode == v1::StepDialMode::Conference);
    if has_conference || rg.conference_members_only || rg.conference_until_last {
        out += &format!(
            "Conferences:     {} can call in; ends when {} hangs up\n",
            if rg.conference_members_only {
                "only the group's phones"
            } else {
                "anyone"
            },
            if rg.conference_until_last {
                "the last person"
            } else {
                "the first caller"
            }
        );
    }
    if !rg.steps.is_empty() {
        out += "\nSteps (change one with rh steps set):\n";
    }
    for s in &rg.steps {
        out += &format!(
            "  step {}  {:<12}  {}s\n",
            s.step,
            s.mode.as_str(),
            s.timeout_seconds
        );
    }
    out += "\nForwarding numbers:\n";
    if rg.forward_numbers.is_empty() {
        out += "  (none)\n";
    }
    for n in &rg.forward_numbers {
        out += &format!(
            "  step {}  {:<12}  {:<20}  {}{}\n",
            n.tier,
            n.phone_number,
            n.label.as_deref().unwrap_or("-"),
            n.id,
            match (n.is_snoozed, n.snoozed_until) {
                (true, Some(until)) => format!("  snoozed until {until}"),
                (true, None) => "  snoozed".into(),
                _ => String::new(),
            }
        );
    }
    out += &warnings_text(rg);
    out
}

/// The group's warnings, each with what to do about it; empty when there
/// are none.
fn warnings_text(rg: &v1::RingGroup) -> String {
    if rg.warnings.is_empty() {
        return String::new();
    }
    let mut out = "\nWarnings:\n".to_string();
    for w in &rg.warnings {
        out += &format!("  ! {}\n", w.message);
        if let (v1::WARNING_VOICEMAIL_STREAK, Some(number)) =
            (w.kind.as_str(), w.forward_number_id.as_deref())
        {
            out += &format!(
                "    Snooze it: rh snooze {group} --number {number} --duration 7d\n    \
                 Remove it: rh numbers remove {group} {number}\n",
                group = rg.id
            );
        }
    }
    out
}

// ─── Shared steps ───────────────────────────────────────────────────────────

fn client(target: &Target) -> Outcome<Client> {
    let Some(key) = &target.api_key else {
        return Err(Failure::new(
            Exit::Auth,
            "not_signed_in",
            format!(
                "No API key for profile {:?}: run `rh login`, or set RH_API_KEY. \
                 Make a key on your account page.",
                target.profile
            ),
        ));
    };
    Ok(Client::new(&target.base_url, key))
}

/// An id as one path segment. Ids are UUIDs, so anything else is a typo, and
/// refusing it keeps `../` and `?` out of the request path.
fn segment(id: &str) -> Outcome<&str> {
    if !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        Ok(id)
    } else {
        Err(Failure::new(
            Exit::NotFound,
            "not_found",
            format!("{id:?} isn't an id: copy it from `rh groups list` or `rh groups get`"),
        ))
    }
}

/// The id of the ring group `arg` names: an id as it is, or a name looked up
/// in the account's list (`rh_api::lookup` has the rules and why there's no
/// prefix matching). A name that finds no group, or more than one, sends
/// nothing further: with two groups of one name, guessing would change the
/// wrong one.
async fn group_id(target: &Target, arg: &str) -> Outcome<String> {
    if lookup::is_group_id(arg.trim()) {
        return Ok(arg.trim().to_string());
    }
    let list: v1::RingGroupList = client(target)?.get("/ring-groups").await?;
    match lookup::find_group(&list.ring_groups, arg) {
        lookup::Found::One(g) => Ok(segment(&g.id)?.to_string()),
        lookup::Found::NoMatch => Err(Failure::new(
            Exit::NotFound,
            "not_found",
            format!(
                "No ring group has the id or name {:?}. `rh groups list` shows them.",
                arg.trim()
            ),
        )),
        lookup::Found::Ambiguous(matches) => {
            let mut f = Failure::new(
                Exit::Refused,
                lookup::AMBIGUOUS_NAME,
                format!(
                    "{} ring groups are named {:?}, so rh won't pick one; use its id:\n{}",
                    matches.len(),
                    arg.trim(),
                    lookup::match_lines(&matches).trim_end()
                ),
            );
            f.details
                .insert("matches".into(), lookup::match_details(&matches));
            Err(f)
        }
    }
}

fn refused(e: FieldError) -> Failure {
    let mut f = Failure::new(Exit::Refused, "validation_failed", e.message.clone());
    f.details.insert(
        "fields".into(),
        serde_json::json!([{ "field": e.field, "error": e.message }]),
    );
    f
}

fn read_flow(file: &str, io: &mut Io<'_>) -> Outcome<String> {
    let mut text = String::new();
    let read = if file == "-" {
        io.stdin.read_to_string(&mut text).map(|_| ())
    } else {
        std::fs::read_to_string(file).map(|t| text = t)
    };
    read.map_err(|e| {
        Failure::new(
            Exit::Failed,
            "file_error",
            format!("Can't read {file}: {e}"),
        )
    })?;
    Ok(text)
}

/// The checks the server would run that need no database.
fn parse_flow(text: &str) -> Outcome<CallFlow> {
    v1::ApplyCallFlow { dsl: text.into() }
        .check()
        .map_err(refused)?;
    CallFlow::from_dsl(text, 1)
        .map_err(|e| Failure::new(Exit::Refused, "dsl_parse_error", e.to_string()))
}

// ─── Commands ───────────────────────────────────────────────────────────────

fn check(args: &CheckArgs, json: bool, io: &mut Io<'_>) -> Outcome {
    let flow = parse_flow(&read_flow(&args.file, io)?)?;
    #[derive(Serialize)]
    struct Checked {
        ok: bool,
        steps: usize,
        total_numbers: usize,
        dsl: String,
    }
    let checked = Checked {
        ok: true,
        steps: flow.steps.len(),
        total_numbers: flow.total_numbers(),
        dsl: flow.to_dsl(),
    };
    show(io, json, &checked, |c| c.dsl.clone())
}

async fn login(
    mut cfg: config::Config,
    args: LoginArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    // --read-only is something only the device flow can ask for, so it never
    // waits on stdin for a key.
    let by_code = args.device || args.read_only || io.stdin_is_terminal;
    let key = if args.paste || !by_code {
        pasted_key(io)?
    } else {
        device_key(&args, target, io).await?
    };
    // Saved only once it works, so a typo never replaces a working key.
    let me: v1::Me = Client::new(&target.base_url, &key).get("/me").await?;
    let profile = cfg.profiles.entry(target.profile.clone()).or_default();
    profile.api_key = Some(key);
    profile.base_url =
        (target.base_url != crate::DEFAULT_BASE_URL).then(|| target.base_url.clone());
    cfg.default_profile = Some(target.profile.clone());
    let path = config::save(io, &cfg)?;
    let target = target.clone();
    show(io, json, &me, |me| {
        format!(
            "Signed in as {} on {} (profile {:?}). Saved to {}.\n",
            me.email,
            target.base_url,
            target.profile,
            path.display()
        )
    })
}

fn logout(mut cfg: config::Config, target: &Target, io: &mut Io<'_>) -> Outcome {
    let had_key = cfg
        .profiles
        .get_mut(&target.profile)
        .and_then(|p| p.api_key.take())
        .is_some();
    if !had_key {
        return write_out(
            io,
            &format!("No key saved for profile {:?}.\n", target.profile),
        );
    }
    config::save(io, &cfg)?;
    write_out(
        io,
        &format!(
            "Removed the key for profile {:?}. It still works until you revoke it on your account page.\n",
            target.profile
        ),
    )
}

fn profiles(cfg: &config::Config, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    #[derive(Serialize)]
    struct Row {
        name: String,
        base_url: String,
        api_key: Option<String>,
        current: bool,
    }
    let rows: Vec<Row> = cfg
        .profiles
        .iter()
        .map(|(name, p)| Row {
            name: name.clone(),
            base_url: p
                .base_url
                .clone()
                .unwrap_or_else(|| crate::DEFAULT_BASE_URL.into()),
            api_key: p.api_key.as_deref().map(config::mask),
            current: *name == target.profile,
        })
        .collect();
    show(io, json, &rows, |rows| {
        if rows.is_empty() {
            return "No profiles saved. Run `rh login`.\n".into();
        }
        rows.iter()
            .map(|r| {
                format!(
                    "{} {:<12}  {:<36}  {}\n",
                    if r.current { "*" } else { " " },
                    r.name,
                    r.base_url,
                    r.api_key.as_deref().unwrap_or("(no key)")
                )
            })
            .collect()
    })
}

async fn update(args: UpdateArgs, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let change = v1::UpdateRingGroup {
        name: args.name,
        voicemail_guard: args.voicemail_guard,
        show_caller_number: args.show_caller_number,
        conference_members_only: args.conference_members_only,
        conference_until_last: args.conference_until_last,
        timezone: args.timezone,
        is_active: None,
    };
    if change == v1::UpdateRingGroup::default() {
        return Err(Failure::new(
            Exit::Usage,
            "nothing_to_change",
            "Nothing to change: give --name, --voicemail-guard, --show-caller-number, \
             --conference-members-only, --conference-until-last or --timezone.",
        ));
    }
    change.check().map_err(refused)?;
    let path = format!("/ring-groups/{}", group_id(target, &args.group).await?);
    let updated: v1::Updated = client(target)?
        .send_json(Method::PATCH, &path, &change, args.dry_run)
        .await?;
    show(io, json, &updated, |u| {
        if u.dry_run {
            "Dry run: the server accepted the change. Nothing was saved.\n".into()
        } else {
            format!("Updated {}.\n", u.ring_group_id)
        }
    })
}

async fn available_numbers(
    args: AvailableNumbersArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let search = v1::NumberSearch {
        area_code: args.area_code,
        contains: args.contains,
    };
    search.check().map_err(refused)?;
    let found: v1::AvailableNumbers = client(target)?
        .get_query("/available-numbers", &search)
        .await?;
    show(io, json, &found, |f| {
        if f.numbers.is_empty() {
            let mut out = format!("No numbers for sale in {} right now.\n", f.area_code);
            if !f.suggested_area_codes.is_empty() {
                let suggestions: Vec<String> = f
                    .suggested_area_codes
                    .iter()
                    .map(|s| match &s.label {
                        Some(label) => format!("{} ({label})", s.area_code),
                        None => s.area_code.clone(),
                    })
                    .collect();
                out.push_str(&format!("Try nearby: {}\n", suggestions.join(", ")));
            }
            return out;
        }
        let mut out = String::new();
        for n in &f.numbers {
            let place = [n.locality.as_deref(), n.region.as_deref()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(", ");
            out.push_str(&format!("{}  {place}\n", n.phone_number));
        }
        out
    })
}

async fn create(args: CreateArgs, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let req = v1::CreateRingGroup {
        name: args.name,
        phone_number: args.phone_number,
        service_address: service_address(args.service_address),
    };
    req.check().map_err(refused)?;
    let started: v1::CheckoutStarted = client(target)?
        .send_json(Method::POST, "/ring-groups", &req, args.dry_run)
        .await?;
    show(io, json, &started, |s| match &s.checkout_url {
        Some(url) => format!(
            "Pay for the yearly subscription here, and {} appears once it's paid:\n{url}\n",
            s.ring_group_id
        ),
        None => "Dry run: the server accepted it. No Checkout page was opened.\n".to_string(),
    })
}

async fn delete_group(args: PauseArgs, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let path = format!("/ring-groups/{}", group_id(target, &args.group).await?);
    let c: v1::DeleteConfirmation = client(target)?.delete(&path, args.dry_run).await?;
    show(io, json, &c, |c| {
        format!(
            "Nothing is deleted yet. {}\nConfirm it on the site, which shows the refund:\n{}\n",
            c.warning, c.confirm_url
        )
    })
}

async fn pause(
    args: PauseArgs,
    resume: bool,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let change = v1::UpdateRingGroup {
        is_active: Some(resume),
        ..Default::default()
    };
    let path = format!("/ring-groups/{}", group_id(target, &args.group).await?);
    let updated: v1::Updated = client(target)?
        .send_json(Method::PATCH, &path, &change, args.dry_run)
        .await?;
    let state = if resume {
        "takes calls again"
    } else {
        "is paused: callers are turned away until you resume it"
    };
    show(io, json, &updated, |u| {
        if u.dry_run {
            "Dry run: the server accepted it. Nothing was saved.\n".to_string()
        } else {
            format!("{} {state}.\n", u.ring_group_id)
        }
    })
}

async fn now(args: NowArgs, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let now: v1::CallFlowNow = client(target)?
        .get(&format!(
            "/ring-groups/{}/now",
            group_id(target, &args.group).await?
        ))
        .await?;
    show(io, json, &now, |n| {
        format!("{}\n{}\nTimes are in {}.\n", n.now, n.next, n.timezone)
    })
}

async fn export(args: ExportArgs, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let flow: v1::CallFlowText = client(target)?
        .get(&format!(
            "/ring-groups/{}/dsl",
            group_id(target, &args.group).await?
        ))
        .await?;
    if let Some(out) = &args.out {
        std::fs::write(out, &flow.dsl).map_err(|e| {
            Failure::new(
                Exit::Failed,
                "file_error",
                format!("Can't write {}: {e}", out.display()),
            )
        })?;
        let msg = format!("Wrote the call flow to {}.\n", out.display());
        return show(io, json, &flow, |_| msg);
    }
    show(io, json, &flow, |f| f.dsl.clone())
}

async fn apply(args: ApplyArgs, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let text = read_flow(&args.file, io)?;
    let flow = parse_flow(&text)?;
    let api = client(target)?;
    let path = format!("/ring-groups/{}/dsl", group_id(target, &args.group).await?);
    let current: v1::CallFlowText = api.get(&path).await?;

    #[derive(Serialize)]
    struct Report {
        changed: bool,
        /// `-` removed, `+` added, two spaces kept.
        diff: String,
        /// The server's reply; absent when nothing changed, so nothing was sent.
        applied: Option<v1::CallFlowApplied>,
    }
    let new = flow.to_dsl();
    let lines = diff::lines(&current.dsl, &new);
    let changed = lines.iter().any(|l| !matches!(l, diff::Line::Same(_)));
    let mut report = Report {
        changed,
        diff: diff::render(&lines),
        applied: None,
    };
    if changed {
        report.applied = Some(
            api.send_json(
                Method::PUT,
                &path,
                &v1::ApplyCallFlow { dsl: text },
                args.dry_run,
            )
            .await?,
        );
    }
    show(io, json, &report, |r| match &r.applied {
        None => "No changes: the ring group already has this call flow.\n".into(),
        Some(a) if a.dry_run => format!(
            "{}\nDry run: the server accepted this call flow. Nothing was saved.\n",
            r.diff
        ),
        Some(a) => format!("{}\nApplied: {} numbers.\n", r.diff, a.total_numbers),
    })
}

async fn snooze(args: SnoozeArgs, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let req = v1::Snooze {
        forward_number_id: args.number,
        duration: args.duration,
    };
    req.check().map_err(refused)?;
    let path = format!(
        "/ring-groups/{}/snooze",
        group_id(target, &args.group).await?
    );
    let done: v1::Snoozed = client(target)?
        .send_json(Method::POST, &path, &req, args.dry_run)
        .await?;
    show(io, json, &done, |s| {
        let what = match &s.forward_number_id {
            Some(n) => format!("Number {n}"),
            None => "The ring group".into(),
        };
        let state = match s.snoozed_until {
            Some(until) => format!("{what} is snoozed until {until}."),
            None => format!("{what} rings again."),
        };
        if s.dry_run {
            format!("Dry run: {state} Nothing was saved.\n")
        } else {
            state + "\n"
        }
    })
}

// ─── Forwarding numbers ─────────────────────────────────────────────────────

fn describe(n: &v1::ForwardNumber) -> String {
    match &n.label {
        Some(l) => format!("{} ({l})", n.phone_number),
        None => n.phone_number.clone(),
    }
}

fn usage(message: String) -> Failure {
    Failure::new(Exit::Usage, "usage", message)
}

const DAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

/// `mon-fri`, `sat,sun`, `fri-mon` (wrapping) as a days mask, bit 0 Sunday.
pub(crate) fn parse_days(raw: &str) -> Outcome<i32> {
    let day = |d: &str| {
        let d = d.trim().to_ascii_lowercase();
        DAYS.iter()
            .position(|name| d.starts_with(name) && name.len() <= d.len())
            .filter(|_| d.len() >= 3)
            .ok_or_else(|| {
                usage(format!(
                    "{d:?} isn't a day: use sun, mon, tue, wed, thu, fri or sat"
                ))
            })
    };
    let mut mask = 0;
    for part in raw.split(',').filter(|p| !p.trim().is_empty()) {
        match part.split_once('-') {
            Some((from, to)) => {
                let (from, to) = (day(from)?, day(to)?);
                let mut d = from;
                loop {
                    mask |= 1 << d;
                    if d == to {
                        break;
                    }
                    d = (d + 1) % 7;
                }
            }
            None => mask |= 1 << day(part)?,
        }
    }
    if mask == 0 {
        return Err(usage("--days names no days".into()));
    }
    Ok(mask)
}

/// `HH:MM` as minutes after midnight; `24:00` is the end of the day.
pub(crate) fn parse_time(raw: &str) -> Outcome<i32> {
    let bad = || {
        usage(format!(
            "{raw:?} isn't a time: use HH:MM, e.g. 09:00 or 17:30"
        ))
    };
    let (h, m) = raw.trim().split_once(':').ok_or_else(bad)?;
    let (h, m): (i32, i32) = (h.parse().map_err(|_| bad())?, m.parse().map_err(|_| bad())?);
    if ((0..24).contains(&h) && (0..60).contains(&m)) || (h == 24 && m == 0) {
        Ok(h * 60 + m)
    } else {
        Err(bad())
    }
}

fn idempotency_key(given: Option<String>) -> String {
    given.unwrap_or_else(|| uuid::Uuid::new_v4().to_string())
}

async fn auto_reload(
    args: AutoReloadArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let req = v1::SetAutoReload {
        enabled: args.state == "on",
    };
    let r: v1::AutoReload = client(target)?
        .send_json(Method::PUT, "/auto-reload", &req, args.dry_run)
        .await?;
    show(io, json, &r, |r| {
        let what = if r.enabled {
            format!(
                "on: when a ring group's minutes plus the pool drop below {}, the saved card is charged ${}.{:02} for {} minutes",
                r.below_minutes,
                r.pack_price_cents / 100,
                r.pack_price_cents % 100,
                r.pack_minutes
            )
        } else {
            "off".to_string()
        };
        let mut out = if r.dry_run {
            format!("Dry run: auto-reload would be {what}. Nothing was saved.\n")
        } else {
            format!("Auto-reload is {what}.\n")
        };
        if r.enabled && !r.has_card {
            out.push_str("There's no saved card yet, so nothing can be reloaded: `rh card`.\n");
        }
        out
    })
}

/// The line that ends a page with more after it.
fn more(command: &str, next: &Option<String>) -> String {
    match next {
        Some(c) => format!("More: {command} --cursor {c}\n"),
        None => String::new(),
    }
}

async fn calls(args: CallsArgs, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let mut q = v1::CallsQuery {
        ring_group_id: args.group.clone(),
        limit: args.page.limit,
        cursor: args.page.cursor,
    };
    q.check().map_err(refused)?;
    if let Some(g) = &args.group {
        q.ring_group_id = Some(group_id(target, g).await?);
    }
    let page: v1::Calls = client(target)?.get_query("/calls", &q).await?;
    // The next page by id: a name could come to mean another group.
    let again = match &q.ring_group_id {
        Some(g) => format!("rh calls --group {g}"),
        None => "rh calls".to_string(),
    };
    show(io, json, &page, |p| {
        if p.calls.is_empty() {
            return "No calls.\n".to_string();
        }
        let mut out: String = p.calls.iter().map(call_lines).collect();
        out.push_str(&more(&again, &p.next_cursor));
        out
    })
}

/// A call and, indented under it, what each forwarded phone did.
fn call_lines(c: &v1::Call) -> String {
    let name = |number: &str, label: &Option<String>| match label {
        Some(l) => format!("{l} ({number})"),
        None => number.to_string(),
    };
    let mut out = format!(
        "{}  {}  from {}  {}  {}s, {} min\n",
        c.at.format("%Y-%m-%d %H:%M UTC"),
        c.ring_group_name,
        c.caller_number,
        match &c.answered_by {
            Some(n) => format!("answered by {}", name(n, &c.answered_by_label)),
            None => "not answered".to_string(),
        },
        c.duration_seconds,
        c.minutes
    );
    for l in &c.legs {
        let what = match l.outcome {
            v1::LegOutcome::Connected => "answered",
            v1::LegOutcome::Declined => "picked up, didn't press 1",
            v1::LegOutcome::NoAnswer => "rang, no answer",
            // An outcome added to ringhuddle-api after this was written.
            _ => "rang",
        };
        let mut notes = Vec::new();
        if l.duration_seconds > 0 {
            notes.push(format!("{}s", l.duration_seconds));
        }
        if l.minutes > 0 {
            notes.push(format!("{} min", l.minutes));
        }
        let minutes = if notes.is_empty() {
            String::new()
        } else {
            format!(" ({})", notes.join(", "))
        };
        let times = c
            .rang_from()
            .and_then(|from| l.times_from(from))
            .map(|t| {
                let mut parts = vec![format!("rang {}", v1::clock(t.rang))];
                if let Some(a) = t.answered {
                    parts.push(format!("picked up {}", v1::clock(a)));
                }
                if let Some(e) = t.ended {
                    parts.push(format!("ended {}", v1::clock(e)));
                }
                format!("  {}", parts.join(", "))
            })
            .unwrap_or_default();
        out.push_str(&format!(
            "    {}: {what}{minutes}{times}\n",
            name(&l.phone_number, &l.label)
        ));
    }
    out
}

async fn activity(args: ActivityArgs, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let q = v1::ActivityQuery {
        api_key_id: args.key.clone(),
        limit: args.page.limit,
        cursor: args.page.cursor,
    };
    q.check().map_err(refused)?;
    let page: v1::Activity = client(target)?.get_query("/activity", &q).await?;
    let again = match &args.key {
        Some(k) => format!("rh activity --key {k}"),
        None => "rh activity".to_string(),
    };
    show(io, json, &page, |p| {
        if p.entries.is_empty() {
            return "Your API keys haven't changed anything in the last 90 days.\n".to_string();
        }
        let mut out: String = p
            .entries
            .iter()
            .map(|e| {
                let result = if e.replayed {
                    "repeated, not done again".to_string()
                } else if !e.ok {
                    format!("refused ({})", e.status)
                } else if e.dry_run {
                    "dry run".to_string()
                } else {
                    "done".to_string()
                };
                format!(
                    "{}  {} ({})  {}  {}{}\n",
                    e.at.format("%Y-%m-%d %H:%M UTC"),
                    e.key_name,
                    e.key_prefix,
                    e.operation,
                    result,
                    e.ring_group_id
                        .as_deref()
                        .map(|g| format!("  group {g}"))
                        .unwrap_or_default(),
                )
            })
            .collect();
        out.push_str(&more(&again, &p.next_cursor));
        out
    })
}

async fn ledger(args: PageArgs, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let q = v1::LedgerQuery {
        limit: args.limit,
        cursor: args.cursor,
    };
    q.check().map_err(refused)?;
    let page: v1::Ledger = client(target)?.get_query("/ledger", &q).await?;
    show(io, json, &page, |p| {
        if p.entries.is_empty() {
            return "No ledger entries.\n".to_string();
        }
        let mut out: String = p
            .entries
            .iter()
            .map(|e| {
                let mut parts = Vec::new();
                if e.amount_cents != 0 {
                    let sign = if e.amount_cents < 0 { "-" } else { "+" };
                    let c = e.amount_cents.unsigned_abs();
                    parts.push(format!("{sign}${}.{:02}", c / 100, c % 100));
                }
                if e.minutes_delta != 0 {
                    parts.push(format!("{:+} min", e.minutes_delta));
                }
                format!(
                    "{}  {}  {}\n",
                    e.at.format("%Y-%m-%d %H:%M UTC"),
                    e.description,
                    parts.join(", ")
                )
            })
            .collect();
        out.push_str(&more("rh ledger", &p.next_cursor));
        out
    })
}

async fn add_number(args: AddNumberArgs, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let req = v1::AddForwardNumber {
        new_step: args.new_step,
        phone_number: args.phone,
        label: args.label,
        tier: args.step,
    };
    req.check().map_err(refused)?;
    let path = format!(
        "/ring-groups/{}/numbers",
        group_id(target, &args.group).await?
    );
    let done: v1::ForwardNumberChanged = client(target)?
        .send_json_once(
            Method::POST,
            &path,
            &req,
            args.dry_run,
            &idempotency_key(args.idempotency_key),
        )
        .await?;
    show(io, json, &done, |d| {
        let n = &d.forward_number;
        if d.dry_run {
            format!(
                "Dry run: the server would add {} to step {}. Nothing was saved.\n",
                describe(n),
                n.tier
            )
        } else {
            format!(
                "Added {} to step {}. Its id is {}.\n",
                describe(n),
                n.tier,
                n.id
            )
        }
    })
}

async fn update_number(
    args: UpdateNumberArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let schedule = match args.schedule {
        Some(schedule_type) => Some(v1::Schedule {
            schedule_type,
            custom_days_mask: args.days.as_deref().map(parse_days).transpose()?,
            start_time_minutes: args.from.as_deref().map(parse_time).transpose()?,
            end_time_minutes: args.to.as_deref().map(parse_time).transpose()?,
        }),
        None => None,
    };
    let req = v1::UpdateForwardNumber {
        new_step: args.new_step,
        phone_number: args.phone,
        label: args.label,
        tier: args.step,
        schedule,
    };
    if req == v1::UpdateForwardNumber::default() {
        return Err(Failure::new(
            Exit::Usage,
            "nothing_to_change",
            "Nothing to change: give --phone, --label, --step or --schedule.",
        ));
    }
    req.check().map_err(refused)?;
    let path = format!(
        "/ring-groups/{}/numbers/{}",
        group_id(target, &args.group).await?,
        segment(&args.number)?
    );
    let done: v1::ForwardNumberChanged = client(target)?
        .send_json(Method::PATCH, &path, &req, args.dry_run)
        .await?;
    show(io, json, &done, |d| {
        let n = &d.forward_number;
        let what = format!(
            "{}, step {}, rings {}",
            describe(n),
            n.tier,
            n.schedule_type.replace('_', " ")
        );
        if d.dry_run {
            format!("Dry run: the server accepted the change ({what}). Nothing was saved.\n")
        } else {
            format!("Updated {}: {what}.\n", n.id)
        }
    })
}

async fn remove_number(
    args: RemoveNumberArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let path = format!(
        "/ring-groups/{}/numbers/{}",
        group_id(target, &args.group).await?,
        segment(&args.number)?
    );
    let done: v1::Removed = client(target)?.delete(&path, args.dry_run).await?;
    show(io, json, &done, |d| {
        if d.dry_run {
            format!(
                "Dry run: the server would remove {}. Nothing was saved.\n",
                d.forward_number_id
            )
        } else {
            format!("Removed {}.\n", d.forward_number_id)
        }
    })
}

async fn move_number(
    args: MoveNumberArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let direction = if args.direction == "up" {
        v1::Direction::Up
    } else {
        v1::Direction::Down
    };
    let path = format!(
        "/ring-groups/{}/numbers/{}/move",
        group_id(target, &args.group).await?,
        segment(&args.number)?
    );
    let done: v1::Moved = client(target)?
        .send_json_once(
            Method::POST,
            &path,
            &v1::MoveForwardNumber { direction },
            args.dry_run,
            &idempotency_key(args.idempotency_key),
        )
        .await?;
    let way = args.direction;
    show(io, json, &done, |d| match (d.moved, d.dry_run) {
        (false, _) => format!(
            "{} is already {} in its step; nothing moved.\n",
            d.forward_number_id,
            if way == "up" { "first" } else { "last" }
        ),
        (true, true) => format!(
            "Dry run: {} would move {way}. Nothing was saved.\n",
            d.forward_number_id
        ),
        (true, false) => format!("Moved {} {way}.\n", d.forward_number_id),
    })
}

// ─── Sessions and API keys ──────────────────────────────────────────────────

async fn list_sessions(target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let list: v1::Sessions = client(target)?.get("/sessions").await?;
    show(io, json, &list, |l| {
        if l.sessions.is_empty() {
            return "Signed in nowhere.\n".to_string();
        }
        l.sessions
            .iter()
            .map(|s| {
                format!(
                    "{}  {}  {}  last active {}\n",
                    s.id,
                    s.device.as_deref().unwrap_or("unknown device"),
                    s.ip_address.as_deref().unwrap_or("-"),
                    s.last_active_at.format("%Y-%m-%d %H:%M UTC"),
                )
            })
            .collect()
    })
}

async fn revoke_sessions(
    args: RevokeSessionArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let req = v1::RevokeSessions {
        session: args.session,
        all: args.all,
    };
    req.check().map_err(refused)?;
    let done: v1::SessionsRevoked = client(target)?
        .send_json(Method::POST, "/sessions/revoke", &req, args.dry_run)
        .await?;
    show(io, json, &done, |d| {
        let n = match d.revoked {
            1 => "1 session".to_string(),
            n => format!("{n} sessions"),
        };
        if d.dry_run {
            format!("Dry run: the server would sign out {n}. Nothing was changed.\n")
        } else {
            format!("Signed out {n}.\n")
        }
    })
}

/// A key pasted, or piped in.
fn pasted_key(io: &mut Io<'_>) -> Result<String, Failure> {
    if io.stdin_is_terminal {
        let _ = write!(io.err, "Paste an API key from your account page: ");
        let _ = io.err.flush();
    }
    let mut key = String::new();
    io.stdin.read_line(&mut key).map_err(|e| {
        Failure::new(
            Exit::Failed,
            "file_error",
            format!("Can't read the key: {e}"),
        )
    })?;
    let key = key.trim().to_string();
    if key.is_empty() {
        return Err(Failure::new(
            Exit::Usage,
            "no_key",
            "No key given: paste it, or pipe it in (`rh login --paste < keyfile`).",
        ));
    }
    Ok(key)
}

/// A key from device-code login: shows the person a code to approve on the
/// site, then polls until they decide or the code runs out.
async fn device_key(args: &LoginArgs, target: &Target, io: &mut Io<'_>) -> Result<String, Failure> {
    let client = Client::anonymous(&target.base_url);
    let computer = io
        .env
        .get("HOSTNAME")
        .or_else(|| io.env.get("COMPUTERNAME"))
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "this computer".to_string());
    let start = v1::StartDeviceLogin {
        client_name: args
            .name
            .clone()
            .unwrap_or_else(|| format!("rh on {computer}")),
        permission: args.read_only.then_some(v1::KeyPermission::Read),
    };
    start.check().map_err(refused)?;
    let login: v1::DeviceLogin = client
        .send_json(reqwest::Method::POST, "/device-logins", &start, false)
        .await?;
    let _ = writeln!(
        io.err,
        "To sign in, open\n  {}\nand check that it shows the code {}. Waiting for you to approve it...",
        login.verification_uri_complete, login.user_code
    );
    let _ = io.err.flush();
    let finish = v1::FinishDeviceLogin {
        device_code: login.device_code,
    };
    let mut interval = login.interval;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
        let poll: Outcome<v1::DeviceKey> = client
            .send_json(
                reqwest::Method::POST,
                "/device-logins/token",
                &finish,
                false,
            )
            .await;
        match poll {
            Ok(got) if args.read_only && got.key.scopes != READ_ONLY_SCOPES => {
                return Err(not_read_only(&target.base_url, got).await)
            }
            Ok(got) => return Ok(got.api_key),
            Err(f) if f.error == "authorization_pending" => {}
            // RFC 8628 §3.5: wait 5 seconds longer from now on.
            Err(f) if f.error == "slow_down" => interval += 5,
            Err(f) => return Err(f),
        }
    }
}

/// The scopes of a key that can only read, which is what `--read-only`
/// asks for.
const READ_ONLY_SCOPES: &str = "read";

/// `rh login --read-only` was handed a key that can do more. A server that
/// knows the request never does this; one from before it ignores the field
/// and the person is offered a key that writes. `rh` was told to hold a
/// read-only key, so it doesn't keep this one: it revokes it (the key can
/// write, so it can revoke itself) and says what happened.
async fn not_read_only(base_url: &str, got: v1::DeviceKey) -> Failure {
    let path = format!("/api-keys/{}", got.key.id);
    let revoked: Outcome<v1::ApiKeyRevoked> = Client::new(base_url, &got.api_key)
        .delete(&path, false)
        .await;
    let revoked = revoked.is_ok();
    let mut f = Failure::new(
        Exit::Failed,
        "not_read_only",
        format!(
            "Asked for a read-only key, but the key approved can do more ({}). {} Nothing was saved. \
             The server may not know this request yet.",
            got.key.scopes,
            if revoked {
                "rh revoked it.".to_string()
            } else {
                format!(
                    "rh couldn't revoke it: revoke \"{}\" on your account page.",
                    got.key.name
                )
            }
        ),
    );
    f.details.insert("scopes".into(), got.key.scopes.into());
    f.details.insert("api_key_id".into(), got.key.id.into());
    f.details.insert("revoked".into(), revoked.into());
    f
}

/// What a key can reach, for people: full access, or its ring groups' ids.
fn reach(ring_group_ids: &Option<Vec<String>>) -> String {
    match ring_group_ids {
        None => "full access".to_string(),
        Some(ids) if ids.is_empty() => "only ring groups it starts (none yet)".to_string(),
        Some(ids) => format!("only ring groups {}", ids.join(", ")),
    }
}

async fn list_keys(target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let list: v1::ApiKeys = client(target)?.get("/api-keys").await?;
    show(io, json, &list, |l| {
        l.api_keys
            .iter()
            .map(|k| {
                format!(
                    "{}  {}  {}…  {}  {}  {}{}{}\n",
                    k.id,
                    k.name,
                    k.key_prefix,
                    k.scopes.join(","),
                    reach(&k.ring_group_ids),
                    match k.last_used_at {
                        Some(at) => format!("last used {}", at.format("%Y-%m-%d %H:%M UTC")),
                        None => "never used".to_string(),
                    },
                    if k.connected_app {
                        "  (connected app)"
                    } else {
                        ""
                    },
                    if k.this_key { "  (this key)" } else { "" },
                )
            })
            .collect()
    })
}

async fn revoke_key(args: RevokeKeyArgs, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let path = format!("/api-keys/{}", segment(&args.key)?);
    let done: v1::ApiKeyRevoked = client(target)?.delete(&path, args.dry_run).await?;
    show(io, json, &done, |d| match (d.dry_run, d.revoked_this_key) {
        (true, _) => "Dry run: the server would revoke it. Nothing was changed.\n".to_string(),
        (false, true) => format!(
            "Revoked {}, the key rh was using. Make a new one on the site to keep using rh.\n",
            d.api_key_id
        ),
        (false, false) => format!("Revoked {}.\n", d.api_key_id),
    })
}

// ─── Gate codes ─────────────────────────────────────────────────────────────

fn parse_duration(raw: &str) -> Outcome<chrono::Duration> {
    let bad = || {
        Failure::new(
            Exit::Refused,
            "validation_failed",
            format!("--for '{raw}': use a number and h, m or d, e.g. 2h"),
        )
    };
    let (n, unit) = raw.split_at(raw.len().saturating_sub(1));
    let n: i64 = n.parse().map_err(|_| bad())?;
    if n <= 0 {
        return Err(bad());
    }
    match unit {
        "m" => Ok(chrono::Duration::minutes(n)),
        "h" => Ok(chrono::Duration::hours(n)),
        "d" => Ok(chrono::Duration::days(n)),
        _ => Err(bad()),
    }
}

fn describe_code(c: &v1::AccessCode) -> String {
    let mut notes = Vec::new();
    if let Some(at) = c.expires_at {
        notes.push(format!("until {}", at.to_rfc3339()));
    }
    if let Some(max) = c.max_uses {
        notes.push(format!("used {} of {max}", c.use_count));
    }
    if c.schedule.schedule_type != "always" {
        notes.push(c.schedule.schedule_type.replace('_', " "));
    }
    let state = match c.status.as_str() {
        "expired" => "expired",
        "used_up" => "used up",
        "off_hours" => "off hours now",
        _ => "active",
    };
    notes.push(state.to_string());
    format!("step {}: {} ({})", c.step, c.label, notes.join(", "))
}

async fn list_codes(group: &str, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let path = format!(
        "/ring-groups/{}/access-codes",
        group_id(target, group).await?
    );
    let codes: v1::AccessCodes = client(target)?.get(&path).await?;
    show(io, json, &codes, |c| {
        if c.codes.is_empty() {
            return "No gate codes.\n".to_string();
        }
        c.codes
            .iter()
            .map(|code| format!("{}  {}\n", code.id, describe_code(code)))
            .collect()
    })
}

/// When a code stops working: `--for` from now, or `--until`.
fn code_expiry(
    for_: Option<&str>,
    until: Option<&str>,
) -> Result<Option<chrono::DateTime<chrono::Utc>>, Failure> {
    if let Some(d) = for_ {
        return Ok(Some(chrono::Utc::now() + parse_duration(d)?));
    }
    until
        .map(|u| {
            chrono::DateTime::parse_from_rfc3339(u)
                .map(|at| at.with_timezone(&chrono::Utc))
                .map_err(|e| {
                    Failure::new(
                        Exit::Refused,
                        "validation_failed",
                        format!("--until '{u}': {e}; e.g. 2026-11-20T18:00:00Z"),
                    )
                })
        })
        .transpose()
}

async fn update_code(
    args: UpdateCodeArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let expires_at = code_expiry(args.for_.as_deref(), args.until.as_deref())?;
    let schedule = match args.schedule {
        Some(schedule_type) => Some(v1::Schedule {
            schedule_type,
            custom_days_mask: args.days.as_deref().map(parse_days).transpose()?,
            start_time_minutes: args.from.as_deref().map(parse_time).transpose()?,
            end_time_minutes: args.to.as_deref().map(parse_time).transpose()?,
        }),
        None => None,
    };
    let req = v1::CreateAccessCode {
        new_step: args.new_step,
        step: Some(args.step),
        label: args.label,
        pin: args.pin,
        expires_at,
        max_uses: args.max_uses,
        schedule,
    };
    req.check().map_err(refused)?;
    let path = format!(
        "/ring-groups/{}/access-codes/{}",
        group_id(target, &args.group).await?,
        segment(&args.code)?
    );
    let done: v1::AccessCodeChanged = client(target)?
        .send_json(Method::PUT, &path, &req, args.dry_run)
        .await?;
    show(io, json, &done, |d| {
        if d.dry_run {
            format!(
                "Dry run: the server accepted {}. Nothing was saved.\n",
                describe_code(&d.code)
            )
        } else {
            format!("Updated {}: {}.\n", d.code.id, describe_code(&d.code))
        }
    })
}

async fn move_step(args: MoveStepArgs, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let direction = if args.direction == "up" {
        v1::Direction::Up
    } else {
        v1::Direction::Down
    };
    let path = format!(
        "/ring-groups/{}/steps/{}/move",
        group_id(target, &args.group).await?,
        args.step
    );
    let done: v1::StepMoved = client(target)?
        .send_json_once(
            Method::POST,
            &path,
            &v1::MoveStep { direction },
            args.dry_run,
            &idempotency_key(args.idempotency_key),
        )
        .await?;
    let way = args.direction;
    show(io, json, &done, |d| match (d.moved, d.dry_run) {
        (false, _) => format!(
            "Step {} is already {}; nothing moved.\n",
            d.step,
            if way == "up" { "first" } else { "last" }
        ),
        (true, true) => format!(
            "Dry run: step {} would move {way}. Nothing was saved.\n",
            d.step
        ),
        (true, false) => format!("Moved step {} {way}.\n", d.step),
    })
}

async fn set_step(args: SetStepArgs, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let change = v1::UpdateStep {
        mode: args
            .mode
            .as_deref()
            .map(|m| m.parse().expect("clap allows only the dialing modes")),
        timeout_seconds: args.timeout,
    };
    if change == v1::UpdateStep::default() {
        return Err(Failure::new(
            Exit::Usage,
            "nothing_to_change",
            "Nothing to change: give --mode, --timeout or both.",
        ));
    }
    change.check().map_err(refused)?;
    let path = format!(
        "/ring-groups/{}/steps/{}",
        group_id(target, &args.group).await?,
        args.step
    );
    let done: v1::StepUpdated = client(target)?
        .send_json(Method::PATCH, &path, &change, args.dry_run)
        .await?;
    show(io, json, &done, |d| {
        let now = format!("{}, {}s", d.mode, d.timeout_seconds);
        if d.dry_run {
            format!(
                "Dry run: step {} would be {now}. Nothing was saved.\n",
                d.step
            )
        } else {
            format!("Step {} is now {now}.\n", d.step)
        }
    })
}

async fn add_code(args: AddCodeArgs, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let expires_at = if let Some(d) = &args.for_ {
        Some(chrono::Utc::now() + parse_duration(d)?)
    } else if let Some(u) = &args.until {
        Some(
            chrono::DateTime::parse_from_rfc3339(u)
                .map_err(|e| {
                    Failure::new(
                        Exit::Refused,
                        "validation_failed",
                        format!("--until '{u}': {e}; e.g. 2026-11-20T18:00:00Z"),
                    )
                })?
                .with_timezone(&chrono::Utc),
        )
    } else {
        None
    };
    let schedule = match args.schedule {
        Some(schedule_type) => Some(v1::Schedule {
            schedule_type,
            custom_days_mask: args.days.as_deref().map(parse_days).transpose()?,
            start_time_minutes: args.from.as_deref().map(parse_time).transpose()?,
            end_time_minutes: args.to.as_deref().map(parse_time).transpose()?,
        }),
        None => None,
    };
    let req = v1::CreateAccessCode {
        new_step: args.new_step,
        step: Some(args.step),
        label: args.label,
        pin: args.pin,
        expires_at,
        max_uses: args.max_uses,
        schedule,
    };
    req.check().map_err(refused)?;
    let path = format!(
        "/ring-groups/{}/access-codes",
        group_id(target, &args.group).await?
    );
    let made: v1::AccessCodeCreated = client(target)?
        .send_json_once(
            Method::POST,
            &path,
            &req,
            args.dry_run,
            &idempotency_key(args.idempotency_key),
        )
        .await?;
    show(io, json, &made, |m| {
        if m.dry_run {
            format!(
                "Dry run: the server accepted {}. Nothing was saved.\n",
                describe_code(&m.code)
            )
        } else {
            format!(
                "Added {}. Its id is {}.\nPIN: {}\n",
                describe_code(&m.code),
                m.code.id,
                m.pin
            )
        }
    })
}

async fn remove_code(
    args: RemoveCodeArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let path = format!(
        "/ring-groups/{}/access-codes/{}",
        group_id(target, &args.group).await?,
        segment(&args.code)?
    );
    let done: v1::AccessCodeRemoved = client(target)?.delete(&path, args.dry_run).await?;
    show(io, json, &done, |d| {
        if d.dry_run {
            "Dry run: the server would remove it. Nothing was saved.\n".to_string()
        } else {
            format!("Removed {}.\n", d.access_code_id)
        }
    })
}

async fn entry_log(
    group: &str,
    limit: Option<i64>,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let q = v1::EntryLogQuery {
        limit,
        before: None,
    };
    q.check().map_err(refused)?;
    let path = format!(
        "/ring-groups/{}/access-codes/log",
        group_id(target, group).await?
    );
    let log: v1::EntryLog = client(target)?.get_query(&path, &q).await?;
    show(io, json, &log, |l| {
        let mut out = String::new();
        if let Some(secs) = l.locked_out_seconds {
            out.push_str(&format!(
                "The keypad is locked for {secs}s after too many wrong codes.\n"
            ));
        }
        if l.entries.is_empty() {
            out.push_str("No keypad entries.\n");
        }
        for e in &l.entries {
            let what = if e.granted {
                format!("opened ({})", e.access_code_id.as_deref().unwrap_or("?"))
            } else {
                format!("refused: {}", e.entered_digits.as_deref().unwrap_or(""))
            };
            let from = e.caller_id.as_deref().unwrap_or("unknown caller");
            out.push_str(&format!("{}  {what}  {from}\n", e.at.to_rfc3339()));
        }
        out
    })
}

// ─── Calendars ──────────────────────────────────────────────────────────────

/// A calendar's address as given, or its first line on stdin for `-`: a
/// secret address on the command line stays in the shell's history.
fn calendar_address(given: String, io: &mut Io<'_>) -> Outcome<String> {
    if given != "-" {
        return Ok(given);
    }
    let mut line = String::new();
    io.stdin.read_line(&mut line).map_err(|e| {
        Failure::new(
            Exit::Failed,
            "file_error",
            format!("Can't read the address from stdin: {e}"),
        )
    })?;
    Ok(line.trim().to_string())
}

const UTC_MINUTE: &str = "%Y-%m-%d %H:%M";

/// "2026-11-27 14:00–18:00 UTC  Smith stay: rings Desk; gate code 1357 (Smith)".
fn calendar_event_line(e: &v1::CalendarEvent) -> String {
    let when = if e.all_day {
        let last = e.ends_at - chrono::Duration::seconds(1);
        let (from, to) = (e.starts_at.date_naive(), last.date_naive());
        if from == to {
            format!("{from} (all day)")
        } else {
            format!("{from} to {to} (all day)")
        }
    } else if e.starts_at.date_naive() == e.ends_at.date_naive() {
        format!(
            "{}–{} UTC",
            e.starts_at.format(UTC_MINUTE),
            e.ends_at.format("%H:%M")
        )
    } else {
        format!(
            "{} – {} UTC",
            e.starts_at.format(UTC_MINUTE),
            e.ends_at.format(UTC_MINUTE)
        )
    };
    let overlap = if e.overlaps {
        " (overlaps another event saying who rings: the later one wins)"
    } else {
        ""
    };
    format!("  {when}  {}: {}{overlap}\n", e.summary, e.reads)
}

fn calendar_events(events: &[v1::CalendarEvent], more: usize) -> String {
    let mut out: String = events.iter().map(calendar_event_line).collect();
    if more > 0 {
        out.push_str(&format!("  … and {more} more.\n"));
    }
    out
}

/// The kind and times an add or a preview sends.
fn stay_request(stays: StayArgs) -> (Option<v1::CalendarKind>, Option<String>, Option<String>) {
    let kind = stays.airbnb.then_some(v1::CalendarKind::Airbnb);
    (kind, stays.check_in, stays.check_out)
}

fn describe_calendar(c: &v1::Calendar) -> String {
    let mut out = format!("{}  {} ({})\n", c.id, c.name, c.host);
    if let (v1::CalendarKind::Airbnb, Some(check_in), Some(check_out)) =
        (c.kind, &c.check_in, &c.check_out)
    {
        out.push_str(&format!(
            "  Airbnb: each stay's guest code works from {check_in} on its first day \
             to {check_out} on its last.\n"
        ));
    }
    out.push_str(&match (c.last_synced_at, &c.last_error) {
        (_, Some(e)) => format!("  The last sync failed: {e}\n"),
        (Some(at), None) => format!("  Synced {} UTC.\n", at.format(UTC_MINUTE)),
        (None, None) => "  Not synced yet.\n".to_string(),
    });
    for l in &c.left_out {
        out.push_str(&format!("  Left out: {l}\n"));
    }
    out
}

async fn list_calendars(group: &str, target: &Target, json: bool, io: &mut Io<'_>) -> Outcome {
    let path = format!("/ring-groups/{}/calendars", group_id(target, group).await?);
    let list: v1::Calendars = client(target)?.get(&path).await?;
    show(io, json, &list, |l| {
        if l.calendars.is_empty() {
            return "No calendars.\n".to_string();
        }
        let mut out: String = l.calendars.iter().map(describe_calendar).collect();
        if l.events.is_empty() {
            out.push_str("No events in the next 7 days.\n");
        } else {
            out.push_str("The next 7 days:\n");
            out.push_str(&calendar_events(&l.events, l.more_events));
        }
        out
    })
}

async fn preview_calendar(
    args: PreviewCalendarArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let (kind, check_in, check_out) = stay_request(args.stays);
    let req = v1::PreviewCalendar {
        url: calendar_address(args.url, io)?,
        kind,
        check_in,
        check_out,
    };
    req.check().map_err(refused)?;
    let path = format!(
        "/ring-groups/{}/calendars/preview",
        group_id(target, &args.group).await?
    );
    let p: v1::CalendarPreview = client(target)?
        .send_json(Method::POST, &path, &req, false)
        .await?;
    show(io, json, &p, |p| {
        let name = p
            .calendar_name
            .as_deref()
            .map_or_else(String::new, |n| format!(" ({n})"));
        let marked = match p.kind {
            v1::CalendarKind::Ical => "with a ringhuddle: line",
            v1::CalendarKind::Airbnb => "stays with a guest code",
            // A kind added to ringhuddle-api after this was written.
            _ => "marked for RingHuddle",
        };
        let mut out = format!(
            "{}{name} gives {} events in the next 90 days, {} {marked}.\n",
            p.host, p.event_count, p.marked
        );
        out.push_str(&calendar_events(&p.events, p.more_events));
        for l in &p.left_out {
            out.push_str(&format!("Left out: {l}\n"));
        }
        if p.no_details {
            out.push_str(
                "None of its events has a description: the calendar may be shared \
                 showing only busy times, so no ringhuddle: line can be read.\n",
            );
        }
        out.push_str("Nothing was saved; `rh calendar add` adds it.\n");
        out
    })
}

async fn add_calendar(
    args: AddCalendarArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let (kind, check_in, check_out) = stay_request(args.stays);
    let req = v1::AddCalendar {
        name: args.name,
        url: calendar_address(args.url, io)?,
        kind,
        check_in,
        check_out,
    };
    req.check().map_err(refused)?;
    let path = format!(
        "/ring-groups/{}/calendars",
        group_id(target, &args.group).await?
    );
    let made: v1::CalendarAdded = client(target)?
        .send_json_once(
            Method::POST,
            &path,
            &req,
            args.dry_run,
            &idempotency_key(args.idempotency_key),
        )
        .await?;
    show(io, json, &made, |m| {
        let c = &m.calendar;
        let mut out = if m.dry_run {
            format!(
                "Dry run: {} gives a calendar, which would be added as {} with {} events. \
                 Nothing was saved.\n",
                c.host, c.name, m.events
            )
        } else {
            format!(
                "Added {} ({}) with {} events. Its id is {}.\n",
                c.name, c.host, m.events, c.id
            )
        };
        for l in &c.left_out {
            out.push_str(&format!("Left out: {l}\n"));
        }
        out
    })
}

async fn sync_calendar(
    args: CalendarIdArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let path = format!(
        "/ring-groups/{}/calendars/{}/sync",
        group_id(target, &args.group).await?,
        segment(&args.calendar)?
    );
    let done: v1::CalendarSynced = client(target)?
        .send_json(Method::POST, &path, &serde_json::json!({}), args.dry_run)
        .await?;
    show(io, json, &done, |d| {
        let left_out = match d.left_out {
            0 => String::new(),
            n => format!(", {n} left out (`rh calendar list` says why)"),
        };
        if d.dry_run {
            format!(
                "Dry run: the calendar gives {} events now{left_out}. Nothing was saved.\n",
                d.events
            )
        } else {
            format!("Synced {}: {} events{left_out}.\n", d.calendar_id, d.events)
        }
    })
}

async fn update_calendar(
    args: UpdateCalendarArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let req = v1::UpdateCalendar {
        check_in: args.check_in,
        check_out: args.check_out,
    };
    req.check().map_err(refused)?;
    let path = format!(
        "/ring-groups/{}/calendars/{}",
        group_id(target, &args.group).await?,
        segment(&args.calendar)?
    );
    let done: v1::CalendarUpdated = client(target)?
        .send_json(Method::PUT, &path, &req, args.dry_run)
        .await?;
    show(io, json, &done, |d| {
        let c = &d.calendar;
        let times = format!(
            "check-in {}, check-out {}",
            c.check_in.as_deref().unwrap_or_default(),
            c.check_out.as_deref().unwrap_or_default()
        );
        if d.dry_run {
            format!(
                "Dry run: at {times}, the calendar gives {} events. Nothing was saved.\n",
                d.events
            )
        } else {
            format!(
                "{} is now {times}, synced with {} events.\n",
                c.name, d.events
            )
        }
    })
}

async fn remove_calendar(
    args: CalendarIdArgs,
    target: &Target,
    json: bool,
    io: &mut Io<'_>,
) -> Outcome {
    let path = format!(
        "/ring-groups/{}/calendars/{}",
        group_id(target, &args.group).await?,
        segment(&args.calendar)?
    );
    let done: v1::CalendarRemoved = client(target)?.delete(&path, args.dry_run).await?;
    show(io, json, &done, |d| {
        if d.dry_run {
            "Dry run: the server would remove it and its events. Nothing was changed.\n".to_string()
        } else {
            format!("Removed {} and its events.\n", d.calendar_id)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(warnings: Vec<v1::RingGroupWarning>) -> v1::RingGroup {
        v1::RingGroup {
            id: "rg_1".into(),
            name: "Family".into(),
            phone_number: "+13105550000".into(),
            is_active: true,
            voicemail_guard: true,
            show_caller_number: false,
            conference_members_only: false,
            conference_until_last: false,
            first_call_at: None,
            timezone: "America/Los_Angeles".into(),
            forward_numbers: Vec::new(),
            steps: vec![v1::Step {
                step: 1,
                mode: v1::StepDialMode::Sequential,
                timeout_seconds: 25,
            }],
            dsl: String::new(),
            warnings,
        }
    }

    /// Who may call into a conference, and what ends it, is said where it
    /// matters: with a conference step, or when a setting is on without one.
    #[test]
    fn a_conference_group_says_who_may_call_in_and_what_ends_it() {
        let mut rg = group(Vec::new());
        assert!(!group_detail(&rg).contains("Conferences:"));
        rg.steps[0].mode = v1::StepDialMode::Conference;
        let open = group_detail(&rg);
        assert!(
            open.contains(
                "\nConferences:     anyone can call in; ends when the first caller hangs up\n"
            ),
            "{open}"
        );
        rg.conference_members_only = true;
        let closed = group_detail(&rg);
        assert!(
            closed.contains("\nConferences:     only the group's phones can call in; ends when"),
            "{closed}"
        );
        rg.steps[0].mode = v1::StepDialMode::Sequential;
        assert!(group_detail(&rg).contains("only the group's phones can call in"));
        rg.conference_members_only = false;
        rg.conference_until_last = true;
        let last = group_detail(&rg);
        assert!(
            last.contains("anyone can call in; ends when the last person hangs up\n"),
            "{last}"
        );
    }

    /// `rh groups get` ends with the group's warnings and what to do about
    /// each; without any it says nothing more.
    #[test]
    fn a_group_lists_its_warnings_with_what_to_do() {
        let quiet = group_detail(&group(Vec::new()));
        assert!(!quiet.contains("Warnings"), "{quiet}");
        // Each step's own dialing mode and ring time; the group has neither.
        assert!(
            quiet
                .contains("\nSteps (change one with rh steps set):\n  step 1  sequential    25s\n"),
            "{quiet}"
        );
        assert!(!quiet.contains("Strategy"), "{quiet}");

        let text = group_detail(&group(vec![v1::RingGroupWarning {
            kind: v1::WARNING_VOICEMAIL_STREAK.into(),
            forward_number_id: Some("fn_mom".into()),
            message: "Calls to Mom went to voicemail 8 of the last 10 times. Why.".into(),
            voicemail_calls: Some(8),
            recent_calls: Some(10),
        }]));
        assert!(
            text.ends_with(
                "\nWarnings:\n  ! Calls to Mom went to voicemail 8 of the last 10 times. Why.\n\
                 \x20   Snooze it: rh snooze rg_1 --number fn_mom --duration 7d\n\
                 \x20   Remove it: rh numbers remove rg_1 fn_mom\n"
            ),
            "{text}"
        );

        // A kind this rh doesn't know still shows its message.
        let text = group_detail(&group(vec![v1::RingGroupWarning {
            kind: "something_new".into(),
            forward_number_id: None,
            message: "Something new.".into(),
            voicemail_calls: None,
            recent_calls: None,
        }]));
        assert!(
            text.ends_with("\nWarnings:\n  ! Something new.\n"),
            "{text}"
        );
    }

    /// `rh calls` names who answered and lists every phone the call rang.
    #[test]
    fn a_call_lists_what_each_phone_did() {
        let leg = |phone: &str, label: Option<&str>, outcome, minutes, secs| v1::CallLeg {
            phone_number: phone.into(),
            label: label.map(Into::into),
            outcome,
            minutes,
            duration_seconds: secs,
            ringing_at: None,
            answered_at: None,
            ended_at: None,
        };
        let call = v1::Call {
            id: "cl_1".into(),
            at: chrono::DateTime::parse_from_rfc3339("2026-11-21T18:04:00Z")
                .unwrap()
                .into(),
            ring_group_id: "rg_1".into(),
            ring_group_name: "Front door".into(),
            caller_number: "+13105550000".into(),
            answered_by: Some("+14155550242".into()),
            answered_by_label: Some("Blair".into()),
            duration_seconds: 70,
            minutes: 3,
            legs: vec![
                leg("+14155550241", Some("Alex"), v1::LegOutcome::Declined, 1, 8),
                leg(
                    "+14155550242",
                    Some("Blair"),
                    v1::LegOutcome::Connected,
                    0,
                    62,
                ),
                leg("+14155550243", None, v1::LegOutcome::NoAnswer, 0, 0),
            ],
        };
        assert_eq!(
            call_lines(&call),
            "2026-11-21 18:04 UTC  Front door  from +13105550000  answered by Blair (+14155550242)  70s, 3 min\n\
             \x20   Alex (+14155550241): picked up, didn't press 1 (8s, 1 min)\n\
             \x20   Blair (+14155550242): answered (62s)\n\
             \x20   +14155550243: rang, no answer\n"
        );
    }

    /// With ring times, each phone also says when it rang, picked up and
    /// ended, counted from when the call's first phone started ringing.
    #[test]
    fn a_call_with_ring_times_says_when_each_phone_rang() {
        let t = |s: &str| -> chrono::DateTime<chrono::Utc> {
            chrono::DateTime::parse_from_rfc3339(&format!("2026-11-21T18:{s}Z"))
                .unwrap()
                .into()
        };
        let call = v1::Call {
            id: "cl_1".into(),
            at: t("05:15"),
            ring_group_id: "rg_1".into(),
            ring_group_name: "Front door".into(),
            caller_number: "+13105550000".into(),
            answered_by: Some("+14155550242".into()),
            answered_by_label: Some("Blair".into()),
            duration_seconds: 74,
            minutes: 2,
            legs: vec![
                v1::CallLeg {
                    phone_number: "+14155550242".into(),
                    label: Some("Blair".into()),
                    outcome: v1::LegOutcome::Connected,
                    minutes: 0,
                    duration_seconds: 62,
                    ringing_at: Some(t("04:01")),
                    answered_at: Some(t("04:08")),
                    ended_at: Some(t("05:10")),
                },
                v1::CallLeg {
                    phone_number: "+14155550243".into(),
                    label: None,
                    outcome: v1::LegOutcome::NoAnswer,
                    minutes: 0,
                    duration_seconds: 0,
                    ringing_at: Some(t("04:03")),
                    answered_at: None,
                    ended_at: Some(t("04:21")),
                },
            ],
        };
        let lines = call_lines(&call);
        let legs: Vec<&str> = lines.lines().skip(1).collect();
        assert_eq!(
            legs,
            [
                "    Blair (+14155550242): answered (62s)  rang 0:00, picked up 0:07, ended 1:09",
                "    +14155550243: rang, no answer  rang 0:02, ended 0:20",
            ]
        );
    }

    /// A calendar event says when in UTC, a whole day by its dates, and an
    /// overlap.
    #[test]
    fn a_calendar_event_says_when_and_how_it_reads() {
        let at = |s: &str| s.parse::<chrono::DateTime<chrono::Utc>>().unwrap();
        let event = |from: &str, to: &str, all_day, overlaps| v1::CalendarEvent {
            starts_at: at(from),
            ends_at: at(to),
            all_day,
            summary: "Smith stay".into(),
            reads: "gate code 1357 (Smith)".into(),
            ignored: false,
            overlaps,
        };
        assert_eq!(
            calendar_event_line(&event(
                "2026-12-05T15:00:00Z",
                "2026-12-05T19:30:00Z",
                false,
                false
            )),
            "  2026-12-05 15:00–19:30 UTC  Smith stay: gate code 1357 (Smith)\n"
        );
        assert_eq!(
            calendar_event_line(&event(
                "2026-12-05T15:00:00Z",
                "2026-12-08T11:00:00Z",
                false,
                true
            )),
            "  2026-12-05 15:00 – 2026-12-08 11:00 UTC  Smith stay: gate code 1357 (Smith) \
             (overlaps another event saying who rings: the later one wins)\n"
        );
        assert_eq!(
            calendar_event_line(&event(
                "2026-12-24T00:00:00Z",
                "2026-12-25T00:00:00Z",
                true,
                false
            )),
            "  2026-12-24 (all day)  Smith stay: gate code 1357 (Smith)\n"
        );
        assert_eq!(
            calendar_event_line(&event(
                "2026-12-24T00:00:00Z",
                "2026-12-27T00:00:00Z",
                true,
                false
            )),
            "  2026-12-24 to 2026-12-26 (all day)  Smith stay: gate code 1357 (Smith)\n"
        );
        assert_eq!(
            calendar_events(&[], 3),
            "  … and 3 more.\n",
            "the events past those listed"
        );
    }

    #[test]
    fn days_read_as_a_mask_with_sunday_as_bit_zero() {
        assert_eq!(parse_days("mon-fri").unwrap(), 0b0111110);
        assert_eq!(parse_days("sat,sun").unwrap(), 0b1000001);
        assert_eq!(
            parse_days("fri-mon").unwrap(),
            0b1100011,
            "a range wraps past Saturday"
        );
        assert_eq!(parse_days("Monday").unwrap(), 0b0000010);
        assert_eq!(parse_days("sun-sat").unwrap(), v1::ALL_DAYS);
        assert_eq!(parse_days("funday").unwrap_err().exit, Exit::Usage);
        assert_eq!(parse_days("m").unwrap_err().exit, Exit::Usage);
        assert_eq!(parse_days(",").unwrap_err().exit, Exit::Usage);
    }

    #[test]
    fn times_read_as_minutes_after_midnight() {
        assert_eq!(parse_time("09:00").unwrap(), 540);
        assert_eq!(parse_time("17:30").unwrap(), 1050);
        assert_eq!(parse_time("24:00").unwrap(), 1440);
        for bad in ["24:01", "9", "12:60", "-1:00", "noon"] {
            assert_eq!(parse_time(bad).unwrap_err().exit, Exit::Usage, "{bad}");
        }
    }
}
