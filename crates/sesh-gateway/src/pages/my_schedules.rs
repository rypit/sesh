//! A person's own schedules page (specs/022 contracts/pages-and-cli.md,
//! research R6), on the approvals listener, opened with a grant: a
//! secret in the address's fragment, of which only the hash is kept,
//! bound to that person. No agent reaches any of it. Its words and rules
//! (what a schedule's or a task's state is called, which buttons are
//! offered, the steps, the settings) are shared with the schedules and
//! tasks card (`schedules_card.rs`, specs/034), and its handlers for a
//! change serve the card too.

use super::card::words::{Line, Outside, Piece, Words};
use super::card::{Action, Block, Card, CardKind, Field, Input, Row, RowId, Style, Target};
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

/// `GET /schedules/{grant}`: the page. It shows nothing by itself: the
/// card script asks for it with the grant's secret. It takes the card's
/// blocks (specs/035), so a rule stays in one place.
pub(super) async fn schedules_page(Path(_grant): Path<String>) -> Response {
    super::card::full_page(CardKind::Schedules, "Schedules")
}

/// Outside text of at most `n` characters, on one line.
pub(super) fn out(text: &str, n: usize) -> Outside {
    Outside::new(text, n)
}

/// A time in the gateway's time zone, as the page and the card say it.
fn local(gw: &Gateway, at: u64) -> Outside {
    out(&crate::connectors::schedule::local_time(gw, at), 80)
}

/// What a schedule's state is called, with its next run when it has
/// one: the gateway's words.
pub(super) fn schedule_state(gw: &Gateway, s: &Schedule) -> Line {
    match (s.state, s.paused_why.as_str()) {
        (Sched::Active, _) => Line::from("Next run: ").then(
            s.next_run_at
                .map(|t| local(gw, t))
                .unwrap_or_else(|| out("", 1)),
        ),
        (Sched::Paused, "person") => "Paused by you".into(),
        (Sched::Paused, "operator") => "Paused by the operator".into(),
        (Sched::Paused, "failures") => "Paused: it kept failing".into(),
        (Sched::Paused, _) => "Paused: it can't run right now".into(),
        (Sched::Cancelled, _) => "Cancelled".into(),
        (Sched::Ended, _) => "Ended".into(),
    }
}

