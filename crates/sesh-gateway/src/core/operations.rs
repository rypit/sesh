//! The operation record (specs/105, ADR 0101): sesh knows what it did.
//!
//! - A change of a feature that reaches outside sesh ([`recorded`]) gets
//!   a record before its handler runs, committed on its own
//!   ([`start`]), so a restart or a failed commit can't erase that it was
//!   under way; once the handler has ended it is [`settle`]d done,
//!   failed or unknown.
//! - At start-up a record still started is unknown ([`recover`]); the
//!   agent that made it hears so once, in the core's words
//!   ([`take_unknown`]).
//! - An agent's call like one whose outcome is unknown is held
//!   ([`held`]) for `unknown_hold_secs`; the person and the operator are
//!   not.
//! - A record holds a digest of the call, never its content, and the
//!   provider's id of what it made, bounded ([`MADE_MAX`]).

use super::cx::{AgentId, Owner};
use super::data::{self, Error, Rows};
use super::declare::{Action, Does, Feature, Words};

/// The most characters of a provider's id kept.
pub const MADE_MAX: usize = 200;

/// What an agent is told of a call held while its outcome is unknown.
pub const HELD: Words = Words::new(
    "The same change was tried before and whether it was made is unknown. Check whether it was made (look at what it changed) before trying again; the person can make it if it wasn't.",
);

/// The audit's reason for a held call.
pub(in crate::core) const HELD_REASON: &str = "held: an earlier call's outcome unknown";

/// The words an agent hears of its change whose outcome a restart left
/// unknown: the feature, then the action.
pub(in crate::core) const UNKNOWN_OPERATION: &str =
    "Whether your {}.{} was made is unknown: it was cut off. Check before you try it again.";

/// Whether a change of `a` gets a record: a change of a feature that
/// reaches outside sesh (specs/102's test).
pub fn recorded(f: &Feature, a: &Action) -> bool {
    matches!(a.does, Does::Change(_)) && super::kernel::reaches_outside(f)
}

/// How a record ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settled {
    Done,
    Failed,
    Unknown,
}

impl Settled {
    fn as_str(self) -> &'static str {
        match self {
            Settled::Done => "done",
            Settled::Failed => "failed",
            Settled::Unknown => "unknown",
        }
    }
}

/// A record about to be started.
pub(in crate::core) struct Start<'a> {
    pub owner: &'a Owner,
    pub agent: Option<&'a AgentId>,
    pub run: Option<i64>,
    pub feature: &'a str,
    pub action: &'a str,
    pub digest: &'a str,
    pub now: i64,
}

/// Starts a record; its id.
pub(in crate::core) async fn start(rows: &Rows<'_>, s: &Start<'_>) -> Result<i64, Error> {
    let agent = s.agent.map(|a| a.0.clone());
    let r = rows
        .query_one(
            "INSERT INTO operations (owner, agent, run, feature, action, digest, state, started_at) \
             VALUES ($1, $2::text::uuid, $3, $4, $5, $6, 'started', $7) RETURNING id",
            &[
                &s.owner.as_str(),
                &agent,
                &s.run,
                &s.feature,
                &s.action,
                &s.digest,
                &s.now,
            ],
        )
        .await?;
    data::col(&r, "id")
}

/// Settles record `id`: how it ended, the provider's id if any, and
/// whether whoever made it was told.
pub(in crate::core) async fn settle(
    rows: &Rows<'_>,
    id: i64,
    how: Settled,
    made: Option<&str>,
    told: bool,
    now: i64,
) -> Result<(), Error> {
    let made = made.map(bounded);
    rows.execute(
        "UPDATE operations SET state = $2, made = $3, told = $4, ended_at = $5 \
         WHERE id = $1 AND state = 'started'",
        &[&id, &how.as_str(), &made, &told, &now],
    )
    .await?;
    Ok(())
}

/// At start-up: every record still started is unknown. How many.
pub(in crate::core) async fn recover(rows: &Rows<'_>, now: i64) -> Result<u64, Error> {
    rows.execute(
        "UPDATE operations SET state = 'unknown', ended_at = $1 WHERE state = 'started'",
        &[&now],
    )
    .await
}

/// Whether an unknown record of the same call, started at or after
/// `since`, holds an agent's call.
pub(in crate::core) async fn held(
    rows: &Rows<'_>,
    feature: &str,
    action: &str,
    digest: &str,
    since: i64,
) -> Result<bool, Error> {
    Ok(rows
        .query_opt(
            "SELECT 1 FROM operations WHERE state = 'unknown' AND feature = $1 \
             AND action = $2 AND digest = $3 AND started_at >= $4 LIMIT 1",
            &[&feature, &action, &digest, &since],
        )
        .await?
        .is_some())
}

/// `agent`'s unknown records nobody told it of, oldest first, marked
/// told: (feature, action).
pub(in crate::core) async fn take_unknown(
    rows: &Rows<'_>,
    agent: &AgentId,
) -> Result<Vec<(String, String)>, Error> {
    let found = rows
        .query(
            "UPDATE operations SET told = true WHERE state = 'unknown' AND NOT told \
             AND agent = $1::text::uuid RETURNING id, feature, action",
            &[&agent.0],
        )
        .await?;
    let mut out: Vec<(i64, String, String)> = vec![];
    for r in &found {
        out.push((
            data::col(r, "id")?,
            data::col(r, "feature")?,
            data::col(r, "action")?,
        ));
    }
    out.sort();
    Ok(out.into_iter().map(|(_, f, a)| (f, a)).collect())
}

/// Housekeeping: ended records older than `before` go. How many.
pub(in crate::core) async fn prune(rows: &Rows<'_>, before: i64) -> Result<u64, Error> {
    rows.execute(
        "DELETE FROM operations WHERE state <> 'started' AND started_at < $1",
        &[&before],
    )
    .await
}

/// A provider's id, kept to [`MADE_MAX`] characters with no control
/// characters.
pub fn bounded(made: &str) -> String {
    made.chars()
        .filter(|c| !c.is_control())
        .take(MADE_MAX)
        .collect()
}
