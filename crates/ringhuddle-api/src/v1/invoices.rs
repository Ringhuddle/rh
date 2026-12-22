//! What goes on a ring group's Stripe invoices besides the charge: the
//! account's name and address ("Bill to"), and each ring group's service
//! address. Request and reply bodies of the `/api/v1` operations
//! `invoice_details.*`, `service_address.*` and `invoice.*`; the body of
//! `ring_group.create` ([`CreateRingGroup`](super::CreateRingGroup)) takes a
//! service address too. All are re-exported from [`v1`](super).
//!
//! The limits are Stripe's, where it has one, or ours where it doesn't:
//!
//! - A ring group's service address is printed on its invoices as one
//!   custom field, whose value Stripe caps at 140 characters
//!   ([`MAX_INVOICE_FIELD_VALUE_CHARS`]); the address as one line
//!   ([`PostalAddress::one_line`]) must fit.
//! - The account's address goes to the Stripe customer's `address`, which
//!   documents no length limit; the per-field limits below are generous for
//!   any real address and keep the invoice's "Bill to" block readable.
//! - `country` is ISO 3166-1 alpha-2 (`US`), which Stripe asks for "to
//!   activate some tax features". US-first, but any country is taken.

use super::{Check, FieldError};
use serde::{Deserialize, Serialize};

/// The longest name on the invoice ("Bill to"). Stripe takes up to 256.
pub const MAX_INVOICE_NAME_CHARS: usize = 120;
/// The longest street line.
pub const MAX_LINE_CHARS: usize = 100;
/// The longest city, and the longest state or region.
pub const MAX_CITY_CHARS: usize = 60;
/// The longest ZIP or postal code.
pub const MAX_POSTAL_CODE_CHARS: usize = 20;
/// Stripe's cap on an invoice custom field's value.
pub const MAX_INVOICE_FIELD_VALUE_CHARS: usize = 140;
/// Stripe's cap on an invoice custom field's name.
pub const MAX_INVOICE_FIELD_NAME_CHARS: usize = 40;
/// Stripe's cap on how many custom fields an invoice has.
pub const MAX_INVOICE_FIELDS: usize = 4;

/// A postal address. Blank optional fields are left out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PostalAddress {
    /// A service address only: who or what is there, like the addressee on
    /// an envelope (e.g. `"Smith Auto Repair"`), printed first. Never the
    /// ring group's own name. The account's invoice details leave it out:
    /// their name is `name` beside the address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Street address, PO box or company name. Required.
    pub line1: String,
    /// Apartment, suite, unit or building.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line2: Option<String>,
    /// Required.
    pub city: String,
    /// State, province or region, e.g. `CA`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// ZIP or postal code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub postal_code: Option<String>,
    /// Two-letter country code (ISO 3166-1 alpha-2), e.g. `US`. Required.
    pub country: String,
}

/// `GET /api/v1/invoice-details`, and `PUT` with the same body: the name and
/// postal address the account's Stripe invoices are billed to ("Bill to").
/// They may differ from the card's cardholder and billing address. A `PUT`
/// replaces both; a field left out or `null` is cleared. Invoices already
/// paid keep what they said: the new details show from the next invoice.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InvoiceDetails {
    /// A person's or business's name, e.g. `"Acme Property Management LLC"`.
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub address: Option<PostalAddress>,
}

/// The reply to `PUT /api/v1/invoice-details`: the details as saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InvoiceDetailsSaved {
    pub ok: bool,
    pub name: Option<String>,
    pub address: Option<PostalAddress>,
    #[serde(default)]
    pub dry_run: bool,
}

/// `GET /api/v1/ring-groups/{ring_group_id}/service-address`, and `PUT`
/// with the same body: where the ring group's number is used. Printed,
/// with the number, on the invoices of the group's yearly subscription,
/// from the next one. `null` clears it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ServiceAddress {
    #[serde(default)]
    pub address: Option<PostalAddress>,
}

/// The reply to `PUT /api/v1/ring-groups/{ring_group_id}/service-address`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ServiceAddressSaved {
    pub ok: bool,
    pub ring_group_id: String,
    pub address: Option<PostalAddress>,
    #[serde(default)]
    pub dry_run: bool,
}

/// One paid invoice of a ring group's yearly subscription, as Stripe made
/// it. A finalized invoice can't change: one paid before the account's or
/// the group's details changed still shows the old ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Invoice {
    /// Stripe's invoice id (`in_...`).
    pub id: String,
    /// The number printed on it.
    pub number: Option<String>,
    /// When it was finalized, RFC 3339.
    pub date: String,
    /// What was paid, in cents.
    pub amount_paid_cents: i64,
    /// ISO 4217, lowercase (`usd`).
    pub currency: String,
}

