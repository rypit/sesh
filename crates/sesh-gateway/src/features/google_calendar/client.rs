//! google_calendar's seam (constitution VIII; ADR 0045 d2, d5): the one
//! module that holds the Calendar server's host and the names of its
//! tools. It reaches the server through the core's `cx.mcp` only, with
//! the person's grant, and maps what comes back.
//!
//! - It sends the arguments `contracts/google-calendar-tools.md` lists
//!   for each tool and no other.
//! - It reads only the mapped fields of a result. Every word of them was
//!   written by someone else: markup is made plain, long text is cut,
//!   and a link is never returned.
//! - The server's own list of tools is read for its names alone
//!   ([`missing`]), to say which mapped tool it lacks; nothing in it
//!   configures anything.

use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Hosts, Outside};
use crate::core::mcp_out::content;
use crate::core::text::{cut, strip_tags};
use serde_json::{Map, Value, json};

/// Google's hosted MCP server for Calendar, unless the operator puts it
/// elsewhere (a test stack's fake).
pub const CALENDAR: Outside = Outside {
    component: "google-calendar",
    hosts: Hosts::At("https://calendarmcp.googleapis.com"),
    reply_max: 2 << 20,
    secs: 30,
    gap_ms: 0,
};

/// What the project of the person's client must have turned on for this
/// feature, by Google's ids: its MCP service and the Calendar API (specs/096
/// FR-002). The connect card offers Google's page that turns them on.
pub const SERVICES: &[&str] = &["calendarmcp.googleapis.com", "calendar-json.googleapis.com"];

/// The least the mapped tools need: reading and changing are one grant.
pub const SCOPES: &[&str] = &[
    "https://www.googleapis.com/auth/calendar.calendarlist.readonly",
    "https://www.googleapis.com/auth/calendar.events.freebusy",
    "https://www.googleapis.com/auth/calendar.events",
];

pub const LIST_CALENDARS: &str = "list_calendars";
pub const LIST_EVENTS: &str = "list_events";
pub const GET_EVENT: &str = "get_event";
pub const SEARCH_EVENTS: &str = "search_events";
pub const SUGGEST_TIME: &str = "suggest_time";
pub const CREATE_EVENT: &str = "create_event";
pub const UPDATE_EVENT: &str = "update_event";
pub const DELETE_EVENT: &str = "delete_event";
pub const RESPOND_TO_EVENT: &str = "respond_to_event";

/// Every tool an action maps to. No other is ever called.
pub const TOOLS: &[&str] = &[
    LIST_CALENDARS,
    LIST_EVENTS,
    GET_EVENT,
    SEARCH_EVENTS,
    SUGGEST_TIME,
    CREATE_EVENT,
    UPDATE_EVENT,
    DELETE_EVENT,
    RESPOND_TO_EVENT,
];

/// The most calendars listed.
pub const CALENDARS_MAX: usize = 50;
/// The most of an event's notes returned.
pub const NOTES_MAX: usize = 2000;
/// The most of any one line (a title, a place, a name) returned.
pub const LINE_MAX: usize = 300;
/// The most people of an event returned.
pub const PEOPLE_MAX: usize = 50;

/// One tool call with the person's grant: the result's content.
pub async fn call(cx: &Cx<'_>, tool: &'static str, arguments: Value) -> Result<Value, Refusal> {
    let r = cx.mcp(CALENDAR.component, tool, arguments).await?;
    Ok(content(&r))
}

/// The mapped tools the server doesn't list.
pub async fn missing(cx: &Cx<'_>) -> Result<Vec<&'static str>, Refusal> {
    let listed = cx.mcp_tools(CALENDAR.component).await?;
    Ok(TOOLS
        .iter()
        .copied()
        .filter(|t| !listed.iter().any(|l| l == t))
        .collect())
}

/// `arguments` without the ones left out: nothing is sent as null.
pub fn arguments(pairs: Vec<(&'static str, Option<Value>)>) -> Value {
    Value::Object(
        pairs
            .into_iter()
            .filter_map(|(k, v)| v.map(|v| (k.to_string(), v)))
            .collect::<Map<_, _>>(),
    )
}

/// One line of outside text: plain, single-spaced, cut.
fn line(v: &Value) -> Option<String> {
    let s = strip_tags(v.as_str()?);
    (!s.is_empty()).then(|| cut(&s, LINE_MAX))
}

/// A start or an end: its date for a whole day, else its date and time,
/// as the server gave it.
fn when(v: &Value) -> Option<String> {
    let s = v["dateTime"].as_str().or_else(|| v["date"].as_str())?;
    let ok = s.len() <= 40
        && s.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | ':' | 'T' | 'Z' | '+' | '.'));
    ok.then(|| s.to_string())
}

