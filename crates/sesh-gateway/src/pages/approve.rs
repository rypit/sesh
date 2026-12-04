//! The person's approval page and one-time credential form (contracts/approvals.md
//! and credentials.md).

use super::*;

/// The request's heading as the person reads it: the gateway's stored
/// text, with "Agent <id>" written as "<display name> (<id>)".
pub(super) fn heading(r: &approvals::Request, shown: Option<&str>) -> String {
    let rest = r
        .shown_text
        .strip_prefix("Agent ")
        .and_then(|t| t.strip_prefix(r.agent.as_str()))
        .filter(|t| t.starts_with(' '));
    match (shown, rest) {
        (Some(_), Some(rest)) => format!("{}{rest}", approvals::asker(shown, &r.agent)),
        _ => r.shown_text.clone(),
    }
}

/// The display name of the agent that asked, if it still exists.
fn shown_name(gw: &Gateway, r: &approvals::Request) -> Option<String> {
    approvals::display_name(&gw.agents, &r.agent)
}

pub(super) async fn approve_page(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
) -> Response {
    match gw.approvals.get(&id).await {
        Ok(Some(r)) => strict_page(
            "Approval",
            &approval_body(&r, shown_name(&gw, &r).as_deref(), approvals::now()),
        ),
        Ok(None) => (StatusCode::NOT_FOUND, "no such request").into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "approvals unavailable").into_response(),
    }
}

/// The page for one request (specs/012 contracts/approvals.md, specs/032):
/// the gateway's question, a summary of the stored call, the buttons
/// while it waits or what became of it, and the call field by field.
///
/// `shown` is the agent's display name, when the agent still exists: the
/// person sees it with the id in brackets (specs/024 FR-003). The stored
/// request is unchanged and names the id only.
pub(super) fn approval_body(r: &approvals::Request, name: Option<&str>, now: u64) -> String {
    use crate::approvals::{fields, render};
    let (question, yes, no) = render::words(&r.connector, &r.method);
    // The chat names the agent above the card; the details name it too.
    let mut b = format!("<p class=who>Approval Required</p><h1 class=ask>{question}</h1>");
    let asked = escape(&heading(r, name), FieldKind::Text);
    let shown = r.fields.as_ref().map(fields::from_json);
    if shown.is_none() {
        // Nothing to summarise: the request as it was stored.
        b.push_str(&format!("<p>{asked}</p>"));
    }
    let mut look = render::Look::default();
    if let Some(f) = &shown {
        let (summary, l) = render::summary_html(&r.connector, &r.method, f);
        b.push_str(&summary);
        look = l;
    }
    // specs/032 FR-007: what needs a second look says so, above the buttons.
    let mut notes = vec![];
    if look.hidden {
        notes.push("it contains hidden or look-alike characters, marked where they stand");
    }
    if look.unplaced {
        notes.push("there is more to it than this summary shows");
    }
    if !notes.is_empty() {
        b.push_str(&format!(
            "<p class=warn>Look at this one closely: {}. The details are open below.</p>",
            notes.join(", and ")
        ));
    }
    match r.state.as_str() {
        "pending" if r.expires_at > now && shown.is_some() => {
            // What only the person chooses on this request (specs/022).
            if let Some(c) = &r.choices {
                b.push_str(&render::choices_html(&fields::choices_from_json(c)));
            }
            b.push_str(&format!(
                "<div class=row><button class=go data-decision=approve>{yes}</button>\
<button class=alt data-decision=deny>{no}</button><span class=exp>Expires in {} minutes</span></div>",
                r.expires_at.saturating_sub(now).div_ceil(60)
            ));
            let standing = standing_html(r, name);
            if !standing.is_empty() {
                b.push_str(&format!(
                    "<details class=more><summary>Always allow or deny requests like this</summary>{standing}</details>"
                ));
            }
        }
        "pending" if shown.is_none() => b.push_str(
            "<p>This request was made before an update, and can't be approved here. Ask the agent to try again.</p>",
        ),
        "pending" | "expired" => b.push_str("<p>This request expired; nothing was done.</p>"),
        "denied" => b.push_str(&format!(
            "<p>Denied ({}); nothing was done.</p>",
            escape(r.reason.as_deref().unwrap_or("denied by the person"), FieldKind::Text)
        )),
        "running" => b.push_str("<p>Approved, and running now.</p>"),
        "done" => {
            b.push_str(&format!(
                "<p><b>{}</b></p>",
                escape(r.outcome_text.as_deref().unwrap_or("Done."), FieldKind::Text)
            ));
            b.push_str(if r.delivered_at.is_some() {
                "<p class=note>The agent has been told.</p>"
            } else {
                "<p class=note>The agent hasn't collected the outcome yet.</p>"
            });
        }
        other => b.push_str(&format!("<p>State: {}</p>", escape(other, FieldKind::Text))),
    }
    // specs/032 FR-006: the whole call, one tap away. Nothing has
    // happened while it waits, so it is told in the future.
    if let Some(f) = &shown {
        let (title, note) = match r.state.as_str() {
            "pending" if r.expires_at > now => (
                "Exactly what will be done",
                "If you approve, this call will be made with exactly these values, shown in full. Nothing has been done yet.",
            ),
            "running" | "done" => (
                "Exactly what was done",
                "The call was made with exactly these values, shown in full.",
            ),
            _ => (
                "Exactly what was asked",
                "The call would have been made with exactly these values, shown in full. Nothing was done.",
            ),
        };
        b.push_str(&format!(
            "<details class=more{}><summary>{title}</summary><p>{asked}</p>{}\
<p class=note>{note} Hidden characters appear as ⟦U+…⟧.</p></details>",
            if notes.is_empty() { "" } else { " open" },
            render::fields_html(f)
        ));
    }
    b
}

