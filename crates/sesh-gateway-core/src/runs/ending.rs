//! Where a run ends (specs/114, ADR 0109 d7): the only statements that
//! set a run's state to ended, and the only place what a run read is
//! forgotten (specs/090 FR-003). Every ending comes through here, so a
//! run that is cancelled, or cut off by a restart, leaves nothing read
//! behind it either:
//!
//! - [`end`]: one run, by compare-and-set (finished, waiting, past its
//!   limit, made way, failed, cancelled);
//! - [`cancel_of`]: every queued or running run of one source, when its
//!   feature cancels it;
//! - [`cut_off`]: every run a restart, or a runtime that went away, cut
//!   off.
//!
//! What is forgotten is forgotten when the row is moved, before its
//! transaction commits: should the commit fail, the run goes on with
//! nothing read, which only stops more of its links.

use super::slot::Places;
use super::{BY_CHAT, End, RUN_COLS, Run, Why};
use crate::cx::RunId;
use crate::data::{Error, Rows, Scope};
use crate::kernel::Kernel;
use crate::links::Reads;

/// Ends a run in progress (or queued): a compare-and-set, so a run that
/// was cancelled meanwhile keeps its end. True if it moved.
pub(crate) async fn end(
    reads: &Reads,
    places: &Places,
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
    let moved = rows
        .query_opt(
            "UPDATE runs SET state = 'ended', end_state = $2, waiting_on = $3, why = $4, \
             ended_at = $5 WHERE id = $1 AND state IN ('queued', 'running') \
             RETURNING agent::text AS agent, started_by",
            &[&run.0, &end.as_str(), &waiting, &why.map(Why::as_str), &now],
        )
        .await?;
    let Some(moved) = moved else {
        return Ok(false);
    };
    reads.forget(run.0);
    // Whoever waits on this agent's runs is woken once this is stored
    // (specs/117 FR-020).
    let agent: String = moved.get("agent");
    let by: String = moved.get("started_by");
    places.ended(rows, &agent, by == BY_CHAT);
    Ok(true)
}

/// Cancels every queued or running run of `feature`'s source `source`:
/// nothing they did shows afterwards. The runs it ended.
pub(crate) async fn cancel_of(
    reads: &Reads,
    places: &Places,
    rows: &Rows<'_>,
    source: &str,
    feature: &str,
    now: i64,
) -> Result<Vec<RunId>, Error> {
    let ended = rows
        .query(
            "UPDATE runs SET state = 'ended', end_state = 'cancelled', ended_at = $3, \
             effects = '[]'::jsonb WHERE source = $1 AND feature = $2 \
             AND state IN ('queued', 'running') \
             RETURNING id, agent::text AS agent, started_by",
            &[&source, &feature, &now],
        )
        .await?;
    let mut out = vec![];
    for r in &ended {
        let run = RunId(r.get("id"));
        reads.forget(run.0);
        let (agent, by): (String, String) = (r.get("agent"), r.get("started_by"));
        places.ended(rows, &agent, by == BY_CHAT);
        out.push(run);
    }
    Ok(out)
}

/// Every run that was in progress and no longer can be ends failed, as
/// interrupted, and is never run again: all of them at start, or `only`
/// that run when its own task broke (its agent's other runs go on,
/// specs/117 FR-026). The runs cut off, for their sources.
pub(crate) async fn cut_off(kernel: &Kernel, only: Option<RunId>) -> Result<Vec<Run>, Error> {
    let only = only.map(|r| r.0);
    let now = kernel.now();
    let mut conn = kernel.pool.sweep().await?;
    let tx = conn.begin(Scope::all_owners()).await?;
    let cut: Vec<Run> = tx
        .rows()
        .all(
            &format!(
                "UPDATE runs SET state = 'ended', end_state = 'failed', why = 'interrupted', \
                 ended_at = $1 WHERE state = 'running' \
                 AND ($2::bigint IS NULL OR id = $2::bigint) RETURNING {RUN_COLS}"
            ),
            &[&now, &only],
        )
        .await?;
    for run in &cut {
        kernel.places.ended(&tx.rows(), &run.agent.0, run.is_chat());
    }
    tx.commit().await?;
    for run in &cut {
        kernel.reads.forget(run.id.0);
    }
    Ok(cut)
}

