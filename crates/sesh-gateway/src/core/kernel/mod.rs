//! The kernel (specs/037 contract §4; ADR 0043 d4, d5, d17): the one path
//! every action takes, from every surface, for every actor.
//!
//! [`Kernel::act`] runs an action, in order:
//!
//! 1. **Authorise the actor.** An [`Authorised`] is made only here: an
//!    agent from its token, the operator from the admin token and the
//!    owner their command names, a person from a grant the core checked.
//! 2. **Derive the owner**, again at every call, from the directory: the
//!    agent's owner, or the person or owner the actor names. Never from
//!    the arguments.
//! 3. **Find the action and check the arguments** against its input. An
//!    argument the input doesn't name is refused, so nothing an agent
//!    adds (`approved`, `chosen`, `owner`) is read by anyone.
//! 4. **Gate** an agent's change, and only that (d5): an earlier identical
//!    ask, the person's standing rules, or a new ask, held briefly.
//! 5. **Record the intent** of a change on the audit's own connection; if
//!    that fails, stop: nothing has happened.
//! 6. **Open the owner's transaction** and run the handler with its `Cx`.
//! 7. **Commit**; a handler's error rolls back, and its effects are
//!    dropped.
//! 8. **Record the outcome.** If that fails after a change acted, the
//!    caller is told it was done and not to repeat it, and gets no result.
//!
//! Every refusal along the way is one audit row with a fixed reason. A
//! person answers an ask through [`Kernel::answer`], with its secret: the
//! answer is the person's, audited as theirs, and a yes runs the stored
//! call through steps 2 to 8 as the agent that asked. Standing rules are
//! made only by a person or the operator ([`Kernel::make_rule`]).
//!
//! An agent acts only in a run of its own that is in progress (contract
//! §6). Its calls are recorded in the run's record, in the action's own
//! transaction when the action went through; a change marked for a
//! chat's run only is refused in any other; a job's run is answered
//! "already done" for a change an earlier run of the job made; and the
//! outcome's effects are delivered to the run, with the core's words and
//! the agent's notices added (`core/effects`).

use super::asks::{self, Ask};
use super::audit::{Audit, Entry, Outcome as Logged, Who, summarize};
use super::cx::{Actor, AgentId, AskRef, Cx, Effect, Grant, Outcome, Owner, Refusal, RunId};
use super::data::{self, Pool, Scope};
use super::declare::{Action, Ask as AskRule, Call, Carry, Change, Check, Does, Feature, ToolIn};
use super::directory::Directory;
use super::effects::{Notifier, Sessions};
use super::input;
use super::operations::Settled;
use super::policy::{self, Decision, Effect as RuleEffect, MadeBy, NewRule, Rule};
use super::runs::{self, Run, SourceKind};
use super::seams::model::Channel;
use super::seams::secrets::{NoStore, SecretStore};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;
use tokio::sync::Notify;

mod lists;
#[cfg(test)]
mod tests;

// ---------------------------------------------------------------------------
// What the kernel is given

/// The kernel's settings.
#[derive(Clone, Debug)]
pub struct Settings {
    /// How long an ask waits for the person.
    pub ask_ttl_secs: i64,
    /// Asks one person may have pending at once, across their agents.
    pub pending_max: i64,
    /// Asks one person may be sent in an hour, across their agents.
    pub per_hour: i64,
    /// How long a call that asked holds for the answer before it returns.
    pub hold: Duration,
    /// The most rows one sitting's list holds, and how long a list waits
    /// for the person (specs/100).
    pub list_max: i64,
    pub list_ttl_secs: i64,
    /// How long an approved call's outcome waits to be collected.
    pub outcome_hold_secs: i64,
    /// The operator's token; none refuses every operator.
    pub admin_token: Option<String>,
    /// Informing cards one run's reply or posted result may carry.
    pub per_reply: usize,
    /// How long a background run may take before it is cut short.
    pub run_secs: u64,
    /// The calls a sitting (one run) may make before tool calls close,
    /// and the call whose result says the work is taking more than one
    /// sitting (specs/093 FR-007, FR-033).
    pub calls: i64,
    pub hand_over: i64,
    /// The household's time zone (an IANA name), for the identity block.
    pub zone: Option<String>,
    /// How often a deferred item is tried before it is marked stuck.
    pub deferred_tries: i32,
    /// The first retry's wait; each next one waits twice as long.
    pub deferred_backoff_secs: i64,
    /// How long a deferred item may run: its handler is stopped then, and
    /// an item still marked running after it is due again (specs/102
    /// FR-005).
    pub deferred_lease_secs: i64,
    /// How long ended runs and their records are kept once posted.
    pub runs_keep_days: i64,
    /// How long an agent's call like one whose outcome is unknown is
    /// held (specs/105 FR-004).
    pub unknown_hold_secs: i64,
    /// The index's settings (`[gateway.search]`).
    pub search: sesh_core::SearchSettings,
    /// How long a file reference lives.
    pub ref_ttl_secs: i64,
    /// How long a credential card's one-time form lasts.
    pub login_card_secs: i64,
    /// The people's listener as the person's browser reaches it (the
    /// approvals base URL): where a card's address and a notification's
    /// link point. Empty: nothing is addressed.
    pub cards_base: String,
    /// Each feature's own section, by the feature's id: what `cx.settings`
    /// reads (contract §4). A feature reads its own and no other.
    pub features: std::collections::BTreeMap<String, Value>,
    /// The operator's address for each outside service a feature declares
    /// at one address (`Hosts::At`), by component; one not named here is
    /// at its declared address.
    pub outside: std::collections::BTreeMap<String, String>,
    /// The operator's (or a test's) address of each feature's session
    /// container, by the feature's id, `{agent}` replaced; one not named
    /// here is at its declared address.
    pub sessions: std::collections::BTreeMap<String, String>,
    /// The egress port's address as a session's container reaches it
    /// (`http://<alias>:7004`, `{agent}` replaced).
    pub egress_at: String,
    /// Test stacks only: hosts whose own private addresses the egress
    /// port lets through (the stub's fake sites).
    pub egress_allow: Vec<String>,
    /// How long an agent's call waits while the person controls its
    /// session, and how long a takeover lasts at most.
    pub session_wait: Duration,
    pub takeover_max: Duration,
    /// How long a live view's grant lasts after its last use.
    pub live_secs: i64,
    /// A test stack's gateway (`SESH_GATEWAY_TEST_FEATURES=1`, stub
    /// mode's relaxations and the eval): its admin port also starts and
    /// ends a chat for an agent, as the relay does, for the eval's
    /// harness, which plays both the chat app and the runtime.
    pub test_stack: bool,
    /// The operator's list of bad sites (`bad-sites.txt`; specs/090):
    /// a link to one is stopped even if sesh saw it.
    pub bad_sites: super::links::BadSites,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            ask_ttl_secs: 900,
            pending_max: 10,
            per_hour: 30,
            hold: Duration::from_secs(60),
            list_max: 500,
            list_ttl_secs: 7 * 86_400,
            outcome_hold_secs: 3600,
            admin_token: None,
            per_reply: 6,
            run_secs: 300,
            calls: 10,
            hand_over: 6,
            zone: None,
            deferred_tries: 5,
            deferred_backoff_secs: 30,
            deferred_lease_secs: 1800,
            runs_keep_days: 30,
            unknown_hold_secs: 86_400,
            search: sesh_core::SearchSettings::default(),
            ref_ttl_secs: 3600,
            login_card_secs: 900,
            cards_base: String::new(),
            features: std::collections::BTreeMap::new(),
            outside: std::collections::BTreeMap::new(),
            sessions: std::collections::BTreeMap::new(),
            egress_at: String::new(),
            egress_allow: vec![],
            session_wait: Duration::from_secs(60),
            takeover_max: Duration::from_secs(900),
            live_secs: 1800,
            test_stack: false,
            bad_sites: Default::default(),
        }
    }
}

/// The kernel's clock, in seconds; a test may set it, and a test stack's
/// admin may move it forward (specs/093 FR-063).
#[derive(Clone, Default)]
pub struct Clock {
    fixed: Option<Arc<AtomicI64>>,
    /// Seconds ahead of the time it would tell otherwise.
    ahead: Arc<AtomicI64>,
}

impl Clock {
    pub fn system() -> Clock {
        Clock::default()
    }

    /// A clock that stands at `at` until it is set.
    pub fn at(at: i64) -> Clock {
        Clock {
            fixed: Some(Arc::new(AtomicI64::new(at))),
            ahead: Arc::default(),
        }
    }

    pub fn set(&self, at: i64) {
        self.fixed
            .as_ref()
            .expect("only a test's clock is set")
            .store(at, Ordering::SeqCst);
    }

    /// Tells a time `secs` later from now on: only a test stack's admin
    /// route calls it, so its eval need not wait out a job's wait.
    pub fn forward(&self, secs: i64) {
        self.ahead.fetch_add(secs.max(0), Ordering::SeqCst);
    }

    pub fn now(&self) -> i64 {
        let base = match &self.fixed {
            Some(t) => t.load(Ordering::SeqCst),
            None => std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0),
        };
        base + self.ahead.load(Ordering::SeqCst)
    }
}

/// What the approval channel is told of a new ask: who asks whom for
/// which action, and the stored chat its card is in, if any. No argument
/// and nothing that answers it: only the person, signed in to their chat,
/// answers an ask (threat model F6).
#[derive(Debug)]
pub struct AskNote {
    pub id: String,
    pub owner: Owner,
    pub agent: AgentId,
    pub feature: &'static str,
    pub action: &'static str,
    pub chat: Option<String>,
}

/// The approval channel could not take an ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelDown;

/// Where a new ask goes to reach its owner (a card and a notification, in
/// a later phase).
pub trait AskChannel: Send + Sync {
    fn ask<'a>(&'a self, note: &'a AskNote) -> BoxFuture<'a, Result<(), ChannelDown>>;
}

/// The outside services the core reaches through its seams (ADR 0043 d9).
pub struct Seams {
    /// The secret store (Infisical).
    pub secrets: Arc<dyn SecretStore>,
    /// The model channel (the alias router).
    pub model: Arc<Channel>,
    /// The people's own files in their chat app (Open WebUI): where a
    /// file comes in and where a handed-over one is shown.
    pub shelf: Arc<dyn super::refs::Shelf>,
    /// The converter, which reads every file (specs/106).
    pub converter: Arc<dyn super::seams::converter::Converter>,
    /// The gateway's volume, where files' bytes are kept (ADR 0102).
    pub blobs: Arc<super::blobs::Blobs>,
    /// The people's folders (specs/108, ADR 0104).
    pub folders: Arc<super::folders::Folders>,
    /// The chat app's names for a person's stored chats (Open WebUI):
    /// a chat's name is its topic (specs/108 US8).
    pub names: Arc<dyn super::topics::ChatNames>,
}

impl Default for Seams {
    /// Nothing configured: no credential is set, no purpose is served, no
    /// person's files are reached.
    fn default() -> Seams {
        Seams {
            secrets: Arc::new(NoStore),
            model: Arc::new(Channel::none()),
            shelf: Arc::new(super::refs::NoShelf),
            converter: Arc::new(super::seams::converter::NoConverter),
            blobs: Arc::new(super::blobs::Blobs::none()),
            folders: Arc::new(super::folders::Folders::none()),
            names: Arc::new(super::topics::NoNames),
        }
    }
}

// ---------------------------------------------------------------------------
// What the kernel answers

/// An actor the kernel has authorised. Only the kernel makes one.
#[derive(Clone, Debug)]
pub struct Authorised(Actor);

impl Authorised {
    pub fn actor(&self) -> &Actor {
        &self.0
    }
}

