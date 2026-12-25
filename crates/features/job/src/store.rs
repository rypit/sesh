//! Jobs' statements: its tables, through `cx.rows`, in the action's one
//! transaction. The owner is the transaction's: no statement names one,
//! and row-level security shows each the owner's rows only.

use super::plan::{Kind, Planned};
use super::proof::{Proof, Why};
use serde_json::Value;
use sesh_gateway_core::cx::Refusal;
use sesh_gateway_core::data::{self, AgentRef, FromRow, Row, Rows};

/// One job.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub id: String,
    pub agent: String,
    pub chat: Option<String>,
    pub request: String,
    /// `running`, `stuck`, `done` or `stopped`.
    pub state: String,
    /// The step it is at.
    pub step: i32,
    pub sittings: i32,
    pub taken_run: Option<i64>,
    /// The skill it was started from, or was saved as: its path's digest.
    pub skill: Option<String>,
    pub ended_why: String,
    pub made_at: i64,
    pub moved_at: i64,
    pub ended_at: Option<i64>,
}

impl Job {
    /// Running or stuck: not finished.
    pub fn live(&self) -> bool {
        matches!(self.state.as_str(), "running" | "stuck")
    }
}

const JOB: &str = "id, agent, chat, request, state, step, sittings, taken_run, skill, ended_why, \
    made_at, moved_at, ended_at";

impl FromRow for Job {
    fn from_row(r: &Row) -> Result<Self, data::Error> {
        Ok(Job {
            id: data::col(r, "id")?,
            agent: data::agent_col(r, "agent")?,
            chat: data::col(r, "chat")?,
            request: data::col(r, "request")?,
            state: data::col(r, "state")?,
            step: data::col(r, "step")?,
            sittings: data::col(r, "sittings")?,
            taken_run: data::col(r, "taken_run")?,
            skill: data::col(r, "skill")?,
            ended_why: data::col(r, "ended_why")?,
            made_at: data::col(r, "made_at")?,
            moved_at: data::col(r, "moved_at")?,
            ended_at: data::col(r, "ended_at")?,
        })
    }
}

/// One step of a job.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub n: i32,
    pub kind: Kind,
    pub title: String,
    pub about: String,
    pub tool: Option<String>,
    pub args: Option<Value>,
    pub hours: Option<i32>,
    pub question: Option<String>,
    /// `open`, `proven`, `skipped` or `stuck`.
    pub state: String,
    pub proof: Option<Proof>,
    pub note: String,
    pub tries: i32,
    pub sittings: i32,
    pub why: Option<Why>,
    pub wait_run: Option<i64>,
    pub wake_at: Option<i64>,
    pub began_at: Option<i64>,
}

const STEP: &str = "n, kind, title, about, tool, args::text AS args, hours, question, state, \
    proof::text AS proof, note, tries, sittings, why, wait_run, wake_at, began_at";

impl FromRow for Step {
    fn from_row(r: &Row) -> Result<Self, data::Error> {
        let kind: String = data::col(r, "kind")?;
        let args: Option<String> = data::col(r, "args")?;
        let proof: Option<String> = data::col(r, "proof")?;
        let why: String = data::col(r, "why")?;
        Ok(Step {
            n: data::col(r, "n")?,
            kind: Kind::parse(&kind).unwrap_or(Kind::Find),
            title: data::col(r, "title")?,
            about: data::col(r, "about")?,
            tool: data::col(r, "tool")?,
            args: args.and_then(|a| serde_json::from_str(&a).ok()),
            hours: data::col(r, "hours")?,
            question: data::col(r, "question")?,
            state: data::col(r, "state")?,
            proof: proof.and_then(|p| serde_json::from_str(&p).ok()),
            note: data::col(r, "note")?,
            tries: data::col(r, "tries")?,
            sittings: data::col(r, "sittings")?,
            why: Why::parse(&why),
            wait_run: data::col(r, "wait_run")?,
            wake_at: data::col(r, "wake_at")?,
            began_at: data::col(r, "began_at")?,
        })
    }
}

/// A job the person started, as it is first written.
pub struct New<'a> {
    pub id: &'a str,
    pub agent: &'a str,
    pub chat: Option<&'a str>,
    pub request: &'a str,
    pub steps: &'a [Planned],
    /// The skill it is started from: its path's digest.
    pub skill: Option<&'a str>,
    pub now: i64,
}

