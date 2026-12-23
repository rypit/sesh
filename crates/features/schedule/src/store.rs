//! Schedules' statements: its two tables, through `cx.rows`, in the
//! action's one transaction. The owner is the transaction's: no statement
//! names one, and row-level security shows each the owner's rows only.
//!
//! A schedule's state moves only as its model allows (L-RUN-048): active
//! and paused move between each other, and either to cancelled or ended;
//! nothing leaves cancelled or ended. Each move is a compare-and-set on
//! the state it leaves, so a stale writer changes nothing.

use super::trigger::Trigger;
use serde_json::Value;
use sesh_gateway_core::cx::Refusal;
use sesh_gateway_core::data::{self, AgentRef, FromRow, Row, Rows};

/// One schedule.
#[derive(Debug, Clone, PartialEq)]
pub struct Schedule {
    pub id: String,
    pub agent: String,
    pub name: String,
    pub request: String,
    pub trigger: Option<Trigger>,
    /// The name of the saved work it begins each time, if it runs one.
    pub recipe: Option<String>,
    /// What its last firing began from that name.
    pub job: Option<String>,
    pub chat: Option<String>,
    pub state: String,
    pub paused_why: String,
    pub ended_by: String,
    pub next_run_at: Option<i64>,
    pub offered_at: Option<i64>,
    pub ends_at: i64,
    pub period_secs: i64,
    pub extend_offered: bool,
    pub failures: i32,
    pub skipped: i32,
    pub page_digest: String,
    pub seen_digest: String,
    pub last_run_at: Option<i64>,
    pub last_end: Option<String>,
    pub run_now: bool,
    /// Its results may notify the person during their quiet hours.
    pub rings: bool,
    pub created_at: i64,
}

impl Schedule {
    /// Active or paused: not ended.
    pub fn live(&self) -> bool {
        matches!(self.state.as_str(), "active" | "paused")
    }
}

const COLS: &str = "id, agent, name, request, trigger::text AS trigger, recipe, job, chat, state, paused_why, \
    ended_by, next_run_at, offered_at, ends_at, period_secs, extend_offered, failures, skipped, \
    page_digest, seen_digest, last_run_at, last_end, run_now, rings, created_at";

impl FromRow for Schedule {
    fn from_row(r: &Row) -> Result<Self, data::Error> {
        let trigger: String = data::col(r, "trigger")?;
        Ok(Schedule {
            id: data::col(r, "id")?,
            agent: data::agent_col(r, "agent")?,
            name: data::col(r, "name")?,
            request: data::col(r, "request")?,
            trigger: serde_json::from_str::<Value>(&trigger)
                .ok()
                .and_then(|v| Trigger::stored(&v)),
            recipe: data::col(r, "recipe")?,
            job: data::col(r, "job")?,
            chat: data::col(r, "chat")?,
            state: data::col(r, "state")?,
            paused_why: data::col(r, "paused_why")?,
            ended_by: data::col(r, "ended_by")?,
            next_run_at: data::col(r, "next_run_at")?,
            offered_at: data::col(r, "offered_at")?,
            ends_at: data::col(r, "ends_at")?,
            period_secs: data::col(r, "period_secs")?,
            extend_offered: data::col(r, "extend_offered")?,
            failures: data::col(r, "failures")?,
            skipped: data::col(r, "skipped")?,
            page_digest: data::col(r, "page_digest")?,
            seen_digest: data::col(r, "seen_digest")?,
            last_run_at: data::col(r, "last_run_at")?,
            last_end: data::col(r, "last_end")?,
            run_now: data::col(r, "run_now")?,
            rings: data::col(r, "rings")?,
            created_at: data::col(r, "created_at")?,
        })
    }
}

/// A schedule the person approved, as it is first written.
pub struct New<'a> {
    pub id: &'a str,
    pub agent: &'a str,
    pub name: &'a str,
    pub request: &'a str,
    pub trigger: &'a Trigger,
    pub recipe: Option<&'a str>,
    pub chat: Option<&'a str>,
    pub next_run_at: i64,
    pub ends_at: i64,
    pub rings: bool,
    pub now: i64,
}

