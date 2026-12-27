//! What a handler holds and what it returns (specs/037 contract §4, §7).
//!
//! A handler holds the owner, the actor, the rows, `later`, and one handle
//! for each thing the core owns that a feature declares into: the
//! outside services, the secret store, the model channel, the index and
//! file references. Each handle is narrowed to what the feature declared:
//! an undeclared host, credential, purpose or kind is refused, and a
//! feature that declared none gets a handle that refuses everything. A
//! handler returns its effects in its [`Outcome`]; the core delivers them
//! (`core/effects`).
//!
//! A context is opened in one place (ADR 0107 d3): [`Kernel::with_cx`]
//! takes the owner's transaction, builds the context, runs the code,
//! commits or rolls back, and wakes the deferred worker when work was
//! added and kept. A context for another feature inside an open
//! transaction comes from [`Within::cx`], and shares its record of work
//! added. Nothing else can build one: the constructor is this module's.

use super::data::{self, Rows, Scope};
use super::declare::{Feature, Words};
use super::kernel::Kernel;
use futures_util::future::BoxFuture;
use serde_json::Value;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// One person: every row, call and card is someone's (ADR 0022).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Owner(pub String);

impl Owner {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// An agent's id: its `name` in the agents file (ADR 0031).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AgentId(pub String);

/// A run's id (contract §6): a row of the core's `runs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RunId(pub i64);

/// The grant that opened a card: its id, never its secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant(pub String);

/// Who starts an action (contract §4). The owner is derived from this,
/// never from an action's arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Actor {
    /// An agent's tool call, in one of its runs; its changes may ask.
    Agent { agent: AgentId, run: RunId },
    /// The person, on a card or a page opened by a grant bound to them.
    Person { owner: Owner, via: Grant },
    /// The operator, with the admin token on the admin port, acting for
    /// the owner their command names (checked against the users file).
    Operator { owner: Owner },
    /// The core itself, for one owner: a hook, deferred work, the
    /// scheduler. Work across owners never runs as an action.
    Core { owner: Owner },
}

/// All a handler holds (contract §4).
pub struct Cx<'a> {
    pub owner: &'a Owner,
    pub actor: &'a Actor,
    /// The kernel's clock when the action began, in seconds.
    pub now: i64,
    /// The run an agent's call or a hook is in: its id and what started
    /// it. `None` for a person, the operator, or the core's own work.
    pub run: Option<RunOf>,
    /// The agent this is for: the calling agent, a hook's run's agent, or
    /// the agent a card was put up for. Its id, and the name the person
    /// knows it by (`Agent::shown`).
    pub agent: Option<AgentOf>,
    /// The feature's own section of the gateway's settings.
    pub settings: Section<'a>,
    /// The action's one transaction, bound to `owner` (contract §5).
    pub rows: Rows<'a>,
    /// Deferred work, added in the same transaction (contract §10).
    pub later: Later<'a>,
    /// Its declared outside services' hosts, replies read under a limit.
    pub outside: Http<'a>,
    /// Its declared credentials, for this owner.
    pub secrets: Secrets<'a>,
    /// Its declared purposes on the model channel, for this owner.
    pub model: Model<'a>,
    /// The index: its declared kinds, this owner's items.
    pub index: Index<'a>,
    /// File references: issued for its own files, resolved for the agent.
    pub files: Files<'a>,
    /// What the person chose while answering the ask whose stored call
    /// this is (`Prompt::choices`, empty when it offers none); `None` for
    /// any other call, so `Some` is the person's yes ([`Cx::on_yes`]).
    /// Never from the arguments.
    pub chosen: Option<Chosen>,
    /// The person's answer to a service's confirmation, when this call is
    /// its repeat: `cx.mcp` sends it with the one tool call it was asked
    /// of. Only the kernel sets it.
    pub(crate) confirmed: Option<super::mcp_out::Confirmed>,
    feature: &'static Feature,
    k: &'a Kernel,
    /// Set when deferred work is added in this transaction.
    added: Arc<AtomicBool>,
    /// The mark an ask's reader left ([`Cx::see`]).
    saw: std::sync::Mutex<Option<String>>,
    /// Nothing this context writes is kept (a read, a check, a card's
    /// draw): its transaction is rolled back, so it changes no file.
    reads: bool,
}

