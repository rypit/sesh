//! Schedules' statements: its two tables, through `cx.rows`, in the
//! action's one transaction. What a schedule does and when are its
//! file's (`file.rs`); the row keeps the approved version, a copy of its
//! times and how it is running. The owner is the transaction's: no statement
//! names one, and row-level security shows each the owner's rows only.
//!
//! A schedule's state moves only as its model allows (L-RUN-048): active
//! and paused move between each other, and either to cancelled or ended;
//! nothing leaves cancelled or ended. Each move is a compare-and-set on
//! the state it leaves, so a stale writer changes nothing.

use super::when::Whens;
use sesh_gateway_core::cx::Refusal;
use sesh_gateway_core::data::{self, AgentRef, FromRow, Row, Rows};

/// One schedule.
#[derive(Debug, Clone, PartialEq)]
pub struct Schedule {
    pub id: String,
    pub agent: String,
    pub name: String,
    /// Its directory under `schedules/`.
    pub folder: String,
    /// The version of its file the person approved.
    pub approved: String,
    /// The approved `when` lines and time zone.
    pub when_lines: Vec<String>,
    pub tz: String,
    /// What its last firing began from a skill.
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
    pub last_run_at: Option<i64>,
    pub last_end: Option<String>,
    pub run_now: bool,
    /// Its results may notify the person during their quiet hours.
    pub rings: bool,
    pub unread: i32,
    pub unread_told: bool,
    pub finished_at: Option<i64>,
    pub created_at: i64,
}

impl Schedule {
    /// Active or paused: not ended.
    pub fn live(&self) -> bool {
        matches!(self.state.as_str(), "active" | "paused")
    }

    /// Its approved times, read; `None` if the copy no longer reads.
    pub fn whens(&self) -> Option<(Whens, jiff::tz::TimeZone)> {
        let w = Whens::parse(&self.when_lines).ok()?;
        let tz = jiff::tz::TimeZone::get(&self.tz).ok()?;
        Some((w, tz))
    }

    /// Its directory, as the folder names it.
    pub fn dir(&self) -> String {
        format!("{}{}/", super::file::TOP, self.folder)
    }

    /// Its file, as the folder names it.
    pub fn path(&self) -> String {
        format!("{}schedule.md", self.dir())
    }
}

const COLS: &str = "id, agent, name, folder, approved, when_lines, tz, job, chat, state, paused_why, \
    ended_by, next_run_at, offered_at, ends_at, period_secs, extend_offered, failures, skipped, \
    last_run_at, last_end, run_now, rings, unread, unread_told, finished_at, created_at";

impl FromRow for Schedule {
    fn from_row(r: &Row) -> Result<Self, data::Error> {
        Ok(Schedule {
            id: data::col(r, "id")?,
            agent: data::agent_col(r, "agent")?,
            name: data::col(r, "name")?,
            folder: data::col(r, "folder")?,
            approved: data::col(r, "approved")?,
            when_lines: data::col(r, "when_lines")?,
            tz: data::col(r, "tz")?,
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
            last_run_at: data::col(r, "last_run_at")?,
            last_end: data::col(r, "last_end")?,
            run_now: data::col(r, "run_now")?,
            rings: data::col(r, "rings")?,
            unread: data::col(r, "unread")?,
            unread_told: data::col(r, "unread_told")?,
            finished_at: data::col(r, "finished_at")?,
            created_at: data::col(r, "created_at")?,
        })
    }
}

/// A schedule the person approved, as it is first written.
pub struct New<'a> {
    pub id: &'a str,
    pub agent: &'a str,
    pub name: &'a str,
    pub folder: &'a str,
    pub approved: &'a str,
    pub when_lines: &'a [String],
    pub tz: &'a str,
    pub chat: Option<&'a str>,
    pub next_run_at: i64,
    pub ends_at: i64,
    pub rings: bool,
    pub now: i64,
}