/// An event's mapped fields (data-model.md "What `google_calendar`
/// returns"), on `calendar` when the call named one.
pub fn event(e: &Value, calendar: Option<&str>) -> Value {
    let people: Vec<Value> = e["attendees"]
        .as_array()
        .into_iter()
        .flatten()
        .take(PEOPLE_MAX)
        .map(|a| {
            json!({
                "name": line(&a["displayName"]),
                "address": line(&a["email"]),
                "answer": match a["responseStatus"].as_str() {
                    Some("accepted") => "yes",
                    Some("declined") => "no",
                    Some("tentative") => "maybe",
                    _ => "none",
                },
                "me": a["self"] == true,
                "organizer": a["organizer"] == true,
            })
        })
        .collect();
    let notes = e["description"]
        .as_str()
        .map(strip_tags)
        .filter(|s| !s.is_empty())
        .map(|s| cut(&s, NOTES_MAX));
    json!({
        "id": line(&e["id"]),
        "calendar": calendar,
        "title": line(&e["summary"]),
        "start": when(&e["start"]),
        "end": when(&e["end"]),
        "zone": line(&e["start"]["timeZone"]),
        "all_day": e["start"]["date"].is_string() && !e["start"]["dateTime"].is_string(),
        "place": line(&e["location"]),
        "notes": notes,
        "people": people,
        "repeats": e["recurrence"].as_array().is_some_and(|r| !r.is_empty())
            || e["recurringEventId"].is_string(),
    })
}

/// Who organizes event `e`, by address: Google's `organizer`, else the
/// person on it marked as organizing.
pub fn organizer(e: &Value) -> Option<String> {
    line(&e["organizer"]["email"]).or_else(|| {
        e["attendees"]
            .as_array()?
            .iter()
            .find(|a| a["organizer"] == true)
            .and_then(|a| line(&a["email"]))
    })
}

/// A list of events and whether the server had more.
pub fn events(r: &Value, calendar: Option<&str>, limit: usize) -> Value {
    let all: Vec<&Value> = r["events"].as_array().into_iter().flatten().collect();
    json!({
        "events": all.iter().take(limit).map(|e| event(e, calendar)).collect::<Vec<_>>(),
        "more": all.len() > limit || r["nextPageToken"].is_string(),
    })
}

/// The person's calendars: each one's id and name.
pub fn calendars(r: &Value) -> Value {
    let all: Vec<&Value> = r["calendars"].as_array().into_iter().flatten().collect();
    json!({
        "calendars": all
            .iter()
            .take(CALENDARS_MAX)
            .map(|c| json!({"id": line(&c["id"]), "name": line(&c["summary"])}))
            .collect::<Vec<_>>(),
        "more": all.len() > CALENDARS_MAX || r["nextPageToken"].is_string(),
    })
}

/// Free times, and which of `asked` the server could not check.
pub fn free(r: &Value, asked: &[String]) -> Value {
    let slots: Vec<Value> = r["timeSlots"]
        .as_array()
        .into_iter()
        .flatten()
        .take(20)
        .filter_map(|s| Some(json!({"start": when(&s["start"])?, "end": when(&s["end"])?})))
        .collect();
    // Only an address this call sent is said back.
    let unchecked: Vec<&String> = asked
        .iter()
        .filter(|a| {
            r["omittedAttendees"]
                .as_array()
                .is_some_and(|o| o.iter().any(|x| x.as_str() == Some(a.as_str())))
        })
        .collect();
    json!({"free": slots, "unchecked": unchecked})
}
