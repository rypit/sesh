//! google_calendar's handlers: each checks its typed arguments, makes
//! one tool call through the seam and maps the result.
//!
//! A time is a local date and time with no offset (`2026-04-30T10:00`),
//! beside an optional IANA zone, as the server takes them. With none
//! named, the person's zone in sesh is sent (specs/124 FR-019), so "noon"
//! said in Lisbon is noon in Lisbon; with none given there either, the
//! server uses the calendar's own.

use super::client::{self, arguments};
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use sesh_gateway_core::cx::{Cx, Outcome, Refusal};
use sesh_gateway_core::declare::{Described, Shows, Words};
use sesh_gateway_core::input::NoArgs;
use sesh_gateway_core::known::KNOWN_MAX;
use sesh_gateway_core::policy;

/// `events`' arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Events {
    /// From when (now if left out).
    #[schemars(length(min = 1, max = 40))]
    pub from: Option<String>,
    /// Until when (a week after `from` if left out).
    #[schemars(length(min = 1, max = 40))]
    pub to: Option<String>,
    /// The time zone the times are in: only when the person named one.
    #[schemars(length(min = 1, max = 64))]
    pub zone: Option<String>,
    /// The calendar's id (the person's main calendar if left out).
    #[schemars(length(min = 1, max = 254))]
    pub calendar: Option<String>,
    /// Only events with all of these words.
    #[schemars(length(min = 1, max = 200))]
    pub words: Option<String>,
    /// At most this many (10 if left out).
    #[schemars(range(min = 1, max = 50))]
    pub limit: Option<u64>,
}

/// One event's arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ById {
    /// The event's id.
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    /// Its calendar's id (the person's main calendar if left out).
    #[schemars(length(min = 1, max = 254))]
    pub calendar: Option<String>,
}

/// `find`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Find {
    #[schemars(length(min = 1, max = 200))]
    pub query: String,
    /// At most this many (10 if left out).
    #[schemars(range(min = 1, max = 50))]
    pub limit: Option<u64>,
}

/// `free`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Free {
    /// From when: a local date and time, 2026-04-30T09:00.
    #[schemars(length(min = 1, max = 40))]
    pub from: String,
    /// Until when.
    #[schemars(length(min = 1, max = 40))]
    pub to: String,
    /// The time zone the times are in, an IANA name: only when the
    /// person named one.
    #[schemars(length(min = 1, max = 64))]
    pub zone: Option<String>,
    /// How long a free time must be, in minutes (30 if left out).
    #[schemars(range(min = 5, max = 1440))]
    pub minutes: Option<u64>,
    /// Other people who must be free too, by email address.
    #[schemars(length(max = 20), inner(length(min = 3, max = 254)))]
    pub people: Option<Vec<String>>,
}

/// `add`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Add {
    #[schemars(length(min = 1, max = 300))]
    pub title: String,
    /// When it starts: a local date and time, 2026-04-30T10:00.
    #[schemars(length(min = 1, max = 40))]
    pub start: String,
    /// When it ends.
    #[schemars(length(min = 1, max = 40))]
    pub end: String,
    /// The time zone the times are in, an IANA name: only when the
    /// person named one.
    #[schemars(length(min = 1, max = 64))]
    pub zone: Option<String>,
    /// It takes whole days: start at midnight of the first, end at
    /// midnight after the last.
    pub all_day: Option<bool>,
    /// The calendar's id (the person's main calendar if left out).
    #[schemars(length(min = 1, max = 254))]
    pub calendar: Option<String>,
    /// Notes, as plain text.
    #[schemars(length(min = 1, max = 4000))]
    pub notes: Option<String>,
    /// Where it is.
    #[schemars(length(min = 1, max = 300))]
    pub place: Option<String>,
    /// People to invite, by email address. Google emails each of them.
    #[schemars(length(max = 20), inner(length(min = 3, max = 254)))]
    pub people: Option<Vec<String>>,
    /// How it repeats: RFC 5545 lines (RRULE:FREQ=WEEKLY;BYDAY=MO).
    #[schemars(length(max = 4), inner(length(min = 6, max = 300)))]
    pub repeats: Option<Vec<String>>,
}

