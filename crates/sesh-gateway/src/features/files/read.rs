//! Reading a file (specs/028 FR-002; specs/106 FR-002, FR-004, FR-005):
//! files' deferred work. `copy` copies a chat file's bytes into sesh's
//! own store, once; `read` reads one batch of a file through the
//! converter, which takes text out of documents, OCRs scans and PDF
//! pages with no text, and makes a picture ready for the model that reads
//! images. A model call is on the model channel, as files' own declared
//! purposes: they offer no tools, and what they return is text the
//! gateway stores as untrusted and nothing else (L-FIL-005, L-UNT-023).
//! Every outside call is made before anything is written.

use super::store::{self, Entry, Progress, State};
use super::{FILE_KIND, READ, line};
use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Purpose, Words};
use crate::core::index::Put;
use crate::core::refs::ShelfError;
use crate::core::seams::converter::{Ask, Is, Unread};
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
pub const NOT_READ_KIND: &str = "sesh doesn't read files of this kind";
pub const NO_TEXT: &str = "no text could be taken from it";
pub const MODEL_FAILED: &str = "the model that reads images couldn't read it";
pub const NOT_ITS_KIND: &str = "its bytes aren't the kind of file its type says";
pub const TOO_MANY_PIXELS: &str = "the picture is larger than sesh reads";
pub const ARCHIVE: &str = "it is an archive, which sesh doesn't open";
pub const EMPTY: &str = "it is empty";
pub const UNREADABLE: &str = "sesh's reader couldn't read it";
pub const TOO_LARGE: &str = "it is larger than sesh keeps";
pub const TOO_SLOW: &str = "reading it took longer than sesh allows";
pub const PAST_CAP: &str = "pages past the most sesh reads in one file were not read";

/// The gateway's words for a converter's code.
pub fn words(u: Unread) -> &'static str {
    match u {
        Unread::NotItsKind => NOT_ITS_KIND,
        Unread::TooManyPixels => TOO_MANY_PIXELS,
        Unread::Archive => ARCHIVE,
        Unread::UnknownKind => NOT_READ_KIND,
        Unread::Empty => EMPTY,
        Unread::Unreadable => UNREADABLE,
        Unread::TooLarge => TOO_LARGE,
        Unread::TooSlow => TOO_SLOW,
    }
}

/// The start of a document handed to the model for its description.
const DESCRIBE_BYTES: usize = 6000;

const NOT_NOW: Words =
    Words::new("The file, the reader or the model couldn't be reached just now; it is read later.");

/// What a model's reading gave.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Reading {
    pub description: String,
    pub subjects: String,
    pub body: String,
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
pub fn start(text: &str, bytes: usize) -> &str {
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

/// Puts a file in the index as an item of kind `file`. The name finds a
/// file even when nothing in it could be read, and a kept file's title
/// too. Its time and camera are there; its place never is. A file in
/// which something looks like a key, a token or a password is left out,
/// and marked, until the person says it's fine (specs/108 FR-031).
pub async fn index(cx: &Cx<'_>, e: &Entry, r: &Reading) -> Result<(), Refusal> {
    if e.withheld != store::FINE {
        let all = format!("{}\n{}\n{}\n{}", e.title, r.description, r.subjects, r.body);
        if !crate::core::secret_scan::scan(&all).is_empty() {
            if !e.withheld() {
                store::set_withheld(&cx.rows, &e.id, store::SECRET).await?;
            }
            return cx.index.remove(FILE_KIND, &e.id).await.map(|_| ());
        }
    }
    let name = super::block::name(&e.name);
    let title = if e.title.is_empty() {
        name
    } else {
        format!("{} ({name})", line(&e.title, 120))
    };
    cx.index
        .put(Put {
            kind: FILE_KIND,
            r#ref: &e.id,
            title: &title,
            fields: json!({
                "description": r.description,
                "subjects": r.subjects,
                "tags": e.tags.join(", "),
                "taken": e.facts.taken,
                "camera": e.facts.camera,
            }),
            body: &r.body,
            ttl: None,
        })
        .await
}

/// The deferred work `copy`: a chat file's bytes, copied into sesh's
/// store once; then it is read. A file the person deleted meanwhile is
/// forgotten; one too large is entered as unread.
pub fn copy<'a>(
    cx: &'a mut Cx<'_>,
    id: String,
) -> futures_util::future::BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        let Some(e) = store::get(&cx.rows, &id).await? else {
            return Ok(());
        };
        if store::bytes(&cx.rows, &cx.files, &e.id).await?.is_some() {
            return cx.later.add(READ, &e.id).await;
        }
        let Some(stored) = e.stored.clone() else {
            return Ok(());
        };
        let max = super::limits(cx).max_pass_bytes;
        match cx.files.stored_bytes(&stored, max).await? {
            Ok(b) => {
                store::put_bytes(&cx.rows, &cx.files, &e.id, &b).await?;
                cx.later.add(READ, &e.id).await
            }
            Err(ShelfError::Gone) => {
                store::remove(&cx.rows, &cx.files, &e.id).await?;
                Ok(())
            }
            Err(ShelfError::TooLarge) => {
                let p = Progress {
                    state: Some(State::Unread),
                    why: TOO_LARGE.into(),
                    ..Progress::default()
                };
                store::record(&cx.rows, &e.id, &p, cx.now).await?;
                match store::get(&cx.rows, &e.id).await? {
                    Some(e) => index(cx, &e, &Reading::default()).await,
                    None => Ok(()),
                }
            }
            Err(_) => Err(Refusal::Unavailable(NOT_NOW)),
        }
    })
}

