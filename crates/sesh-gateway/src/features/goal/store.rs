//! Goals' statements: its two tables, through `cx.rows`, in the action's
//! one transaction. The owner is the transaction's: no statement names
//! one.
//!
//! A goal's state moves only as its model allows (L-RUN-025): `due` and
//! `waiting` move between each other and to one of the ends (`done`,
//! `failed`, `expired`, `cancelled`), which nothing leaves. Each move is a
//! compare-and-set on the states it leaves, so a stale writer changes
//! nothing.

use crate::core::cx::Refusal;
use crate::core::data::{self, AgentRef, FromRow, Row, Rows};

/// One goal.
#[derive(Debug, Clone, PartialEq)]
pub struct Goal {
    pub id: String,
    pub agent: String,
    pub title: String,
    pub request: String,
    pub chat: Option<String>,
    pub state: String,
    pub waiting_run: Option<i64>,
    pub next: String,
    pub runs: i32,
    pub failures: i32,
    pub deadline: i64,
    pub ended_by: String,
    pub created_at: i64,
    pub ended_at: Option<i64>,
}

impl Goal {
    /// Not ended.
    pub fn live(&self) -> bool {
        matches!(self.state.as_str(), "due" | "waiting")
    }
}

const COLS: &str = "id, agent, title, request, chat, state, waiting_run, next, runs, failures, \
    deadline, ended_by, created_at, ended_at";

impl FromRow for Goal {
    fn from_row(r: &Row) -> Result<Self, data::Error> {
        Ok(Goal {
            id: data::col(r, "id")?,
            agent: data::agent_col(r, "agent")?,
            title: data::col(r, "title")?,
            request: data::col(r, "request")?,
            chat: data::col(r, "chat")?,
            state: data::col(r, "state")?,
            waiting_run: data::col(r, "waiting_run")?,
            next: data::col(r, "next")?,
            runs: data::col(r, "runs")?,
            failures: data::col(r, "failures")?,
            deadline: data::col(r, "deadline")?,
            ended_by: data::col(r, "ended_by")?,
            created_at: data::col(r, "created_at")?,
            ended_at: data::col(r, "ended_at")?,
        })
    }
}

/// A goal as it is started.
pub struct New<'a> {
    pub id: &'a str,
    pub agent: &'a str,
    pub title: &'a str,
    pub request: &'a str,
    pub chat: Option<&'a str>,
    pub deadline: i64,
    pub now: i64,
}

pub async fn insert(rows: &Rows<'_>, g: &New<'_>) -> Result<(), Refusal> {
    rows.execute(
        "INSERT INTO goals (id, agent, title, request, chat, state, deadline, created_at) \
         VALUES ($1, $2, $3, $4, $5, 'due', $6, $7)",
        &[
            &g.id,
            &AgentRef(g.agent),
            &g.title,
            &g.request,
            &g.chat,
            &g.deadline,
            &g.now,
        ],
    )
    .await?;
    Ok(())
}

pub async fn get(rows: &Rows<'_>, id: &str) -> Result<Option<Goal>, Refusal> {
    Ok(rows
        .opt(&format!("SELECT {COLS} FROM goals WHERE id = $1"), &[&id])
        .await?)
}

/// The goals in progress, oldest first, then the newest ended, up to
/// `limit` in all.
pub async fn list(rows: &Rows<'_>, limit: i64) -> Result<Vec<Goal>, Refusal> {
    Ok(rows
        .all(
            &format!(
                "SELECT {COLS} FROM goals ORDER BY (state IN ('due', 'waiting')) DESC, \
                 CASE WHEN state IN ('due', 'waiting') THEN created_at ELSE -ended_at END, id \
                 LIMIT $1"
            ),
            &[&limit],
        )
        .await?)
}

/// The goals in progress.
pub async fn live(rows: &Rows<'_>) -> Result<Vec<Goal>, Refusal> {
    Ok(rows
        .all(
            &format!(
                "SELECT {COLS} FROM goals WHERE state IN ('due', 'waiting') ORDER BY created_at, id"
            ),
            &[],
        )
        .await?)
}

/// How many goals the owner has in progress.
pub async fn live_count(rows: &Rows<'_>) -> Result<i64, Refusal> {
    Ok(rows
        .query_one(
            "SELECT count(*) AS n FROM goals WHERE state IN ('due', 'waiting')",
            &[],
        )
        .await?
        .get("n"))
}

/// Moves a live goal to `due` (from `waiting`, or again), with its counts
/// and what remains: false if it has ended meanwhile.
pub async fn due(
    rows: &Rows<'_>,
    id: &str,
    runs: i32,
    failures: i32,
    next: &str,
) -> Result<bool, Refusal> {
    Ok(rows
        .execute(
            "UPDATE goals SET state = 'due', waiting_run = NULL, runs = $2, failures = $3, \
             next = $4 WHERE id = $1 AND state IN ('due', 'waiting')",
            &[&id, &runs, &failures, &next],
        )
        .await?
        == 1)
}

/// Moves a live goal to `waiting` on run `run`.
pub async fn wait(rows: &Rows<'_>, id: &str, runs: i32, run: i64) -> Result<bool, Refusal> {
    Ok(rows
        .execute(
            "UPDATE goals SET state = 'waiting', waiting_run = $3, runs = $2, failures = 0 \
             WHERE id = $1 AND state IN ('due', 'waiting')",
            &[&id, &runs, &run],
        )
        .await?
        == 1)
}

/// Ends a live goal in `state`, by `by`: the goal as it is now, or `None`
/// if it had already ended.
pub async fn end(
    rows: &Rows<'_>,
    id: &str,
    state: &str,
    by: &str,
    runs: Option<i32>,
    now: i64,
) -> Result<Option<Goal>, Refusal> {
    Ok(rows
        .opt(
            &format!(
                "UPDATE goals SET state = $2, ended_by = $3, ended_at = $4, waiting_run = NULL, \
                 runs = COALESCE($5, runs) WHERE id = $1 AND state IN ('due', 'waiting') \
                 RETURNING {COLS}"
            ),
            &[&id, &state, &by, &now, &runs],
        )
        .await?)
}

/// The agent said, in run `run`, that the goal isn't finished.
pub async fn checkpoint(rows: &Rows<'_>, run: i64, next: &str) -> Result<(), Refusal> {
    rows.execute(
        "INSERT INTO goal_checkpoints (run, next) VALUES ($1, $2) \
         ON CONFLICT (run) DO UPDATE SET next = EXCLUDED.next",
        &[&run, &next],
    )
    .await?;
    Ok(())
}

/// What the agent said remains in run `run`, if it said so; forgotten
/// once read.
pub async fn take_checkpoint(rows: &Rows<'_>, run: i64) -> Result<Option<String>, Refusal> {
    Ok(rows
        .query_opt(
            "DELETE FROM goal_checkpoints WHERE run = $1 RETURNING next",
            &[&run],
        )
        .await?
        .map(|r| r.get("next")))
}

/// Deletes goals that ended before `before`. How many.
pub async fn prune(rows: &Rows<'_>, before: i64) -> Result<u64, Refusal> {
    Ok(rows
        .execute(
            "DELETE FROM goals WHERE state NOT IN ('due', 'waiting') AND ended_at < $1",
            &[&before],
        )
        .await?)
}
