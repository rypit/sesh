//! The scheduler (contract §6; ADR 0043 d7, d19): the part of the core
//! that starts the runs no message starts, a peer of the chat relay.
//!
//! - What is due comes from the features that declare a source
//!   ([`RunSource`]), asked once per owner, and from the follow-up runs
//!   an answer queued (d19). Follow-ups go first.
//! - One background run at a time per agent, and none while that agent
//!   has any run in progress (a chat's included). The core's loop starts
//!   each on its own and waits for none ([`Scheduler::pass`]), so one
//!   agent's long run never holds up another's (specs/104 FR-004); a
//!   chat asks its agent's background run to make way (FR-001).
//! - A run is started only for an agent that is still its owner's and
//!   still granted the feature; otherwise it ends failed, the runtime is
//!   not called, and the source is told why.
//! - Each run is audited before and after with ids only; the agent is
//!   given the identity block, the source's fixed words, then the request
//!   and the record so far as untrusted content, and its notices.
//! - A run past its time limit is cut short (`End::Limit`), not failed.
//! - The end and the status line come from the record. The source says
//!   whether the result is posted; if not, the run's effects are dropped.
//! - At start-up, runs a restart cut off end failed and are never run
//!   again ([`Scheduler::recover`]).

use super::post::Chats;
use super::source::{Background, Due, Ended, Posting, RunSource, Why};
use super::status::{Status, so_far};
use super::{End, NewRun, Run, SourceKind, entries, entries_of, get, insert};
use crate::core::audit::{Entry as Row, Outcome as Logged, Who};
use crate::core::cx::{Actor, AgentId, Cx, Owner, RunId};
use crate::core::data::{self, Scope};
use crate::core::declare::{Feature, Words};
use crate::core::kernel::Kernel;
use futures_util::future::{BoxFuture, join_all};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// What the core tells the agent at the start of an answer's run that
/// follows a chat's run.
pub const FOLLOW_UP: Words = Words::new(
    "Your owner answered a request you made earlier in this chat, and nobody is in the chat \
     right now. The notices say what came of it, and the record says what you had done. \
     Carry on from there, then reply with what your owner should read when they come back.",
);

/// One run the agent's runtime is asked to do.
#[derive(Clone, Debug)]
pub struct RunRequest {
    pub run: RunId,
    pub owner: Owner,
    pub agent: AgentId,
    /// The gateway's identity block: the first thing the agent reads.
    pub identity: String,
    /// The core's or the source's fixed words.
    pub words: Words,
    /// The stored request: untrusted content.
    pub request: String,
    /// What the agent has done so far, from the record: untrusted, under
    /// the core's header; empty if nothing.
    pub so_far: String,
    /// News since the agent last heard, in the core's words.
    pub notices: Vec<Words>,
    /// What the features' before-a-turn hooks returned, under the core's
    /// untrusted header; empty if nothing.
    pub context: String,
    /// The only tools the runtime offers, when named: a job's run names
    /// its step's (specs/104 FR-005); `None` offers every tool.
    pub tools: Option<Vec<String>>,
    /// The gateway's line with the time (`identity::now`), apart from the
    /// identity block (specs/104 FR-007).
    pub now: String,
}

/// The agent's reply: its own words, posted after the core's status line.
#[derive(Clone, Debug, Default)]
pub struct Reply {
    pub text: String,
}

/// The runtime failed or couldn't be reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuntimeFailed;

/// The seam to an agent's runtime: one run, start to end. The agent's
/// calls during it reach the kernel as `Actor::Agent` in `req.run`.
pub trait Runtime: Send + Sync {
    fn run<'a>(&'a self, req: &'a RunRequest) -> BoxFuture<'a, Result<Reply, RuntimeFailed>>;
}

/// What one pass of the scheduler did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tick {
    /// Runs started (including those that ended at once, refused).
    pub started: usize,
    pub posted: usize,
}

