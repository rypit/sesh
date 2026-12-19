//! google_docs' seam (constitution VIII; ADR 0045 d2, d5): the one
//! module that holds the Docs server's host, and the names of the Drive
//! and Docs tools it maps. Drive's host and scopes are the core's shared
//! seam's (`core::seams::google_drive`, ADR 0083). It reaches them through the core's `cx.mcp`
//! only, with the person's grant, and maps what comes back.
//!
//! - It sends the arguments `contracts/google-docs-tools.md` lists for
//!   each tool and no other.
//! - A search's query is built here from the person's words, quoted and
//!   escaped: an agent never writes Drive's query syntax.
//! - It reads only the mapped fields of a result. Every word of them was
//!   written by someone else: markup is made plain and long text is cut.
//!   A file's address is returned only when it is one of Google's own.
//! - The servers' own lists of tools are read for their names alone
//!   ([`missing`]); nothing in them configures anything.

use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Hosts, Outside};
use crate::core::mcp_out::content;
use crate::core::seams::google_drive;
use crate::core::text::{cut, strip_tags};
use serde_json::{Value, json};

/// Google's hosted MCP server for Drive: the core's shared seam's.
pub use crate::core::seams::google_drive::DRIVE;

/// Google's hosted MCP server for Docs.
pub const DOCS: Outside = Outside {
    component: "google-docs",
    hosts: Hosts::At("https://docsmcp.googleapis.com"),
    reply_max: 2 << 20,
    secs: 30,
    gap_ms: 0,
};

/// What the project of the person's client must have turned on for this
/// feature, by Google's ids: Drive's and Docs' MCP services and APIs (specs/096
/// FR-002). The connect card offers Google's page that turns them on.
pub const SERVICES: &[&str] = &[
    google_drive::MCP_SERVICE,
    google_drive::API_SERVICE,
    "docsmcp.googleapis.com",
    "docs.googleapis.com",
];

/// The least the mapped tools need: reading any file the person can,
/// editing a Google Doc, creating a file.
pub const SCOPES: &[&str] = &[
    google_drive::READONLY,
    "https://www.googleapis.com/auth/documents",
    google_drive::FILE,
];

pub const SEARCH_FILES: &str = "search_files";
pub const LIST_RECENT_FILES: &str = "list_recent_files";
pub const READ_FILE_CONTENT: &str = "read_file_content";
pub const GET_FILE_METADATA: &str = google_drive::GET_FILE_METADATA;
pub const CREATE_FILE: &str = "create_file";
pub const UPDATE_DOC: &str = "update_doc";

/// Every tool an action maps to on each server. No other is ever called.
pub const DRIVE_TOOLS: &[&str] = &[
    SEARCH_FILES,
    LIST_RECENT_FILES,
    READ_FILE_CONTENT,
    GET_FILE_METADATA,
    CREATE_FILE,
];
pub const DOCS_TOOLS: &[&str] = &[UPDATE_DOC];

/// A Google Doc's type, as Drive names it.
pub const DOCUMENT: &str = "application/vnd.google-apps.document";

/// The most of a file's snippet returned.
pub const SNIPPET_MAX: usize = 600;
/// The most of any one line (a title, a name) returned.
pub const LINE_MAX: usize = 300;
/// The most of a file's text one `read` returns.
pub const WINDOW: usize = 20_000;

/// One Drive tool call with the person's grant: the result's content.
pub async fn drive(cx: &Cx<'_>, tool: &'static str, arguments: Value) -> Result<Value, Refusal> {
    Ok(content(&cx.mcp(DRIVE.component, tool, arguments).await?))
}

/// One Docs tool call with the person's grant: the result's content.
pub async fn docs(cx: &Cx<'_>, tool: &'static str, arguments: Value) -> Result<Value, Refusal> {
    Ok(content(&cx.mcp(DOCS.component, tool, arguments).await?))
}

/// The mapped tools either server doesn't list.
pub async fn missing(cx: &Cx<'_>) -> Result<Vec<&'static str>, Refusal> {
    let mut out = vec![];
    for (server, tools) in [(&DRIVE, DRIVE_TOOLS), (&DOCS, DOCS_TOOLS)] {
        let listed = cx.mcp_tools(server.component).await?;
        out.extend(
            tools
                .iter()
                .copied()
                .filter(|t| !listed.iter().any(|l| l == t)),
        );
    }
    Ok(out)
}

/// The kinds of file a search may be narrowed to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Document,
    Sheet,
    Slides,
    Pdf,
    Folder,
}

impl Kind {
    fn mime(self) -> &'static str {
        match self {
            Kind::Document => DOCUMENT,
            Kind::Sheet => "application/vnd.google-apps.spreadsheet",
            Kind::Slides => "application/vnd.google-apps.presentation",
            Kind::Pdf => "application/pdf",
            Kind::Folder => "application/vnd.google-apps.folder",
        }
    }
}

