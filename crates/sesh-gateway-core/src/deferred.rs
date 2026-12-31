//! Deferred work, housekeeping and the supervisor (specs/037 contract
//! §10, §12; ADR 0043 d18).
//!
//! - An action adds an item with `cx.later.add(kind, id)`: a row in the
//!   core's `deferred` table, in the action's own transaction, holding the
//!   feature, the kind, the id and the owner, never content. An action
//!   that rolls back leaves no row.
//! - The core runs each item's handler after commit ([`Kernel::run_deferred`]),
//!   in a transaction of its own bound to that owner, as `Actor::Core`;
//!   at most `at_most` of a kind at once; a failure is retried later, each
//!   wait twice the last, and an item that failed too often is marked
//!   stuck rather than tried forever.
//! - A feature's housekeeping hook is called on its timer, once per
//!   owner ([`Kernel::housekeep`]).
//! - One [`Supervisor`] starts every background job, restarts one that
//!   ends or panics, and reports each job's state and anything stuck
//!   ([`Supervisor::report`]), which an admin route will serve to
//!   `sesh doctor`.

use super::cx::{Actor, Lost, Open, Owner, Refusal};
use super::data::{self, Error, Rows, Scope};
use super::declare::{Deferred as Kind, Feature, Words};
use super::kernel::Kernel;
use futures_util::FutureExt;
use futures_util::future::{BoxFuture, join_all};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

// ---------------------------------------------------------------------------
// Adding work

/// What a handler adds deferred work with: in its own transaction, for
/// its own feature's declared kinds, for its owner.
pub struct Later<'a> {
    rows: Rows<'a>,
    feature: &'static Feature,
    now: i64,
    added: Arc<AtomicBool>,
}

/// The longest item id, and the only characters it may hold: an id, never
/// content.
pub const ITEM_MAX: usize = 128;

/// Whether `id` can name a deferred item.
pub fn item_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= ITEM_MAX
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-'))
}

impl<'a> Later<'a> {
    pub(crate) fn new(
        rows: Rows<'a>,
        feature: &'static Feature,
        now: i64,
        added: Arc<AtomicBool>,
    ) -> Later<'a> {
        Later {
            rows,
            feature,
            now,
            added,
        }
    }

    /// Adds item `id` of `kind`, to run after this action commits. The
    /// same item already waiting is not added twice.
    pub async fn add(&self, kind: &str, id: &str) -> Result<(), Refusal> {
        if !self
            .feature
            .background
            .deferred
            .iter()
            .any(|k| k.kind == kind)
        {
            return Err(Refusal::Invalid(Words::new(
                "No such kind of deferred work.",
            )));
        }
        if !item_id(id) {
            return Err(Refusal::Invalid(Words::new(
                "A deferred item is named by an id, not by content.",
            )));
        }
        let Some(owner) = self.rows.owner() else {
            return Err(Refusal::NotFound);
        };
        self.rows
            .execute(
                // Added again while it runs: its tries go back to 0, which
                // `run_item` reads as "due again" when the run ends, so
                // what was added meanwhile isn't left behind.
                "INSERT INTO deferred (owner, feature, kind, item, added_at, next_at, state) \
                 VALUES ($1, $2, $3, $4, $5, $5, 'waiting') \
                 ON CONFLICT (owner, feature, kind, item) DO UPDATE \
                 SET tries = 0, next_at = LEAST(deferred.next_at, EXCLUDED.next_at), \
                 state = CASE WHEN deferred.state = 'running' THEN 'running' ELSE 'waiting' END",
                &[&owner, &self.feature.id, &kind, &id, &self.now],
            )
            .await?;
        self.added.store(true, Ordering::SeqCst);
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Running it

/// What one pass of the deferred runner did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ran {
    pub done: usize,
    pub retried: usize,
    pub stuck: usize,
}

struct Claimed {
    id: i64,
    owner: String,
    item: String,
    tries: i32,
}

impl Kernel {
    /// Runs every deferred item that is due, kind by kind, at most
    /// `at_most` of a kind at once, until none is due.
    pub async fn run_deferred(&self) -> Ran {
        let each = self
            .deferred_kinds()
            .into_iter()
            .map(|(f, k)| self.run_kind(f, k));
        join_all(each)
            .await
            .into_iter()
            .fold(Ran::default(), |a, b| Ran {
                done: a.done + b.done,
                retried: a.retried + b.retried,
                stuck: a.stuck + b.stuck,
            })
    }

    /// The deferred runner (contract §10): each kind runs on its own, so
    /// a kind whose items take long (the index's embedding waiting on a
    /// model) holds back no other kind's work. An idle kind starts again
    /// when work is added or every `every`; a busy one that was woken
    /// starts again when it ends.
    pub async fn run_deferred_apart(self: Arc<Self>, every: Duration) {
        let kinds = self.deferred_kinds();
        let mut going = tokio::task::JoinSet::new();
        let (mut busy, mut again) = (vec![false; kinds.len()], vec![false; kinds.len()]);
        let start = |i: usize, going: &mut tokio::task::JoinSet<usize>, me: &Arc<Self>| {
            let (f, k) = kinds[i];
            let me = me.clone();
            // A kind that breaks still says which it was, so it alone
            // starts again.
            going.spawn(async move {
                let _ = std::panic::AssertUnwindSafe(me.run_kind(f, k))
                    .catch_unwind()
                    .await;
                i
            });
        };
        loop {
            for (i, b) in busy.iter_mut().enumerate() {
                if !*b {
                    *b = true;
                    start(i, &mut going, &self);
                }
            }
            loop {
                tokio::select! {
                    () = self.deferred_wait(every) => {
                        again.iter_mut().zip(&busy).for_each(|(a, b)| *a |= *b);
                        break;
                    }
                    Some(Ok(i)) = going.join_next() => {
                        if std::mem::take(&mut again[i]) {
                            start(i, &mut going, &self);
                        } else {
                            busy[i] = false;
                        }
                    }
                }
            }
        }
    }

