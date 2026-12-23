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
use crate::core::cx::RunId;
use crate::core::data::{Error, Rows, Scope};
use crate::core::kernel::Kernel;
use crate::core::links::Reads;

/// Ends a run in progress (or queued): a compare-and-set, so a run that
/// was cancelled meanwhile keeps its end. True if it moved.
pub(in crate::core) async fn end(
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
pub(in crate::core) async fn cancel_of(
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
/// interrupted, and is never run again: all of them at start (with
/// `background_only`, only those the scheduler started), or `agent`'s
/// when its runtime went away. The runs cut off, for their sources.
pub(in crate::core) async fn cut_off(
    kernel: &Kernel,
    background_only: bool,
    agent: Option<&str>,
) -> Result<Vec<Run>, Error> {
    let now = kernel.now();
    let mut conn = kernel.pool.sweep().await?;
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
    for run in &cut {
        kernel.places.ended(&tx.rows(), &run.agent.0, run.is_chat());
    }
    tx.commit().await?;
    for run in &cut {
        kernel.reads.forget(run.id.0);
    }
    Ok(cut)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cx::{AgentId, Owner};
    use crate::core::declare::Feature;
    use crate::core::links::Piece;
    use crate::core::runs::{NewRun, insert};
    use crate::core::testing::probe::PROBE;
    use crate::core::testing::world::{A1, World, world};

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
                            started_by: crate::core::runs::BY_SOURCE,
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
            crate::core::links::check(READ, j)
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
        let cut = k.recover_runs(true, None).await.unwrap();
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