/// The standing choices for a request whose action offers them (specs/015
/// contracts/approvals.md): the narrowest scope, preselected, each field's
/// widening, which agents, and until when. `name` is the agent's display
/// name, shown with its id as on the rest of the page.
pub(super) fn standing_html(r: &approvals::Request, name: Option<&str>) -> String {
    let Some(args) = &r.args else {
        return String::new();
    };
    let Some((row, call)) =
        crate::policy::for_request(&r.connector, &r.method, args, r.target.as_ref())
    else {
        return String::new();
    };
    let Some(o) = crate::policy::offer(row, &call) else {
        return String::new();
    };
    let mut h = format!(
        "<fieldset id=standing data-narrow=\"{}\" data-wide=\"{}\">",
        escape(&ascii_json(&json!(o.narrow)), FieldKind::Text),
        escape(&ascii_json(&json!(o.wide)), FieldKind::Text),
    );
    for f in row.scope {
        // Shown as the field boxes are: hidden characters marked.
        let kind = match f.kind {
            crate::policy::Kind::Address | crate::policy::Kind::Host => {
                sesh_core::FieldKind::Address
            }
            crate::policy::Kind::Exact => sesh_core::FieldKind::Other,
        };
        let list = |v: &[String]| {
            if v.is_empty() {
                "none".to_string()
            } else {
                v.iter()
                    .map(|x| super::card::words::escape(x, kind))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        };
        let (n, w) = (&o.narrow[f.name], &o.wide[f.name]);
        let label = escape(f.name, FieldKind::Text);
        if n == w {
            h.push_str(&format!("<p>{label}: <b>{}</b></p>", list(n)));
        } else {
            h.push_str(&format!(
                "<p>{label}: <label><input type=radio name=f-{label} value=narrow checked> {}</label> \
<label><input type=radio name=f-{label} value=wide> {}</label></p>",
                list(n),
                list(w)
            ));
        }
    }
    h.push_str(&format!(
        "<p>For: <label><input type=radio name=agents value=this checked> only {}</label> \
<label><input type=radio name=agents value=all> all my agents</label></p>\
<p>Until: <label><input type=radio name=expires value=never checked> I revoke it</label> \
<label><input type=radio name=expires value=30d> 30 days</label></p>\
<button class='sm alt' data-decision=always_allow>Always allow</button><button class='sm alt' data-decision=always_deny>Always deny</button></fieldset>",
        escape(&approvals::asker(name, &r.agent), FieldKind::Text)
    ));
    h
}

/// JSON with every non-ASCII character escaped, so a data attribute never
/// carries a hidden character.
fn ascii_json(v: &Value) -> String {
    let mut out = String::new();
    for c in v.to_string().chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut buf = [0u16; 2];
            for u in c.encode_utf16(&mut buf) {
                out.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    out
}

/// Saves the person's standing rule for a pending request, after checking
/// its secret and its scope, and audits it (FR-018). `Err` is the reply.
/// How the person deciding was verified: the request's own secret (the
/// approval page), or an approval card bound to its owner.
#[derive(Clone, Copy)]
pub(super) enum Proof<'a> {
    Secret(&'a str),
    Card,
}

pub(super) async fn save_rule(
    gw: &Gateway,
    r: &approvals::Request,
    proof: Proof<'_>,
    b: &Value,
    effect: crate::policy::Effect,
    via: &str,
    by: &str,
) -> Result<crate::policy::Rule, Response> {
    let now = approvals::now();
    if let Proof::Secret(secret) = proof
        && !approvals::ct_eq(&approvals::sha256_hex(secret), &r.secret_sha256)
    {
        return Err(msg(StatusCode::FORBIDDEN, "This link isn't valid."));
    }
    if r.state != "pending" {
        return Err(msg(StatusCode::CONFLICT, &format!("Already {}.", r.state)));
    }
    if r.expires_at <= now {
        return Err(msg(StatusCode::GONE, "This request expired."));
    }
    let row_call = r
        .args
        .as_ref()
        .and_then(|a| crate::policy::for_request(&r.connector, &r.method, a, r.target.as_ref()));
    let Some((row, call)) = row_call.filter(|(row, _)| row.standing) else {
        return Err(msg(
            StatusCode::BAD_REQUEST,
            "This action can't have a standing rule; approve or deny it once.",
        ));
    };
    let scope = crate::policy::chosen_from_page(row, &call, &b["scope"])
        .map_err(|why| msg(StatusCode::BAD_REQUEST, &why))?;
    let Some(owner) = gw
        .agents
        .get(&r.agent)
        .and_then(|a| crate::owners::scope(gw, &a).ok())
        .map(|s| s.owner)
    else {
        return Err(msg(
            StatusCode::FORBIDDEN,
            "This agent's owner was removed.",
        ));
    };
    let agent = match b["agents"].as_str() {
        Some("all") => None,
        _ => Some(r.agent.clone()),
    };
    let expires_at = (b["expires"] == "30d").then_some(now + 30 * 86_400);
    let rule = crate::policy::Rule {
        id: crate::policy::new_rule_id(),
        owner,
        agent,
        action: row.action.to_string(),
        scope,
        effect,
        expires_at,
        created_at: now,
        created_via: via.into(),
        created_by: by.into(),
        revoked_at: None,
        last_matched_at: None,
        version: 0,
    };
    let saved = gw.rules.insert(&rule).await.map_err(|_| {
        msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Rules are unavailable; nothing was decided.",
        )
    })?;
    if !audit(
        gw,
        &r.agent,
        Some(&r.connector),
        Some(&r.method),
        "allowed",
        format!("policy.rule {} created: {}", saved.id, saved.summary()),
    )
    .await
    {
        let _ = gw.rules.revoke(&saved.id, now).await;
        return Err(msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "The audit log is unavailable; nothing was decided.",
        ));
    }
    Ok(saved)
}

