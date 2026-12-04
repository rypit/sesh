//! An ask's status page (L-APR-035, L-APR-036): where an MCP elicitation
//! points. It says who waits for whom, for which action, and whether it
//! is still waiting, and nothing else: no script, form, button, input,
//! link or argument value, in no frame. It cannot decide anything: only
//! `GET` is served (a `POST` is 405), and the ask stays as it is. An
//! unknown id is 404.

use crate::core::asks;
use crate::core::data::Scope;
use crate::core::kernel::Kernel;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use std::sync::Arc;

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

/// `GET /status/<ask>`.
pub async fn status(State(k): State<Arc<Kernel>>, Path(id): Path<String>) -> Response {
    let plain = !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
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
        "pending" if a.expires_at > k.now() => {
            "still waiting; decide on the card in your chat or on your phone"
        }
        "pending" | "expired" => "expired",
        "denied" => "declined",
        _ => "approved",
    };
    page(
        StatusCode::OK,
        &format!(
            "{asker} is waiting for {}'s answer to {}.{}: {state}.",
            a.owner, a.feature, a.action
        ),
    )
}
