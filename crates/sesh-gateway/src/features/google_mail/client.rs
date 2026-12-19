//! google_mail's seam (constitution VIII; ADR 0045 d2, d5): the one
//! module that holds the Gmail server's host and the names of its
//! tools. It reaches it through the core's `cx.mcp` only, with the
//! person's grant, and maps what comes back.
//!
//! - It sends the arguments `contracts/google-mail-tools.md` lists for
//!   each tool and no other.
//! - A search's query is built here from typed fields: an agent never
//!   writes Gmail's query syntax, and its words can't be operators.
//! - It reads only the mapped fields of a result. Every word of them was
//!   written by someone else: names are made plain, text is cut, and an
//!   address is returned only when it is shaped like one.
//! - The server's own list of tools is read for its names alone
//!   ([`missing`]); nothing in it configures anything.

use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Hosts, Outside};
use crate::core::mcp_out::content;
use crate::core::policy::address;
use crate::core::text::cut;
use serde_json::{Value, json};

/// Google's hosted MCP server for Gmail, unless the operator puts it
/// elsewhere (a test stack's fake).
pub const MAIL: Outside = Outside {
    component: "google-mail",
    hosts: Hosts::At("https://gmailmcp.googleapis.com"),
    reply_max: 8 << 20,
    secs: 60,
    gap_ms: 0,
};

/// What the project of the person's client must have turned on for this
/// feature, by Google's ids: its MCP service and the Gmail API (specs/096
/// FR-002). The connect card offers Google's page that turns them on.
pub const SERVICES: &[&str] = &["gmailmcp.googleapis.com", "gmail.googleapis.com"];

/// The one scope every mapped tool takes: reading, drafting, sending
/// and labelling. Not permanent deletion, not settings.
pub const SCOPES: &[&str] = &["https://www.googleapis.com/auth/gmail.modify"];

pub const SEARCH_THREADS: &str = "search_threads";
pub const GET_THREAD: &str = "get_thread";
pub const GET_MESSAGE: &str = "get_message";
pub const LIST_LABELS: &str = "list_labels";
pub const CREATE_DRAFT: &str = "create_draft";
pub const SEND_MESSAGE: &str = "send_message";
pub const LABEL_THREAD: &str = "label_thread";
pub const UNLABEL_THREAD: &str = "unlabel_thread";
pub const TRASH_THREAD: &str = "trash_thread";

/// Every tool an action maps to. No other is ever called.
pub const TOOLS: &[&str] = &[
    SEARCH_THREADS,
    GET_THREAD,
    GET_MESSAGE,
    LIST_LABELS,
    CREATE_DRAFT,
    SEND_MESSAGE,
    LABEL_THREAD,
    UNLABEL_THREAD,
    TRASH_THREAD,
];

/// The most of one message's text returned.
pub const TEXT_MAX: usize = 20_000;
/// The most of a snippet returned.
pub const SNIPPET_MAX: usize = 300;
/// The most of any one line (a subject, a name) returned.
pub const LINE_MAX: usize = 300;
/// The most messages of a thread returned: its newest.
pub const MESSAGES_MAX: usize = 20;
/// The most attachments of a message named.
pub const NAMED_MAX: usize = 20;

/// One tool call with the person's grant: the result's content.
pub async fn call(cx: &Cx<'_>, tool: &'static str, arguments: Value) -> Result<Value, Refusal> {
    Ok(content(&cx.mcp(MAIL.component, tool, arguments).await?))
}

/// The mapped tools the server doesn't list.
pub async fn missing(cx: &Cx<'_>) -> Result<Vec<&'static str>, Refusal> {
    let listed = cx.mcp_tools(MAIL.component).await?;
    Ok(TOOLS
        .iter()
        .copied()
        .filter(|t| !listed.iter().any(|l| l == t))
        .collect())
}

/// Whether `s` is shaped like a thread's, a message's or a draft's id.
pub fn valid_id(s: &str) -> bool {
    (1..=100).contains(&s.len())
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// An id as the server gave it, if it is shaped like one.
fn id_of(v: &Value) -> Option<String> {
    v.as_str().filter(|s| valid_id(s)).map(str::to_string)
}

/// Where a search looks. Never spam, never the trash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Inbox,
    Sent,
    Anywhere,
}

/// What a search is for, already checked.
#[derive(Default)]
pub struct Search<'a> {
    pub words: Option<&'a str>,
    /// One address, as [`address`] gives it.
    pub from: Option<String>,
    pub to: Option<String>,
    /// `YYYY-MM-DD`, as [`day`] checked it.
    pub after: Option<&'a str>,
    pub before: Option<&'a str>,
    pub unread: bool,
    pub attachment: bool,
    pub place: Option<Place>,
}