/// What a context is opened for.
pub(crate) struct Open<'o> {
    pub feature: &'static Feature,
    pub owner: &'o Owner,
    pub actor: &'o Actor,
    /// The run the code is in, when it is in one.
    pub run: Option<&'o super::runs::Run>,
    /// The agent a card was put up for, when the actor isn't that agent.
    pub agent: Option<&'o str>,
    /// Whether what the code wrote is kept when it succeeds: false for a
    /// read, which is always rolled back.
    pub keep: bool,
    /// The clock's reading the code is given; the kernel's now if none.
    pub now: Option<i64>,
}

impl<'o> Open<'o> {
    /// A context whose writes are kept when its code succeeds.
    pub fn kept(feature: &'static Feature, owner: &'o Owner, actor: &'o Actor) -> Open<'o> {
        Open {
            feature,
            owner,
            actor,
            run: None,
            agent: None,
            keep: true,
            now: None,
        }
    }

    /// A context that only reads: nothing it wrote is kept.
    pub fn read(feature: &'static Feature, owner: &'o Owner, actor: &'o Actor) -> Open<'o> {
        Open {
            keep: false,
            ..Open::kept(feature, owner, actor)
        }
    }

    pub fn in_run(mut self, run: Option<&'o super::runs::Run>) -> Self {
        self.run = run;
        self
    }

    pub fn for_agent(mut self, agent: Option<&'o str>) -> Self {
        self.agent = agent;
        self
    }

    pub fn at(mut self, now: i64) -> Self {
        self.now = Some(now);
        self
    }
}

/// How an opened context came to nothing.
#[derive(Debug)]
pub(crate) enum Lost {
    /// No connection or no transaction: the code never ran.
    Open(data::Error),
    /// The code refused: rolled back.
    Code(Refusal),
    /// The code succeeded and its commit failed: nothing was kept.
    Commit(data::Error),
}

impl From<Lost> for Refusal {
    fn from(l: Lost) -> Refusal {
        match l {
            Lost::Open(e) | Lost::Commit(e) => Refusal::Data(e),
            Lost::Code(why) => why,
        }
    }
}

/// An open transaction, as a context for another feature needs it: the
/// same owner, actor, rows, clock and record of work added.
#[derive(Clone)]
pub(crate) struct Within<'a> {
    k: &'a Kernel,
    owner: &'a Owner,
    actor: &'a Actor,
    rows: Rows<'a>,
    now: i64,
    added: Arc<AtomicBool>,
    /// Its transaction is rolled back whatever happens: no file changes.
    reads: bool,
}

impl<'a> Within<'a> {
    /// `f`'s context in this transaction: what it adds for later wakes
    /// the worker when the transaction is kept, as the outer context's
    /// does.
    pub(crate) fn cx(&self, f: &'static Feature) -> Cx<'a> {
        let mut cx = Cx::new(
            self.k,
            f,
            self.owner,
            self.actor,
            self.rows,
            self.now,
            self.added.clone(),
        );
        cx.reads = self.reads;
        cx
    }

    /// Whether this transaction is only read in: nothing it writes is
    /// kept, so nothing outside it (a person's folder) may change.
    pub(crate) fn reads(&self) -> bool {
        self.reads
    }

    /// A transaction of the core's own, for `owner`: what the folder
    /// store's housekeeping runs in.
    fn core(
        k: &'a Kernel,
        owner: &'a Owner,
        actor: &'a Actor,
        rows: Rows<'a>,
        now: i64,
        added: Arc<AtomicBool>,
    ) -> Within<'a> {
        Within {
            k,
            owner,
            actor,
            rows,
            now,
            added,
            reads: false,
        }
    }

    /// What a handle bound to this transaction holds of it.
    pub(crate) fn parts(&self) -> (&'a Kernel, &'a Owner, &'a Actor, Rows<'a>, i64) {
        (self.k, self.owner, self.actor, self.rows, self.now)
    }

