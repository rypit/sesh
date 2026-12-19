//! google_contacts' seam (constitution VIII; ADR 0046 d2, d4): the one
//! module that holds the People API's host, its scope and its paths. It
//! reaches it through the core's `cx.rest` only, with the person's
//! grant, and maps what comes back.
//!
//! - It sends the requests `contracts/people-api.md` lists and no
//!   other, with only the fields an action's arguments give.
//! - It reads only the mapped fields of a contact. Every word of them
//!   may have been written by someone else: lines are made plain and
//!   cut, an address is returned only when it is shaped like one, and
//!   a kind is one of sesh's own words or nothing.
//! - Of an error it reads the status alone, never its text.

use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Hosts, Outside, Words};
use crate::core::outside::Method;
use crate::core::policy::address;
use crate::core::rest_out::Rest;
use crate::core::text::cut;
use serde_json::{Map, Value, json};

/// Google's People API, unless the operator puts it elsewhere (a test
/// stack's fake).
pub const CONTACTS: Outside = Outside {
    component: "google-contacts",
    hosts: Hosts::At("https://people.googleapis.com"),
    reply_max: 4 << 20,
    secs: 30,
    gap_ms: 0,
};

/// What the project of the person's client must have turned on for this
/// feature, by Google's ids: the People API (specs/096
/// FR-002). The connect card offers Google's page that turns them on.
pub const SERVICES: &[&str] = &["people.googleapis.com"];

/// The one scope: the person's own contacts, read and written. Not
/// "Other contacts", not a directory.
pub const SCOPES: &[&str] = &["https://www.googleapis.com/auth/contacts"];

/// What a list or a search reads of each contact.
pub const LIST: &str = "names,emailAddresses,phoneNumbers,organizations";
/// What one contact's read asks for.
pub const READ: &str = "names,nicknames,emailAddresses,phoneNumbers,addresses,organizations,\
birthdays,biographies,metadata";
/// Only the person's own contacts: never a profile's or a directory's.
const SOURCE: (&str, &str) = ("sources", "READ_SOURCE_TYPE_CONTACT");
/// The person's own contacts, as a group: where an added one goes.
const MINE: &str = "contactGroups/myContacts";

/// The most of any one line (a name, an organisation) returned.
pub const LINE_MAX: usize = 300;
/// The most of a phone number returned.
pub const PHONE_MAX: usize = 60;
/// The most of a postal address returned.
pub const ADDRESS_MAX: usize = 500;
/// The most of a contact's notes returned.
pub const NOTES_MAX: usize = 2000;
/// The most values of one kind (addresses, numbers) returned.
pub const VALUES_MAX: usize = 10;

const CHANGED: Words = Words::new(
    "The contact changed at Google since it was read; nothing was done. Read it again and retry.",
);
const REFUSED: Words = Words::new("Google Contacts refused that; nothing was done.");
const UNREADABLE: Words = Words::new("Google Contacts sent an answer that could not be read.");

/// Whether `s` is a contact's id: `c` and digits. Never `me`, never a
/// profile's number.
pub fn valid_id(s: &str) -> bool {
    let digits = s.strip_prefix('c').unwrap_or("");
    (1..=30).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
}

/// A contact's id as Google named it, if it is one.
fn id_of(p: &Value) -> Option<String> {
    p["resourceName"]
        .as_str()?
        .strip_prefix("people/")
        .filter(|s| valid_id(s))
        .map(str::to_string)
}

/// Whether `t` is shaped like a page token: opaque, printable, bounded.
pub fn page_token(t: &str) -> bool {
    (1..=2000).contains(&t.len())
        && t.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '=' | '+' | '/' | '.' | '~')
        })
}

/// One request with the person's grant: the reply's JSON (an empty
/// object for an empty reply).
async fn ask(
    cx: &Cx<'_>,
    method: Method,
    path: &str,
    query: &[(&str, &str)],
    body: Option<&Value>,
) -> Result<Value, Refusal> {
    let r = cx
        .rest(
            CONTACTS.component,
            Rest {
                method,
                path,
                query,
                json: body,
            },
        )
        .await?;
    if r.success() {
        if r.body.iter().all(u8::is_ascii_whitespace) {
            return Ok(json!({}));
        }
        return r
            .json()
            .filter(Value::is_object)
            .ok_or(Refusal::Outside(UNREADABLE));
    }
    let status = r.json().map(|v| v["error"]["status"].clone());
    Err(match r.status {
        404 => Refusal::NotFound,
        400 if status.is_some_and(|s| s == "FAILED_PRECONDITION") => Refusal::Conflict(CHANGED),
        _ => Refusal::Outside(REFUSED),
    })
}