/// `GET /api/v1/ring-groups/{ring_group_id}/invoices`: the group's paid
/// invoices, newest first (up to 50).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Invoices {
    pub ring_group_id: String,
    pub invoices: Vec<Invoice>,
}

/// `GET /api/v1/ring-groups/{ring_group_id}/invoices/{invoice_id}`: one
/// invoice with links to it, fetched from Stripe for this request. The
/// links stop working after a while (at least 10 days); ask again for
/// fresh ones rather than keeping them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InvoiceDownload {
    pub ring_group_id: String,
    pub invoice: Invoice,
    /// The invoice as a PDF.
    pub pdf_url: String,
    /// Stripe's page for the invoice, with the receipt.
    pub page_url: Option<String>,
}

/// Why an address or name was refused: which field, and what's wrong, so
/// the site can say it in the reader's language and the API in English.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddressError {
    pub field: &'static str,
    pub problem: AddressProblem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressProblem {
    /// A required field is blank.
    Missing,
    /// Longer than the field takes.
    TooLong { max: usize },
    /// Not two letters.
    BadCountry,
    /// The whole address, on one line, is longer than an invoice field takes.
    TooLongForInvoice,
    /// A control character or NUL.
    BadCharacter,
}

impl From<AddressError> for FieldError {
    fn from(e: AddressError) -> Self {
        let message = match e.problem {
            AddressProblem::Missing => format!("{} is required", e.field),
            AddressProblem::TooLong { max } => {
                format!("{} is longer than {max} characters", e.field)
            }
            AddressProblem::BadCountry => {
                "country must be a two-letter country code, e.g. US".to_string()
            }
            AddressProblem::TooLongForInvoice => format!(
                "the name and address on one line are longer than the \
                 {MAX_INVOICE_FIELD_VALUE_CHARS} characters an invoice field holds"
            ),
            AddressProblem::BadCharacter => format!("{} contains a control character", e.field),
        };
        FieldError::new(e.field, message)
    }
}

fn err(field: &'static str, problem: AddressProblem) -> AddressError {
    AddressError { field, problem }
}

/// `s` trimmed, or `None` when blank.
fn trimmed(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn text_ok(field: &'static str, s: &str, max: usize) -> Result<(), AddressError> {
    // A newline would break the one-line invoice field and the "Bill to"
    // block alike, so no control character at all, unlike free text.
    if s.chars().any(char::is_control) {
        return Err(err(field, AddressProblem::BadCharacter));
    }
    if s.trim().chars().count() > max {
        return Err(err(field, AddressProblem::TooLong { max }));
    }
    Ok(())
}

impl PostalAddress {
    /// The address with every field trimmed, blank optional ones as `None`
    /// and the country upper-cased: the form it is checked and stored in.
    pub fn normalized(&self) -> Self {
        Self {
            name: self.name.as_deref().and_then(trimmed),
            line1: self.line1.trim().to_string(),
            line2: self.line2.as_deref().and_then(trimmed),
            city: self.city.trim().to_string(),
            state: self.state.as_deref().and_then(trimmed),
            postal_code: self.postal_code.as_deref().and_then(trimmed),
            country: self.country.trim().to_ascii_uppercase(),
        }
    }

    /// Whether every field is blank: a form sent empty, meaning "none".
    pub fn is_blank(&self) -> bool {
        [&self.line1, &self.city, &self.country]
            .iter()
            .all(|s| s.trim().is_empty())
            && [&self.name, &self.line2, &self.state, &self.postal_code]
                .iter()
                .all(|s| s.as_deref().is_none_or(|s| s.trim().is_empty()))
    }

    /// The checks every address passes, in field order.
    pub fn check_address(&self) -> Result<(), AddressError> {
        let a = self.normalized();
        if let Some(name) = &self.name {
            text_ok("name", name, MAX_INVOICE_NAME_CHARS)?;
        }
        text_ok("line1", &self.line1, MAX_LINE_CHARS)?;
        if a.line1.is_empty() {
            return Err(err("line1", AddressProblem::Missing));
        }
        if let Some(l2) = &self.line2 {
            text_ok("line2", l2, MAX_LINE_CHARS)?;
        }
        text_ok("city", &self.city, MAX_CITY_CHARS)?;
        if a.city.is_empty() {
            return Err(err("city", AddressProblem::Missing));
        }
        if let Some(s) = &self.state {
            text_ok("state", s, MAX_CITY_CHARS)?;
        }
        if let Some(p) = &self.postal_code {
            text_ok("postal_code", p, MAX_POSTAL_CODE_CHARS)?;
        }
        if a.country.is_empty() {
            return Err(err("country", AddressProblem::Missing));
        }
        if a.country.len() != 2 || !a.country.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err(err("country", AddressProblem::BadCountry));
        }
        Ok(())
    }

    /// The address on one line, as an invoice custom field shows it, its
    /// name first: `"Smith Auto Repair, 123 Main St, Suite 4, Springfield,
    /// IL 62701, US"`.
    pub fn one_line(&self) -> String {
        let a = self.normalized();
        let region = match (&a.state, &a.postal_code) {
            (Some(s), Some(p)) => Some(format!("{s} {p}")),
            (Some(s), None) => Some(s.clone()),
            (None, Some(p)) => Some(p.clone()),
            (None, None) => None,
        };
        [
            a.name,
            Some(a.line1),
            a.line2,
            Some(a.city),
            region,
            Some(a.country),
        ]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
    }
}

