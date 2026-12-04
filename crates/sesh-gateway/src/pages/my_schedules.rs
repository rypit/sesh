//! A person's own schedules page (specs/022 contracts/pages-and-cli.md,
//! research R6), on the approvals listener, opened with a grant: a
//! secret in the address's fragment, of which only the hash is kept,
//! bound to that person. No agent reaches any of it. Its words and rules
//! (what a schedule's or a task's state is called, which buttons are
//! offered, the steps, the settings) are shared with the schedules and
//! tasks card (`schedules_card.rs`, specs/034), and its handlers for a
//! change serve the card too.

use super::*;
use crate::schedule::store::{Change, EndedBy, PausedWhy, Schedule, State as Sched, StoreError};

/// The grant's owner, or the one answer every bad grant gets: the
/// page's, or on the card (`card`) the card's.
pub(super) async fn owner_of(
    gw: &Gateway,
    grant: &str,
    b: &Value,
    card: bool,
) -> Result<String, Response> {
    let secret = b["secret"].as_str().unwrap_or("");
    match gw
        .schedules
        .grant_owner(grant, secret, approvals::now())
        .await
    {
        Ok(Some(owner)) => Ok(owner),
        Ok(None) if card => Err(msg(StatusCode::FORBIDDEN, super::schedules_card::GONE)),
        Ok(None) => Err(msg(
            StatusCode::FORBIDDEN,
            "This link has expired. Open your schedules from a newer message in the chat.",
        )),
        Err(_) => Err(msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Schedules are unavailable.",
        )),
    }
}

pub(super) fn headers(nonce: &str, framed: bool) -> [(axum::http::HeaderName, String); 3] {
    // The frame sits in the chat; the page itself is never framed.
    let ancestors = if framed {
        ""
    } else {
        " frame-ancestors 'none';"
    };
    [
        (
            axum::http::header::CONTENT_SECURITY_POLICY,
            format!(
                "default-src 'none'; style-src 'unsafe-inline'; script-src 'nonce-{nonce}'; connect-src 'self'; base-uri 'none'; form-action 'none';{ancestors}"
            ),
        ),
        (
            axum::http::header::REFERRER_POLICY,
            "no-referrer".to_string(),
        ),
        (axum::http::header::CACHE_CONTROL, "no-store".to_string()),
    ]
}

pub(super) const STYLE: &str = "body{font:16px system-ui;margin:24px;max-width:720px}h2{font-size:18px;margin:24px 0 4px}\
button{font-size:15px;padding:6px 14px;margin:4px 8px 4px 0}.note{font-size:14px;opacity:.8}\
.req{white-space:pre-wrap;background:#f0efec;padding:10px;border-radius:8px}section{border-top:1px solid #ccc;padding:8px 0}\
@media(prefers-color-scheme:dark){body{background:#111;color:#eee}.req{background:#222}}";

const PAGE_JS: &str = r#"const secret = location.hash.slice(1), base = location.pathname;
async function post(path, body) {
  const r = await fetch(base + path, {method: "POST", headers: {"content-type": "application/json"},
    body: JSON.stringify(Object.assign({secret}, body))});
  return [r.status, await r.json().catch(() => ({}))];
}
function wire() {
  for (const b of document.querySelectorAll("button[data-act]"))
    b.addEventListener("click", async () => {
      for (const x of document.querySelectorAll("button")) x.disabled = true;
      const [s, t] = await post("/act", {schedule: b.dataset.id, task: b.dataset.id, action: b.dataset.act});
      const result = document.getElementById("result");
      if (t.url) {
        const a = document.createElement("a");
        a.href = t.url; a.target = "_blank"; a.rel = "noopener"; a.textContent = "Open the one-time login form";
        result.replaceChildren(a);
      } else result.textContent = t.message || ("Error " + s);
      load();
    });
  const save = document.getElementById("save");
  if (save) save.addEventListener("click", async () => {
    const v = id => document.getElementById(id);
    const [s, t] = await post("/settings", {quiet_from: v("quiet_from").value, quiet_to: v("quiet_to").value,
      daily_max: Number(v("daily_max").value), results_on: v("results_on").checked});
    document.getElementById("result").textContent = t.message || ("Error " + s);
    load();
  });
}
async function load() {
  const [s, t] = await post("/state", {});
  document.getElementById("list").innerHTML = s === 200 ? t.html : "";
  if (s !== 200) document.getElementById("result").textContent = t.message || ("Error " + s);
  wire();
}
load();"#;