    /// The features' kinds of deferred work, and the core's own (the
    /// index's embedding).
    fn deferred_kinds(&self) -> Vec<(&'static Feature, &'static Kind)> {
        self.registry
            .iter()
            .copied()
            .chain(std::iter::once(&super::index::WORK))
            .flat_map(|f| f.background.deferred.iter().map(move |k| (f, k)))
            .collect()
    }

    async fn run_kind(&self, f: &'static Feature, k: &'static Kind) -> Ran {
        let mut ran = Ran::default();
        loop {
            let claimed = match self.claim(f, k).await {
                Ok(c) if !c.is_empty() => c,
                _ => return ran,
            };
            for r in join_all(claimed.into_iter().map(|c| self.run_item(f, k, c))).await {
                match r {
                    Some(true) => ran.done += 1,
                    Some(false) => ran.retried += 1,
                    None => ran.stuck += 1,
                }
            }
        }
    }

    /// Marks up to `at_most` (less those already running) due items of a
    /// kind as running, across owners: the core's read, never a feature's.
    async fn claim(&self, f: &Feature, k: &Kind) -> Result<Vec<Claimed>, Error> {
        let now = self.now();
        let mut conn = self.pool.sweep().await?;
        let tx = conn.begin(Scope::all_owners()).await?;
        let rows = tx.rows();
        // One claim of a kind at a time: two that counted the running at
        // once would each fill the room, and run more than `at_most`.
        rows.execute(
            "SELECT pg_advisory_xact_lock(hashtext('sesh.deferred'), hashtext($1 || '/' || $2))",
            &[&f.id, &k.kind],
        )
        .await?;
        // An item running past its lease was cut off (its handler died,
        // or the write after it failed): it is due again (FR-005).
        rows.execute(
            "UPDATE deferred SET state = 'waiting' WHERE feature = $1 AND kind = $2 \
             AND state = 'running' AND claimed_at < $3",
            &[&f.id, &k.kind, &(now - self.settings.deferred_lease_secs)],
        )
        .await?;
        let running: i64 = rows
            .query_one(
                "SELECT count(*) AS n FROM deferred WHERE feature = $1 AND kind = $2 AND state = 'running'",
                &[&f.id, &k.kind],
            )
            .await?
            .get("n");
        let room = i64::from(k.at_most.max(1)) - running;
        if room <= 0 {
            return Ok(vec![]);
        }
        // The ids are picked once, in a CTE: a subquery under `IN` may be
        // scanned again while the rows it found change, and claim more
        // than `room` (seen once each row's update ran a trigger).
        let found = rows
            .query(
                "WITH picked AS MATERIALIZED ( \
                   SELECT id FROM deferred WHERE feature = $1 AND kind = $2 AND state = 'waiting' \
                   AND next_at <= $3 ORDER BY next_at, id LIMIT $4 FOR UPDATE SKIP LOCKED) \
                 UPDATE deferred SET state = 'running', tries = tries + 1, claimed_at = $3 \
                 WHERE id IN (SELECT id FROM picked) \
                 RETURNING id, owner, item, tries",
                &[&f.id, &k.kind, &now, &room],
            )
            .await?;
        tx.commit().await?;
        found
            .iter()
            .map(|r| {
                Ok(Claimed {
                    id: data::col(r, "id")?,
                    owner: data::col(r, "owner")?,
                    item: data::col(r, "item")?,
                    tries: data::col(r, "tries")?,
                })
            })
            .collect()
    }