/// Why an action did not run or return: a status for the surface and the
/// message its caller reads, in the core's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub status: u16,
    pub message: String,
}

fn refused(status: u16, message: impl Into<String>) -> Refused {
    Refused {
        status,
        message: message.into(),
    }
}

/// What the person answers an ask with.
#[derive(Debug, Clone)]
pub enum Answer {
    Yes,
    No,
    /// Yes, and a standing rule for calls like it within `scope`.
    AlwaysAllow(Standing),
    /// No, and a standing rule refusing calls like it within `scope`.
    AlwaysDeny(Standing),
}

/// A standing rule chosen while answering an ask.
#[derive(Debug, Clone)]
pub struct Standing {
    /// `{"site": ["*.shop.example"]}`: from the ask's own offer.
    pub scope: Value,
    /// Only the agent that asked, or all the owner's agents.
    pub this_agent_only: bool,
    pub expires_at: Option<i64>,
}

/// A standing rule chosen while answering, checked and not yet saved.
struct AnswerRule {
    agent: Option<String>,
    action: String,
    scope: policy::Scope,
    effect: RuleEffect,
    expires_at: Option<i64>,
}

/// What came of a person's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answered {
    /// The stored call ran: `done`, `refused`, `failed` or `unknown`.
    Ran(&'static str),
    /// The stored call ran and was answered, not done: the person is
    /// asked for something more first.
    Waits(Waits),
    Denied,
}

/// What an approved call still waits on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Waits {
    /// The person connecting the feature's account.
    Connect,
    /// The person's answer to the service's own confirmation, by its id.
    Confirm(String),
}

/// A standing rule the operator asks for.
#[derive(Debug, Clone)]
pub struct RuleRequest {
    pub agent: Option<String>,
    /// `<feature>.<action>`.
    pub action: String,
    pub scope: Value,
    pub effect: String,
    pub expires_at: Option<i64>,
}

// ---------------------------------------------------------------------------
// The kernel

pub struct Kernel {
    pub(in crate::core) pool: Pool,
    pub(in crate::core) audit: Audit,
    pub(in crate::core) directory: Arc<dyn Directory>,
    pub(in crate::core) registry: &'static [&'static Feature],
    channel: Arc<dyn AskChannel>,
    pub(in crate::core) notifier: Arc<dyn Notifier>,
    pub(in crate::core) settings: Settings,
    pub(in crate::core) clock: Clock,
    /// Woken whenever an ask is decided or its call has run.
    decided: Notify,
    /// Woken when an action added deferred work: one permit kept if the
    /// runner was busy, so work added meanwhile isn't left for its timer.
    pub(in crate::core) deferred_added: Notify,
    /// Woken when a run gains a delivery: the relay sends its cards.
    pub(in crate::core) delivered: Notify,
    /// Each agent's call to make way: a chat with it stops its background
    /// run (specs/104 FR-001).
    pub(in crate::core) way: std::sync::Mutex<std::collections::HashMap<String, Arc<Notify>>>,
    /// Sessions given back, for the agents' next notices.
    pub(in crate::core) sessions: Sessions,
    /// Who drives each live session (`core/sessions.rs`).
    pub(in crate::core) live: super::sessions::Live,
    /// What the egress port refused, by agent (`core/egress.rs`).
    pub egress: super::egress::Refusals,
    /// The hosts the egress port reached, by agent, until a turn's end
    /// writes them to the audit log (`core/hooks.rs`).
    pub contacts: super::egress::Contacts,
    /// The outside services the core reaches.
    pub(in crate::core) seams: Seams,
    /// People's grants: access tokens and consents under way, in memory.
    pub(in crate::core) grants: super::grants::Grants,
    /// Answers pressed on ask cards, waiting for the chat (`core/answers.rs`).
    pub(in crate::core) answers: super::answers::Offered,
    /// Keys each ask's status page address (`core/agents/status.rs`).
    pub(in crate::core) status_key: super::agents::status::StatusKey,
    /// Each agent's calls holding a connection now (`Slots`).
    pub(in crate::core) slots: Slots,
    /// The addresses each run read, until it ends (`core/links`).
    pub(in crate::core) reads: super::links::Reads,
}

/// The most calls one agent has holding a connection at once: well under
/// the pool's size, so that no agent's slow calls take every connection
/// from the other owners, their cards and their chats.
pub(in crate::core) const CALLS_AT_ONCE: usize = 4;

/// Each agent's calls under way, by agent id.
#[derive(Default)]
pub(in crate::core) struct Slots(std::sync::Mutex<std::collections::HashMap<String, usize>>);

impl Slots {
    /// A place for one more of `agent`'s calls, or none if it has
    /// `CALLS_AT_ONCE` already; it is given back when dropped.
    pub(in crate::core) fn take(&self, agent: &str) -> Option<Slot<'_>> {
        let mut m = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let n = m.entry(agent.to_string()).or_default();
        if *n >= CALLS_AT_ONCE {
            return None;
        }
        *n += 1;
        Some(Slot {
            slots: self,
            agent: agent.to_string(),
        })
    }
}

/// One of an agent's places; dropped, it is free again.
pub(in crate::core) struct Slot<'a> {
    slots: &'a Slots,
    agent: String,
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        let mut m = self.slots.0.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(n) = m.get_mut(&self.agent) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                m.remove(&self.agent);
            }
        }
    }
}

/// What the kernel keeps of an agent's call for the run's record.
pub(in crate::core) struct Rec {
    pub run: Run,
    pub feature: &'static str,
    pub action: &'static str,
    pub change: bool,
    pub confirms: bool,
    pub digest: Option<String>,
    /// The ask whose stored call this is.
    pub ask: Option<String>,
    /// Its entry is written.
    pub written: bool,
    /// The provider's id of what the call made (specs/105 FR-005).
    pub made: Option<String>,
}

impl Rec {
    /// This call, as a call hook is told it.
    fn call(&self) -> Call {
        Call {
            run: self.run.id,
            kind: self.run.turn_kind(),
            feature: self.feature,
            action: self.action,
            change: self.change,
            digest: self.digest.clone(),
        }
    }

    /// The entry for this call with `outcome`; a summary only outside a
    /// chat's run.
    fn entry(
        &self,
        outcome: &str,
        confirms: bool,
        summary: Option<String>,
        at: i64,
    ) -> runs::Entry {
        runs::Entry {
            run: self.run.id,
            at,
            feature: self.feature.into(),
            action: self.action.into(),
            does: if self.change { "change" } else { "read" }.into(),
            outcome: outcome.into(),
            confirms,
            digest: self.digest.clone(),
            summary: summary.filter(|_| !self.run.is_chat()),
            ask: self.ask.clone(),
            made: self.made.clone(),
        }
    }

    /// Writes its entry in `rows`: a new one, or the ask's own settled.
    async fn write(
        &mut self,
        rows: &data::Rows<'_>,
        outcome: &str,
        confirms: bool,
        summary: Option<String>,
        at: i64,
    ) -> Result<(), data::Error> {
        let summary = summary.filter(|_| !self.run.is_chat());
        match &self.ask {
            Some(ask) => {
                runs::settle_ask(
                    rows,
                    ask,
                    outcome,
                    confirms,
                    summary.as_deref(),
                    self.made.as_deref(),
                )
                .await?
            }
            None => {
                let e = self.entry(outcome, confirms, summary, at);
                runs::add_entry(rows, self.run.owner.as_str(), &e).await?
            }
        }
        self.written = true;
        Ok(())
    }
}

/// Why a step stopped. `Audit` still needs its refusal row; `Recorded`
/// has had its rows written (or the audit log is down).
enum Stop {
    Audit {
        outcome: Logged,
        status: u16,
        message: String,
        reason: String,
    },
    Recorded(Refused),
}

fn stop(status: u16, message: impl Into<String>, reason: impl Into<String>) -> Stop {
    Stop::Audit {
        outcome: Logged::Refused,
        status,
        message: message.into(),
        reason: reason.into(),
    }
}

/// A refusal whose reason the caller and the audit log share.
fn stop_same(status: u16, reason: &str) -> Stop {
    stop(status, reason, reason)
}

const DB_DOWN: &str = "the database is unavailable; nothing was done";
const APPROVALS_DOWN: &str = "approvals unavailable; nothing was run";
const AUDIT_DOWN: &str = "audit log unavailable; call not completed";
/// What a change a job already made is answered with (specs/093 FR-038).
/// What the caller is told when a change that reaches outside ran and
/// its commit failed (specs/102 FR-003).
pub const UNKNOWN_OUTCOME: &str = "The database failed after this change ran. Whether it was made outside is unknown; check before trying again.";

/// How such a call's audit row begins: the stored call reads it as an
/// unknown outcome (FR-004).
pub(in crate::core) const UNKNOWN_REASON: &str =
    "committed nothing after the handler ran; outcome unknown";

/// Whether a feature may act outside the gateway: it declares an outside
/// service, a credential or a session (specs/102 FR-003).
pub(in crate::core) fn reaches_outside(f: &Feature) -> bool {
    !f.outside.is_empty() || !f.credentials.is_empty() || f.session.is_some()
}

pub const ALREADY_MADE: &str = "This change was already made in this job. It was not made again.";
const TOO_MANY: &str = "too many calls at once; nothing was done";

/// What the gate lets through.
enum Pass {
    /// Run it now; the note says why, for its audit row (a rule).
    Run(Option<String>),
    /// Answered without running: an ask, or an outcome collected.
    Answer(Outcome),
}

/// What derive found of the actor.
struct Derived {
    owner: Owner,
    /// The features the agent is granted; `None` for any other actor.
    granted: Option<Vec<String>>,
}

fn who_of(actor: &Actor) -> Who {
    match actor {
        Actor::Agent { agent, .. } => Who::Agent(agent.0.clone()),
        Actor::Person { .. } => Who::Person,
        Actor::Operator { .. } => Who::Operator,
        Actor::Core { .. } => Who::Core,
    }
}

fn scope(owner: &Owner) -> Result<Scope, Stop> {
    Scope::owner(owner.as_str()).map_err(|_| stop_same(403, "no owner"))
}

fn db(_: data::Error) -> Stop {
    stop(503, DB_DOWN, "database unavailable")
}