/// Whether `s` is a calendar day, `YYYY-MM-DD`.
pub fn day(s: &str) -> bool {
    let b = s.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && digits(0..4)
        && digits(5..7)
        && digits(8..10)
        && (1..=12).contains(&s[5..7].parse::<u8>().unwrap_or(0))
        && (1..=31).contains(&s[8..10].parse::<u8>().unwrap_or(0))
}

/// The person's words as plain words of Gmail's query: the characters
/// its syntax uses made spaces, a leading minus dropped, and its
/// operator words in lowercase, where they are only words.
fn plain(words: &str) -> String {
    let cleaned: String = words
        .chars()
        .map(|c| match c {
            ':' | '(' | ')' | '{' | '}' | '"' | '\'' | '\\' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    cleaned
        .split_whitespace()
        .map(|w| w.trim_start_matches(['-', '+']))
        .filter(|w| !w.is_empty())
        .map(|w| match w {
            "OR" | "AND" | "AROUND" | "NOT" => w.to_lowercase(),
            w => w.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Gmail's query for `s`: one term a field, joined by spaces. Empty when
/// nothing narrows the search.
pub fn query(s: &Search<'_>) -> String {
    let mut terms: Vec<String> = vec![];
    if let Some(w) = s.words.map(plain).filter(|w| !w.is_empty()) {
        terms.push(w);
    }
    if let Some(a) = &s.from {
        terms.push(format!("from:{a}"));
    }
    if let Some(a) = &s.to {
        terms.push(format!("to:{a}"));
    }
    if let Some(d) = s.after {
        terms.push(format!("after:{}", d.replace('-', "/")));
    }
    if let Some(d) = s.before {
        terms.push(format!("before:{}", d.replace('-', "/")));
    }
    if s.unread {
        terms.push("is:unread".into());
    }
    if s.attachment {
        terms.push("has:attachment".into());
    }
    match s.place {
        Some(Place::Inbox) => terms.push("in:inbox".into()),
        Some(Place::Sent) => terms.push("in:sent".into()),
        Some(Place::Anywhere) | None => {}
    }
    terms.join(" ")
}

/// One line of outside text: no markup's brackets, single-spaced, cut.
fn line(v: &Value) -> Option<String> {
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
    (!s.is_empty()).then(|| cut(&s, LINE_MAX))
}

/// A time as the server gave it, if it is shaped like one.
fn when(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    let ok = (10..=40).contains(&s.len())
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | ':' | '+' | '.' | ',' | ' '));
    ok.then(|| s.to_string())
}

/// A thread's address, only when it is Gmail's own.
fn link(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    let ok = s.len() <= 500
        && s.starts_with("https://mail.google.com/")
        && s.chars()
            .all(|c| c.is_ascii_graphic() && !matches!(c, '"' | '<' | '>' | '\\' | '`'));
    ok.then(|| s.to_string())
}

/// Who a message is from or to: the name made plain, and the address
/// only when it is one. `Name <a@b>` or a bare address.
pub fn person(v: &Value) -> Value {
    let Some(s) = v.as_str() else {
        return json!({"name": null, "address": null});
    };
    let s = s.trim();
    let (name, addr) = match s.rsplit_once('<') {
        Some((n, a)) if a.ends_with('>') => (n, a.trim_end_matches('>')),
        _ => ("", s),
    };
    let addr = address(addr);
    let name = match &addr {
        Some(_) => name,
        None => s,
    };
    let name = line(&json!(name.replace('"', " ")));
    json!({"name": name, "address": addr})
}

/// The addresses of a list of recipients, each only when it is one.
fn addresses(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| person(p)["address"].as_str().map(str::to_string))
        .take(50)
        .collect()
}

/// A file's kind in sesh's words, from its type: never the server's
/// own string, which is outside text.
fn kind_of(mime: &str) -> &'static str {
    match mime {
        "application/pdf" => "pdf",
        m if m.starts_with("image/") => "image",
        m if m.starts_with("video/") => "video",
        m if m.starts_with("audio/") => "audio",
        m if m.starts_with("text/") => "text",
        m if m.contains("spreadsheet") || m.contains("excel") => "sheet",
        m if m.contains("presentation") || m.contains("powerpoint") => "slides",
        m if m.contains("wordprocessing") || m.contains("msword") => "document",
        m if m.contains("zip") || m.contains("compressed") => "archive",
        _ => "file",
    }
}

fn messages(t: &Value) -> Vec<&Value> {
    t["messages"].as_array().into_iter().flatten().collect()
}

fn unread(m: &Value) -> bool {
    m["labelIds"]
        .as_array()
        .is_some_and(|l| l.iter().any(|x| x == "UNREAD"))
}

/// A thread as a search lists it: its subject from its first message,
/// the rest from its newest.
pub fn summary(t: &Value) -> Value {
    let all = messages(t);
    let (first, last) = (all.first(), all.last());
    let of = |m: Option<&&Value>, k: &str| m.map(|m| m[k].clone()).unwrap_or(Value::Null);
    let snippet = of(last, "snippet")
        .as_str()
        .and_then(|s| line(&json!(s)))
        .map(|s| cut(&s, SNIPPET_MAX));
    json!({
        "id": id_of(&t["id"]),
        "subject": line(&of(first, "subject")),
        "from": person(&of(last, "sender")),
        "when": when(&of(last, "date")),
        "snippet": snippet,
        "messages": t["messageCount"].as_u64().unwrap_or(all.len() as u64),
        "unread": all.iter().any(|m| unread(m)),
    })
}

/// How many threads the server says it left out of a search.
fn omitted(r: &Value) -> u64 {
    let counts = &r["omittedContent"]["omittedReasonCounts"];
    match counts {
        Value::Array(xs) => xs.iter().filter_map(|x| x["count"].as_u64()).sum(),
        Value::Object(o) => o.values().filter_map(Value::as_u64).sum(),
        _ => 0,
    }
}

/// Whether `t` is shaped like a page token: opaque, printable, bounded.
pub fn page_token(t: &str) -> bool {
    (1..=2000).contains(&t.len())
        && t.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '=' | '+' | '/' | '.' | '~')
        })
}

