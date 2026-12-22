//! google_docs' handlers: each checks its typed arguments, makes its
//! tool call through the seam and maps the result.
//!
//! An edit is one of two bounded requests, never a position in the
//! document: text added at the end, or every occurrence of one text
//! replaced by another. It is made only to a Google Doc, which the
//! handler asks Drive about first, as the owner.

use super::client::{self, Kind};
use crate::core::cx::{Cx, Outcome, Refusal};
use crate::core::declare::{Described, Shows, Words};
use crate::core::input::NoArgs;
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

/// The kinds `find` may be narrowed to.
#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Of {
    Document,
    Sheet,
    Slides,
    Pdf,
    Folder,
}

/// `find`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Find {
    /// Words the file holds, in its text or its title.
    #[schemars(length(min = 1, max = 200))]
    pub words: String,
    /// Only files of this kind.
    pub kind: Option<Of>,
    /// At most this many (10 if left out).
    #[schemars(range(min = 1, max = 20))]
    pub limit: Option<u64>,
    /// The `next` a call before gave, for the files after those.
    #[schemars(length(min = 1, max = 2000))]
    pub page: Option<String>,
}

/// `recent`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Recent {
    /// At most this many (10 if left out).
    #[schemars(range(min = 1, max = 20))]
    pub limit: Option<u64>,
}

/// `read`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Read {
    /// The file's id, as google_docs.find gave it.
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    /// Where to read on from: the `next` a read before gave (the start
    /// if left out).
    #[schemars(range(min = 0, max = 100_000_000))]
    pub from: Option<u64>,
}

/// `create`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Create {
    #[schemars(length(min = 1, max = 300))]
    pub title: String,
    /// Its text, plain: a blank line between paragraphs.
    #[schemars(length(min = 1, max = 100_000))]
    pub text: String,
}

/// `append`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Append {
    /// The document's id, as google_docs.find gave it.
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    /// The text to add at the end, plain.
    #[schemars(length(min = 1, max = 20_000))]
    pub text: String,
}

/// `replace`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Replace {
    /// The document's id, as google_docs.find gave it.
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    /// The text to find, exactly as it stands in the document.
    #[schemars(length(min = 1, max = 2000))]
    pub find: String,
    /// The text to put in place of every occurrence (empty removes them).
    #[schemars(length(max = 2000))]
    pub with: String,
    /// Capitals must match too.
    pub match_case: Option<bool>,
}

const BAD_ID: Words = Words::new("That is not a file's id; google_docs.find gives the ids.");
const BAD_PAGE: Words = Words::new("That is not a page google_docs.find gave.");
const NO_WORDS: Words = Words::new("Give some words to look for.");
const NO_TEXT: Words = Words::new("There is no text in that; nothing was done.");
const SAME: Words = Words::new("The two texts are the same; nothing was done.");
const NO_TEXT_IN_FILE: Words = Words::new(
    "Google Drive can't give that file as text (a folder, a shortcut or a kind it can't read).",
);
const NOT_A_DOCUMENT: Words =
    Words::new("That file is not a Google Doc; only a Google Doc can be edited. Nothing was done.");
const TRASHED: Words = Words::new("That file is in the trash. Nothing was done.");
const UNREADABLE: Words = Words::new("Google Drive sent an answer that could not be read.");

fn id(s: &str) -> Result<(), Refusal> {
    if client::valid_id(s) {
        Ok(())
    } else {
        Err(Refusal::Invalid(BAD_ID))
    }
}

/// Text that says something: not only spaces.
fn says(s: &str, or: Words) -> Result<(), Refusal> {
    if s.trim().is_empty() {
        Err(Refusal::Invalid(or))
    } else {
        Ok(())
    }
}

pub fn find<'a>(cx: &'a mut Cx<'_>, a: Find) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        says(&a.words, NO_WORDS)?;
        if a.page.as_deref().is_some_and(|p| !client::page_token(p)) {
            return Err(Refusal::Invalid(BAD_PAGE));
        }
        let limit = a.limit.unwrap_or(10);
        let kind = a.kind.map(|k| match k {
            Of::Document => Kind::Document,
            Of::Sheet => Kind::Sheet,
            Of::Slides => Kind::Slides,
            Of::Pdf => Kind::Pdf,
            Of::Folder => Kind::Folder,
        });
        let mut args = json!({
            "query": client::query(a.words.trim(), kind),
            "pageSize": limit,
            "snippetVerbosity": "BRIEF",
        });
        if let Some(p) = a.page {
            args["pageToken"] = json!(p);
        }
        let r = client::drive(cx, client::SEARCH_FILES, args).await?;
        Ok(Outcome::result(client::files(&r, limit as usize)))
    })
}

pub fn recent<'a>(cx: &'a mut Cx<'_>, a: Recent) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let limit = a.limit.unwrap_or(10);
        let r = client::drive(
            cx,
            client::LIST_RECENT_FILES,
            json!({"pageSize": limit, "snippetVerbosity": "BRIEF"}),
        )
        .await?;
        Ok(Outcome::result(client::files(&r, limit as usize)))
    })
}

pub fn read<'a>(cx: &'a mut Cx<'_>, a: Read) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        id(&a.id)?;
        let r = client::drive(cx, client::READ_FILE_CONTENT, json!({"fileId": a.id})).await?;
        let from = a.from.unwrap_or(0) as usize;
        match client::text(&r, &a.id, from) {
            Some(t) if from > 0 || !t["text"].as_str().unwrap_or("").is_empty() => {
                Ok(Outcome::result(t))
            }
            _ => Err(Refusal::Outside(NO_TEXT_IN_FILE)),
        }
    })
}