pub async fn insert(rows: &Rows<'_>, s: &New<'_>) -> Result<(), Refusal> {
    rows.execute(
        "INSERT INTO schedules (id, agent, name, folder, approved, when_lines, tz, chat, state, \
         next_run_at, ends_at, period_secs, created_at, rings) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'active', $9, $10, $11, $12, $13)",
        &[
            &s.id,
            &AgentRef(s.agent),
            &s.name,
            &s.folder,
            &s.approved,
            &s.when_lines,
            &s.tz,
            &s.chat,
            &s.next_run_at,
            &s.ends_at,
            &(s.ends_at - s.now).max(1),
            &s.now,
            &s.rings,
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

/// Whether a live schedule of the owner's has directory `folder`.
pub async fn folder_taken(rows: &Rows<'_>, folder: &str) -> Result<bool, Refusal> {
    Ok(rows
        .query_opt(
            "SELECT 1 AS x FROM schedules WHERE folder = $1 AND state IN ('active', 'paused')",
            &[&folder],
        )
        .await?
        .is_some())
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
    /// Active or paused to ended: its date came (`date`), or the last
    /// time of a one-off ran (`once`).
    End(&'a str),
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
        Move::End(by) => {
            rows.opt(
                &format!(
                    "UPDATE schedules SET state = 'ended', ended_by = $2, paused_why = '', \
                     next_run_at = NULL, offered_at = NULL, run_now = false \
                     WHERE id = $1 AND state IN ('active', 'paused') RETURNING {COLS}"
                ),
                &[&id, &by],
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
pub struct Ran {
    pub next_run_at: Option<i64>,
    pub offered_at: Option<i64>,
    pub failures: i32,
    pub skipped: i32,
    pub run_now: bool,
}

pub async fn ran(rows: &Rows<'_>, id: &str, r: &Ran) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE schedules SET next_run_at = $2, offered_at = $3, failures = $4, skipped = $5, \
         run_now = $6 WHERE id = $1",
        &[
            &id,
            &r.next_run_at,
            &r.offered_at,
            &r.failures,
            &r.skipped,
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

/// Its directory moved (on ending).
pub async fn moved(rows: &Rows<'_>, id: &str, folder: &str) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE schedules SET folder = $2 WHERE id = $1",
        &[&id, &folder],
    )
    .await?;
    Ok(())
}

/// A version of its file was approved: it and the copy of its times.
pub async fn approve(
    rows: &Rows<'_>,
    id: &str,
    version: &str,
    when_lines: &[String],
    tz: &str,
) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE schedules SET approved = $2, when_lines = $3, tz = $4 WHERE id = $1",
        &[&id, &version, &when_lines, &tz],
    )
    .await?;
    Ok(())
}

/// Runs in a row that could not check, and whether the person was told.
pub async fn unread(rows: &Rows<'_>, id: &str, n: i32, told: bool) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE schedules SET unread = $2, unread_told = $3 WHERE id = $1",
        &[&id, &n, &told],
    )
    .await?;
    Ok(())
}

/// A run said it is finished.
pub async fn finished(rows: &Rows<'_>, id: &str, at: i64) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE schedules SET finished_at = $2 WHERE id = $1",
        &[&id, &at],
    )
    .await?;
    Ok(())
}

/// Deletes an ended schedule's row: true if it had ended.
pub async fn forget_ended(rows: &Rows<'_>, id: &str) -> Result<bool, Refusal> {
    Ok(rows
        .execute(
            "DELETE FROM schedules WHERE id = $1 AND state IN ('cancelled', 'ended')",
            &[&id],
        )
        .await?
        == 1)
}

/// How a run said it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunEnd {
    pub outcome: String,
    pub note: String,
    pub wrote_state: bool,
}

/// Run `run` said it ended so: the last call stands.
pub async fn say_end(rows: &Rows<'_>, run: i64, e: &RunEnd) -> Result<(), Refusal> {
    rows.execute(
        "INSERT INTO schedule_run_ends (run, outcome, note, wrote_state) VALUES ($1, $2, $3, $4) \
         ON CONFLICT (run) DO UPDATE SET outcome = EXCLUDED.outcome, note = EXCLUDED.note, \
         wrote_state = schedule_run_ends.wrote_state OR EXCLUDED.wrote_state",
        &[&run, &e.outcome, &e.note, &e.wrote_state],
    )
    .await?;
    Ok(())
}

/// What run `run` said of its end, if anything; forgotten once read.
pub async fn take_end(rows: &Rows<'_>, run: i64) -> Result<Option<RunEnd>, Refusal> {
    let r = rows
        .query_opt(
            "DELETE FROM schedule_run_ends WHERE run = $1 RETURNING outcome, note, wrote_state",
            &[&run],
        )
        .await?;
    Ok(match r {
        Some(r) => Some(RunEnd {
            outcome: data::col(&r, "outcome")?,
            note: data::col(&r, "note")?,
            wrote_state: data::col(&r, "wrote_state")?,
        }),
        None => None,
    })
}

/// The approved file's name, kept on the row the cards and lists read.
pub async fn rename(rows: &Rows<'_>, id: &str, name: &str) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE schedules SET name = $2 WHERE id = $1 AND name <> $2",
        &[&id, &name],
    )
    .await?;
    Ok(())
}
