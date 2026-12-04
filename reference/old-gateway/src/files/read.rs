//! Reading a file, once (specs/028 FR-002). An image is read by a model,
//! as an image; a document's text is what Open WebUI extracted, and a
//! model says in a sentence what it is. Both model calls are on the
//! gateway's channel (specs/026): they can't act, and what they return
//! is text the gateway stores as untrusted and nothing else.

use super::{Entry, Reading, State, store};
use crate::Gateway;
use crate::model::{self, Content, Failure, Image, Reply};
use crate::webui_chats::Error;

/// The gateway's own words for why a file wasn't read.
pub const NO_VISION: &str = "no model that reads images is set";
pub const TOO_LARGE: &str = "the image is larger than sesh reads";
pub const NOT_READ_KIND: &str = "sesh doesn't read files of this kind";
pub const NO_TEXT: &str = "no text could be taken from it";
pub const MODEL_FAILED: &str = "the model that reads images couldn't read it";

/// The start of a document handed to the model for its description.
const DESCRIBE_BYTES: usize = 6000;

fn image_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "image/png" => Some("image/png"),
        "image/jpeg" | "image/jpg" => Some("image/jpeg"),
        _ => None,
    }
}

/// One line of plain text: no control characters, single spaces, cut.
pub fn line(s: &str, chars: usize) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(chars)
        .collect()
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

async fn text_reply(
    gw: &Gateway,
    p: &'static model::Purpose,
    owner: &str,
    c: Content<'_>,
) -> Result<String, Failure> {
    match model::call(gw, p, owner, c).await? {
        Reply::Text { text, .. } => Ok(text.as_data().to_string()),
        _ => Err(Failure::BadReply("not text")),
    }
}

/// A document's description, from its start; none if the model doesn't
/// give one. Tried again with less when the model's window is small.
async fn describe(gw: &Gateway, owner: &str, text: &str) -> Reading {
    for bytes in [DESCRIBE_BYTES, 1200] {
        let content = Content::Text {
            text: start(text, bytes),
            images: &[],
        };
        match text_reply(gw, &model::DESCRIBE_FILE, owner, content).await {
            Ok(reply) => return parts(&reply),
            Err(Failure::TooLong) => continue,
            Err(_) => break,
        }
    }
    Reading::default()
}

/// What reading `e` gives: `Ok(Ok(reading))`, or `Ok(Err(why))` when it
/// can't be read, or `Err` when it couldn't be reached just now.
async fn reading(gw: &Gateway, e: &Entry) -> Result<Result<Reading, &'static str>, ()> {
    let s = &gw.settings.files;
    if e.kind.starts_with("image/") {
        let Some(mime) = image_kind(&e.kind) else {
            return Ok(Err(NOT_READ_KIND));
        };
        if !gw.channel.serves(model::READ_IMAGE.alias) {
            return Ok(Err(NO_VISION));
        }
        if e.size as usize > s.max_image_bytes {
            return Ok(Err(TOO_LARGE));
        }
        let bytes = match store::bytes(gw, e, s.max_image_bytes).await {
            Ok(b) => b,
            Err(Error::Gone) => return Ok(Err(NOT_READ_KIND)),
            Err(Error::Unavailable(why)) if why == "reply too large" => return Ok(Err(TOO_LARGE)),
            Err(_) => return Err(()),
        };
        let image = [Image { mime, bytes }];
        let content = Content::Text {
            text: "",
            images: &image,
        };
        return match text_reply(gw, &model::READ_IMAGE, &e.owner, content).await {
            Ok(reply) => Ok(Ok(parts(&reply))),
            Err(Failure::Busy | Failure::Unavailable(_)) => Err(()),
            Err(_) => Ok(Err(MODEL_FAILED)),
        };
    }
    let text = match store::text(gw, e).await {
        Ok(t) => t,
        Err(Error::Gone) => return Ok(Err(NO_TEXT)),
        Err(_) => return Err(()),
    };
    if text.trim().is_empty() {
        return Ok(Err(NO_TEXT));
    }
    let body = start(&text, s.max_text_bytes).to_string();
    let mut r = if gw.channel.serves(model::DESCRIBE_FILE.alias) {
        describe(gw, &e.owner, &body).await
    } else {
        Reading::default()
    };
    r.body = body;
    Ok(Ok(r))
}

/// Puts a file in the index as an item of kind `file`. The name finds a
/// file even when nothing in it could be read.
pub async fn index(gw: &Gateway, e: &Entry, r: &Reading) {
    let put = crate::index::Put {
        owner: &e.owner,
        kind: crate::index::kinds::FILE.name,
        r#ref: &e.r#ref,
        title: &line(&e.name, 200),
        fields: serde_json::json!({"description": r.description, "subjects": r.subjects}),
        body: &r.body,
        ttl: None,
    };
    let _ = gw
        .index
        .put(&gw.settings.search, put, crate::approvals::now())
        .await;
}

/// Reads one file and records the result: in its entry, and in the
/// index as an item of kind `file`. `Err` when the file or the model
/// couldn't be reached just now: it stays waiting.
pub async fn read(gw: &Gateway, e: &Entry) -> Result<(), ()> {
    let now = crate::approvals::now();
    let outcome = reading(gw, e).await?;
    let (state, why, r) = match outcome {
        Ok(r) => (State::Read, "", r),
        Err(why) => (State::Unread, why, Reading::default()),
    };
    index(gw, e, &r).await;
    gw.files
        .finish(&e.r#ref, state, why, &r, now)
        .await
        .map_err(|_| ())
}