impl Kernel {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        pool: Pool,
        audit: Audit,
        directory: Arc<dyn Directory>,
        registry: &'static [&'static Feature],
        channel: Arc<dyn AskChannel>,
        notifier: Arc<dyn Notifier>,
        settings: Settings,
        clock: Clock,
    ) -> Kernel {
        Kernel {
            pool,
            audit,
            directory,
            registry,
            channel,
            notifier,
            settings,
            clock,
            decided: Notify::new(),
            deferred_added: Notify::new(),
            delivered: Notify::new(),
            way: Default::default(),
            sessions: Sessions::default(),
            live: Default::default(),
            egress: Default::default(),
            contacts: Default::default(),
            seams: Seams::default(),
            grants: Default::default(),
            answers: Default::default(),
            status_key: Default::default(),
            slots: Slots::default(),
            reads: Default::default(),
        }
    }

    /// The kernel with these seams in place of the unconfigured ones.
    pub fn with_seams(mut self, seams: Seams) -> Kernel {
        self.seams = seams;
        self
    }

    pub(in crate::core) fn now(&self) -> i64 {
        self.clock.now()
    }

    // -- 1. Authorise the actor ---------------------------------------------

    /// The agent whose token this is, in `run`.
    pub fn agent(&self, token: &str, run: RunId) -> Result<Authorised, Refused> {
        match self.directory.agent_by_token(token) {
            Some(a) => Ok(Authorised(Actor::Agent {
                agent: AgentId(a.id),
                run,
            })),
            None => Err(refused(401, "unknown agent token")),
        }
    }

    /// The operator, with the admin token, acting for `owner`. An agent's
    /// token in its place is refused and audited against that agent.
    pub async fn operator(&self, token: &str, owner: &str) -> Result<Authorised, Refused> {
        let ok = self
            .settings
            .admin_token
            .as_deref()
            .is_some_and(|t| !t.is_empty() && asks::ct_eq(t, token));
        if !ok {
            if let Some(a) = self.directory.agent_by_token(token) {
                let mut e = Entry::new(Who::Agent(a.id), Logged::Refused);
                e.reason = Some("an agent's token used as the operator's".into());
                return Err(match self.audit.write(&e).await {
                    Ok(()) => refused(403, "an agent's token is not the operator's"),
                    Err(_) => refused(503, AUDIT_DOWN),
                });
            }
            return Err(refused(401, "the admin token is missing or wrong"));
        }
        if self.directory.user(owner).is_none() {
            return Err(refused(404, "no such user"));
        }
        Ok(Authorised(Actor::Operator {
            owner: Owner(owner.to_string()),
        }))
    }

    /// The person `owner`, through a grant the core has checked.
    #[cfg_attr(not(test), allow(dead_code))] // cards' grants, from phase 3
    pub(in crate::core) fn person(owner: Owner, via: Grant) -> Authorised {
        Authorised(Actor::Person { owner, via })
    }

    /// An actor the core has checked by other means (an execution's
    /// capability).
    pub(in crate::core) fn authorised(actor: Actor) -> Authorised {
        Authorised(actor)
    }

    /// The core, for one owner.
    #[cfg_attr(not(test), allow(dead_code))] // hooks and deferred work, from phase 3
    pub(in crate::core) fn core(owner: Owner) -> Authorised {
        Authorised(Actor::Core { owner })
    }

    // -- The one path ---------------------------------------------------------

    /// Runs `feature.action` with `args` for `who`.
    pub async fn act(
        &self,
        who: &Authorised,
        feature: &str,
        action: &str,
        args: Value,
    ) -> Result<Outcome, Refused> {
        let actor = &who.0;
        let mut entry = Entry::new(who_of(actor), Logged::Refused);
        entry.args = summarize(&args);
        if let Actor::Agent { run, .. } = actor {
            entry.run = Some(run.0);
        }
        let mut rec = None;
        let r = self
            .path(actor, feature, action, args, &mut entry, &mut rec)
            .await;
        let r = self.finish(r, entry).await;
        let Some(mut rec) = rec else { return r };
        // After a call: each granted feature's hook, with the outcome's
        // word; its informing effects go to the run.
        let call = rec.call();
        let word = match &r {
            Ok(o) if o.effects.iter().any(|e| matches!(e, Effect::Ask(_))) => "asked",
            Ok(o) if o.result.get("listed") == Some(&Value::Bool(true)) => "asked",
            Ok(o) if o.result.get("already_done") == Some(&Value::Bool(true)) => "repeated",
            Ok(_) => "done",
            Err(e) if e.status == 502 || e.status == 500 => "failed",
            Err(_) => "refused",
        };
        self.after_call(&rec.run, &call, word).await;
        match r {
            Ok(mut o) => {
                self.deliver(&rec.run, rec.feature, &mut o).await;
                o.notices = self.notices(&rec.run.owner, &rec.run.agent).await;
                Ok(o)
            }
            Err(e) => {
                if !rec.written {
                    // A refusal is an entry too: the core's words only.
                    let summary = Some(e.message.clone());
                    let _ = self.write_rec(&mut rec, "refused", false, summary).await;
                }
                Err(e)
            }
        }
    }

    /// Writes a stop's refusal row, if it needs one.
    async fn finish<T>(&self, r: Result<T, Stop>, mut entry: Entry) -> Result<T, Refused> {
        match r {
            Ok(v) => Ok(v),
            Err(Stop::Recorded(r)) => Err(r),
            Err(Stop::Audit {
                outcome,
                status,
                message,
                reason,
            }) => {
                entry.outcome = outcome;
                entry.reason = Some(reason);
                match self.audit.write(&entry).await {
                    Ok(()) => Err(refused(status, message)),
                    Err(_) => Err(refused(503, AUDIT_DOWN)),
                }
            }
        }
    }

    async fn path(
        &self,
        actor: &Actor,
        feature: &str,
        action: &str,
        args: Value,
        entry: &mut Entry,
        rec: &mut Option<Rec>,
    ) -> Result<Outcome, Stop> {
        let d = self.derive(actor)?;
        entry.owner = Some(d.owner.0.clone());
        let run = match actor {
            Actor::Agent { agent, run } => Some(self.run_of(&d.owner, agent, *run, false).await?),
            _ => None,
        };
        let (f, a) = self.find(actor, &d, feature, action)?;
        entry.feature = Some(f.id.into());
        entry.action = Some(a.id.into());
        if let Some(run) = run {
            // A change to sesh's own record of the run is entered as a read.
            let (change, confirms) = match &a.does {
                Does::Change(c) if c.counts => (true, c.confirms),
                Does::Change(_) | Does::Read => (false, false),
            };
            *rec = Some(Rec {
                run,
                feature: f.id,
                action: a.id,
                change,
                confirms,
                digest: change.then(|| runs::digest(f.id, a.id, &args)),
                ask: None,
                written: false,
                made: None,
            });
        }
        check_args(a, &args)?;
        if let Some(r) = rec.as_mut() {
            // A change offered in a chat's run only is refused in any
            // other; a read never is (d20).
            if matches!(a.does, Does::Change(_))
                && a.surfaces.tool == Some(ToolIn::ChatRun)
                && !r.run.is_chat()
            {
                return Err(stop(
                    403,
                    format!("{}.{} works only in a chat with your owner", f.id, a.id),
                    "only in a chat's run",
                ));
            }
            // In a job's run, the job says what its step may call
            // (specs/093 FR-059).
            if r.run.source_kind == SourceKind::Job {
                self.allowed(&d.owner, f, a, &r.run).await?;
            }
            // Before a call: a hook may say it is already done, and
            // nothing else.
            if self.before_call(&r.run, &r.call()).await == Carry::AlreadyDone {
                let mut row = entry.clone();
                row.outcome = Logged::Allowed;
                row.reason = Some("already done, a before-a-call hook said; not run".into());
                if self.audit.write(&row).await.is_err() {
                    return Err(Stop::Recorded(refused(503, AUDIT_DOWN)));
                }
                let _ = self.write_rec(r, "repeated", false, None).await;
                return Ok(Outcome::result(json!({
                    "already_done": true,
                    "note": format!("{}.{} was already done; it was not done again.", f.id, a.id),
                })));
            }
            if let Some(o) = self.repeated(a, r, entry).await? {
                return Ok(o);
            }
            // The same call as one whose outcome is unknown waits for
            // somebody to look (specs/105 FR-004): the person and the
            // operator are never held.
            if super::operations::recorded(f, a)
                && let Some(digest) = r.digest.clone()
            {
                let since = self.now() - self.settings.unknown_hold_secs;
                let held = self
                    .in_tx(&d.owner, |rows| {
                        Box::pin(async move {
                            super::operations::held(&rows, f.id, a.id, &digest, since).await
                        })
                    })
                    .await
                    .map_err(|_| stop_same(503, DB_DOWN))?;
                if held {
                    return Err(stop(
                        409,
                        super::operations::HELD.text(),
                        super::operations::HELD_REASON,
                    ));
                }
            }
        }
        let mut note = None;
        if let (Actor::Agent { agent, run }, Does::Change(change)) = (actor, &a.does) {
            if let Some(check) = change.check {
                self.check(actor, &d.owner, f, check, &args, rec.as_ref())
                    .await?;
            }
            match self
                .gate(agent, *run, &d.owner, f, a, change, &args, entry, rec)
                .await?
            {
                Pass::Run(n) => note = n,
                Pass::Answer(o) => return Ok(o),
            }
        }
        self.run(
            actor,
            &d.owner,
            f,
            a,
            args,
            None,
            note,
            entry,
            rec.as_mut(),
            None,
            None,
        )
        .await
    }

    /// The run an agent's call is in: the agent's own, of its owner, and
    /// in progress (unless it is an ask's stored call, which runs in the
    /// run that asked, whatever has become of it).
    async fn run_of(
        &self,
        owner: &Owner,
        agent: &AgentId,
        run: RunId,
        stored: bool,
    ) -> Result<Run, Stop> {
        let found = self
            .in_tx(owner, |rows| {
                Box::pin(async move { runs::get(&rows, run).await })
            })
            .await
            .map_err(db)?;
        match found {
            Some(r) if r.agent == *agent && (stored || r.running()) => Ok(r),
            _ => Err(stop_same(403, "no run in progress for this agent")),
        }
    }

    /// Asks the source of a job's run whether its step may make this
    /// call. A call it does not allow is neither asked nor run, with one
    /// audit row; the source's words are the answer.
    async fn allowed(
        &self,
        owner: &Owner,
        f: &'static Feature,
        a: &'static Action,
        run: &Run,
    ) -> Result<(), Stop> {
        let source = run
            .feature
            .as_deref()
            .and_then(|id| self.registry.iter().copied().find(|x| x.id == id))
            .and_then(|jf| jf.runs.map(|s| (jf, s)));
        let Some((jf, src)) = source else {
            return Ok(());
        };
        let call = runs::Called {
            tool: crate::core::agents::tool_name(f.id, a.id),
            feature: f.id,
            stands: runs::Stands::of(a),
        };
        let down = |_| stop(503, DB_DOWN, "database unavailable");
        let mut conn = self.pool.conn().await.map_err(down)?;
        let tx = conn.begin(scope(owner)?).await.map_err(down)?;
        let core = Actor::Core {
            owner: owner.clone(),
        };
        let added = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let r = {
            let mut cx = Cx::new(self, jf, owner, &core, tx.rows(), self.now(), added);
            src.allows(&mut cx, run.source.clone(), call).await
        };
        let _ = tx.rollback().await;
        match r {
            Ok(None) => Ok(()),
            Ok(Some(words)) => Err(stop(409, words.text(), "not this step's call")),
            Err(_) => Err(stop(503, DB_DOWN, "the job could not be read")),
        }
    }

    /// A change an earlier run of the same job already made: answered
    /// as already done, with one audit row, never run again (L-RUN-027).
    async fn repeated(
        &self,
        a: &'static Action,
        rec: &mut Rec,
        entry: &mut Entry,
    ) -> Result<Option<Outcome>, Stop> {
        let Does::Change(change) = &a.does else {
            return Ok(None);
        };
        if change.repeat_safe || !change.counts || rec.run.source_kind != SourceKind::Job {
            return Ok(None);
        }
        let (job, digest, run) = (
            rec.run.source.clone(),
            rec.digest.clone().unwrap_or_default(),
            rec.run.id,
        );
        let owner = rec.run.owner.clone();
        let made = self
            .in_tx(&owner, |rows| {
                Box::pin(async move { runs::already_made(&rows, &job, &digest, run).await })
            })
            .await
            .map_err(db)?;
        if !made {
            return Ok(None);
        }
        let mut row = entry.clone();
        row.outcome = Logged::Allowed;
        row.reason = Some("already made in an earlier run of this job; not run again".into());
        if self.audit.write(&row).await.is_err() {
            return Err(Stop::Recorded(refused(503, AUDIT_DOWN)));
        }
        let _ = self.write_rec(rec, "repeated", false, None).await;
        Ok(Some(Outcome::result(json!({
            "already_done": true,
            "note": ALREADY_MADE,
        }))))
    }

    // -- 2. Derive the owner --------------------------------------------------

    fn derive(&self, actor: &Actor) -> Result<Derived, Stop> {
        let person = |owner: &Owner, missing: &str| match self.directory.user(owner.as_str()) {
            Some(u) => Ok(Derived {
                owner: Owner(u.name),
                granted: None,
            }),
            None => Err(stop_same(403, missing)),
        };
        match actor {
            Actor::Agent { agent, .. } => {
                let Some(a) = self.directory.agent(&agent.0) else {
                    return Err(stop_same(403, "agent no longer exists"));
                };
                match self.directory.user(&a.owner) {
                    Some(u) => Ok(Derived {
                        owner: Owner(u.name),
                        granted: Some(a.features),
                    }),
                    None => Err(stop_same(403, "this agent's owner was removed")),
                }
            }
            Actor::Person { owner, .. } => person(owner, "this person was removed"),
            Actor::Operator { owner } | Actor::Core { owner } => person(owner, "no such user"),
        }
    }

    // -- 3. Find the action ---------------------------------------------------

    fn find(
        &self,
        actor: &Actor,
        d: &Derived,
        feature: &str,
        action: &str,
    ) -> Result<(&'static Feature, &'static Action), Stop> {
        if let Some(granted) = &d.granted
            && !granted.iter().any(|g| g == feature)
        {
            return Err(stop_same(403, "feature not granted to this agent"));
        }
        let none = || stop_same(404, "no such action");
        let f = self
            .registry
            .iter()
            .copied()
            .find(|f| f.id == feature)
            .ok_or_else(none)?;
        let a = f.actions.iter().find(|a| a.id == action).ok_or_else(none)?;
        // Offered on the actor's surface: a tool to an agent, a command to
        // the operator; a person's card and the core may name any.
        let offered = match actor {
            Actor::Agent { .. } => a.surfaces.tool.is_some(),
            Actor::Operator { .. } => a.surfaces.command.is_some(),
            Actor::Person { .. } | Actor::Core { .. } => true,
        };
        if !offered {
            return Err(none());
        }
        Ok((f, a))
    }

    // -- 4. Gate ----------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    async fn gate(
        &self,
        agent: &AgentId,
        run: RunId,
        owner: &Owner,
        f: &'static Feature,
        a: &'static Action,
        change: &Change,
        args: &Value,
        entry: &mut Entry,
        rec: &mut Option<Rec>,
    ) -> Result<Pass, Stop> {
        let asks_now = match &change.ask {
            AskRule::Never => false,
            AskRule::Always(_) | AskRule::RuleIf(..) => true,
            AskRule::PerCall(_, gate) => gate(args),
            AskRule::Reading(_, asks) => {
                self.reads_ask(agent, run, owner, f, *asks, args, rec.as_ref())
                    .await?
            }
        };
        if !asks_now {
            return Ok(Pass::Run(None));
        }
        let name = format!("{}.{}", f.id, a.id);
        let identity = asks::identity(&agent.0, f.id, a.id, args);
        let now = self.now();
        let unavailable = |_| stop(503, APPROVALS_DOWN, "approvals unavailable");
        // In a job's `do` step, a change that lists is listed where it
        // would ask (specs/100): no ask of its own answers it.
        let listing = Self::lists(change, rec.as_ref());

        let mut conn = self.pool.conn().await.map_err(unavailable)?;
        let tx = conn.begin(scope(owner)?).await.map_err(unavailable)?;
        // An earlier identical ask answers first.
        let earlier = if listing {
            None
        } else {
            asks::latest(&tx.rows(), &agent.0, &identity)
                .await
                .map_err(unavailable)?
        };
        if let Some(earlier) = earlier {
            let id = earlier.id.clone();
            match earlier.state.as_str() {
                "pending" if earlier.expires_at > now => {
                    tx.commit().await.map_err(unavailable)?;
                    drop(conn);
                    mark_written(rec);
                    return self.hold(owner, &name, &id, true, entry).await;
                }
                "pending" => {
                    asks::close(&tx.rows(), &id, "expired", None, now)
                        .await
                        .map_err(unavailable)?;
                    tx.commit().await.map_err(unavailable)?;
                    entry.call = Some(id.clone());
                    return Err(stop(
                        403,
                        format!("the ask for {name} expired; making the call again asks again"),
                        format!("ask {id} expired"),
                    ));
                }
                "running" => {
                    tx.commit().await.map_err(unavailable)?;
                    drop(conn);
                    mark_written(rec);
                    return self.hold(owner, &name, &id, true, entry).await;
                }
                "done"
                    if earlier.delivered_at.is_none()
                        && earlier.hold_until.is_some_and(|h| h > now) =>
                {
                    let won = asks::deliver(&tx.rows(), &id, now)
                        .await
                        .map_err(unavailable)?;
                    tx.commit().await.map_err(unavailable)?;
                    if won {
                        mark_written(rec);
                        return self.collected(&earlier, &name, entry).await;
                    }
                    // Another call collected it: this one is a new call.
                    return Box::pin(self.gate(agent, run, owner, f, a, change, args, entry, rec))
                        .await;
                }
                "denied"
                    if earlier.decided_at.unwrap_or(earlier.created_at)
                        + self.settings.ask_ttl_secs
                        > now =>
                {
                    tx.commit().await.map_err(unavailable)?;
                    entry.call = Some(id.clone());
                    return Err(stop(
                        403,
                        format!("{name} was denied by the person; don't retry it"),
                        format!("ask {id} denied"),
                    ));
                }
                _ => {}
            }
        }
        tx.commit().await.map_err(unavailable)?;
        // Then the person's standing rules, in a transaction of their own:
        // if they can't be read, the call asks.
        let call_scope = policy::scope_of(change.scope, args);
        let decision = {
            let tx = conn.begin(scope(owner)?).await.map_err(unavailable)?;
            let d = policy::decide(
                &tx.rows(),
                &agent.0,
                &name,
                change.scope,
                change.standing,
                &call_scope,
                now,
            )
            .await;
            // Noting when it last matched may fail; the decision stands.
            let _ = tx.commit().await;
            d
        };
        match decision {
            // A rule allows only a call it may answer (`Ask::RuleIf`).
            Decision::Allow(r) if change.rule_may(args) => {
                return Ok(Pass::Run(Some(format!(
                    "allowed by rule {} (v{})",
                    r.id, r.version
                ))));
            }
            Decision::Deny(r) => {
                return Err(stop(
                    403,
                    format!("{name} is refused by the person's rule; don't retry it"),
                    format!("denied by rule {} (v{})", r.id, r.version),
                ));
            }
            Decision::Allow(_) | Decision::Ask => {}
        }
        if listing {
            drop(conn);
            return self.list_row(owner, f, a, args, entry, rec).await;
        }
        let tx = conn.begin(scope(owner)?).await.map_err(unavailable)?;
        let (pending, hour) = asks::counts(&tx.rows(), &owner.0, now)
            .await
            .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        drop(conn);
        if pending >= self.settings.pending_max || hour >= self.settings.per_hour {
            return Err(stop_same(429, "too many approval requests"));
        }

        // A new ask: audited before anyone is asked.
        let id = asks::new_id();
        entry.call = Some(id.clone());
        let mut asked = entry.clone();
        asked.outcome = Logged::Asked;
        asked.reason = Some(format!("ask {id}"));
        if self.audit.write(&asked).await.is_err() {
            return Err(Stop::Recorded(refused(
                503,
                "the audit log is unavailable; nothing was asked",
            )));
        }
        let identity_again = identity.clone();
        let ask = Ask {
            id: id.clone(),
            owner: owner.0.clone(),
            agent: agent.0.clone(),
            run: run.0,
            feature: f.id.into(),
            action: a.id.into(),
            identity,
            created_at: now,
            expires_at: now + self.settings.ask_ttl_secs,
            state: "pending".into(),
            reason: None,
            decided_at: None,
            args: Some(args.clone()),
            outcome: None,
            result: None,
            hold_until: None,
            delivered_at: None,
            chosen: None,
        };
        // Counted again where it is inserted, under the owner's lock: calls
        // made at once all passed the count above.
        let (pending_max, per_hour) = (self.settings.pending_max, self.settings.per_hour);
        // The run's record: an entry waiting on the ask, its id only. It
        // is written with the ask, before the person is told: their yes
        // may come while they are still being told, and it settles this
        // entry (a job's step is proven by it, and the guard against a
        // change made twice reads it).
        let waiting = rec.as_mut().map(|r| {
            r.ask = Some(id.clone());
            let e = r.entry("asked", false, None, now);
            r.ask = None;
            e
        });
        let o = owner.0.clone();
        let inserted = self
            .in_tx(owner, |rows| {
                Box::pin(async move {
                    let made = asks::insert_within(&rows, &ask, pending_max, per_hour).await?;
                    if made && let Some(e) = &waiting {
                        runs::add_entry(&rows, &o, e).await?;
                    }
                    Ok(made)
                })
            })
            .await;
        match inserted {
            Ok(true) => mark_written(rec),
            Ok(false) => return Err(stop_same(429, "too many approval requests")),
            // An identical call asked at the same moment: one ask a call
            // (threat model F29); this call holds on that one.
            Err(e) if e.is_unique_violation() => {
                let (who, same) = (agent.0.clone(), identity_again.clone());
                let earlier = self
                    .in_tx(owner, |rows| {
                        Box::pin(async move { asks::latest(&rows, &who, &same).await })
                    })
                    .await
                    .map_err(unavailable)?;
                let Some(earlier) = earlier.filter(|e| e.state == "pending") else {
                    return Err(stop(503, APPROVALS_DOWN, "approvals unavailable"));
                };
                mark_written(rec);
                return self.hold(owner, &name, &earlier.id, true, entry).await;
            }
            Err(e) => return Err(unavailable(e)),
        }
        let note = AskNote {
            id: id.clone(),
            owner: owner.clone(),
            agent: agent.clone(),
            feature: f.id,
            action: a.id,
            chat: rec.as_ref().and_then(|r| r.run.chat.clone()),
        };
        if self.channel.ask(&note).await.is_err() {
            let at = self.now();
            let close_id = id.clone();
            let _ = self
                .in_tx(owner, |rows| {
                    Box::pin(async move {
                        asks::close(
                            &rows,
                            &close_id,
                            "denied",
                            Some("approval channel unavailable"),
                            at,
                        )
                        .await
                    })
                })
                .await;
            return Err(stop(
                503,
                "approval channel unavailable; nothing was run",
                "approval channel unavailable",
            ));
        }
        if let Some(r) = rec.as_ref() {
            // The ask's card goes on the run now, not after the hold: in a
            // chat the person sees it while the call waits.
            let d = super::effects::Delivery {
                kind: super::effects::DeliveryKind::Ask,
                feature: f.id.to_string(),
                key: id.clone(),
            };
            let _ = self.add_delivery(&r.run, &d, false).await;
        }
        self.hold(owner, &name, &id, false, entry).await
    }

    /// The brief hold (d19): waits up to the setting for the person to
    /// answer ask `id`. Answered, the call gets its outcome now; not, it is
    /// told the person is being asked.
    async fn hold(
        &self,
        owner: &Owner,
        name: &str,
        id: &str,
        again: bool,
        entry: &mut Entry,
    ) -> Result<Pass, Stop> {
        entry.call = Some(id.to_string());
        let deadline = tokio::time::Instant::now() + self.settings.hold;
        loop {
            // Registered before the read, so an answer between the read and
            // the wait still wakes it.
            let woken = self.decided.notified();
            tokio::pin!(woken);
            woken.as_mut().enable();
            let read_id = id.to_string();
            let ask = self
                .in_tx(owner, |rows| {
                    Box::pin(async move { asks::get(&rows, &read_id).await })
                })
                .await
                .map_err(|_| stop(503, APPROVALS_DOWN, "approvals unavailable"))?;
            let Some(ask) = ask else {
                return Err(stop(503, APPROVALS_DOWN, "the ask is gone"));
            };
            match ask.state.as_str() {
                "done" | "denied" | "expired" => {
                    let at = self.now();
                    let deliver_id = id.to_string();
                    let won = self
                        .in_tx(owner, |rows| {
                            Box::pin(async move { asks::deliver(&rows, &deliver_id, at).await })
                        })
                        .await
                        .map_err(|_| stop(503, APPROVALS_DOWN, "approvals unavailable"))?;
                    if !won {
                        return Err(stop(
                            409,
                            format!("the outcome of {name} was already delivered"),
                            format!("ask {id} already delivered"),
                        ));
                    }
                    return match ask.state.as_str() {
                        "done" => self.collected(&ask, name, entry).await,
                        "denied" => Err(stop(
                            403,
                            format!("{name} was denied by the person; don't retry it"),
                            format!("ask {id} denied"),
                        )),
                        _ => Err(stop(
                            403,
                            format!("the ask for {name} expired; making the call again asks again"),
                            format!("ask {id} expired"),
                        )),
                    };
                }
                _ => {}
            }
            if tokio::time::Instant::now() >= deadline {
                break;
            }
            tokio::select! {
                _ = &mut woken => {}
                _ = tokio::time::sleep(Duration::from_millis(250)) => {}
                _ = tokio::time::sleep_until(deadline) => {}
            }
        }
        // Not answered yet: the call says so, and the ask stays open.
        if again {
            let mut waiting = entry.clone();
            waiting.outcome = Logged::Asked;
            waiting.reason = Some(format!("ask {id} still waiting"));
            if self.audit.write(&waiting).await.is_err() {
                return Err(Stop::Recorded(refused(503, AUDIT_DOWN)));
            }
        }
        let note = if again {
            "This is still waiting for the person's answer. Don't make the call again, and don't describe what they are shown."
        } else {
            "The person has been asked. Don't make the call again, and don't describe what they are shown."
        };
        Ok(Pass::Answer(Outcome::with(
            json!({"asked": true, "ask": id, "note": note}),
            vec![Effect::Ask(AskRef { id: id.to_string() })],
        )))
    }

    /// An approved call's outcome, collected once: audited as delivered,
    /// never run again.
    async fn collected(&self, ask: &Ask, name: &str, entry: &mut Entry) -> Result<Pass, Stop> {
        let mut row = entry.clone();
        row.outcome = Logged::Delivered;
        row.call = Some(ask.id.clone());
        row.reason = Some(format!(
            "outcome of ask {} delivered; not run again",
            ask.id
        ));
        if self.audit.write(&row).await.is_err() {
            return Err(Stop::Recorded(refused(503, AUDIT_DOWN)));
        }
        let why = match ask.outcome.as_deref() {
            Some("done") => {
                return Ok(Pass::Answer(Outcome::result(
                    ask.result.clone().unwrap_or(Value::Null),
                )));
            }
            Some("refused") => "it was refused when it was to run",
            Some("failed") => "it failed when it ran",
            _ => "whether it was done is unknown; check before trying again",
        };
        Err(Stop::Recorded(refused(
            409,
            format!(
                "{name} was approved, but {why} (ask {}). Making the call again asks again.",
                ask.id
            ),
        )))
    }

    // -- 5 to 8. Record, run, commit, record --------------------------------

    #[allow(clippy::too_many_arguments)]
    async fn run(
        &self,
        actor: &Actor,
        owner: &Owner,
        f: &'static Feature,
        a: &'static Action,
        args: Value,
        call: Option<String>,
        note: Option<String>,
        entry: &mut Entry,
        rec: Option<&mut Rec>,
        chosen: Option<super::cx::Chosen>,
        confirmed: Option<super::mcp_out::Confirmed>,
    ) -> Result<Outcome, Stop> {
        let name = format!("{}.{}", f.id, a.id);
        let change = matches!(a.does, Does::Change(_));
        if change {
            let id = call.unwrap_or_else(asks::new_id);
            let mut intent = entry.clone();
            intent.outcome = Logged::Attempted;
            intent.reason = Some("attempt".into());
            intent.call = Some(id.clone());
            if self.audit.write(&intent).await.is_err() {
                return Err(Stop::Recorded(refused(
                    503,
                    "the audit log is unavailable; nothing was done",
                )));
            }
            entry.call = Some(id);
        }
        let ran = self
            .handler(actor, owner, f, a, args, rec, chosen, confirmed)
            .await;
        let with_note = |why: String| match &note {
            Some(n) => format!("{n}; {why}"),
            None => why,
        };
        match ran {
            Ok(o) => {
                entry.outcome = Logged::Allowed;
                entry.reason = note.clone();
                // Answered, not done: the person is asked first.
                for e in &o.effects {
                    let why = match e {
                        Effect::NeedGrant => "not run: the person is asked to connect".to_string(),
                        Effect::Confirm(id) => {
                            format!("not done: confirmation {id} asked of the person")
                        }
                        _ => continue,
                    };
                    entry.outcome = Logged::Asked;
                    entry.reason = Some(with_note(why));
                }
                if self.audit.write(entry).await.is_err() {
                    return Err(Stop::Recorded(if change {
                        refused(
                            500,
                            format!(
                                "{name} was done, but the audit log couldn't record it; don't do it again"
                            ),
                        )
                    } else {
                        refused(503, AUDIT_DOWN)
                    }));
                }
                Ok(o)
            }
            Err(fail) => {
                entry.outcome = fail.logged;
                entry.reason = Some(with_note(fail.reason));
                if self.audit.write(entry).await.is_err() {
                    return Err(Stop::Recorded(if change {
                        refused(
                            500,
                            format!("{name} failed, and the audit log couldn't record it"),
                        )
                    } else {
                        refused(503, AUDIT_DOWN)
                    }));
                }
                Err(Stop::Recorded(fail.refused))
            }
        }
    }

    /// The handler, in one transaction bound to the owner: committed if it
    /// returns its outcome, rolled back if it refuses. An agent's call in
    /// a run has its entry written in the same transaction when it went
    /// through, and in one of its own when it didn't.
    #[allow(clippy::too_many_arguments)]
    async fn handler(
        &self,
        actor: &Actor,
        owner: &Owner,
        f: &'static Feature,
        a: &'static Action,
        args: Value,
        rec: Option<&mut Rec>,
        chosen: Option<super::cx::Chosen>,
        confirmed: Option<super::mcp_out::Confirmed>,
    ) -> Result<Outcome, Failure> {
        let down = || Failure {
            logged: Logged::Failed,
            reason: "database unavailable".into(),
            refused: refused(503, DB_DOWN),
        };
        // An agent's call holds a connection while its handler waits on
        // the outside: one agent has at most `CALLS_AT_ONCE` of them.
        let _slot = match actor {
            Actor::Agent { agent, .. } => {
                let slot = self.slots.take(&agent.0).ok_or_else(|| Failure {
                    logged: Logged::Refused,
                    reason: "too many calls at once".into(),
                    refused: refused(429, TOO_MANY),
                })?;
                Some(slot)
            }
            _ => None,
        };
        let now = self.now();
        let repeat = confirmed.is_some();
        // A read the person allowed at the service: this call, if it is
        // the same one, carries their answer, taken first and in its own
        // transaction so that it goes with one call only and no row is
        // held while the service is called. Asked again, it is a new
        // question, not a repeat.
        let confirmed = match (&confirmed, actor, &a.does) {
            (None, Actor::Agent { agent, .. }, Does::Read)
                if f.credentials
                    .iter()
                    .any(|c| matches!(c.kind, super::declare::CredentialKind::Grant(_))) =>
            {
                let (agent, made) = (agent.clone(), args.clone());
                self.in_tx(owner, |rows| {
                    Box::pin(
                        async move { super::confirm::take(&rows, &agent, f, a, &made, now).await },
                    )
                })
                .await
                .map_err(|_| down())?
            }
            _ => confirmed,
        };
        // A change that reaches outside is written down, and committed,
        // before it runs: whatever happens next, sesh knows it was under
        // way (specs/105 FR-001). Without the record it doesn't run.
        let op = if super::operations::recorded(f, a) {
            let (agent, run) = match actor {
                Actor::Agent { agent, run } => (Some(agent.clone()), Some(run.0)),
                _ => (None, None),
            };
            let digest = runs::digest(f.id, a.id, &args);
            let whose = owner.clone();
            let id = self
                .in_tx(owner, |rows| {
                    Box::pin(async move {
                        super::operations::start(
                            &rows,
                            &super::operations::Start {
                                owner: &whose,
                                agent: agent.as_ref(),
                                run,
                                feature: f.id,
                                action: a.id,
                                digest: &digest,
                                now,
                            },
                        )
                        .await
                    })
                })
                .await
                .map_err(|_| down())?;
            Some(id)
        } else {
            None
        };
        let mut conn = match self.pool.conn().await {
            Ok(c) => c,
            Err(_) => {
                self.settle_op(owner, op, Settled::Failed, None, false)
                    .await;
                return Err(down());
            }
        };
        let scope = Scope::owner(owner.as_str()).map_err(|_| down())?;
        let tx = match conn.begin(scope).await {
            Ok(t) => t,
            Err(_) => {
                self.settle_op(owner, op, Settled::Failed, None, false)
                    .await;
                return Err(down());
            }
        };
        let added = Arc::new(std::sync::atomic::AtomicBool::new(false));
        // The call as made, should a service ask the person to confirm it.
        let made = args.clone();
        let r = {
            let mut cx = Cx::new(self, f, owner, actor, tx.rows(), now, added.clone());
            if let Some(rec) = &rec {
                cx = cx.in_run(&rec.run);
            }
            cx.chosen = chosen;
            cx.confirmed = confirmed;
            (a.run.handler)(&mut cx, args).await
        };
        // An agent's call that needs the person first is answered, not
        // refused: the person is asked, and the call's entry waits.
        let mut waits = false;
        let r = match r {
            Err(Refusal::NeedGrant) if matches!(actor, Actor::Agent { .. }) => {
                waits = true;
                Ok(Outcome::with(
                    json!({"connected": false, "note": ASKED_TO_CONNECT}),
                    vec![Effect::NeedGrant],
                ))
            }
            // The operator's command is answered too, with the card's
            // page to hand the person: only they can connect.
            Err(Refusal::NeedGrant) if matches!(actor, Actor::Operator { .. }) => {
                waits = true;
                Ok(Outcome::with(
                    json!({"connected": false, "note": NOT_CONNECTED}),
                    vec![Effect::NeedGrant],
                ))
            }
            // A service asks the person itself: the call is kept, in
            // this transaction, and the core's card goes on the run. A
            // repeat that is asked again is refused: one answer, one try.
            Err(Refusal::Confirm(p)) if !repeat => match actor {
                Actor::Agent { agent, run } => super::confirm::store(
                    &tx.rows(),
                    owner,
                    agent,
                    *run,
                    f,
                    a,
                    &made,
                    &p,
                    now,
                    self.settings.pending_max,
                )
                .await
                .map(|id| {
                    waits = true;
                    Outcome::with(
                        json!({"confirming": true, "note": ASKED_TO_CONFIRM}),
                        vec![Effect::Confirm(id)],
                    )
                }),
                _ => Err(Refusal::Confirm(p)),
            },
            other => other,
        };
        type Ran<'r> = Result<(Outcome, Option<&'r mut Rec>), (Refusal, Option<&'r mut Rec>)>;
        let r: Ran<'_> = match (r, rec) {
            (Ok(o), Some(rec)) => {
                let summary = Some(runs::bounded(&o.result.to_string()));
                let confirms = rec.confirms && !waits;
                let word = if waits { "asked" } else { "done" };
                // Evidence is a change's: a read's outcome keeps none.
                rec.made = o
                    .made
                    .as_deref()
                    .filter(|_| !waits && matches!(a.does, Does::Change(_)))
                    .map(super::operations::bounded);
                match rec.write(&tx.rows(), word, confirms, summary, now).await {
                    Ok(()) => Ok((o, Some(rec))),
                    Err(e) => Err((Refusal::Data(e), None)),
                }
            }
            (Ok(o), None) => Ok((o, None)),
            (Err(why), rec) => Err((why, rec)),
        };
        match r {
            Ok((o, rec)) => match tx.commit().await {
                Ok(()) => {
                    drop(conn);
                    // Asked to connect or confirm: nothing was made yet.
                    let how = if waits {
                        Settled::Failed
                    } else {
                        Settled::Done
                    };
                    let made = o.made.as_deref().filter(|_| !waits);
                    self.settle_op(owner, op, how, made, false).await;
                    if added.load(Ordering::SeqCst) {
                        self.deferred_added.notify_one();
                    }
                    Ok(o)
                }
                // The handler returned and the commit failed: its rows
                // rolled back, but a change that reaches outside may be
                // made there, so nobody is told nothing was (specs/102
                // FR-003). The run keeps it as unknown, in its own
                // transaction, for the guard against making it twice.
                Err(e) if matches!(a.does, Does::Change(_)) && reaches_outside(f) => {
                    drop(conn);
                    // The caller is told now: no notice later.
                    self.settle_op(owner, op, Settled::Unknown, None, true)
                        .await;
                    if let Some(rec) = rec {
                        let _ = self.write_rec(rec, "unknown", false, None).await;
                    }
                    Err(Failure {
                        logged: Logged::Failed,
                        reason: format!("{UNKNOWN_REASON}: {e}"),
                        refused: refused(503, UNKNOWN_OUTCOME),
                    })
                }
                Err(e) => Err(Failure {
                    logged: Logged::Failed,
                    reason: e.to_string(),
                    refused: refused(500, "the database failed; nothing was changed"),
                }),
            },
            Err((why, rec)) => {
                let _ = tx.rollback().await;
                drop(conn);
                self.settle_op(owner, op, Settled::Failed, None, false)
                    .await;
                if let Some(rec) = rec {
                    let outcome = match &why {
                        Refusal::Data(_) => "failed",
                        _ => "refused",
                    };
                    let summary = match &why {
                        Refusal::Invalid(w)
                        | Refusal::Unavailable(w)
                        | Refusal::Outside(w)
                        | Refusal::Conflict(w) => Some(w.text()),
                        Refusal::NotFound => Some("not found".to_string()),
                        Refusal::NeedGrant => Some(NOT_CONNECTED.to_string()),
                        Refusal::Confirm(_) => Some(NOT_CONFIRMABLE.to_string()),
                        Refusal::Data(_) => None,
                    };
                    let _ = self.write_rec(rec, outcome, false, summary).await;
                }
                Err(failure(why))
            }
        }
    }

    /// A change's check (`Change::check`), for an agent's call before the
    /// gate: in a transaction bound to the owner that is always rolled
    /// back. Its refusal is audited and nobody is asked.
    async fn check(
        &self,
        actor: &Actor,
        owner: &Owner,
        f: &'static Feature,
        check: Check,
        args: &Value,
        rec: Option<&Rec>,
    ) -> Result<(), Stop> {
        let down = |_| stop(503, DB_DOWN, "database unavailable");
        let mut conn = self.pool.conn().await.map_err(down)?;
        let tx = conn.begin(scope(owner)?).await.map_err(down)?;
        let added = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let r = {
            let mut cx = Cx::new(self, f, owner, actor, tx.rows(), self.now(), added);
            if let Some(rec) = rec {
                cx = cx.in_run(&rec.run);
            }
            check(&mut cx, args.clone()).await
        };
        let _ = tx.rollback().await;
        r.map_err(|why| {
            let fail = failure(why);
            Stop::Audit {
                outcome: fail.logged,
                status: fail.refused.status,
                message: fail.refused.message,
                reason: format!("{CHECKED}{}", fail.reason),
            }
        })
    }

    /// Whether an agent's call of a change declared `Ask::Reading` asks:
    /// its `asks` read in a transaction bound to the owner that is always
    /// rolled back. A refusal there is audited and nobody is asked, as a
    /// check's.
    #[allow(clippy::too_many_arguments)]
    async fn reads_ask(
        &self,
        agent: &AgentId,
        run: RunId,
        owner: &Owner,
        f: &'static Feature,
        asks: super::declare::Asks,
        args: &Value,
        rec: Option<&Rec>,
    ) -> Result<bool, Stop> {
        let down = |_| stop(503, DB_DOWN, "database unavailable");
        let mut conn = self.pool.conn().await.map_err(down)?;
        let tx = conn.begin(scope(owner)?).await.map_err(down)?;
        let added = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let actor = Actor::Agent {
            agent: agent.clone(),
            run,
        };
        let r = {
            let mut cx = Cx::new(self, f, owner, &actor, tx.rows(), self.now(), added);
            if let Some(rec) = rec {
                cx = cx.in_run(&rec.run);
            }
            asks(&mut cx, args.clone()).await
        };
        let _ = tx.rollback().await;
        r.map_err(|why| {
            let fail = failure(why);
            Stop::Audit {
                outcome: fail.logged,
                status: fail.refused.status,
                message: fail.refused.message,
                reason: format!("{CHECKED}{}", fail.reason),
            }
        })
    }

    /// `f` in a transaction bound to `owner`, committed if it succeeds.
    pub(in crate::core) async fn in_tx<T: Send>(
        &self,
        owner: &Owner,
        f: impl for<'r> FnOnce(data::Rows<'r>) -> BoxFuture<'r, Result<T, data::Error>> + Send,
    ) -> Result<T, data::Error> {
        let mut conn = self.pool.conn().await?;
        let tx = conn.begin(Scope::owner(owner.as_str())?).await?;
        let v = f(tx.rows()).await?;
        tx.commit().await?;
        Ok(v)
    }

    // -- The person's answer ----------------------------------------------------

    /// The person answers ask `id`, signed in to their chat as `by`: the
    /// relay read `by` from Open WebUI's signed header and the account
    /// linked to it (threat model F6). Nothing else answers an ask: an
    /// ask has no secret, and a card's link decides nothing. The answer is
    /// the person's (an `Actor::Person` of the ask's owner, who must be
    /// `by`) and audited as theirs; a yes runs the stored call at once, as
    /// the agent that asked.
    pub async fn answer(&self, id: &str, by: &Owner, answer: Answer) -> Result<Answered, Refused> {
        self.answer_with(id, by, answer, &Value::Null).await
    }

    /// As [`Kernel::answer`], with what the person chose on the ask's
    /// card (`Prompt::choices`), as the card sent it: each value is
    /// checked against the prompt; one left out or not offered takes its
    /// default.
    pub(in crate::core) async fn answer_choosing(
        &self,
        id: &str,
        by: &Owner,
        answer: Answer,
        sent: &Value,
    ) -> Result<Answered, Refused> {
        self.answer_with(id, by, answer, sent).await
    }

    async fn answer_with(
        &self,
        id: &str,
        by: &Owner,
        answer: Answer,
        sent: &Value,
    ) -> Result<Answered, Refused> {
        let mut entry = Entry::new(Who::Person, Logged::Refused);
        entry.call = Some(id.to_string()).filter(|i| i.len() <= 64);
        let r = self.answer_path(id, by, answer, sent, &mut entry).await;
        self.finish(r, entry).await
    }

    async fn answer_path(
        &self,
        id: &str,
        by: &Owner,
        answer: Answer,
        sent: &Value,
        entry: &mut Entry,
    ) -> Result<Answered, Stop> {
        // Which owner's ask this is: the core's read across owners.
        let read_id = id.to_string();
        let found = async {
            let mut conn = self.pool.sweep().await?;
            let tx = conn.begin(Scope::all_owners()).await?;
            asks::get(&tx.rows(), &read_id).await
        }
        .await
        .map_err(|_| stop(503, APPROVALS_DOWN, "approvals unavailable"))?;
        let Some(ask) = found else {
            entry.call = None;
            return Err(stop_same(404, "no such ask"));
        };
        entry.owner = Some(ask.owner.clone());
        entry.agent = Some(ask.agent.clone());
        entry.run = Some(ask.run);
        entry.feature = Some(ask.feature.clone());
        entry.action = Some(ask.action.clone());
        if by.as_str() != ask.owner {
            return Err(stop(403, "forbidden", "not the ask's owner"));
        }
        let owner = Owner(ask.owner.clone());
        let now = self.now();
        if ask.state == "pending" && ask.expires_at <= now {
            let close_id = ask.id.clone();
            let _ = self
                .in_tx(&owner, |rows| {
                    Box::pin(
                        async move { asks::close(&rows, &close_id, "expired", None, now).await },
                    )
                })
                .await;
            self.decided.notify_waiters();
            return Err(stop(410, "this ask has expired", "answer after expiry"));
        }
        if ask.state != "pending" {
            return Err(stop(
                409,
                "this ask was already answered",
                format!("already {}", ask.state),
            ));
        }
        entry.args = summarize(ask.args.as_ref().unwrap_or(&Value::Null));

        // A standing rule is checked now and saved with the decision, in
        // its transaction: it stands only if this answer wins (threat
        // model F21).
        let (yes, rule) = match answer {
            Answer::Yes => (true, None),
            Answer::No => (false, None),
            Answer::AlwaysAllow(s) => (
                true,
                Some(self.rule_from_answer(&ask, s, RuleEffect::Allow)?),
            ),
            Answer::AlwaysDeny(s) => (
                false,
                Some(self.rule_from_answer(&ask, s, RuleEffect::Deny)?),
            ),
        };

        // What the person chose, checked against the prompt.
        let chosen = if yes {
            self.chosen_of(&ask, sent).await
        } else {
            Value::Null
        };
        // The decision: a compare-and-set held open while its row is
        // written, so it stands only if it is audited, and only one wins.
        let mut conn = self.pool.conn().await.map_err(db)?;
        let tx = conn.begin(scope(&owner)?).await.map_err(db)?;
        let moved = if yes {
            asks::start(&tx.rows(), &ask.id, now, &chosen).await
        } else {
            asks::close(
                &tx.rows(),
                &ask.id,
                "denied",
                Some("denied by the person"),
                now,
            )
            .await
        }
        .map_err(db)?;
        if !moved {
            return Err(stop(
                409,
                "this ask was already answered",
                "answered meanwhile",
            ));
        }
        if let Some(r) = &rule {
            let new = NewRule {
                agent: r.agent.as_deref(),
                action: &r.action,
                scope: &r.scope,
                effect: r.effect,
                expires_at: r.expires_at,
                made_by: MadeBy::Person,
            };
            // Rolled back with the decision if either fails.
            self.rule_in(&tx.rows(), &owner, &new, entry.clone(), now)
                .await?;
        }
        let mut decision = entry.clone();
        decision.outcome = if yes {
            Logged::Approved
        } else {
            Logged::Denied
        };
        decision.reason = Some(format!(
            "ask {} {}",
            ask.id,
            if yes { "approved" } else { "denied" }
        ));
        if self.audit.write(&decision).await.is_err() {
            // Rolled back: the ask stays pending.
            return Err(Stop::Recorded(refused(
                503,
                "the audit log is unavailable; nothing was decided",
            )));
        }
        tx.commit().await.map_err(db)?;
        drop(conn);
        if !yes {
            // A declined ask starts nothing; its notice waits (d19).
            self.decided.notify_waiters();
            return Ok(Answered::Denied);
        }

        // The stored call runs now, as the agent that asked, with what the
        // person chose; a list's ticked rows are made one by one.
        let mut ask = ask;
        ask.chosen = Some(chosen);
        let (kind, result, waits) = if super::lists::is_list(&ask.identity) {
            let (k, r) = self.make_list(&ask, sent).await;
            (k, r, None)
        } else {
            self.run_stored(&ask).await
        };
        // Work handed over is put to the person every time (specs/093
        // FR-014, FR-047): its outcome is the held call's alone, and a
        // later call in the same words is a new ask, never a collection.
        let handed = self
            .registry
            .iter()
            .any(|f| f.id == ask.feature && f.takes.is_some_and(|t| t.hands(&ask.action)));
        let held = if handed {
            0
        } else {
            self.settings.outcome_hold_secs
        };
        let hold_until = self.now() + held;
        let finish_id = ask.id.clone();
        let _ = self
            .in_tx(&owner, |rows| {
                Box::pin(async move {
                    asks::finish(&rows, &finish_id, kind, result.as_ref(), hold_until).await
                })
            })
            .await;
        self.decided.notify_waiters();
        // A run that ended waiting gets its follow-up (d19).
        self.follow_up(&owner, &ask).await;
        Ok(match waits {
            Some(w) => Answered::Waits(w),
            None => Answered::Ran(kind),
        })
    }

    /// Runs an approved ask's stored call through the same checks as a
    /// direct call, as the agent that asked, under the ask's id. Its
    /// outcome's kind, the result if it was done, and what it waits on if
    /// it was answered and not done (`waiting`).
    async fn run_stored(&self, ask: &Ask) -> (&'static str, Option<Value>, Option<Waits>) {
        let actor = Actor::Agent {
            agent: AgentId(ask.agent.clone()),
            run: RunId(ask.run),
        };
        let args = ask.args.clone().unwrap_or(Value::Null);
        let mut entry = Entry::new(who_of(&actor), Logged::Refused);
        entry.run = Some(ask.run);
        entry.owner = Some(ask.owner.clone());
        entry.feature = Some(ask.feature.clone());
        entry.action = Some(ask.action.clone());
        entry.args = summarize(&args);
        entry.call = Some(ask.id.clone());
        // The ask's entry in the run that asked, whatever that run's state.
        let mut rec = match self
            .run_of(
                &Owner(ask.owner.clone()),
                &AgentId(ask.agent.clone()),
                RunId(ask.run),
                true,
            )
            .await
        {
            Ok(run) => Some(Rec {
                run,
                feature: "",
                action: "",
                change: true,
                confirms: false,
                digest: None,
                ask: Some(ask.id.clone()),
                written: false,
                made: None,
            }),
            Err(_) => None,
        };
        let checked = async {
            let d = self.derive(&actor)?;
            // The agent's owner now must be the ask's: an ask never runs
            // under another owner.
            if d.owner.0 != ask.owner {
                return Err(stop_same(403, "the agent's owner changed"));
            }
            let (f, a) = self.find(&actor, &d, &ask.feature, &ask.action)?;
            let Does::Change(change) = &a.does else {
                return Err(stop_same(404, "no such action"));
            };
            check_args(a, &args)?;
            // The change's own check again: what the person said yes to
            // may have changed since they were asked (threat model F29).
            if let Some(check) = change.check {
                self.check(&actor, &d.owner, f, check, &args, rec.as_ref())
                    .await?;
            }
            Ok((d.owner, f, a, change.confirms))
        }
        .await;
        let (owner, f, a, confirms) = match checked {
            Ok(c) => c,
            Err(Stop::Audit { reason, .. }) => {
                entry.reason = Some(format!("approved {}, not run: {reason}", ask.id));
                let _ = self.audit.write(&entry).await;
                self.settle_stored(rec, "refused").await;
                return ("refused", None, None);
            }
            Err(Stop::Recorded(_)) => {
                self.settle_stored(rec, "refused").await;
                return ("refused", None, None);
            }
        };
        if let Some(r) = rec.as_mut() {
            r.feature = f.id;
            r.action = a.id;
            r.confirms = confirms;
        }
        let note = Some(format!("approved {}", ask.id));
        let ran = self
            .run(
                &actor,
                &owner,
                f,
                a,
                args,
                Some(ask.id.clone()),
                note,
                &mut entry,
                rec.as_mut(),
                // Always some: the stored call of the person's yes.
                Some(super::cx::Chosen(
                    ask.chosen.clone().unwrap_or_else(|| json!({})),
                )),
                None,
            )
            .await;
        let written = rec.as_ref().is_none_or(|r| r.written);
        let kind = match ran {
            Ok(mut o) => {
                // Its effects go to the run that asked if it is still in
                // progress; otherwise nobody is there.
                let waits = o.effects.iter().find_map(|e| match e {
                    Effect::NeedGrant => Some(Waits::Connect),
                    Effect::Confirm(id) => Some(Waits::Confirm(id.clone())),
                    _ => None,
                });
                if let Some(r) = &rec {
                    self.deliver(&r.run, r.feature, &mut o).await;
                }
                return match waits {
                    // Answered, not done: the person is asked first.
                    Some(w) => ("waiting", None, Some(w)),
                    None => ("done", Some(o.result), None),
                };
            }
            // It acted but couldn't be recorded: never reported as done.
            Err(_) if entry.outcome == Logged::Allowed => "unknown",
            // It ran, reaches outside, and its commit failed (specs/102
            // FR-004).
            Err(_)
                if entry
                    .reason
                    .as_deref()
                    .is_some_and(|r| r.contains(UNKNOWN_REASON)) =>
            {
                "unknown"
            }
            Err(_) if entry.outcome == Logged::Failed => "failed",
            Err(_) => "refused",
        };
        if !written {
            self.settle_stored(rec, kind).await;
        }
        (kind, None, None)
    }

    /// Repeats the call a service asked the person to confirm, as the
    /// agent that made it, through the same checks as a direct call, with
    /// the person's answer for its one tool call: `done`, `refused` or
    /// `failed`. No gate: sesh's own ask, if the action has one, was
    /// answered before the service was ever called.
    pub(in crate::core) async fn run_confirmed(
        &self,
        c: &super::confirm::Confirmation,
        confirmed: super::mcp_out::Confirmed,
    ) -> &'static str {
        let actor = Actor::Agent {
            agent: AgentId(c.agent.clone()),
            run: RunId(c.run),
        };
        let mut entry = Entry::new(who_of(&actor), Logged::Refused);
        entry.run = Some(c.run);
        entry.owner = Some(c.owner.clone());
        entry.feature = Some(c.feature.clone());
        entry.action = Some(c.action.clone());
        entry.args = summarize(&c.args);
        entry.call = Some(c.id.clone());
        let checked = (|| {
            let d = self.derive(&actor)?;
            if d.owner.0 != c.owner {
                return Err(stop_same(403, "the agent's owner changed"));
            }
            let (f, a) = self.find(&actor, &d, &c.feature, &c.action)?;
            check_args(a, &c.args)?;
            Ok((d.owner, f, a))
        })();
        let (owner, f, a) = match checked {
            Ok(x) => x,
            Err(Stop::Audit { reason, .. }) => {
                entry.reason = Some(format!("confirmed {}, not run: {reason}", c.id));
                let _ = self.audit.write(&entry).await;
                return "refused";
            }
            Err(Stop::Recorded(_)) => return "refused",
        };
        // Its entry in the run that called, whatever that run's state.
        let (change, confirms) = match &a.does {
            Does::Change(ch) if ch.counts => (true, ch.confirms),
            Does::Change(_) | Does::Read => (false, false),
        };
        let mut rec = self
            .run_of(&owner, &AgentId(c.agent.clone()), RunId(c.run), true)
            .await
            .ok()
            .map(|run| Rec {
                run,
                feature: f.id,
                action: a.id,
                change,
                confirms,
                digest: change.then(|| runs::digest(f.id, a.id, &c.args)),
                ask: None,
                written: false,
                made: None,
            });
        let ran = self
            .run(
                &actor,
                &owner,
                f,
                a,
                c.args.clone(),
                Some(c.id.clone()),
                Some(format!("confirmed {}", c.id)),
                &mut entry,
                rec.as_mut(),
                None,
                Some(confirmed),
            )
            .await;
        let kind = match ran {
            Ok(mut o) => {
                if let Some(r) = &rec {
                    self.deliver(&r.run, r.feature, &mut o).await;
                }
                return "done";
            }
            Err(_) if entry.outcome == Logged::Failed => "failed",
            Err(_) => "refused",
        };
        if let Some(r) = rec.as_mut()
            && !r.written
        {
            let _ = self.write_rec(r, kind, false, None).await;
        }
        kind
    }

    /// An ask's entry gets the outcome of a stored call that didn't run.
    async fn settle_stored(&self, rec: Option<Rec>, outcome: &'static str) {
        let Some(mut rec) = rec else { return };
        let _ = self.write_rec(&mut rec, outcome, false, None).await;
    }

    /// Writes a call's entry in a transaction of its own.
    /// Settles operation record `op`, if the call has one, in its own
    /// transaction. A record that can't be settled stays started, and
    /// the next start-up makes it unknown: never wrongly done.
    async fn settle_op(
        &self,
        owner: &Owner,
        op: Option<i64>,
        how: Settled,
        made: Option<&str>,
        told: bool,
    ) {
        let Some(id) = op else { return };
        let now = self.now();
        let made = made.map(str::to_string);
        let _ = self
            .in_tx(owner, |rows| {
                Box::pin(async move {
                    super::operations::settle(&rows, id, how, made.as_deref(), told, now).await
                })
            })
            .await;
    }

    async fn write_rec(
        &self,
        rec: &mut Rec,
        outcome: &str,
        confirms: bool,
        summary: Option<String>,
    ) -> Result<(), data::Error> {
        let mut conn = self.pool.conn().await?;
        let tx = conn.begin(Scope::owner(rec.run.owner.as_str())?).await?;
        rec.write(&tx.rows(), outcome, confirms, summary, self.now())
            .await?;
        tx.commit().await
    }

    /// The standing rule a person chose while answering, checked against
    /// the ask's offer; saved with the decision (`rule_in`).
    fn rule_from_answer(
        &self,
        ask: &Ask,
        s: Standing,
        effect: RuleEffect,
    ) -> Result<AnswerRule, Stop> {
        let Some(change) = self.change_of(&ask.feature, &ask.action) else {
            return Err(stop_same(400, "this action offers no standing rule"));
        };
        let args = ask.args.as_ref().unwrap_or(&Value::Null);
        if !change.rule_may(args) {
            return Err(stop_same(400, "this action offers no standing rule"));
        }
        let call = policy::scope_of(change.scope, args);
        let scope = policy::chosen_from_answer(change.scope, &call, &s.scope)
            .map_err(|why| stop_same(400, why))?;
        Ok(AnswerRule {
            agent: s.this_agent_only.then(|| ask.agent.clone()),
            action: format!("{}.{}", ask.feature, ask.action),
            scope,
            effect,
            expires_at: s.expires_at,
        })
    }

    pub(in crate::core) fn change_of(
        &self,
        feature: &str,
        action: &str,
    ) -> Option<&'static Change> {
        let f = self.registry.iter().find(|f| f.id == feature)?;
        let a = f.actions.iter().find(|a| a.id == action)?;
        match &a.does {
            Does::Change(c) => Some(c),
            Does::Read => None,
        }
    }

    /// Inserts a rule and writes its audit row, the row first to stand:
    /// if the row can't be written, the rule is rolled back.
    async fn save_rule(&self, owner: &Owner, new: &NewRule<'_>, row: Entry) -> Result<Rule, Stop> {
        let now = self.now();
        let mut conn = self.pool.conn().await.map_err(db)?;
        let tx = conn.begin(scope(owner)?).await.map_err(db)?;
        let rule = self.rule_in(&tx.rows(), owner, new, row, now).await?;
        tx.commit().await.map_err(db)?;
        Ok(rule)
    }

    /// Inserts a rule in a transaction of the caller's and writes its
    /// audit row; the caller commits only if both stood.
    async fn rule_in(
        &self,
        rows: &data::Rows<'_>,
        owner: &Owner,
        new: &NewRule<'_>,
        mut row: Entry,
        now: i64,
    ) -> Result<Rule, Stop> {
        let rule = policy::insert(rows, owner.as_str(), new, now)
            .await
            .map_err(|_| {
                stop(
                    503,
                    "standing rules unavailable; nothing was decided",
                    "rules unavailable",
                )
            })?;
        row.outcome = Logged::Allowed;
        row.args = rule.summary();
        row.reason = Some(format!(
            "rule {} (v{}) made: {}",
            rule.id,
            rule.version,
            rule.effect.as_str()
        ));
        if self.audit.write(&row).await.is_err() {
            return Err(Stop::Recorded(refused(
                503,
                "the audit log is unavailable; nothing was saved",
            )));
        }
        Ok(rule)
    }

    // -- Standing rules, by the person or the operator --------------------------

    /// A standing rule, made by the operator (or a person) for the owner
    /// the actor is for. Every value is checked; an agent can't make one.
    pub async fn make_rule(&self, who: &Authorised, req: RuleRequest) -> Result<Rule, Refused> {
        let mut entry = Entry::new(who_of(&who.0), Logged::Refused);
        entry.feature = Some("rules".into());
        entry.action = Some("make".into());
        let r = async {
            let (owner, made_by) = self.rule_maker(&who.0)?;
            entry.owner = Some(owner.0.clone());
            let (feature, action) = req
                .action
                .split_once('.')
                .ok_or_else(|| stop_same(400, "no such action"))?;
            let change = self
                .change_of(feature, action)
                .ok_or_else(|| stop_same(400, "no such change"))?;
            if !change.standing {
                return Err(stop_same(400, "this action offers no standing rule"));
            }
            let effect = RuleEffect::parse(&req.effect)
                .ok_or_else(|| stop_same(400, "the effect is allow or deny"))?;
            let scope = policy::chosen_by_operator(change.scope, &req.scope)
                .map_err(|why| stop_same(400, why))?;
            if let Some(a) = &req.agent
                && self.directory.agent(a).is_none_or(|a| a.owner != owner.0)
            {
                return Err(stop_same(400, "that agent is not this person's"));
            }
            let action = format!("{feature}.{action}");
            let new = NewRule {
                agent: req.agent.as_deref(),
                action: &action,
                scope: &scope,
                effect,
                expires_at: req.expires_at,
                made_by,
            };
            self.save_rule(&owner, &new, entry.clone()).await
        }
        .await;
        self.finish(r, entry).await
    }

    /// Revokes one of the owner's rules: a timestamp, never a change of
    /// what the rule says. `false` when the owner has no such rule.
    pub async fn revoke_rule(&self, who: &Authorised, id: &str) -> Result<bool, Refused> {
        let mut entry = Entry::new(who_of(&who.0), Logged::Refused);
        entry.feature = Some("rules".into());
        entry.action = Some("revoke".into());
        entry.args = summarize(&json!({ "id": id }));
        let r = async {
            let (owner, _) = self.rule_maker(&who.0)?;
            entry.owner = Some(owner.0.clone());
            let now = self.now();
            let mut conn = self.pool.conn().await.map_err(db)?;
            let tx = conn.begin(scope(&owner)?).await.map_err(db)?;
            let found = policy::revoke(&tx.rows(), id, now).await.map_err(db)?;
            let mut row = entry.clone();
            row.outcome = Logged::Allowed;
            row.reason = Some(
                if found {
                    "rule revoked"
                } else {
                    "no such rule"
                }
                .into(),
            );
            if self.audit.write(&row).await.is_err() {
                return Err(Stop::Recorded(refused(503, AUDIT_DOWN)));
            }
            tx.commit().await.map_err(db)?;
            Ok(found)
        }
        .await;
        self.finish(r, entry).await
    }

    /// The owner's rules, newest first; only active ones unless `all`.
    pub async fn rules(&self, who: &Authorised, all: bool) -> Result<Vec<Rule>, Refused> {
        let mut entry = Entry::new(who_of(&who.0), Logged::Refused);
        entry.feature = Some("rules".into());
        entry.action = Some("list".into());
        let r = async {
            let (owner, _) = self.rule_maker(&who.0)?;
            entry.owner = Some(owner.0.clone());
            let now = self.now();
            let mut conn = self.pool.conn().await.map_err(db)?;
            let tx = conn.begin(scope(&owner)?).await.map_err(db)?;
            let rules = policy::list(&tx.rows(), all, now).await.map_err(db)?;
            let mut row = entry.clone();
            row.outcome = Logged::Allowed;
            if self.audit.write(&row).await.is_err() {
                return Err(Stop::Recorded(refused(503, AUDIT_DOWN)));
            }
            Ok(rules)
        }
        .await;
        self.finish(r, entry).await
    }

    /// Who may handle standing rules: the person, or the operator. Never
    /// an agent, never the core.
    fn rule_maker(&self, actor: &Actor) -> Result<(Owner, MadeBy), Stop> {
        let made_by = match actor {
            Actor::Person { .. } => MadeBy::Person,
            Actor::Operator { .. } => MadeBy::Operator,
            Actor::Agent { .. } | Actor::Core { .. } => {
                return Err(stop_same(403, "standing rules are the person's"));
            }
        };
        let d = self.derive(actor)?;
        Ok((d.owner, made_by))
    }

    /// The install's own work for feature `f`, which is no person's: a
    /// `Cx` as the core for the install (owner `sesh`, which owns no rows),
    /// in a transaction rolled back afterwards; its outside services and
    /// its install credentials only.
    pub(in crate::core) async fn install_rotate(
        &self,
        f: &'static Feature,
        rotate: super::declare::Rotate,
        value: super::seams::secrets::SecretValue,
    ) -> Result<(), Refusal> {
        let owner = Owner(INSTALL.into());
        let actor = Actor::Core {
            owner: owner.clone(),
        };
        let mut conn = self.pool.conn().await?;
        let tx = conn.begin(Scope::owner(INSTALL)?).await?;
        let added = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let r = {
            let mut cx = Cx::new(self, f, &owner, &actor, tx.rows(), self.now(), added);
            rotate(&mut cx, value).await
        };
        let _ = tx.rollback().await;
        r
    }

    // -- Housekeeping -------------------------------------------------------

    /// Expires asks past their time and erases outcomes nobody collected.
    pub async fn sweep(&self) -> Result<(), data::Error> {
        let mut conn = self.pool.sweep().await?;
        let tx = conn.begin(Scope::all_owners()).await?;
        asks::sweep(&tx.rows(), self.now()).await?;
        super::confirm::sweep(&tx.rows(), self.now()).await?;
        tx.commit().await?;
        self.decided.notify_waiters();
        Ok(())
    }

    /// At start: an approved call cut off by a restart is recorded as done
    /// with an unknown outcome, and never started again.
    pub async fn recover(&self) -> Result<u64, data::Error> {
        let mut conn = self.pool.sweep().await?;
        let tx = conn.begin(Scope::all_owners()).await?;
        let n = asks::recover(&tx.rows(), self.now()).await?;
        // What was under way outside is unknown now (specs/105 FR-003).
        super::operations::recover(&tx.rows(), self.now()).await?;
        tx.commit().await?;
        // A change to a folder cut off: finished or failed by what the
        // folder holds (specs/108 R4).
        super::folders::recover(self).await?;
        Ok(n)
    }
}