/// `GET /schedules/{grant}`: the page. It shows nothing by itself: its
/// script asks for the list with the grant's secret.
pub(super) async fn schedules_page(Path(_grant): Path<String>) -> Response {
    let nonce = sesh_core::util::random_hex(16).unwrap_or_default();
    let html = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>\
<title>Your schedules</title><style>{STYLE}</style><h1>Your schedules</h1>\
<p class=note>What your agents are asked again while you are away. Only you can pause, extend or cancel one here.</p>\
<div id=list>Loading…</div><p id=result></p><script nonce={nonce}>{PAGE_JS}</script>"
    );
    (headers(&nonce, false), Html(html)).into_response()
}

fn button(act: &str, id: &str, label: &str) -> String {
    format!(
        "<button data-act={act} data-id=\"{}\">{label}</button>",
        escape(id, FieldKind::Text)
    )
}

/// What a schedule's state is called, with its next run when it has
/// one: the gateway's words.
pub(super) fn schedule_state(gw: &Gateway, s: &Schedule) -> String {
    let local = |t: u64| crate::connectors::schedule::local_time(gw, t);
    match (s.state, s.paused_why.as_str()) {
        (Sched::Active, _) => format!(
            "Next run: {}",
            escape(
                &s.next_run_at.map(local).unwrap_or_default(),
                FieldKind::Text
            )
        ),
        (Sched::Paused, "person") => "Paused by you".to_string(),
        (Sched::Paused, "operator") => "Paused by the operator".to_string(),
        (Sched::Paused, "failures") => "Paused: it kept failing".to_string(),
        (Sched::Paused, _) => "Paused: it can't run right now".to_string(),
        (Sched::Cancelled, _) => "Cancelled".to_string(),
        (Sched::Ended, _) => "Ended".to_string(),
    }
}

/// How its last run went, in the gateway's words.
pub(super) async fn last_run(gw: &Gateway, s: &Schedule) -> String {
    let last = gw
        .schedules
        .tasks(&s.id, 1)
        .await
        .ok()
        .and_then(|t| t.into_iter().next());
    match last {
        None => "It hasn't run yet.".to_string(),
        Some(t) => format!(
            "Last: {} ({}).",
            escape(
                &crate::connectors::schedule::local_time(gw, t.due_at),
                FieldKind::Text
            ),
            match t.status.as_str() {
                "done" => "a result was posted",
                "nothing" => "nothing to report",
                "cut_short" => "cut short at its time limit",
                "skipped" => "skipped, a chat was in progress",
                "failed" => "it failed",
                _ => "in progress",
            }
        ),
    }
}

/// Where a schedule's results go, in the gateway's words.
pub(super) fn posts_to(s: &Schedule) -> &'static str {
    if s.chat_id.is_empty() {
        "your main chat with the agent"
    } else {
        "the chat you chose"
    }
}

/// What its owner may do to a schedule now, in order: each action and
/// its button's words. The page and the card offer exactly these.
pub(super) fn schedule_actions(s: &Schedule, now: u64) -> Vec<(&'static str, &'static str)> {
    let mut out = vec![];
    if s.state == Sched::Active {
        out.push(("pause", "Pause"));
    }
    // Only what the person paused themselves, or what failed, is theirs
    // to resume; a schedule that can't run stays paused.
    if s.state == Sched::Paused
        && matches!(s.paused_why.as_str(), "person" | "failures" | "operator")
    {
        out.push(("resume", "Resume"));
    }
    if s.state.live() {
        // Offered in its last week, as the chat says (FR-007a).
        if s.ends_at.saturating_sub(now) <= 7 * 86_400 {
            out.push(("extend", "Extend"));
        }
        // Whether it may notify during quiet hours is the person's alone.
        out.push(if s.loud {
            ("loud_off", "Keep it quiet during quiet hours")
        } else {
            ("loud_on", "Let it notify me during quiet hours")
        });
        if !s.chat_id.is_empty() {
            out.push(("to_main_chat", "Post to my main chat instead"));
        }
        out.push(("cancel", "Cancel"));
    }
    out
}

