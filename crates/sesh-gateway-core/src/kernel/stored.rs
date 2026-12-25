//! The one path a stored call runs through (specs/112, ADR 0107 d2).
//!
//! A stored call is a call an agent made that runs later, on the
//! person's yes: an approved ask's, a confirmed step's, a row of an
//! approved list. Each is rebuilt as the agent that made it and passes
//! the checks a direct call passes, again: what the person said yes to
//! may have changed since (threat model F29). A caller gives only what
//! is its own: the call, its note for the audit log, what the person
//! chose or confirmed, and which entry of the run it settles.

use super::*;
use crate::cx::Chosen;
use crate::mcp_out::Confirmed;

/// Which entry of the run that made the call a stored call settles.
pub(crate) enum Settles {
    /// The ask's own entry, waiting on it.
    Ask(String),
    /// A new entry: the call's own.
    New,
    /// None: a list's row, whose list has the one entry.
    Nothing,
}

/// A call an agent made, to run now.
pub(crate) struct Stored<'a> {
    pub owner: &'a str,
    pub agent: &'a str,
    pub run: i64,
    pub feature: &'a str,
    pub action: &'a str,
    pub args: Value,
    /// The id its audit rows carry: the ask's or the confirmation's.
    pub call: &'a str,
    /// What let it run, as the audit log says it: "approved …",
    /// "confirmed …".
    pub note: String,
    /// What the person chose with their yes; `Some` makes it the stored
    /// call of a yes for its handler ([`Cx::on_yes`]).
    pub chosen: Option<Chosen>,
    /// The person's answer to a service's own confirmation.
    pub confirmed: Option<Confirmed>,
    pub settles: Settles,
}

/// What came of a stored call.
pub(crate) struct Ran {
    pub ending: Ending,
    /// Its result, when it was done.
    pub result: Option<Value>,
    /// What it waits on, when it was answered and not done.
    pub waits: Option<Waits>,
    /// Whether its change confirms itself (a job's step is proven by it).
    pub confirms: bool,
}

impl Ran {
    fn not_run(ending: Ending) -> Ran {
        Ran {
            ending,
            result: None,
            waits: None,
            confirms: false,
        }
    }
}