pub async fn insert(rows: &Rows<'_>, s: &New<'_>) -> Result<(), Refusal> {
    let trigger = s.trigger.to_json().to_string();
    rows.execute(
        "INSERT INTO schedules (id, agent, name, request, trigger, chat, state, next_run_at, \
         ends_at, period_secs, created_at, rings, recipe) \
         VALUES ($1, $2, $3, $4, $5::text::jsonb, $6, 'active', $7, $8, $9, $10, $11, $12)",
        &[
            &s.id,
            &AgentRef(s.agent),
            &s.name,
            &s.request,
            &trigger,
            &s.chat,
            &s.next_run_at,
            &s.ends_at,
            &(s.ends_at - s.now).max(1),
            &s.now,
            &s.rings,
            &s.recipe,
        ],
    )
    .await?;
    Ok(())
}

pub async fn get(rows: &Rows<'_>, id: &str) -> Result<Option<Schedule>, Refusal> {
    Ok(rows
        .opt(
            &format!("SELECT {COLS} FROM schedules WHERE id = $1"),
            &[&id],
        )
        .await?)
}

/// The owner's schedules, oldest first: the live ones, or all.
pub async fn list(rows: &Rows<'_>, all: bool) -> Result<Vec<Schedule>, Refusal> {
    Ok(rows
        .all(
            &format!(
                "SELECT {COLS} FROM schedules WHERE $1 OR state IN ('active', 'paused') \
                 ORDER BY created_at, id"
            ),
            &[&all],
        )
        .await?)
}

/// How many active and paused schedules the owner has.
pub async fn live_count(rows: &Rows<'_>) -> Result<i64, Refusal> {
    Ok(rows
        .query_one(
            "SELECT count(*) AS n FROM schedules WHERE state IN ('active', 'paused')",
            &[],
        )
        .await?
        .get("n"))
}

/// A move of a schedule's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move<'a> {
    /// Active to paused, and why.
    Pause(&'a str),
    /// Paused to active, from its next time; failures forgotten.
    Resume { next_run_at: i64 },
    /// Active or paused to cancelled, by whom.
    Cancel(&'a str),
    /// Active or paused to ended: its date came.
    End,
}

/// Moves schedule `id` as `m` says, if its state allows: the schedule as
/// it is now, or `None` when the move doesn't apply (not there, or not in
/// a state it leaves).
pub async fn change(rows: &Rows<'_>, id: &str, m: Move<'_>) -> Result<Option<Schedule>, Refusal> {
    let set = match m {
        Move::Pause(why) => {
            rows.opt(
                &format!(
                    "UPDATE schedules SET state = 'paused', paused_why = $2 \
                     WHERE id = $1 AND state = 'active' RETURNING {COLS}"
                ),
                &[&id, &why],
            )
            .await?
        }
        Move::Resume { next_run_at } => {
            rows.opt(
                &format!(
                    "UPDATE schedules SET state = 'active', paused_why = '', failures = 0, \
                     next_run_at = $2, offered_at = NULL WHERE id = $1 AND state = 'paused' \
                     RETURNING {COLS}"
                ),
                &[&id, &next_run_at],
            )
            .await?
        }
        Move::Cancel(by) => {
            rows.opt(
                &format!(
                    "UPDATE schedules SET state = 'cancelled', ended_by = $2, paused_why = '', \
                     next_run_at = NULL, offered_at = NULL, run_now = false \
                     WHERE id = $1 AND state IN ('active', 'paused') RETURNING {COLS}"
                ),
                &[&id, &by],
            )
            .await?
        }
        Move::End => {
            rows.opt(
                &format!(
                    "UPDATE schedules SET state = 'ended', ended_by = 'date', paused_why = '', \
                     next_run_at = NULL, offered_at = NULL, run_now = false \
                     WHERE id = $1 AND state IN ('active', 'paused') RETURNING {COLS}"
                ),
                &[&id],
            )
            .await?
        }
    };
    Ok(set)
}

/// Moves the end of live schedule `id` to `ends_at` and makes its
/// extension offerable again; nothing else changes.
pub async fn extend(rows: &Rows<'_>, id: &str, ends_at: i64) -> Result<bool, Refusal> {
    Ok(rows
        .execute(
            "UPDATE schedules SET ends_at = $2, extend_offered = false \
             WHERE id = $1 AND state IN ('active', 'paused') AND ends_at < $2",
            &[&id, &ends_at],
        )
        .await?
        == 1)
}

/// Whether live schedule `id`'s results may notify the person during their
/// quiet hours: true if it is live and now says so.
pub async fn set_rings(rows: &Rows<'_>, id: &str, rings: bool) -> Result<bool, Refusal> {
    Ok(rows
        .execute(
            "UPDATE schedules SET rings = $2 WHERE id = $1 AND state IN ('active', 'paused')",
            &[&id, &rings],
        )
        .await?
        == 1)
}

/// Notes that the extension was offered, once: true for the one that wins.
pub async fn offered_extension(rows: &Rows<'_>, id: &str) -> Result<bool, Refusal> {
    Ok(rows
        .execute(
            "UPDATE schedules SET extend_offered = true WHERE id = $1 AND NOT extend_offered",
            &[&id],
        )
        .await?
        == 1)
}

/// What one pass, check or run left of a schedule's times and counts.
pub struct Ran<'a> {
    pub next_run_at: Option<i64>,
    pub offered_at: Option<i64>,
    pub failures: i32,
    pub skipped: i32,
    pub page_digest: &'a str,
    pub seen_digest: &'a str,
    pub run_now: bool,
}