/// One run to start.
enum Work {
    /// A follow-up run an answer queued.
    Queued(Run),
    /// A run a source made due.
    Due(Owner, &'static Feature, Due),
}

impl Work {
    fn agent(&self) -> &str {
        match self {
            Work::Queued(run) => &run.agent.0,
            Work::Due(_, _, d) => &d.agent.0,
        }
    }
}

pub struct Scheduler {
    pub(in crate::core) kernel: Arc<Kernel>,
    runtime: Arc<dyn Runtime>,
    pub(in crate::core) chats: Arc<dyn Chats>,
    /// One pass at a time, whoever asks for it.
    passing: tokio::sync::Mutex<()>,
    /// How many passes have ended.
    passed: tokio::sync::watch::Sender<u64>,
    /// Each agent with a run the scheduler started and has not yet
    /// settled (ended and posted), and how many of its runs have settled.
    going: tokio::sync::watch::Sender<HashMap<String, Going>>,
}

/// An agent's runs as the scheduler sees them (specs/104 FR-004).
#[derive(Clone, Copy, Debug, Default)]
pub struct Going {
    /// A run of it is in progress.
    pub on: bool,
    /// How many of its runs have settled.
    pub settled: u64,
}

impl Scheduler {
    pub fn new(kernel: Arc<Kernel>, runtime: Arc<dyn Runtime>, chats: Arc<dyn Chats>) -> Scheduler {
        Scheduler {
            kernel,
            runtime,
            chats,
            passing: tokio::sync::Mutex::new(()),
            passed: tokio::sync::watch::Sender::new(0),
            going: tokio::sync::watch::Sender::new(HashMap::new()),
        }
    }

    /// How many of `agent`'s runs have settled: taken while one is in
    /// progress, it names that run to [`Scheduler::settled_after`].
    pub fn settled(&self, agent: &str) -> u64 {
        self.going.borrow().get(agent).map_or(0, |g| g.settled)
    }

    /// Resolves once more than `settled` of `agent`'s runs have settled,
    /// or at once if none of its runs is in progress.
    pub async fn settled_after(&self, agent: &str, settled: u64) {
        let mut seen = self.going.subscribe();
        let _ = seen
            .wait_for(|m| m.get(agent).is_none_or(|g| !g.on || g.settled > settled))
            .await;
    }

    /// Marks `agent` as having a run in progress; false if it had one.
    fn take(&self, agent: &str) -> bool {
        self.going.send_if_modified(|m| {
            let g = m.entry(agent.to_string()).or_default();
            !std::mem::replace(&mut g.on, true)
        })
    }

    /// `agent`'s run has settled.
    fn give_back(&self, agent: &str) {
        self.going.send_modify(|m| {
            let g = m.entry(agent.to_string()).or_default();
            g.on = false;
            g.settled += 1;
        });
    }

    /// One pass of the core's loop (specs/104 FR-004): post what waits,
    /// and start what is due (one run per agent, none for a busy agent)
    /// each on its own, without waiting for any. Each started run, once
    /// ended, posts what waits. How many started.
    pub async fn pass(self: &Arc<Self>) -> usize {
        let work = {
            let _one = self.passing.lock().await;
            self.post_pending().await;
            let work: Vec<Work> = self
                .due_now()
                .await
                .into_iter()
                .filter(|w| self.take(w.agent()))
                .collect();
            self.passed.send_modify(|n| *n += 1);
            work
        };
        let n = work.len();
        for w in work {
            let (s, agent) = (self.clone(), w.agent().to_string());
            let run = tokio::spawn({
                let s = s.clone();
                async move {
                    s.start(w).await;
                    s.post_pending().await;
                }
            });
            tokio::spawn(async move {
                if run.await.is_err() {
                    // A run that broke the gateway's own code ends failed,
                    // as a restart would end it; other agents' runs go on.
                    if let Ok(cut) = s.kernel.recover_runs(true, Some(&agent)).await {
                        s.cut_off(&cut).await;
                    }
                }
                s.give_back(&agent);
            });
        }
        n
    }

    /// How many passes have ended: taken while a pass is under way, it
    /// names that pass to [`Scheduler::after`].
    pub fn passes(&self) -> u64 {
        *self.passed.borrow()
    }

    /// Resolves when more than `passes` passes have ended: the pass under
    /// way when that count was taken is over, what it started has ended
    /// and what it could post is posted. It waits for no later pass: the
    /// next one may already be waiting on whoever asks.
    pub async fn after(&self, passes: u64) {
        let mut seen = self.passed.subscribe();
        let _ = seen.wait_for(|n| *n > passes).await;
    }

