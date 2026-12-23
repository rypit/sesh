//! Runs (specs/037 contract §6; ADR 0043 d7, d19, d20): the one unit of
//! agent work. A run is one request to an agent, from start to end: whose
//! it is, what started it, what it called, how it ended.
//!
//! - The core starts every run: the relay a chat's (T012, through
//!   [`Kernel::start_chat`]), the scheduler the others ([`scheduler`]).
//!   An agent's call is accepted only in a run of that agent that is in
//!   progress.
//! - **The record** is the core's: the kernel writes one entry per call
//!   of an agent in a run, never in the audit log, a log or a
//!   notification. A chat's run is recorded without summaries.
//! - A run's end and its status line come from the record alone
//!   ([`status`]), never from the agent's reply.
//! - Posting a background run's result is the core's ([`post`]).

pub mod handed;
pub mod handle;
pub mod post;
pub mod scheduler;
pub mod source;
pub mod status;
#[cfg(test)]
mod tests;

use super::cx::{AgentId, Owner, RunId};
use super::data::{self, AgentRef, Error, FromRow, Row, Rows};
use serde_json::Value;

pub use handle::{Tell, Waits};
pub use source::{
    Called, Due, Ended, Look, Own, Posting, RunSource, Runs, Script, Sittings, Stands, Tools, Why,
};
pub use status::{Came, Status};

/// What started a run (contract §6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartedBy {
    /// The person's message; `None` for a temporary chat, which is a run
    /// but not a chat to post to.
    Chat { chat: Option<String> },
    /// A feature's source made it due: [`Run::feature`] says which, and
    /// [`Run::source`] is that feature's own id for what it is about.
    Source,
    /// A person's yes to an ask a run ended waiting on (d19).
    Answer { ask: String },
}

/// How a run ended: one of a closed set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    Finished,
    /// On this ask.
    Waiting(String),
    /// Past its time limit: cut short, not a failure.
    Limit,
    /// Stopped for a chat with its agent (specs/104 FR-001): not a
    /// failure, and nothing is posted for it.
    MadeWay,
    Failed,
    Cancelled,
}