/// The contacts a search's reply holds.
fn found(r: &Value) -> Vec<Value> {
    r["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| summary(&x["person"]))
        .collect()
}

/// The person's contacts matching `words`, at most `limit`. Google's
/// search answers from a cache it fills lazily and asks for a warm-up
/// first: it is sent only when nothing was found, and the search once
/// more.
pub async fn search(cx: &Cx<'_>, words: &str, limit: u64) -> Result<Vec<Value>, Refusal> {
    const PATH: &str = "/v1/people:searchContacts";
    let size = limit.to_string();
    let query = [("query", words), ("readMask", LIST), ("pageSize", &size)];
    let first = found(&ask(cx, Method::Get, PATH, &query, None).await?);
    if !first.is_empty() {
        return Ok(first);
    }
    let warm = [("query", ""), ("readMask", LIST), ("pageSize", "1")];
    ask(cx, Method::Get, PATH, &warm, None).await?;
    Ok(found(&ask(cx, Method::Get, PATH, &query, None).await?))
}

/// A page of the person's contacts by first name, and the next page's
/// token.
pub async fn list(
    cx: &Cx<'_>,
    limit: u64,
    page: Option<&str>,
) -> Result<(Vec<Value>, Option<String>), Refusal> {
    let size = limit.to_string();
    let mut query = vec![
        ("personFields", LIST),
        ("pageSize", size.as_str()),
        ("sortOrder", "FIRST_NAME_ASCENDING"),
        SOURCE,
    ];
    if let Some(p) = page {
        query.push(("pageToken", p));
    }
    let r = ask(cx, Method::Get, "/v1/people/me/connections", &query, None).await?;
    let contacts = r["connections"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(summary)
        .collect();
    let next = r["nextPageToken"]
        .as_str()
        .filter(|t| page_token(t))
        .map(str::to_string);
    Ok((contacts, next))
}

/// One contact as Google holds it, by an id [`valid_id`] passed. Not
/// found when it has no contact source.
pub async fn read(cx: &Cx<'_>, id: &str) -> Result<Value, Refusal> {
    let path = format!("/v1/people/{id}");
    let p = ask(
        cx,
        Method::Get,
        &path,
        &[("personFields", READ), SOURCE],
        None,
    )
    .await?;
    let is_contact = p["metadata"]["sources"]
        .as_array()
        .is_some_and(|s| s.iter().any(|x| x["type"] == "CONTACT"));
    if id_of(&p).is_none() || !is_contact {
        return Err(Refusal::NotFound);
    }
    Ok(p)
}

/// Creates a contact from `f` among the person's own: its summary.
pub async fn create(cx: &Cx<'_>, f: &Fields<'_>) -> Result<Value, Refusal> {
    let (mut body, _) = person(f, &json!({}));
    body["memberships"] = json!([{"contactGroupMembership": {"contactGroupResourceName": MINE}}]);
    let r = ask(
        cx,
        Method::Post,
        "/v1/people:createContact",
        &[("personFields", LIST)],
        Some(&body),
    )
    .await?;
    summary(&r).ok_or(Refusal::Outside(UNREADABLE))
}

/// Writes `f`'s fields over the contact `was` (a [`read`]'s), with the
/// mark that read gave: its summary. A stale mark is a conflict.
pub async fn update(cx: &Cx<'_>, id: &str, was: &Value, f: &Fields<'_>) -> Result<Value, Refusal> {
    let (mut body, mask) = person(f, was);
    body["resourceName"] = was["resourceName"].clone();
    body["etag"] = was["etag"].clone();
    body["metadata"] = json!({"sources": was["metadata"]["sources"]});
    let path = format!("/v1/people/{id}:updateContact");
    let query = [
        ("updatePersonFields", mask.as_str()),
        ("personFields", LIST),
    ];
    let r = ask(cx, Method::Patch, &path, &query, Some(&body)).await?;
    summary(&r).ok_or(Refusal::Outside(UNREADABLE))
}

/// Deletes the contact.
pub async fn delete(cx: &Cx<'_>, id: &str) -> Result<(), Refusal> {
    let path = format!("/v1/people/{id}:deleteContact");
    ask(cx, Method::Delete, &path, &[], None).await.map(|_| ())
}

// ---------------------------------------------------------------------------
// What is sent

/// A birthday, checked: a month and a day, and a year or none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
    pub year: Option<u16>,
    pub month: u8,
    pub day: u8,
}

/// `YYYY-MM-DD`, or `--MM-DD` for one without a year.
pub fn day(s: &str) -> Option<Day> {
    let (year, rest) = match s.strip_prefix("--") {
        Some(rest) => (None, rest),
        None => {
            let (y, rest) = s.split_once('-')?;
            let ok = y.len() == 4 && y.bytes().all(|b| b.is_ascii_digit());
            (Some(y.parse::<u16>().ok().filter(|y| ok && *y >= 1)?), rest)
        }
    };
    let (m, d) = rest.split_once('-')?;
    let two = |x: &str| x.len() == 2 && x.bytes().all(|b| b.is_ascii_digit());
    if !two(m) || !two(d) {
        return None;
    }
    let (month, day) = (m.parse::<u8>().ok()?, d.parse::<u8>().ok()?);
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then_some(Day { year, month, day })
}

/// What an add or a change gives of a contact, already checked. `None`
/// leaves a field as it is; an empty string or list takes it out.
#[derive(Default)]
pub struct Fields<'a> {
    pub given: Option<&'a str>,
    pub family: Option<&'a str>,
    /// Each as [`address`] gives it.
    pub emails: Option<Vec<String>>,
    pub phones: Option<Vec<&'a str>>,
    pub addresses: Option<Vec<&'a str>>,
    pub organization: Option<&'a str>,
    pub title: Option<&'a str>,
    /// `Some(None)` takes the birthday out.
    pub birthday: Option<Option<Day>>,
    pub notes: Option<&'a str>,
}