pub(super) async fn approve(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let secret = b["secret"].as_str().unwrap_or("");
    let (approve, effect) = match b["decision"].as_str() {
        Some("approve") => (true, None),
        Some("deny") => (false, None),
        Some("always_allow") => (true, Some(crate::policy::Effect::Allow)),
        Some("always_deny") => (false, Some(crate::policy::Effect::Deny)),
        _ => {
            return msg(
                StatusCode::BAD_REQUEST,
                "decision must be approve, deny, always_allow or always_deny",
            );
        }
    };
    let req = gw.approvals.get(&id).await.ok().flatten();
    let mut rule = None;
    if let Some(effect) = effect {
        let Some(r) = &req else {
            return msg(StatusCode::FORBIDDEN, "This link isn't valid.");
        };
        match save_rule(&gw, r, Proof::Secret(secret), &b, effect, "page", "person").await {
            Ok(saved) => rule = Some(saved),
            Err(resp) => return resp,
        }
    }
    let resp = decide_request(&gw, &id, Proof::Secret(secret), approve, req, &b["choices"]).await;
    match rule {
        None => resp,
        Some(saved) => with_rule(resp, &saved).await,
    }
}

/// Adds the saved rule to a decision's reply (contracts/approvals.md).
async fn with_rule(resp: Response, rule: &crate::policy::Rule) -> Response {
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap_or_default();
    let mut v: Value = serde_json::from_slice(&bytes).unwrap_or(json!({}));
    v["rule"] = json!({"id": rule.id, "summary": rule.summary()});
    let what = match rule.effect {
        crate::policy::Effect::Allow => "allowed",
        crate::policy::Effect::Deny => "denied",
    };
    let m = v["message"].as_str().unwrap_or("").to_string();
    v["message"] = json!(format!("{m} From now on it's {what} without asking."));
    (status, Json(v)).into_response()
}