impl End {
    pub fn as_str(&self) -> &'static str {
        match self {
            End::Finished => "finished",
            End::Waiting(_) => "waiting",
            End::Limit => "limit",
            End::MadeWay => "made_way",
            End::Failed => "failed",
            End::Cancelled => "cancelled",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunState {
    /// A follow-up run, waiting for its agent's slot.
    Queued,
    Running,
    Ended(End),
}

/// One run, as stored.
#[derive(Clone, Debug)]
pub struct Run {
    pub id: RunId,
    pub owner: Owner,
    pub agent: AgentId,
    pub started_by: StartedBy,
    /// The chat's id ('' for a temporary chat), or the feature's own id
    /// for what the run is about.
    pub source: String,
    /// The feature whose source made it due: the run's kind (specs/113,
    /// ADR 0108). None for a chat's run; an answer's run has what the
    /// run it follows had.
    pub feature: Option<String>,
    /// Where its result goes, or the chat it is in.
    pub chat: Option<String>,
    pub follows: Option<RunId>,
    pub state: RunState,
    pub why: Option<Why>,
    pub queued_at: i64,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
    pub post: bool,
    pub posted_at: Option<i64>,
}

impl Run {
    /// A chat's run: the person is in the chat.
    pub fn is_chat(&self) -> bool {
        matches!(self.started_by, StartedBy::Chat { .. })
    }

    pub fn running(&self) -> bool {
        self.state == RunState::Running
    }

    /// What the run is about, as its audit row says it: the feature that
    /// started it, or `chat`.
    pub fn about(&self) -> &str {
        self.feature.as_deref().unwrap_or(ABOUT_A_CHAT)
    }
}

/// What a run no feature started is about.
const ABOUT_A_CHAT: &str = "chat";

pub(in crate::core) const RUN_COLS: &str = "id, owner, agent, started_by, source, \
     feature, chat, ask, follows, state, end_state, waiting_on, why, queued_at, started_at, \
     ended_at, post, posted_at";

impl FromRow for Run {
    fn from_row(r: &Row) -> Result<Self, Error> {
        let started_by: String = data::col(r, "started_by")?;
        let source: String = data::col(r, "source")?;
        let chat: Option<String> = data::col(r, "chat")?;
        let ask: Option<String> = data::col(r, "ask")?;
        let state: String = data::col(r, "state")?;
        let end_state: Option<String> = data::col(r, "end_state")?;
        let waiting_on: Option<String> = data::col(r, "waiting_on")?;
        let why: Option<String> = data::col(r, "why")?;
        Ok(Run {
            id: RunId(data::col(r, "id")?),
            owner: Owner(data::col(r, "owner")?),
            agent: data::col(r, "agent")?,
            started_by: match started_by.as_str() {
                BY_SOURCE => StartedBy::Source,
                BY_ANSWER => StartedBy::Answer {
                    ask: ask.unwrap_or_default(),
                },
                _ => StartedBy::Chat { chat: chat.clone() },
            },
            source,
            feature: data::col(r, "feature")?,
            chat,
            follows: data::col::<Option<i64>>(r, "follows")?.map(RunId),
            state: match (state.as_str(), end_state.as_deref()) {
                ("queued", _) => RunState::Queued,
                ("running", _) => RunState::Running,
                (_, Some("waiting")) => {
                    RunState::Ended(End::Waiting(waiting_on.unwrap_or_default()))
                }
                (_, Some("limit")) => RunState::Ended(End::Limit),
                (_, Some("made_way")) => RunState::Ended(End::MadeWay),
                (_, Some("failed")) => RunState::Ended(End::Failed),
                (_, Some("cancelled")) => RunState::Ended(End::Cancelled),
                _ => RunState::Ended(End::Finished),
            },
            why: why.as_deref().and_then(Why::parse),
            queued_at: data::col(r, "queued_at")?,
            started_at: data::col(r, "started_at")?,
            ended_at: data::col(r, "ended_at")?,
            post: data::col(r, "post")?,
            posted_at: data::col(r, "posted_at")?,
        })
    }
}

/// `runs.started_by`: the person's message, a feature's source, or the
/// person's answer to an ask a run ended waiting on.
pub(in crate::core) const BY_CHAT: &str = "chat";
pub(in crate::core) const BY_SOURCE: &str = "source";
pub(in crate::core) const BY_ANSWER: &str = "answer";

/// A new run's row.
pub(in crate::core) struct NewRun<'a> {
    pub owner: &'a str,
    pub agent: &'a str,
    /// [`BY_CHAT`], [`BY_SOURCE`] or [`BY_ANSWER`].
    pub started_by: &'a str,
    pub source: &'a str,
    pub feature: Option<&'a str>,
    pub chat: Option<&'a str>,
    pub ask: Option<&'a str>,
    pub follows: Option<i64>,
    /// `queued` or `running`.
    pub state: &'a str,
    pub now: i64,
}

pub(in crate::core) async fn insert(rows: &Rows<'_>, n: &NewRun<'_>) -> Result<RunId, Error> {
    let started = (n.state == "running").then_some(n.now);
    let r = rows
        .query_one(
            "INSERT INTO runs (owner, agent, started_by, source, feature, chat, ask, \
             follows, state, queued_at, started_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) RETURNING id",
            &[
                &n.owner,
                &AgentRef(n.agent),
                &n.started_by,
                &n.source,
                &n.feature,
                &n.chat,
                &n.ask,
                &n.follows,
                &n.state,
                &n.now,
                &started,
            ],
        )
        .await?;
    Ok(RunId(data::col(&r, "id")?))
}

pub(in crate::core) async fn get(rows: &Rows<'_>, run: RunId) -> Result<Option<Run>, Error> {
    rows.opt(
        &format!("SELECT {RUN_COLS} FROM runs WHERE id = $1"),
        &[&run.0],
    )
    .await
}

/// Whether `agent` has a run in progress.
pub(in crate::core) async fn busy(rows: &Rows<'_>, agent: &str) -> Result<bool, Error> {
    Ok(rows
        .query_opt(
            "SELECT 1 FROM runs WHERE agent = $1 AND state = 'running' LIMIT 1",
            &[&AgentRef(agent)],
        )
        .await?
        .is_some())
}

/// Holds `agent`'s runs for this transaction: whoever starts a run for it
/// takes this first, then checks what is in progress.
pub(in crate::core) async fn lock_agent(rows: &Rows<'_>, agent: &str) -> Result<(), Error> {
    rows.execute(
        "SELECT pg_advisory_xact_lock(hashtext($1)::bigint)",
        &[&agent],
    )
    .await
    .map(|_| ())
}

/// Whether `agent` has a background run in progress.
pub(in crate::core) async fn busy_background(rows: &Rows<'_>, agent: &str) -> Result<bool, Error> {
    Ok(rows
        .query_opt(
            "SELECT 1 FROM runs WHERE agent = $1 AND state = 'running' AND started_by <> 'chat' LIMIT 1",
            &[&AgentRef(agent)],
        )
        .await?
        .is_some())
}

/// Ends a run in progress (or queued): a compare-and-set, so a run that
/// was cancelled meanwhile keeps its end. True if it moved.
pub(in crate::core) async fn end(
    rows: &Rows<'_>,
    run: RunId,
    end: &End,
    why: Option<Why>,
    now: i64,
) -> Result<bool, Error> {
    let waiting = match end {
        End::Waiting(a) => Some(a.as_str()),
        _ => None,
    };
    Ok(rows
        .execute(
            "UPDATE runs SET state = 'ended', end_state = $2, waiting_on = $3, why = $4, \
             ended_at = $5 WHERE id = $1 AND state IN ('queued', 'running')",
            &[&run.0, &end.as_str(), &waiting, &why.map(Why::as_str), &now],
        )
        .await?
        == 1)
}

// ---------------------------------------------------------------------------
// The record

/// One entry of a run's record: one call.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub run: RunId,
    pub at: i64,
    pub feature: String,
    pub action: String,
    /// `read` or `change`.
    pub does: String,
    /// done, refused, failed, asked, repeated, denied, expired, unknown.
    pub outcome: String,
    pub confirms: bool,
    /// A change's digest: its action and canonical arguments.
    pub digest: Option<String>,
    /// For the owner's activity, bounded; none in a chat's run.
    pub summary: Option<String>,
    /// The ask an `asked` entry waits on: its id only.
    pub ask: Option<String>,
    /// The provider's id of what the change made, bounded (specs/105).
    pub made: Option<String>,
}