    /// One item: its handler in a transaction bound to its owner, the row
    /// gone with the work. `Some(true)` done, `Some(false)` to be tried
    /// again, `None` stuck.
    async fn run_item(&self, f: &'static Feature, k: &'static Kind, c: Claimed) -> Option<bool> {
        let owner = Owner(c.owner.clone());
        let done = async {
            // Nobody to do it for: the person was removed.
            if self.directory.user(&c.owner).is_none() {
                return Ok::<bool, Error>(false);
            }
            let actor = Actor::Core {
                owner: owner.clone(),
            };
            // No longer than its lease: past it, the item is due again,
            // and it would run twice (FR-005).
            let lease = Duration::from_secs(self.settings.deferred_lease_secs.max(1) as u64);
            let (item, id, tries) = (c.item.clone(), c.id, c.tries);
            let ran = self
                .with_cx(Open::kept(f, &owner, &actor), move |cx| {
                    Box::pin(async move {
                        tokio::time::timeout(lease, (k.handler)(cx, item))
                            .await
                            .unwrap_or_else(|_| {
                                Err(Refusal::Unavailable(Words::new(
                                    "The deferred work ran past its lease.",
                                )))
                            })?;
                        // Gone with the work, unless it was added again
                        // meanwhile.
                        let gone = cx
                            .rows
                            .execute(
                                "DELETE FROM deferred WHERE id = $1 AND tries = $2",
                                &[&id, &tries],
                            )
                            .await?;
                        if gone == 0 {
                            cx.rows
                                .execute(
                                    "UPDATE deferred SET state = 'waiting' WHERE id = $1",
                                    &[&id],
                                )
                                .await?;
                        }
                        Ok(gone)
                    })
                })
                .await;
            match ran {
                Ok(gone) => {
                    // Added again while it ran: due at once.
                    if gone == 0 {
                        self.deferred_added.notify_one();
                    }
                    Ok(true)
                }
                Err(Lost::Code(_)) => Ok(false),
                Err(Lost::Open(e) | Lost::Commit(e)) => Err(e),
            }
        }
        .await
        .unwrap_or(false);
        if done {
            return Some(true);
        }
        if self.directory.user(&c.owner).is_none() {
            let _ = self.forget_item(c.id).await;
            return Some(false);
        }
        let stuck = c.tries >= self.settings.deferred_tries;
        let wait = self
            .settings
            .deferred_backoff_secs
            .saturating_mul(1 << (c.tries - 1).clamp(0, 16))
            .min(86_400);
        let next = self.now() + wait;
        let _ = async {
            let mut conn = self.pool.conn().await?;
            let tx = conn.begin(Scope::owner(&c.owner)?).await?;
            tx.rows()
                .execute(
                    "UPDATE deferred SET state = $2, next_at = $3 WHERE id = $1",
                    &[&c.id, &if stuck { "stuck" } else { "waiting" }, &next],
                )
                .await?;
            tx.commit().await
        }
        .await;
        if stuck { None } else { Some(false) }
    }

    async fn forget_item(&self, id: i64) -> Result<(), Error> {
        let mut conn = self.pool.sweep().await?;
        let tx = conn.begin(Scope::all_owners()).await?;
        tx.rows()
            .execute("DELETE FROM deferred WHERE id = $1", &[&id])
            .await?;
        tx.commit().await
    }

    /// At start: items a restart cut off are due again (a handler is run
    /// again from the start; it must be safe to). How many.
    pub async fn recover_deferred(&self) -> Result<u64, Error> {
        let mut conn = self.pool.sweep().await?;
        let tx = conn.begin(Scope::all_owners()).await?;
        let n = tx
            .rows()
            .execute(
                "UPDATE deferred SET state = 'waiting' WHERE state = 'running'",
                &[],
            )
            .await?;
        tx.commit().await?;
        Ok(n)
    }

    /// Waits until an action adds deferred work, or `at_most` passes.
    pub async fn deferred_wait(&self, at_most: Duration) {
        let _ = tokio::time::timeout(at_most, self.deferred_added.notified()).await;
    }

    /// Anything stuck: per feature and kind, how many items.
    pub async fn stuck(&self) -> Result<Vec<Stuck>, Error> {
        let mut conn = self.pool.sweep().await?;
        let tx = conn.begin(Scope::all_owners()).await?;
        let rows = tx
            .rows()
            .query(
                "SELECT feature, kind, count(*) AS n FROM deferred WHERE state = 'stuck' \
                 GROUP BY feature, kind ORDER BY feature, kind",
                &[],
            )
            .await?;
        rows.iter()
            .map(|r| {
                Ok(Stuck {
                    feature: data::col(r, "feature")?,
                    kind: data::col(r, "kind")?,
                    items: data::col(r, "n")?,
                })
            })
            .collect()
    }

    // -- Housekeeping ---------------------------------------------------------

    /// Calls `f`'s housekeeping hook once for each owner, as `Actor::Core`
    /// in a transaction bound to that owner. How many owners' calls
    /// failed (each rolled back).
    pub async fn housekeep(&self, f: &'static Feature) -> usize {
        let Some(h) = f.hooks.housekeeping else {
            return 0;
        };
        let mut failed = 0;
        for name in self.directory.owners() {
            let owner = Owner(name);
            let actor = Actor::Core {
                owner: owner.clone(),
            };
            let ok = self
                .with_cx(Open::kept(f, &owner, &actor), move |cx| (h.run)(cx))
                .await
                .is_ok();
            if !ok {
                failed += 1;
            }
        }
        failed
    }
}

/// Deferred items of one kind that failed too often.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stuck {
    pub feature: String,
    pub kind: String,
    pub items: i64,
}

// ---------------------------------------------------------------------------
// The supervisor

/// A background job: makes the future one run of it is.
pub type Job = Arc<dyn Fn() -> BoxFuture<'static, ()> + Send + Sync>;

/// A job's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobState {
    Running,
    /// It ended or panicked, and is about to start again.
    Restarting,
    Stopped,
}

/// One job, as the report shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobReport {
    pub name: String,
    pub state: JobState,
    pub restarts: u32,
    /// How it last ended: `ended` or `panicked`.
    pub last_end: Option<&'static str>,
}

/// Every job's state and anything stuck: what `sesh doctor` reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub jobs: Vec<JobReport>,
    pub stuck: Vec<Stuck>,
}

/// Starts every background job and restarts one that ends or panics.
pub struct Supervisor {
    kernel: Arc<Kernel>,
    jobs: Arc<Mutex<Vec<JobReport>>>,
    handles: Mutex<Vec<tokio::task::JoinHandle<()>>>,
    /// The wait before a job starts again.
    pub restart_after: Duration,
}

