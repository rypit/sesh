//! What a source of runs may ask of the core about its own runs, through
//! its `Cx` (contract §6; ADR 0043 d7, d19): whether a run that ended
//! waiting still waits, cancelling its runs, and a note to the person.
//! Each works for the calling feature's own runs and its owner's rows
//! only, and none for an agent.
//!
//! - [`Cx::waiting`]: what a run that ended waiting on the person waits
//!   on now: still the person, answered (the core starts its follow-up,
//!   d19), or settled without one (declined, expired, given up), so the
//!   source may carry on by itself.
//! - [`Cx::cancel_runs`]: ends every queued or running run of one of the
//!   feature's schedules or jobs and withdraws the asks its runs wait on;
//!   nothing it was doing changes anything afterwards, and no run follows.
//! - [`Cx::tell`]: a note in the person's chat with an agent, in the
//!   feature's fixed words and with one of its cards, posted by the core
//!   as it posts a run's result, and a notification if asked. Nothing an
//!   agent wrote can be in it.

use super::source::Background;
use super::{End, RunState, SourceKind};
use crate::core::cx::{Actor, AgentId, CardRef, Cx, Refusal, RunId};
use crate::core::declare::Words;

/// What a run that ended waiting on the person waits on now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waits {
    /// Not a run of this feature's that ended waiting.
    No,
    /// The person hasn't answered yet.
    Pending,
    /// The person said yes or provided: the core starts the follow-up run.
    Answered,
    /// Declined, expired or given up: nothing follows it.
    Settled,
}

/// A note to the person (`Cx::tell`).
#[derive(Clone, Debug)]
pub struct Tell {
    /// Whose chat: one of the owner's agents.
    pub agent: AgentId,
    /// The stored chat to post in, if any; else the main chat with the
    /// agent. The core posts there only if Open WebUI says it is the
    /// owner's.
    pub chat: Option<String>,
    /// The feature's fixed words: the note's whole text.
    pub words: Words,
    /// One of the feature's cards, carried under the note.
    pub card: Option<CardRef>,
    /// Whether the person is notified once it is posted.
    pub notify: bool,
}

/// How a login a run waits on is named in its `waiting_on`.
pub(in crate::core) fn login_key(feature: &str, host: &str) -> String {
    format!("login:{feature}/{host}")
}

/// `waiting_on` for a login the person declined: nothing follows.
pub(in crate::core) const DECLINED: &str = "declined";

const NOT_FOR_AGENTS: Words = Words::new("Only the core does that.");

