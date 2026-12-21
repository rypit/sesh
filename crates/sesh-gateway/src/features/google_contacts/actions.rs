//! google_contacts' handlers: each checks its typed arguments, makes
//! its requests through the seam and maps the result.
//!
//! - A change sends only the fields its arguments give. `change` reads
//!   the contact first and writes with the mark that read gave, so it
//!   never overwrites what it didn't read.
//! - A check reaches nothing outside: a check that met a missing grant
//!   would refuse where the person should be shown how to connect.

use super::client::{self, Fields};
use crate::core::cx::{Cx, Outcome, Refusal};
use crate::core::declare::{Described, Knows, Now, Shows, Words};
use crate::core::input::NoArgs;
use crate::core::policy::address;
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

/// `find`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Find {
    /// The start of a name, address, number or organisation. Left out: all, by first name.
    #[schemars(length(min = 1, max = 100))]
    pub words: Option<String>,
    /// At most this many (10 if left out).
    #[schemars(range(min = 1, max = 20))]
    pub limit: Option<u64>,
    /// The `next` a call without words gave.
    #[schemars(length(min = 1, max = 2000))]
    pub page: Option<String>,
}

/// One contact's arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ById {
    #[schemars(length(min = 2, max = 31))]
    pub id: String,
}

/// A contact to add.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct New {
    #[schemars(length(min = 1, max = 100))]
    pub given: Option<String>,
    #[schemars(length(min = 1, max = 100))]
    pub family: Option<String>,
    /// Plain mail addresses.
    #[schemars(length(max = 10), inner(length(min = 3, max = 254)))]
    pub emails: Option<Vec<String>>,
    #[schemars(length(max = 10), inner(length(min = 2, max = 40)))]
    pub phones: Option<Vec<String>>,
    /// Postal addresses, one line each.
    #[schemars(length(max = 10), inner(length(min = 1, max = 300)))]
    pub addresses: Option<Vec<String>>,
    #[schemars(length(min = 1, max = 200))]
    pub organization: Option<String>,
    /// Their job there.
    #[schemars(length(min = 1, max = 200))]
    pub title: Option<String>,
    /// `YYYY-MM-DD`, or `--MM-DD` with no year.
    #[schemars(length(min = 1, max = 40))]
    pub birthday: Option<String>,
    #[schemars(length(min = 1, max = 2000))]
    pub notes: Option<String>,
}

/// What to change of a contact: only what is given changes. A list
/// replaces the whole list; an empty text or list takes the field out.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Change {
    #[schemars(length(min = 2, max = 31))]
    pub id: String,
    #[schemars(length(max = 100))]
    pub given: Option<String>,
    #[schemars(length(max = 100))]
    pub family: Option<String>,
    /// All its mail addresses.
    #[schemars(length(max = 10), inner(length(min = 3, max = 254)))]
    pub emails: Option<Vec<String>>,
    /// All its numbers.
    #[schemars(length(max = 10), inner(length(min = 2, max = 40)))]
    pub phones: Option<Vec<String>>,
    /// All its postal addresses, one line each.
    #[schemars(length(max = 10), inner(length(min = 1, max = 300)))]
    pub addresses: Option<Vec<String>>,
    #[schemars(length(max = 200))]
    pub organization: Option<String>,
    #[schemars(length(max = 200))]
    pub title: Option<String>,
    /// `YYYY-MM-DD`, or `--MM-DD` with no year.
    #[schemars(length(max = 40))]
    pub birthday: Option<String>,
    #[schemars(length(max = 2000))]
    pub notes: Option<String>,
}

const BAD_ID: Words = Words::new("That is not a contact's id; google_contacts.find gives the ids.");
const BAD_PAGE: Words = Words::new("That is not a page google_contacts.find gave.");
const PAGE_OF_WORDS: Words = Words::new("A search has no pages: give words or a page, not both.");
const BAD_ADDRESS: Words =
    Words::new("Each of emails is one plain mail address, like name@example.org.");
const BAD_DAY: Words = Words::new("A birthday is written YYYY-MM-DD, or --MM-DD without a year.");
const BAD_LINE: Words =
    Words::new("A name, number, address, organisation or title is one line of plain text.");
const BAD_PHONE: Words = Words::new("A phone number holds digits.");
const NOTHING_NEW: Words = Words::new(
    "A contact needs a name, an organisation, a mail address or a number. Nothing was added.",
);
const NOTHING_CHANGED: Words = Words::new("Nothing to change was given; nothing was done.");
const UNREADABLE: Words = Words::new("Google Contacts sent an answer that could not be read.");

fn id(s: &str) -> Result<(), Refusal> {
    if client::valid_id(s) {
        Ok(())
    } else {
        Err(Refusal::Invalid(BAD_ID))
    }
}

