//! The scheduler (contract §6; ADR 0043 d7, d19): the part of the core
//! that starts the runs no message starts, a peer of the chat relay.
//!
//! - What is due comes from the features that declare a source
//!   ([`RunSource`]), asked once per owner, and from the follow-up runs
//!   an answer queued (d19). Follow-ups go first.
//! - Which runs an agent is in is decided in `runs::slot` (specs/117,
//!   ADR 0111): a pass claims each due run's place there, and no run is
//!   in progress that has none. The scheduler keeps no note of its own
//!   of which agent has a run.
//! - One pass ([`Scheduler::pass`]): it posts what waits, claims what
//!   is due, starts each claimed run on its own and waits for none, so
//!   one long run never holds up another (specs/104 FR-004). The
//!   gateway's loop makes it and drops what it returns; a test makes
//!   the same pass and waits for its runs ([`Passed::settled`]).
//! - A run is started only for an agent that is still its owner's and
//!   still granted the feature; otherwise it ends failed, the runtime is
//!   not called, and the source is told why.
//! - Each run is audited before and after with ids only. Its turn is
//!   the turn's ([`super::turn`], specs/114): the scheduler hands it the
//!   source's fixed words, the request and the record so far, and the
//!   tools a job's step names, and keeps the reply's checked text. What
//!   the gateway says first, asking the runtime, checking the reply and
//!   the steps after it are not done here.
//! - A run past its time limit is cut short (`End::Limit`), not failed;
//!   one that gave way to a chat ends `End::MadeWay`. A run whose own
//!   task broke ends failed as interrupted, alone.
//! - The end and the status line come from the record. The source says
//!   whether the result is posted; if not, the run's effects are dropped.
//! - At start-up, runs a restart cut off end failed and are never run
//!   again ([`Scheduler::recover`]).

use super::post::Chats;
use super::slot::Room;
use super::source::{Due, Ended, Posting, RunSource, Runs, Why};
use super::status::{Status, so_far};
use super::turn::{Asked, Turns};
use super::{BY_SOURCE, End, NewRun, Run, entries, entries_of, get, insert};
use crate::audit::{Entry as Row, Outcome as Logged, Who};
use crate::cx::{Actor, AgentId, Cx, Open, Owner};
use crate::data::{self, Scope};
use crate::declare::{Feature, Words};
use crate::kernel::Kernel;
use futures_util::future::BoxFuture;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// What the core tells the agent at the start of an answer's run that
/// follows a chat's run.
pub const FOLLOW_UP: Words = Words::new(
    "Your owner answered a request you made earlier in this chat, and nobody is in the chat \
     right now. The notices say what came of it, and the record says what you had done. \
     Carry on from there, then reply with what your owner should read when they come back.",
);

pub use super::turn::RunRequest;

pub use crate::seams::runtime::Runtime;
/// What a test's script of a runtime answers (the test kit's).
#[cfg(any(test, feature = "testing"))]
pub use crate::testing::fakes::{Reply, RuntimeFailed};

/// What one pass of the scheduler did, once its runs have settled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tick {
    /// Runs started (including those that ended at once, refused).
    pub started: usize,
    pub posted: usize,
}

/// One pass, made: what it started may still be in progress.
pub struct Passed {
    /// Runs started (including those that ended at once, refused).
    pub started: usize,
    /// What the pass itself posted.
    posted: usize,
    /// Each started run's watcher, and what was posted when it settled.
    runs: Vec<tokio::task::JoinHandle<usize>>,
}

impl Passed {
    /// Waits for every run this pass started to settle (ended, and what
    /// could be posted then posted): what the pass and its runs did.
    pub async fn settled(self) -> Tick {
        let mut posted = self.posted;
        for run in self.runs {
            posted += run.await.unwrap_or(0);
        }
        Tick {
            started: self.started,
            posted,
        }
    }
}

