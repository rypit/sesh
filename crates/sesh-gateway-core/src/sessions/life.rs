//! A session's record (specs/126, ADR 0119): the one module that reads
//! and writes `sessions`, and the one that holds its words: whether a
//! session is `live` or `ended`, and why it ended
//! (`a_states_words_live_in_its_module`, `principles.rs`).
//!
//! - A row is one use of an agent's session by one run: whose it is,
//!   which feature's, the run and its chat. Started live, it ends once
//!   ([`end`], a compare-and-set: two endings make one) with what was
//!   kept: when, why, the site it was on, the address to start it again
//!   from and whether its last picture is kept. The picture itself is
//!   on the gateway's volume, named by the row's id (`core/sessions.rs`).
//! - The person can make an ended row live again ([`again`]): theirs
//!   from then on, with no run holding it. An agent's use is always a
//!   new row.
//! - The address is outside text kept for that one purpose: nothing
//!   here gives it to a card, an audit row or an agent.
//! - A row goes with its chat ([`of_chat`]) and with its run
//!   ([`of_gone_runs`]); each returns the ids whose pictures go too.

use crate::cx::{AgentId, Owner, RunId};
use crate::data::{self, AgentRef, Rows, col};

/// Why a session ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Its run ended, or other work took the page.
    Finished,
    /// The person pressed "Stop".
    Stopped,
    /// The person started it again and nobody watched it.
    Unwatched,
    /// The gateway started again while it was live.
    Restarted,
    /// Its screen had nothing open any more.
    Lost,
}

impl Why {
    pub fn as_str(self) -> &'static str {
        match self {
            Why::Finished => "finished",
            Why::Stopped => "stopped",
            Why::Unwatched => "unwatched",
            Why::Restarted => "restarted",
            Why::Lost => "lost",
        }
    }

    fn parse(s: &str) -> Option<Why> {
        [
            Why::Finished,
            Why::Stopped,
            Why::Unwatched,
            Why::Restarted,
            Why::Lost,
        ]
        .into_iter()
        .find(|w| w.as_str() == s)
    }
}

/// A session, as its row keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub id: String,
    pub owner: Owner,
    pub agent: AgentId,
    pub feature: String,
    pub run: RunId,
    pub chat: Option<String>,
    /// Whether it is live; ended otherwise.
    pub live: bool,
    pub why: Option<Why>,
    /// Live because the person started it again.
    pub persons: bool,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    /// The host it was on when it ended.
    pub site: Option<String>,
    /// Where to start it again from: outside text, for that alone.
    pub address: Option<String>,
    /// Whether its last picture is kept.
    pub picture: bool,
}

/// What is kept of a session as it ends.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Left {
    pub site: Option<String>,
    pub address: Option<String>,
    pub picture: bool,
}

const COLS: &str = "id, owner, agent, feature, run, chat, state, why, persons, started_at, \
                    ended_at, site, address, picture";

fn kept(r: &data::Row) -> Result<Kept, data::Error> {
    let state: String = col(r, "state")?;
    Ok(Kept {
        id: col(r, "id")?,
        owner: Owner(col(r, "owner")?),
        agent: AgentId(data::agent_col(r, "agent")?),
        feature: col(r, "feature")?,
        run: RunId(col(r, "run")?),
        chat: col(r, "chat")?,
        live: state == "live",
        why: col::<Option<String>>(r, "why")?
            .as_deref()
            .and_then(Why::parse),
        persons: col(r, "persons")?,
        started_at: col(r, "started_at")?,
        ended_at: col(r, "ended_at")?,
        site: col(r, "site")?,
        address: col(r, "address")?,
        picture: col(r, "picture")?,
    })
}

/// Starts a session: a live row, in its owner's transaction.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn start(
    rows: &Rows<'_>,
    id: &str,
    owner: &Owner,
    agent: &AgentId,
    feature: &str,
    run: RunId,
    chat: Option<&str>,
    now: i64,
) -> Result<(), data::Error> {
    rows.execute(
        "INSERT INTO sessions (id, owner, agent, feature, run, chat, state, started_at) \
         VALUES ($1, $2, $3, $4, $5, $6, 'live', $7)",
        &[
            &id,
            &owner.0,
            &AgentRef(&agent.0),
            &feature,
            &run.0,
            &chat,
            &now,
        ],
    )
    .await
    .map(|_| ())
}