/// One schedule as its owner sees it. Every value an agent wrote is
/// escaped; the labels and buttons are the gateway's.
async fn schedule_html(gw: &Gateway, s: &Schedule, now: u64) -> String {
    let state = schedule_state(gw, s);
    let last = last_run(gw, s).await;
    let buttons: String = schedule_actions(s, now)
        .into_iter()
        .map(|(act, label)| button(act, &s.id, label))
        .collect();
    format!(
        "<section><h2>{}</h2><p class=note>Asked of {} · {}</p><div class=req dir=auto>{}</div>\
<p>{state}. {last}</p><p class=note>Ends: {} · Posts to {}.</p>{buttons}</section>",
        escape(&s.name, FieldKind::Text),
        escape(&s.agent, FieldKind::Text),
        escape(&s.trigger.words(), FieldKind::Text),
        escape(&s.request, FieldKind::Text),
        escape(
            &crate::connectors::schedule::local_time(gw, s.ends_at),
            FieldKind::Text
        ),
        posts_to(s),
    )
}

pub(super) fn step_html(s: &crate::task::store::Step) -> String {
    let outcome = match s.outcome.as_str() {
        "pending" => "waiting for you",
        "approved" => "done, with your approval",
        "denied" => "you said no",
        "expired" => "the request expired",
        "repeated" => "already done, not done again",
        "error" => "failed",
        other => other,
    };
    // A pending step's summary is only the request's id.
    let summary = if s.outcome == "pending" || s.summary.is_empty() {
        String::new()
    } else {
        format!(" — {}", escape(&s.summary, FieldKind::Text))
    };
    format!(
        "<li>{}.{}: {outcome}{summary}</li>",
        escape(&s.connector, FieldKind::Text),
        escape(&s.method, FieldKind::Text)
    )
}

/// What a long task's state is called (specs/023 US4): the gateway's
/// words, with what it waits for escaped.
pub(super) fn task_state(gw: &Gateway, t: &crate::task::store::LongTask) -> String {
    use crate::task::store::State as Task;
    let local = |at: u64| crate::connectors::schedule::local_time(gw, at);
    match (t.state, t.waiting_for.as_str()) {
        (Task::Due, _) => "In progress".to_string(),
        (Task::Running, _) => "Working on it now".to_string(),
        (Task::Waiting, "approval") => format!(
            "Waiting for your approval since {}. Decide on the card in the chat, or from the notification",
            escape(
                &local(t.waiting_since.unwrap_or(t.created_at)),
                FieldKind::Text
            )
        ),
        (Task::Waiting, _) => format!(
            "Waiting for a login for {} since {}. Add it below; your agent never sees it",
            escape(&t.waiting_ref, FieldKind::Text),
            escape(
                &local(t.waiting_since.unwrap_or(t.created_at)),
                FieldKind::Text
            )
        ),
        (Task::Done, _) => "Finished".to_string(),
        (Task::Failed, _) => "Stopped: it failed".to_string(),
        (Task::Cancelled, _) => match t.ended_by.as_str() {
            "operator" => "Cancelled by the operator".to_string(),
            _ => "Cancelled by you".to_string(),
        },
        (Task::Expired, _) => "Stopped at its limit".to_string(),
    }
}

