//! The long tasks admin API (specs/023 contracts/pages-and-cli.md), for
//! `sesh task` and `sesh doctor`. On the admin listener only, behind the
//! admin token. A cancel is audited as the operator.

use super::*;
use crate::task::store::{LongTask, TaskError};

fn status_of(e: &TaskError) -> StatusCode {
    match e {
        TaskError::NotFound => StatusCode::NOT_FOUND,
        TaskError::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        _ => StatusCode::CONFLICT,
    }
}

fn row(t: &LongTask) -> Value {
    json!({
        "id": t.id,
        "owner": t.owner,
        "agent": t.agent,
        "title": t.title,
        "state": t.state.as_str(),
        "waiting_for": t.waiting_for,
        "pieces": t.pieces,
        "started": t.created_at,
        "deadline": t.deadline,
        "ended": t.ended_at,
        "ended_by": t.ended_by,
        "posted": t.posted_at.is_some(),
        // The operator's own view; `sesh task list` shows it only when
        // asked (`--full`).
        "request": t.request,
    })
}

/// `GET /admin/tasks?owner=<name>[&all=1]`.
pub(super) async fn tasks_list(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let owner = q.get("owner").map(String::as_str).unwrap_or("");
    if !known_owner(&gw, owner) {
        return msg(StatusCode::NOT_FOUND, &format!("no user named {owner}"));
    }
    let all = q.get("all").is_some_and(|v| v == "1" || v == "true");
    match gw.tasks.list(owner, all).await {
        Ok(list) => {
            Json(json!({"tasks": list.iter().map(row).collect::<Vec<_>>()})).into_response()
        }
        Err(e) => msg(status_of(&e), &e.to_string()),
    }
}

/// `POST /admin/tasks/cancel` with `{owner, id}`.
pub(super) async fn tasks_cancel(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let (owner, id) = (
        b["owner"].as_str().unwrap_or(""),
        b["id"].as_str().unwrap_or(""),
    );
    if !known_owner(&gw, owner) {
        return msg(StatusCode::NOT_FOUND, &format!("no user named {owner}"));
    }
    match crate::task::cancel(&gw, owner, id, "operator").await {
        Ok(t) => {
            audit(
                &gw,
                "operator",
                Some("task"),
                Some("cancel"),
                "allowed",
                format!("task {id} cancel"),
            )
            .await;
            Json(json!({"task": row(&t)})).into_response()
        }
        Err(e) => msg(status_of(&e), &e.to_string()),
    }
}

/// `GET /admin/tasks/status`, for `sesh doctor`: tasks still in progress
/// past their deadline, and results waiting to be posted. No content.
pub(super) async fn tasks_status(State(gw): State<Arc<Gateway>>, headers: HeaderMap) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let live = match gw.tasks.live().await {
        Ok(l) => l,
        Err(e) => return msg(status_of(&e), &e.to_string()),
    };
    let now = approvals::now();
    // The scheduler ends a task at its deadline within a pass or two.
    let overdue: Vec<Value> = live
        .iter()
        .filter(|t| t.deadline + 300 < now)
        .map(|t| json!({"owner": t.owner, "id": t.id, "state": t.state.as_str()}))
        .collect();
    let waiting = gw.tasks.unposted().await.unwrap_or_default();
    let oldest = waiting
        .iter()
        .filter_map(|t| t.ended_at)
        .min()
        .map(|t| now.saturating_sub(t));
    Json(json!({
        "live": live.len(),
        "overdue": overdue,
        "waiting_to_post": waiting.len(),
        "oldest_waiting_secs": oldest,
    }))
    .into_response()
}
