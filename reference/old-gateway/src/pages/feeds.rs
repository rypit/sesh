//! The operator's feed commands (specs/006).

use super::*;

/// `sesh feed add` (specs/006 contracts/cli.md): the same checks as an
/// agent's request, without the approval (the operator is the person).
pub(super) async fn feeds_add(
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
    let refuse = async |why: String| {
        audit(
            &gw,
            "operator",
            Some("feeds"),
            None,
            "refused",
            format!("feed.add refused: {why}"),
        )
        .await;
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({"error": why})),
        )
            .into_response()
    };
    let (url, name) = match crate::connectors::feeds::check_add(
        &gw,
        owner,
        b["url"].as_str().unwrap_or(""),
        b["name"].as_str(),
    )
    .await
    {
        Ok(x) => x,
        Err(why) => return refuse(why).await,
    };
    if let Err(e) = crate::connectors::feeds::add(&gw, owner, &url, &name).await {
        return refuse(e).await;
    }
    audit(
        &gw,
        "operator",
        Some("feeds"),
        None,
        "allowed",
        format!("feed.added {owner}/{name}"),
    )
    .await;
    Json(json!({"owner": owner, "name": name, "url": url.as_str()})).into_response()
}

pub(super) async fn feeds_remove(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let owner = b["owner"].as_str().unwrap_or("");
    let name = b["name"].as_str().unwrap_or("");
    let found = match crate::connectors::feeds::readable(&gw, &[owner.to_string()]).await {
        Ok(f) => f.into_iter().find(|f| f.name == name),
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };
    let removed = match &found {
        Some(f) => gw
            .miniflux
            .delete(gw.settings.upstreams.miniflux.trim_end_matches('/'), f)
            .await
            .map(|_| true),
        None => Ok(false),
    };
    match removed {
        Ok(true) => {
            audit(
                &gw,
                "operator",
                Some("feeds"),
                None,
                "allowed",
                format!("feed.removed {owner}/{name}"),
            )
            .await;
            Json(json!({"owner": owner, "name": name})).into_response()
        }
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "no such feed"})),
        )
            .into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

/// Every owner's feeds, with Miniflux's last update error (`sesh feed
/// list`, doctor).
pub(super) async fn feeds_list(State(gw): State<Arc<Gateway>>, headers: HeaderMap) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match crate::connectors::feeds::readable(&gw, &owners(&gw)).await {
        Ok(all) => {
            let feeds: Vec<Value> = all
                .iter()
                .map(|f| json!({"owner": f.owner, "name": f.name, "url": f.url, "error": f.error}))
                .collect();
            Json(json!({"state": "ok", "feeds": feeds})).into_response()
        }
        Err(m) => Json(json!({"state": "unavailable", "message": m})).into_response(),
    }
}
