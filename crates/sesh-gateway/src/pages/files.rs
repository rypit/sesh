//! The operator's files commands (specs/028 FR-015). Nothing here gives
//! a file's name, description or text: a reference, a kind, a size and
//! where the file came from.

use super::*;

/// The day, in UTC, of a time in seconds.
fn day(at: u64) -> String {
    jiff::Timestamp::from_second(at as i64)
        .map(|t| t.strftime("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

/// `sesh files list <owner>`: the person's files, oldest first, brought
/// in step with Open WebUI first.
pub(super) async fn files_list(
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
    match crate::files::all(&gw, owner).await {
        Ok(entries) => {
            let files: Vec<Value> = entries
                .iter()
                .map(|e| {
                    json!({"ref": e.r#ref, "kind": e.kind, "size": e.size,
                        "from": e.origin.as_str(), "state": e.state.as_str(), "added": day(e.created_at)})
                })
                .collect();
            Json(json!({"owner": owner, "files": files})).into_response()
        }
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

/// `sesh files remove <owner> <ref>|--all`: removed from the person's
/// files in Open WebUI, as them, and from the gateway. Audited first,
/// with a count and no name.
pub(super) async fn files_remove(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let owner = b["owner"].as_str().unwrap_or("");
    if !owners(&gw).iter().any(|o| o == owner) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let refs: Vec<String> = if b["all"] == true {
        match crate::files::all(&gw, owner).await {
            Ok(all) => all.into_iter().map(|e| e.r#ref).collect(),
            Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        }
    } else {
        b["ref"].as_str().map(String::from).into_iter().collect()
    };
    // Recorded before anything is removed: if it can't be, nothing is.
    let entry = Entry {
        agent: "admin".into(),
        execution: None,
        connector: Some("files".into()),
        method: Some("remove".into()),
        args_summary: json!({"owner": owner, "files": refs.len()}),
        outcome: "allowed",
        reason: None,
        call_id: None,
    };
    if gw.audit.write(&entry).await.is_err() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let mut removed = 0u64;
    for r in &refs {
        match crate::files::delete(&gw, owner, r).await {
            Ok(true) => removed += 1,
            Ok(false) => {}
            Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        }
    }
    Json(json!({"removed": removed})).into_response()
}

/// `sesh doctor`'s view: counts per person, what waits to be read, and
/// the age limit.
pub(super) async fn files_status(State(gw): State<Arc<Gateway>>, headers: HeaderMap) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let now = approvals::now();
    match gw.files.counts().await {
        Ok(counts) => {
            let people: Vec<Value> = counts
                .iter()
                .map(|(owner, files, waiting, oldest)| {
                    json!({"owner": owner, "files": files, "waiting": waiting,
                        "oldest_waiting_secs": oldest.map(|t| now.saturating_sub(t))})
                })
                .collect();
            Json(json!({"state": "ok", "people": people,
                "max_age_days": gw.settings.files.max_age_days,
                "removed_by_age": gw.files.aged.load(std::sync::atomic::Ordering::Relaxed)}))
            .into_response()
        }
        Err(_) => Json(json!({"state": "unavailable"})).into_response(),
    }
}
