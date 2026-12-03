//! The operator's memory commands (specs/011).

use super::*;

/// `sesh memory list` (specs/011 contracts): one owner's facts, newest
/// first. The operator's view; nothing here reaches an agent.
pub(super) async fn memory_list(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let owner = q.get("owner").map(String::as_str).unwrap_or("");
    if !owners(&gw).iter().any(|o| o == owner) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let limit = q
        .get("limit")
        .and_then(|l| l.parse::<i64>().ok())
        .unwrap_or(50)
        .clamp(1, 2000);
    match gw.memory.list(owner, limit).await {
        Ok(facts) => {
            let facts: Vec<Value> = facts
                .iter()
                .map(
                    |f| json!({"id": f.id, "updated": f.updated, "agent": f.agent, "fact": f.fact, "profile": f.profile}),
                )
                .collect();
            Json(json!({"owner": owner, "facts": facts})).into_response()
        }
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

/// `sesh memory forget <owner> <id>|--all`; audited without the text.
pub(super) async fn memory_forget(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let owner = b["owner"].as_str().unwrap_or("").to_string();
    if !owners(&gw).contains(&owner) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let n = if b["all"] == true {
        crate::connectors::memory::forget_all(&gw, &owner).await
    } else {
        let id = b["id"].as_str().unwrap_or("");
        crate::connectors::memory::forget(&gw, &owner, id)
            .await
            .map(u64::from)
    };
    match n {
        Ok(n) => {
            audit(
                &gw,
                "operator",
                Some("memory"),
                None,
                "allowed",
                format!("memory.forgotten {owner} {n}"),
            )
            .await;
            Json(json!({"owner": owner, "forgotten": n})).into_response()
        }
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

/// `sesh memory profile <owner> <id> [--off]` (specs/024 FR-023): the
/// operator's mark, within the same bound; audited without the text.
pub(super) async fn memory_profile(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let owner = b["owner"].as_str().unwrap_or("").to_string();
    if !owners(&gw).contains(&owner) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let (id, on) = (b["id"].as_str().unwrap_or(""), b["on"] != false);
    let set = &gw.settings.memory;
    use crate::connectors::memory::Marked;
    match crate::connectors::memory::set_profile(
        &gw,
        &owner,
        id,
        on,
        &crate::connectors::memory::Source::operator(),
    )
    .await
    {
        Ok(Marked::Done) => {
            audit(
                &gw,
                "operator",
                Some("memory"),
                None,
                "allowed",
                format!(
                    "memory.profile.set {owner} {id} {}",
                    if on { "on" } else { "off" }
                ),
            )
            .await;
            Json(json!({"owner": owner, "id": id, "profile": on})).into_response()
        }
        Ok(Marked::Full) => msg(
            StatusCode::CONFLICT,
            &format!(
                "{owner}'s profile is full: at most {} facts and {} characters",
                set.profile_max_facts, set.profile_max_chars
            ),
        ),
        Ok(Marked::NoSuchFact) => msg(StatusCode::NOT_FOUND, "no such memory"),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

/// `sesh memory link <owner>` (specs/024 FR-034): a way in to that
/// person's memories page, for a day. The address is returned to the
/// operator and kept nowhere; only the secret's hash is stored.
pub(super) async fn memory_link(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let owner = b["owner"].as_str().unwrap_or("").to_string();
    if !owners(&gw).contains(&owner) {
        return StatusCode::NOT_FOUND.into_response();
    }
    use crate::schedule::store::{LINK_SECS, Page};
    match gw
        .schedules
        .grant_for(&owner, Page::Memories, LINK_SECS, approvals::now())
        .await
    {
        Ok((id, secret)) => {
            audit(
                &gw,
                "operator",
                Some("memory"),
                None,
                "allowed",
                format!("memory.link {owner}"),
            )
            .await;
            let url = format!(
                "{}/memories/{id}#{secret}",
                gw.settings.approvals_base_url.trim_end_matches('/')
            );
            Json(json!({"owner": owner, "url": url, "hours": LINK_SECS / 3600})).into_response()
        }
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

/// For `sesh doctor`: whether the memory store answers, whether facts are
/// embedded, and how many still wait for their vector (in the index).
pub(super) async fn memory_status(State(gw): State<Arc<Gateway>>, headers: HeaderMap) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let embed = crate::index::models::embeds(&gw);
    let tag = gw.settings.search.embed_tag().unwrap_or_default();
    let waiting = async {
        gw.memory.count("").await?;
        let counts = gw.index.status(&tag).await?;
        // Facts wait only when there is a model to embed them.
        let waiting = counts.iter().filter(|c| c.kind == "memory");
        Ok::<u64, String>(if embed {
            waiting.map(|c| c.waiting).sum()
        } else {
            0
        })
    };
    match waiting.await {
        Ok(m) => Json(json!({"state": "ok", "embed": embed, "missing": m})).into_response(),
        Err(e) => {
            Json(json!({"state": "unavailable", "embed": embed, "message": e})).into_response()
        }
    }
}
