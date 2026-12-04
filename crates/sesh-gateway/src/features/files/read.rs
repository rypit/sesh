//! Reading a file, once (specs/028 FR-002): files' deferred work `read`.
//! An image is read by a model, as an image; a document's text is what
//! the chat app took out of it, and a model says in a sentence what it
//! is. Both calls are on the model channel, as files' own declared
//! purposes: they offer no tools, and what they return is text the
//! gateway stores as untrusted and nothing else (L-FIL-005, L-UNT-023).
//! Every call is made before anything is written.

use super::store::{self, Entry, State};
use super::{FILE_KIND, line};
use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Purpose, Words};
use crate::core::index::Put;
use crate::core::refs::ShelfError;
use crate::core::seams::model::{Content, Failure, Image, Kind, Reply};
use serde_json::json;

pub static READ_IMAGE: Purpose = Purpose {
    name: "read-image",
    version: 1,
    kind: Kind::Text,
    instructions: "You are reading one image a person sent, so that it can be found and used later. Answer in exactly three parts, each starting on its own line with its label.\nTEXT: every word of text visible in the image, as written, in reading order; write NONE if there is none.\nDESCRIPTION: one sentence saying what the image is.\nSUBJECTS: up to six short subjects it is about, separated by commas.",
    images: true,
    max_content_bytes: 256,
    max_images: 1,
    max_image_bytes: 32 << 20,
    max_reply_bytes: 24 * 1024,
    secs: 120,
    background: false,
    alias: sesh_core::CHANNEL_TEXT_ALIAS,
};

pub static DESCRIBE_FILE: Purpose = Purpose {
    name: "describe-file",
    version: 1,
    kind: Kind::Text,
    instructions: "You are given the start of the text of one file a person sent, so that it can be found later. Answer in exactly two parts, each starting on its own line with its label.\nDESCRIPTION: one sentence saying what the file is.\nSUBJECTS: up to six short subjects it is about, separated by commas.",
    images: false,
    max_content_bytes: 64 * 1024,
    max_images: 0,
    max_image_bytes: 0,
    max_reply_bytes: 1200,
    secs: 60,
    background: false,
    alias: sesh_core::CHANNEL_TEXT_ALIAS,
};

/// The gateway's own words for why a file wasn't read.
pub const NO_VISION: &str = "no model that reads images is set";
pub const TOO_LARGE: &str = "the image is larger than sesh reads";
pub const NOT_READ_KIND: &str = "sesh doesn't read files of this kind";
pub const NO_TEXT: &str = "no text could be taken from it";
pub const MODEL_FAILED: &str = "the model that reads images couldn't read it";

/// The start of a document handed to the model for its description.
const DESCRIBE_BYTES: usize = 6000;

const NOT_NOW: Words =
    Words::new("The file or the model couldn't be reached just now; it is read later.");

/// What reading a file gave.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Reading {
    pub description: String,
    pub subjects: String,
    pub body: String,
}

fn image_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "image/png" => Some("image/png"),
        "image/jpeg" | "image/jpg" => Some("image/jpeg"),
        _ => None,
    }
}

/// The labelled parts of a reading purpose's reply: the text, the
/// description and the subjects. A reply that follows no form is all
/// text. Nothing in it is anything but text.
pub fn parts(reply: &str) -> Reading {
    let find = |label: &str| {
        reply
            .match_indices(label)
            .filter(|(i, _)| *i == 0 || reply[..*i].ends_with('\n'))
            .map(|(i, _)| i)
            .last()
    };
    let (d, s) = (find("DESCRIPTION:"), find("SUBJECTS:"));
    let end = |from: usize| {
        [d, s, Some(reply.len())]
            .into_iter()
            .flatten()
            .filter(|i| *i > from)
            .min()
            .unwrap_or(reply.len())
    };
    let part = |at: Option<usize>, label: &str| at.map(|i| &reply[i + label.len()..end(i)]);
    let head = &reply[..[d, s].into_iter().flatten().min().unwrap_or(reply.len())];
    let body = head
        .trim()
        .strip_prefix("TEXT:")
        .unwrap_or(head.trim())
        .trim();
    Reading {
        description: line(part(d, "DESCRIPTION:").unwrap_or(""), 300),
        subjects: line(part(s, "SUBJECTS:").unwrap_or(""), 300),
        body: if body == "NONE" {
            String::new()
        } else {
            body.to_string()
        },
    }
}