impl InvoiceDetails {
    /// Trimmed, blank as `None`: what is checked, saved and sent to Stripe.
    pub fn normalized(&self) -> Self {
        Self {
            name: self.name.as_deref().and_then(trimmed),
            // No name line: the bill-to's name is `name`.
            address: self
                .address
                .as_ref()
                .map(without_name)
                .filter(|a| !a.is_blank())
                .map(|a| a.normalized()),
        }
    }

    pub fn check_details(&self) -> Result<(), AddressError> {
        if let Some(name) = &self.name {
            text_ok("name", name, MAX_INVOICE_NAME_CHARS)?;
        }
        if let Some(a) = self
            .address
            .as_ref()
            .map(without_name)
            .filter(|a| !a.is_blank())
        {
            a.check_address()?;
        }
        Ok(())
    }
}

/// An address without its name line, as the bill-to has it.
fn without_name(a: &PostalAddress) -> PostalAddress {
    PostalAddress {
        name: None,
        ..a.clone()
    }
}

impl ServiceAddress {
    pub fn normalized(&self) -> Self {
        Self {
            address: self
                .address
                .as_ref()
                .filter(|a| !a.is_blank())
                .map(PostalAddress::normalized),
        }
    }

    pub fn check_service_address(&self) -> Result<(), AddressError> {
        if let Some(a) = self.address.as_ref().filter(|a| !a.is_blank()) {
            a.check_address()?;
            if a.one_line().chars().count() > MAX_INVOICE_FIELD_VALUE_CHARS {
                return Err(err("address", AddressProblem::TooLongForInvoice));
            }
        }
        Ok(())
    }
}

impl Check for InvoiceDetails {
    fn check(&self) -> Result<(), FieldError> {
        self.check_details().map_err(Into::into)
    }
}

