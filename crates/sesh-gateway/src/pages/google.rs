//! Google consent and status, and Paperless status (specs/005).

use super::*;

pub(super) fn redirect_uri(gw: &Gateway) -> String {
    format!(
        "{}/google/callback",
        gw.settings.approvals_base_url.trim_end_matches('/')
    )
}

/// `sesh google connect`: a one-time consent link for an owner (specs/005
/// research.md R3).
pub(super) async fn google_consent(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let owner = b["owner"].as_str().unwrap_or("");
    if !known_owner(&gw, owner) {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "no such user"})),
        )
            .into_response();
    }
    let (id, secret) = gw.google.new_consent(owner);
    audit(
        &gw,
        "operator",
        Some("google"),
        None,
        "allowed",
        format!("google.consent requested for {owner}"),
    )
    .await;
    let base = gw.settings.approvals_base_url.trim_end_matches('/');
    Json(json!({"url": format!("{base}/google/start/{id}#{secret}"), "redirect_uri": redirect_uri(&gw)}))
        .into_response()
}

pub(super) async fn google_start_page() -> Response {
    page(
        "Connect Google to sesh",
        "<p>sesh will ask Google for read access to your mail, calendar and contacts, and to draft mail. \
Sending mail and adding events always ask you first.</p>\
<button id=go>Continue to Google</button><script>\
document.getElementById('go').onclick = async () => {\
 const r = await fetch(location.pathname, {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({secret: location.hash.slice(1)})});\
 const t = await r.json().catch(() => ({}));\
 if (t.redirect) location.href = t.redirect; else document.getElementById('result').textContent = t.message || ('Error ' + r.status);\
};</script>",
    )
    .into_response()
}

pub(super) async fn google_start(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let secret = b["secret"].as_str().unwrap_or("");
    match gw
        .google
        .start(
            &gw.settings.upstreams,
            &gw.secrets,
            &id,
            secret,
            &redirect_uri(&gw),
        )
        .await
    {
        Ok((url, _owner)) => Json(json!({"redirect": url})).into_response(),
        Err(m) => {
            audit(
                &gw,
                "operator",
                Some("google"),
                None,
                "refused",
                format!("google.consent refused: {m}"),
            )
            .await;
            msg(StatusCode::FORBIDDEN, &m)
        }
    }
}

pub(super) async fn google_callback(
    State(gw): State<Arc<Gateway>>,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    let state = q.get("state").map(String::as_str).unwrap_or("");
    let Some(code) = q.get("code") else {
        let why = q.get("error").map(String::as_str).unwrap_or("no code");
        return (
            StatusCode::BAD_REQUEST,
            page(
                "Google wasn't connected",
                &format!("<p>{}</p>", escape(why, FieldKind::Text)),
            ),
        )
            .into_response();
    };
    match gw
        .google
        .finish(
            &gw.settings.upstreams,
            &gw.secrets,
            state,
            code,
            &redirect_uri(&gw),
        )
        .await
    {
        Ok((owner, scopes)) => {
            // specs/033: a reply waiting on this link's card hears of it.
            if let Some((id, _)) = state.split_once('.') {
                gw.turns
                    .settle_card(id, crate::relay::turns::CardEnd::Saved);
            }
            audit(
                &gw,
                "operator",
                Some("google"),
                None,
                "allowed",
                format!("google.connected {owner} ({})", scopes.len()),
            )
            .await;
            page(
                "Google is connected",
                &format!(
                    "<p>sesh can now use Google for <b>{}</b>. You can close this page.</p>",
                    escape(&owner, FieldKind::Text)
                ),
            )
            .into_response()
        }
        Err(m) => {
            audit(
                &gw,
                "operator",
                Some("google"),
                None,
                "refused",
                format!("google.connect refused: {m}"),
            )
            .await;
            (
                StatusCode::FORBIDDEN,
                page(
                    "Google wasn't connected",
                    &format!("<p>{}</p>", escape(&m, FieldKind::Text)),
                ),
            )
                .into_response()
        }
    }
}

pub(super) async fn google_disconnect(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let owner = b["owner"].as_str().unwrap_or("");
    if !known_owner(&gw, owner) {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "no such user"})),
        )
            .into_response();
    }
    if gw
        .google
        .disconnect(&gw.settings.upstreams, &gw.secrets, owner)
        .await
        .is_err()
    {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    audit(
        &gw,
        "operator",
        Some("google"),
        None,
        "allowed",
        format!("google.disconnected {owner}"),
    )
    .await;
    Json(json!({"owner": owner, "state": "removed"})).into_response()
}

pub(super) async fn google_status(State(gw): State<Arc<Gateway>>, headers: HeaderMap) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let owners: Vec<String> = gw.users.all().into_iter().map(|u| u.name).collect();
    let mut out = vec![];
    for o in owners {
        let state = gw
            .google
            .status(&gw.secrets, &o)
            .await
            .unwrap_or_else(|_| "unavailable".into());
        out.push(json!({"owner": o, "state": state}));
    }
    Json(Value::Array(out)).into_response()
}

pub(super) async fn paperless_status(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let base = gw.settings.upstreams.paperless.trim_end_matches('/');
    match gw.paperless.check(base).await {
        Ok(()) => Json(json!({"state": "ok"})).into_response(),
        Err(m) => Json(json!({"state": "unavailable", "message": m})).into_response(),
    }
}