    /// As [`Within::cx`], as the core for the same owner (a feature
    /// asking another what it holds).
    pub(crate) fn cx_as<'b>(&self, f: &'static Feature, actor: &'b Actor) -> Cx<'b>
    where
        'a: 'b,
    {
        let mut cx = Cx::new(
            self.k,
            f,
            self.owner,
            actor,
            self.rows,
            self.now,
            self.added.clone(),
        );
        cx.reads = self.reads;
        cx
    }
}

impl Kernel {
    /// Opens `open.feature`'s context for `open.owner` and runs `code`
    /// in it (ADR 0107 d3): one transaction bound to the owner,
    /// committed when the code succeeds and `open.keep`, rolled back
    /// otherwise. After a commit, and only then, the deferred worker is
    /// woken if the code added deferred work.
    pub(crate) async fn with_cx<T, F>(&self, open: Open<'_>, code: F) -> Result<T, Lost>
    where
        T: Send,
        F: for<'a, 'c> FnOnce(&'a mut Cx<'c>) -> BoxFuture<'a, Result<T, Refusal>> + Send,
    {
        let mut conn = self.pool.conn().await.map_err(Lost::Open)?;
        let scope = Scope::owner(open.owner.as_str()).map_err(Lost::Open)?;
        let tx = conn.begin(scope).await.map_err(Lost::Open)?;
        let added = Arc::new(AtomicBool::new(false));
        let r = {
            let mut cx = Cx::new(
                self,
                open.feature,
                open.owner,
                open.actor,
                tx.rows(),
                open.now.unwrap_or_else(|| self.now()),
                added.clone(),
            )
            .for_agent(open.agent);
            if let Some(run) = open.run {
                cx = cx.in_run(run);
            }
            cx.reads = !open.keep;
            code(&mut cx).await
        };
        match r {
            Ok(v) if open.keep => {
                tx.commit().await.map_err(Lost::Commit)?;
                if added.load(Ordering::SeqCst) {
                    self.deferred_added.notify_one();
                }
                Ok(v)
            }
            Ok(v) => {
                // It only read: nothing it did is kept.
                let _ = tx.rollback().await;
                Ok(v)
            }
            Err(why) => {
                let _ = tx.rollback().await;
                Err(Lost::Code(why))
            }
        }
    }
}

impl Kernel {
    /// Runs `code` as the core in a transaction of its own bound to
    /// `owner`, committed when it succeeds; the deferred worker is woken
    /// if it added work. For the core's own steps that tell features
    /// (the folder store's recovery and check): a feature's context in
    /// it comes from [`Within::cx_as`].
    pub(crate) async fn with_core<T, F>(&self, owner: &Owner, code: F) -> Result<T, Lost>
    where
        T: Send,
        F: for<'a> FnOnce(Within<'a>) -> BoxFuture<'a, Result<T, Refusal>> + Send,
    {
        let mut conn = self.pool.conn().await.map_err(Lost::Open)?;
        let scope = Scope::owner(owner.as_str()).map_err(Lost::Open)?;
        let tx = conn.begin(scope).await.map_err(Lost::Open)?;
        let added = Arc::new(AtomicBool::new(false));
        let actor = Actor::Core {
            owner: owner.clone(),
        };
        let r = code(Within::core(
            self,
            owner,
            &actor,
            tx.rows(),
            self.now(),
            added.clone(),
        ))
        .await;
        match r {
            Ok(v) => {
                tx.commit().await.map_err(Lost::Commit)?;
                if added.load(Ordering::SeqCst) {
                    self.deferred_added.notify_one();
                }
                Ok(v)
            }
            Err(why) => {
                let _ = tx.rollback().await;
                Err(Lost::Code(why))
            }
        }
    }
}

/// What the person chose on an ask's card (contract §3): the core checked
/// each value against the prompt's choices when they answered.
#[derive(Clone, Debug, PartialEq)]
pub struct Chosen(pub(crate) Value);

/// Where the kernel keeps an ask's mark among what the person chose: no
/// choice's key can be this (a key is `[a-z_]`).
pub(crate) const SEEN_KEY: &str = "#seen";

impl Cx<'_> {
    /// This call is the stored call of the person's yes to an ask.
    pub fn on_yes(&self) -> bool {
        self.chosen.is_some()
    }

    /// Leaves a mark of what an ask is about as it stands now: a file's
    /// version, never content. Called by a change's reader
    /// (`Ask::Reading`) when it says the call asks; the kernel keeps the
    /// mark with the ask and gives it to the stored call's handler
    /// ([`Cx::seen`]), which can then refuse a yes to something that has
    /// changed since the person was asked. Anywhere else it does nothing.
    pub fn see(&self, mark: impl Into<String>) {
        *self.saw.lock().unwrap_or_else(|p| p.into_inner()) = Some(mark.into());
    }

    /// The mark a reader left in this context, taken out.
    pub(crate) fn saw(&self) -> Option<String> {
        self.saw.lock().unwrap_or_else(|p| p.into_inner()).take()
    }

