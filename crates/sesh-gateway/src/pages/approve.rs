//! The person's approval page and one-time credential form (contracts/approvals.md
//! and credentials.md).

use super::*;

pub(super) async fn approve_page(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
) -> Response {
    match gw.approvals.get(&id).await {
        Ok(Some(r)) => strict_page("Approve this action?", &approval_body(&r, approvals::now())),
        Ok(None) => (StatusCode::NOT_FOUND, "no such request").into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "approvals unavailable").into_response(),
    }
}

/// The page for one request (specs/012 contracts/approvals.md): the
/// gateway's heading, the stored call field by field, then the buttons
/// while it waits, or what became of it.
pub(super) fn approval_body(r: &approvals::Request, now: u64) -> String {
    use crate::approvals::{fields, render};
    let mut b = format!("<p>{}</p>", escape(&r.shown_text));
    let shown = r.fields.as_ref().map(fields::from_json);
    if let Some(f) = &shown {
        b.push_str(&render::fields_html(f));
        b.push_str(
            "<p class=note>Each value is exactly what the agent sent, shown in full. Hidden characters appear as ⟦U+…⟧.</p>",
        );
    }
    match r.state.as_str() {
        "pending" if r.expires_at > now && shown.is_some() => b.push_str(&format!(
            "<p><b>Approving carries this out now, once.</b> It expires in {} minutes.</p>\
<button data-decision=approve>Approve</button><button data-decision=deny>Deny</button>",
            r.expires_at.saturating_sub(now).div_ceil(60)
        )),
        "pending" if shown.is_none() => b.push_str(
            "<p>This request was made before an update, and can't be approved here. Ask the agent to try again.</p>",
        ),
        "pending" | "expired" => b.push_str("<p>This request expired; nothing was done.</p>"),
        "denied" => b.push_str(&format!(
            "<p>Denied ({}); nothing was done.</p>",
            escape(r.reason.as_deref().unwrap_or("denied by the person"))
        )),
        "running" => b.push_str("<p>Approved, and running now.</p>"),
        "done" => {
            b.push_str(&format!(
                "<p><b>{}</b></p>",
                escape(r.outcome_text.as_deref().unwrap_or("Done."))
            ));
            b.push_str(if r.delivered_at.is_some() {
                "<p class=note>The agent has been told.</p>"
            } else {
                "<p class=note>The agent hasn't collected the outcome yet.</p>"
            });
        }
        other => b.push_str(&format!("<p>State: {}</p>", escape(other))),
    }
    b
}

pub(super) async fn approve(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let secret = b["secret"].as_str().unwrap_or("");
    let approve = match b["decision"].as_str() {
        Some("approve") => true,
        Some("deny") => false,
        _ => return msg(StatusCode::BAD_REQUEST, "decision must be approve or deny"),
    };
    let req = gw.approvals.get(&id).await.ok().flatten();
    let (agent, c, m) = req
        .as_ref()
        .map(|r| {
            (
                r.agent.clone(),
                Some(r.connector.clone()),
                Some(r.method.clone()),
            )
        })
        .unwrap_or(("unknown".into(), None, None));
    let (c, m) = (c.as_deref(), m.as_deref());
    let now = approvals::now();
    match approvals::decide(&gw.approvals, &id, secret, approve, now).await {
        Ok(Decided::Approved(r)) => {
            // The decision is recorded before anything runs: if it can't
            // be, nothing runs (specs/012 research.md R6).
            if !audit(
                &gw,
                &agent,
                c,
                m,
                "allowed",
                format!("approval {id} approved"),
            )
            .await
            {
                return msg(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "The audit log is unavailable; nothing was done.",
                );
            }
            match gw.approvals.start_run(&id, now).await {
                Ok(true) => {}
                Ok(false) => return msg(StatusCode::CONFLICT, "Already decided."),
                Err(_) => {
                    return msg(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "Approvals are unavailable; nothing was done.",
                    );
                }
            }
            let o = crate::calls::run_approved(&gw, &r).await;
            let hold = now + gw.settings.approval_outcome_hold_secs;
            // If this fails, the request stays running, and the next start
            // marks its outcome unknown; it never runs again.
            let _ = gw.approvals.finish_run(&id, &o, hold).await;
            (
                StatusCode::OK,
                Json(json!({"state": "done", "outcome": o.kind, "message": o.text})),
            )
                .into_response()
        }
        Ok(Decided::Denied) => {
            audit(
                &gw,
                &agent,
                c,
                m,
                "refused",
                format!("approval {id} denied"),
            )
            .await;
            (
                StatusCode::OK,
                Json(json!({"state": "denied", "message": "Denied. It won't run."})),
            )
                .into_response()
        }
        Ok(Decided::Forbidden) => {
            audit(
                &gw,
                &agent,
                c,
                m,
                "refused",
                "approval refused: wrong secret".into(),
            )
            .await;
            msg(StatusCode::FORBIDDEN, "This link isn't valid.")
        }
        Ok(Decided::NotFound) => {
            audit(
                &gw,
                &agent,
                c,
                m,
                "refused",
                "approval refused: unknown".into(),
            )
            .await;
            msg(StatusCode::FORBIDDEN, "This link isn't valid.")
        }
        Ok(Decided::Conflict(state)) => {
            audit(
                &gw,
                &agent,
                c,
                m,
                "refused",
                format!("approval refused: already {state}"),
            )
            .await;
            msg(StatusCode::CONFLICT, &format!("Already {state}."))
        }
        Ok(Decided::Gone) => {
            audit(
                &gw,
                &agent,
                c,
                m,
                "refused",
                format!("approval {id} expired"),
            )
            .await;
            msg(StatusCode::GONE, "This request expired.")
        }
        Err(_) => msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Approvals are unavailable.",
        ),
    }
}

