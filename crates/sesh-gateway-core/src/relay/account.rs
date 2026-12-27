//! Signing in and the person's account (contracts/app-api.md §2, §3).

use super::{Relay, clear_cookie, field, json_body, refused, set_cookie, signin_refused, who};
use crate::signin::PASSWORD_MAX;
use axum::extract::{Path, Request, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;
use std::sync::Arc;

/// A new sign-in's answer: no content, and its cookie.
fn signed(token: &str) -> Response {
    (
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, set_cookie(token))],
    )
        .into_response()
}

/// A passkey ceremony's options, as the page hands them to the browser.
fn options(o: Result<serde_json::Value, crate::signin::Refused>) -> Response {
    match o {
        Ok(v) => axum::Json(v).into_response(),
        Err(e) => signin_refused(e),
    }
}

/// `POST /api/signin/password` `{user, password, device}`.
pub(super) async fn sign_in_password(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(b) = json_body(req).await else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let (Some(user), Some(password)) = (
        field(&b, "user", 64),
        field(&b, "password", PASSWORD_MAX * 4),
    ) else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let device = field(&b, "device", 400).unwrap_or("");
    match r
        .kernel
        .sign_in_password(user.trim(), password, device)
        .await
    {
        Ok(t) => signed(&t),
        Err(e) => signin_refused(e),
    }
}

/// `POST /api/signin/passkey/begin`: request options for a discoverable
/// passkey.
pub(super) async fn passkey_begin(State(r): State<Arc<Relay>>) -> Response {
    options(r.kernel.passkey_signin_begin().await)
}

/// `POST /api/signin/passkey/finish` `{assertion, device}`.
pub(super) async fn passkey_finish(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(b) = json_body(req).await else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let Some(assertion) = b.get("assertion").filter(|a| a.is_object()) else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let device = field(&b, "device", 400).unwrap_or("");
    match r.kernel.passkey_signin_finish(assertion, device).await {
        Ok(t) => signed(&t),
        Err(e) => signin_refused(e),
    }
}

/// `POST /api/first/check` `{token}`: whose open link it is.
pub(super) async fn first_check(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(b) = json_body(req).await else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let token = field(&b, "token", 128).unwrap_or("");
    match r.kernel.first_link_owner(token).await {
        Ok(o) => axum::Json(json!({"user": o.0})).into_response(),
        Err(e) => signin_refused(e),
    }
}

/// `POST /api/first/password` `{token, password, device}`.
pub(super) async fn first_password(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(b) = json_body(req).await else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let (Some(token), Some(password)) = (
        field(&b, "token", 128),
        field(&b, "password", PASSWORD_MAX * 4),
    ) else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let device = field(&b, "device", 400).unwrap_or("");
    match r.kernel.first_password(token, password, device).await {
        Ok(t) => signed(&t),
        Err(e) => signin_refused(e),
    }
}

/// `POST /api/first/passkey/begin` `{token}`: creation options for the
/// link's owner.
pub(super) async fn first_passkey_begin(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(b) = json_body(req).await else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let token = field(&b, "token", 128).unwrap_or("");
    options(r.kernel.first_passkey_begin(token).await)
}

/// `POST /api/first/passkey/finish` `{token, attestation, device}`.
pub(super) async fn first_passkey_finish(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(b) = json_body(req).await else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let (Some(token), Some(attestation)) = (
        field(&b, "token", 128),
        b.get("attestation").filter(|a| a.is_object()),
    ) else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let device = field(&b, "device", 400).unwrap_or("");
    match r
        .kernel
        .first_passkey_finish(token, attestation, device)
        .await
    {
        Ok(t) => signed(&t),
        Err(e) => signin_refused(e),
    }
}

/// `POST /api/signout`.
pub(super) async fn sign_out(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    match r.kernel.sign_out(&s).await {
        Ok(()) => (
            StatusCode::NO_CONTENT,
            [(header::SET_COOKIE, clear_cookie())],
        )
            .into_response(),
        Err(e) => signin_refused(e),
    }
}

/// `POST /api/signout/others`.
pub(super) async fn sign_out_others(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    match r.kernel.sign_out_others(&s).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => signin_refused(e),
    }
}

/// `GET /api/me`: the person, their agents with a runtime, how they sign
/// in, their sign-ins.
pub(super) async fn me(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    let k = &r.kernel;
    let agents: Vec<_> = k
        .agents_of(&s.owner)
        .into_iter()
        .filter(|a| a.runtime.is_some())
        .map(|a| json!({"id": a.id, "name": a.name}))
        .collect();
    let methods = match k.methods(&s.owner).await {
        Ok(m) => m,
        Err(e) => return signin_refused(e),
    };
    let signins = match k.signins_of(&s).await {
        Ok(l) => l,
        Err(e) => return signin_refused(e),
    };
    let w = k.whereabouts_of(&s.owner).await.ok();
    let https = k
        .settings
        .app_origins
        .iter()
        .find(|o| o.starts_with("https://"))
        .cloned();
    axum::Json(json!({
        "user": s.owner.0,
        "agents": agents,
        "methods": methods,
        "signins": signins
            .into_iter()
            .map(|l| json!({"current": l.current, "device": l.device, "used_at": crate::chats::moment_of(l.used_at, l.used_at_zone.as_deref())}))
            .collect::<Vec<_>>(),
        "https_origin": https,
        // The zone sesh uses for them, and whether one was given
        // (specs/124 FR-010).
        "zone": w.as_ref().map(|w| w.zone.clone()).unwrap_or_else(|| "UTC".into()),
        "zone_given": w.as_ref().is_some_and(|w| w.zone_from.is_some()),
        "zone_from": w.as_ref().and_then(|w| w.zone_from).map(|f| match f {
            crate::whereabouts::From::Page => "browser",
            crate::whereabouts::From::Operator => "operator",
        }),
    }))
    .into_response()
}

/// `POST /api/methods/password` `{current?, password}`.
pub(super) async fn set_password(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    let Some(b) = json_body(req).await else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let Some(new) = field(&b, "password", PASSWORD_MAX * 4) else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let current = field(&b, "current", PASSWORD_MAX * 4);
    match r.kernel.set_password(&s, current, new).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => signin_refused(e),
    }
}

/// `POST /api/methods/passkey/begin`: creation options for a new passkey,
/// with a check in the last ten minutes.
pub(super) async fn add_passkey_begin(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    options(r.kernel.add_passkey_begin(&s).await)
}

/// `POST /api/methods/passkey/finish` `{attestation, device}`.
pub(super) async fn add_passkey_finish(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    let Some(b) = json_body(req).await else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let Some(attestation) = b.get("attestation").filter(|a| a.is_object()) else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let device = field(&b, "device", 400).unwrap_or("");
    match r.kernel.add_passkey_finish(&s, attestation, device).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => signin_refused(e),
    }
}

/// `DELETE /api/methods/{id}`.
pub(super) async fn remove_method(
    State(r): State<Arc<Relay>>,
    Path(id): Path<String>,
    req: Request,
) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    match r.kernel.remove_method(&s, &id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => signin_refused(e),
    }
}
