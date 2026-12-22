//! The converter (specs/106, ADR 0102): reads a person's file for the
//! gateway, in its own container with no network, no secrets and a
//! read-only root. It is untrusted: the gateway keeps only the typed
//! fields of [`contracts/converter.md`] from what it answers, and its own
//! words for why a file wasn't read.
//!
//! It takes office documents and RTF apart itself, decodes pictures with
//! `image` (whose limits refuse a decompression bomb before its pixels
//! are allocated), and runs Poppler, Tesseract, ExifTool and libheif for
//! the rest. Nothing in a file runs.
//!
//! [`contracts/converter.md`]: ../../specs/106-one-upload-path/contracts/converter.md

#![forbid(unsafe_code)]

pub mod facts;
pub mod ocr;
pub mod office;
pub mod pdf;
pub mod picture;
pub mod rtf;
pub mod sniff;
pub mod tools;

#[cfg(test)]
mod tests;

use base64::Engine;
use serde_json::{Value, json};
use sniff::Is;
use std::path::Path;
use tools::Scratch;

/// The most bytes of text one answer carries.
pub const MAX_TEXT: usize = 4 << 20;
/// The most bytes a request may carry.
pub const MAX_BODY: usize = 26 << 20;

/// Why a file wasn't read: a code the gateway maps to its own words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    NotItsKind,
    TooManyPixels,
    Archive,
    UnknownKind,
    Empty,
    Unreadable,
    TooLarge,
    TooSlow,
}

impl Refused {
    pub fn code(self) -> &'static str {
        match self {
            Refused::NotItsKind => "not_its_kind",
            Refused::TooManyPixels => "too_many_pixels",
            Refused::Archive => "archive",
            Refused::UnknownKind => "unknown_kind",
            Refused::Empty => "empty",
            Refused::Unreadable => "unreadable",
            Refused::TooLarge => "too_large",
            Refused::TooSlow => "too_slow",
        }
    }
}

/// What a read asks for.
pub struct Ask<'a> {
    pub kind: &'a str,
    /// A PDF's first page of the batch, from 1.
    pub from: u32,
    /// A PDF's pages in the batch.
    pub pages: u32,
    /// Whether to run the adopted tools (OCR, PDF, metadata, HEIC). Off
    /// only in tests on a machine without them.
    pub tools: bool,
}

fn cut(mut s: String) -> String {
    if s.len() > MAX_TEXT {
        let mut end = MAX_TEXT;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
    }
    s
}

fn refused(r: Refused) -> Value {
    json!({"refused": r.code()})
}

/// Reads `bytes` as the contract says, in a scratch directory under
/// `base`.
pub fn read(bytes: &[u8], ask: &Ask<'_>, base: &Path) -> Value {
    if bytes.len() > MAX_BODY {
        return refused(Refused::TooLarge);
    }
    let is = match sniff::sniff(bytes, ask.kind) {
        Ok(is) => is,
        Err(r) => return refused(r),
    };
    let scratch = match Scratch::new(base) {
        Ok(s) => s,
        Err(r) => return refused(r),
    };
    match read_as(bytes, is, ask, &scratch) {
        Ok(v) => v,
        Err(r) => json!({"is": is.name(), "refused": r.code()}),
    }
}

fn facts_of(bytes: &[u8], is: Is, ask: &Ask<'_>, scratch: &Scratch) -> Value {
    if !ask.tools {
        return json!({});
    }
    match scratch.put("facts.bin", bytes) {
        Ok(p) => facts::of(&p.to_string_lossy(), is == Is::Pdf, scratch),
        Err(_) => json!({}),
    }
}

fn read_as(bytes: &[u8], is: Is, ask: &Ask<'_>, scratch: &Scratch) -> Result<Value, Refused> {
    match is {
        Is::Text => {
            let text = String::from_utf8_lossy(bytes).into_owned();
            Ok(json!({"is": "text", "text": cut(text)}))
        }
        Is::Rtf => Ok(json!({"is": "text", "text": cut(rtf::text(bytes))})),
        Is::Office => {
            let text = office::text(bytes.to_vec())?;
            Ok(json!({"is": "office", "text": cut(text),
                "facts": facts_of(bytes, is, ask, scratch)}))
        }
        Is::Picture(p) => {
            let ready = picture::ready(bytes, p, scratch)?;
            let ocr_text = if ask.tools {
                ocr::text(&ready.png, scratch, "picture.png").unwrap_or_default()
            } else {
                String::new()
            };
            let mut facts = facts_of(bytes, is, ask, scratch);
            if let Some(f) = facts.as_object_mut() {
                f.insert("width".into(), json!(ready.width));
                f.insert("height".into(), json!(ready.height));
            }
            Ok(json!({
                "is": "picture",
                "image": base64::engine::general_purpose::STANDARD.encode(&ready.jpeg),
                "ocr_text": cut(ocr_text),
                "facts": facts,
            }))
        }
        Is::Pdf => {
            if !ask.tools {
                return Err(Refused::Unreadable);
            }
            let batch = pdf::read(bytes, ask.from, ask.pages.clamp(1, 50), scratch)?;
            Ok(json!({
                "is": "pdf",
                "text": cut(batch.text),
                "pages": batch.pages,
                "read": [batch.first, batch.last],
                "ocr": batch.ocr,
                "facts": facts_of(bytes, is, ask, scratch),
            }))
        }
    }
}

/// A picture's bytes without their location, or none when that can't be
/// done for certain.
pub fn strip(bytes: &[u8], kind: &str, base: &Path) -> Option<Vec<u8>> {
    if bytes.len() > MAX_BODY {
        return None;
    }
    let Ok(Is::Picture(_)) = sniff::sniff(bytes, kind) else {
        return None;
    };
    let scratch = Scratch::new(base).ok()?;
    let input = scratch.put("in.bin", bytes).ok()?;
    let out = scratch.dir.join("out.bin");
    if !facts::strip(&input.to_string_lossy(), &out.to_string_lossy(), &scratch) {
        return None;
    }
    std::fs::read(out).ok()
}