/// What Google computes of an item: never sent back.
const COMPUTED: &[&str] = &[
    "metadata",
    "displayName",
    "displayNameLastFirst",
    "unstructuredName",
    "formattedType",
    "canonicalForm",
];

/// The first item of `was[field]` less what Google computes, to set
/// parts of.
fn kept(was: &Value, field: &str) -> Map<String, Value> {
    let mut m = was[field][0].as_object().cloned().unwrap_or_default();
    m.retain(|k, _| !COMPUTED.contains(&k.as_str()));
    m
}

fn set(m: &mut Map<String, Value>, key: &str, v: Option<&str>) {
    match v.map(str::trim) {
        Some("") => {
            m.remove(key);
        }
        Some(s) => {
            m.insert(key.into(), json!(s));
        }
        None => {}
    }
}

/// A single-valued field as it is sent: the item, or no item when
/// nothing is left of it.
fn single(m: Map<String, Value>, needs: &[&str]) -> Value {
    if needs.iter().any(|k| m.contains_key(*k)) {
        json!([m])
    } else {
        json!([])
    }
}

/// A list field as it is sent: the given values in order, each keeping
/// the kind of the item of `was` that holds the same value.
fn listed<S: AsRef<str>>(was: &Value, field: &str, key: &str, values: &[S]) -> Value {
    let held: Vec<&Value> = was[field].as_array().into_iter().flatten().collect();
    values
        .iter()
        .map(|v| {
            let v = v.as_ref().trim();
            let mut item = json!({ key: v });
            let same = held.iter().find(|h| {
                h[key]
                    .as_str()
                    .is_some_and(|x| x.trim().eq_ignore_ascii_case(v))
            });
            if let Some(t) = same.and_then(|h| h["type"].as_str()) {
                item["type"] = json!(t);
            }
            item
        })
        .collect()
}

/// The Person `f` makes of `was` (an empty object for a new contact):
/// only the fields `f` gives, and their names as an update's mask.
pub fn person(f: &Fields<'_>, was: &Value) -> (Value, String) {
    let mut body = Map::new();
    if f.given.is_some() || f.family.is_some() {
        let mut m = kept(was, "names");
        set(&mut m, "givenName", f.given);
        set(&mut m, "familyName", f.family);
        let parts = [
            "givenName",
            "familyName",
            "middleName",
            "honorificPrefix",
            "honorificSuffix",
        ];
        body.insert("names".into(), single(m, &parts));
    }
    if let Some(v) = &f.emails {
        body.insert(
            "emailAddresses".into(),
            listed(was, "emailAddresses", "value", v),
        );
    }
    if let Some(v) = &f.phones {
        body.insert(
            "phoneNumbers".into(),
            listed(was, "phoneNumbers", "value", v),
        );
    }
    if let Some(v) = &f.addresses {
        body.insert(
            "addresses".into(),
            listed(was, "addresses", "formattedValue", v),
        );
    }
    if f.organization.is_some() || f.title.is_some() {
        let mut m = kept(was, "organizations");
        set(&mut m, "name", f.organization);
        set(&mut m, "title", f.title);
        body.insert(
            "organizations".into(),
            single(m, &["name", "title", "department"]),
        );
    }
    if let Some(b) = f.birthday {
        let days = match b {
            Some(d) => {
                let mut date = json!({"month": d.month, "day": d.day});
                if let Some(y) = d.year {
                    date["year"] = json!(y);
                }
                json!([{ "date": date }])
            }
            None => json!([]),
        };
        body.insert("birthdays".into(), days);
    }
    if let Some(n) = f.notes {
        let notes = match n.trim() {
            "" => json!([]),
            n => json!([{"value": n, "contentType": "TEXT_PLAIN"}]),
        };
        body.insert("biographies".into(), notes);
    }
    let mask = body.keys().cloned().collect::<Vec<_>>().join(",");
    (Value::Object(body), mask)
}