impl FromRow for Entry {
    fn from_row(r: &Row) -> Result<Self, Error> {
        Ok(Entry {
            run: RunId(data::col(r, "run")?),
            at: data::col(r, "at")?,
            feature: data::col(r, "feature")?,
            action: data::col(r, "action")?,
            does: data::col(r, "does")?,
            outcome: data::col(r, "outcome")?,
            confirms: data::col(r, "confirms")?,
            digest: data::col(r, "digest")?,
            summary: data::col(r, "summary")?,
            ask: data::col(r, "ask")?,
            made: data::col(r, "made")?,
        })
    }
}

/// The most characters an entry's summary keeps.
pub const SUMMARY_MAX: usize = 500;

/// A summary as an entry keeps it: at most [`SUMMARY_MAX`] characters.
pub fn bounded(text: &str) -> String {
    text.chars().take(SUMMARY_MAX).collect()
}

/// A change's digest: its action and canonical arguments. The same call
/// from another run, or by another agent of the owner, has the same one.
pub fn digest(feature: &str, action: &str, args: &Value) -> String {
    super::asks::sha256_hex(&format!(
        "{feature}.{action}\n{}",
        super::asks::canonical(args)
    ))
}

const ENTRY_COLS: &str =
    "run, at, feature, action, does, outcome, confirms, digest, summary, ask, made";

pub(in crate::core) async fn add_entry(
    rows: &Rows<'_>,
    owner: &str,
    e: &Entry,
) -> Result<(), Error> {
    rows.execute(
        "INSERT INTO run_entries (owner, run, at, feature, action, does, outcome, confirms, \
         digest, summary, ask, made) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        &[
            &owner,
            &e.run.0,
            &e.at,
            &e.feature,
            &e.action,
            &e.does,
            &e.outcome,
            &e.confirms,
            &e.digest,
            &e.summary.as_deref().map(bounded),
            &e.ask,
            &e.made.as_deref().map(super::operations::bounded),
        ],
    )
    .await?;
    Ok(())
}

