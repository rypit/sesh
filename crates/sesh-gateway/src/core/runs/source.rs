//! What a feature declares for the scheduler (specs/037 contract §6;
//! specs/113, ADR 0108): a source of runs no message starts, and how
//! those runs stand. The core asks each feature that declares a source,
//! once per owner, what is due, starts the runs, and tells the source how
//! each ended. A run's kind is the feature that started it: the core
//! knows no other, and does for its runs what [`Runs`] declares.

use super::End;
use crate::core::cx::{AgentId, Cx, Refusal, RunId};
use crate::core::declare::Words;
use futures_util::future::BoxFuture;

/// What a feature declares of the runs it starts
/// (`specs/113-features-group/contracts/runs.md`).
pub struct Runs {
    /// What is due, and what each run's end means.
    pub source: &'static dyn RunSource,
    /// On an ask's card, which of its things asked, before the name
    /// [`RunSource::named`] gives: "Your schedule".
    pub called: Words,
    /// The identity block's line for one of its runs; `None`: the
    /// scheduler's own (`sesh_core::identity::AWAY`).
    pub turn: Option<&'static str>,
    /// Every run for one of its ids is a sitting of the same piece of
    /// work: a change an earlier sitting made is answered as already
    /// made, one status covers them all, an answer's follow-up carries
    /// no record of the run before, what features keep "under" a run is
    /// shared by them (`<feature>:<id>`), and none is offered the
    /// hand-over. `None`: each run stands alone.
    pub sittings: Option<Sittings>,
    /// An answer's follow-up run is dropped once a later run for the
    /// same id has started (ADR 0043 d19's guard).
    pub latest_only: bool,
}

/// What a feature whose runs are sittings of one piece of work may
/// further declare of them, each on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sittings {
    /// A script's own time and calls in a sitting; its calls then take
    /// no place among the sitting's (specs/100 FR-008, specs/102
    /// FR-001). `None`: a script's usual budget, its calls counted.
    pub script: Option<Script>,
    /// The source is asked before each call of a sitting whether the
    /// step it is at may make it ([`RunSource::allows`]; specs/093
    /// FR-059).
    pub steps: bool,
    /// A change declared `InStep::Listed` is listed where it would ask,
    /// and the sitting's list is put to the person as one ask when the
    /// run ends (specs/100, ADR 0098).
    pub lists: bool,
}

/// A script's budget in a sitting, as two of the feature's own settings
/// (`Offers::settings`): the operator sets them within their bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Script {
    /// The setting that holds its deadline, in seconds.
    pub secs: &'static str,
    /// The setting that holds the calls one execution may make.
    pub calls: &'static str,
}

/// One run a source wants started.
#[derive(Clone, Debug)]
pub struct Due {
    /// The source's own id for what the run is about (a schedule's, a
    /// job's): at most 128 characters of letters, digits and `_.:-`.
    pub id: String,
    /// The agent that does it; the core checks it is the owner's and
    /// still granted the feature before anything starts.
    pub agent: AgentId,
    /// The source's fixed words for the agent, before the request.
    pub words: Words,
    /// The stored request (the person's approved text, a job's errand):
    /// handed to the agent as untrusted content, never read by the core.
    pub request: String,
    /// The chat the result goes to, if the source keeps one; the core
    /// posts there only if Open WebUI says it is the owner's.
    pub chat: Option<String>,
    /// A run with no model: the core makes this one call as the agent's
    /// own, through the gate and the kernel, and ends the run (a job's
    /// wait that looks, specs/093 FR-025). `None` for any other run.
    pub look: Option<Look>,
}

/// The one call of a run with no model.
#[derive(Clone, Debug)]
pub struct Look {
    /// The tool's name.
    pub tool: String,
    pub args: serde_json::Value,
}

/// Why a run ended without the agent's reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Its agent is gone, is another person's now, or lost the feature;
    /// the runtime was not called.
    AgentGone,
    /// A gateway restart cut it off; it is never run again.
    Interrupted,
    /// The runtime failed or could not be reached.
    Runtime,
    /// The audit log could not record its start; nothing ran.
    Audit,
}

impl Why {
    pub fn as_str(self) -> &'static str {
        match self {
            Why::AgentGone => "agent gone",
            Why::Interrupted => "interrupted",
            Why::Runtime => "runtime failed",
            Why::Audit => "audit log unavailable",
        }
    }

    pub fn parse(s: &str) -> Option<Why> {
        [Why::AgentGone, Why::Interrupted, Why::Runtime, Why::Audit]
            .into_iter()
            .find(|w| w.as_str() == s)
    }
}

/// How a run of a source ended, as the source is told.
#[derive(Clone, Debug)]
pub struct Ended {
    pub run: RunId,
    pub id: String,
    pub end: End,
    pub why: Option<Why>,
    /// The record's headline: what the run changed (`runs::Status`).
    pub changed: bool,
    /// The agent's reply, its links checked: untrusted content. A job
    /// keeps it as its step's note (specs/093 FR-020).
    pub reply: String,
}