pub async fn insert(rows: &Rows<'_>, j: &New<'_>) -> Result<(), Refusal> {
    rows.execute(
        "INSERT INTO jobs (id, agent, chat, request, state, made_at, moved_at, skill) \
         VALUES ($1, $2, $3, $4, 'running', $5, $5, $6)",
        &[
            &j.id,
            &AgentRef(j.agent),
            &j.chat,
            &j.request,
            &j.now,
            &j.skill,
        ],
    )
    .await?;
    for (i, s) in j.steps.iter().enumerate() {
        let args = s.args.as_ref().map(Value::to_string);
        rows.execute(
            "INSERT INTO job_steps (job, n, kind, title, about, tool, args, hours, question) \
             VALUES ($1, $2, $3, $4, $5, $6, $7::text::jsonb, $8, $9)",
            &[
                &j.id,
                &(i as i32 + 1),
                &s.kind.as_str(),
                &s.title,
                &s.about,
                &s.tool,
                &args,
                &s.hours.map(|h| h as i32),
                &s.question,
            ],
        )
        .await?;
    }
    Ok(())
}

pub async fn get(rows: &Rows<'_>, id: &str) -> Result<Option<Job>, Refusal> {
    Ok(rows
        .opt(&format!("SELECT {JOB} FROM jobs WHERE id = $1"), &[&id])
        .await?)
}

/// The owner's jobs, oldest first: those not finished, or all.
pub async fn list(rows: &Rows<'_>, all: bool) -> Result<Vec<Job>, Refusal> {
    Ok(rows
        .all(
            &format!(
                "SELECT {JOB} FROM jobs WHERE $1 OR state IN ('running', 'stuck') \
                 ORDER BY made_at, id"
            ),
            &[&all],
        )
        .await?)
}

/// How many of the owner's jobs are not finished.
pub async fn unfinished(rows: &Rows<'_>) -> Result<i64, Refusal> {
    let r = rows
        .query_one(
            "SELECT count(*) AS n FROM jobs WHERE state IN ('running', 'stuck')",
            &[],
        )
        .await?;
    Ok(data::col(&r, "n")?)
}

pub async fn steps(rows: &Rows<'_>, job: &str) -> Result<Vec<Step>, Refusal> {
    Ok(rows
        .all(
            &format!("SELECT {STEP} FROM job_steps WHERE job = $1 ORDER BY n"),
            &[&job],
        )
        .await?)
}

/// The runs that were sittings of each step: `(run, step)`, oldest
/// first.
pub async fn runs(rows: &Rows<'_>, job: &str) -> Result<Vec<(i64, i32)>, Refusal> {
    let all = rows
        .query(
            "SELECT run, step FROM job_runs WHERE job = $1 ORDER BY run",
            &[&job],
        )
        .await?;
    let mut out = Vec::with_capacity(all.len());
    for r in &all {
        out.push((data::col(r, "run")?, data::col(r, "step")?));
    }
    Ok(out)
}

/// Run `run` was a sitting of step `step`.
pub async fn sat(rows: &Rows<'_>, job: &str, run: i64, step: i32) -> Result<(), Refusal> {
    rows.execute(
        "INSERT INTO job_runs (job, run, step) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
        &[&job, &run, &step],
    )
    .await?;
    Ok(())
}

/// The run the plan was handed over in: the first step's.
pub async fn took(rows: &Rows<'_>, job: &str, run: i64) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE jobs SET taken_run = $2 WHERE id = $1",
        &[&job, &run],
    )
    .await?;
    sat(rows, job, run, 1).await
}

/// One more sitting of the job; `of_try`, also of the try its step `n`
/// is in.
pub async fn count_sitting(
    rows: &Rows<'_>,
    job: &str,
    n: i32,
    of_try: bool,
    now: i64,
) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE jobs SET sittings = sittings + 1, moved_at = $2 WHERE id = $1",
        &[&job, &now],
    )
    .await?;
    if of_try {
        rows.execute(
            "UPDATE job_steps SET sittings = sittings + 1 WHERE job = $1 AND n = $2",
            &[&job, &n],
        )
        .await?;
    }
    Ok(())
}