/// What its owner may do to a long task now: each action and its
/// button's words. The page and the card offer exactly these.
pub(super) fn task_actions(t: &crate::task::store::LongTask) -> Vec<(&'static str, &'static str)> {
    if t.waiting_for == "login" {
        vec![("login_form", "Add the login"), ("cancel_task", "Cancel")]
    } else if t.state.live() {
        vec![("cancel_task", "Cancel")]
    } else {
        vec![("delete_task", "Delete this record")]
    }
}

/// A long task's status line, from its steps alone (escaped), and its
/// steps as list items.
pub(super) async fn task_steps(gw: &Gateway, t: &crate::task::store::LongTask) -> (String, String) {
    use crate::task::store::Of;
    let steps = gw.tasks.steps(Of::Task(&t.id)).await.unwrap_or_default();
    let headline = crate::task::status_line(t.state, &steps);
    (
        escape(&headline, FieldKind::Text),
        steps.iter().map(step_html).collect(),
    )
}

/// A task's state and its status line, as one sentence's worth: the
/// status line alone when it already starts with the state's words, so
/// a finished task doesn't say "Finished" twice (specs/034).
pub(super) fn state_and_status(state: &str, headline: &str) -> String {
    if headline.starts_with(state) {
        headline.to_string()
    } else {
        format!("{state}. {headline}")
    }
}

/// One long task as its owner sees it (specs/023 US4). Everything an
/// agent or a page wrote is escaped; the words around it are the
/// gateway's. `who` names its agent; `buttons` adds the person's
/// controls.
async fn task_html(
    gw: &Gateway,
    t: &crate::task::store::LongTask,
    who: &str,
    buttons: bool,
) -> String {
    let state = task_state(gw, t);
    let (headline, list) = task_steps(gw, t).await;
    let said = state_and_status(&state, &headline);
    let buttons: String = if buttons {
        task_actions(t)
            .into_iter()
            .map(|(act, label)| button(act, &t.id, label))
            .collect()
    } else {
        String::new()
    };
    format!(
        "<section><h3>{}</h3><p class=note>Asked of {who} · started {}</p><div class=req dir=auto>{}</div>\
<p>{said}.</p><ol>{list}</ol>{buttons}</section>",
        escape(&t.title, FieldKind::Text),
        escape(
            &crate::connectors::schedule::local_time(gw, t.created_at),
            FieldKind::Text
        ),
        escape(&t.request, FieldKind::Text),
    )
}

/// What the owner's agents did: their long tasks, newest first, and
/// their schedules' latest runs, each with its steps. Empty when there
/// is nothing. `who` names an agent (escaped); `buttons` adds the
/// person's controls to each task.
pub(super) async fn activity(
    gw: &Gateway,
    owner: &str,
    who: &(dyn Fn(&str) -> String + Sync),
    buttons: bool,
) -> String {
    use crate::task::store::Of;
    let mut html = String::new();
    let tasks = gw.tasks.list(owner, true).await.unwrap_or_default();
    for t in tasks.iter().take(20) {
        html.push_str(&task_html(gw, t, &who(&t.agent), buttons).await);
    }
    // The latest run of each schedule that recorded steps.
    for s in gw.schedules.list(owner, true).await.unwrap_or_default() {
        for run in gw.schedules.tasks(&s.id, 2).await.unwrap_or_default() {
            let steps = gw.tasks.steps(Of::Run(&run.id)).await.unwrap_or_default();
            if steps.is_empty() {
                continue;
            }
            let list: String = steps.iter().map(step_html).collect();
            html.push_str(&format!(
                "<section><h3>{}</h3><p class=note>Scheduled run · {}</p><ol>{list}</ol></section>",
                escape(&s.name, FieldKind::Text),
                escape(
                    &crate::connectors::schedule::local_time(gw, run.due_at),
                    FieldKind::Text
                ),
            ));
        }
    }
    html
}

/// What the Activity section says it is.
pub(super) const ACTIVITY_NOTE: &str = "What your agents did while you were away. Steps are kept here for a while after a task ends, and only you can see them.";