    /// One pass: post what waits, start what is due (one run per agent,
    /// none for a busy agent), wait for those runs, and post again.
    pub async fn tick(&self) -> Tick {
        let _one = self.passing.lock().await;
        let mut t = Tick {
            posted: self.post_pending().await,
            ..Tick::default()
        };
        let work: Vec<Work> = self
            .due_now()
            .await
            .into_iter()
            .filter(|w| self.take(w.agent()))
            .collect();
        t.started = work.len();
        join_all(work.into_iter().map(|w| async move {
            let agent = w.agent().to_string();
            self.start(w).await;
            self.give_back(&agent);
        }))
        .await;
        t.posted += self.post_pending().await;
        self.passed.send_modify(|n| *n += 1);
        t
    }

    /// What starts now: queued follow-ups first, then each source's due
    /// runs, at most one per agent and none for a busy agent.
    async fn due_now(&self) -> Vec<Work> {
        let k = &self.kernel;
        let mut taken: HashSet<String> = HashSet::new();
        let mut work = vec![];
        for run in self.queued().await.unwrap_or_default() {
            if taken.contains(&run.agent.0)
                || self.is_going(&run.agent.0)
                || self.busy(&run.owner, &run.agent).await
            {
                continue;
            }
            taken.insert(run.agent.0.clone());
            work.push(Work::Queued(run));
        }
        let now = k.now();
        for name in k.directory.owners() {
            let owner = Owner(name);
            for f in k.registry.iter().copied() {
                let Some(src) = f.runs else { continue };
                let due = self
                    .with_source(&owner, f, move |cx| src.due(cx, now))
                    .await
                    .unwrap_or_default();
                for d in due {
                    if !crate::core::deferred::item_id(&d.id)
                        || taken.contains(&d.agent.0)
                        || self.is_going(&d.agent.0)
                        || self.busy(&owner, &d.agent).await
                    {
                        continue;
                    }
                    taken.insert(d.agent.0.clone());
                    work.push(Work::Due(owner.clone(), f, d));
                }
            }
        }
        work
    }

    /// The tools `run`'s source names for it (specs/104 FR-005), from the
    /// agent's own: `None` for every tool. A source that can't answer
    /// names none, and its own refusals stand.
    async fn tools(&self, run: &Run, agent: &sesh_core::Agent) -> Option<Vec<String>> {
        use super::source::{Stands, Tools};
        let k = &self.kernel;
        let f = run
            .feature
            .as_deref()
            .and_then(|id| k.registry.iter().copied().find(|x| x.id == id))?;
        let src = f.runs?;
        let id = run.source.clone();
        let tools = self
            .with_source(&run.owner, f, move |cx| src.tools(cx, id))
            .await
            .unwrap_or(Tools::All);
        let named = match tools {
            Tools::All => return None,
            Tools::None => return Some(vec![]),
            Tools::Reads(named) => named,
        };
        let mut out = vec![];
        for g in k.registry.iter().copied() {
            if g.id == f.id || !agent.features.iter().any(|c| c == g.id) {
                continue;
            }
            let offered = crate::core::agents::offered(&[g], agent, false);
            for a in g.actions {
                if !offered.iter().any(|o| o.actions.contains_key(a.id)) {
                    continue;
                }
                let name = crate::core::agents::tool_name(g.id, a.id);
                let keep = match Stands::of(a) {
                    Stands::Read | Stands::Reads | Stands::Note => true,
                    Stands::Bound => named.as_deref() == Some(name.as_str()),
                };
                if keep {
                    out.push(name);
                }
            }
        }
        if agent.scripts {
            out.push(crate::core::agents::EXECUTE.to_string());
        }
        Some(out)
    }

    /// Whether the scheduler has a run of `agent` in progress.
    fn is_going(&self, agent: &str) -> bool {
        self.going.borrow().get(agent).is_some_and(|g| g.on)
    }

    /// Whether `agent` has a run in progress.
    async fn busy(&self, owner: &Owner, agent: &AgentId) -> bool {
        let a = agent.0.clone();
        self.kernel
            .in_tx(owner, |rows| {
                Box::pin(async move { super::busy(&rows, &a).await })
            })
            .await
            .unwrap_or(true)
    }

