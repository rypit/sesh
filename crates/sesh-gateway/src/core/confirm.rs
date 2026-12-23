//! A service's own confirmation (specs/039 FR-010a to FR-010e;
//! ADR 0045 d9; constitution V): when a service asks the person to
//! confirm a tool call itself, the kernel keeps the call and the
//! service's opaque state here, shows the core's card
//! (`core/cards/confirm.rs`), and repeats the action with the person's
//! answer. The gateway never answers for the person.
//!
//! - Only an agent's call is kept: anyone else's is refused, since the
//!   card goes to the person in a chat with their agent.
//! - A row holds the call as it was made, the one tool the state is
//!   bound to, the service's message made plain, whether "always" was
//!   offered, and the state, erased the moment the person answers.
//! - The person answers in their signed-in chat: a press on the card
//!   only gives the words to send there (`core/answers.rs`, ADR 0077 d1).
//! - The answer is a compare-and-set: one wins. It is audited first, as
//!   the person's. Allowed, the same action runs again through the
//!   kernel as the agent that called, with the answer attached to that
//!   one tool call. For a change the answer is "allow once"; for a read
//!   it is "always allow this tool", where the service offers it, so a
//!   read doesn't ask each time. No other choice is ever sent.
//! - Not allowed, nothing is sent to the service: its question lapses.
//! - The agent is told only that the person allowed it or didn't, and
//!   whether it was done: never the message, never the state.
//! - A confirmation's status has this one module (ADR 0107 d1):
//!   [`Status`] and [`Repeat`] are closed sets whose words appear
//!   nowhere else, [`Confirmation::stands`] says where one stands at a
//!   time (still marked waiting past its time, it is expired), and
//!   [`answer`] and [`ended`] make its moves.

use super::asks::Ending;
use super::audit::{Entry, Outcome as Logged, Who};
use super::cx::{AgentId, Owner, Refusal, RunId};
use super::data::{self, Rows, col};
use super::declare::{Action, Does, Feature, Words};
use super::kernel::{Kernel, Refused, Settles, Stored};
use super::mcp_out::{Choice, Confirmed, Pending};
use crate::core::cards::model::words::Slot;
use serde_json::Value;

/// How long a confirmation waits: a service's own lasts seven days.
pub const WAIT_SECS: i64 = 6 * 24 * 3600;
/// How long an answered or lapsed one is kept.
const KEEP_SECS: i64 = 30 * 24 * 3600;

const TOO_MANY: Words =
    Words::new("Too many confirmations are waiting for the person; nothing was asked.");

/// A confirmation's status, as stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pending,
    Allowed,
    Denied,
    Expired,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Pending => "pending",
            Status::Allowed => "allowed",
            Status::Denied => "denied",
            Status::Expired => "expired",
        }
    }

    fn parse(word: &str) -> Option<Status> {
        [
            Status::Pending,
            Status::Allowed,
            Status::Denied,
            Status::Expired,
        ]
        .into_iter()
        .find(|s| s.as_str() == word)
    }
}

/// How the repeat of an allowed call ended, as stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    Done,
    Refused,
    Failed,
}

impl Repeat {
    pub fn as_str(self) -> &'static str {
        match self {
            Repeat::Done => "done",
            Repeat::Refused => "refused",
            Repeat::Failed => "failed",
        }
    }
}

/// Where a confirmation stands at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    /// The person can still answer.
    Waiting,
    /// Its time ran out unanswered, whether or not it is marked so yet.
    Expired,
    Allowed,
    Denied,
}

/// A stored confirmation.
#[derive(Clone, Debug)]
pub struct Confirmation {
    pub id: String,
    pub owner: String,
    pub agent: String,
    pub run: i64,
    pub feature: String,
    pub action: String,
    pub args: Value,
    /// The action is a read.
    pub reads: bool,
    pub tool: String,
    pub message: String,
    /// The service offered "always allow this tool".
    pub always: bool,
    /// The opaque state, until it is answered.
    pub state: Option<String>,
    pub status: Status,
    pub expires_at: i64,
}