/// `change`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Change {
    /// The event's id.
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    /// Its calendar's id (the person's main calendar if left out).
    #[schemars(length(min = 1, max = 254))]
    pub calendar: Option<String>,
    #[schemars(length(min = 1, max = 300))]
    pub title: Option<String>,
    /// A new start: a local date and time.
    #[schemars(length(min = 1, max = 40))]
    pub start: Option<String>,
    /// A new end.
    #[schemars(length(min = 1, max = 40))]
    pub end: Option<String>,
    /// The time zone the times are in: only when the person named one.
    #[schemars(length(min = 1, max = 64))]
    pub zone: Option<String>,
    /// Make it take whole days (with a new start and end).
    pub all_day: Option<bool>,
    /// New notes, as plain text.
    #[schemars(length(min = 1, max = 4000))]
    pub notes: Option<String>,
    /// A new place.
    #[schemars(length(min = 1, max = 300))]
    pub place: Option<String>,
    /// People to invite, by email address. Google emails each of them.
    #[schemars(length(max = 20), inner(length(min = 3, max = 254)))]
    pub invite: Option<Vec<String>>,
    /// People to take off the event, by email address.
    #[schemars(length(max = 20), inner(length(min = 3, max = 254)))]
    pub uninvite: Option<Vec<String>>,
}

/// The person's answer to an invitation.
#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    Yes,
    No,
    Maybe,
}

/// `respond`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Respond {
    /// The event's id.
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    /// Its calendar's id (the person's main calendar if left out).
    #[schemars(length(min = 1, max = 254))]
    pub calendar: Option<String>,
    pub answer: Answer,
    /// A few words for the organizer.
    #[schemars(length(min = 1, max = 500))]
    pub comment: Option<String>,
}

const BAD_TIME: Words = Words::new(
    "A time is a local date and time with no offset, like 2026-04-30T10:00; put a time zone in zone.",
);
const BAD_SPAN: Words = Words::new("The end must be after the start.");
const BAD_ZONE: Words = Words::new("zone must be an IANA time zone name, like Europe/Zurich.");
const BAD_ID: Words =
    Words::new("That is not an event's id; google_calendar.events gives the ids.");
const BAD_CALENDAR: Words =
    Words::new("That is not a calendar's id; google_calendar.calendars gives the ids.");
const BAD_ADDRESS: Words = Words::new("Each person is one plain email address, in ASCII letters.");
const BAD_REPEATS: Words =
    Words::new("repeats holds RFC 5545 lines, each starting RRULE:, RDATE: or EXDATE:.");
const NO_CHANGE: Words = Words::new("Nothing to change was given; nothing was done.");
const WHOLE_DAYS: Words = Words::new("all_day needs a new start and end.");
const UNREADABLE: Words = Words::new("The calendar service sent an answer that could not be read.");

/// A local date and time with no offset, as the server takes it.
fn time(s: &str) -> Result<jiff::civil::DateTime, Refusal> {
    let plain = matches!(s.len(), 16 | 19)
        && s.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | ':' | 'T'));
    plain
        .then(|| s.parse::<jiff::civil::DateTime>().ok())
        .flatten()
        .ok_or(Refusal::Invalid(BAD_TIME))
}

/// A start and an end, each a time when given, in order when both are.
fn span(start: Option<&str>, end: Option<&str>) -> Result<(), Refusal> {
    let s = start.map(time).transpose()?;
    let e = end.map(time).transpose()?;
    match (s, e) {
        (Some(s), Some(e)) if e <= s => Err(Refusal::Invalid(BAD_SPAN)),
        _ => Ok(()),
    }
}

fn zone(z: Option<&str>) -> Result<(), Refusal> {
    let ok = |z: &str| {
        z.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            && z.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '+'))
    };
    match z {
        Some(z) if !ok(z) => Err(Refusal::Invalid(BAD_ZONE)),
        _ => Ok(()),
    }
}

fn event_id(id: &str) -> Result<(), Refusal> {
    let ok = id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '@' | '.'));
    if ok {
        Ok(())
    } else {
        Err(Refusal::Invalid(BAD_ID))
    }
}

/// One plain email address, as mail rules read it (`policy::address`):
/// ASCII only, so a look-alike letter can't pass for another's address.
fn address(a: &str) -> bool {
    policy::address(a).is_some()
}

fn addresses(list: Option<&[String]>) -> Result<(), Refusal> {
    if list.into_iter().flatten().all(|a| address(a)) {
        Ok(())
    } else {
        Err(Refusal::Invalid(BAD_ADDRESS))
    }
}

/// A calendar's id: `primary`, or the address Google names it by.
fn calendar(c: Option<&str>) -> Result<(), Refusal> {
    match c {
        Some(c) if c != "primary" && !address(c) => Err(Refusal::Invalid(BAD_CALENDAR)),
        _ => Ok(()),
    }
}