    /// The mark the ask's reader left when the person was asked, for the
    /// stored call of their yes; `None` for any other call, and for an
    /// ask whose reader left none.
    pub fn seen(&self) -> Option<&str> {
        self.chosen.as_ref()?.0.get(SEEN_KEY)?.as_str()
    }
}

impl Chosen {
    /// A `Flag` choice: whether it was ticked.
    pub fn flag(&self, key: &str) -> bool {
        self.0.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    /// A `PostIn` choice: the chat chosen, or `None` for the person's main
    /// chat with the agent.
    pub fn post_in(&self, key: &str) -> Option<String> {
        self.0
            .get(key)?
            .get("chat")?
            .as_str()
            .filter(|c| !c.is_empty())
            .map(String::from)
    }
}

/// The run a call or a hook is in, as a handler may know it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunOf {
    pub id: RunId,
    /// The feature whose source started it (an answer's run has what the
    /// run it follows had): none for a chat's run.
    pub started_by: Option<String>,
    /// Whether the person started it with a message: a chat's run, not an
    /// answer's run that follows one.
    pub by_chat: bool,
    /// The stored chat it is in or posts to, if it has one: a chat's own,
    /// or the one a background run's result goes to.
    pub chat: Option<String>,
    /// What a feature keeps under where the call is made: `chat:<id>` in
    /// a stored chat, `<feature>:<id>` in every sitting of one piece of
    /// work (specs/093 FR-067), `run:<id>` in any other run.
    pub under: String,
    /// The work whose sitting it is, if it is one's: its feature's own id
    /// for it.
    work: Option<String>,
    /// The id the source that started it gave it (a schedule's), if a
    /// source did: told only to that source's feature
    /// ([`Cx::own_source`]).
    source: Option<String>,
}

impl RunOf {
    /// The work whose sitting it is, if it is one's: the id the feature
    /// in [`RunOf::started_by`] gave it.
    pub(crate) fn work(&self) -> Option<&str> {
        self.work.as_deref()
    }
}

/// An agent of the owner: its id and its display name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentOf {
    pub id: AgentId,
    pub shown: String,
}

/// A feature's own section of the settings (contract §4: "its own
/// section only"): the values the operator set for the settings it
/// declares (`Feature::settings`), each within its declared bounds.
#[derive(Clone, Copy)]
pub struct Section<'a> {
    declared: &'static [super::declare::Setting],
    set: Option<&'a Value>,
}

impl<'a> Section<'a> {
    /// `f`'s section of `k`'s settings.
    pub(crate) fn of(k: &'a Kernel, f: &'static Feature) -> Section<'a> {
        Section {
            declared: f.offers.settings,
            set: k.settings.features.get(f.id),
        }
    }

    /// Setting `key`: the operator's value if it is within the declared
    /// bounds, else the declared default. A key the feature doesn't
    /// declare is a bug: it reads as 0 (and fails a debug build).
    pub fn get(&self, key: &str) -> f64 {
        let Some(d) = self.declared.iter().find(|d| d.key == key) else {
            debug_assert!(false, "setting {key} is not declared");
            return 0.0;
        };
        self.set
            .and_then(|v| v.get(key))
            .and_then(Value::as_f64)
            .filter(|v| (d.min..=d.max).contains(v))
            .unwrap_or(d.default)
    }

    /// Setting `key` as the operator set it, if they did and it is within
    /// the declared bounds; `None` otherwise. For a setting with no
    /// meaningful default (a place's coordinates): the declared default
    /// is never read.
    pub fn given(&self, key: &str) -> Option<f64> {
        let Some(d) = self.declared.iter().find(|d| d.key == key) else {
            debug_assert!(false, "setting {key} is not declared");
            return None;
        };
        self.set
            .and_then(|v| v.get(key))
            .and_then(Value::as_f64)
            .filter(|v| (d.min..=d.max).contains(v))
    }

    /// Setting `key` as a count.
    pub fn count(&self, key: &str) -> usize {
        self.get(key).max(0.0) as usize
    }
}

/// Debug builds: a handler makes no model or outside call while it holds
/// rows it has changed (contract §4). Such a call would hold the owner's
/// transaction, and its locks, open on someone else's time.
pub(crate) fn not_holding(rows: &Rows<'_>, what: &str) {
    debug_assert!(
        !rows.changed(),
        "{what} was made while the handler held rows it had changed: make it first"
    );
    let _ = (rows, what);
}