pub(super) async fn form_page(State(gw): State<Arc<Gateway>>, Path(id): Path<String>) -> Response {
    match gw.approvals.get_form(&id).await {
        Ok(Some(f)) if f.used_at.is_some() => (StatusCode::GONE, "This link was already used.").into_response(),
        Ok(Some(f)) if f.connector == "browser" => {
            let label = gw.browser.site_forms.locked().get(&f.name).cloned();
            let Some((owner, site)) = label else {
                return (StatusCode::GONE, "This link expired; ask for a new one.").into_response();
            };
            let field = |id: &str, label: &str, kind: &str, auto: &str| {
                format!("<p><label>{label}<br><input id={id} type={kind} autocomplete={auto} style='width:100%;font-size:16px;padding:8px'></label></p>")
            };
            page(
                &format!("Login for {}", escape(&site)),
                &format!(
                    "<p>Your login for <b>{}</b> ({}). It goes straight to sesh's secret store; the agent can use it only on {} and never sees it.</p>{}{}{}\
<p><button onclick='send({{value: JSON.stringify({{username: document.getElementById(\"u\").value, password: document.getElementById(\"p\").value, totp: document.getElementById(\"t\").value}})}})'>Save</button></p>",
                    escape(&site),
                    escape(&owner),
                    escape(&site),
                    field("u", "User name or email", "text", "off"),
                    field("p", "Password", "password", "off"),
                    field("t", "Authenticator key (optional, the code shown when setting up two-factor sign-in)", "password", "off"),
                ),
            )
            .into_response()
        }
        Ok(Some(f)) => page(
            &format!("Credential for {}", f.connector),
            &format!(
                "<p>Paste the value of <b>{}</b> for <b>{}</b>. It goes straight to sesh's secret store; no agent will see it.</p>\
<input id=v type=password autocomplete=off style='width:100%;font-size:16px;padding:8px'><p>\
<button onclick='send({{value: document.getElementById(\"v\").value}})'>Save</button></p>",
                escape(&f.name),
                escape(&f.connector)
            ),
        )
        .into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, "no such form").into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "unavailable").into_response(),
    }
}

pub(super) async fn form_submit(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let secret = b["secret"].as_str().unwrap_or("");
    let value = b["value"].as_str().unwrap_or("");
    let Ok(Some(f)) = gw.approvals.get_form(&id).await else {
        return msg(StatusCode::FORBIDDEN, "This link isn't valid.");
    };
    let what = format!("{}/{}", f.connector, f.name);
    if !approvals::ct_eq(&approvals::sha256_hex(secret), &f.secret_sha256) {
        audit(
            &gw,
            "operator",
            Some(&f.connector),
            None,
            "refused",
            format!("credential.fill refused {what}: wrong secret"),
        )
        .await;
        return msg(StatusCode::FORBIDDEN, "This link isn't valid.");
    }
    if f.used_at.is_some() {
        audit(
            &gw,
            "operator",
            Some(&f.connector),
            None,
            "refused",
            format!("credential.fill refused {what}: already used"),
        )
        .await;
        return msg(StatusCode::CONFLICT, "This link was already used.");
    }
    if f.expires_at <= approvals::now() {
        return msg(StatusCode::GONE, "This link expired.");
    }
    if value.is_empty() || value.len() > 8192 {
        return msg(
            StatusCode::BAD_REQUEST,
            "The value must be 1 to 8192 characters.",
        );
    }
    if f.connector == "browser" {
        let v: Value = serde_json::from_str(value).unwrap_or(Value::Null);
        let filled = |k: &str| v[k].as_str().is_some_and(|s| !s.is_empty());
        if !filled("username") || !filled("password") {
            return msg(
                StatusCode::BAD_REQUEST,
                "Fill in the user name and the password.",
            );
        }
        if v["totp"].as_str().is_some_and(|t| !t.trim().is_empty())
            && crate::browser::totp::base32(v["totp"].as_str().unwrap_or("")).is_none()
        {
            return msg(
                StatusCode::BAD_REQUEST,
                "That authenticator key isn't valid (letters A-Z and digits 2-7).",
            );
        }
    }
    match gw.approvals.use_form(&id, approvals::now()).await {
        Ok(true) => {}
        _ => return msg(StatusCode::CONFLICT, "This link was already used."),
    }
    if gw
        .secrets
        .put(&sesh_core::credential_key(&f.connector, &f.name), value)
        .await
        .is_err()
    {
        return msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "The secret store is unavailable; ask for a new link.",
        );
    }
    audit(
        &gw,
        "operator",
        Some(&f.connector),
        None,
        "allowed",
        format!("credential.fill {what}"),
    )
    .await;
    msg(StatusCode::OK, "Saved. You can close this page.")
}
