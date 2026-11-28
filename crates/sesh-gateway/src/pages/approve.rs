//! The person's approval page and one-time credential form (contracts/approvals.md
//! and credentials.md).

use super::*;

pub(super) async fn approve_page(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
) -> Response {
    match gw.approvals.get(&id).await {
        Ok(Some(r)) => page(
            "Approve this action?",
            &format!(
                "<pre>{}</pre><p>State: {}</p><button onclick='send({{decision:\"approve\"}})'>Approve</button>\
<button onclick='send({{decision:\"deny\"}})'>Deny</button>",
                escape(&r.shown_text),
                escape(&r.state)
            ),
        )
        .into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, "no such request").into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "approvals unavailable").into_response(),
    }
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
    match approvals::decide(&gw.approvals, &id, secret, approve, approvals::now()).await {
        Ok(Decided::Done(state)) => {
            let outcome = if state == "approved" {
                "allowed"
            } else {
                "refused"
            };
            audit(&gw, &agent, c, m, outcome, format!("approval {id} {state}")).await;
            msg(
                StatusCode::OK,
                if approve {
                    "Approved. The agent can now run it once."
                } else {
                    "Denied. It won't run."
                },
            )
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
