//! specs/021 research R5: a request's status page, the URL a waiting
//! `execute` reply elicits. It shows the call, the agent and its state,
//! and where to decide; it has no form, button or script, so it grants
//! nothing, and its id is no secret. Nothing of the call's arguments.

use super::*;

pub(super) async fn status_page(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
) -> Response {
    match gw.approvals.get(&id).await {
        Ok(Some(r)) => {
            let owner = gw
                .agents
                .get(&r.agent)
                .map(|a| a.owner.clone())
                .unwrap_or_else(|| "the person".into());
            plain_page(
                "Waiting for a decision",
                &status_body(&r, &owner, approvals::now()),
            )
        }
        Ok(None) => (StatusCode::NOT_FOUND, "no such request").into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "approvals unavailable").into_response(),
    }
}

pub(super) fn status_body(r: &approvals::Request, owner: &str, now: u64) -> String {
    let state = match r.state.as_str() {
        "pending" if r.expires_at > now => format!("Waiting for {owner}'s approval."),
        "pending" | "expired" => "Expired; nothing was done.".into(),
        "denied" => "Denied; nothing was done.".into(),
        "running" | "approved" => "Approved, and running now.".into(),
        "done" => "Approved and done.".into(),
        other => escape(other, FieldKind::Text),
    };
    format!(
        "<p><b>{call}</b>, asked by the agent <b>{agent}</b>.</p><p>{state}</p>\
<p class=note>{owner} decides on the card in their chat, or with the link on their phone. This page can't decide.</p>",
        call = escape(&format!("{}.{}", r.connector, r.method), FieldKind::Text),
        agent = escape(&r.agent, FieldKind::Text),
        state = escape(&state, FieldKind::Text),
        owner = escape(owner, FieldKind::Text),
    )
}

/// A page with no script at all, and a policy that allows none.
fn plain_page(title: &str, body: &str) -> Response {
    let html = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>\
<title>{t}</title><style>body{{font:16px system-ui;margin:24px;max-width:720px}}.note{{font-size:14px;opacity:.8}}\
@media(prefers-color-scheme:dark){{body{{background:#111;color:#eee}}}}</style><h1>{t}</h1>{body}",
        t = escape(title, FieldKind::Text),
    );
    (
        [
            (
                axum::http::header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
            ),
            (axum::http::header::X_FRAME_OPTIONS, "DENY"),
        ],
        Html(html),
    )
        .into_response()
}