impl Confirmation {
    /// Where this confirmation stands at `now`.
    pub fn stands(&self, now: i64) -> Stands {
        match self.status {
            Status::Pending if self.expires_at > now => Stands::Waiting,
            Status::Pending | Status::Expired => Stands::Expired,
            Status::Allowed => Stands::Allowed,
            Status::Denied => Stands::Denied,
        }
    }

    /// What an allow sends: for a read, always, where it is offered.
    pub fn choice(&self) -> Choice {
        if self.reads && self.always {
            Choice::AllowTool
        } else {
            Choice::AllowOnce
        }
    }
}

/// Keeps an agent's call that a service asks the person to confirm: its
/// id. Refused past the agent's limit of waiting ones.
#[allow(clippy::too_many_arguments)]
pub(in crate::core) async fn store(
    rows: &Rows<'_>,
    owner: &Owner,
    agent: &AgentId,
    run: RunId,
    f: &Feature,
    a: &Action,
    args: &Value,
    p: &Pending,
    now: i64,
    max: i64,
) -> Result<String, Refusal> {
    let waiting: i64 = col(
        &rows
            .query_one(
                "SELECT count(*) AS n FROM confirmations WHERE agent = $1 AND status = 'pending' \
                 AND expires_at > $2",
                &[agent, &now],
            )
            .await?,
        "n",
    )?;
    if waiting >= max {
        return Err(Refusal::Conflict(TOO_MANY));
    }
    let id = sesh_core::util::random_hex(16).map_err(|_| Refusal::Conflict(TOO_MANY))?;
    rows.execute(
        "INSERT INTO confirmations (id, owner, agent, run, feature, action, args, reads, tool, \
           message, always, state, status, created_at, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7::text::jsonb, $8, $9, $10, $11, $12, 'pending', $13, $14)",
        &[
            &id,
            &owner.0,
            agent,
            &run.0,
            &f.id,
            &a.id,
            &args.to_string(),
            &matches!(a.does, Does::Read),
            &p.tool,
            &p.message,
            &p.always,
            &p.state,
            &now,
            &(now + WAIT_SECS),
        ],
    )
    .await?;
    Ok(id)
}

/// The person's allowed answer to `agent`'s read `f.a` with exactly
/// `args`, if one waits: taken, so that it goes with one call only,
/// whether or not that call then succeeds.
pub(in crate::core) async fn take(
    rows: &Rows<'_>,
    agent: &AgentId,
    f: &Feature,
    a: &Action,
    args: &Value,
    now: i64,
) -> Result<Option<Confirmed>, data::Error> {
    let Some(r) = rows
        .query_opt(
            "WITH picked AS ( \
               SELECT id, state FROM confirmations WHERE agent = $1 AND feature = $2 \
                 AND action = $3 AND args = $4::text::jsonb AND reads AND status = 'allowed' \
                 AND outcome IS NULL AND state IS NOT NULL AND expires_at > $5 \
               ORDER BY answered_at DESC LIMIT 1 FOR UPDATE) \
             UPDATE confirmations c SET state = NULL, outcome = 'done' FROM picked \
             WHERE c.id = picked.id RETURNING c.tool, c.always, picked.state",
            &[agent, &f.id, &a.id, &args.to_string(), &now],
        )
        .await?
    else {
        return Ok(None);
    };
    let Some(state) = col::<Option<String>>(&r, "state")? else {
        return Ok(None);
    };
    Ok(Some(Confirmed {
        tool: col(&r, "tool")?,
        state,
        choice: if col(&r, "always")? {
            Choice::AllowTool
        } else {
            Choice::AllowOnce
        },
    }))
}