// ---------------------------------------------------------------------------
// What is read

/// One line of outside text: no markup's brackets, single-spaced, cut.
fn line(v: &Value, max: usize) -> Option<String> {
    let s: String = v
        .as_str()?
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>') || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    (!s.is_empty()).then(|| cut(&s, max))
}

/// A kind in sesh's own words, or none: a custom one is outside text.
fn kind(v: &Value, known: &[&'static str]) -> Option<&'static str> {
    let t = v.as_str()?;
    known.iter().copied().find(|k| k.eq_ignore_ascii_case(t))
}

const PLACES: &[&str] = &["home", "work", "other"];
const PHONES: &[&str] = &["home", "work", "mobile", "main", "other"];

fn items<'v>(p: &'v Value, field: &str) -> impl Iterator<Item = &'v Value> {
    p[field].as_array().into_iter().flatten()
}

/// The contact's mail addresses, numbers and postal addresses, each
/// with its kind.
fn emails(p: &Value) -> Vec<(String, Option<&'static str>)> {
    items(p, "emailAddresses")
        .filter_map(|e| {
            Some((
                address(e["value"].as_str()?.trim())?,
                kind(&e["type"], PLACES),
            ))
        })
        .take(VALUES_MAX)
        .collect()
}

fn phones(p: &Value) -> Vec<(String, Option<&'static str>)> {
    items(p, "phoneNumbers")
        .filter_map(|e| Some((line(&e["value"], PHONE_MAX)?, kind(&e["type"], PHONES))))
        .take(VALUES_MAX)
        .collect()
}

fn name(p: &Value) -> Option<String> {
    let n = &p["names"][0];
    line(&n["displayName"], LINE_MAX).or_else(|| {
        let parts: Vec<String> = ["givenName", "familyName"]
            .iter()
            .filter_map(|k| line(&n[*k], LINE_MAX))
            .collect();
        (!parts.is_empty()).then(|| cut(&parts.join(" "), LINE_MAX))
    })
}

fn values(v: Vec<(String, Option<&'static str>)>) -> Vec<String> {
    v.into_iter().map(|(x, _)| x).collect()
}

/// A contact as `find` lists it. `None` when its id isn't one.
pub fn summary(p: &Value) -> Option<Value> {
    Some(json!({
        "id": id_of(p)?,
        "name": name(p),
        "emails": values(emails(p)),
        "phones": values(phones(p)),
        "organization": line(&p["organizations"][0]["name"], LINE_MAX),
    }))
}

/// A contact as `get` returns it. `None` when its id isn't one.
pub fn whole(p: &Value) -> Option<Value> {
    let kinded = |v: Vec<(String, Option<&'static str>)>| -> Vec<Value> {
        v.into_iter()
            .map(|(value, kind)| json!({"value": value, "kind": kind}))
            .collect()
    };
    let addresses: Vec<(String, Option<&'static str>)> = items(p, "addresses")
        .filter_map(|a| {
            Some((
                line(&a["formattedValue"], ADDRESS_MAX)?,
                kind(&a["type"], PLACES),
            ))
        })
        .take(VALUES_MAX)
        .collect();
    let d = &p["birthdays"][0]["date"];
    let birthday = match (d["year"].as_u64(), d["month"].as_u64(), d["day"].as_u64()) {
        (y, Some(m @ 1..=12), Some(day @ 1..=31)) => {
            Some(match y.filter(|y| (1..=9999).contains(y)) {
                Some(y) => format!("{y:04}-{m:02}-{day:02}"),
                None => format!("--{m:02}-{day:02}"),
            })
        }
        _ => None,
    };
    let n = &p["names"][0];
    let o = &p["organizations"][0];
    Some(json!({
        "id": id_of(p)?,
        "name": name(p),
        "given": line(&n["givenName"], LINE_MAX),
        "family": line(&n["familyName"], LINE_MAX),
        "nickname": line(&p["nicknames"][0]["value"], LINE_MAX),
        "emails": kinded(emails(p)),
        "phones": kinded(phones(p)),
        "addresses": kinded(addresses),
        "organization": line(&o["name"], LINE_MAX),
        "title": line(&o["title"], LINE_MAX),
        "birthday": birthday,
        "notes": p["biographies"][0]["value"].as_str().map(|s| cut(s, NOTES_MAX)),
    }))
}

/// What an ask says a contact is: its name, its mail addresses and its
/// numbers, each on one line.
pub fn named(p: &Value) -> (Option<String>, Option<String>, Option<String>) {
    let joined = |v: Vec<String>| (!v.is_empty()).then(|| v.join(", "));
    (
        name(p).or_else(|| line(&p["organizations"][0]["name"], LINE_MAX)),
        joined(values(emails(p))),
        joined(values(phones(p))),
    )
}