    /// The follow-up runs waiting for their agent, oldest first.
    async fn queued(&self) -> Result<Vec<Run>, data::Error> {
        let mut conn = self.kernel.pool.sweep().await?;
        let tx = conn.begin(Scope::all_owners()).await?;
        tx.rows()
            .all(
                &format!(
                    "SELECT {} FROM runs WHERE state = 'queued' ORDER BY id",
                    super::RUN_COLS
                ),
                &[],
            )
            .await
    }

    /// Calls a source's method with a `Cx` as `Actor::Core`, in a
    /// transaction bound to `owner`, committed if it succeeds.
    async fn with_source<T, F>(&self, owner: &Owner, f: &'static Feature, call: F) -> Option<T>
    where
        F: for<'a, 'c> FnOnce(&'a mut Cx<'c>) -> BoxFuture<'a, Result<T, crate::core::cx::Refusal>>,
    {
        let k = &self.kernel;
        let mut conn = k.pool.conn().await.ok()?;
        let tx = conn.begin(Scope::owner(owner.as_str()).ok()?).await.ok()?;
        let actor = Actor::Core {
            owner: owner.clone(),
        };
        let added = Arc::new(AtomicBool::new(false));
        let r = {
            let mut cx = Cx::new(k, f, owner, &actor, tx.rows(), k.now(), added);
            call(&mut cx).await
        };
        match r {
            Ok(v) => {
                tx.commit().await.ok()?;
                Some(v)
            }
            Err(_) => {
                let _ = tx.rollback().await;
                None
            }
        }
    }

    // -- Starting a run -------------------------------------------------------

    async fn start(&self, w: Work) {
        match w {
            Work::Due(owner, f, due) => self.start_due(owner, f, due).await,
            Work::Queued(run) => self.start_queued(run).await,
        }
    }

    /// Whether `agent` may do a run of `owner` for `feature` (none: a
    /// chat's follow-up): it exists, is still the owner's, and is granted
    /// the feature.
    fn may_run(&self, owner: &Owner, agent: &AgentId, feature: Option<&str>) -> bool {
        let k = &self.kernel;
        k.directory.agent(&agent.0).is_some_and(|a| {
            a.owner == owner.0
                && k.directory.user(&a.owner).is_some()
                && feature.is_none_or(|f| a.features.iter().any(|c| c == f))
        })
    }

    async fn start_due(&self, owner: Owner, f: &'static Feature, due: Due) {
        let k = &self.kernel;
        let now = k.now();
        let kind = match due.kind {
            Background::Schedule => SourceKind::Schedule,
            Background::Job => SourceKind::Job,
        };
        let allowed = self.may_run(&owner, &due.agent, Some(f.id));
        let (o, a, id, chat) = (
            owner.0.clone(),
            due.agent.0.clone(),
            due.id.clone(),
            due.chat.clone(),
        );
        let started_by = kind.as_str();
        let state = if allowed { "running" } else { "queued" };
        let Ok(run) = k
            .in_tx(&owner, |rows| {
                Box::pin(async move {
                    // Nothing beside a run of the same agent.
                    super::lock_agent(&rows, &a).await?;
                    if allowed && super::busy(&rows, &a).await? {
                        return Ok(None);
                    }
                    let id = insert(
                        &rows,
                        &NewRun {
                            owner: &o,
                            agent: &a,
                            started_by,
                            source_kind: kind,
                            source: &id,
                            feature: Some(f.id),
                            chat: chat.as_deref(),
                            ask: None,
                            follows: None,
                            state,
                            now,
                        },
                    )
                    .await?;
                    get(&rows, id).await
                })
            })
            .await
        else {
            return;
        };
        let Some(run) = run else { return };
        if !allowed {
            // L-RUN-043: never started; the source is told why.
            return self
                .finish(&run, End::Failed, Some(Why::AgentGone), "")
                .await;
        }
        if let Some(look) = due.look {
            return self.look(&run, look).await;
        }
        // A job's page says what it has done: nothing else is carried
        // from one sitting to the next (specs/093 FR-019, FR-054).
        self.go(&run, due.words, due.request, String::new()).await;
    }

    /// A run with no model (specs/093 FR-025): its one call, made as
    /// the agent's own through the gate and the kernel, so every rule
    /// on it holds and the record keeps what it brought. A call that
    /// asked the person leaves the run waiting, as any run's does.
    async fn look(&self, run: &Run, look: super::Look) {
        use crate::core::agents::observe::{self, Back, Before};
        let k = &self.kernel;
        if self
            .audit(run, Logged::Attempted, "run started")
            .await
            .is_err()
        {
            return self.finish(run, End::Failed, Some(Why::Audit), "").await;
        }
        let Some(agent) = k.directory.agent(&run.agent.0) else {
            return self
                .finish(run, End::Failed, Some(Why::AgentGone), "")
                .await;
        };
        let Some((feature, action)) = crate::core::agents::resolve(k.registry, &look.tool) else {
            return self.finish(run, End::Failed, None, "").await;
        };
        let tool = observe::Tool::of(k.registry, feature, action, &look.args);
        if let Ok(Before::Go(place)) = k.gate_before(run, &tool).await {
            let who = Kernel::agent_in(run.agent.clone(), run.id);
            let limit = Duration::from_secs(k.settings.run_secs);
            let done = tokio::time::timeout(limit, k.act(&who, feature, action, look.args)).await;
            let back = match done {
                Ok(Ok(o)) => Back {
                    failed: false,
                    asked: observe::asked(&o.result),
                    line: false,
                    cut: false,
                    hold: true,
                    result: o.result,
                },
                Ok(Err(refused)) => Back {
                    failed: true,
                    asked: false,
                    line: false,
                    cut: false,
                    hold: false,
                    result: serde_json::Value::String(refused.message),
                },
                Err(_) => Back {
                    failed: true,
                    asked: false,
                    line: false,
                    cut: false,
                    hold: false,
                    result: serde_json::Value::String("the call ran out of time".into()),
                },
            };
            k.gate_after(&agent, run, &tool, place, back).await;
        }
        // A job's list becomes its one ask (specs/100).
        k.close_list(run).await;
        let id = run.id;
        let pending = k
            .in_tx(&run.owner, |rows| {
                Box::pin(async move { super::pending_ask(&rows, id).await })
            })
            .await
            .ok()
            .flatten();
        let end = match pending {
            Some(ask) => End::Waiting(ask),
            None => End::Finished,
        };
        self.finish(run, end, None, "").await;
    }

    async fn start_queued(&self, run: Run) {
        let k = &self.kernel;
        let now = k.now();
        let id = run.id;
        let agent = run.agent.0.clone();
        let moved = k
            .in_tx(&run.owner, |rows| {
                Box::pin(async move {
                    super::lock_agent(&rows, &agent).await?;
                    if super::busy(&rows, &agent).await? {
                        return Ok(0);
                    }
                    rows.execute(
                        "UPDATE runs SET state = 'running', started_at = $2 WHERE id = $1 AND state = 'queued'",
                        &[&id.0, &now],
                    )
                    .await
                })
            })
            .await;
        if moved != Ok(1) {
            return;
        }
        let Ok(Some(run)) = k.run_by_id(&run.owner, id).await else {
            return;
        };
        let feature = run
            .feature
            .as_deref()
            .and_then(|f| k.registry.iter().copied().find(|x| x.id == f));
        if !self.may_run(&run.owner, &run.agent, run.feature.as_deref()) {
            return self
                .finish(&run, End::Failed, Some(Why::AgentGone), "")
                .await;
        }
        let first = run.follows;
        let so_far = match first {
            // A job's page replaces it (specs/093 FR-054).
            Some(_) if run.source_kind == SourceKind::Job => String::new(),
            Some(first) => {
                let owner = run.owner.clone();
                k.in_tx(&owner, |rows| {
                    Box::pin(async move { entries(&rows, first).await })
                })
                .await
                .map(|e| so_far(&e))
                .unwrap_or_default()
            }
            None => String::new(),
        };
        let (words, request) = match (run.source_kind.background(), feature) {
            (None, _) => (FOLLOW_UP, String::new()),
            (Some(kind), Some(f)) => {
                // d19's guard: a later run of the same schedule started
                // since, so nothing starts; its notice waits.
                if kind == Background::Schedule {
                    let owner = run.owner.clone();
                    let (r, first) = (run.clone(), first.unwrap_or(run.id));
                    let later = k
                        .in_tx(&owner, |rows| {
                            Box::pin(async move {
                                let Some(f) = get(&rows, first).await? else {
                                    return Ok(true);
                                };
                                super::later_run(&rows, &f, Some(r.id)).await
                            })
                        })
                        .await
                        .unwrap_or(true);
                    if later {
                        return self.cancel(&run).await;
                    }
                }
                let Some(src) = f.runs else {
                    return self.cancel(&run).await;
                };
                let source = run.source.clone();
                match self
                    .with_source(&run.owner, f, move |cx| src.resume(cx, kind, source))
                    .await
                {
                    // A look the person said yes to: the read again,
                    // with no model.
                    Some(Some(Due {
                        look: Some(look), ..
                    })) => return self.look(&run, look).await,
                    Some(Some(due)) => (due.words, due.request),
                    // Nothing to resume: a job cancelled meanwhile.
                    _ => return self.cancel(&run).await,
                }
            }
            (Some(_), None) => return self.cancel(&run).await,
        };
        self.go(&run, words, request, so_far).await;
    }

    /// Ends a run that won't start after all: no runtime call, nothing
    /// posted, no source told.
    async fn cancel(&self, run: &Run) {
        let _ = self.kernel.cancel_run(&run.owner, run.id).await;
    }

    /// Does a run that is in progress: audited first, the runtime asked
    /// within the time limit, then ended from its record.
    async fn go(&self, run: &Run, words: Words, request: String, so_far: String) {
        let k = &self.kernel;
        if self
            .audit(run, Logged::Attempted, "run started")
            .await
            .is_err()
        {
            return self.finish(run, End::Failed, Some(Why::Audit), "").await;
        }
        let (Some(agent), Some(user)) = (
            k.directory.agent(&run.agent.0),
            k.directory.user(run.owner.as_str()),
        ) else {
            return self
                .finish(run, End::Failed, Some(Why::AgentGone), "")
                .await;
        };
        let kind = match run.source_kind {
            SourceKind::Job => sesh_core::identity::Kind::Job,
            _ => sesh_core::identity::Kind::ScheduledRun,
        };
        let req = RunRequest {
            run: run.id,
            owner: run.owner.clone(),
            agent: run.agent.clone(),
            identity: sesh_core::identity::block(&agent, &user, kind),
            now: sesh_core::identity::now(k.now().max(0) as u64, k.settings.zone.as_deref()),
            words,
            request,
            so_far,
            notices: k.notices(&run.owner, &run.agent).await,
            context: k
                .before_turn(&run.owner, run.id, "", false)
                .await
                .unwrap_or_default(),
            tools: self.tools(run, &agent).await,
        };
        let limit = Duration::from_secs(k.settings.run_secs);
        // A chat with the agent stops the run: its request to the runtime
        // is dropped, and the runtime's turn with it (specs/104 FR-001).
        let way = k.way_for(&run.agent);
        let made_way = way.notified();
        tokio::pin!(made_way);
        made_way.as_mut().enable();
        let ran = tokio::select! {
            r = tokio::time::timeout(limit, self.runtime.run(&req)) => Some(r),
            () = &mut made_way => None,
        };
        // After the turn, before it ends: the features' hooks.
        k.after_turn(&run.owner, run.id).await;
        let ran = match ran {
            Some(r) => r,
            None => {
                // What a job listed before it made way is put to the
                // person as one ask, as when it replies (specs/100); a
                // change it asked for still waits for the person's yes.
                k.close_list(run).await;
                let id = run.id;
                let pending = k
                    .in_tx(&run.owner, |rows| {
                        Box::pin(async move { super::pending_ask(&rows, id).await })
                    })
                    .await
                    .ok()
                    .flatten();
                k.reads.forget(run.id.0);
                let end = pending.map_or(End::MadeWay, End::Waiting);
                return self.finish(run, end, None, "").await;
            }
        };
        let (end, why, text) = match ran {
            Err(_) => (End::Limit, None, String::new()),
            Ok(Err(RuntimeFailed)) => (End::Failed, Some(Why::Runtime), String::new()),
            Ok(Ok(reply)) => {
                // A job's list becomes its one ask (specs/100).
                k.close_list(run).await;
                let id = run.id;
                let pending = k
                    .in_tx(&run.owner, |rows| {
                        Box::pin(async move { super::pending_ask(&rows, id).await })
                    })
                    .await
                    .ok()
                    .flatten();
                // Else a login it asked for and nobody has provided.
                let login = match pending {
                    Some(_) => None,
                    None => k
                        .deliveries(&run.owner, run.id)
                        .await
                        .into_iter()
                        .find(|d| d.kind == crate::core::effects::DeliveryKind::Login)
                        .map(|d| super::handle::login_key(&d.feature, &d.key)),
                };
                match (pending, login) {
                    (Some(ask), _) => (End::Waiting(ask), None, reply.text),
                    (None, Some(login)) => (End::Waiting(login), None, reply.text),
                    (None, None) => (End::Finished, None, reply.text),
                }
            }
        };
        // Its links checked as a chat's are, then what it read forgotten
        // (specs/090 FR-001, FR-003).
        let mut pages = crate::core::links::pages::Pages::new(
            run.owner.clone(),
            Some(run.agent.clone()),
            run.id,
        );
        let text = k.checked_reply(&mut pages, &text).await;
        k.reads.forget(run.id.0);
        self.finish(run, end, why, &text).await;
    }

    /// Ends `run` with `end`: unless it was cancelled meanwhile, its
    /// source is told, and its result is kept to be posted (with its
    /// effects) or its effects dropped.
    async fn finish(&self, run: &Run, end: End, why: Option<Why>, reply: &str) {
        let k = &self.kernel;
        let now = k.now();
        let (id, e) = (run.id, end.clone());
        // A job's status covers every run of it; any other run's, its own.
        let job = (run.source_kind == SourceKind::Job).then(|| run.source.clone());
        let ended = k
            .in_tx(&run.owner, |rows| {
                Box::pin(async move {
                    let moved = super::end(&rows, id, &e, why, now).await?;
                    let record = match job {
                        Some(g) => entries_of(&rows, SourceKind::Job, &g, None).await?,
                        None => entries(&rows, id).await?,
                    };
                    Ok((moved, record))
                })
            })
            .await;
        let Ok((true, record)) = ended else {
            // Cancelled meanwhile: it changes nothing afterwards.
            return;
        };
        let status = Status::of(&record);
        let made_way = end == End::MadeWay;
        let posting = match (run.source_kind.background(), run.feature.as_deref()) {
            (None, _) => Posting::Post,
            (Some(kind), Some(feature)) => {
                let f = k.registry.iter().copied().find(|x| x.id == feature);
                match f.and_then(|f| f.runs.map(|s| (f, s))) {
                    Some((f, src)) => {
                        let told = Ended {
                            run: run.id,
                            kind,
                            id: run.source.clone(),
                            end: end.clone(),
                            why,
                            changed: status.changed(),
                            reply: reply.trim().to_string(),
                        };
                        self.tell(&run.owner, f, src, told).await
                    }
                    None => Posting::Nothing,
                }
            }
            (Some(_), None) => Posting::Nothing,
        };
        // A run that made way for a chat posts nothing (FR-002, FR-003).
        let posting = if made_way { Posting::Nothing } else { posting };
        let said = match &posting {
            Posting::Own(o) => o.body.as_deref().unwrap_or(reply),
            _ => reply,
        };
        let text = match said.trim() {
            "" => status.text(&end),
            r => format!("{}\n\n{r}", status.text(&end)),
        };
        let text = match &posting {
            Posting::Own(o) => format!("{}\n{text}", o.line.text()),
            _ => text,
        };
        let post = !matches!(posting, Posting::Nothing);
        let rings = matches!(posting, Posting::PostRinging(_));
        // A card the source puts first among what rides on the result.
        let first = match (&posting, run.feature.as_deref()) {
            (
                Posting::PostWith(c)
                | Posting::PostRinging(c)
                | Posting::Own(super::source::Own { card: Some(c), .. }),
                Some(feature),
            ) => k
                .card_decl(feature, c.card)
                .map(|_| {
                    let d = crate::core::effects::Delivery {
                        kind: crate::core::effects::DeliveryKind::Show,
                        feature: feature.to_string(),
                        key: crate::core::effects::card_key(c),
                    };
                    serde_json::json!([d.to_json()]).to_string()
                })
                .unwrap_or_else(|| "[]".into()),
            _ => "[]".into(),
        };
        let _ = k
            .in_tx(&run.owner, |rows| {
                Box::pin(async move {
                    if post {
                        rows.execute(
                            "UPDATE runs SET post = true, result = $2, rings = $4, \
                             effects = $3::text::jsonb || (SELECT coalesce(jsonb_agg(e ORDER BY n), \
                             '[]'::jsonb) FROM jsonb_array_elements(effects) WITH ORDINALITY AS x(e, n) \
                             WHERE NOT $3::text::jsonb @> jsonb_build_array(e)) WHERE id = $1",
                            &[&id.0, &text, &first, &rings],
                        )
                        .await
                    } else {
                        // Nothing is posted: the run's effects are dropped.
                        rows.execute(
                            "UPDATE runs SET effects = '[]'::jsonb WHERE id = $1",
                            &[&id.0],
                        )
                        .await
                    }
                })
            })
            .await;
        let outcome = match end {
            End::Failed => Logged::Failed,
            _ => Logged::Allowed,
        };
        let reason = match why {
            Some(w) => format!("run ended: {}, {}", end.as_str(), w.as_str()),
            None => format!("run ended: {}", end.as_str()),
        };
        let _ = self.audit(run, outcome, &reason).await;
    }

    async fn tell(
        &self,
        owner: &Owner,
        f: &'static Feature,
        src: &'static dyn RunSource,
        e: Ended,
    ) -> Posting {
        self.with_source(owner, f, move |cx| src.ended(cx, e))
            .await
            .unwrap_or(Posting::Nothing)
    }

    /// A run's audit row: ids only (L-AUD-036, L-CNT-016): never the
    /// request, the reply, a name or a title.
    async fn audit(&self, run: &Run, outcome: Logged, reason: &str) -> Result<(), ()> {
        let mut row = Row::new(Who::Core, outcome);
        row.agent = Some(run.agent.0.clone());
        row.owner = Some(run.owner.0.clone());
        row.run = Some(run.id.0);
        row.feature = Some(run.feature.clone().unwrap_or_else(|| "chat".into()));
        row.action = Some("run".into());
        row.args = json!({"id": run.source_kind.as_str(), "ref": run.id.0});
        row.reason = Some(format!(
            "{reason} ({})",
            match &run.started_by {
                super::StartedBy::Answer { .. } => "answer",
                _ => run.source_kind.as_str(),
            }
        ));
        row.call = Some(format!("run-{}", run.id.0));
        self.kernel.audit.write(&row).await.map_err(|_| ())
    }

    // -- Start-up ---------------------------------------------------------------

    /// At start-up: approved calls a restart cut off end unknown, runs it
    /// cut off end failed as interrupted (their sources told) and are never
    /// run again, and deferred work it cut off is due again.
    pub async fn recover(&self) -> Result<usize, data::Error> {
        let k = &self.kernel;
        k.recover().await?;
        k.recover_deferred().await?;
        let cut = k.recover_runs(false, None).await?;
        self.cut_off(&cut).await;
        Ok(cut.len())
    }

    /// Tells the sources of runs cut off, and keeps or drops their results.
    async fn cut_off(&self, cut: &[Run]) {
        let k = &self.kernel;
        for run in cut {
            let (Some(kind), Some(feature)) =
                (run.source_kind.background(), run.feature.as_deref())
            else {
                continue;
            };
            let Some(f) = k.registry.iter().copied().find(|x| x.id == feature) else {
                continue;
            };
            let Some(src) = f.runs else { continue };
            let told = Ended {
                run: run.id,
                kind,
                id: run.source.clone(),
                end: End::Failed,
                why: Some(Why::Interrupted),
                changed: false,
                reply: String::new(),
            };
            if matches!(self.tell(&run.owner, f, src, told).await, Posting::Nothing) {
                let id = run.id;
                let _ = k
                    .in_tx(&run.owner, |rows| {
                        Box::pin(async move {
                            rows.execute(
                                "UPDATE runs SET effects = '[]'::jsonb WHERE id = $1",
                                &[&id.0],
                            )
                            .await
                        })
                    })
                    .await;
            } else {
                let status = k
                    .status(&run.owner, run.id)
                    .await
                    .unwrap_or(Status::of(&[]));
                let (id, text) = (run.id, status.text(&End::Failed));
                let _ = k
                    .in_tx(&run.owner, |rows| {
                        Box::pin(async move {
                            rows.execute(
                                "UPDATE runs SET post = true, result = $2 WHERE id = $1",
                                &[&id.0, &text],
                            )
                            .await
                        })
                    })
                    .await;
            }
        }
    }
}