/// An ask's entry gets its outcome: what the stored call came to, or
/// that the person said no or never answered.
pub(in crate::core) async fn settle_ask(
    rows: &Rows<'_>,
    ask: &str,
    outcome: &str,
    confirms: bool,
    summary: Option<&str>,
    made: Option<&str>,
) -> Result<(), Error> {
    rows.execute(
        "UPDATE run_entries SET outcome = $2, confirms = $3, summary = $4, made = $5 \
         WHERE ask = $1 AND outcome = 'asked'",
        &[
            &ask,
            &outcome,
            &confirms,
            &summary.map(bounded),
            &made.map(super::operations::bounded),
        ],
    )
    .await?;
    Ok(())
}

/// The entries of one run, in order.
pub(in crate::core) async fn entries(rows: &Rows<'_>, run: RunId) -> Result<Vec<Entry>, Error> {
    rows.all(
        &format!("SELECT {ENTRY_COLS} FROM run_entries WHERE run = $1 ORDER BY id"),
        &[&run.0],
    )
    .await
}

/// The entries of every run `feature` started for its id `source`, up
/// to `before` (not included), in order.
pub(in crate::core) async fn entries_of(
    rows: &Rows<'_>,
    feature: &str,
    source: &str,
    before: Option<RunId>,
) -> Result<Vec<Entry>, Error> {
    rows.all(
        &format!(
            "SELECT {ENTRY_COLS} FROM run_entries WHERE run IN \
             (SELECT id FROM runs WHERE feature = $1 AND source = $2 \
              AND ($3::bigint IS NULL OR id < $3)) ORDER BY id"
        ),
        &[&feature, &source, &before.map(|r| r.0)],
    )
    .await
}

/// Whether an earlier sitting of the same work (`feature`'s id `work`),
/// or the run that work was taken over from, made this change and it
/// went through (contract §6, L-RUN-027; specs/093 FR-038).
pub(in crate::core) async fn already_made(
    rows: &Rows<'_>,
    feature: &str,
    work: &str,
    digest: &str,
    run: RunId,
) -> Result<bool, Error> {
    Ok(rows
        .query_opt(
            "SELECT 1 FROM run_entries e JOIN runs r ON r.id = e.run \
             WHERE ((r.feature = $4 AND r.source = $1) OR r.taken_by = $1) \
               AND e.digest = $2 AND e.outcome = 'done' AND e.run <> $3 LIMIT 1",
            &[&work, &digest, &run.0, &feature],
        )
        .await?
        .is_some()
        || super::lists::made(rows, work, digest).await?)
}

/// The newest ask of `run` still waiting for the person.
pub(in crate::core) async fn pending_ask(
    rows: &Rows<'_>,
    run: RunId,
) -> Result<Option<String>, Error> {
    Ok(rows
        .query_opt(
            "SELECT id FROM asks WHERE run = $1 AND state = 'pending' ORDER BY seq DESC LIMIT 1",
            &[&run.0],
        )
        .await?
        .map(|r| r.get::<_, String>("id")))
}

// ---------------------------------------------------------------------------
// Runs, in the kernel

use super::asks::Ask;
use super::data::Scope;
use super::declare::Words;
use super::kernel::{Kernel, Refused};

/// Why a chat's run can't start yet: the agent is doing a background run.
pub const BUSY: &str = "the agent is busy with a background run";

/// A run just started, and what the agent is to be told first.
#[derive(Debug)]
pub struct Started {
    pub run: RunId,
    pub owner: Owner,
    /// News since the agent last heard, already marked told: for the
    /// run's request, where the relay puts it (`effects::notices_block`).
    pub notices: Vec<Words>,
}

impl Kernel {
    /// Starts a chat's run for `agent`, in `chat` (`None` for a temporary
    /// chat): the relay's, once it has checked the person is the agent's
    /// owner. Refused for an agent that is gone or whose owner is.
    pub async fn start_chat(
        &self,
        agent: &AgentId,
        chat: Option<&str>,
    ) -> Result<Started, Refused> {
        let refused = |m: &str| Refused {
            status: 403,
            message: m.to_string(),
        };
        let a = self
            .directory
            .agent(&agent.0)
            .ok_or_else(|| refused("agent no longer exists"))?;
        let u = self
            .directory
            .user(&a.owner)
            .ok_or_else(|| refused("this agent's owner was removed"))?;
        let owner = Owner(u.name);
        let now = self.now();
        let (o, ag, c) = (owner.0.clone(), agent.0.clone(), chat.map(str::to_string));
        let run = self
            .in_tx(&owner, |rows| {
                Box::pin(async move {
                    // One run of an agent at a time: a chat waits for a
                    // background run to end (the relay asks again).
                    lock_agent(&rows, &ag).await?;
                    if busy_background(&rows, &ag).await? {
                        return Ok(None);
                    }
                    insert(
                        &rows,
                        &NewRun {
                            owner: &o,
                            agent: &ag,
                            started_by: BY_CHAT,
                            source: c.as_deref().unwrap_or(""),
                            feature: None,
                            chat: c.as_deref(),
                            ask: None,
                            follows: None,
                            state: "running",
                            now,
                        },
                    )
                    .await
                    .map(Some)
                })
            })
            .await
            .map_err(|_| Refused {
                status: 503,
                message: "the database is unavailable; nothing was done".into(),
            })?
            .ok_or_else(|| Refused {
                status: 409,
                message: BUSY.into(),
            })?;
        let notices = self.notices(&owner, agent).await;
        Ok(Started {
            run,
            owner,
            notices,
        })
    }

