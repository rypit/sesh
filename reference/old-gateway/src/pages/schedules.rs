//! The schedules admin API (specs/022 contracts/pages-and-cli.md), for
//! `sesh schedule` and `sesh doctor`. On the admin listener only, behind
//! the admin token; the phone's port serves none of it. Every action is
//! audited as the operator.

use super::*;
use crate::schedule::store::{Change, EndedBy, PausedWhy, Schedule, StoreError};

fn status_of(e: &StoreError) -> StatusCode {
    match e {
        StoreError::NotFound => StatusCode::NOT_FOUND,
        StoreError::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        _ => StatusCode::CONFLICT,
    }
}

async fn row(gw: &Gateway, s: &Schedule) -> Value {
    let last = gw
        .schedules
        .tasks(&s.id, 1)
        .await
        .ok()
        .and_then(|t| t.into_iter().next());
    json!({
        "id": s.id,
        "owner": s.owner,
        "agent": s.agent,
        "name": s.name,
        "runs": s.trigger.words(),
        "next_run": s.next_run_at,
        "ends": s.ends_at,
        "state": s.state.as_str(),
        "paused_why": s.paused_why,
        "main_chat": s.chat_id.is_empty(),
        "loud": s.loud,
        "last_run": last.as_ref().map(|t| json!({
            "status": t.status.as_str(), "due": t.due_at, "posted": t.posted_at.is_some(),
            "error": t.error,
        })),
        // The operator's own view; `sesh schedule list` shows it only
        // when asked (`--full`).
        "request": s.request,
    })
}

/// `GET /admin/schedules?owner=<name>[&all=1]`.
pub(super) async fn schedules_list(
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
    match gw.schedules.list(owner, all).await {
        Ok(list) => {
            let mut out = vec![];
            for s in &list {
                out.push(row(&gw, s).await);
            }
            Json(json!({"schedules": out})).into_response()
        }
        Err(e) => msg(status_of(&e), &e.to_string()),
    }
}

/// `POST /admin/schedules/{action}` with `{owner, id}`: `pause`,
/// `resume`, `extend`, `cancel` or `run`.
pub(super) async fn schedules_act(
    State(gw): State<Arc<Gateway>>,
    Path(action): Path<String>,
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
    let now = approvals::now();
    let done = match action.as_str() {
        "pause" => {
            gw.schedules
                .change(owner, id, Change::Pause(PausedWhy::Operator))
                .await
        }
        "resume" => match gw.schedules.get(owner, id).await {
            Ok(s) => {
                let tz = crate::schedule::time_zone(gw.settings.time_zone.as_deref());
                // The next time from now, never one it missed.
                let next = s.trigger.next_after(now, &tz);
                gw.schedules
                    .change(owner, id, Change::Resume { next_run_at: next })
                    .await
            }
            Err(e) => Err(e),
        },
        "extend" => {
            let latest = now + gw.settings.schedules.max_days as u64 * 86_400;
            gw.schedules.extend(owner, id, latest).await
        }
        "cancel" => {
            gw.schedules
                .change(owner, id, Change::Cancel(EndedBy::Operator))
                .await
        }
        "run" => {
            // The run itself is audited by the scheduler; this row says
            // who asked for it.
            if !audit(
                &gw,
                "operator",
                Some("schedule"),
                Some("run"),
                "allowed",
                format!("schedule {id} run now"),
            )
            .await
            {
                return msg(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "The audit log is unavailable; nothing was done.",
                );
            }
            return match crate::schedule::run_now(&gw, owner, id).await {
                Ok(t) => Json(json!({"task": {
                    "status": t.status.as_str(), "posted": t.posted_at.is_some(), "error": t.error,
                }}))
                .into_response(),
                Err(why) if why == StoreError::NotFound.to_string() => {
                    msg(StatusCode::NOT_FOUND, &why)
                }
                Err(why) => msg(StatusCode::CONFLICT, &why),
            };
        }
        _ => return msg(StatusCode::NOT_FOUND, "no such action"),
    };
    match done {
        Ok(s) => {
            audit(
                &gw,
                "operator",
                Some("schedule"),
                Some(action.as_str()),
                "allowed",
                format!("schedule {id} {action}"),
            )
            .await;
            // Said in the schedule's chat too, so the person knows.
            let text = match action.as_str() {
                "pause" => "This schedule was paused by the operator.",
                "resume" => "This schedule was resumed by the operator.",
                "extend" => "This schedule's end date was moved on by the operator.",
                _ => "This schedule was cancelled by the operator. It won't run again.",
            };
            let _ = crate::schedule::run::note(&gw, &s, text).await;
            Json(json!({"schedule": row(&gw, &s).await})).into_response()
        }
        Err(e) => msg(status_of(&e), &e.to_string()),
    }
}

/// `GET /admin/schedules/status`, for `sesh doctor`: schedules paused
/// because they can't run, results waiting to be posted, and whether
/// Open WebUI accepts each owner's chat key. No request or result text.
pub(super) async fn schedules_status(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let live = match gw.schedules.live().await {
        Ok(l) => l,
        Err(e) => return msg(status_of(&e), &e.to_string()),
    };
    let now = approvals::now();
    let paused: Vec<Value> = live
        .iter()
        .filter(|s| {
            !s.paused_why.is_empty() && s.paused_why != "person" && s.paused_why != "operator"
        })
        .map(|s| json!({"owner": s.owner, "id": s.id, "why": s.paused_why}))
        .collect();
    let waiting = gw.schedules.unposted().await.unwrap_or_default();
    let oldest = waiting
        .iter()
        .filter_map(|t| t.ended_at)
        .min()
        .map(|t| now.saturating_sub(t));
    // A key for each owner who has a live schedule.
    let mut owners: Vec<&str> = live.iter().map(|s| s.owner.as_str()).collect();
    owners.sort();
    owners.dedup();
    let mut keys = vec![];
    for o in owners {
        let state = match gw.keys.chat(o) {
            None => "missing",
            Some(k) => match gw.webui.check_key(&k).await {
                Ok(()) => "ok",
                Err(crate::webui_chats::Error::KeyRefused) => "refused",
                Err(_) => "unavailable",
            },
        };
        keys.push(json!({"owner": o, "state": state}));
    }
    Json(json!({
        "live": live.len(),
        "paused": paused,
        "waiting_to_post": waiting.len(),
        "oldest_waiting_secs": oldest,
        "chat_keys": keys,
        "time_zone": gw.settings.time_zone,
    }))
    .into_response()
}