/// Step `n`'s note so far, while it is not proven.
pub async fn noted(rows: &Rows<'_>, job: &str, n: i32, note: &str) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE job_steps SET note = $3 WHERE job = $1 AND n = $2",
        &[&job, &n, &note],
    )
    .await?;
    Ok(())
}

/// Step `n` is proven, with its note; the job is at the next step.
pub async fn proven(
    rows: &Rows<'_>,
    job: &str,
    n: i32,
    proof: &Proof,
    note: &str,
    now: i64,
) -> Result<(), Refusal> {
    let proof = serde_json::to_string(proof).unwrap_or_default();
    rows.execute(
        "UPDATE job_steps SET state = 'proven', proof = $3::text::jsonb, note = $4, why = '', \
         wait_run = NULL, wake_at = NULL WHERE job = $1 AND n = $2",
        &[&job, &n, &proof, &note],
    )
    .await?;
    rows.execute(
        "UPDATE jobs SET step = $2, moved_at = $3 WHERE id = $1",
        &[&job, &(n + 1), &now],
    )
    .await?;
    Ok(())
}

/// A try of step `n` did not count: `why`, and whether the step is
/// stuck now.
pub async fn failed(
    rows: &Rows<'_>,
    job: &str,
    n: i32,
    why: Why,
    stuck: bool,
    now: i64,
) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE job_steps SET tries = tries + 1, sittings = 0, why = $3, wait_run = NULL, \
         wake_at = NULL, state = CASE WHEN $4 THEN 'stuck' ELSE 'open' END \
         WHERE job = $1 AND n = $2",
        &[&job, &n, &why.as_str(), &stuck],
    )
    .await?;
    if stuck {
        rows.execute(
            "UPDATE jobs SET state = 'stuck', moved_at = $2 WHERE id = $1 AND state = 'running'",
            &[&job, &now],
        )
        .await?;
    }
    Ok(())
}

/// Step `n`'s run ended waiting for the person's yes (`Some`), or waits
/// no more.
pub async fn waits(rows: &Rows<'_>, job: &str, n: i32, run: Option<i64>) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE job_steps SET wait_run = $3 WHERE job = $1 AND n = $2",
        &[&job, &n, &run],
    )
    .await?;
    Ok(())
}

/// An ask or a wait step began at `now`; a wait wakes at `wake`.
pub async fn began(
    rows: &Rows<'_>,
    job: &str,
    n: i32,
    now: i64,
    wake: Option<i64>,
) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE job_steps SET began_at = $3, wake_at = $4 WHERE job = $1 AND n = $2",
        &[&job, &n, &now, &wake],
    )
    .await?;
    Ok(())
}

/// The person retries a stuck step: its tries start again.
pub async fn retry(rows: &Rows<'_>, job: &str, n: i32, now: i64) -> Result<bool, Refusal> {
    let moved = rows
        .execute(
            "UPDATE jobs SET state = 'running', moved_at = $2 WHERE id = $1 AND state = 'stuck'",
            &[&job, &now],
        )
        .await?;
    if moved == 0 {
        return Ok(false);
    }
    rows.execute(
        "UPDATE job_steps SET state = 'open', tries = 0, sittings = 0, wait_run = NULL, \
         wake_at = NULL, began_at = NULL WHERE job = $1 AND n = $2",
        &[&job, &n],
    )
    .await?;
    Ok(true)
}

/// The person skips a stuck step: the job goes on at the next.
pub async fn skip(rows: &Rows<'_>, job: &str, n: i32, now: i64) -> Result<bool, Refusal> {
    let moved = rows
        .execute(
            "UPDATE jobs SET state = 'running', step = $2, moved_at = $3 \
             WHERE id = $1 AND state = 'stuck'",
            &[&job, &(n + 1), &now],
        )
        .await?;
    if moved == 0 {
        return Ok(false);
    }
    rows.execute(
        "UPDATE job_steps SET state = 'skipped', wait_run = NULL, wake_at = NULL \
         WHERE job = $1 AND n = $2",
        &[&job, &n],
    )
    .await?;
    Ok(true)
}