/// Decides one request on the person's word (specs/012), approving by
/// running it once, or denying it.
pub(super) async fn decide_request(
    gw: &Arc<Gateway>,
    id: &str,
    proof: Proof<'_>,
    approve: bool,
    req: Option<approvals::Request>,
    answers: &Value,
) -> Response {
    let gw = gw.clone();
    let id = id.to_string();
    // The person's choices (specs/022 R10), checked against what this
    // request offers before anything is decided: an answer to a choice it
    // doesn't offer is refused, whoever sent it. A denial takes none.
    let offered = req
        .as_ref()
        .and_then(|r| r.choices.as_ref())
        .map(crate::approvals::fields::choices_from_json)
        .unwrap_or_default();
    let chosen = if approve {
        match crate::approvals::fields::accept(&offered, answers) {
            Ok(v) => (!offered.is_empty()).then_some(v),
            Err(why) => return msg(StatusCode::BAD_REQUEST, &why),
        }
    } else if !answers.is_null() {
        return msg(StatusCode::BAD_REQUEST, "a denial takes no choices");
    } else {
        None
    };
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
    let decided = match proof {
        Proof::Secret(secret) => approvals::decide(&gw.approvals, &id, secret, approve, now).await,
        Proof::Card => approvals::decide_verified(&gw.approvals, &id, approve, now).await,
    };
    match decided {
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
            let o = crate::calls::run_approved(&gw, &r, chosen.as_ref()).await;
            let hold = now + gw.settings.approval_outcome_hold_secs;
            // If this fails, the request stays running, and the next start
            // marks its outcome unknown; it never runs again.
            let _ = gw.approvals.finish_run(&id, &o, hold).await;
            gw.decided.notify_waiters();
            (
                StatusCode::OK,
                Json(json!({"state": "done", "outcome": o.kind, "message": o.text})),
            )
                .into_response()
        }
        Ok(Decided::Denied) => {
            gw.decided.notify_waiters();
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
            gw.decided.notify_waiters();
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
                &format!("Login for {}", escape(&site, FieldKind::Text)),
                &format!(
                    "<p>Your login for <b>{}</b> ({}). It goes straight to sesh's secret store; the agent can use it only on {} and never sees it.</p>{}{}{}\
<p><button onclick='send({{value: JSON.stringify({{username: document.getElementById(\"u\").value, password: document.getElementById(\"p\").value, totp: document.getElementById(\"t\").value}})}})'>Save</button></p>",
                    escape(&site, FieldKind::Text),
                    escape(&owner, FieldKind::Text),
                    escape(&site, FieldKind::Text),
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
                escape(&f.name, FieldKind::Text),
                escape(&f.connector, FieldKind::Text)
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
    let (status, message) = fill(&gw, &id, secret, value, "operator").await;
    msg(status, message)
}

/// Stores `value` as the secret of one-time form `id`, if `secret` is
/// the form's and it is unused and in time. `who` is whose act the audit
/// log records: the operator's form, or the person's card (specs/033).
/// It is recorded before the value is stored, with what it is for and
/// never the value; with the audit log down nothing is stored.
pub(super) async fn fill(
    gw: &Gateway,
    id: &str,
    secret: &str,
    value: &str,
    who: &str,
) -> (StatusCode, &'static str) {
    let Ok(Some(f)) = gw.approvals.get_form(id).await else {
        return (StatusCode::FORBIDDEN, "This link isn't valid.");
    };
    let what = format!("{}/{}", f.connector, f.name);
    if !approvals::ct_eq(&approvals::sha256_hex(secret), &f.secret_sha256) {
        audit(
            gw,
            who,
            Some(&f.connector),
            None,
            "refused",
            format!("credential.fill refused {what}: wrong secret"),
        )
        .await;
        return (StatusCode::FORBIDDEN, "This link isn't valid.");
    }
    if f.used_at.is_some() {
        audit(
            gw,
            who,
            Some(&f.connector),
            None,
            "refused",
            format!("credential.fill refused {what}: already used"),
        )
        .await;
        return (StatusCode::CONFLICT, "This link was already used.");
    }
    if f.expires_at <= approvals::now() {
        return (StatusCode::GONE, "This link expired.");
    }
    if value.is_empty() || value.len() > 8192 {
        return (
            StatusCode::BAD_REQUEST,
            "The value must be 1 to 8192 characters.",
        );
    }
    if f.connector == "browser" {
        let v: Value = serde_json::from_str(value).unwrap_or(Value::Null);
        let filled = |k: &str| v[k].as_str().is_some_and(|s| !s.is_empty());
        if !filled("username") || !filled("password") {
            return (
                StatusCode::BAD_REQUEST,
                "Fill in the user name and the password.",
            );
        }
        if v["totp"].as_str().is_some_and(|t| !t.trim().is_empty())
            && crate::browser::totp::base32(v["totp"].as_str().unwrap_or("")).is_none()
        {
            return (
                StatusCode::BAD_REQUEST,
                "That authenticator key isn't valid (letters A-Z and digits 2-7).",
            );
        }
    }
    if !audit(
        gw,
        who,
        Some(&f.connector),
        None,
        "allowed",
        format!("credential.fill {what}"),
    )
    .await
    {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "Nothing was saved: the record of it couldn't be written.",
        );
    }
    match gw.approvals.use_form(id, approvals::now()).await {
        Ok(true) => {}
        _ => return (StatusCode::CONFLICT, "This link was already used."),
    }
    if gw
        .secrets
        .put(&sesh_core::credential_key(&f.connector, &f.name), value)
        .await
        .is_err()
    {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "The secret store is unavailable; ask for a new link.",
        );
    }
    // specs/033 US5: the site is listed for its owner's card. The list
    // holds a host name and never the login.
    if f.connector == "browser" {
        let pair = gw.browser.site_forms.locked().get(&f.name).cloned();
        if let Some((owner, site)) = pair {
            let by = if who == "person" {
                "person"
            } else {
                "operator"
            };
            if gw
                .logins
                .saved(&owner, &site, by, approvals::now())
                .await
                .is_err()
            {
                tracing::warn!("a saved login couldn't be listed for its owner's card");
            }
        }
    }
    (StatusCode::OK, "Saved. You can close this page.")
}