/// One run to start.
enum Work {
    /// A follow-up run an answer queued.
    Queued(Run),
    /// A run a source made due.
    Due(Owner, &'static Feature, Due),
}

/// A run a pass claimed: its row is in progress, its work still to do.
pub(super) enum Claimed {
    /// A source's run, with what the source made due.
    Due(Run, Due),
    /// A follow-up run an answer queued.
    Queued(Run),
}

impl Claimed {
    pub(super) fn run(&self) -> &Run {
        match self {
            Claimed::Due(run, _) | Claimed::Queued(run) => run,
        }
    }
}

/// What came of claiming one run.
enum Claim {
    /// Its agent had no place for it: nothing written, it waits.
    NoPlace,
    /// Started and ended at once: its agent may not do it.
    Ended,
    Run(Box<Claimed>),
}

pub struct Scheduler {
    pub(crate) kernel: Arc<Kernel>,
    /// Where a background run's turn is made.
    turns: Turns,
    pub(crate) chats: Arc<dyn Chats>,
    /// One pass at a time, whoever asks for it.
    passing: tokio::sync::Mutex<()>,
    /// How many passes have ended.
    passed: tokio::sync::watch::Sender<u64>,
    /// Each run the scheduler started, by id, once it has settled.
    settled_runs: tokio::sync::broadcast::Sender<i64>,
    /// One posting of what waits at a time: two runs that end together
    /// post each result once.
    pub(super) posting: tokio::sync::Mutex<()>,
}

impl Scheduler {
    pub fn new(kernel: Arc<Kernel>, runtime: Arc<dyn Runtime>, chats: Arc<dyn Chats>) -> Scheduler {
        Scheduler {
            turns: Turns::new(kernel.clone(), runtime),
            kernel,
            chats,
            passing: tokio::sync::Mutex::new(()),
            passed: tokio::sync::watch::Sender::new(0),
            settled_runs: tokio::sync::broadcast::Sender::new(256),
            posting: tokio::sync::Mutex::new(()),
        }
    }

    /// The runs the scheduler started, each by id once it has settled
    /// (ended, and what could be posted then posted): subscribed to
    /// before a run is given what it waits for.
    pub fn settled_runs(&self) -> tokio::sync::broadcast::Receiver<i64> {
        self.settled_runs.subscribe()
    }

    /// The one pass (specs/117 FR-024): post what waits, claim what is
    /// due ([`Scheduler::claims`]), and start each claimed run on its
    /// own, without waiting for any. Each run, once ended, posts what
    /// waits. The gateway's loop drops what this returns; whoever wants
    /// the runs' end waits on [`Passed::settled`].
    pub async fn pass(self: &Arc<Self>) -> Passed {
        let (posted, started, claimed) = self.claims().await;
        let mut runs = vec![];
        for c in claimed {
            let s = self.clone();
            let id = c.run().id;
            let run = tokio::spawn({
                let s = s.clone();
                async move {
                    s.run(c).await;
                    s.post_pending().await
                }
            });
            runs.push(tokio::spawn(async move {
                let posted = match run.await {
                    Ok(posted) => posted,
                    Err(_) => {
                        // A run that broke the gateway's own code ends
                        // failed, as a restart would end it, and alone:
                        // its agent's other runs go on (FR-026).
                        if let Ok(cut) = s.kernel.recover_runs(Some(id)).await {
                            s.cut_off(&cut).await;
                        }
                        s.post_pending().await
                    }
                };
                // Nobody may be listening.
                let _ = s.settled_runs.send(id.0);
                posted
            }));
        }
        Passed {
            started,
            posted,
            runs,
        }
    }