/// The job ends: `done` or `stopped`, and why when it did not finish.
/// False when it had ended already.
pub async fn end(
    rows: &Rows<'_>,
    job: &str,
    state: &str,
    why: &str,
    now: i64,
) -> Result<bool, Refusal> {
    let ended = rows
        .execute(
            "UPDATE jobs SET state = $2, ended_why = $3, moved_at = $4, ended_at = $4 \
             WHERE id = $1 AND state IN ('running', 'stuck')",
            &[&job, &state, &why, &now],
        )
        .await?
        == 1;
    if ended {
        // Its skill's counts (FR-052): it ended with every step proven,
        // or it did not. No file is written.
        rows.execute(
            "UPDATE job_skill_counts c SET proven = c.proven + x.ok, \
             fails = CASE WHEN x.ok = 1 THEN 0 ELSE c.fails + 1 END \
             FROM (SELECT j.skill, CASE WHEN j.state = 'done' AND j.ended_why = '' \
             AND NOT EXISTS (SELECT 1 FROM job_steps s WHERE s.job = j.id \
             AND s.state <> 'proven') THEN 1 ELSE 0 END AS ok \
             FROM jobs j WHERE j.id = $1) x WHERE c.path_digest = x.skill",
            &[&job],
        )
        .await?;
    }
    Ok(ended)
}

/// Removes jobs that ended, or have been stuck untouched, before
/// `before` (FR-029). How many.
pub async fn sweep(rows: &Rows<'_>, before: i64) -> Result<u64, Refusal> {
    Ok(rows
        .execute(
            "DELETE FROM jobs WHERE (state IN ('done', 'stopped') AND ended_at < $1) \
             OR (state = 'stuck' AND moved_at < $1)",
            &[&before],
        )
        .await?)
}

// -- Rests: runs that used up their calls (FR-035) ------------------------------

/// A run that used up its calls with nothing handed over.
#[derive(Debug, Clone, PartialEq)]
pub struct Rest {
    pub id: String,
    pub agent: String,
    pub chat: Option<String>,
    pub run: i64,
    pub results: i32,
    /// `offered`, `due` (the person pressed Continue) or `done`.
    pub state: String,
}

const REST: &str = "id, agent, chat, run, results, state";

impl FromRow for Rest {
    fn from_row(r: &Row) -> Result<Self, data::Error> {
        Ok(Rest {
            id: data::col(r, "id")?,
            agent: data::agent_col(r, "agent")?,
            chat: data::col(r, "chat")?,
            run: data::col(r, "run")?,
            results: data::col(r, "results")?,
            state: data::col(r, "state")?,
        })
    }
}

pub async fn rested(
    rows: &Rows<'_>,
    id: &str,
    agent: &str,
    chat: Option<&str>,
    run: i64,
    results: i32,
    now: i64,
) -> Result<(), Refusal> {
    rows.execute(
        "INSERT INTO job_rests (id, agent, chat, run, results, made_at) \
         VALUES ($1, $2, $3, $4, $5, $6)",
        &[&id, &AgentRef(agent), &chat, &run, &results, &now],
    )
    .await?;
    Ok(())
}

pub async fn rest(rows: &Rows<'_>, id: &str) -> Result<Option<Rest>, Refusal> {
    Ok(rows
        .opt(
            &format!("SELECT {REST} FROM job_rests WHERE id = $1"),
            &[&id],
        )
        .await?)
}

/// The rests the person continued, oldest first.
pub async fn rests_due(rows: &Rows<'_>) -> Result<Vec<Rest>, Refusal> {
    Ok(rows
        .all(
            &format!("SELECT {REST} FROM job_rests WHERE state = 'due' ORDER BY made_at, id"),
            &[],
        )
        .await?)
}

/// Moves rest `id` from `from` to `to`; whether it was there.
pub async fn rest_moved(rows: &Rows<'_>, id: &str, from: &str, to: &str) -> Result<bool, Refusal> {
    Ok(rows
        .execute(
            "UPDATE job_rests SET state = $3 WHERE id = $1 AND state = $2",
            &[&id, &from, &to],
        )
        .await?
        == 1)
}