impl Supervisor {
    pub fn new(kernel: Arc<Kernel>, restart_after: Duration) -> Supervisor {
        Supervisor {
            kernel,
            jobs: Arc::default(),
            handles: Mutex::default(),
            restart_after,
        }
    }

    /// Starts `job` and keeps it running.
    pub fn start(&self, name: impl Into<String>, job: Job) {
        let name: String = name.into();
        let jobs = self.jobs.clone();
        let slot = {
            let mut j = jobs.lock().unwrap_or_else(|p| p.into_inner());
            j.push(JobReport {
                name: name.clone(),
                state: JobState::Running,
                restarts: 0,
                last_end: None,
            });
            j.len() - 1
        };
        let wait = self.restart_after;
        let h = tokio::spawn(async move {
            loop {
                // Stopping the supervisor's task stops the job's too.
                let mut inner = AbortOnDrop(tokio::spawn(job()));
                let ended = (&mut inner.0).await;
                let how = match ended {
                    Ok(()) => "ended",
                    Err(e) if e.is_panic() => "panicked",
                    Err(_) => "ended",
                };
                tracing::warn!(job = %name, how, "a background job stopped; starting it again");
                {
                    let mut j = jobs.lock().unwrap_or_else(|p| p.into_inner());
                    j[slot].state = JobState::Restarting;
                    j[slot].last_end = Some(how);
                    j[slot].restarts += 1;
                }
                tokio::time::sleep(wait).await;
                jobs.lock().unwrap_or_else(|p| p.into_inner())[slot].state = JobState::Running;
            }
        });
        self.handles
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(h);
    }

    /// Starts `run` every `period`, for ever.
    pub fn every<F>(&self, name: impl Into<String>, period: Duration, run: F)
    where
        F: Fn() -> BoxFuture<'static, ()> + Send + Sync + 'static,
    {
        let run = Arc::new(run);
        self.start(
            name,
            Arc::new(move || {
                let run = run.clone();
                Box::pin(async move {
                    loop {
                        run().await;
                        tokio::time::sleep(period).await;
                    }
                })
            }),
        );
    }

    /// Each job's state and anything stuck.
    pub async fn report(&self) -> Report {
        let jobs = self.jobs.lock().unwrap_or_else(|p| p.into_inner()).clone();
        Report {
            jobs,
            stuck: self.kernel.stuck().await.unwrap_or_default(),
        }
    }

    /// Stops every job (the gateway is shutting down, or a test ends).
    pub fn stop(&self) {
        for h in self
            .handles
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .drain(..)
        {
            h.abort();
        }
        for j in self
            .jobs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter_mut()
        {
            j.state = JobState::Stopped;
        }
    }
}

struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        self.stop();
    }
}

// ---------------------------------------------------------------------------
// The core's jobs

/// How often each of the core's jobs runs.
#[derive(Clone, Copy, Debug)]
pub struct Periods {
    pub scheduler: Duration,
    /// The longest the deferred runner sleeps when nothing wakes it.
    pub deferred: Duration,
    /// Expiring asks and erasing uncollected outcomes.
    pub asks: Duration,
    /// Pruning ended runs.
    pub runs: Duration,
    /// The index's housekeeping: expired items, and embedding work for
    /// passages that wait.
    pub index: Duration,
    /// Each person's folder: finishing a change that was cut off and
    /// taking in files changed outside sesh (specs/119 FR-020).
    pub folders: Duration,
    /// The audit log's retention.
    pub retention: Duration,
    /// How long audit rows are kept (never under 30 days).
    pub audit_keep_days: i32,
}

impl Default for Periods {
    fn default() -> Periods {
        Periods {
            scheduler: Duration::from_secs(20),
            deferred: Duration::from_secs(30),
            asks: Duration::from_secs(60),
            runs: Duration::from_secs(3600),
            index: Duration::from_secs(300),
            folders: Duration::from_secs(3600),
            retention: Duration::from_secs(86_400),
            audit_keep_days: 365,
        }
    }
}

impl Kernel {
    /// The audit log's retention: deletes rows older than `keep_days`
    /// through `audit_prune()`, between its attempt row and its outcome
    /// row. It can't know beforehand whether a row is old enough, so both
    /// are written each time it runs; without the first it doesn't run
    /// (ADR 0107 d4).
    pub async fn retention(&self, keep_days: i32) -> Result<i64, Error> {
        let mut row =
            super::audit::Entry::new(super::audit::Who::Core, super::audit::Outcome::Attempted);
        row.feature = Some("audit".into());
        row.action = Some("prune".into());
        row.reason = Some(format!("prune rows older than {keep_days} days"));
        self.audit
            .step(row, self.audit.prune(keep_days), |pruned| match pruned {
                Ok(n) => (
                    super::audit::Outcome::Allowed,
                    Some(format!("pruned {n} rows older than {keep_days} days")),
                ),
                Err(_) => (
                    super::audit::Outcome::Failed,
                    Some(format!("not pruned: rows older than {keep_days} days")),
                ),
            })
            .await
            .map_err(|_| Error::unreached())?
    }
}