    /// Ends a chat's run when its reply has ended: waiting if one of its
    /// asks is still unanswered, failed if the reply failed. Its
    /// deliveries stay for the relay; nothing is posted.
    pub async fn end_chat(&self, owner: &Owner, run: RunId, failed: bool) -> Result<End, Error> {
        // What the run read goes with it (specs/090 FR-003).
        self.reads.forget(run.0);
        let now = self.now();
        self.in_tx(owner, |rows| {
            Box::pin(async move {
                let end = match (failed, pending_ask(&rows, run).await?) {
                    (true, _) => End::Failed,
                    (false, Some(ask)) => End::Waiting(ask),
                    (false, None) => End::Finished,
                };
                end_run(&rows, run, &end, None, now).await?;
                Ok(end)
            })
        })
        .await
    }

    /// Cancels one of `owner`'s runs, queued or in progress: it changes
    /// nothing afterwards (the kernel refuses its calls), its unanswered
    /// asks are withdrawn, and no run follows it. False if there was
    /// nothing to cancel.
    pub async fn cancel_run(&self, owner: &Owner, run: RunId) -> Result<bool, Error> {
        let now = self.now();
        let moved = self
            .in_tx(owner, |rows| {
                Box::pin(async move {
                    if !end_run(&rows, run, &End::Cancelled, None, now).await? {
                        return Ok(false);
                    }
                    let pending = rows
                        .query(
                            "SELECT id FROM asks WHERE run = $1 AND state = 'pending'",
                            &[&run.0],
                        )
                        .await?;
                    for p in pending {
                        let id: String = data::col(&p, "id")?;
                        super::asks::close(
                            &rows,
                            &id,
                            "denied",
                            Some("its run was cancelled"),
                            now,
                        )
                        .await?;
                    }
                    rows.execute(
                        "UPDATE runs SET effects = '[]'::jsonb WHERE id = $1",
                        &[&run.0],
                    )
                    .await?;
                    Ok(true)
                })
            })
            .await?;
        Ok(moved)
    }

    /// The run `agent` has in progress, which its calls belong to: the
    /// core keeps an agent to one run at a time (a chat's run waits for a
    /// background run to end, the scheduler starts none beside any run,
    /// and the relay forwards one chat of an agent at a time), so this is
    /// the one. The newest, should there be more.
    /// What `agent`'s background run waits on to make way for a chat.
    pub(in crate::core) fn way_for(&self, agent: &AgentId) -> std::sync::Arc<tokio::sync::Notify> {
        self.way
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entry(agent.0.clone())
            .or_default()
            .clone()
    }

    /// A chat with `agent` is waiting: its background run in progress, if
    /// any, makes way (specs/104 FR-001). Nothing is kept for a run that
    /// starts later.
    pub fn make_way(&self, agent: &AgentId) {
        self.way_for(agent).notify_waiters();
    }

    pub async fn run_in_progress(&self, agent: &AgentId) -> Option<Run> {
        let a = self.directory.agent(&agent.0)?;
        let owner = Owner(a.owner);
        let id = agent.0.clone();
        self.in_tx(&owner, |rows| {
            Box::pin(async move {
                rows.opt(
                    &format!(
                        "SELECT {RUN_COLS} FROM runs WHERE agent = $1 AND state = 'running' \
                         ORDER BY id DESC LIMIT 1"
                    ),
                    &[&AgentRef(&id)],
                )
                .await
            })
        })
        .await
        .ok()
        .flatten()
    }