pub use super::channel::Model;
pub use super::credentials::Secrets;
pub use super::deferred::Later;
pub use super::index::Index;
pub use super::outside::Http;
pub use super::refs::Files;

impl<'a> Cx<'a> {
    /// What the core hands `f`'s handler, hook or deferred work: every
    /// handle bound to `owner` and narrowed to `f`'s declaration. This
    /// module's alone: [`Kernel::with_cx`] and [`Within::cx`] call it.
    fn new(
        k: &'a Kernel,
        f: &'static Feature,
        owner: &'a Owner,
        actor: &'a Actor,
        rows: Rows<'a>,
        now: i64,
        added: Arc<AtomicBool>,
    ) -> Cx<'a> {
        let agent = match actor {
            Actor::Agent { agent, .. } => k.agent_of(owner, &agent.0),
            _ => None,
        };
        Cx {
            owner,
            actor,
            now,
            run: None,
            agent,
            settings: Section::of(k, f),
            rows,
            later: Later::new(rows, f, now, added.clone()),
            outside: Http::new(f, rows, &k.settings.outside),
            secrets: Secrets::new(k, f, owner, rows),
            model: Model::new(k, f, owner, rows),
            index: Index::new(
                k,
                f,
                rows,
                now,
                added.clone(),
                match actor {
                    Actor::Agent { agent, .. } => Some(
                        k.directory
                            .agent(&agent.0)
                            .map(|a| a.features)
                            .unwrap_or_default(),
                    ),
                    _ => None,
                },
            ),
            files: Files::new(
                f,
                Within {
                    k,
                    owner,
                    actor,
                    rows,
                    now,
                    added: added.clone(),
                    reads: false,
                },
            ),
            chosen: None,
            confirmed: None,
            feature: f,
            k,
            added,
            saw: std::sync::Mutex::new(None),
            reads: false,
        }
    }

    /// This context's transaction, for another feature's context in it.
    pub(crate) fn within(&self) -> Within<'a> {
        Within {
            k: self.k,
            owner: self.owner,
            actor: self.actor,
            rows: self.rows,
            now: self.now,
            added: self.added.clone(),
            reads: self.reads,
        }
    }

    /// The id this feature's own source gave the run this call is in (a
    /// schedule's, for a run of that schedule): `None` in a chat, in no
    /// run, and in a run another feature's source started.
    pub fn own_source(&self) -> Option<&str> {
        let run = self.run.as_ref()?;
        (run.started_by.as_deref() == Some(self.feature.id))
            .then_some(run.source.as_deref())
            .flatten()
    }

    /// The person's folder, for this feature's declared places
    /// (specs/119 contracts/folder.md): refused for a feature that
    /// declares none.
    pub fn folder(&self) -> Result<super::folders::Folder<'a>, Refusal> {
        super::folders::Folder::new(self.within(), self.feature, self.run.clone())
    }

    /// The feature's grant, for this owner (contracts/grant.md).
    pub fn grant(&self) -> super::grants::GrantOf<'_> {
        super::grants::GrantOf {
            k: self.k,
            f: self.feature,
            owner: self.owner,
            rows: self.rows,
        }
    }

    /// The kernel, for the core's own handles that build on a `Cx`.
    pub(crate) fn kernel(&self) -> &'a Kernel {
        self.k
    }

    /// The feature this `Cx` is for.
    pub(crate) fn feature(&self) -> &'static Feature {
        self.feature
    }

    /// This `Cx`, in `run`.
    pub(crate) fn in_run(mut self, run: &super::runs::Run) -> Self {
        let chat = run.chat.clone().filter(|c| !c.is_empty());
        let work = self
            .k
            .sittings_of(run)
            .filter(|_| !run.source.is_empty())
            .map(|(f, _)| (f.id, run.source.clone()));
        let under = match (&run.feature, &chat, &work) {
            (None, Some(chat), _) => format!("chat:{chat}"),
            (_, _, Some((feature, id))) => format!("{feature}:{id}"),
            _ => format!("run:{}", run.id.0),
        };
        self.run = Some(RunOf {
            id: run.id,
            started_by: run.feature.clone(),
            by_chat: run.is_chat(),
            chat,
            under,
            work: work.map(|(_, id)| id),
            source: (run.feature.is_some() && !run.source.is_empty()).then(|| run.source.clone()),
        });
        if self.agent.is_none() {
            self.agent = self.k.agent_of(self.owner, &run.agent.0);
        }
        self
    }

    /// This `Cx`, for agent `id` (a card put up for it).
    pub(crate) fn for_agent(mut self, id: Option<&str>) -> Self {
        if let Some(id) = id {
            self.agent = self.k.agent_of(self.owner, id);
        }
        self
    }

    /// The owner's zone (specs/124): the one their browser last gave, or
    /// the operator set; UTC with none. Every time this context writes to
    /// the database takes it.
    pub fn zone(&self) -> &str {
        self.rows.zone()
    }

    /// The owner's zone, where a time of day is read.
    pub fn time_zone(&self) -> jiff::tz::TimeZone {
        jiff::tz::TimeZone::get(self.zone()).unwrap_or(jiff::tz::TimeZone::UTC)
    }

    /// `secs` as a time in the owner's zone, for writing it where someone
    /// reads it (a file, a card, a line to the agent).
    pub fn at(&self, secs: i64) -> sesh_core::time::At {
        sesh_core::time::At::in_zone(secs, self.zone())
    }

    /// The owner's last known location, for a feature that declares
    /// `Reaches::location` (specs/124 FR-030, FR-033): `None` for any
    /// other feature, while location is off, or when none is kept. Read
    /// in this context's transaction, so it is only ever its owner's;
    /// nothing here writes it.
    pub async fn whereabouts(&self) -> Option<super::whereabouts::Location> {
        if !self.feature.reaches.location {
            return None;
        }
        let w = super::whereabouts::read(&self.rows).await.ok()?;
        w.location.filter(|_| w.location_on)
    }

    /// The name the person knows their agent `id` by; `None` if it is not
    /// one of this owner's agents (any more).
    pub fn agent_shown(&self, id: &str) -> Option<String> {
        self.k.agent_of(self.owner, id).map(|a| a.shown)
    }
}