/// A held call answers for an entry made elsewhere (the ask's own).
fn mark_written(rec: &mut Option<Rec>) {
    if let Some(r) = rec.as_mut() {
        r.written = true;
    }
}

/// A handler's failure, as the audit and the caller see it.
struct Failure {
    logged: Logged,
    reason: String,
    refused: Refused,
}

/// How a check's refusal's audit row begins: nobody was asked and
/// nothing ran.
pub(crate) const CHECKED: &str = "refused before anyone was asked: ";

/// A handler's or a check's refusal, as the caller and the audit log
/// have it.
/// The owner the install's own work runs as: no person's (the model
/// channel's self-checks say the same).
pub(in crate::core) const INSTALL: &str = sesh_core::INSTALL_OWNER;

fn failure(why: Refusal) -> Failure {
    match why {
        Refusal::Invalid(w) => Failure {
            logged: Logged::Refused,
            reason: w.text(),
            refused: refused(400, w.text()),
        },
        Refusal::NotFound => Failure {
            logged: Logged::Refused,
            reason: "not found".into(),
            refused: refused(404, "not found"),
        },
        Refusal::Conflict(w) => Failure {
            logged: Logged::Refused,
            reason: w.text(),
            refused: refused(409, w.text()),
        },
        Refusal::Data(e) => Failure {
            logged: Logged::Failed,
            reason: e.to_string(),
            refused: refused(500, "the database failed; nothing was changed"),
        },
        Refusal::Unavailable(w) => Failure {
            logged: Logged::Failed,
            reason: w.text(),
            refused: refused(503, w.text()),
        },
        Refusal::Outside(w) => Failure {
            logged: Logged::Refused,
            reason: w.text(),
            refused: refused(502, w.text()),
        },
        Refusal::NeedGrant => Failure {
            logged: Logged::Refused,
            reason: "no grant".into(),
            refused: refused(409, NOT_CONNECTED),
        },
        Refusal::Confirm(_) => Failure {
            logged: Logged::Refused,
            reason: "the service asks the person to confirm".into(),
            refused: refused(409, NOT_CONFIRMABLE),
        },
    }
}