/// The Activity section on the page.
async fn activity_html(gw: &Gateway, owner: &str) -> String {
    let items = activity(gw, owner, &|a| escape(a, FieldKind::Text), true).await;
    format!(
        "<h2>Activity</h2><p class=note>{ACTIVITY_NOTE}</p>{}",
        if items.is_empty() {
            "<p>Nothing yet.</p>"
        } else {
            &items
        }
    )
}

/// The person's own notification settings (FR-025), as a form the page
/// and the card both show; its button is `#save`.
pub(super) fn settings_html(set: &crate::schedule::store::NotifySettings) -> String {
    format!(
        "<p><label>Quiet hours from <input type=time id=quiet_from value=\"{}\"></label> \
<label>to <input type=time id=quiet_to value=\"{}\"></label> <span class=note>(leave both empty for none)</span></p>\
<p class=note>During quiet hours your schedules post without ringing, and you get one notification when they end. \
A schedule you let notify during quiet hours still rings.</p>\
<p><label>At most <input type=number id=daily_max min=0 max=1000 value={}> result notifications a day</label></p>\
<p><label><input type=checkbox id=results_on{}> Notify me when a result is posted</label></p>\
<p class=note>Requests for your approval always notify you.</p><button id=save>Save</button>",
        escape(&set.quiet_from, FieldKind::Text),
        escape(&set.quiet_to, FieldKind::Text),
        set.daily_max,
        if set.results_on { " checked" } else { "" },
    )
}

/// `cancel_task`, `delete_task`, `login_form` or `login_card` on one of the owner's
/// long tasks.
async fn task_act(gw: &Gateway, owner: &str, id: &str, action: &str) -> Response {
    use crate::task::store::TaskError;
    if action == "login_card" {
        // specs/033: the form the task's card shows. The site is the
        // task's own, never one the card sends. Saving it is audited.
        let t = match gw.tasks.get(owner, id).await {
            Ok(t) => t,
            Err(TaskError::NotFound) => return msg(StatusCode::NOT_FOUND, "no such task"),
            Err(_) => return msg(StatusCode::SERVICE_UNAVAILABLE, "Tasks are unavailable."),
        };
        if t.waiting_for != "login" {
            return msg(StatusCode::CONFLICT, "This task isn't waiting for a login.");
        }
        return match super::credential_card::login_form(gw, owner, &t.waiting_ref).await {
            Some((id, secret)) => {
                Json(json!({"card": format!("/credential-card/{id}"), "secret": secret}))
                    .into_response()
            }
            None => msg(StatusCode::SERVICE_UNAVAILABLE, "Forms are unavailable."),
        };
    }
    if action == "login_form" {
        // A one-time form for the site this task waits on. The site is
        // the task's own, never one the page sends.
        let t = match gw.tasks.get(owner, id).await {
            Ok(t) => t,
            Err(TaskError::NotFound) => return msg(StatusCode::NOT_FOUND, "no such task"),
            Err(_) => return msg(StatusCode::SERVICE_UNAVAILABLE, "Tasks are unavailable."),
        };
        if t.waiting_for != "login" {
            return msg(StatusCode::CONFLICT, "This task isn't waiting for a login.");
        }
        let Some(url) = super::credentials::site_login_form(gw, owner, &t.waiting_ref).await else {
            return msg(StatusCode::SERVICE_UNAVAILABLE, "Forms are unavailable.");
        };
        audit(
            gw,
            &t.agent,
            Some("browser"),
            None,
            "allowed",
            format!("browser.login_form {owner} {}, by its owner", t.waiting_ref),
        )
        .await;
        return Json(json!({"url": url})).into_response();
    }
    let done = match action {
        "cancel_task" => crate::task::cancel(gw, owner, id, "person")
            .await
            .map(|t| (t.agent, "Cancelled. It does nothing more.")),
        _ => match gw.tasks.get(owner, id).await {
            Ok(t) => gw
                .tasks
                .delete(owner, id)
                .await
                .map(|()| (t.agent, "Deleted.")),
            Err(e) => Err(e),
        },
    };
    match done {
        Ok((agent, said)) => {
            audit(
                gw,
                &agent,
                Some("task"),
                Some(action),
                "allowed",
                format!("task {id} {action} by its owner"),
            )
            .await;
            msg(StatusCode::OK, said)
        }
        Err(TaskError::NotFound) => msg(StatusCode::NOT_FOUND, "no such task"),
        Err(TaskError::Unavailable) => {
            msg(StatusCode::SERVICE_UNAVAILABLE, "Tasks are unavailable.")
        }
        Err(_) => msg(StatusCode::CONFLICT, "That can't be done to this task now."),
    }
}