impl Kernel {
    /// Agent `id`, if it is `owner`'s.
    pub(crate) fn agent_of(&self, owner: &Owner, id: &str) -> Option<AgentOf> {
        let a = self.directory.agent(id)?;
        (a.owner == owner.0).then(|| AgentOf {
            id: AgentId(a.id.clone()),
            shown: a.name.clone(),
        })
    }
}

/// What an action returns: the agent's result and the person's effects.
/// A handler fills `result` and `effects`; the core adds `told` and
/// `notices`, in its own words, when it delivers them to an agent's run.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub result: Value,
    pub effects: Vec<Effect>,
    /// What a card says to the person who pressed its button, in the
    /// feature's fixed words; none says "Done."
    pub said: Option<Words>,
    /// What the core did with the effects: shown, asked, dropped.
    pub told: Vec<Words>,
    /// News since the agent's last result: an ask's outcome, a session
    /// the person took over and gave back. Never what the person did.
    pub notices: Vec<Words>,
    /// The provider's own id of what the change made or changed (a
    /// message's, an event's): its evidence, kept by the core on the
    /// change's record and the run's entry (specs/105 FR-005). Outside
    /// data: kept bounded, never read as an instruction.
    pub made: Option<String>,
}

impl Outcome {
    /// A result with no effects.
    pub fn result(result: Value) -> Outcome {
        Outcome::with(result, Vec::new())
    }

    /// A result with effects.
    pub fn with(result: Value, effects: Vec<Effect>) -> Outcome {
        Outcome {
            result,
            effects,
            said: None,
            told: Vec::new(),
            notices: Vec::new(),
            made: None,
        }
    }

    /// [`Outcome::made`] with the `id` field of a provider's JSON: a
    /// string or a number; nothing when it has none.
    pub fn made_id(self, of: &Value) -> Outcome {
        match &of["id"] {
            Value::String(s) => self.made(s.clone()),
            Value::Number(n) => self.made(n.to_string()),
            _ => self,
        }
    }

    /// This outcome, with the provider's id of what it made or changed.
    /// An empty id is no evidence.
    pub fn made(mut self, id: impl Into<String>) -> Outcome {
        let id: String = id.into();
        self.made = (!id.trim().is_empty()).then_some(id);
        self
    }

    /// This outcome, with words for the person on a card.
    pub fn saying(mut self, said: Words) -> Outcome {
        self.said = Some(said);
        self
    }
}

