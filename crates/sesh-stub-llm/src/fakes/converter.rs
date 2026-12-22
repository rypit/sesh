//! The fake of the converter (specs/106, contracts/converter.md), for
//! the eval: the eval gateway's converter is this, under
//! `/fake/converter`. It is the core's component, not a feature's, so it
//! is one module of its own. The real converter runs in the household's
//! stack.
//!
//! - `POST /fake/converter/read`: text as text; a PDF's text, from the
//!   fakes' own PDFs (`pdf::pdf`); a picture as a tiny JPEG with no OCR
//!   text; anything else unread, as an unknown kind.
//! - `POST /fake/converter/strip`: the same bytes (no fake file holds a
//!   location).

use super::{Reply, Req};
use serde_json::json;

const PREFIX: &str = "/fake/converter/";

/// A JPEG's first bytes, enough for the gateway's check.
const TINY_JPEG: &[u8] = &[0xff, 0xd8, 0xff, 0xe0, 0, 0x10, b'J', b'F', b'I', b'F'];

/// The text a fakes' PDF holds: each `(…) Tj`'s string.
fn pdf_text(b: &[u8]) -> String {
    let s = String::from_utf8_lossy(b);
    let mut out = vec![];
    let mut rest = s.as_ref();
    while let Some(end) = rest.find(") Tj") {
        if let Some(start) = rest[..end].rfind('(') {
            out.push(rest[start + 1..end].to_string());
        }
        rest = &rest[end + 4..];
    }
    out.join("\n")
}

/// The reply for a request to these routes, or `None` when it isn't one.
pub fn handle(r: &Req) -> Option<Reply> {
    let rest = r.path().strip_prefix(PREFIX)?;
    let kind = r.query("kind").unwrap_or_default();
    Some(match (r.method, rest) {
        ("POST", "read") => {
            let v = if r.body.is_empty() {
                json!({"refused": "empty"})
            } else if r.body.starts_with(b"%PDF") {
                json!({"is": "pdf", "text": pdf_text(r.body), "pages": 1, "read": [1, 1]})
            } else if kind.starts_with("image/") {
                use base64::Engine;
                json!({"is": "picture", "ocr_text": "",
                    "image": base64::engine::general_purpose::STANDARD.encode(TINY_JPEG)})
            } else if kind.starts_with("text/") {
                json!({"is": "text", "text": String::from_utf8_lossy(r.body)})
            } else {
                json!({"refused": "unknown_kind"})
            };
            Reply::json(200, &v)
        }
        ("POST", "strip") => Reply::new(200, "application/octet-stream", r.body.to_vec()),
        _ => Reply::json(404, &json!({})),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req<'a>(url: &'a str, body: &'a [u8]) -> Req<'a> {
        Req {
            method: "POST",
            url,
            host: "",
            cookie: "",
            content_type: "",
            authorization: "",
            mcp_method: "",
            mcp_name: "",
            body,
        }
    }

    #[test]
    fn a_fakes_pdf_reads_back_as_its_text() {
        let pdf = super::super::pdf::pdf("Boat insurance policy NB-20417");
        let r = handle(&req("/fake/converter/read?kind=application%2Fpdf", &pdf)).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
        assert_eq!(v["text"], "Boat insurance policy NB-20417");
        let r = handle(&req("/fake/converter/read?kind=text%2Fplain", b"hello")).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
        assert_eq!(v["text"], "hello");
        assert!(handle(&req("/elsewhere", b"")).is_none());
    }
}