/// A file's kind in sesh's words, from Drive's type: never Drive's own
/// string, which is outside text.
pub fn kind_of(mime: &str) -> &'static str {
    match mime {
        DOCUMENT => "document",
        "application/vnd.google-apps.spreadsheet" => "sheet",
        "application/vnd.google-apps.presentation" => "slides",
        "application/vnd.google-apps.folder" => "folder",
        "application/vnd.google-apps.shortcut" => "shortcut",
        "application/pdf" => "pdf",
        m if m.starts_with("image/") => "image",
        m if m.starts_with("video/") => "video",
        m if m.starts_with("audio/") => "audio",
        m if m.starts_with("text/") => "text",
        _ => "file",
    }
}

/// `words` as a quoted string of Drive's query: a backslash and a quote
/// escaped, control characters made spaces.
fn quoted(words: &str) -> String {
    let mut out = String::with_capacity(words.len() + 2);
    out.push('\'');
    for c in words.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// Drive's query for files holding `words`, of `kind` if given. Trashed
/// files are left out by Drive's default.
pub fn query(words: &str, kind: Option<Kind>) -> String {
    let mut q = format!("fullText contains {}", quoted(words));
    if let Some(k) = kind {
        q.push_str(&format!(" and mimeType = '{}'", k.mime()));
    }
    q
}

/// One line of outside text: plain, single-spaced, cut.
fn line(v: &Value) -> Option<String> {
    let s = strip_tags(v.as_str()?);
    (!s.is_empty()).then(|| cut(&s, LINE_MAX))
}

/// A time as the server gave it, if it is shaped like one.
fn when(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    let ok = (10..=40).contains(&s.len())
        && s.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | ':' | 'T' | 'Z' | '+' | '.'));
    ok.then(|| s.to_string())
}

/// A file's address, only when it is one of Google's own for files.
fn link(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    let ok = s.len() <= 500
        && (s.starts_with("https://docs.google.com/")
            || s.starts_with("https://drive.google.com/"))
        && s.chars()
            .all(|c| c.is_ascii_graphic() && !matches!(c, '"' | '<' | '>' | '\\' | '`'));
    ok.then(|| s.to_string())
}

/// A file's id as the server gave it, if it is shaped like one.
pub fn id_of(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    valid_id(s).then(|| s.to_string())
}

/// Whether `s` is shaped like a Drive file's id.
pub fn valid_id(s: &str) -> bool {
    (1..=200).contains(&s.len())
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// A file's mapped fields.
pub fn file(f: &Value) -> Value {
    let snippet = f["contentSnippet"]
        .as_str()
        .map(strip_tags)
        .filter(|s| !s.is_empty())
        .map(|s| cut(&s, SNIPPET_MAX));
    json!({
        "id": id_of(&f["id"]),
        "title": line(&f["title"]),
        "kind": kind_of(f["mimeType"].as_str().unwrap_or("")),
        "modified": when(&f["modifiedTime"]),
        "owner": line(&f["ownerName"]).or_else(|| line(&f["owner"])),
        "snippet": snippet,
        "link": link(&f["viewUrl"]),
    })
}

/// A list of files, and the server's token for the next page.
pub fn files(r: &Value, limit: usize) -> Value {
    let all: Vec<&Value> = r["files"].as_array().into_iter().flatten().collect();
    let next = r["nextPageToken"]
        .as_str()
        .filter(|t| page_token(t))
        .map(str::to_string);
    json!({
        "files": all.iter().take(limit).map(|f| file(f)).collect::<Vec<_>>(),
        "next": next,
    })
}

/// Whether `t` is shaped like a page token: opaque, printable, bounded.
pub fn page_token(t: &str) -> bool {
    (1..=2000).contains(&t.len())
        && t.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '=' | '+' | '/' | '.' | '~')
        })
}

/// A window of a file's text from character `from`: the text, and where
/// the next window starts if there is more. Counted in characters, cut
/// on a character's boundary, nothing dropped between windows.
pub fn window(text: &str, from: usize) -> (String, Option<usize>) {
    let mut it = text.chars().skip(from);
    let out: String = it.by_ref().take(WINDOW).collect();
    let more = it.next().is_some();
    let next = more.then(|| from + WINDOW);
    (out, next)
}

/// What `read_file_content` gave, as `read` returns it.
pub fn text(r: &Value, id: &str, from: usize) -> Option<Value> {
    let all = r["fileContent"].as_str()?;
    let (text, next) = window(all, from);
    Some(json!({
        "id": id,
        "title": line(&r["title"]),
        "text": text,
        "next": next,
        "link": link(&r["viewUrl"]),
    }))
}

/// How many occurrences `update_doc` says a replace changed, if it says.
pub fn changed(r: &Value) -> Option<u64> {
    r["replies"]
        .as_array()?
        .iter()
        .find_map(|x| x["replaceAllText"]["occurrencesChanged"].as_u64())
}