/// The card's shell (specs/015 contracts/approvals.md): it shows nothing
/// until its script proves the card's secret, then the request's page in a
/// compact layout. Framed in the Open WebUI message, like the live view.
pub(super) async fn card_page(Path(_id): Path<String>) -> Response {
    let nonce = sesh_core::util::random_hex(16).unwrap_or_default();
    let html = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>\
<title>Approval</title><style>{shared}{css}\
.note{{font-size:12px;margin:12px 0}}#standing button{{margin:4px 8px 4px 0}}#result{{margin:14px 0}}</style>\
<div id=card>Loading…</div><p id=result></p><script nonce={nonce}>{CARD_JS}</script>",
        shared = super::card::LEGACY_STYLE,
        css = crate::approvals::render::CSS,
    );
    let csp = format!(
        "default-src 'none'; style-src 'unsafe-inline'; script-src 'nonce-{nonce}'; connect-src 'self'; base-uri 'none'; form-action 'none'"
    );
    (
        [
            (axum::http::header::CONTENT_SECURITY_POLICY, csp),
            (
                axum::http::header::REFERRER_POLICY,
                "no-referrer".to_string(),
            ),
            (axum::http::header::CACHE_CONTROL, "no-store".to_string()),
        ],
        Html(html),
    )
        .into_response()
}