fn by_id(a: &ById) -> Result<Value, Refusal> {
    event_id(&a.id)?;
    calendar(a.calendar.as_deref())?;
    Ok(arguments(vec![
        ("eventId", Some(json!(a.id))),
        ("calendarId", a.calendar.as_ref().map(|c| json!(c))),
    ]))
}

/// The most people an ask's card names one by one.
const PEOPLE_SHOWN: usize = 8;

/// What a change, a removal or an answer is about (specs/071, threat
/// model F17): the event as Google has it, read as the person when their
/// card is drawn, never as the call names it. Its title, when it is, who
/// organizes it and who else is on it.
async fn about_event(
    cx: &Cx<'_>,
    id: &str,
    calendar: Option<&str>,
) -> Result<Vec<Described>, Refusal> {
    let args = by_id(&ById {
        id: id.to_string(),
        calendar: calendar.map(str::to_string),
    })?;
    let r = client::call(cx, client::GET_EVENT, args).await?;
    let raw = if r["event"].is_object() {
        &r["event"]
    } else {
        &r
    };
    let e = one(&r, calendar)?;
    let line = |label: &'static str, value: String| Described {
        label: Words::new(label),
        value,
        kind: Shows::Line,
    };
    let organizer = client::organizer(raw);
    let people: Vec<&str> = e["people"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["address"].as_str())
        .filter(|a| Some(*a) != organizer.as_deref())
        .collect();
    let mut shown = people
        .iter()
        .take(PEOPLE_SHOWN)
        .copied()
        .collect::<Vec<_>>()
        .join(", ");
    if people.len() > PEOPLE_SHOWN {
        shown.push_str(&format!(", +{}", people.len() - PEOPLE_SHOWN));
    }
    let when = match (e["start"].as_str(), e["end"].as_str()) {
        (Some(s), Some(t)) => format!("{s} – {t}"),
        (Some(s), None) => s.to_string(),
        _ => String::new(),
    };
    Ok([
        ("Event", e["title"].as_str().unwrap_or_default().to_string()),
        ("When", when),
        ("Organizer", organizer.unwrap_or_default()),
        ("People on it", shown),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .map(|(l, v)| line(l, v))
    .collect())
}

/// The row naming who is being invited and isn't among the person's
/// contacts (specs/088, threat model F17), when a feature the agent is
/// granted keeps them; none when it can't say or everyone is one. The
/// card shows every invitee anyway.
async fn strangers(cx: &Cx<'_>, invited: Option<&[String]>) -> Option<Described> {
    let invited = invited.filter(|p| !p.is_empty())?;
    let mut not = vec![];
    for some in invited.chunks(KNOWN_MAX) {
        let known = cx.known(some).await?;
        not.extend(
            some.iter()
                .zip(known)
                .filter(|(_, k)| !k)
                .map(|(a, _)| a.as_str()),
        );
    }
    (!not.is_empty()).then(|| Described {
        label: Words::new("Not in your contacts"),
        value: not.join(", "),
        kind: Shows::Line,
    })
}

pub fn about_add<'a>(cx: &'a mut Cx<'_>, a: Add) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        Ok(strangers(cx, a.people.as_deref())
            .await
            .into_iter()
            .collect())
    })
}

pub fn about_change<'a>(
    cx: &'a mut Cx<'_>,
    a: Change,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let mut rows = about_event(cx, &a.id, a.calendar.as_deref()).await?;
        rows.extend(strangers(cx, a.invite.as_deref()).await);
        Ok(rows)
    })
}

pub fn about_by_id<'a>(
    cx: &'a mut Cx<'_>,
    a: ById,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move { about_event(cx, &a.id, a.calendar.as_deref()).await })
}

pub fn about_respond<'a>(
    cx: &'a mut Cx<'_>,
    a: Respond,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move { about_event(cx, &a.id, a.calendar.as_deref()).await })
}

/// The result as one event, or a refusal when it isn't one.
fn one(r: &Value, calendar: Option<&str>) -> Result<Value, Refusal> {
    // A change's result is the event, bare or under `event`.
    let e = if r["event"].is_object() {
        &r["event"]
    } else {
        r
    };
    if e["id"].is_string() {
        Ok(client::event(e, calendar))
    } else {
        Err(Refusal::Outside(UNREADABLE))
    }
}

pub fn calendars<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let r = client::call(
            cx,
            client::LIST_CALENDARS,
            json!({"pageSize": client::CALENDARS_MAX}),
        )
        .await?;
        Ok(Outcome::result(client::calendars(&r)))
    })
}

