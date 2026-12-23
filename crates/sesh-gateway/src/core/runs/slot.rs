//! An agent's places (specs/117, ADR 0111): the one module that decides
//! which runs an agent is in.
//!
//! - **The stored runs are the only truth.** A place is given in a
//!   transaction that holds the agent's lock ([`lock_agent`]), reads the
//!   agent's runs in progress and writes the new run's row as running.
//!   Nothing else takes that lock, reads the runs to decide a start, or
//!   writes a run as running
//!   (`an_agents_place_in_a_run_is_decided_in_one_place`,
//!   `principles.rs`).
//! - **A chat** ([`Places::chat`]) has its agent to itself: it starts
//!   when the agent has no run in progress. While it waits, every
//!   background run of the agent gives way ([`Places::gives_way`]) and
//!   none is given a place. The test stack's chat and a test's own ask
//!   with no wait: refused at once by a background run, and asking
//!   nobody to give way.
//! - **A background run** ([`Places::start`], [`Places::start_queued`])
//!   gets a place when no chat waits or is in progress, the agent has
//!   fewer background runs in progress than the install's limit
//!   (`Settings::runs_at_once`), and none of them is for the same piece
//!   of work (the run's feature and source).
//! - **In memory, only who waits to be woken**: how many chats wait for
//!   each agent, and the wake-ups. An ending registers its wake-ups on
//!   the transaction that stores it ([`Places::ended`], called only by
//!   `ending.rs`), and they fire at its commit (`Rows::wake`), so a
//!   waiter that reads then sees the end. Each waiter also looks again
//!   every [`LOOK_AGAIN`], as a guard against a wake-up that never came.

use super::{BUSY, BY_CHAT, NewRun, RUN_COLS, Run, Started, get, insert};
use crate::core::cx::{AgentId, Owner, RunId};
use crate::core::data::{self, AgentRef, Error, Rows, Scope};
use crate::core::kernel::{Kernel, Refused};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{Notify, watch};

/// How often a wait looks again without having been woken: a guard, no
/// more often than every two seconds (specs/117 FR-023).
pub const LOOK_AGAIN: Duration = Duration::from_secs(2);

/// What waits on one agent's runs.
struct Waits {
    /// Fired when a run of the agent has ended and that is stored.
    freed: Arc<Notify>,
    /// How many chats wait to claim the agent.
    chats: watch::Sender<usize>,
}

/// One chat, counted as waiting until dropped.
struct Waiting(Arc<Waits>);

impl Waiting {
    fn new(waits: Arc<Waits>) -> Waiting {
        waits.chats.send_modify(|n| *n += 1);
        Waiting(waits)
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.0.chats.send_modify(|n| *n = n.saturating_sub(1));
    }
}

/// An agent's runs in progress, read under its lock.
struct Going {
    chats: i64,
    background: i64,
    /// One of them is for the piece of work asked about.
    same: bool,
}

/// What a pass may try for one agent.
pub(in crate::core) struct Room {
    /// How many more background runs it could be given: none while a
    /// chat waits or is in progress.
    pub free: usize,
    /// The pieces of work (a feature and its own id) it has a
    /// background run in progress for.
    pub at: std::collections::HashSet<(Option<String>, String)>,
}

/// Every agent's places.
pub struct Places {
    /// The most background runs one agent has in progress at once.
    limit: usize,
    look_again: Duration,
    agents: Mutex<HashMap<String, Arc<Waits>>>,
    /// Fired when any chat's run has ended and that is stored.
    chat_ended: Arc<Notify>,
}

/// Holds `agent`'s runs for this transaction: whoever starts a run for it
/// takes this first, then reads what is in progress.
async fn lock_agent(rows: &Rows<'_>, agent: &str) -> Result<(), Error> {
    rows.execute(
        "SELECT pg_advisory_xact_lock(hashtext($1)::bigint)",
        &[&agent],
    )
    .await
    .map(|_| ())
}