/// Why an action did not run, in the core's or the feature's fixed words.
#[derive(Debug)]
pub enum Refusal {
    /// The arguments don't say something the action can do.
    Invalid(Words),
    /// The thing named isn't this owner's, or isn't there.
    NotFound,
    /// It can't be done as things stand (a bound is reached); nothing was
    /// done.
    Conflict(Words),
    /// The database failed; its message is never kept (`data::Error`).
    Data(data::Error),
    /// A service the core owns (the secret store, the model channel) is
    /// unavailable: nothing was done.
    Unavailable(Words),
    /// An outside service refused, failed or answered too much: nothing of
    /// its reply is used (L-UNT-042).
    Outside(Words),
    /// The person hasn't connected the feature's grant (or it is gone):
    /// nothing was sent. For an agent's call the kernel answers that the
    /// person is asked to, and puts the core's connect card on the run.
    NeedGrant,
    /// The service asks the person to confirm this call itself
    /// (`cx.mcp`): nothing was done. For an agent's call the kernel
    /// stores it and shows the core's card; the person's answer repeats
    /// the action.
    Confirm(Box<super::mcp_out::Pending>),
}

impl From<data::Error> for Refusal {
    fn from(e: data::Error) -> Self {
        Refusal::Data(e)
    }
}

/// A card of the calling feature, for this owner: one it declares, and
/// the one thing it is about, if any (an id: letters, digits and
/// `_.:-`). The core fills in the feature, issues its grant and makes
/// its address; a handler never sees either.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardRef {
    pub card: &'static str,
    pub about: Option<String>,
}

impl CardRef {
    /// The card `card`, about nothing in particular.
    pub fn of(card: &'static str) -> CardRef {
        CardRef { card, about: None }
    }

    /// The card `card`, about `about`.
    pub fn about(card: &'static str, about: impl Into<String>) -> CardRef {
        CardRef {
            card,
            about: Some(about.into()),
        }
    }
}

/// A file reference's id (contract §9), as `cx.files.issue` made it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRef(pub String);

/// A notification: a feature's fixed words, sent to the owner's topic
/// with nothing of the call.
#[derive(Clone, Debug)]
pub struct Notice {
    pub words: Words,
}

/// A session a feature opened (the browser's): its id, never a secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionRef(pub String);

/// A validated host name, as a card shows it.
pub use crate::cards::model::words::Host;

/// What sesh does toward the person (contract §7). The agent causes it
/// but never authors, sees or addresses it.
#[derive(Clone, Debug)]
pub enum Effect {
    // Informing: never blocks, never a reason to refuse (d20).
    Show(CardRef),
    /// A small card under the reply.
    Note(CardRef),
    Attach(FileRef),
    Notify(Notice),
    OpenSession(SessionRef),
    // Asking: the work waits. An approval's ask is the kernel's own, at
    // the gate; a handler never returns one.
    NeedCredential(Host),
    /// The feature's grant is needed: the core's connect card. The kernel
    /// makes it from `Refusal::NeedGrant`; a handler never returns one.
    NeedGrant,
    /// A service's own confirmation, stored by the kernel: its id. The
    /// kernel makes it from `Refusal::Confirm`.
    Confirm(String),
    Ask(AskRef),
}

/// An ask the kernel made at the gate: its id only. Its secret went to
/// the approval channel and is nowhere else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskRef {
    pub id: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::declare::Setting;

    static DECLARED: &[Setting] = &[Setting {
        key: "latitude",
        about: Words::new("The home's latitude."),
        default: 0.0,
        min: -90.0,
        max: 90.0,
    }];

    #[test]
    fn a_setting_given_is_the_operators_within_bounds_and_never_the_default() {
        // contract §2: `cx.settings.given` for a setting with no meaningful
        // default
        let section = |v: Option<Value>| -> (Option<f64>, f64) {
            let s = Section {
                declared: DECLARED,
                set: v.as_ref(),
            };
            (s.given("latitude"), s.get("latitude"))
        };
        assert_eq!(section(None), (None, 0.0));
        assert_eq!(section(Some(serde_json::json!({}))), (None, 0.0));
        assert_eq!(
            section(Some(serde_json::json!({"latitude": 59.9}))),
            (Some(59.9), 59.9)
        );
        assert_eq!(
            section(Some(serde_json::json!({"latitude": 91}))),
            (None, 0.0)
        );
        assert_eq!(
            section(Some(serde_json::json!({"latitude": "north"}))),
            (None, 0.0)
        );
    }
}
