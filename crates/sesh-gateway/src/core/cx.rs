//! What a handler holds and what it returns (specs/037 contract §4, §7).
//!
//! Phase 1 holds only the owner, the actor and the rows; the other
//! handles in contract §4 (settings, outside, secrets, model, index,
//! files, effects, later) arrive with the phases that build them. The
//! payloads of [`Effect`] are placeholders until `core/effects` (T011).

use super::data::{self, Rows};
use super::declare::Words;
use serde_json::Value;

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

/// A run's id (contract §6). Placeholder until `core/runs` (T010).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RunId(pub i64);

/// A grant that opened a card or a page. Placeholder until `core/cards`
/// (T013); it never holds the grant's secret part.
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
}

/// What an action returns: the agent's result and the person's effects.
#[derive(Debug)]
pub struct Outcome {
    pub result: Value,
    pub effects: Vec<Effect>,
}

impl Outcome {
    /// A result with no effects.
    pub fn result(result: Value) -> Outcome {
        Outcome {
            result,
            effects: Vec::new(),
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
}

impl From<data::Error> for Refusal {
    fn from(e: data::Error) -> Self {
        Refusal::Data(e)
    }
}

/// A card of the calling feature, for this owner. Placeholder (T011, T013).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardRef {
    pub card: &'static str,
}

/// A small card under the reply. Placeholder (T011).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteRef {
    pub note: &'static str,
}

/// A file reference's id (contract §9). Placeholder (T015).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRef(pub String);

/// A notification in the core's words. Placeholder (T011).
#[derive(Clone, Debug)]
pub struct Notice {
    pub words: Words,
}

/// A session a feature opened (the browser's). Placeholder (T023).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionRef(pub String);

/// A validated host name, as a card shows it.
pub use crate::pages::card::words::Host;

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