const CARD_JS: &str = r#"const secret = location.hash.slice(1), base = location.pathname;
let last = "";
async function post(path, body) {
  const r = await fetch(path, {method: "POST", headers: {"content-type": "application/json"},
    body: JSON.stringify(Object.assign({secret}, body))});
  return [r.status, await r.json().catch(() => ({}))];
}
const pick = (n, d) => { const e = document.querySelector('input[name="' + n + '"]:checked'); return e ? e.value : d; };
function wire() {
  for (const b of document.querySelectorAll("button[data-decision]"))
    b.addEventListener("click", async () => {
      const decision = b.dataset.decision, fs = document.getElementById("standing");
      let body = {decision};
      if (decision === "approve" && document.getElementById("choices")) {
        const choices = {};
        for (const e of document.querySelectorAll("[data-choice]")) {
          if (e.type === "checkbox") choices[e.dataset.choice] = e.checked;
          else if (e.checked) choices[e.dataset.choice] = e.value;
        }
        body = {decision, choices};
      }
      if (decision.startsWith("always") && fs) {
        const narrow = JSON.parse(fs.dataset.narrow), wide = JSON.parse(fs.dataset.wide), scope = {};
        for (const k of Object.keys(narrow)) scope[k] = pick("f-" + k, "narrow") === "wide" ? wide[k] : narrow[k];
        body = {decision, scope, agents: pick("agents", "this"), expires: pick("expires", "never")};
      }
      for (const x of document.querySelectorAll("button")) x.disabled = true;
      document.getElementById("result").textContent = "Working…";
      const [s, t] = await post(base, body);
      // The card's own text says what happened; only a failure is added.
      document.getElementById("result").textContent = s === 200 ? "" : (t.message || ("Error " + s));
      load();
    });
}
async function load() {
  const [s, t] = await post(base + "/state", {});
  if (s !== 200) { document.getElementById("card").textContent = t.message || "This card expired. The request is still on your phone."; return; }
  if (t.state !== last) { last = t.state; document.getElementById("card").innerHTML = t.html; wire(); }
  if (t.state === "pending" || t.state === "running") setTimeout(load, 3000);
}
// The chat sizes the frame to the height the card tells it (a number,
// and nothing else); the card acts on nothing the chat sends.
// The body's own height, so the frame shrinks again when the card does.
const tell = () => parent.postMessage({type: "iframe:height", height: Math.ceil(document.body.getBoundingClientRect().height) + 16}, "*");
new ResizeObserver(tell).observe(document.body);
load();"#;

