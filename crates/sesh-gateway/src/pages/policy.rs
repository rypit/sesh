//! The policy admin API (specs/015 contracts/admin-api.md), for `sesh
//! policy` and a future control panel: the one writer of rules besides
//! the person's own page and card. Behind the admin token; agent tokens
//! are refused before any route.

use super::*;

/// A standing row by its action name, across every connector.
fn standing_row(action: &str) -> Option<&'static crate::policy::Policy> {
    let (descriptor, _) = action.split_once('.')?;
    crate::connectors::of(descriptor)?
        .policies()
        .iter()
        .find(|p| p.action == action && p.standing)
}

pub(super) async fn policy_list(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let owner = q.get("owner").map(String::as_str).filter(|o| !o.is_empty());
    if let Some(o) = owner
        && !known_owner(&gw, o)
    {
        return msg(StatusCode::NOT_FOUND, &format!("no user named {o}"));
    }
    let all = q.get("all").is_some_and(|v| v == "1" || v == "true");
    let now = approvals::now();
    match gw.rules.list(owner, all, now).await {
        Ok(rules) => {
            let rules: Vec<Value> = rules.iter().map(|r| r.to_json(now)).collect();
            Json(json!({"rules": rules})).into_response()
        }
        Err(_) => msg(StatusCode::SERVICE_UNAVAILABLE, "rules are unavailable"),
    }
}

pub(super) async fn policy_create(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let bad = |m: String| msg(StatusCode::BAD_REQUEST, &m);
    let owner = b["owner"].as_str().unwrap_or("");
    if !known_owner(&gw, owner) {
        return bad(format!("no user named {owner}"));
    }
    let action = b["action"].as_str().unwrap_or("");
    let Some(row) = standing_row(action) else {
        return bad(format!("{action} can't have a standing rule"));
    };
    let Some(effect) = b["effect"].as_str().and_then(crate::policy::Effect::parse) else {
        return bad("effect must be allow or deny".into());
    };
    let agent = match b["agent"].as_str().filter(|a| !a.is_empty()) {
        None => None,
        Some(a) => match gw.agents.get(a) {
            Some(x) if x.owner == owner => Some(a.to_string()),
            _ => return bad(format!("{a} isn't one of {owner}'s agents")),
        },
    };
    let scope = match crate::policy::chosen_from_admin(row, &b["scope"]) {
        Ok(s) => s,
        Err(why) => return bad(why),
    };
    let now = approvals::now();
    let expires_at = b["expires_at"].as_u64();
    if expires_at.is_some_and(|e| e <= now) {
        return bad("expires_at is in the past".into());
    }
    let rule = crate::policy::Rule {
        id: crate::policy::new_rule_id(),
        owner: owner.into(),
        agent,
        action: action.into(),
        scope,
        effect,
        expires_at,
        created_at: now,
        created_via: "cli".into(),
        created_by: "operator".into(),
        revoked_at: None,
        last_matched_at: None,
        version: 0,
    };
    let Ok(saved) = gw.rules.insert(&rule).await else {
        return msg(StatusCode::SERVICE_UNAVAILABLE, "rules are unavailable");
    };
    if !audit(
        &gw,
        "operator",
        None,
        None,
        "allowed",
        format!("policy.rule {} created: {}", saved.id, saved.summary()),
    )
    .await
    {
        let _ = gw.rules.revoke(&saved.id, now).await;
        return msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "the audit log is unavailable; no rule was made",
        );
    }
    Json(json!({"rule": saved.to_json(now)})).into_response()
}

pub(super) async fn policy_revoke(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let id = b["id"].as_str().unwrap_or("");
    let now = approvals::now();
    match gw.rules.revoke(id, now).await {
        Ok(true) => {
            audit(
                &gw,
                "operator",
                None,
                None,
                "allowed",
                format!("policy.rule {id} revoked"),
            )
            .await;
            Json(json!({"revoked": true})).into_response()
        }
        Ok(false) => msg(StatusCode::NOT_FOUND, &format!("no rule {id}")),
        Err(_) => msg(StatusCode::SERVICE_UNAVAILABLE, "rules are unavailable"),
    }
}