/// The session `id`, if it is this transaction's owner's.
pub(crate) async fn get(rows: &Rows<'_>, id: &str) -> Result<Option<Kept>, data::Error> {
    rows.query_opt(
        &format!("SELECT {COLS} FROM sessions WHERE id = $1"),
        &[&id],
    )
    .await?
    .map(|r| kept(&r))
    .transpose()
}

/// Ends a live session, keeping `left` of it. Whether it moved: one
/// ending wins.
pub(crate) async fn end(
    rows: &Rows<'_>,
    id: &str,
    why: Why,
    now: i64,
    left: &Left,
) -> Result<bool, data::Error> {
    Ok(rows
        .execute(
            "UPDATE sessions SET state = 'ended', why = $2, ended_at = $3, site = $4, \
               address = $5, picture = $6, persons = false \
             WHERE id = $1 AND state = 'live'",
            &[
                &id,
                &why.as_str(),
                &now,
                &left.site,
                &left.address,
                &left.picture,
            ],
        )
        .await?
        == 1)
}

/// A row left live that nothing holds (its end could not be written):
/// ended as the gateway's start ends one, with what it kept before.
pub(crate) async fn lapse(rows: &Rows<'_>, id: &str, now: i64) -> Result<bool, data::Error> {
    Ok(rows
        .execute(
            "UPDATE sessions SET state = 'ended', why = 'restarted', ended_at = $2, \
               persons = false \
             WHERE id = $1 AND state = 'live'",
            &[&id, &now],
        )
        .await?
        == 1)
}

/// The person starts an ended session again: live, and theirs. Whether
/// it moved.
pub(crate) async fn again(rows: &Rows<'_>, id: &str) -> Result<bool, data::Error> {
    Ok(rows
        .execute(
            "UPDATE sessions SET state = 'live', why = NULL, ended_at = NULL, persons = true \
             WHERE id = $1 AND state = 'ended'",
            &[&id],
        )
        .await?
        == 1)
}

/// Whether the person stopped a session of `feature` that `run`
/// started, and hasn't started it again.
pub(crate) async fn stopped_in(
    rows: &Rows<'_>,
    feature: &str,
    run: RunId,
) -> Result<bool, data::Error> {
    Ok(rows
        .query_opt(
            "SELECT 1 AS one FROM sessions WHERE run = $1 AND feature = $2 \
               AND state = 'ended' AND why = 'stopped' LIMIT 1",
            &[&run.0, &feature],
        )
        .await?
        .is_some())
}

/// The gateway started again: every live row, across owners, ended as
/// restarted with nothing more kept. How many.
pub(crate) async fn recover(rows: &Rows<'_>, now: i64) -> Result<u64, data::Error> {
    rows.execute(
        "UPDATE sessions SET state = 'ended', why = 'restarted', ended_at = $1, \
           persons = false \
         WHERE state = 'live'",
        &[&now],
    )
    .await
}

/// Drops the owner's kept pictures past the newest `keep`: the ids whose
/// pictures go (their rows stay).
pub(crate) async fn pictures_over(rows: &Rows<'_>, keep: i64) -> Result<Vec<String>, data::Error> {
    rows.query(
        "UPDATE sessions SET picture = false WHERE id IN ( \
           SELECT id FROM sessions WHERE picture \
           ORDER BY ended_at DESC NULLS FIRST, id OFFSET $1) \
         RETURNING id",
        &[&keep],
    )
    .await?
    .iter()
    .map(|r| col(r, "id"))
    .collect()
}

/// Removes the sessions of the owner's chat `chat`: their ids.
pub(crate) async fn of_chat(rows: &Rows<'_>, chat: &str) -> Result<Vec<String>, data::Error> {
    rows.query(
        "DELETE FROM sessions WHERE chat = $1 RETURNING id",
        &[&chat],
    )
    .await?
    .iter()
    .map(|r| col(r, "id"))
    .collect()
}

/// Removes, across owners, the sessions whose run is gone: each one's
/// owner and id.
pub(crate) async fn of_gone_runs(rows: &Rows<'_>) -> Result<Vec<(String, String)>, data::Error> {
    rows.query(
        "DELETE FROM sessions s WHERE NOT EXISTS (SELECT 1 FROM runs r WHERE r.id = s.run) \
         RETURNING owner, id",
        &[],
    )
    .await?
    .iter()
    .map(|r| Ok((col(r, "owner")?, col(r, "id")?)))
    .collect()
}