/// The card's request, rendered as its page is, for the card's script.
pub(super) async fn card_state(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let ttl = std::time::Duration::from_secs(gw.settings.browser.live_ttl_secs);
    let Some(card) = gw.cards.check(&id, b["secret"].as_str().unwrap_or(""), ttl) else {
        return msg(
            StatusCode::FORBIDDEN,
            "This card expired. The request is still on your phone.",
        );
    };
    match gw.approvals.get(&card.request).await {
        Ok(Some(r)) => Json(json!({"state": r.state, "html": approval_body(&r, shown_name(&gw, &r).as_deref(), approvals::now())}))
            .into_response(),
        Ok(None) => msg(StatusCode::NOT_FOUND, "This request is gone."),
        Err(_) => msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Approvals are unavailable.",
        ),
    }
}

/// A decision on the card: the card's secret proves the owner, then the
/// same code as the approval page decides, so the first decision wins.
pub(super) async fn card_decide(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let ttl = std::time::Duration::from_secs(gw.settings.browser.live_ttl_secs);
    let Some(card) = gw.cards.check(&id, b["secret"].as_str().unwrap_or(""), ttl) else {
        return msg(
            StatusCode::FORBIDDEN,
            "This card expired. The request is still on your phone.",
        );
    };
    let (approve, effect) = match b["decision"].as_str() {
        Some("approve") => (true, None),
        Some("deny") => (false, None),
        Some("always_allow") => (true, Some(crate::policy::Effect::Allow)),
        Some("always_deny") => (false, Some(crate::policy::Effect::Deny)),
        _ => return msg(StatusCode::BAD_REQUEST, "unknown decision"),
    };
    let req = gw.approvals.get(&card.request).await.ok().flatten();
    if req.as_ref().is_some_and(|r| r.agent != card.agent) {
        return msg(StatusCode::FORBIDDEN, "This card isn't for that request.");
    }
    let mut rule = None;
    if let Some(effect) = effect {
        let Some(r) = &req else {
            return msg(StatusCode::NOT_FOUND, "This request is gone.");
        };
        match save_rule(&gw, r, Proof::Card, &b, effect, "card", &card.webui_user).await {
            Ok(saved) => rule = Some(saved),
            Err(resp) => return resp,
        }
    }
    let resp = decide_request(&gw, &card.request, Proof::Card, approve, req, &b["choices"]).await;
    match rule {
        None => resp,
        Some(saved) => with_rule(resp, &saved).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_person_sees_the_display_name_with_the_id() {
        // specs/024 FR-003, US4 scenario 5.
        let mut r = approvals::Request::pending("r1".into(), "ana-main", "mail", "send", 0);
        r.shown_text = approvals::shown_text("ana-main", "mail", "send", "Send an email.");
        assert_eq!(
            heading(&r, Some("sesh")),
            "sesh (ana-main) wants to run mail.send: Send an email."
        );
        assert_eq!(
            heading(&r, Some("max")),
            "max (ana-main) wants to run mail.send: Send an email."
        );
        // An agent that is gone, or a request stored in other words, is
        // shown as stored.
        assert_eq!(heading(&r, None), r.shown_text);
        r.shown_text = "Agent ana-mainframe wants to run x.y: z".into();
        assert_eq!(heading(&r, Some("sesh")), r.shown_text);
        // The name is the operator's text, and still escaped on the page.
        r.shown_text = approvals::shown_text("ana-main", "mail", "send", "Send.");
        let page = approval_body(&r, Some("<b>max"), 0);
        assert!(
            page.contains("&lt;b&gt;max (ana-main) wants to run"),
            "{page}"
        );
        // The stored request still names the id only.
        assert!(!r.shown_text.contains("max"));
    }
}