/// A picture's reading: the model's, with the OCR text in place of its
/// text when it found none.
async fn picture(
    cx: &Cx<'_>,
    jpeg: Vec<u8>,
    ocr: &str,
) -> Result<Result<Reading, &'static str>, Refusal> {
    let image = [Image {
        mime: "image/jpeg",
        bytes: jpeg,
    }];
    let content = Content::Text {
        text: "",
        images: &image,
    };
    let mut r = match text_reply(cx, &READ_IMAGE, content).await {
        Ok(reply) => parts(&reply),
        Err(Failure::NotConfigured) if ocr.trim().is_empty() => return Ok(Err(NO_VISION)),
        Err(Failure::NotConfigured) => Reading::default(),
        Err(Failure::Busy | Failure::Unavailable(_)) => return Err(Refusal::Unavailable(NOT_NOW)),
        Err(_) if ocr.trim().is_empty() => return Ok(Err(MODEL_FAILED)),
        Err(_) => Reading::default(),
    };
    if r.body.trim().is_empty() {
        r.body = ocr.trim().to_string();
    }
    Ok(Ok(r))
}

/// The deferred work `read`: one batch of one file, read and recorded in
/// its entry and in the index. A PDF with pages left is `reading` and its
/// next batch waits; a file, the reader or a model that can't be reached
/// just now is tried again later.
pub fn read<'a>(
    cx: &'a mut Cx<'_>,
    id: String,
) -> futures_util::future::BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        let Some(e) = store::get(&cx.rows, &id).await? else {
            return Ok(());
        };
        if !matches!(e.state, State::Waiting | State::Reading) {
            return Ok(());
        }
        let Some(bytes) = store::bytes(&cx.rows, &cx.files, &e.id).await? else {
            return Ok(());
        };
        let l = super::limits(cx);
        let from = e.pages_read.max(0) as u32 + 1;
        let ask = Ask {
            kind: &e.kind,
            from,
            pages: l.batch_pages as u32,
        };
        let got = cx
            .files
            .read_bytes(&bytes, ask)
            .await?
            .map_err(|_| Refusal::Unavailable(NOT_NOW))?;
        drop(bytes);
        let first = e.state == State::Waiting;
        let mut p = Progress {
            facts: first.then(|| got.facts.clone()),
            pages: e.pages,
            pages_read: e.pages_read,
            body: e.body.clone(),
            ..Progress::default()
        };
        let mut reading = Reading {
            description: e.description.clone(),
            subjects: e.subjects.clone(),
            body: e.body.clone(),
        };
        if let Some(u) = got.unread {
            p.state = Some(State::Unread);
            p.why = words(u).into();
        } else if got.is == Is::Picture {
            let Some(jpeg) = got.image.clone() else {
                p.state = Some(State::Unread);
                p.why = UNREADABLE.into();
                return finish(cx, &e, p, &reading).await;
            };
            match picture(cx, jpeg, &got.ocr_text).await? {
                Ok(r) => {
                    p.state = Some(if r.body.is_empty() && r.description.is_empty() {
                        State::Unread
                    } else {
                        State::Read
                    });
                    if r.body.is_empty() && r.description.is_empty() {
                        p.why = NO_TEXT.into();
                    }
                    p.description = Some(r.description.clone());
                    p.subjects = Some(r.subjects.clone());
                    p.body = start(&r.body, l.max_text_bytes).to_string();
                    reading = Reading {
                        body: p.body.clone(),
                        ..r
                    };
                }
                Err(why) => {
                    p.state = Some(State::Unread);
                    p.why = why.into();
                }
            }
        } else {
            let mut body = e.body.clone();
            if !got.text.trim().is_empty() {
                if !body.is_empty() {
                    body.push_str("\n\n");
                }
                body.push_str(got.text.trim());
            }
            let body = start(&body, l.max_text_bytes).to_string();
            let (pages, last) = match (got.is, got.pages, got.read) {
                (Is::Pdf, Some(n), Some((_, last))) => (Some(n), last.max(0)),
                _ => (None, 0),
            };
            let cap = l.max_pages as i32;
            let more = pages.is_some_and(|n| last < n.min(cap));
            // Described once, from its first batch.
            // Described from its text with any value that looks like a
            // secret taken out (specs/108 FR-031).
            if first && !body.trim().is_empty() {
                let d = describe(cx, &crate::core::secret_scan::redact(&body)).await;
                p.description = Some(d.description.clone());
                p.subjects = Some(d.subjects.clone());
                reading.description = d.description;
                reading.subjects = d.subjects;
            }
            p.pages = pages.or(e.pages);
            p.pages_read = last;
            p.body = body.clone();
            reading.body = body.clone();
            p.state = Some(if more {
                State::Reading
            } else if body.trim().is_empty() {
                p.why = NO_TEXT.into();
                State::Unread
            } else {
                State::Read
            });
            if !more && pages.is_some_and(|n| n > cap) {
                p.why = PAST_CAP.into();
            }
        }
        finish(cx, &e, p, &reading).await
    })
}

/// Records a batch, indexes what is read so far, and queues the next
/// batch of a PDF with pages left.
async fn finish(cx: &Cx<'_>, e: &Entry, p: Progress, r: &Reading) -> Result<(), Refusal> {
    let reading = p.state == Some(State::Reading);
    store::record(&cx.rows, &e.id, &p, cx.now).await?;
    // The entry as it is now, not as the read found it: a title kept, or
    // the file removed, while the converter read it stands.
    let Some(e) = store::get(&cx.rows, &e.id).await? else {
        return Ok(());
    };
    index(cx, &e, r).await?;
    if reading {
        cx.later.add(READ, &e.id).await?;
    }
    Ok(())
}