impl Cx<'_> {
    fn not_an_agent(&self) -> Result<(), Refusal> {
        match self.actor {
            Actor::Agent { .. } => Err(Refusal::Invalid(NOT_FOR_AGENTS)),
            _ => Ok(()),
        }
    }

    /// What run `run` of this feature's, which ended waiting on the
    /// person, waits on now.
    pub async fn waiting(&self, run: RunId) -> Result<Waits, Refusal> {
        self.not_an_agent()?;
        let Some(r) = super::get(&self.rows, run).await? else {
            return Ok(Waits::No);
        };
        let on = match (&r.state, r.feature.as_deref()) {
            (RunState::Ended(End::Waiting(on)), Some(f)) if f == self.feature().id => on.clone(),
            _ => return Ok(Waits::No),
        };
        if self
            .rows
            .query_opt("SELECT 1 FROM runs WHERE follows = $1", &[&run.0])
            .await?
            .is_some()
        {
            return Ok(Waits::Answered);
        }
        if on == DECLINED || on.is_empty() {
            return Ok(Waits::Settled);
        }
        if on.starts_with("login:") {
            // A login card lasts its grant's time; then nobody can answer.
            let left = r.ended_at.unwrap_or(0) + self.kernel().settings.login_card_secs;
            return Ok(if left > self.now {
                Waits::Pending
            } else {
                Waits::Settled
            });
        }
        let Some(ask) = crate::core::asks::get(&self.rows, &on).await? else {
            return Ok(Waits::Settled);
        };
        Ok(match ask.state.as_str() {
            "pending" if ask.expires_at > self.now => Waits::Pending,
            "running" | "done" => Waits::Answered,
            _ => Waits::Settled,
        })
    }

    /// Cancels every queued or running run of this feature's schedule or
    /// job `id`, and withdraws every ask its runs still wait on: nothing
    /// they did changes anything afterwards, and no run follows them. How
    /// many runs it ended. An agent's call may, only as the stored call of
    /// the person's yes (a schedule cancelled on the person's answer).
    pub async fn cancel_runs(&self, kind: Background, id: &str) -> Result<u64, Refusal> {
        if !self.on_yes() {
            self.not_an_agent()?;
        }
        let source_kind = match kind {
            Background::Schedule => SourceKind::Schedule,
            Background::Job => SourceKind::Job,
        };
        let (k, f) = (source_kind.as_str(), self.feature().id);
        let n = self
            .rows
            .execute(
                "UPDATE runs SET state = 'ended', end_state = 'cancelled', ended_at = $4, \
                 effects = '[]'::jsonb WHERE source_kind = $1 AND source = $2 AND feature = $3 \
                 AND state IN ('queued', 'running')",
                &[&k, &id, &f, &self.now],
            )
            .await?;
        let asks = self
            .rows
            .query(
                "SELECT a.id FROM asks a JOIN runs r ON r.id = a.run \
                 WHERE r.source_kind = $1 AND r.source = $2 AND r.feature = $3 \
                 AND a.state = 'pending'",
                &[&k, &id, &f],
            )
            .await?;
        for a in asks {
            let ask: String = a.get("id");
            crate::core::asks::close(
                &self.rows,
                &ask,
                "denied",
                Some("what it was for was cancelled"),
                self.now,
            )
            .await?;
        }
        Ok(n)
    }

    /// A note to the person, posted by the core into their chat with
    /// `t.agent` (contract §6's posting), with `t.card` under it. Never an
    /// agent's own: a person's, the operator's or the core's, or the
    /// stored call of the person's yes.
    pub async fn tell(&self, t: Tell) -> Result<(), Refusal> {
        // An agent's call may, only as the stored call of the person's
        // yes (a job the person started, said in their chat).
        if !self.on_yes() {
            self.not_an_agent()?;
        }
        if self.agent_shown(&t.agent.0).is_none() {
            return Err(Refusal::NotFound);
        }
        let f = self.feature();
        let card = match &t.card {
            Some(c) if f.cards.iter().any(|d| d.id == c.card) => {
                Some(crate::core::effects::card_key(c))
            }
            Some(_) => return Err(Refusal::Invalid(Words::new("No such card."))),
            None => None,
        };
        let chat = t.chat.filter(|c| !c.is_empty() && c.len() <= 64);
        self.rows
            .execute(
                "INSERT INTO notes (owner, agent, feature, chat, text, card, notify, made_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                &[
                    &self.owner.as_str(),
                    &t.agent,
                    &f.id,
                    &chat,
                    &t.words.text(),
                    &card,
                    &t.notify,
                    &self.now,
                ],
            )
            .await?;
        Ok(())
    }

    /// What every run of this feature's schedule or job `id` came to,
    /// from their record alone (a job's status line on its card and in
    /// its status): never from an agent's reply.
    pub async fn record_status(
        &self,
        kind: Background,
        id: &str,
    ) -> Result<super::Status, Refusal> {
        let source_kind = match kind {
            Background::Schedule => SourceKind::Schedule,
            Background::Job => SourceKind::Job,
        };
        let entries = self
            .rows
            .all::<super::Entry>(
                "SELECT e.run, e.at, e.feature, e.action, e.does, e.outcome, e.confirms, \
                 e.digest, e.summary, e.ask, e.made FROM run_entries e JOIN runs r ON r.id = e.run \
                 WHERE r.source_kind = $1 AND r.source = $2 AND r.feature = $3 ORDER BY e.id",
                &[&source_kind.as_str(), &id, &self.feature().id],
            )
            .await?;
        Ok(super::Status::of(&entries))
    }

    /// Whether the owner's results can reach them: they are linked to
    /// their chat account.
    pub fn owner_linked(&self) -> bool {
        self.kernel()
            .directory
            .user(self.owner.as_str())
            .is_some_and(|u| u.webui_id.is_some())
    }
}