/// A search's threads, the token for the next page, and how many the
/// server left out (spam, a suspected injection).
pub fn threads(r: &Value, limit: usize) -> Value {
    let next = r["nextPageToken"]
        .as_str()
        .filter(|t| page_token(t))
        .map(str::to_string);
    json!({
        "threads": r["threads"].as_array().into_iter().flatten().take(limit).map(summary)
            .collect::<Vec<_>>(),
        "next": next,
        "left_out": omitted(r),
    })
}

/// One message's mapped fields.
fn message(m: &Value) -> Value {
    let text = m["plaintextBody"].as_str().map(|s| cut(s, TEXT_MAX));
    let attachments: Vec<Value> = m["attachments"]
        .as_array()
        .into_iter()
        .flatten()
        .take(NAMED_MAX)
        .map(|a| {
            json!({
                "name": line(&a["filename"]),
                "kind": kind_of(a["mimeType"].as_str().unwrap_or("")),
            })
        })
        .collect();
    json!({
        "id": id_of(&m["id"]),
        "from": person(&m["sender"]),
        "to": addresses(&m["toRecipients"]),
        "cc": addresses(&m["ccRecipients"]),
        "when": when(&m["date"]),
        "subject": line(&m["subject"]),
        "text": text,
        "attachments": attachments,
        "unread": unread(m),
    })
}

/// A thread as `thread` returns it: its newest messages, oldest first,
/// and how many older ones were left out. `None` when it isn't one.
pub fn thread(r: &Value) -> Option<Value> {
    let id = id_of(&r["id"])?;
    let all = messages(r);
    let skip = all.len().saturating_sub(MESSAGES_MAX);
    Some(json!({
        "id": id,
        "messages": all[skip..].iter().map(|m| message(m)).collect::<Vec<_>>(),
        "older_left_out": skip,
        "link": link(&r["viewUrl"]),
    }))
}

/// What a tidying ask says a thread is: its subject, who started it and
/// how many messages it holds.
pub fn named(r: &Value) -> (Option<String>, Option<String>, u64) {
    let all = messages(r);
    let first = all.first();
    let from = first.map(|m| person(&m["sender"])).map(shown);
    (
        first.and_then(|m| line(&m["subject"])),
        from.flatten(),
        r["messageCount"].as_u64().unwrap_or(all.len() as u64),
    )
}

/// A person on one line: their name and address, whichever there is.
pub fn shown(p: Value) -> Option<String> {
    match (p["name"].as_str(), p["address"].as_str()) {
        (Some(n), Some(a)) => Some(format!("{n} ({a})")),
        (Some(x), None) | (None, Some(x)) => Some(x.to_string()),
        (None, None) => None,
    }
}

/// The person's own labels: id and name.
pub fn labels(r: &Value) -> Vec<(String, String)> {
    r["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| l["labelType"] == "USER")
        .filter_map(|l| Some((id_of(&l["labelId"])?, line(&l["name"])?)))
        .take(500)
        .collect()
}

/// What a draft or a send made: its id and its thread's.
pub fn made(r: &Value) -> Option<Value> {
    Some(json!({"id": id_of(&r["id"])?, "thread": id_of(&r["threadId"])}))
}
