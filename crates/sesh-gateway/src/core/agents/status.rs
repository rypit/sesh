//! An ask's status page (L-APR-035, L-APR-036): where an MCP elicitation
//! points. It says which agent waits for its owner's answer, for which
//! action, and whether it is still waiting, and nothing else: no script,
//! form, button, input, link, argument value or person's name, in no
//! frame. It cannot decide anything: only `GET` is served (a `POST` is
//! 405), and the ask stays as it is.
//!
//! Its address carries a token, an HMAC of the ask's id under a key the
//! gateway draws at start and keeps in memory (threat model F32): only
//! the elicitation that pointed at it opens it. A wrong token, or an
//! unknown id, is 404, the same answer; after a restart old addresses
//! are 404 too.

use crate::core::asks;
use crate::core::data::Scope;
use crate::core::kernel::Kernel;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::sync::Arc;

/// The key of status page addresses: random, drawn at start, in memory.
pub struct StatusKey(Vec<u8>);

impl Default for StatusKey {
    fn default() -> StatusKey {
        StatusKey(sesh_core::util::random_bytes(32).expect("the system's random source"))
    }
}

impl StatusKey {
    fn mac(&self) -> Hmac<Sha256> {
        <Hmac<Sha256> as KeyInit>::new_from_slice(&self.0).expect("any key length")
    }

    fn token(&self, id: &str) -> String {
        let mut m = self.mac();
        m.update(id.as_bytes());
        sesh_core::util::hex(&m.finalize().into_bytes())
    }

    /// Whether `token` is ask `id`'s, compared in constant time.
    fn opens(&self, id: &str, token: &str) -> bool {
        let Some(t) = unhex(token) else {
            return false;
        };
        let mut m = self.mac();
        m.update(id.as_bytes());
        m.verify_slice(&t).is_ok()
    }
}

/// `s` as bytes, if it is 64 lowercase hexadecimal characters.
fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() != 64
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    (0..32)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok())
        .collect()
}

impl Kernel {
    /// Ask `id`'s status page, as a path: `/status/<id>/<token>`.
    pub fn status_path(&self, id: &str) -> String {
        format!("/status/{id}/{}", self.status_key.token(id))
    }
}

fn escape(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            '\'' => "&#39;".into(),
            c => c.to_string(),
        })
        .collect()
}

fn page(status: StatusCode, text: &str) -> Response {
    let html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>sesh</title></head>\
         <body><p>{}</p></body></html>",
        escape(text)
    );
    (
        status,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; frame-ancestors 'none'",
            ),
            (header::X_FRAME_OPTIONS, "DENY"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        html,
    )
        .into_response()
}

/// `GET /status/<ask>/<token>`.
pub async fn status(
    State(k): State<Arc<Kernel>>,
    Path((id, token)): Path<(String, String)>,
) -> Response {
    let plain = !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && k.status_key.opens(&id, &token);
    let found = if plain {
        async {
            let mut conn = k.pool.conn().await?;
            let tx = conn.begin(Scope::all_owners()).await?;
            let a = asks::get(&tx.rows(), &id).await?;
            tx.commit().await?;
            Ok::<_, crate::core::data::Error>(a)
        }
        .await
        .ok()
        .flatten()
    } else {
        None
    };
    let Some(a) = found else {
        return page(StatusCode::NOT_FOUND, "There is no such request.");
    };
    let asker = match k.directory.agent(&a.agent) {
        Some(ag) if ag.shown() != ag.name => format!("{} ({})", ag.shown(), ag.name),
        Some(ag) => ag.name,
        None => format!("Agent {}", a.agent),
    };
    let state = match a.state.as_str() {
        "pending" if a.expires_at > k.now() => "still waiting; decide on the card in your chat",
        "pending" | "expired" => "expired",
        "denied" => "declined",
        _ => "approved",
    };
    page(
        StatusCode::OK,
        &format!(
            "{asker} is waiting for its owner's answer to {}.{}: {state}.",
            a.feature, a.action
        ),
    )
}