    /// `run`, while it is `agent`'s and running: the run a call that
    /// names it belongs to (ADR 0078). An ended run, or another agent's,
    /// is none.
    pub async fn running_run(&self, agent: &AgentId, run: RunId) -> Option<Run> {
        let owner = Owner(self.directory.agent(&agent.0)?.owner);
        self.run_by_id(&owner, run)
            .await
            .ok()
            .flatten()
            .filter(|r| r.agent == *agent && r.running())
    }

    /// One of `owner`'s runs.
    pub async fn run_by_id(&self, owner: &Owner, run: RunId) -> Result<Option<Run>, Error> {
        self.in_tx(owner, |rows| Box::pin(async move { get(&rows, run).await }))
            .await
    }

    /// A run's record, for the owner's activity.
    pub async fn record(&self, owner: &Owner, run: RunId) -> Result<Vec<Entry>, Error> {
        self.in_tx(owner, |rows| {
            Box::pin(async move { entries(&rows, run).await })
        })
        .await
    }

    /// A run's status, from its record alone.
    pub async fn status(&self, owner: &Owner, run: RunId) -> Result<Status, Error> {
        Ok(Status::of(&self.record(owner, run).await?))
    }

    /// When the person says yes to an ask a run ended waiting on, one
    /// follow-up run is queued, begun by what began the first (d19): a
    /// chat's posts in that chat; a feature's is asked of its source,
    /// unless the feature declares `latest_only` and a later run for the
    /// same id has started since. A run still in progress sees the
    /// answer itself.
    pub(in crate::core) async fn follow_up(&self, owner: &Owner, ask: &Ask) {
        // A plan the person started is the job's from here: its steps
        // are the runs that follow (specs/093 FR-015).
        let takes = self.registry.iter().any(|f| {
            f.id == ask.feature && f.background.takes.is_some_and(|t| t.hands(&ask.action))
        });
        if takes {
            return;
        }
        self.follow(owner, RunId(ask.run), Some(ask.id.clone()))
            .await;
    }

    /// The person provided the login `feature`'s card asked for at `host`
    /// for `agent`: each of its runs that ended waiting on it gets its
    /// follow-up, as an answer's (d19). Declined, nothing follows them.
    pub(in crate::core) async fn login_answered(
        &self,
        owner: &Owner,
        agent: &str,
        feature: &str,
        host: &str,
        provided: bool,
    ) {
        let key = handle::login_key(feature, host);
        let a = agent.to_string();
        let waiting = self
            .in_tx(owner, |rows| {
                Box::pin(async move {
                    if !provided {
                        rows.execute(
                            "UPDATE runs SET waiting_on = $3 WHERE agent = $1 \
                             AND end_state = 'waiting' AND waiting_on = $2",
                            &[&AgentRef(&a), &key, &handle::DECLINED],
                        )
                        .await?;
                        return Ok(vec![]);
                    }
                    let found = rows
                        .query(
                            "SELECT id FROM runs WHERE agent = $1 AND end_state = 'waiting' \
                             AND waiting_on = $2 ORDER BY id",
                            &[&AgentRef(&a), &key],
                        )
                        .await?;
                    Ok(found.iter().map(|r| RunId(r.get("id"))).collect())
                })
            })
            .await
            .unwrap_or_default();
        for first in waiting {
            self.follow(owner, first, None).await;
        }
    }

    /// Queues the one follow-up run of `first`, which ended waiting.
    async fn follow(&self, owner: &Owner, first: RunId, ask_id: Option<String>) {
        let now = self.now();
        let registry = self.registry;
        let _ = self
            .in_tx(owner, |rows| {
                Box::pin(async move {
                    let Some(f) = get(&rows, first).await? else {
                        return Ok(());
                    };
                    if !matches!(f.state, RunState::Ended(End::Waiting(_))) {
                        return Ok(());
                    }
                    let latest_only = declared(registry, &f).is_some_and(|(_, r)| r.latest_only);
                    if latest_only && later_run(&rows, &f, None).await? {
                        return Ok(());
                    }
                    let r = insert(
                        &rows,
                        &NewRun {
                            owner: f.owner.as_str(),
                            agent: &f.agent.0,
                            started_by: BY_ANSWER,
                            source: &f.source,
                            feature: f.feature.as_deref(),
                            chat: f.chat.as_deref(),
                            ask: ask_id.as_deref(),
                            follows: Some(f.id.0),
                            state: "queued",
                            now,
                        },
                    )
                    .await;
                    match r {
                        // One follow-up a run: a second answer adds none.
                        Err(e) if e.is_unique_violation() => Ok(()),
                        Err(e) => Err(e),
                        Ok(_) => Ok(()),
                    }
                })
            })
            .await;
    }