/// `text` cut to at most `bytes`, at a character boundary.
fn start(text: &str, bytes: usize) -> &str {
    let mut end = bytes.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

async fn text_reply(cx: &Cx<'_>, p: &'static Purpose, c: Content<'_>) -> Result<String, Failure> {
    match cx.model.call(p, c).await? {
        Reply::Text { text, .. } => Ok(text.as_data().to_string()),
        _ => Err(Failure::BadReply("not text")),
    }
}

/// A document's description, from its start; none if the model doesn't
/// give one. Tried again with less when the model's window is small.
async fn describe(cx: &Cx<'_>, text: &str) -> Reading {
    for bytes in [DESCRIBE_BYTES, 1200] {
        let content = Content::Text {
            text: start(text, bytes),
            images: &[],
        };
        match text_reply(cx, &DESCRIBE_FILE, content).await {
            Ok(reply) => return parts(&reply),
            Err(Failure::TooLong) => continue,
            Err(_) => break,
        }
    }
    Reading::default()
}

/// What reading `e` gives: `Ok(Ok(reading))`, or `Ok(Err(why))` when it
/// can't be read, or `Err` when it couldn't be reached just now.
async fn reading(cx: &Cx<'_>, e: &Entry) -> Result<Result<Reading, &'static str>, Refusal> {
    let limits = super::limits(cx);
    let later = || Refusal::Unavailable(NOT_NOW);
    if e.kind.starts_with("image/") {
        let Some(mime) = image_kind(&e.kind) else {
            return Ok(Err(NOT_READ_KIND));
        };
        if e.size > limits.max_image_bytes as i64 {
            return Ok(Err(TOO_LARGE));
        }
        let bytes = match cx
            .files
            .stored_bytes(&e.stored, limits.max_image_bytes)
            .await?
        {
            Ok(b) => b,
            Err(ShelfError::Gone) => return Ok(Err(NOT_READ_KIND)),
            Err(ShelfError::TooLarge) => return Ok(Err(TOO_LARGE)),
            Err(_) => return Err(later()),
        };
        let image = [Image { mime, bytes }];
        let content = Content::Text {
            text: "",
            images: &image,
        };
        return match text_reply(cx, &READ_IMAGE, content).await {
            Ok(reply) => Ok(Ok(parts(&reply))),
            Err(Failure::NotConfigured) => Ok(Err(NO_VISION)),
            Err(Failure::Busy | Failure::Unavailable(_)) => Err(later()),
            Err(_) => Ok(Err(MODEL_FAILED)),
        };
    }
    let text = match cx.files.stored_text(&e.stored).await? {
        Ok(t) => t,
        Err(ShelfError::Gone) => return Ok(Err(NO_TEXT)),
        Err(_) => return Err(later()),
    };
    if text.trim().is_empty() {
        return Ok(Err(NO_TEXT));
    }
    let body = start(&text, limits.max_text_bytes).to_string();
    // With no model that describes it, a text document is read all the
    // same.
    let mut r = describe(cx, &body).await;
    r.body = body;
    Ok(Ok(r))
}

/// Puts a file in the index as an item of kind `file`. The name finds a
/// file even when nothing in it could be read.
pub async fn index(cx: &Cx<'_>, e: &Entry, r: &Reading) -> Result<(), Refusal> {
    cx.index
        .put(Put {
            kind: FILE_KIND,
            r#ref: &e.id,
            title: &super::block::name(&e.name),
            fields: json!({"description": r.description, "subjects": r.subjects}),
            body: &r.body,
            ttl: None,
        })
        .await
}

/// The deferred work `read`: one waiting file, read and recorded, in its
/// entry and in the index. A file or a model that can't be reached just
/// now is tried again later.
pub fn read<'a>(
    cx: &'a mut Cx<'_>,
    id: String,
) -> futures_util::future::BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        let Some(e) = store::get(&cx.rows, &id).await? else {
            return Ok(());
        };
        if e.state != State::Waiting {
            return Ok(());
        }
        let (state, why, r) = match reading(cx, &e).await? {
            Ok(r) => (State::Read, "", r),
            Err(why) => (State::Unread, why, Reading::default()),
        };
        index(cx, &e, &r).await?;
        store::finish(&cx.rows, &e.id, state, why, &r, cx.now).await
    })
}
