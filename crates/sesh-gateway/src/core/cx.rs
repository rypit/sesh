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

use super::data::{self, Rows};
use super::declare::{Feature, Words};
use super::kernel::Kernel;
use serde_json::Value;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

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
    pub(in crate::core) confirmed: Option<super::mcp_out::Confirmed>,
    feature: &'static Feature,
    k: &'a Kernel,
    added: Arc<AtomicBool>,
}

/// What the person chose on an ask's card (contract §3): the core checked
/// each value against the prompt's choices when they answered.
#[derive(Clone, Debug, PartialEq)]
pub struct Chosen(pub(in crate::core) Value);

impl Cx<'_> {
    /// This call is the stored call of the person's yes to an ask.
    pub fn on_yes(&self) -> bool {
        self.chosen.is_some()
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
    /// A chat's, a schedule's or a job's (an answer's run has its first
    /// run's kind).
    pub kind: super::runs::SourceKind,
    /// Whether the person started it with a message: a chat's run, not an
    /// answer's run that follows one.
    pub by_chat: bool,
    /// The stored chat it is in or posts to, if it has one: a chat's own,
    /// or the one a background run's result goes to.
    pub chat: Option<String>,
    /// That chat's topic: the folder `topics/<slug>/` its Open WebUI
    /// name makes (specs/108 US8). None for a chat not yet named and for
    /// a run with no chat.
    pub topic: Option<String>,
    /// What a feature keeps under where the call is made: `chat:<id>` in
    /// a stored chat, `job:<id>` in every run of one job (specs/093
    /// FR-067), `run:<id>` in any other run.
    pub under: String,
    /// The job whose run it is, if it is one's.
    job: Option<String>,
}

impl RunOf {
    /// The job whose run it is, if it is one's.
    pub(in crate::core) fn job(&self) -> Option<&str> {
        self.job.as_deref()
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

impl Section<'_> {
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
pub(in crate::core) fn not_holding(rows: &Rows<'_>, what: &str) {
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
    /// handle bound to `owner` and narrowed to `f`'s declaration.
    pub(in crate::core) fn new(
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
            settings: Section {
                declared: f.settings,
                set: k.settings.features.get(f.id),
            },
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
            files: Files::new(k, f, owner, actor, rows, now, added.clone()),
            chosen: None,
            confirmed: None,
            feature: f,
            k,
            added,
        }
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

    /// The person's folder: the top folders the feature declares, of this
    /// owner, in this transaction (specs/108, ADR 0104).
    pub fn folder(&self) -> super::folders::Folder<'_> {
        super::folders::Folder::new(
            self.k,
            self.feature,
            self.owner,
            self.actor,
            self.run.as_ref(),
            self.rows,
            self.now,
            self.added.clone(),
        )
    }

    /// The kernel, for the core's own handles that build on a `Cx`.
    pub(in crate::core) fn kernel(&self) -> &'a Kernel {
        self.k
    }

    /// The feature this `Cx` is for.
    pub(in crate::core) fn feature(&self) -> &'static Feature {
        self.feature
    }

    /// This `Cx`, in `run`.
    pub(in crate::core) fn in_run(mut self, run: &super::runs::Run) -> Self {
        let chat = run.chat.clone().filter(|c| !c.is_empty());
        let job = (run.source_kind == super::runs::SourceKind::Job && !run.source.is_empty())
            .then(|| run.source.clone());
        let under = match (&run.source_kind, &chat, &job) {
            (super::runs::SourceKind::Chat, Some(chat), _) => format!("chat:{chat}"),
            (_, _, Some(job)) => format!("job:{job}"),
            _ => format!("run:{}", run.id.0),
        };
        self.run = Some(RunOf {
            id: run.id,
            kind: run.source_kind,
            by_chat: run.is_chat(),
            topic: chat.as_ref().and(run.topic.clone()),
            chat,
            under,
            job,
        });
        if self.agent.is_none() {
            self.agent = self.k.agent_of(self.owner, &run.agent.0);
        }
        self
    }

    /// This `Cx`, for agent `id` (a card put up for it).
    pub(in crate::core) fn for_agent(mut self, id: Option<&str>) -> Self {
        if let Some(id) = id {
            self.agent = self.k.agent_of(self.owner, id);
        }
        self
    }

    /// The household's time zone (`[gateway] time_zone`), UTC if unset or
    /// unknown: where a time of day is read.
    pub fn time_zone(&self) -> jiff::tz::TimeZone {
        self.k
            .settings
            .zone
            .as_deref()
            .and_then(|z| jiff::tz::TimeZone::get(z).ok())
            .unwrap_or(jiff::tz::TimeZone::UTC)
    }

    /// The name the person knows their agent `id` by; `None` if it is not
    /// one of this owner's agents (any more).
    pub fn agent_shown(&self, id: &str) -> Option<String> {
        self.k.agent_of(self.owner, id).map(|a| a.shown)
    }
}

impl Kernel {
    /// Agent `id`, if it is `owner`'s.
    pub(in crate::core) fn agent_of(&self, owner: &Owner, id: &str) -> Option<AgentOf> {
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
pub use crate::core::cards::model::words::Host;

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
    use crate::core::declare::Setting;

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