pub fn events<'a>(cx: &'a mut Cx<'_>, a: Events) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        span(a.from.as_deref(), a.to.as_deref())?;
        zone(a.zone.as_deref())?;
        calendar(a.calendar.as_deref())?;
        let limit = a.limit.unwrap_or(10);
        let tz = zone_or_persons(a.zone.as_ref(), cx);
        let r = client::call(
            cx,
            client::LIST_EVENTS,
            arguments(vec![
                ("calendarId", a.calendar.as_ref().map(|c| json!(c))),
                ("startTime", a.from.map(|t| json!(t))),
                ("endTime", a.to.map(|t| json!(t))),
                ("timeZone", tz.map(|z| json!(z))),
                ("fullText", a.words.map(|w| json!(w))),
                ("pageSize", Some(json!(limit))),
                ("orderBy", Some(json!("startTime"))),
            ]),
        )
        .await?;
        Ok(Outcome::result(client::events(
            &r,
            a.calendar.as_deref(),
            limit as usize,
        )))
    })
}

pub fn event<'a>(cx: &'a mut Cx<'_>, a: ById) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let r = client::call(cx, client::GET_EVENT, by_id(&a)?).await?;
        Ok(Outcome::result(one(&r, a.calendar.as_deref())?))
    })
}

pub fn find<'a>(cx: &'a mut Cx<'_>, a: Find) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let limit = a.limit.unwrap_or(10);
        let r = client::call(
            cx,
            client::SEARCH_EVENTS,
            json!({"query": a.query, "pageSize": limit}),
        )
        .await?;
        Ok(Outcome::result(client::events(&r, None, limit as usize)))
    })
}

pub fn free<'a>(cx: &'a mut Cx<'_>, a: Free) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        span(Some(&a.from), Some(&a.to))?;
        zone(a.zone.as_deref())?;
        addresses(a.people.as_deref())?;
        let people = a.people.unwrap_or_default();
        let tz = zone_or_persons(a.zone.as_ref(), cx);
        let r = client::call(
            cx,
            client::SUGGEST_TIME,
            arguments(vec![
                ("startTime", Some(json!(a.from))),
                ("endTime", Some(json!(a.to))),
                ("timeZone", tz.map(|z| json!(z))),
                ("durationMinutes", a.minutes.map(|m| json!(m))),
                ("attendeeEmails", Some(json!(people))),
            ]),
        )
        .await?;
        Ok(Outcome::result(client::free(&r, &people)))
    })
}

/// The zone a time with none named is sent in: the person's in sesh,
/// unless they gave none (UTC), when the calendar's own is left to apply.
fn zone_or_persons(named: Option<&String>, cx: &Cx<'_>) -> Option<String> {
    named
        .cloned()
        .or_else(|| (cx.zone() != "UTC").then(|| cx.zone().to_string()))
}

/// An add's arguments, checked: what `create_event` is sent.
fn adding(a: &Add) -> Result<Value, Refusal> {
    span(Some(&a.start), Some(&a.end))?;
    zone(a.zone.as_deref())?;
    calendar(a.calendar.as_deref())?;
    addresses(a.people.as_deref())?;
    let lines_ok = a.repeats.iter().flatten().all(|r| {
        ["RRULE:", "RDATE:", "EXDATE:"]
            .iter()
            .any(|p| r.starts_with(p))
            && r.chars().all(|c| c.is_ascii_graphic())
    });
    if !lines_ok {
        return Err(Refusal::Invalid(BAD_REPEATS));
    }
    let people = a.people.as_ref().filter(|p| !p.is_empty());
    Ok(arguments(vec![
        ("summary", Some(json!(a.title))),
        ("startTime", Some(json!(a.start))),
        ("endTime", Some(json!(a.end))),
        ("timeZone", a.zone.as_ref().map(|z| json!(z))),
        ("allDay", a.all_day.filter(|d| *d).map(|d| json!(d))),
        ("calendarId", a.calendar.as_ref().map(|c| json!(c))),
        ("description", a.notes.as_ref().map(|n| json!(n))),
        ("location", a.place.as_ref().map(|p| json!(p))),
        (
            "attendees",
            people.map(|p| json!(p.iter().map(|e| json!({"email": e})).collect::<Vec<_>>())),
        ),
        (
            "recurrenceData",
            a.repeats
                .as_ref()
                .filter(|r| !r.is_empty())
                .map(|r| json!(r)),
        ),
    ]))
}