/// A service asked the person to confirm a call that isn't an agent's
/// first try: there is no chat to ask them in, or they were asked already.
const NOT_CONFIRMABLE: &str = "The service asks the person to confirm this itself, which they do on a card in a chat with their agent; nothing was done.";
/// What an agent is told when a service asks the person to confirm.
const ASKED_TO_CONFIRM: &str = "The service asks your owner to confirm this themselves. They have been asked; nothing is done until they answer. Don't make the call again, don't try another way, and don't describe what they are shown.";

/// What anyone but an agent is told when a feature's grant is missing:
/// only the person can connect it, on the card their agent's call shows.
const NOT_CONNECTED: &str = "Not connected: only the person can connect this, on the card their agent's call shows or the page this command gives.";
/// What an agent is told in its place.
const ASKED_TO_CONNECT: &str = "This needs your owner to connect their account first. They have been asked. Make the call again once you are told they connected; don't describe what they are shown.";

/// Step 3's check of the arguments: against the schema derived from the
/// action's type, then deserialised into that type.
/// Whether `a` takes `args`, as the kernel checks an agent's call.
pub(in crate::core) fn takes_args(a: &Action, args: &Value) -> bool {
    check_args(a, args).is_ok()
}

fn check_args(a: &Action, args: &Value) -> Result<(), Stop> {
    let schema = a
        .run
        .input()
        .map_err(|_| stop_same(500, "the action's input is not one the gateway checks"))?;
    input::validate(&schema, args).map_err(|p| stop(400, p.to_string(), p.what))?;
    (a.run.take)(args).map_err(|p| stop(400, p.to_string(), p.what))
}