impl Check for ServiceAddress {
    fn check(&self) -> Result<(), FieldError> {
        self.check_service_address().map_err(Into::into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v1::CreateRingGroup;

    /// A service address's name prints first, in the one invoice field
    /// whose 140 characters it shares with the address; the bill-to has no
    /// name line (its name is beside the address).
    #[test]
    fn a_service_addresss_name_prints_first_and_counts_toward_the_field() {
        let named = PostalAddress {
            name: Some(" Smith Auto Repair ".into()),
            ..addr()
        };
        assert_eq!(
            named.one_line(),
            "Smith Auto Repair, 123 Main St, Suite 4, Springfield, IL 62701, US"
        );
        let ok = ServiceAddress {
            address: Some(named.clone()),
        };
        assert_eq!(ok.check_service_address(), Ok(()));
        assert_eq!(
            ok.normalized().address.unwrap().name.as_deref(),
            Some("Smith Auto Repair")
        );
        // Each part fits, together they don't.
        let long = ServiceAddress {
            address: Some(PostalAddress {
                name: Some("N".repeat(MAX_INVOICE_NAME_CHARS)),
                ..addr()
            }),
        };
        assert_eq!(
            long.check_service_address().unwrap_err(),
            err("address", AddressProblem::TooLongForInvoice)
        );
        assert!(
            FieldError::from(err("address", AddressProblem::TooLongForInvoice))
                .message
                .contains("name and address")
        );
        let too_long_name = ServiceAddress {
            address: Some(PostalAddress {
                name: Some("N".repeat(MAX_INVOICE_NAME_CHARS + 1)),
                ..addr()
            }),
        };
        assert_eq!(
            too_long_name.check_service_address().unwrap_err().field,
            "name"
        );
        // A name alone is not an address.
        let only_name = ServiceAddress {
            address: Some(PostalAddress {
                name: Some("Smith".into()),
                ..Default::default()
            }),
        };
        assert_eq!(
            only_name.check_service_address().unwrap_err().field,
            "line1"
        );
        // In a new group's body, the name is the service address's, not the
        // group's.
        let req = CreateRingGroup {
            name: "Gate".into(),
            phone_number: "+15105550100".into(),
            service_address: too_long_name.address,
        };
        assert_eq!(req.check().unwrap_err().field, "service_address.name");
        // The bill-to drops it.
        let bill = InvoiceDetails {
            name: Some("Acme".into()),
            address: Some(named),
        };
        assert_eq!(bill.check_details(), Ok(()));
        assert_eq!(bill.normalized().address.unwrap().name, None);
    }

    #[test]
    fn a_new_group_takes_a_service_address_checked_as_the_groups_is() {
        let mut req = CreateRingGroup {
            name: "Front gate".into(),
            phone_number: "+15105550100".into(),
            service_address: None,
        };
        assert_eq!(req.check(), Ok(()));
        assert_eq!(req.area_code(), "510");
        assert_eq!(req.service_address(), None);
        req.service_address = Some(PostalAddress {
            country: " ".into(),
            ..Default::default()
        });
        assert_eq!(req.check(), Ok(()), "blank is none");
        assert_eq!(req.service_address(), None);
        req.service_address = Some(addr());
        assert_eq!(req.check(), Ok(()));
        assert_eq!(req.service_address(), Some(addr().normalized()));
        req.service_address = Some(PostalAddress {
            city: String::new(),
            ..addr()
        });
        assert_eq!(req.check().unwrap_err().field, "city");
        req.phone_number = "510".into();
        assert_eq!(req.check().unwrap_err().field, "phone_number");
        // Without one, the body is the released one's.
        let plain = serde_json::json!({"name": "A", "phone_number": "+15105550100"});
        let read: CreateRingGroup = serde_json::from_value(plain.clone()).unwrap();
        assert_eq!(serde_json::to_value(&read).unwrap(), plain);
    }

    fn addr() -> PostalAddress {
        PostalAddress {
            name: None,
            line1: " 123 Main St ".into(),
            line2: Some("Suite 4".into()),
            city: "Springfield".into(),
            state: Some("IL".into()),
            postal_code: Some("62701".into()),
            country: "us".into(),
        }
    }

    #[test]
    fn an_address_reads_on_one_line_as_an_invoice_shows_it() {
        assert_eq!(
            addr().one_line(),
            "123 Main St, Suite 4, Springfield, IL 62701, US"
        );
        let bare = PostalAddress {
            line2: None,
            state: None,
            postal_code: Some(" ".into()),
            ..addr()
        };
        assert_eq!(bare.one_line(), "123 Main St, Springfield, US");
    }

    #[test]
    fn normalizing_trims_drops_blanks_and_upper_cases_the_country() {
        let a = PostalAddress {
            line2: Some("  ".into()),
            ..addr()
        }
        .normalized();
        assert_eq!(a.line1, "123 Main St");
        assert_eq!(a.line2, None);
        assert_eq!(a.country, "US");
    }

    #[test]
    fn line1_city_and_country_are_required() {
        for (field, a) in [
            (
                "line1",
                PostalAddress {
                    name: None,
                    line1: " ".into(),
                    ..addr()
                },
            ),
            (
                "city",
                PostalAddress {
                    city: "".into(),
                    ..addr()
                },
            ),
            (
                "country",
                PostalAddress {
                    country: "".into(),
                    ..addr()
                },
            ),
        ] {
            assert_eq!(
                a.check_address(),
                Err(AddressError {
                    field,
                    problem: AddressProblem::Missing
                })
            );
        }
        assert_eq!(addr().check_address(), Ok(()));
    }

    #[test]
    fn a_country_is_two_letters() {
        for bad in ["USA", "U", "1A", "Ü S"] {
            let a = PostalAddress {
                country: bad.into(),
                ..addr()
            };
            assert_eq!(
                a.check_address().unwrap_err().problem,
                AddressProblem::BadCountry,
                "{bad}"
            );
        }
        let mexico = PostalAddress {
            country: "mx".into(),
            state: None,
            ..addr()
        };
        assert_eq!(mexico.check_address(), Ok(()));
    }

    #[test]
    fn each_field_has_its_limit_and_no_control_characters() {
        let long = |n| "x".repeat(n);
        let cases = [
            (
                PostalAddress {
                    name: None,
                    line1: long(MAX_LINE_CHARS + 1),
                    ..addr()
                },
                "line1",
                MAX_LINE_CHARS,
            ),
            (
                PostalAddress {
                    line2: Some(long(MAX_LINE_CHARS + 1)),
                    ..addr()
                },
                "line2",
                MAX_LINE_CHARS,
            ),
            (
                PostalAddress {
                    city: long(MAX_CITY_CHARS + 1),
                    ..addr()
                },
                "city",
                MAX_CITY_CHARS,
            ),
            (
                PostalAddress {
                    state: Some(long(MAX_CITY_CHARS + 1)),
                    ..addr()
                },
                "state",
                MAX_CITY_CHARS,
            ),
            (
                PostalAddress {
                    postal_code: Some(long(MAX_POSTAL_CODE_CHARS + 1)),
                    ..addr()
                },
                "postal_code",
                MAX_POSTAL_CODE_CHARS,
            ),
        ];
        for (a, field, max) in cases {
            assert_eq!(
                a.check_address(),
                Err(AddressError {
                    field,
                    problem: AddressProblem::TooLong { max }
                })
            );
        }
        let at_limit = PostalAddress {
            name: None,
            line1: long(MAX_LINE_CHARS),
            ..addr()
        };
        assert_eq!(at_limit.check_address(), Ok(()));
        let newline = PostalAddress {
            name: None,
            line1: "123 Main\nSt".into(),
            ..addr()
        };
        assert_eq!(
            newline.check_address().unwrap_err().problem,
            AddressProblem::BadCharacter
        );
    }

    #[test]
    fn a_service_address_must_fit_one_invoice_field() {
        // Every field within its own limit, the whole too long for Stripe's
        // 140-character custom field.
        let a = PostalAddress {
            name: None,
            line1: "x".repeat(MAX_LINE_CHARS),
            line2: Some("y".repeat(30)),
            ..addr()
        };
        assert_eq!(a.check_address(), Ok(()));
        assert!(a.one_line().chars().count() > MAX_INVOICE_FIELD_VALUE_CHARS);
        let s = ServiceAddress { address: Some(a) };
        assert_eq!(
            s.check_service_address().unwrap_err().problem,
            AddressProblem::TooLongForInvoice
        );
        // The account's address has no such limit: it is Stripe's "Bill to".
        let d = InvoiceDetails {
            name: None,
            address: s.address,
        };
        assert_eq!(d.check_details(), Ok(()));
    }

    #[test]
    fn a_blank_address_means_none_and_passes() {
        let blank = PostalAddress {
            name: None,
            line1: " ".into(),
            line2: Some("".into()),
            city: "".into(),
            state: None,
            postal_code: None,
            country: "  ".into(),
        };
        assert!(blank.is_blank());
        let s = ServiceAddress {
            address: Some(blank.clone()),
        };
        assert_eq!(s.check_service_address(), Ok(()));
        assert_eq!(s.normalized().address, None);
        let d = InvoiceDetails {
            name: Some("  ".into()),
            address: Some(blank),
        };
        assert_eq!(d.check_details(), Ok(()));
        assert_eq!(d.normalized(), InvoiceDetails::default());
    }

    #[test]
    fn the_invoice_name_has_a_limit() {
        let d = InvoiceDetails {
            name: Some("n".repeat(MAX_INVOICE_NAME_CHARS + 1)),
            address: None,
        };
        assert_eq!(
            d.check_details(),
            Err(AddressError {
                field: "name",
                problem: AddressProblem::TooLong {
                    max: MAX_INVOICE_NAME_CHARS
                }
            })
        );
    }

    #[test]
    fn the_api_gets_an_english_field_error() {
        let e: FieldError = AddressError {
            field: "country",
            problem: AddressProblem::BadCountry,
        }
        .into();
        assert_eq!(e.field, "country");
        assert!(e.message.contains("two-letter"));
    }

    #[test]
    fn a_body_without_the_optional_fields_parses() {
        let d: InvoiceDetails = serde_json::from_str("{}").unwrap();
        assert_eq!(d, InvoiceDetails::default());
        let s: ServiceAddress = serde_json::from_str(
            r#"{"address":{"line1":"1 A St","city":"Oakland","country":"US"}}"#,
        )
        .unwrap();
        assert_eq!(s.address.unwrap().postal_code, None);
    }
}