impl Kernel {
    /// Runs stored call `s` as the agent that made it: the agent's owner
    /// must still be the call's, the action still offered to it and a
    /// change, the arguments must fit, and the change's own check must
    /// pass; then it runs as any change does, under the call's id. A
    /// refusal writes one audit row and settles the entry `refused`.
    pub(crate) async fn stored(&self, s: Stored<'_>) -> Ran {
        let agent = AgentId(s.agent.to_string());
        let actor = Actor::Agent {
            agent: agent.clone(),
            run: RunId(s.run),
        };
        let mut entry = Entry::new(who_of(&actor), Logged::Refused);
        entry.run = Some(s.run);
        entry.owner = Some(s.owner.to_string());
        entry.feature = Some(s.feature.to_string());
        entry.action = Some(s.action.to_string());
        entry.args = summarize(&s.args);
        entry.call = Some(s.call.to_string());
        // The run that made the call, whatever has become of it: for the
        // call's entry, and for what the check may read of it.
        let run = self
            .run_of(&Owner(s.owner.to_string()), &agent, RunId(s.run), true)
            .await
            .ok();
        let checked = async {
            let d = self.derive(&actor)?;
            // The agent's owner now must be the call's: it never runs
            // under another owner.
            if d.owner.0 != s.owner {
                return Err(stop_same(403, "the agent's owner changed"));
            }
            let (f, a) = self.find(&actor, &d, s.feature, s.action)?;
            let Does::Change(change) = &a.does else {
                return Err(stop_same(404, "no such action"));
            };
            check_args(a, &s.args)?;
            if let Some(check) = change.check {
                self.check(&actor, &d.owner, f, check, &s.args, run.as_ref())
                    .await?;
            }
            Ok((d.owner, f, a, change))
        }
        .await;
        let (owner, f, a, change) = match checked {
            Ok(c) => c,
            Err(why) => {
                // A refusal the checks already wrote down needs no row.
                if let Stop::Audit { reason, .. } = why {
                    entry.reason = Some(format!("{}, not run: {reason}", s.note));
                    self.audit.note(&entry).await;
                }
                if let Some(run) = &run {
                    self.refuse_entry(run, &s).await;
                }
                return Ran::not_run(Ending::Refused);
            }
        };
        // A call a background run made, settled after that run ended, is
        // told to the day's ledger (specs/119 FR-041).
        let ledger = run.as_ref().is_some_and(|r| {
            r.feature.is_some()
                && !matches!(r.state, runs::RunState::Running | runs::RunState::Queued)
        });
        let ledger = ledger.then(|| (owner.clone(), agent.clone(), f.id, a.id));
        let mut rec = run.and_then(|run| {
            let (ask, counts) = match &s.settles {
                Settles::Ask(id) => (Some(id.clone()), true),
                Settles::New => (None, change.counts),
                Settles::Nothing => return None,
            };
            Some(Rec {
                run,
                feature: f.id,
                action: a.id,
                change: counts,
                confirms: change.confirms && counts,
                // An ask's entry is settled by its ask, never by a digest.
                digest: (counts && ask.is_none()).then(|| runs::digest(f.id, a.id, &s.args)),
                ask,
                written: false,
                made: None,
            })
        });
        let ran = self
            .run(
                &actor,
                &owner,
                f,
                a,
                s.args,
                Some(s.call.to_string()),
                Some(s.note),
                &mut entry,
                rec.as_mut(),
                s.chosen,
                s.confirmed,
            )
            .await;
        let ending = match ran {
            Ok(mut o) => {
                let waits = o.effects.iter().find_map(|e| match e {
                    Effect::NeedGrant => Some(Waits::Connect),
                    Effect::Confirm(id) => Some(Waits::Confirm(id.clone())),
                    _ => None,
                });
                // Its effects go to the run that made the call if it is
                // still in progress; otherwise nobody is there.
                if let Some(r) = &rec {
                    self.deliver(&r.run, r.feature, &mut o).await;
                }
                return match waits {
                    // Answered, not done: the person is asked first.
                    Some(w) => Ran {
                        ending: Ending::Waiting,
                        result: None,
                        waits: Some(w),
                        confirms: change.confirms,
                    },
                    None => {
                        self.ledger_stored(ledger, Ending::Done).await;
                        Ran {
                            ending: Ending::Done,
                            result: Some(o.result),
                            waits: None,
                            confirms: change.confirms,
                        }
                    }
                };
            }
            // It acted but couldn't be recorded: never reported as done.
            Err(_) if entry.outcome == Logged::Allowed => Ending::Unknown,
            // It ran, reaches outside, and its commit failed (specs/102
            // FR-004).
            Err(_)
                if entry
                    .reason
                    .as_deref()
                    .is_some_and(|r| r.contains(UNKNOWN_REASON)) =>
            {
                Ending::Unknown
            }
            Err(_) if entry.outcome == Logged::Failed => Ending::Failed,
            Err(_) => Ending::Refused,
        };
        if let Some(r) = rec.as_mut()
            && !r.written
        {
            let _ = self.write_rec(r, ending.as_str(), false, None).await;
        }
        self.ledger_stored(ledger, ending).await;
        Ran::not_run(ending)
    }

    /// Tells the day's ledger how a stored call of a background run that
    /// has ended settled, when `of` says it is one.
    async fn ledger_stored(
        &self,
        of: Option<(Owner, AgentId, &'static str, &'static str)>,
        ending: Ending,
    ) {
        let Some((owner, agent, feature, action)) = of else {
            return;
        };
        let e = runs::ending::ledger_of_stored(
            self.registry,
            self.now(),
            feature,
            action,
            ending.as_str(),
        );
        self.run_ended(&owner, &agent, None, e).await;
    }

    /// A stored call that was not run: its entry in `run` says refused.
    async fn refuse_entry(&self, run: &Run, s: &Stored<'_>) {
        let now = self.now();
        let (owner, id) = (run.owner.0.clone(), run.id);
        let refused = Ending::Refused.as_str();
        let written = match &s.settles {
            Settles::Ask(ask) => {
                let ask = ask.clone();
                self.in_tx(&run.owner, |rows| {
                    Box::pin(async move {
                        runs::settle_ask(&rows, &ask, refused, false, None, None).await
                    })
                })
                .await
            }
            Settles::New => {
                let e = runs::Entry {
                    run: id,
                    at: now,
                    feature: s.feature.to_string(),
                    action: s.action.to_string(),
                    does: "change".into(),
                    outcome: refused.into(),
                    confirms: false,
                    digest: None,
                    summary: None,
                    ask: None,
                    made: None,
                };
                self.in_tx(&run.owner, |rows| {
                    Box::pin(async move { runs::add_entry(&rows, &owner, &e).await })
                })
                .await
            }
            Settles::Nothing => Ok(()),
        };
        if let Err(e) = written {
            tracing::warn!(run = id.0, error = %e, "a stored call's refusal could not be entered in its run");
        }
    }
}