/// One line of an argument: no control character (so no second line).
fn one_line(s: &Option<String>) -> Result<Option<&str>, Refusal> {
    match s.as_deref() {
        Some(x) if x.chars().any(char::is_control) => Err(Refusal::Invalid(BAD_LINE)),
        x => Ok(x),
    }
}

fn lines(v: &Option<Vec<String>>, digits: bool) -> Result<Option<Vec<&str>>, Refusal> {
    let Some(v) = v else { return Ok(None) };
    v.iter()
        .map(|s| {
            if s.chars().any(char::is_control) || s.trim().is_empty() {
                Err(Refusal::Invalid(BAD_LINE))
            } else if digits && !s.chars().any(|c| c.is_ascii_digit()) {
                Err(Refusal::Invalid(BAD_PHONE))
            } else {
                Ok(s.as_str())
            }
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

/// The arguments both changes share, as the seam takes them. An empty
/// birthday takes it out.
#[allow(clippy::too_many_arguments)]
fn fields<'a>(
    given: &'a Option<String>,
    family: &'a Option<String>,
    emails: &'a Option<Vec<String>>,
    phones: &'a Option<Vec<String>>,
    addresses: &'a Option<Vec<String>>,
    organization: &'a Option<String>,
    title: &'a Option<String>,
    birthday: &'a Option<String>,
    notes: &'a Option<String>,
) -> Result<Fields<'a>, Refusal> {
    let emails = match emails {
        Some(v) => Some(
            v.iter()
                .map(|s| address(s.trim()).ok_or(Refusal::Invalid(BAD_ADDRESS)))
                .collect::<Result<Vec<_>, _>>()?,
        ),
        None => None,
    };
    let birthday = match birthday.as_deref().map(str::trim) {
        None => None,
        Some("") => Some(None),
        Some(d) => Some(Some(client::day(d).ok_or(Refusal::Invalid(BAD_DAY))?)),
    };
    Ok(Fields {
        given: one_line(given)?,
        family: one_line(family)?,
        emails,
        phones: lines(phones, true)?,
        addresses: lines(addresses, false)?,
        organization: one_line(organization)?,
        title: one_line(title)?,
        birthday,
        notes: notes.as_deref(),
    })
}

fn of_new(a: &New) -> Result<Fields<'_>, Refusal> {
    let f = fields(
        &a.given,
        &a.family,
        &a.emails,
        &a.phones,
        &a.addresses,
        &a.organization,
        &a.title,
        &a.birthday,
        &a.notes,
    )?;
    let said = |s: Option<&str>| s.is_some_and(|x| !x.trim().is_empty());
    let known = said(f.given)
        || said(f.family)
        || said(f.organization)
        || f.emails.as_ref().is_some_and(|v| !v.is_empty())
        || f.phones.as_ref().is_some_and(|v| !v.is_empty());
    if known {
        Ok(f)
    } else {
        Err(Refusal::Invalid(NOTHING_NEW))
    }
}

fn of_change(a: &Change) -> Result<Fields<'_>, Refusal> {
    id(&a.id)?;
    let f = fields(
        &a.given,
        &a.family,
        &a.emails,
        &a.phones,
        &a.addresses,
        &a.organization,
        &a.title,
        &a.birthday,
        &a.notes,
    )?;
    let any = f.given.is_some()
        || f.family.is_some()
        || f.emails.is_some()
        || f.phones.is_some()
        || f.addresses.is_some()
        || f.organization.is_some()
        || f.title.is_some()
        || f.birthday.is_some()
        || f.notes.is_some();
    if any {
        Ok(f)
    } else {
        Err(Refusal::Invalid(NOTHING_CHANGED))
    }
}

pub fn find<'a>(cx: &'a mut Cx<'_>, a: Find) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let limit = a.limit.unwrap_or(10);
        let words = a.words.as_deref().map(str::trim).filter(|w| !w.is_empty());
        if a.page.as_deref().is_some_and(|p| !client::page_token(p)) {
            return Err(Refusal::Invalid(BAD_PAGE));
        }
        let (contacts, next) = match (words, a.page.as_deref()) {
            (Some(_), Some(_)) => return Err(Refusal::Invalid(PAGE_OF_WORDS)),
            (Some(w), None) => (client::search(cx, w, limit).await?, None),
            (None, page) => client::list(cx, limit, page).await?,
        };
        let contacts: Vec<_> = contacts.into_iter().take(limit as usize).collect();
        Ok(Outcome::result(json!({"contacts": contacts, "next": next})))
    })
}

pub fn get<'a>(cx: &'a mut Cx<'_>, a: ById) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        id(&a.id)?;
        let p = client::read(cx, &a.id).await?;
        client::whole(&p)
            .map(Outcome::result)
            .ok_or(Refusal::Outside(UNREADABLE))
    })
}

pub fn status<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let s = cx.grant().status().await?;
        Ok(Outcome::result(
            json!({"client": s.client, "connected": s.connected}),
        ))
    })
}