/// Starts every background job of the core under `sup`: the scheduler
/// (after recovering what a restart cut off), the deferred runner, each
/// feature's housekeeping timer, the asks' sweep, the index's
/// housekeeping, the expired grants' and file references' sweep, the
/// runs' pruning, the folders' recovery and check, and the audit log's
/// retention.
pub async fn start_core_jobs(
    sup: &Supervisor,
    sched: Arc<super::runs::scheduler::Scheduler>,
    p: Periods,
) {
    let k = sched.kernel.clone();
    if let Err(e) = sched.recover().await {
        tracing::warn!(error = %e, "recovering runs at start failed");
    }
    {
        let sched = sched.clone();
        sup.start(
            "scheduler",
            Arc::new(move || {
                let sched = sched.clone();
                Box::pin(async move {
                    // Each pass starts what is due and waits for none of
                    // it (specs/104 FR-004): a run goes on if this loop is
                    // started again, and one that broke ends failed alone.
                    loop {
                        sched.pass().await;
                        tokio::time::sleep(p.scheduler).await;
                    }
                })
            }),
        );
    }
    {
        let k = k.clone();
        sup.start(
            "deferred",
            Arc::new(move || {
                let k = k.clone();
                Box::pin(k.clone().run_deferred_apart(p.deferred))
            }),
        );
    }
    for f in k.registry.iter().copied() {
        let Some(h) = f.hooks.housekeeping else {
            continue;
        };
        let k = k.clone();
        sup.every(
            format!("housekeeping:{}", f.id),
            Duration::from_secs(h.every_secs.max(1)),
            move || {
                let k = k.clone();
                Box::pin(async move {
                    k.housekeep(f).await;
                })
            },
        );
    }
    {
        let k = k.clone();
        sup.every("asks", p.asks, move || {
            let k = k.clone();
            Box::pin(async move {
                let _ = k.sweep().await;
            })
        });
    }
    {
        let k = k.clone();
        sup.every("index", p.index, move || {
            let k = k.clone();
            Box::pin(async move {
                let _ = k.index_tick().await;
            })
        });
    }
    {
        let k = k.clone();
        sup.every("grants", p.asks, move || {
            let k = k.clone();
            Box::pin(async move {
                let _ = k.grants_sweep().await;
                let _ = k.files_sweep().await;
            })
        });
    }
    {
        let k = k.clone();
        sup.every("runs", p.runs, move || {
            let k = k.clone();
            Box::pin(async move {
                let _ = k.prune_runs().await;
            })
        });
    }
    {
        // The sessions' tender (specs/126): a look at the live sessions
        // in memory, which reads nothing while none is live.
        let k = k.clone();
        sup.every("sessions", super::sessions::TEND, move || {
            let k = k.clone();
            Box::pin(async move {
                k.sessions_tend().await;
            })
        });
    }
    {
        // At start, then on its timer: `every` runs its job at once.
        let k = k.clone();
        sup.every("folders", p.folders, move || {
            let k = k.clone();
            Box::pin(async move {
                k.folders_check().await;
            })
        });
    }
    sup.every("retention", p.retention, move || {
        let k = k.clone();
        Box::pin(async move {
            let _ = k.retention(p.audit_keep_days).await;
        })
    });
}

#[cfg(test)]
mod tests {
    //! The core tier for deferred work, housekeeping and the supervisor
    //! (contract §10, §12). Each test names the ledger lines it checks.

    use super::*;
    use crate::testing::probe::{PROBE, most_marking};
    use crate::testing::world::{START, World, world};
    use serde_json::json;

    static REG: &[&Feature] = &[&PROBE];

    async fn w() -> World {
        world(REG, |s| {
            s.deferred_tries = 3;
            s.deferred_backoff_secs = 10;
        })
        .await
    }

    async fn n(w: &World, sql: &str) -> i64 {
        w.db.admin_rows(sql).await[0].get::<_, i64>(0)
    }

    #[tokio::test]
    async fn deferred_work_runs_after_commit_and_names_its_thing_by_id_only() {
        // L-CNT-031
        let w = w().await;
        let a1 = w.agent("a1", 1);
        // An action that rolls back leaves no row.
        w.kernel
            .act(&a1, "probe", "later", json!({"item": "a-1", "fail": true}))
            .await
            .unwrap_err();
        assert_eq!(n(&w, "SELECT count(*) FROM deferred").await, 0);
        w.kernel
            .act(&a1, "probe", "later", json!({"item": "a-1"}))
            .await
            .unwrap();
        let cols: Vec<String> =
            w.db.admin_rows(
                "SELECT column_name::text FROM information_schema.columns \
                 WHERE table_name = 'deferred' ORDER BY ordinal_position",
            )
            .await
            .iter()
            .map(|r| r.get(0))
            .collect();
        assert_eq!(
            cols,
            [
                "id",
                "owner",
                "feature",
                "kind",
                "item",
                "added_at",
                "added_at_zone",
                "tries",
                "next_at",
                "next_at_zone",
                "state",
                "claimed_at",
                "claimed_at_zone"
            ],
            "a kind and an id, never content"
        );
        let r = &w
            .db
            .admin_rows("SELECT owner, feature, kind, item FROM deferred")
            .await[0];
        assert_eq!(
            (
                r.get::<_, String>("owner"),
                r.get::<_, String>("feature"),
                r.get::<_, String>("kind"),
                r.get::<_, String>("item")
            ),
            ("ana".into(), "probe".into(), "mark".into(), "a-1".into())
        );
        // Content can't name an item, nor can an undeclared kind be added.
        let bad = w
            .kernel
            .act(&a1, "probe", "later", json!({"item": "a note with spaces"}))
            .await
            .unwrap_err();
        assert_eq!(bad.status, 400);
        assert!(
            w.db
                .admin_try("INSERT INTO deferred (owner, feature, kind, item, added_at, next_at, state) \
                            VALUES ('ana', 'probe', 'mark', 'the boat is at pier 7', 0, 0, 'waiting')")
                .await
                .is_err()
        );
        // Run after commit, as the core for that owner: the row goes with
        // the work.
        let ran = w.kernel.run_deferred().await;
        assert_eq!(
            ran,
            Ran {
                done: 1,
                retried: 0,
                stuck: 0
            }
        );
        assert_eq!(
            n(
                &w,
                "SELECT count(*) FROM probe_marks WHERE owner = 'ana' AND item = 'a-1'"
            )
            .await,
            1
        );
        assert_eq!(n(&w, "SELECT count(*) FROM deferred").await, 0);
    }