    /// A pass's first half, one at a time whoever asks: what waits is
    /// posted, each run that is due is claimed (its row in progress, or
    /// ended at once), and what the sources said meanwhile is posted.
    /// What was posted, how many runs started, and the claimed runs
    /// still to do.
    pub(super) async fn claims(&self) -> (usize, usize, Vec<Claimed>) {
        let _one = self.passing.lock().await;
        let posted = self.post_pending().await;
        let (mut started, mut claimed) = (0, vec![]);
        for w in self.due_now().await {
            match self.claim(w).await {
                Claim::NoPlace => {}
                Claim::Ended => started += 1,
                Claim::Run(c) => {
                    started += 1;
                    claimed.push(*c);
                }
            }
        }
        // What a source said as it was asked (a schedule that ended on
        // its date, say) is posted by the pass that asked it.
        let posted = posted + self.post_pending().await;
        self.passed.send_modify(|n| *n += 1);
        (posted, started, claimed)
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

    /// What a pass tries to start: queued follow-ups first, oldest
    /// first, then each owner's sources' due work in the order given.
    /// For each agent no more than it has places free, and nothing it
    /// already has a run for (specs/117 FR-009, FR-010). A hint: the
    /// claim decides.
    async fn due_now(&self) -> Vec<Work> {
        let k = &self.kernel;
        // Each agent's room, read once and counted down as work is picked.
        let mut rooms: HashMap<String, Room> = HashMap::new();
        let mut work = vec![];
        for run in self.queued().await.unwrap_or_default() {
            let at = (run.feature.clone(), run.source.clone());
            if self.picked(&mut rooms, &run.owner, &run.agent, at).await {
                work.push(Work::Queued(run));
            }
        }
        let now = k.now();
        for name in k.directory.owners() {
            let owner = Owner(name);
            for f in k.registry.iter().copied() {
                let Some(src) = f.background.runs.map(|r| r.source) else {
                    continue;
                };
                let due = self
                    .with_source(&owner, f, move |cx| src.due(cx, now))
                    .await
                    .unwrap_or_default();
                for d in due {
                    if !crate::deferred::item_id(&d.id) {
                        continue;
                    }
                    let at = (Some(f.id.to_string()), d.id.clone());
                    if self.picked(&mut rooms, &owner, &d.agent, at).await {
                        work.push(Work::Due(owner.clone(), f, d));
                    }
                }
            }
        }
        work
    }

    /// Whether a pass picks the piece of work `at` for `agent`: the
    /// agent has a place free and no run for it. Picking takes the
    /// place in `rooms`.
    async fn picked(
        &self,
        rooms: &mut HashMap<String, Room>,
        owner: &Owner,
        agent: &AgentId,
        at: (Option<String>, String),
    ) -> bool {
        let k = &self.kernel;
        if !rooms.contains_key(&agent.0) {
            let room = k.places.room(k, owner, agent).await;
            rooms.insert(agent.0.clone(), room);
        }
        let Some(room) = rooms.get_mut(&agent.0) else {
            return false;
        };
        if room.free == 0 || room.at.contains(&at) {
            return false;
        }
        room.free -= 1;
        room.at.insert(at);
        true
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
        let src = f.background.runs?.source;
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
            let offered = crate::agents::offered(&[g], agent, false);
            for a in g.offers.actions {
                if !offered.iter().any(|o| o.actions.contains_key(a.id)) {
                    continue;
                }
                let name = crate::agents::tool_name(g.id, a.id);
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
            out.push(crate::agents::EXECUTE.to_string());
        }
        Some(out)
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
        T: Send,
        F: for<'a, 'c> FnOnce(&'a mut Cx<'c>) -> BoxFuture<'a, Result<T, crate::cx::Refusal>>
            + Send,
    {
        let actor = Actor::Core {
            owner: owner.clone(),
        };
        self.kernel
            .with_cx(Open::kept(f, owner, &actor), call)
            .await
            .ok()
    }

    // -- Starting a run -------------------------------------------------------

    /// Claims `w`'s run: in one transaction its agent's place is asked
    /// for (`runs::slot`) and, given one, the run's row is in progress.
    async fn claim(&self, w: Work) -> Claim {
        match w {
            Work::Due(owner, f, due) => self.claim_due(owner, f, due).await,
            Work::Queued(run) => self.claim_queued(run).await,
        }
    }

    /// Does a claimed run to its end: a look or a turn.
    pub(super) async fn run(&self, c: Claimed) {
        match c {
            Claimed::Due(run, due) => match due.look {
                Some(look) => self.look(&run, look).await,
                // Work done in sittings says what it has done on its
                // own page: nothing else is carried from one sitting to
                // the next (specs/093 FR-019, FR-054).
                None => self.go(&run, due.words, due.request, String::new()).await,
            },
            Claimed::Queued(run) => self.run_queued(run).await,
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

    async fn claim_due(&self, owner: Owner, f: &'static Feature, due: Due) -> Claim {
        let k = &self.kernel;
        let now = k.now();
        let allowed = self.may_run(&owner, &due.agent, Some(f.id));
        let (o, a, id, chat) = (
            owner.0.clone(),
            due.agent.0.clone(),
            due.id.clone(),
            due.chat.clone(),
        );
        let places = k.places.clone();
        let Ok(run) = k
            .in_tx(&owner, |rows| {
                Box::pin(async move {
                    let new = NewRun {
                        owner: &o,
                        agent: &a,
                        started_by: BY_SOURCE,
                        source: &id,
                        feature: Some(f.id),
                        chat: chat.as_deref(),
                        ask: None,
                        follows: None,
                        state: "queued",
                        now,
                    };
                    // In progress only if its agent has a place for it
                    // (`runs::slot`); a run that may not start is kept
                    // only to end failed.
                    let id = if allowed {
                        places.start(&rows, &new).await?
                    } else {
                        Some(insert(&rows, &new).await?)
                    };
                    match id {
                        Some(id) => get(&rows, id).await,
                        None => Ok(None),
                    }
                })
            })
            .await
        else {
            return Claim::NoPlace;
        };
        let Some(run) = run else {
            return Claim::NoPlace;
        };
        if !allowed {
            // L-RUN-043: never started; the source is told why.
            self.finish(&run, End::Failed, Some(Why::AgentGone), "")
                .await;
            return Claim::Ended;
        }
        Claim::Run(Box::new(Claimed::Due(run, due)))
    }

    /// A run with no model (specs/093 FR-025): its one call, made as
    /// the agent's own through the gate and the kernel, so every rule
    /// on it holds and the record keeps what it brought. A call that
    /// asked the person leaves the run waiting, as any run's does.
    async fn look(&self, run: &Run, look: super::Look) {
        use crate::agents::observe::{self, Made};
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
        let Some((feature, action)) = crate::agents::resolve(k.registry, &look.tool) else {
            return self.finish(run, End::Failed, None, "").await;
        };
        // The gate's one call (specs/117 FR-017): the look takes its
        // place, is labelled and is kept as any call of the agent's is.
        // It has no reader but the record, so nothing is written from
        // what the gate gives back; with calls closed it is not made.
        let tool = observe::Tool::of(k.registry, feature, action, &look.args);
        let written = look.args.to_string();
        let who = Kernel::agent_in(run.agent.clone(), run.id);
        let limit = Duration::from_secs(k.settings.run_secs);
        let make = async {
            let done = tokio::time::timeout(limit, k.act(&who, feature, action, look.args)).await;
            Some(match done {
                Ok(Ok(o)) => Made::of(o),
                Ok(Err(refused)) => Made::failed(refused.message),
                Err(_) => Made::failed("the call ran out of time".into()),
            })
        };
        let _ = k.gated(&agent, run, &tool, None, &written, make).await;
        // What it listed becomes its one ask (specs/100).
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

    async fn claim_queued(&self, run: Run) -> Claim {
        let k = &self.kernel;
        let now = k.now();
        let id = run.id;
        let (places, queued) = (k.places.clone(), run.clone());
        let moved = k
            .in_tx(&run.owner, |rows| {
                Box::pin(async move { places.start_queued(&rows, &queued, now).await })
            })
            .await;
        if moved != Ok(true) {
            return Claim::NoPlace;
        }
        match k.run_by_id(&run.owner, id).await {
            Ok(Some(run)) => Claim::Run(Box::new(Claimed::Queued(run))),
            // In progress with nobody to do it: as a restart finds one.
            _ => Claim::NoPlace,
        }
    }

    /// A claimed follow-up run: what it carries on from, then its look
    /// or its turn.
    async fn run_queued(&self, run: Run) {
        let k = &self.kernel;
        let declared = k.runs_of(&run);
        if !self.may_run(&run.owner, &run.agent, run.feature.as_deref()) {
            return self
                .finish(&run, End::Failed, Some(Why::AgentGone), "")
                .await;
        }
        let first = run.follows;
        let so_far = match first {
            // A sitting's own page replaces it (specs/093 FR-054).
            Some(_) if declared.is_some_and(|(_, r)| r.sittings.is_some()) => String::new(),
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
        let (words, request) = match (run.feature.as_deref(), declared) {
            (None, _) => (FOLLOW_UP, String::new()),
            (Some(_), Some((f, runs))) => {
                // d19's guard: a later run for the same id started
                // since, so nothing starts; its notice waits.
                if runs.latest_only {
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
                let src = runs.source;
                let source = run.source.clone();
                match self
                    .with_source(&run.owner, f, move |cx| src.resume(cx, source))
                    .await
                {
                    // A look the person said yes to: the read again,
                    // with no model.
                    Some(Some(Due {
                        look: Some(look), ..
                    })) => return self.look(&run, look).await,
                    Some(Some(due)) => (due.words, due.request),
                    // Nothing to resume: cancelled meanwhile.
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
        // The turn: what the gateway says first, the runtime asked and
        // its reply checked (`runs::turn`). What is a background run's
        // stays here: the tools it may name, its time limit, making
        // way for a chat, a job's list, and which end its record means.
        let Some(agent) = k.directory.agent(&run.agent.0) else {
            return self
                .finish(run, End::Failed, Some(Why::AgentGone), "")
                .await;
        };
        let asked = Asked::Background {
            words,
            request,
            so_far,
            tools: self.tools(run, &agent).await,
        };
        // A chat that already waits for the agent: the run gives way
        // before its turn begins, so nothing the agent is told once is
        // spent on a turn nobody hears (specs/117 FR-005).
        let gives_way = k.places.gives_way(&run.agent);
        tokio::pin!(gives_way);
        if futures_util::poll!(gives_way.as_mut()).is_ready() {
            return self.finish(run, End::MadeWay, None, "").await;
        }
        let Ok(mut turn) = self.turns.begin(run, asked).await else {
            return self
                .finish(run, End::Failed, Some(Why::AgentGone), "")
                .await;
        };
        let limit = Duration::from_secs(k.settings.run_secs);
        // A chat that waits for the agent stops the run: its request to
        // the runtime is dropped, and the runtime's turn with it
        // (specs/104 FR-001). One that began to wait while the turn was
        // begun is seen first, and the runtime is not asked.
        let ran = tokio::select! {
            biased;
            () = &mut gives_way => None,
            r = tokio::time::timeout(limit, turn.text()) => Some(r),
        };
        // After the turn, before it ends: the features' hooks, and what
        // the reply lost, audited.
        turn.close().await;
        let ran = match ran {
            Some(r) => r,
            None => {
                // What it listed before it made way is put to the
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
                let end = pending.map_or(End::MadeWay, End::Waiting);
                return self.finish(run, end, None, "").await;
            }
        };
        let (end, why, text) = match ran {
            Err(_) => (End::Limit, None, String::new()),
            Ok(Err(_)) => (End::Failed, Some(Why::Runtime), String::new()),
            Ok(Ok(text)) => {
                // What it listed becomes its one ask (specs/100).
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
                        .find(|d| d.kind == crate::effects::DeliveryKind::Login)
                        .map(|d| super::handle::login_key(&d.feature, &d.key)),
                };
                match (pending, login) {
                    (Some(ask), _) => (End::Waiting(ask), None, text),
                    (None, Some(login)) => (End::Waiting(login), None, text),
                    (None, None) => (End::Finished, None, text),
                }
            }
        };
        self.finish(run, end, why, &text).await;
    }

    /// Ends `run` with `end`: unless it was cancelled meanwhile, its
    /// source is told, and its result is kept to be posted (with its
    /// effects) or its effects dropped.
    async fn finish(&self, run: &Run, end: End, why: Option<Why>, reply: &str) {
        let k = &self.kernel;
        let (reads, places, now) = (k.reads.clone(), k.places.clone(), k.now());
        let (id, e) = (run.id, end.clone());
        // The status of work done in sittings covers every sitting of
        // it; any other run's, its own.
        let work = k.sittings_of(run).map(|(f, _)| (f.id, run.source.clone()));
        let ended = k
            .in_tx(&run.owner, |rows| {
                Box::pin(async move {
                    let moved =
                        super::ending::end(&reads, &places, &rows, id, &e, why, now).await?;
                    let record = match work {
                        Some((feature, of)) => entries_of(&rows, feature, &of, None).await?,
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
        let posting = match (run.feature.as_deref(), k.runs_of(run)) {
            (None, _) => Posting::Post,
            (Some(_), Some((f, runs))) => {
                let told = Ended {
                    run: run.id,
                    id: run.source.clone(),
                    end: end.clone(),
                    why,
                    changed: status.changed(),
                    reply: reply.trim().to_string(),
                };
                self.tell(&run.owner, f, runs, told).await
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
                    let d = crate::effects::Delivery {
                        kind: crate::effects::DeliveryKind::Show,
                        feature: feature.to_string(),
                        key: crate::effects::card_key(c),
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
        // The day's ledger: a background run that told the person
        // something or changed something (specs/119 FR-041).
        if let Some((f, runs)) = k.runs_of(run) {
            let src = runs.source;
            let of = run.source.clone();
            let name = self
                .with_source(&run.owner, f, move |cx| src.named(cx, of))
                .await
                .flatten();
            if let Some(e) = super::ending::ledger(
                k.registry,
                now,
                (runs.called.clone(), name),
                &end,
                post,
                &record,
                said,
            ) {
                k.run_ended(&run.owner, &run.agent, Some(run), e).await;
            }
        }
        let outcome = match end {
            End::Failed => Logged::Failed,
            _ => Logged::Allowed,
        };
        let reason = match why {
            Some(w) => format!("run ended: {}, {}", end.as_str(), w.as_str()),
            None => format!("run ended: {}", end.as_str()),
        };
        // The run has ended whatever comes of its row.
        self.kernel
            .audit
            .note(&Self::audit_row(run, outcome, &reason))
            .await;
    }

    async fn tell(
        &self,
        owner: &Owner,
        f: &'static Feature,
        runs: &'static Runs,
        e: Ended,
    ) -> Posting {
        let src: &'static dyn RunSource = runs.source;
        self.with_source(owner, f, move |cx| src.ended(cx, e))
            .await
            .unwrap_or(Posting::Nothing)
    }

    /// A run's audit row: ids only (L-AUD-036, L-CNT-016): never the
    /// request, the reply, a name or a title.
    fn audit_row(run: &Run, outcome: Logged, reason: &str) -> Row {
        let mut row = Row::new(Who::Core, outcome);
        row.agent = Some(run.agent.0.clone());
        row.owner = Some(run.owner.0.clone());
        row.run = Some(run.id.0);
        row.feature = Some(run.about().to_string());
        row.action = Some("run".into());
        row.args = json!({"id": run.about(), "ref": run.id.0});
        row.reason = Some(format!(
            "{reason} ({})",
            match &run.started_by {
                super::StartedBy::Answer { .. } => super::BY_ANSWER,
                _ => run.about(),
            }
        ));
        row.call = Some(format!("run-{}", run.id.0));
        row
    }

    /// Writes a run's row that what follows waits on (its start).
    async fn audit(&self, run: &Run, outcome: Logged, reason: &str) -> Result<(), ()> {
        self.kernel
            .audit
            .write(&Self::audit_row(run, outcome, reason))
            .await
            .map_err(|_| ())
    }

    // -- Start-up ---------------------------------------------------------------

    /// At start-up: approved calls a restart cut off end unknown, runs it
    /// cut off end failed as interrupted (their sources told) and are never
    /// run again, and deferred work it cut off is due again.
    pub async fn recover(&self) -> Result<usize, data::Error> {
        let k = &self.kernel;
        k.recover().await?;
        k.recover_deferred().await?;
        let cut = k.recover_runs(None).await?;
        self.cut_off(&cut).await;
        Ok(cut.len())
    }

    /// Tells the sources of runs cut off, and keeps or drops their results.
    async fn cut_off(&self, cut: &[Run]) {
        let k = &self.kernel;
        for run in cut {
            let Some((f, src)) = k.runs_of(run) else {
                continue;
            };
            let told = Ended {
                run: run.id,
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
