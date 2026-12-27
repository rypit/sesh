//! A person's files in the chat app (contract §7): sent one at a time,
//! kept once by the core as the owner's (`core/sent.rs`), and fetched
//! back only by the owner. A kind sesh doesn't take is refused before a
//! byte is kept; a file is shown in the page only as a raster image or a
//! PDF, and anything else is a download.

use super::{refused, who};
use crate::sent::MAX_BYTES;
use axum::body::Body;
use axum::extract::{Multipart, Path, Request, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use std::sync::Arc;

use super::Relay;

/// The kinds a person may send: documents, pictures, sound and film,
/// plain text and the office formats. Anything else is refused.
pub fn taken(mime: &str) -> bool {
    let m = mime.to_ascii_lowercase();
    let (top, sub) = m.split_once('/').unwrap_or(("", ""));
    match top {
        "image" | "audio" | "video" => true,
        "text" => sub != "html" && sub != "javascript",
        "application" => {
            sub == "pdf"
                || sub == "json"
                || sub == "zip"
                || sub == "msword"
                || sub == "rtf"
                || sub == "epub+zip"
                || sub.starts_with("vnd.openxmlformats-officedocument.")
                || sub.starts_with("vnd.oasis.opendocument.")
                || sub.starts_with("vnd.ms-")
                || sub == "vnd.apple.pages"
                || sub == "vnd.apple.numbers"
                || sub == "vnd.apple.keynote"
        }
        _ => false,
    }
}

/// Whether a file may be shown in the page: a raster image or a PDF.
fn shown_inline(mime: &str) -> bool {
    matches!(
        mime,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "image/heic" | "application/pdf"
    )
}

/// `POST /api/files`: one file, `multipart/form-data` → `{id, name,
/// type, size}`.
pub(super) async fn send(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    let mut parts =
        match <Multipart as axum::extract::FromRequest<()>>::from_request(req, &()).await {
            Ok(m) => m,
            Err(_) => return refused(StatusCode::BAD_REQUEST, "body"),
        };
    let field = match parts.next_field().await {
        Ok(Some(f)) => f,
        Ok(None) => return refused(StatusCode::BAD_REQUEST, "body"),
        Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            return refused(StatusCode::PAYLOAD_TOO_LARGE, "too_large");
        }
        Err(_) => return refused(StatusCode::BAD_REQUEST, "body"),
    };
    let name = field.file_name().unwrap_or("file").to_string();
    let mime = crate::sent::clean_mime(field.content_type().unwrap_or(""));
    if !taken(&mime) {
        r.kernel
            .audit_relay(Some(s.owner.as_str()), "file", "a kind sesh doesn't take")
            .await;
        return refused(StatusCode::UNSUPPORTED_MEDIA_TYPE, "kind");
    }
    let mut bytes: Vec<u8> = vec![];
    let mut field = field;
    loop {
        match field.chunk().await {
            Ok(Some(c)) => {
                if bytes.len() + c.len() > MAX_BYTES {
                    return refused(StatusCode::PAYLOAD_TOO_LARGE, "too_large");
                }
                bytes.extend_from_slice(&c);
            }
            Ok(None) => break,
            Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => {
                return refused(StatusCode::PAYLOAD_TOO_LARGE, "too_large");
            }
            Err(_) => return refused(StatusCode::BAD_REQUEST, "body"),
        }
    }
    match r.kernel.sent_put(&s.owner, &name, &mime, bytes).await {
        Ok(f) => (StatusCode::CREATED, axum::Json(crate::refs::file_item(&f))).into_response(),
        Err(crate::refs::ShelfError::TooLarge) => {
            refused(StatusCode::PAYLOAD_TOO_LARGE, "too_large")
        }
        Err(_) => refused(StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
    }
}

/// `GET /api/files/{id}`: one of the owner's files.
pub(super) async fn get(
    State(r): State<Arc<Relay>>,
    Path(id): Path<String>,
    req: Request,
) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    let k = &r.kernel;
    let f = match k.sent_find(&s.owner, &id).await {
        Ok(Some(f)) => f,
        Ok(None) => return refused(StatusCode::NOT_FOUND, "not_found"),
        Err(_) => return refused(StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
    };
    let bytes = match k.sent_bytes(&s.owner, &f.id, MAX_BYTES).await {
        Ok(b) => b,
        Err(crate::refs::ShelfError::Gone) => return refused(StatusCode::NOT_FOUND, "not_found"),
        Err(_) => return refused(StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
    };
    let inline = shown_inline(&f.mime);
    // The name only as plain characters, for the download's name.
    let plain: String = f
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || " ._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let disposition = format!(
        "{}; filename=\"{plain}\"",
        if inline { "inline" } else { "attachment" }
    );
    let mime = if inline {
        f.mime.as_str()
    } else {
        "application/octet-stream"
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_DISPOSITION, disposition)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "private, no-store")
        .header(
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; sandbox",
        )
        .body(Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_kinds_sesh_reads_are_taken_and_only_pictures_and_pdfs_are_shown() {
        for ok in [
            "image/png",
            "application/pdf",
            "text/plain",
            "text/csv",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "audio/mpeg",
        ] {
            assert!(taken(ok), "{ok}");
        }
        for no in [
            "text/html",
            "application/x-msdownload",
            "application/octet-stream",
            "application/x-sh",
            "",
        ] {
            assert!(!taken(no), "{no}");
        }
        assert!(shown_inline("image/png") && shown_inline("application/pdf"));
        assert!(!shown_inline("image/svg+xml") && !shown_inline("text/plain"));
    }
}
