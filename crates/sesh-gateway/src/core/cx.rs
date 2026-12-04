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
}

pub use super::channel::Model;
pub use super::credentials::Secrets;
pub use super::deferred::Later;
pub use super::files::Files;
pub use super::index::Index;
pub use super::outside::Http;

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
        Cx {
            owner,
            actor,
            rows,
            later: Later::new(rows, f, now, added.clone()),
            outside: Http::new(f),
            secrets: Secrets::new(k, f, owner),
            model: Model::new(k, f, owner),
            index: Index::new(k, f, rows, now, added.clone()),
            files: Files::new(k, f, owner, actor, rows, now, added),
        }
    }
}

/// What an action returns: the agent's result and the person's effects.
/// A handler fills `result` and `effects`; the core adds `told` and
/// `notices`, in its own words, when it delivers them to an agent's run.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub result: Value,
    pub effects: Vec<Effect>,
    /// What the core did with the effects: shown, asked, dropped.
    pub told: Vec<Words>,
    /// News since the agent's last result: an ask's outcome, a session
    /// the person took over and gave back. Never what the person did.
    pub notices: Vec<Words>,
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
            told: Vec::new(),
            notices: Vec::new(),
        }
    }
}

/// Why an action did not run, in the core's or the feature's fixed words.
#[derive(Debug)]
pub enum Refusal {
    /// The arguments don't say something the action can do.
    Invalid(Words),
    /// The thing named isn't this owner's, or isn't there.
    NotFound,
    /// The database failed; its message is never kept (`data::Error`).
    Data(data::Error),
    /// A service the core owns (the secret store, the model channel) is
    /// unavailable: nothing was done.
    Unavailable(Words),
    /// An outside service refused, failed or answered too much: nothing of
    /// its reply is used (L-UNT-042).
    Outside(Words),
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
}

/// A small card under the reply, of the calling feature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteRef {
    pub note: &'static str,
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
    Note(NoteRef),
    Attach(FileRef),
    Notify(Notice),
    OpenSession(SessionRef),
    // Asking: the work waits. An approval's ask is the kernel's own, at
    // the gate; a handler never returns one.
    NeedCredential(Host),
    Ask(AskRef),
}

/// An ask the kernel made at the gate: its id only. Its secret went to
/// the approval channel and is nowhere else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskRef {
    pub id: String,
}