pub fn status<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let s = cx.grant().status().await?;
        // The servers list their tools to anyone; when they can't be
        // asked, the rest is still said.
        let (listed, missing) = match client::missing(cx).await {
            Ok(m) => (true, m),
            Err(_) => (false, vec![]),
        };
        Ok(Outcome::result(json!({
            "client": s.client,
            "connected": s.connected,
            "servers": listed,
            "missing": missing,
        })))
    })
}

fn creating(a: &Create) -> Result<Value, Refusal> {
    says(&a.title, NO_TEXT)?;
    says(&a.text, NO_TEXT)?;
    Ok(json!({
        "title": a.title.trim(),
        "textContent": a.text,
        "contentMimeType": "text/plain",
    }))
}

pub fn check_create<'a>(_: &'a mut Cx<'_>, a: Create) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { creating(&a).map(|_| ()) })
}

pub fn create<'a>(cx: &'a mut Cx<'_>, a: Create) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let r = client::drive(cx, client::CREATE_FILE, creating(&a)?).await?;
        let made = client::file(&r);
        if made["id"].is_null() {
            return Err(Refusal::Outside(UNREADABLE));
        }
        Ok(Outcome::result(json!({"created": {
            "id": made["id"], "title": made["title"], "link": made["link"],
        }}))
        .made_id(&made))
    })
}

/// Drive's own word on file `id`: its title, its type and its owner.
/// Refused when it is trashed.
async fn known(cx: &Cx<'_>, id: &str) -> Result<Known, Refusal> {
    let r = client::drive(
        cx,
        client::GET_FILE_METADATA,
        json!({"fileId": id, "excludeContentSnippets": true}),
    )
    .await?;
    if r["trashed"] == true {
        return Err(Refusal::Invalid(TRASHED));
    }
    let mime = r["mimeType"].as_str().ok_or(Refusal::Outside(UNREADABLE))?;
    let f = client::file(&r);
    let text = |k: &str| f[k].as_str().map(str::to_string);
    Ok(Known {
        title: text("title"),
        mime: mime.to_string(),
        owner: text("owner"),
    })
}

/// What Drive says of a file, as [`known`] reads it.
struct Known {
    title: Option<String>,
    mime: String,
    owner: Option<String>,
}

/// An edit is made only to a Google Doc.
async fn a_document(cx: &Cx<'_>, id: &str) -> Result<(), Refusal> {
    if known(cx, id).await?.mime == client::DOCUMENT {
        Ok(())
    } else {
        Err(Refusal::Invalid(NOT_A_DOCUMENT))
    }
}

/// What an edit's ask is about: the document as Drive names it, never
/// as the call does, and whose it is (specs/071, threat model F19).
/// Read as the person when their card is drawn.
async fn about(cx: &Cx<'_>, id: &str) -> Result<Vec<Described>, Refusal> {
    self::id(id)?;
    let k = known(cx, id).await?;
    let mut rows = vec![
        Described {
            label: Words::new("Document"),
            value: k.title.unwrap_or_default(),
            kind: Shows::Line,
        },
        Described {
            label: Words::new("Kind"),
            value: client::kind_of(&k.mime).to_string(),
            kind: Shows::Line,
        },
    ];
    if let Some(owner) = k.owner {
        rows.push(Described {
            label: Words::new("Owner"),
            value: owner,
            kind: Shows::Line,
        });
    }
    Ok(rows)
}

pub fn about_append<'a>(
    cx: &'a mut Cx<'_>,
    a: Append,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move { about(cx, &a.id).await })
}

pub fn about_replace<'a>(
    cx: &'a mut Cx<'_>,
    a: Replace,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move { about(cx, &a.id).await })
}

fn appending(a: &Append) -> Result<Value, Refusal> {
    id(&a.id)?;
    says(&a.text, NO_TEXT)?;
    Ok(json!({
        "documentId": a.id,
        "requests": [{"insertText": {"text": a.text, "endOfSegmentLocation": {}}}],
    }))
}

pub fn check_append<'a>(_: &'a mut Cx<'_>, a: Append) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { appending(&a).map(|_| ()) })
}

pub fn append<'a>(cx: &'a mut Cx<'_>, a: Append) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let request = appending(&a)?;
        a_document(cx, &a.id).await?;
        client::docs(cx, client::UPDATE_DOC, request).await?;
        Ok(Outcome::result(json!({"appended": a.id})))
    })
}

fn replacing(a: &Replace) -> Result<Value, Refusal> {
    id(&a.id)?;
    says(&a.find, NO_TEXT)?;
    if a.find == a.with {
        return Err(Refusal::Invalid(SAME));
    }
    Ok(json!({
        "documentId": a.id,
        "requests": [{"replaceAllText": {
            "containsText": {"text": a.find, "matchCase": a.match_case.unwrap_or(false)},
            "replaceText": a.with,
        }}],
    }))
}

pub fn check_replace<'a>(_: &'a mut Cx<'_>, a: Replace) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { replacing(&a).map(|_| ()) })
}

pub fn replace<'a>(cx: &'a mut Cx<'_>, a: Replace) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let request = replacing(&a)?;
        a_document(cx, &a.id).await?;
        let r = client::docs(cx, client::UPDATE_DOC, request).await?;
        Ok(Outcome::result(json!({
            "replaced": a.id,
            "changed": client::changed(&r),
        })))
    })
}
