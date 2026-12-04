//! The schedules and tasks card (specs/034, ADR 0040), on the approvals
//! listener: a person's schedules and long tasks, with the controls the
//! schedules page has, in a frame in the chat. It is opened by the same
//! grant as the page (`Page::Schedules`, 30 days), bound to that person,
//! its secret in the frame's address fragment. Every change goes through
//! the page's own handlers (`my_schedules.rs`), which the card reaches at
//! its own address because its calls come from a frame with no origin.
//! Its words and rules are the page's: nothing here decides what a state
//! is called or which button is offered.

use super::card::words::{Line, Outside, Piece, Slot, Words};
use super::card::{Block, Card, CardKind, Row, RowId};
use super::my_schedules::{
    ACTIVITY_NOTE, action, activity, controls, last_run, out, owner_of, posts_to, schedule_actions,
    schedule_state, settings_blocks, task_actions, task_said, task_state, task_steps,
};
use super::*;
use crate::schedule::store::{GRANT_SECS, Page, Schedule};
use crate::task::store::LongTask;

/// What a card that can't be opened says: one answer for a wrong or
/// expired grant and for another page's.
pub const GONE: &str =
    "This card expired. Ask your agent to show your schedules, or open a newer message.";

/// What the card shows first: a schedule, a task, or everything. The id
/// is only a hint: the card looks it up as the grant's owner.
pub enum Focus<'a> {
    All,
    Schedule(&'a str),
    Task(&'a str),
}

impl Focus<'_> {
    /// What names the card shown with this focus among a message's
    /// embeds (specs/034 FR-017): its focus, which no other card's
    /// address has. `None` with no focus.
    pub fn mark(&self) -> Option<String> {
        match self {
            Focus::All => None,
            Focus::Schedule(s) => Some(format!("{}#", focus_query("s", s))),
            Focus::Task(t) => Some(format!("{}#", focus_query("t", t))),
        }
    }
}

/// `?k=v`, `v` encoded.
fn focus_query(k: &str, v: &str) -> String {
    let v: String = url::form_urlencoded::byte_serialize(v.as_bytes()).collect();
    format!("?{k}={v}")
}

/// A new grant for `owner`'s schedules: its id and secret.
async fn grant(gw: &Gateway, owner: &str) -> Option<(String, String)> {
    gw.schedules
        .grant_for(owner, Page::Schedules, GRANT_SECS, approvals::now())
        .await
        .ok()
}

/// The card's address for `owner`, showing `focus` first, with a new
/// grant. It goes on a message as an embed, never in its text: text
/// reaches the model when the person replies, embeds don't.
pub async fn schedules_card(gw: &Gateway, owner: &str, focus: Focus<'_>) -> Option<String> {
    let (id, secret) = grant(gw, owner).await?;
    let focus = match focus {
        Focus::All => String::new(),
        Focus::Schedule(s) => focus_query("s", s),
        Focus::Task(t) => focus_query("t", t),
    };
    Some(super::card::address(
        &gw.settings.approvals_base_url,
        CardKind::Schedules,
        &format!("{id}{focus}"),
        &secret,
    ))
}

/// The login card of `owner`'s task `task` that waits for a site login
/// (specs/023 FR-016, specs/033), with a new grant.
pub async fn task_login_card(gw: &Gateway, owner: &str, task: &str) -> Option<String> {
    let (id, secret) = grant(gw, owner).await?;
    Some(super::card::address(
        &gw.settings.approvals_base_url,
        CardKind::TaskLogin,
        &format!("{id}/{task}"),
        &secret,
    ))
}

/// `GET /schedules-card/{grant}` and, for the frames already in people's
/// chats, `GET /frame/{grant}`: the card's shell. It holds nothing: the
/// card script asks with the secret in the frame's own address, and acts
/// at `/schedules-card/` from either.
pub(super) async fn schedules_card_page(Path(_grant): Path<String>) -> Response {
    super::card::page(CardKind::Schedules, "Schedules and tasks")
}

/// An agent as its owner knows it (specs/024): its display name.
fn shown(gw: &Gateway, agent: &str) -> String {
    gw.agents
        .get(agent)
        .map(|a| a.shown().to_string())
        .unwrap_or_else(|| agent.to_string())
}