/// How its last run went, in the gateway's words.
pub(super) async fn last_run(gw: &Gateway, s: &Schedule) -> Line {
    let last = gw
        .schedules
        .tasks(&s.id, 1)
        .await
        .ok()
        .and_then(|t| t.into_iter().next());
    match last {
        None => "It hasn't run yet.".into(),
        Some(t) => Line::from("Last: ")
            .then(local(gw, t.due_at))
            .then(match t.status.as_str() {
                "done" => " (a result was posted).",
                "nothing" => " (nothing to report).",
                "cut_short" => " (cut short at its time limit).",
                "skipped" => " (skipped, a chat was in progress).",
                "failed" => " (it failed).",
                _ => " (in progress).",
            }),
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

/// A schedule's or a task's button, by the page's and the card's one
/// rule: what can't be undone takes a second tap with its question, a
/// login puts the task's login card in the frame's place (the page's
/// too), and the rest are small. All words are the gateway's.
pub(super) fn action((verb, label): (&'static str, &'static str)) -> Action {
    let danger = |ask: &'static str, go: &'static str| Style::Danger {
        ask: Words::new(ask),
        go: Words::new(go),
        keep: Words::new("Keep"),
    };
    let style = match verb {
        "cancel" => danger("Cancel this schedule? It won't run again.", "Cancel it"),
        "cancel_task" => danger("Cancel this task? It does nothing more.", "Cancel it"),
        "delete_task" => danger("Delete this task's record and its steps?", "Delete it"),
        _ => Style::Small,
    };
    let target = if verb == "login_form" {
        Target::Replace {
            path: "",
            kind: CardKind::TaskLogin,
        }
    } else {
        Target::Post {
            path: "act",
            collect: &[],
        }
    };
    Action {
        verb,
        label: Words::new(label),
        style,
        target,
    }
}

/// `actions` as buttons in a group whose id is `id`; nothing without
/// any.
pub(super) fn controls(id: &str, actions: Vec<(&'static str, &'static str)>) -> Option<Block> {
    (!actions.is_empty()).then(|| Block::Group {
        id: RowId::new(id),
        blocks: vec![Block::Buttons {
            actions: actions.into_iter().map(action).collect(),
            expires: None,
        }],
        edit: vec![],
    })
}

/// One schedule as its owner sees it on the page. Every value an agent
/// wrote is outside text; the labels and buttons are the gateway's.
async fn schedule_blocks(gw: &Gateway, s: &Schedule, now: u64) -> Vec<Block> {
    let mut b = vec![
        Block::List {
            rows: vec![Row {
                title: Line::from(out(&s.name, 300)),
                sub: Some(
                    Line::from("Asked of ")
                        .then(out(&s.agent, 100))
                        .then(" · ")
                        .then(out(&s.trigger.words(), 200)),
                ),
                actions: vec![],
                id: RowId::new(&s.id),
            }],
            more: 0,
        },
        Block::Quote(Outside::lines(&s.request, 4000)),
        Block::Note(schedule_state(gw, s).then(". ").and(last_run(gw, s).await)),
        Block::Note(
            Line::from("Ends: ")
                .then(local(gw, s.ends_at))
                .then(" · Posts to ")
                .then(Words::new(posts_to(s)))
                .then("."),
        ),
    ];
    b.extend(controls(&s.id, schedule_actions(s, now)));
    b
}

/// A step as its owner reads it: the call, what became of it and, once
/// done, its summary (outside text).
pub(super) fn step_line(s: &crate::task::store::Step) -> Line {
    let outcome: Piece = match s.outcome.as_str() {
        "pending" => "waiting for you".into(),
        "approved" => "done, with your approval".into(),
        "denied" => "you said no".into(),
        "expired" => "the request expired".into(),
        "repeated" => "already done, not done again".into(),
        "error" => "failed".into(),
        other => out(other, 40).into(),
    };
    let mut l = Line::from(out(&format!("{}.{}", s.connector, s.method), 120))
        .then(": ")
        .then(outcome);
    // A pending step's summary is only the request's id.
    if s.outcome != "pending" && !s.summary.is_empty() {
        l = l.then(" — ").then(out(&s.summary, 500));
    }
    l
}

/// What a long task's state is called (specs/023 US4): the gateway's
/// words, with what it waits for as outside text.
pub(super) fn task_state(gw: &Gateway, t: &crate::task::store::LongTask) -> Line {
    use crate::task::store::State as Task;
    let since = || local(gw, t.waiting_since.unwrap_or(t.created_at));
    match (t.state, t.waiting_for.as_str()) {
        (Task::Waiting, "approval") => Line::from("Waiting for your approval since ")
            .then(since())
            .then(". Decide on the card in the chat, or from the notification"),
        (Task::Waiting, _) => Line::from("Waiting for a login for ")
            .then(out(&t.waiting_ref, 200))
            .then(" since ")
            .then(since())
            .then(". Add it below; your agent never sees it"),
        _ => task_state_head(t).into(),
    }
}

/// The first words of a task's state, which a status line may already
/// start with.
pub(super) fn task_state_head(t: &crate::task::store::LongTask) -> &'static str {
    use crate::task::store::State as Task;
    match t.state {
        Task::Due => "In progress",
        Task::Running => "Working on it now",
        Task::Waiting => "Waiting for",
        Task::Done => "Finished",
        Task::Failed => "Stopped: it failed",
        Task::Cancelled => match t.ended_by.as_str() {
            "operator" => "Cancelled by the operator",
            _ => "Cancelled by you",
        },
        Task::Expired => "Stopped at its limit",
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

/// A long task's status line, from its steps alone, and its steps.
pub(super) async fn task_steps(
    gw: &Gateway,
    t: &crate::task::store::LongTask,
) -> (String, Vec<Line>) {
    use crate::task::store::Of;
    let steps = gw.tasks.steps(Of::Task(&t.id)).await.unwrap_or_default();
    (
        crate::task::status_line(t.state, &steps),
        steps.iter().map(step_line).collect(),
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

/// `state_and_status` as a line: the status line is the steps' text.
pub(super) fn task_said(gw: &Gateway, t: &crate::task::store::LongTask, headline: &str) -> Line {
    let head = task_state_head(t);
    if state_and_status(head, headline) == headline {
        Line::from(out(headline, 500))
    } else {
        task_state(gw, t).then(". ").then(out(headline, 500))
    }
}

/// One long task as its owner sees it (specs/023 US4). Everything an
/// agent or a page wrote is outside text; the words around it are the
/// gateway's. `who` names its agent; `buttons` adds the person's
/// controls.
async fn task_blocks(
    gw: &Gateway,
    t: &crate::task::store::LongTask,
    who: &str,
    buttons: bool,
) -> Vec<Block> {
    let (headline, steps) = task_steps(gw, t).await;
    let mut b = vec![
        Block::List {
            rows: vec![Row {
                title: Line::from(out(&t.title, 300)),
                sub: Some(
                    Line::from("Asked of ")
                        .then(out(who, 100))
                        .then(" · started ")
                        .then(local(gw, t.created_at)),
                ),
                actions: if buttons {
                    task_actions(t).into_iter().map(action).collect()
                } else {
                    vec![]
                },
                id: RowId::new(&t.id),
            }],
            more: 0,
        },
        Block::Quote(Outside::lines(&t.request, 4000)),
        Block::Note(task_said(gw, t, &headline).then(".")),
    ];
    if !steps.is_empty() {
        b.push(Block::Steps(steps));
    }
    b
}

/// What the owner's agents did: their long tasks, newest first, and
/// their schedules' latest runs, each with its steps. Empty when there
/// is nothing. `who` names an agent; `buttons` adds the person's
/// controls to each task.
pub(super) async fn activity(
    gw: &Gateway,
    owner: &str,
    who: &(dyn Fn(&str) -> String + Sync),
    buttons: bool,
) -> Vec<Block> {
    use crate::task::store::Of;
    let mut out_ = Vec::new();
    let tasks = gw.tasks.list(owner, true).await.unwrap_or_default();
    for t in tasks.iter().take(20) {
        out_.extend(task_blocks(gw, t, &who(&t.agent), buttons).await);
    }
    // The latest run of each schedule that recorded steps.
    for s in gw.schedules.list(owner, true).await.unwrap_or_default() {
        for run in gw.schedules.tasks(&s.id, 2).await.unwrap_or_default() {
            let steps = gw.tasks.steps(Of::Run(&run.id)).await.unwrap_or_default();
            if steps.is_empty() {
                continue;
            }
            out_.push(Block::List {
                rows: vec![Row {
                    title: Line::from(out(&s.name, 300)),
                    sub: Some(Line::from("Scheduled run · ").then(local(gw, run.due_at))),
                    actions: vec![],
                    id: None,
                }],
                more: 0,
            });
            out_.push(Block::Steps(steps.iter().map(step_line).collect()));
        }
    }
    out_
}

/// What the Activity section says it is.
pub(super) const ACTIVITY_NOTE: &str = "What your agents did while you were away. Steps are kept here for a while after a task ends, and only you can see them.";

/// `HH:MM` as hours and minutes, or nothing.
fn hm(s: &str) -> Option<(u8, u8)> {
    let (h, m) = s.split_once(':')?;
    let (h, m) = (h.parse::<u8>().ok()?, m.parse::<u8>().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

/// The person's own notification settings (FR-025), as the form the
/// page and the card both show, and its Save.
pub(super) fn settings_blocks(set: &crate::schedule::store::NotifySettings) -> Vec<Block> {
    let field = |id, label: &'static str, input| Field {
        id,
        label: Words::new(label),
        input,
    };
    vec![
        Block::Form(vec![
            field(
                "quiet_from",
                "Quiet hours from",
                Input::Time {
                    value: hm(&set.quiet_from),
                },
            ),
            field(
                "quiet_to",
                "to",
                Input::Time {
                    value: hm(&set.quiet_to),
                },
            ),
        ]),
        Block::Note(Line::from(
            "Leave both empty for none. During quiet hours your schedules post without ringing, \
and you get one notification when they end. A schedule you let notify during quiet hours still rings.",
        )),
        Block::Form(vec![
            field(
                "daily_max",
                "At most this many result notifications a day",
                Input::Number {
                    value: i64::from(set.daily_max),
                    min: 0,
                    max: 1000,
                },
            ),
            field(
                "results_on",
                "Notify me when a result is posted",
                Input::Checkbox {
                    checked: set.results_on,
                },
            ),
        ]),
        Block::Note(Line::from("Requests for your approval always notify you.")),
        Block::Buttons {
            actions: vec![Action {
                verb: "save",
                label: Words::new("Save"),
                style: Style::Main,
                target: Target::Post {
                    path: "settings",
                    collect: &["quiet_from", "quiet_to", "daily_max", "results_on"],
                },
            }],
            expires: None,
        },
    ]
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
    let mut card = Card::new("Schedules")
        .with(Block::Heading("Your schedules".into()))
        .with(Block::Note(
            "What your agents are asked again while you are away. Only you can pause, extend or cancel one here."
                .into(),
        ));
    for s in &list {
        card.blocks.extend(schedule_blocks(&gw, s, now).await);
    }
    if list.is_empty() {
        card = card.with(Block::Note(
            "You have no schedules. Ask one of your agents to set one up.".into(),
        ));
    }
    // specs/023: what their agents did while they were away.
    let items = activity(&gw, &owner, &|a| a.to_string(), true).await;
    card = card
        .with(Block::Subheading("Activity".into()))
        .with(Block::Note(ACTIVITY_NOTE.into()));
    if items.is_empty() {
        card = card.with(Block::Note("Nothing yet.".into()));
    }
    card.blocks.extend(items);
    // The person's own notification settings (FR-025): theirs alone.
    let set = gw
        .schedules
        .notify_settings(&owner)
        .await
        .unwrap_or_default();
    card = card.with(Block::Subheading("Notifications".into()));
    card.blocks.extend(settings_blocks(&set));
    let html = super::card::render::card(&card);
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
    // The card script sends a row's or a group's `id` (specs/035); the
    // older pages named it by what it is.
    let (id, action) = (
        b["schedule"].as_str().or(b["id"].as_str()).unwrap_or(""),
        b["action"].as_str().unwrap_or(""),
    );
    // specs/023: the person's own long tasks, by the same grant.
    if matches!(
        action,
        "cancel_task" | "delete_task" | "login_form" | "login_card"
    ) {
        let task = b["task"].as_str().or(b["id"].as_str()).unwrap_or("");
        return task_act(&gw, &owner, task, action).await;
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