/// `agent`'s runs in progress, and whether one is for `work` (a
/// feature and its own id for what the run is about).
async fn going(
    rows: &Rows<'_>,
    agent: &str,
    work: Option<(Option<&str>, &str)>,
) -> Result<Going, Error> {
    let (feature, source) = work.unwrap_or((None, ""));
    let asked = work.is_some();
    let r = rows
        .query_one(
            "SELECT count(*) FILTER (WHERE started_by = 'chat') AS chats, \
             count(*) FILTER (WHERE started_by <> 'chat') AS background, \
             coalesce(bool_or($2 AND started_by <> 'chat' AND source = $4 \
               AND feature IS NOT DISTINCT FROM $3), false) AS same \
             FROM runs WHERE agent = $1 AND state = 'running'",
            &[&AgentRef(agent), &asked, &feature, &source],
        )
        .await?;
    Ok(Going {
        chats: data::col(&r, "chats")?,
        background: data::col(&r, "background")?,
        same: data::col(&r, "same")?,
    })
}

impl Places {
    pub fn new(limit: usize, look_again: Duration) -> Places {
        Places {
            limit,
            look_again,
            agents: Mutex::default(),
            chat_ended: Arc::new(Notify::new()),
        }
    }

    fn waits(&self, agent: &str) -> Arc<Waits> {
        let mut m = self.agents.lock().unwrap_or_else(|p| p.into_inner());
        m.entry(agent.to_string())
            .or_insert_with(|| {
                Arc::new(Waits {
                    freed: Arc::new(Notify::new()),
                    chats: watch::Sender::new(0),
                })
            })
            .clone()
    }

    /// Whether a chat waits to claim `agent`.
    fn chat_waits(&self, agent: &str) -> bool {
        *self.waits(agent).chats.borrow() > 0
    }

    /// `agent`'s wake-up: fired when one of its runs has ended.
    pub(in crate::core) fn freed(&self, agent: &AgentId) -> Arc<Notify> {
        self.waits(&agent.0).freed.clone()
    }