/// A source's own line over a run's result.
#[derive(Clone, Debug)]
pub struct Own {
    /// The source's fixed words: the first line of what is posted.
    pub line: Words,
    /// What is posted under it in place of the agent's reply (text the
    /// source kept from earlier replies, their links already checked);
    /// `None` posts the reply.
    pub body: Option<String>,
    /// A card of the source's feature, first among what rides on it.
    pub card: Option<crate::core::cx::CardRef>,
}

/// How an action stands in a run held to its step (specs/093 FR-059,
/// FR-066).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    /// A read.
    Read,
    /// A change made only in the step that names its tool.
    Bound,
    /// A change that only reads.
    Reads,
    /// A note of sesh's own.
    Note,
}

impl Stands {
    pub fn of(a: &crate::core::declare::Action) -> Stands {
        use crate::core::declare::{Does, InStep};
        match &a.does {
            Does::Read => Stands::Read,
            Does::Change(c) => match c.in_step {
                InStep::Bound | InStep::Listed(_) => Stands::Bound,
                InStep::Reads => Stands::Reads,
                InStep::Note => Stands::Note,
            },
        }
    }
}

/// A call an agent makes in a sitting, as its source is asked about it
/// ([`RunSource::allows`]).
#[derive(Clone, Debug)]
pub struct Called {
    /// The tool's name.
    pub tool: String,
    /// The feature it is an action of.
    pub feature: &'static str,
    pub stands: Stands,
}

/// Whether the core posts a run's result into the owner's chat.
#[derive(Clone, Debug)]
pub enum Posting {
    /// Post the status line, the reply and the run's effects.
    Post,
    /// As `Post`, with this card of the source's feature first among
    /// them (a schedule's card about that schedule).
    PostWith(crate::core::cx::CardRef),
    /// As `PostWith`, and its notification rings through the person's
    /// quiet hours: they chose so for what it is about (a schedule they
    /// let notify them then). The results switch and the daily limit
    /// still apply.
    PostRinging(crate::core::cx::CardRef),
    /// Post the source's own line, then the record's status line, then
    /// the reply or the source's text (a job's result, specs/093 FR-027).
    Own(Own),
    /// Post nothing; the run's effects are dropped (d20).
    Nothing,
}

/// A feature's source of runs. Each method is called with a `Cx` as
/// `Actor::Core`, in a transaction bound to one owner.
pub trait RunSource: Sync {
    /// What is due for this owner at `now`: read only; the core starts
    /// what it can and tells the source through [`RunSource::ended`].
    fn due<'a>(&'a self, cx: &'a mut Cx<'_>, now: i64) -> BoxFuture<'a, Result<Vec<Due>, Refusal>>;

    /// What a follow-up run of `id` is to do (an answer's run, d19): the
    /// same request again, or `None` when nothing is to resume (a job
    /// that was cancelled meanwhile).
    fn resume<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        id: String,
    ) -> BoxFuture<'a, Result<Option<Due>, Refusal>>;

    /// The name the person knows `id` by (a schedule's name, a job's
    /// title), for an ask's card when one of its runs asked (specs/091):
    /// outside text, never read by the core; `None` once it is gone.
    fn named<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        id: String,
    ) -> BoxFuture<'a, Result<Option<String>, Refusal>>;

    /// A run of `id` ended: the source moves on, and says whether the
    /// result is posted.
    fn ended<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        ended: Ended,
    ) -> BoxFuture<'a, Result<Posting, Refusal>>;

    /// Whether the step `id` is at may make `call`, asked before every
    /// call an agent makes in one of its sittings, for a source that
    /// declares `Sittings::steps`: `None` lets it through to the
    /// kernel's own checks, words refuse it (specs/093 FR-059). Nothing
    /// it writes is kept.
    fn allows<'a>(
        &'a self,
        _cx: &'a mut Cx<'_>,
        _id: String,
        _call: Called,
    ) -> BoxFuture<'a, Result<Option<Words>, Refusal>> {
        Box::pin(async { Ok(None) })
    }

    /// Which tools a run of `id` is offered where it stands (specs/104
    /// FR-005): asked before each of its runs. Nothing it writes is kept.
    fn tools<'a>(
        &'a self,
        _cx: &'a mut Cx<'_>,
        _id: String,
    ) -> BoxFuture<'a, Result<Tools, Refusal>> {
        Box::pin(async { Ok(Tools::All) })
    }
}

/// The tools a run is offered (specs/104 FR-005). The core works out the
/// names from the agent's own tools; the runtime offers only those. What
/// the source's [`RunSource::allows`] refuses stays refused whatever the
/// list says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tools {
    /// Every tool, as in a chat.
    All,
    /// None: the run only replies.
    None,
    /// The agent's reads, its notes and `execute` if granted, none of the
    /// source's own feature's, and this one change if named.
    Reads(Option<String>),
}