/// `POST /schedules/{grant}/state`: the owner's active and paused
/// schedules, rendered by the gateway.
pub(super) async fn schedules_state(
    State(gw): State<Arc<Gateway>>,
    Path(grant): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let owner = match owner_of(&gw, &grant, &b, false).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    let now = approvals::now();
    let list = match gw.schedules.list(&owner, false).await {
        Ok(l) => l,
        Err(_) => {
            return msg(
                StatusCode::SERVICE_UNAVAILABLE,
                "Schedules are unavailable.",
            );
        }
    };
    let mut html = String::new();
    for s in &list {
        html.push_str(&schedule_html(&gw, s, now).await);
    }
    if list.is_empty() {
        html.push_str("<p>You have no schedules. Ask one of your agents to set one up.</p>");
    }
    // specs/023: what their agents did while they were away.
    html.push_str(&activity_html(&gw, &owner).await);
    // The person's own notification settings (FR-025): theirs alone.
    let set = gw
        .schedules
        .notify_settings(&owner)
        .await
        .unwrap_or_default();
    html.push_str(&format!(
        "<section id=settings><h2>Notifications</h2>{}</section>",
        settings_html(&set)
    ));
    Json(json!({"html": html, "count": list.len()})).into_response()
}

/// Whether a call came from the schedules card (specs/034), whose
/// calls reach these handlers at its own address.
fn from_card(uri: &axum::http::Uri) -> bool {
    uri.path().starts_with("/schedules-card/")
}

/// `POST /schedules/{grant}/act` and `/schedules-card/{grant}/act` with
/// `{schedule, action}`: the person's own pause, resume, extend, cancel
/// or move to the main chat. The owner comes from the grant alone.
pub(super) async fn schedules_person_act(
    State(gw): State<Arc<Gateway>>,
    uri: axum::http::Uri,
    Path(grant): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let owner = match owner_of(&gw, &grant, &b, from_card(&uri)).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    let (id, action) = (
        b["schedule"].as_str().unwrap_or(""),
        b["action"].as_str().unwrap_or(""),
    );
    // specs/023: the person's own long tasks, by the same grant.
    if matches!(
        action,
        "cancel_task" | "delete_task" | "login_form" | "login_card"
    ) {
        return task_act(&gw, &owner, b["task"].as_str().unwrap_or(""), action).await;
    }
    let now = approvals::now();
    let done: Result<(Schedule, &str), StoreError> = match action {
        "pause" => gw
            .schedules
            .change(&owner, id, Change::Pause(PausedWhy::Person))
            .await
            .map(|s| (s, "Paused. It won't run until you resume it.")),
        "resume" => match gw.schedules.get(&owner, id).await {
            // A schedule paused because it can't run isn't the person's
            // to resume from here.
            Ok(s) if matches!(s.paused_why.as_str(), "agent_gone" | "unlinked") => {
                Err(StoreError::State)
            }
            Ok(s) => {
                let tz = crate::schedule::time_zone(gw.settings.time_zone.as_deref());
                let next = s.trigger.next_after(now, &tz);
                gw.schedules
                    .change(&owner, id, Change::Resume { next_run_at: next })
                    .await
                    .map(|s| (s, "Resumed, from its next time."))
            }
            Err(e) => Err(e),
        },
        "extend" => {
            let latest = now + gw.settings.schedules.max_days as u64 * 86_400;
            gw.schedules
                .extend(&owner, id, latest)
                .await
                .map(|s| (s, "Extended."))
        }
        "cancel" => gw
            .schedules
            .change(&owner, id, Change::Cancel(EndedBy::Person))
            .await
            .map(|s| (s, "Cancelled. It won't run again.")),
        "loud_on" | "loud_off" => {
            match gw.schedules.set_loud(&owner, id, action == "loud_on").await {
                Ok(()) => gw.schedules.get(&owner, id).await.map(|s| {
                    (
                        s,
                        if action == "loud_on" {
                            "It may now notify you during quiet hours."
                        } else {
                            "It will keep quiet during quiet hours."
                        },
                    )
                }),
                Err(e) => Err(e),
            }
        }
        "to_main_chat" => match gw.schedules.set_chat(&owner, id, "").await {
            Ok(()) => gw
                .schedules
                .get(&owner, id)
                .await
                .map(|s| (s, "It now posts to your main chat with the agent.")),
            Err(e) => Err(e),
        },
        _ => return msg(StatusCode::BAD_REQUEST, "unknown action"),
    };
    match done {
        Ok((s, said)) => {
            audit(
                &gw,
                &s.agent,
                Some("schedule"),
                Some(action),
                "allowed",
                format!("schedule {} {action} by its owner", s.id),
            )
            .await;
            if action == "cancel" {
                let _ = crate::schedule::run::note(
                    &gw,
                    &s,
                    "You cancelled this schedule. It won't run again.",
                )
                .await;
            }
            msg(StatusCode::OK, said)
        }
        Err(StoreError::NotFound) => msg(StatusCode::NOT_FOUND, "no such schedule"),
        Err(StoreError::Unavailable) => msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Schedules are unavailable.",
        ),
        Err(_) => msg(
            StatusCode::CONFLICT,
            "That can't be done to this schedule now.",
        ),
    }
}