    /// At start: every run a restart cut off ends failed, as interrupted,
    /// and is never run again (with `background_only`, only those the
    /// scheduler started). The runs cut off, for their sources.
    pub(in crate::core) async fn recover_runs(
        &self,
        background_only: bool,
        agent: Option<&str>,
    ) -> Result<Vec<Run>, Error> {
        let now = self.now();
        let mut conn = self.pool.sweep().await?;
        let tx = conn.begin(Scope::all_owners()).await?;
        let cut: Vec<Run> = tx
            .rows()
            .all(
                &format!(
                    "UPDATE runs SET state = 'ended', end_state = 'failed', why = 'interrupted', \
                     ended_at = $1 WHERE state = 'running' AND (NOT $2 OR started_by <> 'chat') \
                     AND ($3::text IS NULL OR agent::text = $3::text) RETURNING {RUN_COLS}"
                ),
                &[&now, &background_only, &agent],
            )
            .await?;
        tx.commit().await?;
        Ok(cut)
    }

    /// Housekeeping: deletes ended runs older than the setting, with their
    /// records; never one in progress or queued, nor one whose result is
    /// still waiting to be posted. How many.
    pub async fn prune_runs(&self) -> Result<u64, Error> {
        let before = self.now() - self.settings.runs_keep_days * 86_400;
        let mut conn = self.pool.sweep().await?;
        let tx = conn.begin(Scope::all_owners()).await?;
        let n = tx
            .rows()
            .execute(
                "DELETE FROM runs WHERE state = 'ended' AND ended_at < $1 \
                 AND (NOT post OR posted_at IS NOT NULL)",
                &[&before],
            )
            .await?;
        // A note posted that long ago is gone with them.
        tx.rows()
            .execute(
                "DELETE FROM notes WHERE posted_at IS NOT NULL AND posted_at < $1",
                &[&before],
            )
            .await?;
        // So are the records of what was made outside (specs/105 FR-008).
        super::operations::prune(&tx.rows(), before).await?;
        tx.commit().await?;
        Ok(n)
    }
}

/// `end` under another name, for the kernel's methods above.
use self::end as end_run;

/// What the feature that started `run` declares of its runs: none for a
/// chat's run, or once that feature is no longer registered (the run
/// then stands alone).
pub(in crate::core) fn declared(
    registry: &[&'static super::declare::Feature],
    run: &Run,
) -> Option<(&'static super::declare::Feature, &'static Runs)> {
    let id = run.feature.as_deref()?;
    let f = registry.iter().copied().find(|f| f.id == id)?;
    f.background.runs.map(|r| (f, r))
}

impl Kernel {
    /// [`declared`], over this kernel's registry.
    pub(in crate::core) fn runs_of(
        &self,
        run: &Run,
    ) -> Option<(&'static super::declare::Feature, &'static Runs)> {
        declared(self.registry, run)
    }

    /// The feature whose sitting `run` is, with what it declares of its
    /// sittings: none for a run that stands alone.
    pub(in crate::core) fn sittings_of(
        &self,
        run: &Run,
    ) -> Option<(&'static super::declare::Feature, Sittings)> {
        let (f, r) = self.runs_of(run)?;
        r.sittings.map(|s| (f, s))
    }
}

/// Whether a later run for the same id of the same feature as `first`
/// has started (other than `except`).
pub(in crate::core) async fn later_run(
    rows: &Rows<'_>,
    first: &Run,
    except: Option<RunId>,
) -> Result<bool, Error> {
    Ok(rows
        .query_opt(
            "SELECT 1 FROM runs WHERE feature IS NOT DISTINCT FROM $1 AND source = $2 AND id > $3 \
             AND ($4::bigint IS NULL OR id <> $4) AND state <> 'queued' LIMIT 1",
            &[
                &first.feature,
                &first.source,
                &first.id.0,
                &except.map(|r| r.0),
            ],
        )
        .await?
        .is_some())
}