pub async fn ran(rows: &Rows<'_>, id: &str, r: &Ran<'_>) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE schedules SET next_run_at = $2, offered_at = $3, failures = $4, skipped = $5, \
         page_digest = $6, seen_digest = $7, run_now = $8 WHERE id = $1",
        &[
            &id,
            &r.next_run_at,
            &r.offered_at,
            &r.failures,
            &r.skipped,
            &r.page_digest,
            &r.seen_digest,
            &r.run_now,
        ],
    )
    .await?;
    Ok(())
}

/// Its firing began the saved work `job`.
pub async fn began(rows: &Rows<'_>, id: &str, job: &str) -> Result<(), Refusal> {
    rows.execute("UPDATE schedules SET job = $2 WHERE id = $1", &[&id, &job])
        .await?;
    Ok(())
}

/// A run ended: when, and how.
pub async fn ended(rows: &Rows<'_>, id: &str, at: i64, end: &str) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE schedules SET last_run_at = $2, last_end = $3 WHERE id = $1",
        &[&id, &at, &end],
    )
    .await?;
    Ok(())
}

/// The operator asks for a run now: true if the schedule is active.
pub async fn ask_run(rows: &Rows<'_>, id: &str) -> Result<bool, Refusal> {
    Ok(rows
        .execute(
            "UPDATE schedules SET run_now = true WHERE id = $1 AND state = 'active'",
            &[&id],
        )
        .await?
        == 1)
}

/// The agent said there is nothing to report in run `run`.
pub async fn quiet(rows: &Rows<'_>, run: i64) -> Result<(), Refusal> {
    rows.execute(
        "INSERT INTO schedule_quiet_runs (run) VALUES ($1) ON CONFLICT DO NOTHING",
        &[&run],
    )
    .await?;
    Ok(())
}

/// Whether the agent said so in run `run`; forgotten once read.
pub async fn was_quiet(rows: &Rows<'_>, run: i64) -> Result<bool, Refusal> {
    Ok(rows
        .execute("DELETE FROM schedule_quiet_runs WHERE run = $1", &[&run])
        .await?
        == 1)
}