pub fn check_add<'a>(_: &'a mut Cx<'_>, a: New) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { of_new(&a).map(|_| ()) })
}

pub fn add<'a>(cx: &'a mut Cx<'_>, a: New) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let f = of_new(&a)?;
        let made = client::create(cx, &f).await?;
        Ok(Outcome::result(json!({ "added": made })).made_id(&made))
    })
}

pub fn check_change<'a>(_: &'a mut Cx<'_>, a: Change) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { of_change(&a).map(|_| ()) })
}

pub fn change<'a>(cx: &'a mut Cx<'_>, a: Change) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let f = of_change(&a)?;
        let was = client::read(cx, &a.id).await?;
        let now = client::update(cx, &a.id, &was, &f).await?;
        Ok(Outcome::result(json!({ "changed": now })).made_id(&now))
    })
}

pub fn check_remove<'a>(_: &'a mut Cx<'_>, a: ById) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { id(&a.id) })
}

pub fn remove<'a>(cx: &'a mut Cx<'_>, a: ById) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        id(&a.id)?;
        client::delete(cx, &a.id).await?;
        Ok(Outcome::result(json!({"removed": a.id})))
    })
}

fn described(label: &'static str, value: Option<String>) -> Described {
    Described {
        label: Words::new(label),
        value: value.unwrap_or_default(),
        kind: Shows::Line,
    }
}

/// The contact an ask is about, as Google names it now: read as the
/// person when their card is drawn.
async fn about(cx: &Cx<'_>, contact: &str) -> Result<Vec<Described>, Refusal> {
    id(contact)?;
    let p = client::read(cx, contact).await?;
    let (name, mail, phone) = client::named(&p);
    Ok(vec![
        described("Contact", name),
        described("Mail now", mail),
        described("Phone now", phone),
    ])
}

pub fn about_change<'a>(
    cx: &'a mut Cx<'_>,
    a: Change,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move { about(cx, &a.id).await })
}

pub fn about_remove<'a>(
    cx: &'a mut Cx<'_>,
    a: ById,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move { about(cx, &a.id).await })
}

/// What a listed change of a contact changes now (specs/100): the
/// contact's name and, for each field the change gives, what the contact
/// holds of it, read as the person when the list is closed and again
/// before the row is made.
pub fn now_change<'a>(cx: &'a mut Cx<'_>, a: Change) -> BoxFuture<'a, Result<Now, Refusal>> {
    Box::pin(async move {
        id(&a.id)?;
        let p = client::read(cx, &a.id).await?;
        let w = client::whole(&p).unwrap_or(Value::Null);
        let given: [(&str, bool); 9] = [
            ("given", a.given.is_some()),
            ("family", a.family.is_some()),
            ("organization", a.organization.is_some()),
            ("title", a.title.is_some()),
            ("phones", a.phones.is_some()),
            ("emails", a.emails.is_some()),
            ("addresses", a.addresses.is_some()),
            ("birthday", a.birthday.is_some()),
            ("notes", a.notes.is_some()),
        ];
        let fields = given
            .into_iter()
            .filter(|(_, g)| *g)
            .map(|(k, _)| {
                let v = match &w[k] {
                    Value::String(s) => s.clone(),
                    Value::Array(xs) => xs
                        .iter()
                        .filter_map(|x| x["value"].as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                    _ => String::new(),
                };
                (k.to_string(), v)
            })
            .collect();
        Ok(Now {
            title: w["name"].as_str().unwrap_or_default().to_string(),
            fields,
        })
    })
}

/// What a listed add is: a new contact, by the name it is given.
pub fn now_add<'a>(_: &'a mut Cx<'_>, a: New) -> BoxFuture<'a, Result<Now, Refusal>> {
    Box::pin(async move {
        let name = [a.given.as_deref(), a.family.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        let title = if name.is_empty() {
            a.organization.unwrap_or_default()
        } else {
            name
        };
        Ok(Now {
            title,
            fields: vec![],
        })
    })
}

/// What the core asks this feature (`core/known.rs`; specs/088): which
/// addresses are the person's contacts. Each is searched for by itself,
/// with the person's own grant, and is known only where a contact's own
/// address is it exactly, case aside. Nothing else of a contact leaves.
pub struct Known;

pub static KNOWN: Known = Known;

impl Knows for Known {
    fn known<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        addresses: &'a [String],
    ) -> BoxFuture<'a, Result<Vec<bool>, Refusal>> {
        Box::pin(async move {
            let mut out = Vec::with_capacity(addresses.len());
            for a in addresses {
                let Some(a) = address(a.trim()).map(|a| a.to_ascii_lowercase()) else {
                    out.push(false);
                    continue;
                };
                let found = client::search(cx, &a, 10).await?;
                out.push(found.iter().any(|c| {
                    c["emails"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|e| e.as_str())
                        .any(|e| e.eq_ignore_ascii_case(&a))
                }));
            }
            Ok(out)
        })
    }
}