    static QUICK_DONE: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn slow<'a>(_: &'a mut crate::cx::Cx<'_>, _: String) -> BoxFuture<'a, Result<(), Refusal>> {
        Box::pin(async {
            tokio::time::sleep(Duration::from_secs(4)).await;
            Ok(())
        })
    }

    fn quick<'a>(_: &'a mut crate::cx::Cx<'_>, item: String) -> BoxFuture<'a, Result<(), Refusal>> {
        Box::pin(async move {
            QUICK_DONE.lock().unwrap().push(item);
            Ok(())
        })
    }

    static TWO: Feature = Feature {
        id: "two",
        about: &Words::new("Two kinds of deferred work, for the runner's tests."),
        background: crate::declare::Background {
            deferred: &[
                Kind {
                    kind: "slow",
                    at_most: 1,
                    handler: slow,
                },
                Kind {
                    kind: "quick",
                    at_most: 1,
                    handler: quick,
                },
            ],
            ..crate::declare::Background::NONE
        },
        test_only: true,
        ..Feature::NONE
    };

    #[tokio::test]
    async fn a_kind_whose_work_takes_long_holds_back_no_other_kind() {
        // Found by the stack tier (specs/123): a sent file's copy waited
        // while the index's embedding hung on a model that was starting
        // again, every kind held until the slowest one had ended.
        static REG2: &[&Feature] = &[&TWO];
        let w = world(REG2, |_| {}).await;
        let add = |kind: &str, item: &str| {
            format!(
                "INSERT INTO deferred (owner, feature, kind, item, added_at, next_at, state) \
                 VALUES ('ana', 'two', '{kind}', '{item}', 0, 0, 'waiting')"
            )
        };
        w.db.admin(&add("slow", "s-1")).await;
        let runner = tokio::spawn(w.kernel.clone().run_deferred_apart(Duration::from_secs(30)));
        tokio::time::sleep(Duration::from_millis(500)).await;
        w.db.admin(&add("quick", "q-1")).await;
        w.kernel.deferred_added.notify_one();
        let started = std::time::Instant::now();
        while !QUICK_DONE.lock().unwrap().contains(&"q-1".to_string()) {
            assert!(
                started.elapsed() < Duration::from_secs(2),
                "the quick kind waited on the slow one"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        runner.abort();
    }

    #[tokio::test]
    async fn work_added_while_the_runner_is_busy_wakes_its_next_wait() {
        // Found by the stack tier (T033): facts remembered while the
        // runner worked waited minutes for their vectors, the wake lost
        // because nothing was waiting when it came.
        let w = w().await;
        w.kernel
            .act(&w.agent("a1", 1), "probe", "later", json!({"item": "w-1"}))
            .await
            .unwrap();
        let started = std::time::Instant::now();
        w.kernel.deferred_wait(Duration::from_secs(20)).await;
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the wake was lost: waited {:?}",
            started.elapsed()
        );
    }

    #[tokio::test]
    async fn work_added_again_while_its_item_runs_runs_again() {
        // Found by the stack tier (T033): a passage put while its owner's
        // embedding ran was left for the index's five-minute tick, the
        // re-add dropped because the item was running.
        let w = w().await;
        let a1 = w.agent("a1", 1);
        let kind = &PROBE.background.deferred[0];
        w.kernel
            .act(&a1, "probe", "later", json!({"item": "r-1"}))
            .await
            .unwrap();
        let claimed = w.kernel.claim(&PROBE, kind).await.unwrap();
        assert_eq!(claimed.len(), 1);
        w.kernel
            .act(&a1, "probe", "later", json!({"item": "r-1"}))
            .await
            .unwrap();
        for c in claimed {
            assert_eq!(w.kernel.run_item(&PROBE, kind, c).await, Some(true));
        }
        assert_eq!(
            n(
                &w,
                "SELECT count(*) FROM deferred WHERE item = 'r-1' AND state = 'waiting'"
            )
            .await,
            1,
            "the thing added again while it ran is due again"
        );
        // Run once more with nothing added meanwhile, it is gone.
        for c in w.kernel.claim(&PROBE, kind).await.unwrap() {
            w.kernel.run_item(&PROBE, kind, c).await;
        }
        assert_eq!(
            n(&w, "SELECT count(*) FROM deferred WHERE item = 'r-1'").await,
            0
        );
    }

    #[tokio::test]
    async fn a_kind_runs_at_most_its_limit_at_once() {
        let w = w().await;
        let tag = format!("lim{}", sesh_core::util::random_hex(4).unwrap());
        for i in 0..5 {
            w.kernel
                .act(
                    &w.operator("ana").await,
                    "probe",
                    "later",
                    json!({"item": format!("{tag}-{i}")}),
                )
                .await
                .unwrap();
        }
        assert_eq!(w.kernel.run_deferred().await.done, 5);
        assert_eq!(
            most_marking(&tag),
            2,
            "probe's `mark` runs at most two at once"
        );
    }

    #[tokio::test]
    async fn a_failing_item_backs_off_then_is_stuck_and_reported() {
        let w = w().await;
        w.kernel
            .act(
                &w.agent("a1", 1),
                "probe",
                "later",
                json!({"item": "fail-1"}),
            )
            .await
            .unwrap();
        assert_eq!(w.kernel.run_deferred().await.retried, 1);
        async fn next(w: &World) -> (i64, i32, String) {
            let r = &w
                .db
                .admin_rows("SELECT next_at, tries, state FROM deferred")
                .await[0];
            (
                r.get::<_, i64>("next_at"),
                r.get::<_, i32>("tries"),
                r.get::<_, String>("state"),
            )
        }
        assert_eq!(next(&w).await, (START + 10, 1, "waiting".into()));
        // Not before its time.
        assert_eq!(w.kernel.run_deferred().await, Ran::default());
        w.clock.set(START + 10);
        assert_eq!(w.kernel.run_deferred().await.retried, 1);
        assert_eq!(
            next(&w).await,
            (START + 30, 2, "waiting".into()),
            "each wait twice the last"
        );
        w.clock.set(START + 30);
        assert_eq!(w.kernel.run_deferred().await.stuck, 1);
        assert_eq!(next(&w).await.2, "stuck");
        w.clock.set(START + 100_000);
        assert_eq!(
            w.kernel.run_deferred().await,
            Ran::default(),
            "never tried again"
        );
        let sup = Supervisor::new(w.kernel.clone(), Duration::from_millis(10));
        assert_eq!(
            sup.report().await.stuck,
            [Stuck {
                feature: "probe".into(),
                kind: "mark".into(),
                items: 1
            }]
        );
        // Added again by an action, it is due again.
        w.kernel
            .act(
                &w.agent("a1", 1),
                "probe",
                "later",
                json!({"item": "fail-1"}),
            )
            .await
            .unwrap();
        assert_eq!(next(&w).await.2, "waiting");
    }

    #[tokio::test]
    async fn work_a_restart_cut_off_is_due_again() {
        let w = w().await;
        w.kernel
            .act(&w.agent("a1", 1), "probe", "later", json!({"item": "b-1"}))
            .await
            .unwrap();
        w.db.admin("UPDATE deferred SET state = 'running'").await;
        assert_eq!(w.kernel.run_deferred().await, Ran::default());
        assert_eq!(w.kernel.recover_deferred().await.unwrap(), 1);
        assert_eq!(w.kernel.run_deferred().await.done, 1);
    }

    #[tokio::test]
    async fn work_running_past_its_lease_is_due_again_without_a_restart() {
        // specs/102 FR-005: a handler that died, or a write after it that
        // failed, leaves no item running for good.
        let w = w().await;
        w.kernel
            .act(&w.agent("a1", 1), "probe", "later", json!({"item": "c-1"}))
            .await
            .unwrap();
        let lease = w.kernel.settings.deferred_lease_secs;
        w.db.admin(&format!(
            "UPDATE deferred SET state = 'running', claimed_at = {START}"
        ))
        .await;
        // Within its lease it is left alone.
        w.clock.set(START + lease);
        assert_eq!(w.kernel.run_deferred().await, Ran::default());
        // Past it, the next pass runs it, with no restart.
        w.clock.set(START + lease + 1);
        assert_eq!(w.kernel.run_deferred().await.done, 1);
        assert_eq!(n(&w, "SELECT count(*) FROM deferred").await, 0);
    }

    #[tokio::test]
    async fn a_handler_that_runs_past_its_lease_is_stopped_and_tried_again() {
        // specs/102 FR-005: no handler outlives its lease, so an item is
        // never run twice at once.
        let w = world(REG, |s| {
            s.deferred_tries = 3;
            s.deferred_backoff_secs = 10;
            s.deferred_lease_secs = 1;
        })
        .await;
        w.kernel
            .act(
                &w.agent("a1", 1),
                "probe",
                "later",
                json!({"item": "slow-1"}),
            )
            .await
            .unwrap();
        let ran = w.kernel.run_deferred().await;
        assert_eq!((ran.done, ran.retried), (0, 1));
        assert_eq!(n(&w, "SELECT count(*) FROM probe_marks").await, 0);
        assert_eq!(
            n(&w, "SELECT count(*) FROM deferred WHERE state = 'waiting'").await,
            1
        );
    }

    #[tokio::test]
    async fn housekeeping_is_called_once_per_owner_as_the_core() {
        let w = w().await;
        assert_eq!(w.kernel.housekeep(&PROBE).await, 0);
        let owners: Vec<String> =
            w.db.admin_rows("SELECT owner FROM probe_ticks ORDER BY owner")
                .await
                .iter()
                .map(|r| r.get(0))
                .collect();
        assert_eq!(owners, ["ana", "ben"]);
    }

    #[tokio::test]
    async fn the_audit_logs_retention_prunes_old_rows_and_audits_that_it_did() {
        // L-AUD-015 (the retention job)
        let w = w().await;
        w.db.admin(
            "INSERT INTO audit (at, actor, outcome) \
             SELECT now() - interval '400 days', 'core', 'allowed' FROM generate_series(1, 3);
             INSERT INTO audit (actor, outcome) VALUES ('core', 'allowed');",
        )
        .await;
        // Each run is audited before it prunes and after (specs/112
        // FR-019, ADR 0107 d4): it can't know beforehand whether a row is
        // old enough.
        let told = |rows: &[serde_json::Value]| -> Vec<(String, String)> {
            rows.iter()
                .filter(|r| r["action"] == "prune")
                .map(|r| {
                    (
                        r["outcome"].as_str().unwrap_or("").to_string(),
                        r["reason"].as_str().unwrap_or("").to_string(),
                    )
                })
                .collect()
        };
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert!(w.kernel.retention(10).await.is_err(), "never under 30 days");
        assert_eq!(
            told(&w.db.audit_rows().await),
            [
                pair("attempted", "prune rows older than 10 days"),
                pair("failed", "not pruned: rows older than 10 days"),
            ]
        );
        assert_eq!(w.kernel.retention(365).await.unwrap(), 3);
        let rows = w.db.audit_rows().await;
        assert_eq!(rows.len(), 5, "the three old rows are gone");
        assert_eq!(
            told(&rows)[2..],
            [
                pair("attempted", "prune rows older than 365 days"),
                pair("allowed", "pruned 3 rows older than 365 days"),
            ]
        );
        assert_eq!(w.kernel.retention(365).await.unwrap(), 0);
        assert_eq!(
            told(&w.db.audit_rows().await).last().unwrap(),
            &pair("allowed", "pruned 0 rows older than 365 days")
        );
        // Without its first row it doesn't run.
        w.db.admin(
            "INSERT INTO audit (at, actor, outcome) VALUES (now() - interval '400 days', 'core', 'allowed')",
        )
        .await;
        w.db.admin(&format!(
            "REVOKE INSERT ON audit FROM {}",
            crate::testing::ROLE
        ))
        .await;
        assert!(w.kernel.retention(365).await.is_err());
        assert_eq!(
            w.db.admin_rows(
                "SELECT count(*) AS n FROM audit WHERE at < now() - interval '365 days'"
            )
            .await[0]
                .get::<_, i64>("n"),
            1,
            "nothing was pruned without its audit row"
        );
    }

    #[tokio::test]
    async fn the_supervisor_restarts_a_job_that_ends_or_panics_and_reports_it() {
        let w = w().await;
        let sup = Supervisor::new(w.kernel.clone(), Duration::from_millis(10));
        let runs = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let r = runs.clone();
        sup.start(
            "flaky",
            Arc::new(move || {
                let r = r.clone();
                Box::pin(async move {
                    match r.fetch_add(1, Ordering::SeqCst) {
                        0 => panic!("the first run panics"),
                        1 => {}
                        _ => std::future::pending::<()>().await,
                    }
                })
            }),
        );
        for _ in 0..200 {
            if runs.load(Ordering::SeqCst) >= 3 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let report = sup.report().await;
        assert_eq!(
            report.jobs,
            [JobReport {
                name: "flaky".into(),
                state: JobState::Running,
                restarts: 2,
                last_end: Some("ended"),
            }]
        );
        sup.stop();
        assert_eq!(sup.report().await.jobs[0].state, JobState::Stopped);
    }

    #[tokio::test]
    async fn the_core_starts_every_job_under_the_supervisor() {
        // L-AUD-015 (the retention timer is a supervised job)
        let w = w().await;
        let rt = Arc::new(crate::testing::fakes::FakeRuntime::default());
        let chats = Arc::new(crate::testing::fakes::FakeChats::default());
        let sched = Arc::new(crate::runs::scheduler::Scheduler::new(
            w.kernel.clone(),
            rt,
            chats,
        ));
        let sup = Supervisor::new(w.kernel.clone(), Duration::from_millis(10));
        start_core_jobs(&sup, sched, Periods::default()).await;
        let names: Vec<String> = sup
            .report()
            .await
            .jobs
            .into_iter()
            .map(|j| j.name)
            .collect();
        assert_eq!(
            names,
            [
                "scheduler",
                "deferred",
                "housekeeping:probe",
                "asks",
                "index",
                "grants",
                "runs",
                "sessions",
                "folders",
                "retention"
            ]
        );
        // At start, runs a restart cut off ended (the world's chat runs).
        assert_eq!(
            n(&w, "SELECT count(*) FROM runs WHERE state = 'running'").await,
            0
        );
        // The deferred runner wakes when an action adds work.
        w.kernel
            .act(
                &w.operator("ana").await,
                "probe",
                "later",
                json!({"item": "c-1"}),
            )
            .await
            .unwrap();
        for _ in 0..200 {
            if n(&w, "SELECT count(*) FROM probe_marks").await == 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(n(&w, "SELECT count(*) FROM probe_marks").await, 1);
        assert!(
            n(&w, "SELECT count(*) FROM probe_ticks").await >= 2,
            "housekeeping ran"
        );
        sup.stop();
    }
}