pub fn check_add<'a>(_: &'a mut Cx<'_>, a: Add) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { adding(&a).map(|_| ()) })
}

pub fn add<'a>(cx: &'a mut Cx<'_>, a: Add) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let mut a = a;
        if a.all_day != Some(true) {
            a.zone = zone_or_persons(a.zone.as_ref(), cx);
        }
        let r = client::call(cx, client::CREATE_EVENT, adding(&a)?).await?;
        let event = one(&r, a.calendar.as_deref())?;
        Ok(Outcome::result(json!({ "added": event })).made_id(&event))
    })
}

/// A change's arguments, checked: what `update_event` is sent.
fn changing(a: &Change) -> Result<Value, Refusal> {
    event_id(&a.id)?;
    calendar(a.calendar.as_deref())?;
    span(a.start.as_deref(), a.end.as_deref())?;
    zone(a.zone.as_deref())?;
    addresses(a.invite.as_deref())?;
    addresses(a.uninvite.as_deref())?;
    if a.all_day == Some(true) && (a.start.is_none() || a.end.is_none()) {
        return Err(Refusal::Invalid(WHOLE_DAYS));
    }
    let invite = a.invite.as_ref().filter(|p| !p.is_empty());
    let uninvite = a.uninvite.as_ref().filter(|p| !p.is_empty());
    let changes = vec![
        ("summary", a.title.as_ref().map(|t| json!(t))),
        ("startTime", a.start.as_ref().map(|t| json!(t))),
        ("endTime", a.end.as_ref().map(|t| json!(t))),
        ("allDay", a.all_day.filter(|d| *d).map(|d| json!(d))),
        ("description", a.notes.as_ref().map(|n| json!(n))),
        ("location", a.place.as_ref().map(|p| json!(p))),
        (
            "addedAttendees",
            invite.map(|p| json!(p.iter().map(|e| json!({"email": e})).collect::<Vec<_>>())),
        ),
        ("removedAttendeeEmails", uninvite.map(|p| json!(p))),
    ];
    if changes.iter().all(|(_, v)| v.is_none()) {
        return Err(Refusal::Invalid(NO_CHANGE));
    }
    let mut all = vec![
        ("eventId", Some(json!(a.id))),
        ("calendarId", a.calendar.as_ref().map(|c| json!(c))),
        ("timeZone", a.zone.as_ref().map(|z| json!(z))),
    ];
    all.extend(changes);
    Ok(arguments(all))
}

pub fn check_change<'a>(_: &'a mut Cx<'_>, a: Change) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { changing(&a).map(|_| ()) })
}

pub fn change<'a>(cx: &'a mut Cx<'_>, a: Change) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let mut a = a;
        if a.all_day != Some(true) && (a.start.is_some() || a.end.is_some()) {
            a.zone = zone_or_persons(a.zone.as_ref(), cx);
        }
        let r = client::call(cx, client::UPDATE_EVENT, changing(&a)?).await?;
        let event = one(&r, a.calendar.as_deref())?;
        Ok(Outcome::result(json!({ "changed": event })).made_id(&event))
    })
}

pub fn check_by_id<'a>(_: &'a mut Cx<'_>, a: ById) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { by_id(&a).map(|_| ()) })
}

pub fn remove<'a>(cx: &'a mut Cx<'_>, a: ById) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        // Nothing of the reply is needed: the call not failing is the
        // removal.
        client::call(cx, client::DELETE_EVENT, by_id(&a)?).await?;
        Ok(Outcome::result(json!({"removed": a.id})))
    })
}

fn responding(a: &Respond) -> Result<Value, Refusal> {
    event_id(&a.id)?;
    calendar(a.calendar.as_deref())?;
    Ok(arguments(vec![
        ("eventId", Some(json!(a.id))),
        ("calendarId", a.calendar.as_ref().map(|c| json!(c))),
        (
            "responseStatus",
            Some(json!(match a.answer {
                Answer::Yes => "accepted",
                Answer::No => "declined",
                Answer::Maybe => "tentative",
            })),
        ),
        ("responseComment", a.comment.as_ref().map(|c| json!(c))),
    ]))
}

pub fn check_respond<'a>(_: &'a mut Cx<'_>, a: Respond) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { responding(&a).map(|_| ()) })
}

pub fn respond<'a>(cx: &'a mut Cx<'_>, a: Respond) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        client::call(cx, client::RESPOND_TO_EVENT, responding(&a)?).await?;
        Ok(Outcome::result(json!({"responded": a.id})))
    })
}