    /// Resolves while a chat waits for `agent`: at once if one already
    /// does. A background run races its turn against it.
    pub(in crate::core) fn gives_way(
        &self,
        agent: &AgentId,
    ) -> impl Future<Output = ()> + Send + 'static {
        let waits = self.waits(&agent.0);
        async move {
            let mut seen = waits.chats.subscribe();
            if seen.wait_for(|n| *n > 0).await.is_err() {
                // Nobody can wait any more: nothing to give way to.
                std::future::pending::<()>().await;
            }
        }
    }

    /// A run of `agent` ends in this transaction: at its commit the
    /// agent's waiters are woken, and the chats' when it was a chat's.
    /// Only `ending.rs` calls it.
    pub(in crate::core) fn ended(&self, rows: &Rows<'_>, agent: &str, chat: bool) {
        rows.wake(self.waits(agent).freed.clone());
        if chat {
            rows.wake(self.chat_ended.clone());
        }
    }

    /// Starts a chat's run for `agent`, in `chat` (`None` for a
    /// temporary chat). Refused for an agent that is gone or whose owner
    /// is.
    ///
    /// With a `wait` (a person's chat): it starts when the agent has no
    /// run in progress; meanwhile it counts as waiting, so the agent's
    /// background runs give way and none starts. Behind another chat it
    /// waits without a limit; once only background runs are in its way,
    /// at most `wait`, then [`BUSY`].
    ///
    /// With none (the test stack's chat, a test's own): one look. A
    /// background run in progress is [`BUSY`] at once and is asked
    /// nothing; another chat's run is not in its way.
    pub(in crate::core) async fn chat(
        &self,
        k: &Kernel,
        agent: &AgentId,
        chat: Option<&str>,
        wait: Option<Duration>,
    ) -> Result<Started, Refused> {
        let refused = |status: u16, m: &str| Refused {
            status,
            message: m.to_string(),
        };
        let a = k
            .directory
            .agent(&agent.0)
            .ok_or_else(|| refused(403, "agent no longer exists"))?;
        let u = k
            .directory
            .user(&a.owner)
            .ok_or_else(|| refused(403, "this agent's owner was removed"))?;
        let owner = Owner(u.name);
        let waits = self.waits(&agent.0);
        let _waiting = wait.map(|_| Waiting::new(waits.clone()));
        let alone = wait.is_some();
        // When only background runs were first found in its way.
        let mut since: Option<tokio::time::Instant> = None;
        loop {
            // Armed before the read, so an end stored between the read
            // and the wait still wakes it.
            let freed = waits.freed.notified();
            tokio::pin!(freed);
            freed.as_mut().enable();
            let now = k.now();
            let (o, ag, c) = (owner.0.clone(), agent.0.clone(), chat.map(str::to_string));
            let claimed = k
                .in_tx(&owner, |rows| {
                    Box::pin(async move {
                        lock_agent(&rows, &ag).await?;
                        let g = going(&rows, &ag, None).await?;
                        if g.background > 0 || (alone && g.chats > 0) {
                            return Ok(Err(g.chats > 0));
                        }
                        let id = insert(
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
                        .await?;
                        Ok(Ok(get(&rows, id).await?))
                    })
                })
                .await
                .map_err(|_| refused(503, "the database is unavailable; nothing was done"))?;
            let behind_a_chat = match claimed {
                Ok(Some(row)) => {
                    // What the agent is told first is taken where its
                    // turn begins (`turn::Turns::begin`), not here.
                    return Ok(Started {
                        run: row.id,
                        owner,
                        row,
                    });
                }
                Ok(None) => {
                    return Err(refused(
                        503,
                        "the database is unavailable; nothing was done",
                    ));
                }
                Err(behind_a_chat) => behind_a_chat,
            };
            let Some(wait) = wait else {
                return Err(refused(409, BUSY));
            };
            let mut look = self.look_again;
            if !behind_a_chat {
                let at = *since.get_or_insert_with(tokio::time::Instant::now);
                let left = wait.saturating_sub(at.elapsed());
                if left.is_zero() {
                    return Err(refused(409, BUSY));
                }
                look = look.min(left);
            }
            tokio::select! {
                () = &mut freed => {}
                () = tokio::time::sleep(look) => {}
            }
        }
    }

    /// Whether `agent` has a place for a background run of `feature`'s
    /// `source`, read under the agent's lock, which this transaction
    /// then holds to its end.
    async fn background(
        &self,
        rows: &Rows<'_>,
        agent: &str,
        feature: Option<&str>,
        source: &str,
    ) -> Result<bool, Error> {
        lock_agent(rows, agent).await?;
        if self.chat_waits(agent) {
            return Ok(false);
        }
        let g = going(rows, agent, Some((feature, source))).await?;
        Ok(g.chats == 0 && (g.background as usize) < self.limit && !g.same)
    }

    /// Starts a source's run, in progress, if its agent has a place for
    /// it: the new run, or `None` with nothing written.
    pub(in crate::core) async fn start(
        &self,
        rows: &Rows<'_>,
        new: &NewRun<'_>,
    ) -> Result<Option<RunId>, Error> {
        if !self
            .background(rows, new.agent, new.feature, new.source)
            .await?
        {
            return Ok(None);
        }
        let run = NewRun {
            state: "running",
            ..*new
        };
        insert(rows, &run).await.map(Some)
    }

    /// Moves the queued `run` to in progress if its agent has a place
    /// for it; false with nothing written (also when it is no longer
    /// queued).
    pub(in crate::core) async fn start_queued(
        &self,
        rows: &Rows<'_>,
        run: &Run,
        now: i64,
    ) -> Result<bool, Error> {
        if !self
            .background(rows, &run.agent.0, run.feature.as_deref(), &run.source)
            .await?
        {
            return Ok(false);
        }
        let moved = rows
            .execute(
                "UPDATE runs SET state = 'running', started_at = $2 \
                 WHERE id = $1 AND state = 'queued'",
                &[&run.id.0, &now],
            )
            .await?;
        Ok(moved == 1)
    }

    /// What a pass may try for `agent` now. A hint; the start decides.
    pub(in crate::core) async fn room(&self, k: &Kernel, owner: &Owner, agent: &AgentId) -> Room {
        let runs = self.in_progress(k, owner, agent).await;
        let background = runs.iter().filter(|r| !r.is_chat()).count();
        let free = if self.chat_waits(&agent.0) || background < runs.len() {
            0
        } else {
            self.limit.saturating_sub(background)
        };
        Room {
            free,
            at: runs
                .into_iter()
                .filter(|r| !r.is_chat())
                .map(|r| (r.feature, r.source))
                .collect(),
        }
    }

    /// How many more background runs `agent` could be given now: none
    /// while a chat waits or is in progress (a test's own look).
    #[cfg(test)]
    pub(in crate::core) async fn free(&self, k: &Kernel, owner: &Owner, agent: &AgentId) -> usize {
        self.room(k, owner, agent).await.free
    }

    /// `agent`'s runs in progress, newest first.
    pub(in crate::core) async fn in_progress(
        &self,
        k: &Kernel,
        owner: &Owner,
        agent: &AgentId,
    ) -> Vec<Run> {
        let a = agent.0.clone();
        k.in_tx(owner, |rows| {
            Box::pin(async move {
                rows.all(
                    &format!(
                        "SELECT {RUN_COLS} FROM runs WHERE agent = $1 AND state = 'running' \
                         ORDER BY id DESC"
                    ),
                    &[&AgentRef(&a)],
                )
                .await
            })
        })
        .await
        .unwrap_or_default()
    }

    /// Returns once no chat's run is in progress, for any owner (a
    /// background purpose's wait on the model channel): woken when a
    /// chat's run ends. If the runs can't be read it doesn't wait.
    pub(in crate::core) async fn chats_quiet(&self, k: &Kernel) {
        loop {
            let ended = self.chat_ended.notified();
            tokio::pin!(ended);
            ended.as_mut().enable();
            let busy = async {
                let mut c = k.pool.sweep().await.ok()?;
                let tx = c.begin(Scope::all_owners()).await.ok()?;
                let r = tx
                    .rows()
                    .query_one(
                        "SELECT EXISTS (SELECT 1 FROM runs WHERE started_by = 'chat' \
                         AND state = 'running') AS busy",
                        &[],
                    )
                    .await
                    .ok()?;
                Some(r.get::<_, bool>("busy"))
            }
            .await
            .unwrap_or(false);
            if !busy {
                return;
            }
            tokio::select! {
                () = &mut ended => {}
                () = tokio::time::sleep(self.look_again) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::declare::Feature;
    use crate::core::runs::{BY_ANSWER, BY_SOURCE, End, ending};
    use crate::core::testing::probe::PROBE;
    use crate::core::testing::world::{A1, A2, B1, START, World, world};
    use std::time::Instant;

    static REG: &[&Feature] = &[&PROBE];

    /// Far longer than any test waits: a start proves a wake-up.
    const NEVER: Duration = Duration::from_secs(600);

    fn ana() -> Owner {
        Owner("ana".into())
    }

    fn a1() -> AgentId {
        AgentId(A1.into())
    }

    /// A world with no run in progress, its places looking again only
    /// every `look`.
    async fn quiet(limit: usize, look: Duration) -> World {
        let w = world(REG, |s| {
            s.runs_at_once = limit;
            s.look_again = look;
        })
        .await;
        w.db.admin(
            "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 0 WHERE id < 1000",
        )
        .await;
        w
    }

    fn new_run<'a>(owner: &'a str, agent: &'a str, source: &'a str) -> NewRun<'a> {
        NewRun {
            owner,
            agent,
            started_by: BY_SOURCE,
            source,
            feature: Some("probe"),
            chat: None,
            ask: None,
            follows: None,
            state: "running",
            now: START,
        }
    }

    /// A background run of `owner`'s `agent` for `source`, through the
    /// places: the run, or none when it had no place.
    async fn background(w: &World, owner: &str, agent: &str, source: &str) -> Option<RunId> {
        let k = w.kernel.clone();
        let (o, a, s) = (owner.to_string(), agent.to_string(), source.to_string());
        w.kernel
            .in_tx(&Owner(owner.into()), |rows| {
                Box::pin(async move { k.places.start(&rows, &new_run(&o, &a, &s)).await })
            })
            .await
            .unwrap()
    }

    /// Ends `run` as the gateway does, through `ending.rs`.
    async fn end(w: &World, owner: &str, run: RunId) {
        let k = w.kernel.clone();
        let moved = w
            .kernel
            .in_tx(&Owner(owner.into()), |rows| {
                Box::pin(async move {
                    ending::end(
                        &k.reads,
                        &k.places,
                        &rows,
                        run,
                        &End::Finished,
                        None,
                        k.now(),
                    )
                    .await
                })
            })
            .await
            .unwrap();
        assert!(moved);
    }

    async fn state(w: &World, run: RunId) -> String {
        w.db.admin_rows(&format!("SELECT state FROM runs WHERE id = {}", run.0))
            .await[0]
            .get("state")
    }

    /// Resolves once a chat waits for `agent`.
    async fn waited_for(w: &World, agent: &AgentId) {
        tokio::time::timeout(Duration::from_secs(5), w.kernel.places.gives_way(agent))
            .await
            .expect("a chat came to wait");
    }

    #[tokio::test]
    async fn a_chat_with_no_wait_starts_on_an_idle_agent_and_is_refused_by_a_background_run() {
        // specs/117 contracts/slot.md, `wait: None`.
        let w = quiet(3, NEVER).await;
        let k = &w.kernel;
        let first = k.places.chat(k, &a1(), Some("c1"), None).await.unwrap();
        assert_eq!(first.owner, ana());
        assert!(first.row.is_chat() && first.row.running());
        // Another chat's run is not in its way, as before.
        let second = k.places.chat(k, &a1(), Some("c2"), None).await.unwrap();
        end(&w, "ana", first.run).await;
        end(&w, "ana", second.run).await;
        // A background run is, and it is asked nothing.
        let run = background(&w, "ana", A1, "s1").await.unwrap();
        let refused = k.places.chat(k, &a1(), None, None).await.unwrap_err();
        assert_eq!((refused.status, refused.message.as_str()), (409, BUSY));
        assert!(
            tokio::time::timeout(Duration::from_millis(100), k.places.gives_way(&a1()))
                .await
                .is_err(),
            "a chat with no wait asked a run to give way"
        );
        assert_eq!(state(&w, run).await, "running");
    }

    #[tokio::test]
    async fn a_chat_is_refused_for_an_agent_or_an_owner_that_is_gone() {
        let w = quiet(3, NEVER).await;
        let k = &w.kernel;
        let gone = AgentId("00000000-0000-4000-8000-00000000dead".into());
        for wait in [None, Some(Duration::from_secs(1))] {
            let r = k.places.chat(k, &gone, None, wait).await.unwrap_err();
            assert_eq!(
                (r.status, r.message.as_str()),
                (403, "agent no longer exists")
            );
        }
    }

    #[tokio::test]
    async fn a_waiting_chat_starts_when_the_run_in_its_way_ends_and_is_woken_for_it() {
        // FR-003, FR-020, US2 scenarios 2 and 4: the look interval is
        // ten minutes, so a start within the test's time was a wake-up.
        let w = quiet(3, NEVER).await;
        let k = w.kernel.clone();
        // Behind a background run.
        let run = background(&w, "ana", A1, "s1").await.unwrap();
        let chat = tokio::spawn({
            let k = k.clone();
            async move { k.places.chat(&k, &a1(), Some("c1"), Some(NEVER)).await }
        });
        waited_for(&w, &a1()).await;
        assert!(!chat.is_finished(), "the chat started beside a run");
        let asked = Instant::now();
        end(&w, "ana", run).await;
        let first = tokio::time::timeout(Duration::from_secs(5), chat)
            .await
            .expect("the chat was not woken")
            .unwrap()
            .unwrap();
        assert!(asked.elapsed() < Duration::from_secs(2));
        // Behind another chat: with a wait, one chat of an agent at a
        // time, and no limit on the wait (its wait is far shorter than
        // the first chat lasts here).
        let second = tokio::spawn({
            let k = k.clone();
            async move {
                k.places
                    .chat(&k, &a1(), Some("c2"), Some(Duration::from_millis(50)))
                    .await
            }
        });
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!second.is_finished(), "a second chat started or gave up");
        end(&w, "ana", first.run).await;
        let second = tokio::time::timeout(Duration::from_secs(5), second)
            .await
            .expect("the second chat was not woken")
            .unwrap()
            .unwrap();
        assert!(second.run.0 > first.run.0);
        // Nobody waits any more.
        end(&w, "ana", second.run).await;
        assert!(
            tokio::time::timeout(Duration::from_millis(100), k.places.gives_way(&a1()))
                .await
                .is_err(),
            "a started chat still counts as waiting"
        );
    }

    #[tokio::test]
    async fn a_chat_waits_for_a_background_run_only_as_long_as_its_wait() {
        // FR-006, US2 scenario 5: the run is left alone.
        let w = quiet(3, NEVER).await;
        let k = &w.kernel;
        let run = background(&w, "ana", A1, "s1").await.unwrap();
        let asked = Instant::now();
        let refused = k
            .places
            .chat(k, &a1(), None, Some(Duration::from_millis(300)))
            .await
            .unwrap_err();
        assert_eq!((refused.status, refused.message.as_str()), (409, BUSY));
        assert!(asked.elapsed() >= Duration::from_millis(300));
        assert!(asked.elapsed() < Duration::from_secs(3));
        assert_eq!(state(&w, run).await, "running");
        // It no longer counts as waiting: the agent's runs go on.
        assert!(
            tokio::time::timeout(Duration::from_millis(100), k.places.gives_way(&a1()))
                .await
                .is_err()
        );
        assert!(background(&w, "ana", A1, "s2").await.is_some());
    }

    #[tokio::test]
    async fn while_a_chat_waits_its_agents_runs_give_way_and_none_starts() {
        // FR-004, FR-005: also a run that asks after the chat began to
        // wait; and only that agent's.
        let w = quiet(3, NEVER).await;
        let k = w.kernel.clone();
        let run = background(&w, "ana", A1, "s1").await.unwrap();
        let other = background(&w, "ana", A2, "s1").await.unwrap();
        let early = k.places.gives_way(&a1());
        let chat = tokio::spawn({
            let k = k.clone();
            async move { k.places.chat(&k, &a1(), None, Some(NEVER)).await }
        });
        tokio::time::timeout(Duration::from_secs(5), early)
            .await
            .expect("a run in progress was not asked to give way");
        // One that asks now is told at once.
        tokio::time::timeout(Duration::from_millis(200), k.places.gives_way(&a1()))
            .await
            .expect("a run starting after the chat waited was not told");
        // No place for that agent; the same owner's other agent and
        // another owner's go on, and are asked nothing.
        assert!(background(&w, "ana", A1, "s2").await.is_none());
        assert_eq!(k.places.free(&k, &ana(), &a1()).await, 0);
        assert!(background(&w, "ana", A2, "s2").await.is_some());
        assert!(background(&w, "ben", B1, "s1").await.is_some());
        for agent in [A2, B1] {
            assert!(
                tokio::time::timeout(
                    Duration::from_millis(100),
                    k.places.gives_way(&AgentId(agent.into()))
                )
                .await
                .is_err(),
                "{agent} was asked to give way"
            );
        }
        end(&w, "ana", run).await;
        let started = tokio::time::timeout(Duration::from_secs(5), chat)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        // The chat has the agent: still no background run, and nobody
        // waits.
        assert!(background(&w, "ana", A1, "s3").await.is_none());
        assert_eq!(state(&w, other).await, "running");
        end(&w, "ana", started.run).await;
        assert!(background(&w, "ana", A1, "s3").await.is_some());
    }

    #[tokio::test]
    async fn a_chat_that_is_dropped_stops_counting_as_waiting() {
        // The person's app went away: spec.md, edge cases.
        let w = quiet(3, NEVER).await;
        let k = w.kernel.clone();
        let run = background(&w, "ana", A1, "s1").await.unwrap();
        let chat = tokio::spawn({
            let k = k.clone();
            async move { k.places.chat(&k, &a1(), None, Some(NEVER)).await }
        });
        waited_for(&w, &a1()).await;
        chat.abort();
        let _ = chat.await;
        assert!(
            tokio::time::timeout(Duration::from_millis(100), k.places.gives_way(&a1()))
                .await
                .is_err(),
            "a dropped chat still counts as waiting"
        );
        assert_eq!(state(&w, run).await, "running");
        assert!(background(&w, "ana", A1, "s2").await.is_some());
    }

    #[tokio::test]
    async fn a_background_run_gets_a_place_up_to_the_limit_and_once_a_piece_of_work() {
        // FR-007, FR-009, FR-011: three by default; one piece of work
        // has one run; a queued run and another agent's hold no place.
        let w = quiet(3, NEVER).await;
        let k = &w.kernel;
        assert_eq!(k.places.free(k, &ana(), &a1()).await, 3);
        let first = background(&w, "ana", A1, "s1").await.unwrap();
        assert!(
            background(&w, "ana", A1, "s1").await.is_none(),
            "a second run of one piece of work"
        );
        // Another agent's runs, and another owner's, are not counted:
        // the same id there is another piece of work.
        for (owner, agent) in [("ana", A2), ("ben", B1)] {
            for source in ["s1", "s2", "s3"] {
                assert!(
                    background(&w, owner, agent, source).await.is_some(),
                    "{agent} {source}"
                );
            }
        }
        // A queued run holds no place.
        w.db.admin(&format!(
            "INSERT INTO runs (owner, agent, started_by, source, feature, state, queued_at) \
             VALUES ('ana', '{A1}', 'answer', 'q1', 'probe', 'queued', {START})"
        ))
        .await;
        assert!(background(&w, "ana", A1, "s2").await.is_some());
        assert_eq!(k.places.free(k, &ana(), &a1()).await, 1);
        assert!(background(&w, "ana", A1, "s3").await.is_some());
        assert_eq!(k.places.free(k, &ana(), &a1()).await, 0);
        assert!(
            background(&w, "ana", A1, "s4").await.is_none(),
            "a fourth at the limit"
        );
        // One ends: its place, and its piece of work, are free again.
        end(&w, "ana", first).await;
        assert!(background(&w, "ana", A1, "s1").await.is_some());
        assert!(background(&w, "ana", A1, "s4").await.is_none());
    }

    #[tokio::test]
    async fn a_queued_run_is_moved_only_into_a_free_place() {
        // An answer's follow-up waits for a run of the same piece of
        // work, and for a place.
        let w = quiet(1, NEVER).await;
        let k = w.kernel.clone();
        w.db.admin(&format!(
            "INSERT INTO runs (owner, agent, started_by, source, feature, state, queued_at) \
             VALUES ('ana', '{A1}', '{BY_ANSWER}', 's1', 'probe', 'queued', {START})"
        ))
        .await;
        let id: i64 =
            w.db.admin_rows("SELECT id FROM runs WHERE state = 'queued'")
                .await[0]
                .get("id");
        let queued = k.run_by_id(&ana(), RunId(id)).await.unwrap().unwrap();
        let moved = |k: Arc<Kernel>, run: Run| async move {
            let k2 = k.clone();
            k.in_tx(&ana(), |rows| {
                Box::pin(async move { k2.places.start_queued(&rows, &run, START + 5).await })
            })
            .await
            .unwrap()
        };
        let going = background(&w, "ana", A1, "s2").await.unwrap();
        assert!(!moved(k.clone(), queued.clone()).await, "past the limit");
        assert_eq!(state(&w, RunId(id)).await, "queued");
        end(&w, "ana", going).await;
        assert!(moved(k.clone(), queued.clone()).await);
        assert_eq!(state(&w, RunId(id)).await, "running");
        // Moved once.
        assert!(!moved(k.clone(), queued).await);
    }

    #[tokio::test]
    async fn at_one_an_agent_has_one_background_run_and_a_lowered_limit_stops_none() {
        // FR-008; spec.md, edge cases (the limit lowered).
        let w = quiet(1, NEVER).await;
        let first = background(&w, "ana", A1, "s1").await.unwrap();
        assert!(background(&w, "ana", A1, "s2").await.is_none());
        // More in progress than the limit (as after it was lowered):
        // none is given, none is stopped.
        w.db.admin(&format!(
            "INSERT INTO runs (owner, agent, started_by, source, feature, state, queued_at, started_at) \
             VALUES ('ana', '{A1}', 'source', 's8', 'probe', 'running', {START}, {START}), \
                    ('ana', '{A1}', 'source', 's9', 'probe', 'running', {START}, {START})"
        ))
        .await;
        assert!(background(&w, "ana", A1, "s2").await.is_none());
        assert_eq!(w.kernel.places.free(&w.kernel, &ana(), &a1()).await, 0);
        assert_eq!(state(&w, first).await, "running");
        let running: i64 =
            w.db.admin_rows("SELECT count(*) AS n FROM runs WHERE state = 'running'")
                .await[0]
                .get("n");
        assert_eq!(running, 3);
    }

    #[tokio::test]
    async fn a_run_ended_with_no_wake_up_is_found_at_the_next_look() {
        // FR-023; spec.md, edge cases (a missed wake-up).
        let w = quiet(3, Duration::from_millis(200)).await;
        let k = w.kernel.clone();
        let run = background(&w, "ana", A1, "s1").await.unwrap();
        let chat = tokio::spawn({
            let k = k.clone();
            async move { k.places.chat(&k, &a1(), None, Some(NEVER)).await }
        });
        waited_for(&w, &a1()).await;
        // Behind the places' back: no wake-up is registered.
        w.db.admin(&format!(
            "UPDATE runs SET state = 'ended', end_state = 'failed', ended_at = 1 WHERE id = {}",
            run.0
        ))
        .await;
        tokio::time::timeout(Duration::from_secs(5), chat)
            .await
            .expect("the look never came")
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn background_model_work_waits_for_every_chat_and_is_woken_when_the_last_ends() {
        // FR-021: any owner's chat.
        let w = quiet(3, NEVER).await;
        let k = w.kernel.clone();
        tokio::time::timeout(Duration::from_secs(2), k.places.chats_quiet(&k))
            .await
            .expect("no chat is in progress");
        let ana_chat = k.places.chat(&k, &a1(), None, None).await.unwrap();
        let ben_chat = k
            .places
            .chat(&k, &AgentId(B1.into()), None, None)
            .await
            .unwrap();
        // A background run is no chat.
        background(&w, "ana", A2, "s1").await.unwrap();
        let quiet = tokio::spawn({
            let k = k.clone();
            async move { k.places.chats_quiet(&k).await }
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        end(&w, "ana", ana_chat.run).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!quiet.is_finished(), "ben's chat is still in progress");
        let asked = Instant::now();
        end(&w, "ben", ben_chat.run).await;
        tokio::time::timeout(Duration::from_secs(5), quiet)
            .await
            .expect("not woken when the last chat ended")
            .unwrap();
        assert!(asked.elapsed() < Duration::from_secs(2));
    }
}