/// Removes the rests made before `before`.
pub async fn rests_swept(rows: &Rows<'_>, before: i64) -> Result<u64, Refusal> {
    Ok(rows
        .execute("DELETE FROM job_rests WHERE made_at < $1", &[&before])
        .await?)
}

/// A wait's next look is at `wake`; what the last one brought is its
/// note.
pub async fn looked(
    rows: &Rows<'_>,
    job: &str,
    n: i32,
    wake: i64,
    note: &str,
) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE job_steps SET wake_at = $3, note = $4 WHERE job = $1 AND n = $2",
        &[&job, &n, &wake, &note],
    )
    .await?;
    Ok(())
}

// -- Skills: what sesh counts of a plan the person saved (FR-046 to FR-053) ------

/// A skill's counts, by its path's digest.
#[derive(Debug, Clone, PartialEq)]
pub struct Counts {
    pub path_digest: String,
    /// The version the person last made or approved.
    pub approved: String,
    pub used: i32,
    pub proven: i32,
    /// How many jobs in a row did not end with every step proven.
    pub fails: i32,
    pub made_at: i64,
}

const COUNTS: &str = "path_digest, approved, used, proven, fails, made_at";

impl FromRow for Counts {
    fn from_row(r: &Row) -> Result<Self, data::Error> {
        Ok(Counts {
            path_digest: data::col(r, "path_digest")?,
            approved: data::col(r, "approved")?,
            used: data::col(r, "used")?,
            proven: data::col(r, "proven")?,
            fails: data::col(r, "fails")?,
            made_at: data::col(r, "made_at")?,
        })
    }
}

/// Every skill's counts of the owner's.
pub async fn counts(rows: &Rows<'_>) -> Result<Vec<Counts>, Refusal> {
    Ok(rows
        .all(&format!("SELECT {COUNTS} FROM job_skill_counts"), &[])
        .await?)
}

/// The counts of the skill whose path has digest `digest`.
pub async fn counts_of(rows: &Rows<'_>, digest: &str) -> Result<Option<Counts>, Refusal> {
    Ok(rows
        .opt(
            &format!("SELECT {COUNTS} FROM job_skill_counts WHERE path_digest = $1"),
            &[&digest],
        )
        .await?)
}

/// Job `job`'s plan was saved as the skill `digest` at `version`: its
/// counts begin, and the job is marked as its source. False when the
/// job was saved already.
pub async fn skill_saved(
    rows: &Rows<'_>,
    digest: &str,
    job: &str,
    version: &str,
    now: i64,
) -> Result<bool, Refusal> {
    let marked = rows
        .execute(
            "UPDATE jobs SET skill = $2 WHERE id = $1 AND skill IS NULL",
            &[&job, &digest],
        )
        .await?
        == 1;
    if marked {
        rows.execute(
            "INSERT INTO job_skill_counts (path_digest, approved, made_at) VALUES ($1, $2, $3) \
             ON CONFLICT (owner, path_digest) DO UPDATE SET approved = $2, used = 0, \
             proven = 0, fails = 0, made_at = $3",
            &[&digest, &version, &now],
        )
        .await?;
    }
    Ok(marked)
}

/// The skill `digest` is at `version` as the person made or approved
/// it; counts begin for one that had none.
pub async fn approved(
    rows: &Rows<'_>,
    digest: &str,
    version: &str,
    now: i64,
) -> Result<(), Refusal> {
    rows.execute(
        "INSERT INTO job_skill_counts (path_digest, approved, made_at) VALUES ($1, $2, $3) \
         ON CONFLICT (owner, path_digest) DO UPDATE SET approved = $2",
        &[&digest, &version, &now],
    )
    .await?;
    Ok(())
}

/// A job was started from the skill.
pub async fn skill_used(rows: &Rows<'_>, digest: &str) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE job_skill_counts SET used = used + 1 WHERE path_digest = $1",
        &[&digest],
    )
    .await?;
    Ok(())
}

/// The skill `digest` is gone: its counts with it. Its jobs keep its
/// digest.
pub async fn counts_removed(rows: &Rows<'_>, digest: &str) -> Result<(), Refusal> {
    rows.execute(
        "DELETE FROM job_skill_counts WHERE path_digest = $1",
        &[&digest],
    )
    .await?;
    Ok(())
}