/// Whom to ask for a schedule: the person's one agent by name, or "your
/// agent".
fn whom(gw: &Gateway, owner: &str) -> Piece {
    let theirs: Vec<_> = gw
        .agents
        .all()
        .into_iter()
        .filter(|a| a.owner == owner)
        .collect();
    match theirs.as_slice() {
        [one] => out(one.shown(), 100).into(),
        _ => "your agent".into(),
    }
}

/// The actions shown on a schedule's own row; the others are in its
/// details.
fn on_the_row(act: &str) -> bool {
    matches!(act, "pause" | "resume" | "extend" | "cancel")
}

fn first_upper(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// The focused schedule: its name, its state, its controls, and its
/// details folded.
async fn focus_schedule(gw: &Gateway, s: &Schedule, now: u64) -> Vec<Block> {
    let (row, more): (Vec<_>, Vec<_>) = schedule_actions(s, now)
        .into_iter()
        .partition(|(a, _)| on_the_row(a));
    let mut details = vec![
        Block::Quote(Outside::lines(&s.request, 4000)),
        Block::Note(
            Line::from("Asked of ")
                .then(out(&shown(gw, &s.agent), 100))
                .then(". ")
                .and(last_run(gw, s).await),
        ),
        Block::Note(
            Line::from("Ends: ")
                .then(out(
                    &crate::connectors::schedule::local_time(gw, s.ends_at),
                    80,
                ))
                .then(" · Posts to ")
                .then(Words::new(posts_to(s)))
                .then("."),
        ),
    ];
    details.extend(controls(&s.id, more));
    let mut b = vec![
        Block::Heading(Line::from(out(&s.name, 300))),
        Block::Note(
            Line::from(out(&first_upper(&s.trigger.words()), 200))
                .then(" · ")
                .and(schedule_state(gw, s)),
        ),
    ];
    b.extend(controls(&s.id, row));
    b.push(Block::Details {
        key: "details",
        summary: "Details".into(),
        open: false,
        blocks: details,
    });
    b
}

/// The focused task: its title, its state and status line, its
/// controls, and its request and steps folded.
async fn focus_task(gw: &Gateway, t: &LongTask) -> Vec<Block> {
    let (headline, steps) = task_steps(gw, t).await;
    let mut details = vec![
        Block::Quote(Outside::lines(&t.request, 4000)),
        Block::Note(
            Line::from("Asked of ")
                .then(out(&shown(gw, &t.agent), 100))
                .then(" · started ")
                .then(out(
                    &crate::connectors::schedule::local_time(gw, t.created_at),
                    80,
                )),
        ),
    ];
    if !steps.is_empty() {
        details.push(Block::Steps(steps));
    }
    let mut b = vec![
        Block::Heading(Line::from(out(&t.title, 300))),
        Block::Note(task_said(gw, t, &headline).then(".")),
    ];
    b.extend(controls(&t.id, task_actions(t)));
    b.push(Block::Details {
        key: "details",
        summary: "Details".into(),
        open: false,
        blocks: details,
    });
    b
}

/// One schedule's row: its name, one state line and its buttons.
fn schedule_row(gw: &Gateway, s: &Schedule, now: u64) -> Row {
    Row {
        title: Line::from(out(&s.name, 300)),
        sub: Some(schedule_state(gw, s)),
        actions: schedule_actions(s, now)
            .into_iter()
            .filter(|(a, _)| on_the_row(a))
            .map(action)
            .collect(),
        id: RowId::new(&s.id),
    }
}

/// One task's row: its title, its state line and its buttons.
fn task_row(gw: &Gateway, t: &LongTask) -> Row {
    Row {
        title: Line::from(out(&t.title, 300)),
        sub: Some(task_state(gw, t)),
        actions: task_actions(t).into_iter().map(action).collect(),
        id: RowId::new(&t.id),
    }
}

/// The most tasks the card lists (and so `schedule.show`'s summary).
pub const TASKS_SHOWN: usize = 20;

/// The card for `owner`, showing `schedule` or `task` first when it is
/// theirs. Every word is the gateway's except what an agent or the
/// person wrote, which is outside text.
pub(super) async fn card(
    gw: &Gateway,
    owner: &str,
    schedule: Option<&str>,
    task: Option<&str>,
) -> Result<Card, Response> {
    let unavailable = || {
        msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Schedules are unavailable.",
        )
    };
    let now = approvals::now();
    let schedules = gw
        .schedules
        .list(owner, false)
        .await
        .map_err(|_| unavailable())?;
    let mut tasks = gw
        .tasks
        .list(owner, true)
        .await
        .map_err(|_| unavailable())?;
    tasks.truncate(TASKS_SHOWN);
    // The focus, looked up as the owner: anything else is no focus.
    let fs = match schedule {
        Some(id) => gw.schedules.get(owner, id).await.ok(),
        None => None,
    };
    let ft = match (task, &fs) {
        (Some(id), None) => gw.tasks.get(owner, id).await.ok(),
        _ => None,
    };
    let mut card = Card::new(CardKind::Schedules, "Schedules and tasks");
    if let Some(s) = &fs {
        card.blocks.extend(focus_schedule(gw, s, now).await);
    } else if let Some(t) = &ft {
        card.blocks.extend(focus_task(gw, t).await);
    } else {
        card = card.with(Block::Heading("Your schedules and tasks".into()));
        if schedules.is_empty() && tasks.is_empty() {
            card = card.with(Block::Note(
                Line::from("You have no schedules or tasks. Ask ")
                    .then(whom(gw, owner))
                    .then(" to set one up."),
            ));
        }
    }
    let other_s: Vec<Row> = schedules
        .iter()
        .filter(|s| fs.as_ref().is_none_or(|f| f.id != s.id))
        .map(|s| schedule_row(gw, s, now))
        .collect();
    if !other_s.is_empty() {
        let other = if fs.is_some() {
            "Other schedules ({})"
        } else {
            "Schedules ({})"
        };
        card = card
            .with(Block::Subheading(Words::fill(
                other,
                vec![Slot::Num(other_s.len() as i64)],
            )))
            .with(Block::List {
                rows: other_s,
                more: 0,
            });
    }
    let other_t: Vec<Row> = tasks
        .iter()
        .filter(|t| ft.as_ref().is_none_or(|f| f.id != t.id))
        .map(|t| task_row(gw, t))
        .collect();
    if !other_t.is_empty() {
        let other = if ft.is_some() {
            "Other tasks ({})"
        } else {
            "Tasks ({})"
        };
        card = card
            .with(Block::Subheading(Words::fill(
                other,
                vec![Slot::Num(other_t.len() as i64)],
            )))
            .with(Block::List {
                rows: other_t,
                more: 0,
            });
    }
    let done = activity(gw, owner, &|a| shown(gw, a), false).await;
    if !done.is_empty() {
        let mut blocks = vec![Block::Note(ACTIVITY_NOTE.into())];
        blocks.extend(done);
        card = card.with(Block::Details {
            key: "activity",
            summary: "Activity".into(),
            open: false,
            blocks,
        });
    }
    let set = gw
        .schedules
        .notify_settings(owner)
        .await
        .unwrap_or_default();
    Ok(card.with(Block::Details {
        key: "notify",
        summary: "Notifications".into(),
        open: false,
        blocks: settings_blocks(&set),
    }))
}

/// `POST /schedules-card/{grant}/state?s=|t=` with `{secret, schedule?,
/// task?}`: the card now, drawn by the gateway. The focus comes from the
/// body or, as the card script sends it, from the frame's own query; it
/// is a hint, looked up as the grant's owner.
pub(super) async fn schedules_card_state(
    State(gw): State<Arc<Gateway>>,
    Path(grant): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    Json(b): Json<Value>,
) -> Response {
    let owner = match owner_of(&gw, &grant, &b, true).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    let schedule = b["schedule"].as_str().or(q.get("s").map(String::as_str));
    let task = b["task"].as_str().or(q.get("t").map(String::as_str));
    match card(&gw, &owner, schedule, task).await {
        Ok(c) => Json(json!({"html": super::card::render::card(&c)})).into_response(),
        Err(r) => r,
    }
}