pub(in crate::core) async fn get(
    rows: &Rows<'_>,
    id: &str,
) -> Result<Option<Confirmation>, data::Error> {
    let Some(r) = rows
        .query_opt(
            "SELECT id, owner, agent, run, feature, action, args::text AS args, reads, tool, \
               message, always, state, status, expires_at FROM confirmations WHERE id = $1",
            &[&id],
        )
        .await?
    else {
        return Ok(None);
    };
    Ok(Some(Confirmation {
        id: col(&r, "id")?,
        owner: col(&r, "owner")?,
        agent: data::agent_col(&r, "agent")?,
        run: col(&r, "run")?,
        feature: col(&r, "feature")?,
        action: col(&r, "action")?,
        args: serde_json::from_str(&col::<String>(&r, "args")?).unwrap_or(Value::Null),
        reads: col(&r, "reads")?,
        tool: col(&r, "tool")?,
        message: col(&r, "message")?,
        always: col(&r, "always")?,
        state: col(&r, "state")?,
        status: data::word(&r, "status", Status::parse)?,
        expires_at: col(&r, "expires_at")?,
    }))
}

/// The person's answer: `pending` to allowed or denied, as a
/// compare-and-set; the service's state is kept only where a read's
/// allowed answer waits for the agent's next same call ([`take`]).
/// Whether it moved: one answer wins.
pub(in crate::core) async fn answer(
    rows: &Rows<'_>,
    id: &str,
    allow: bool,
    keeps_state: bool,
    now: i64,
) -> Result<bool, data::Error> {
    let to = if allow {
        Status::Allowed
    } else {
        Status::Denied
    };
    Ok(rows
        .execute(
            "UPDATE confirmations SET status = $2, answered_at = $3, \
               state = CASE WHEN $4 THEN state ELSE NULL END \
             WHERE id = $1 AND status = 'pending'",
            &[&id, &to.as_str(), &now, &keeps_state],
        )
        .await?
        == 1)
}

/// How the repeat of an allowed call ended.
pub(in crate::core) async fn ended(
    rows: &Rows<'_>,
    id: &str,
    how: Repeat,
) -> Result<(), data::Error> {
    rows.execute(
        "UPDATE confirmations SET outcome = $2 WHERE id = $1",
        &[&id, &how.as_str()],
    )
    .await?;
    Ok(())
}

/// Housekeeping, across owners: a waiting one past its time lapses and
/// loses its state; old ones go.
pub(in crate::core) async fn sweep(rows: &Rows<'_>, now: i64) -> Result<(), data::Error> {
    rows.execute(
        "UPDATE confirmations SET status = 'expired', state = NULL \
         WHERE status = 'pending' AND expires_at <= $1",
        &[&now],
    )
    .await?;
    // An allowed read nobody made again.
    rows.execute(
        "UPDATE confirmations SET state = NULL \
         WHERE state IS NOT NULL AND expires_at <= $1",
        &[&now],
    )
    .await?;
    rows.execute(
        "DELETE FROM confirmations WHERE expires_at < $1",
        &[&(now - KEEP_SECS)],
    )
    .await?;
    Ok(())
}

fn refused(status: u16, m: &str) -> Refused {
    Refused {
        status,
        message: m.into(),
    }
}

impl Kernel {
    /// `owner`'s confirmation `id`.
    pub(in crate::core) async fn confirmation(
        &self,
        owner: &Owner,
        id: &str,
    ) -> Result<Option<Confirmation>, data::Error> {
        let id = id.to_string();
        self.in_tx(owner, |rows| Box::pin(async move { get(&rows, &id).await }))
            .await
    }