/// What the day's ledger is told of a background run that ended
/// (specs/119 FR-041; research R11): `None` for a quiet run, one that
/// told the person nothing and changed nothing. `called` is its source's
/// words and `name` what the source names it. `record` is the run's
/// (or its work's) record; each change in it is told once, with its last
/// outcome, in its action's own declared words. The reply is cut to one
/// line of at most 200 characters: outside text, as `name` is.
pub(crate) fn ledger(
    registry: &[&'static crate::declare::Feature],
    at: i64,
    (called, name): (crate::declare::Words, Option<String>),
    end: &End,
    told: bool,
    record: &[super::Entry],
    reply: &str,
) -> Option<crate::declare::RunEnded> {
    let changes = changes_of(registry, record);
    let changed = changes.iter().any(|c| c.outcome != NOT_MADE);
    if !told && !changed {
        return None;
    }
    let end = match end {
        End::Finished => "finished",
        End::Waiting(_) => "waiting for your answer",
        End::Limit => "cut short",
        End::MadeWay => "gave way",
        End::Failed => "failed",
        End::Cancelled => "cancelled",
    };
    Some(crate::declare::RunEnded {
        at,
        called,
        name,
        end,
        told,
        changes,
        summary: summary_of(reply),
    })
}

/// What the ledger is told of a stored call settled after the background
/// run that made it ended: the core's words, no name, no summary.
pub(crate) fn ledger_of_stored(
    registry: &[&'static crate::declare::Feature],
    at: i64,
    feature: &str,
    action: &str,
    outcome: &str,
) -> crate::declare::RunEnded {
    let entry = super::Entry {
        run: RunId(0),
        at,
        feature: feature.to_string(),
        action: action.to_string(),
        does: "change".into(),
        outcome: outcome.to_string(),
        confirms: false,
        digest: None,
        summary: None,
        ask: None,
        made: None,
    };
    crate::declare::RunEnded {
        at,
        called: crate::declare::Words::new("Your yes"),
        name: None,
        end: match outcome {
            "done" => "done",
            "unknown" => "unknown",
            _ => "not done",
        },
        told: false,
        changes: changes_of(registry, std::slice::from_ref(&entry)),
        summary: None,
    }
}

const NOT_MADE: &str = "not made";

/// Each change of `record` once, by its digest, with its last outcome.
fn changes_of(
    registry: &[&'static crate::declare::Feature],
    record: &[super::Entry],
) -> Vec<crate::declare::ChangeEnded> {
    let mut last: Vec<&super::Entry> = vec![];
    for e in record {
        if e.does != "change" || matches!(e.outcome.as_str(), "repeated" | "asked") {
            continue;
        }
        match last
            .iter_mut()
            .find(|c| c.digest.is_some() && c.digest == e.digest)
        {
            Some(slot) => *slot = e,
            None => last.push(e),
        }
    }
    last.into_iter()
        .filter_map(|e| {
            let f = registry.iter().find(|f| f.id == e.feature)?;
            let a = f.offers.actions.iter().find(|a| a.id == e.action)?;
            let crate::declare::Does::Change(c) = &a.does else {
                return None;
            };
            let outcome = match e.outcome.as_str() {
                "done" => "made",
                "unknown" => "unknown",
                _ => NOT_MADE,
            };
            Some(crate::declare::ChangeEnded {
                done: c.done.clone(),
                outcome,
            })
        })
        .collect()
}

/// A run's reply as the ledger keeps it: its first line, at most 200
/// characters, none when empty.
fn summary_of(reply: &str) -> Option<String> {
    let line = reply.lines().map(str::trim).find(|l| !l.is_empty())?;
    let cut: String = line.chars().take(200).collect();
    Some(cut)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cx::{AgentId, Owner};
    use crate::declare::Feature;
    use crate::links::Piece;
    use crate::runs::{NewRun, insert};
    use crate::testing::probe::PROBE;
    use crate::testing::world::{A1, World, world};

    static REG: &[&Feature] = &[&PROBE];
    const READ: &str = "https://read.example/a";

    fn ana() -> Owner {
        Owner("ana".into())
    }

    /// A background run of a1's in progress that read an address.
    async fn reading(w: &World) -> RunId {
        let now = w.kernel.now();
        let id = w
            .kernel
            .in_tx(&ana(), |rows| {
                Box::pin(async move {
                    insert(
                        &rows,
                        &NewRun {
                            owner: "ana",
                            agent: A1,
                            started_by: crate::runs::BY_SOURCE,
                            source: "s1",
                            feature: Some("probe"),
                            chat: None,
                            ask: None,
                            follows: None,
                            state: "running",
                            now,
                        },
                    )
                    .await
                })
            })
            .await
            .unwrap();
        w.kernel
            .reads
            .note(id.0, &format!("a tool's result: {READ}"));
        assert!(read(w, id), "a run in progress knows what it read");
        id
    }

    /// Whether `run` still counts the address as read.
    fn read(w: &World, run: RunId) -> bool {
        w.kernel.with_judge(run, |j| {
            crate::links::check(READ, j)
                .iter()
                .all(|p| matches!(p, Piece::Text(_)))
        })
    }

    #[tokio::test]
    async fn every_ending_forgets_what_the_run_read() {
        // specs/114 User Story 4, FR-009; specs/090 FR-003.
        let w = world(REG, |_| {}).await;
        let k = &w.kernel;
        w.db.admin(
            "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 0 WHERE id < 1000",
        )
        .await;
        // One run, each way it can end.
        for e in [
            End::Finished,
            End::Waiting("ask-1".into()),
            End::Limit,
            End::MadeWay,
            End::Failed,
            End::Cancelled,
        ] {
            let run = reading(&w).await;
            let (reads, places, now, e2) = (k.reads.clone(), k.places.clone(), k.now(), e.clone());
            let moved = k
                .in_tx(&ana(), |rows| {
                    Box::pin(async move { end(&reads, &places, &rows, run, &e2, None, now).await })
                })
                .await
                .unwrap();
            assert!(moved);
            assert!(!read(&w, run), "{e:?}");
        }
        // A chat's, through its own ending.
        let chat = k.start_chat(&AgentId(A1.into()), None).await.unwrap();
        k.reads.note(chat.run.0, READ);
        k.end_chat(&ana(), chat.run, false).await.unwrap();
        assert!(!read(&w, chat.run));
        // A run the person cancels.
        let run = reading(&w).await;
        assert!(k.cancel_run(&ana(), run).await.unwrap());
        assert!(!read(&w, run), "a cancelled run");
        // The runs of a source its feature cancels (`Cx::cancel_runs`
        // is this call, for the calling feature).
        let run = reading(&w).await;
        let (reads, places, now) = (k.reads.clone(), k.places.clone(), k.now());
        let ended = k
            .in_tx(&ana(), |rows| {
                Box::pin(async move { cancel_of(&reads, &places, &rows, "s1", "probe", now).await })
            })
            .await
            .unwrap();
        assert_eq!(ended, vec![run]);
        assert!(!read(&w, run), "a source's cancelled run");
        // A run a restart cut off.
        let run = reading(&w).await;
        let cut = k.recover_runs(None).await.unwrap();
        assert_eq!(cut.iter().map(|r| r.id).collect::<Vec<_>>(), vec![run]);
        assert!(!read(&w, run), "a run a restart cut off");
        // A run that had already ended keeps its end, and moves nothing.
        let (reads, places, now) = (k.reads.clone(), k.places.clone(), k.now());
        let moved = k
            .in_tx(&ana(), |rows| {
                Box::pin(async move {
                    end(&reads, &places, &rows, run, &End::Finished, None, now).await
                })
            })
            .await
            .unwrap();
        assert!(!moved);
    }
}