/// `POST /schedules/{grant}/settings` and `/schedules-card/{grant}/settings`:
/// the person's own quiet hours, daily limit and whether results
/// notify. The owner comes from the grant alone; no agent and no other
/// person reaches these.
pub(super) async fn schedules_settings(
    State(gw): State<Arc<Gateway>>,
    uri: axum::http::Uri,
    Path(grant): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let owner = match owner_of(&gw, &grant, &b, from_card(&uri)).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    let text = |k: &str| b[k].as_str().unwrap_or("").trim().to_string();
    let (Some(daily_max), Some(results_on)) = (
        b["daily_max"].as_u64().filter(|n| *n <= 1000),
        b["results_on"].as_bool(),
    ) else {
        return msg(
            StatusCode::BAD_REQUEST,
            "The daily limit is a number up to 1000, and results are on or off.",
        );
    };
    let set = crate::schedule::store::NotifySettings {
        quiet_from: text("quiet_from"),
        quiet_to: text("quiet_to"),
        daily_max: daily_max as u32,
        results_on,
    };
    match gw.schedules.set_notify_settings(&owner, &set).await {
        Ok(()) => {
            audit(
                &gw,
                "person",
                Some("schedule"),
                Some("settings"),
                "allowed",
                format!("notification settings changed by {owner}"),
            )
            .await;
            msg(StatusCode::OK, "Saved.")
        }
        Err(StoreError::Invalid(why)) => msg(StatusCode::BAD_REQUEST, why),
        Err(_) => msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Schedules are unavailable.",
        ),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_state_and_its_status_line_never_say_the_same_thing_twice() {
        // specs/034: "Finished" and "Finished, nothing was changed".
        let said = super::state_and_status;
        assert_eq!(
            said("Finished", "Finished, nothing was changed"),
            "Finished, nothing was changed"
        );
        assert_eq!(said("Finished", "Confirmed"), "Finished. Confirmed");
        for state in [
            "In progress",
            "Working on it now",
            "Stopped: it failed",
            "Cancelled by you",
            "Cancelled by the operator",
            "Stopped at its limit",
        ] {
            for headline in ["Nothing was changed", "Prepared", "Submitted"] {
                assert_eq!(said(state, headline), format!("{state}. {headline}"));
            }
        }
    }
}