    /// The person answers their confirmation `id`, from their signed-in
    /// chat ([`Kernel::answer_in_chat`]): what they are told.
    pub(in crate::core) async fn confirm_answer(
        &self,
        owner: &Owner,
        id: &str,
        allow: bool,
    ) -> Result<&'static str, Refused> {
        let down = |_| refused(503, "Confirmations are unavailable; nothing was done.");
        let Some(c) = self.confirmation(owner, id).await.map_err(down)? else {
            return Err(refused(404, "That is no longer there."));
        };
        let now = self.now();
        match c.stands(now) {
            Stands::Waiting => {}
            Stands::Expired => {
                let _ = self.confirm_sweep().await;
                return Err(refused(410, "This has expired."));
            }
            Stands::Allowed | Stands::Denied => {
                return Err(refused(409, crate::core::cards::USED));
            }
        }
        let mut e = Entry::new(Who::Person, Logged::Attempted);
        e.owner = Some(c.owner.clone());
        e.agent = Some(c.agent.clone());
        e.run = Some(c.run);
        e.feature = Some(c.feature.clone());
        e.action = Some(c.action.clone());
        e.call = Some(c.id.clone());
        e.reason = Some(format!(
            "confirmation {} {}",
            c.id,
            if allow { "allowed" } else { "not allowed" }
        ));
        // Only one answer wins, and it stands only if it is audited: the
        // compare-and-set is held open while its row is written.
        let mut conn = self.pool.conn().await.map_err(down)?;
        let scope = data::Scope::owner(owner.as_str()).map_err(down)?;
        let tx = conn.begin(scope).await.map_err(down)?;
        // A read's allowed answer waits, with its state, for the agent's
        // next same call ([`take`]).
        let moved = answer(&tx.rows(), &c.id, allow, allow && c.reads, now)
            .await
            .map_err(down)?;
        if !moved {
            return Err(refused(409, crate::core::cards::USED));
        }
        if self.audit.write(&e).await.is_err() {
            return Err(refused(
                503,
                "The audit log is unavailable; nothing was decided.",
            ));
        }
        tx.commit().await.map_err(down)?;
        drop(conn);
        let named = |template| {
            Words::fill(
                template,
                self.registry
                    .iter()
                    .find(|f| f.id == c.feature)
                    .and_then(|f| {
                        f.offers
                            .actions
                            .iter()
                            .find(|a| a.id == c.action)
                            .map(|a| (f, a))
                    })
                    .map(|(f, a)| {
                        vec![Slot::Words(Words::new(f.id)), Slot::Words(Words::new(a.id))]
                    })
                    .unwrap_or_default(),
            )
        };
        if !allow {
            self.sessions.say(
                &c.agent,
                named("Your owner didn't allow {}.{} at the service. Don't retry it or try another way."),
            );
            return Ok("Not allowed. Nothing was done.");
        }
        let Some(state) = c.state.clone() else {
            return Err(refused(410, "This has expired."));
        };
        if c.reads {
            // Nothing is read for the answer itself: what was read would
            // reach nobody. The agent's next same call carries it.
            self.sessions.say(
                &c.agent,
                named("Your owner allowed {}.{} at the service. Make the call again."),
            );
            return Ok("Allowed.");
        }
        let confirmed = Confirmed {
            tool: c.tool.clone(),
            state,
            choice: c.choice(),
        };
        // The same action again, as the agent that called, with the
        // person's answer for its one tool call. No gate: sesh's own ask,
        // if the action has one, was answered before the service was
        // ever called.
        let ran = self
            .stored(Stored {
                owner: &c.owner,
                agent: &c.agent,
                run: c.run,
                feature: &c.feature,
                action: &c.action,
                args: c.args.clone(),
                call: &c.id,
                note: format!("confirmed {}", c.id),
                chosen: None,
                confirmed: Some(confirmed),
                settles: Settles::New,
            })
            .await;
        // The table has no word for unknown or for "connect first": as
        // found (ADR 0107, left as found).
        let how = match ran.ending {
            Ending::Done | Ending::Waiting => Repeat::Done,
            Ending::Refused => Repeat::Refused,
            Ending::Failed | Ending::Unknown => Repeat::Failed,
        };
        let cid = c.id.clone();
        let _ = self
            .in_tx(owner, |rows| {
                Box::pin(async move { ended(&rows, &cid, how).await })
            })
            .await;
        let (told, said) = match how {
            Repeat::Done => (
                "Your owner confirmed {}.{} at the service, and it was done.",
                "Allowed, and done.",
            ),
            Repeat::Refused | Repeat::Failed => (
                "Your owner confirmed {}.{} at the service, but it could not be done.",
                "Allowed, but it could not be done.",
            ),
        };
        self.sessions.say(&c.agent, named(told));
        Ok(said)
    }

    /// Lapses confirmations past their time, across owners.
    pub async fn confirm_sweep(&self) -> Result<(), data::Error> {
        let mut conn = self.pool.sweep().await?;
        let tx = conn.begin(data::Scope::all_owners()).await?;
        sweep(&tx.rows(), self.now()).await?;
        tx.commit().await
    }
}

#[cfg(test)]
mod tests;
