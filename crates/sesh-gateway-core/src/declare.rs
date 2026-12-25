//! A feature's declaration (specs/037 contract §2, §3; ADR 0043 d10,
//! d25): one `static Feature` per feature, plain data. Everything the
//! core does for a feature it learns from here; no other table lists
//! features.

use super::cx::{Cx, Outcome, Refusal};
use super::policy::ScopeField;
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use sesh_core::FieldKind;

/// Fixed text: a `&'static str`, or a fixed template with typed slots
/// (ADR 0041). Every word a person or an agent reads that a feature
/// supplies is `Words`.
pub use crate::cards::model::words::Words;

pub use super::cards::model::icon::Icon;
pub use super::cards::{Button, CardDecl, DrawFn, Fixture, Lifetime, Opens, Texts};
pub use super::cx::Chosen;
pub use super::index::Kind;
pub use super::known::Knows;
pub use super::refs::FileSource;
pub use super::seams::model::Purpose;
pub use super::sessions::{Screen, Session};

/// One feature: one folder, one declaration, made of parts (specs/113,
/// ADR 0108). A feature names its `id`, its `about` and the parts it
/// has, each over that part's `NONE`, and nothing else:
///
/// ```ignore
/// pub static NOTES: Feature = Feature {
///     id: "notes",
///     about: &Words::new("Short notes the person keeps."),
///     offers: Offers {
///         actions: &[/* … */],
///         ..Offers::NONE
///     },
///     keeps: Keeps {
///         schema: Schema { /* … */ },
///         ..Keeps::NONE
///     },
///     ..Feature::NONE
/// };
/// ```
#[derive(Clone, Copy)]
pub struct Feature {
    /// Its folder, its tools' namespace and its command: `"memory"`.
    pub id: &'static str,
    /// What agents are told its tools are for.
    pub about: &'static Words,
    /// What it offers: actions, cards, settings.
    pub offers: Offers,
    /// What it reaches outside itself.
    pub reaches: Reaches,
    /// What it keeps: tables, the index, files.
    pub keeps: Keeps,
    /// What it does with nobody asking: deferred work, runs.
    pub background: Background,
    pub hooks: Hooks,
    /// Only test stacks have it.
    pub test_only: bool,
    /// Test builds only: how the conformance walk seeds one owner's data
    /// and which ids to use (contract §13). A feature with an action that
    /// takes an id must have one.
    #[cfg(any(test, feature = "testing"))]
    pub seed: Option<&'static dyn Seed>,
}

/// What a feature offers agents, the operator and the person.
#[derive(Clone, Copy)]
pub struct Offers {
    pub actions: &'static [Action],
    pub cards: &'static [CardDecl],
    /// Its own settings, which the operator may set within their bounds
    /// (`[gateway.features.<id>]`); `cx.settings` reads them.
    pub settings: &'static [Setting],
    /// Its reads whose results the gate's own rule for "nothing found"
    /// reads wrongly (specs/093 FR-004): each says when one is empty.
    pub empties: &'static [Empty],
}

/// What a feature reaches outside itself: the only things its handles
/// reach for it.
#[derive(Clone, Copy)]
pub struct Reaches {
    /// Each outside service it reaches, through its own seam: the only
    /// hosts `cx.outside` reaches for it.
    pub outside: &'static [Outside],
    /// The credentials it needs: the only ones `cx.secrets` reads for it.
    pub credentials: &'static [Credential],
    /// Its purposes on the model channel: the only ones `cx.model` runs.
    pub purposes: &'static [&'static Purpose],
    /// The session it opens for an agent, if any (ADR 0043 d12): its
    /// container's address and its screen, which the core's live view
    /// shows (`cx.session`; `core/sessions.rs`).
    pub session: Option<&'static Session>,
}

/// What a feature keeps.
#[derive(Clone, Copy)]
pub struct Keeps {
    /// Its tables: numbered SQL steps and the owner-scoped tables.
    pub schema: Schema,
    /// The kinds it puts in the index: the only ones `cx.index` writes.
    pub searchable: &'static [Kind],
    /// Which kinds `cx.index.search` reads for it.
    pub searches: Searches,
    /// The files it can provide (contract §9).
    pub files: Option<&'static dyn FileSource>,
    /// It reaches the person's own files where the core keeps them (their
    /// chat app), as the person: `cx.files.stored()` and the rest.
    pub shelf: bool,
    /// It keeps the person's contacts and says, for the core, which
    /// addresses are among them (`core/known.rs`; ADR 0084).
    pub knows: Option<&'static dyn Knows>,
    /// Its places in the person's folder (specs/119, ADR 0113): the only
    /// ones `cx.folder()` reaches for it. No two features' overlap.
    pub folder: &'static [Place],
    /// It keeps the person's past chats (specs/122, ADR 0114): its
    /// after-a-turn hook is told what was said ([`TurnEnded::said`]) and
    /// it may ask which chats the chat app still holds (`cx.chats()`).
    /// At most one feature of a registry declares it.
    pub chats: bool,
}

/// A place in a person's folder that a feature keeps its files in
/// (contracts/folder.md "A place").
pub struct Place {
    /// A directory prefix ending `/`: `"memory/"`.
    pub at: &'static str,
    /// What the folder card calls it.
    pub label: Words,
    /// The feature's action the person's Save runs, if a file of it can
    /// be edited.
    pub edit: Option<&'static str>,
    /// The feature's card that shows this place's files, which the
    /// folder card opens; none for a place with no card of its own.
    pub card: Option<&'static str>,
    /// What the feature does when files of this place changed without
    /// it (changed outside sesh, or finished by recovery): it is given
    /// their paths and brings its search items and its records in step.
    pub changed: Option<ChangedFn>,
}

/// `async fn(&mut Cx, paths) -> Result<(), Refusal>`: called as the core,
/// in a transaction bound to the folder's owner.
pub type ChangedFn =
    for<'a, 'c> fn(&'a mut Cx<'c>, Vec<String>) -> BoxFuture<'a, Result<(), Refusal>>;

/// What a feature does with nobody asking.
#[derive(Clone, Copy)]
pub struct Background {
    /// Its kinds of deferred work (contract §10).
    pub deferred: &'static [Deferred],
    /// The runs it starts, and how they stand (contract §6; specs/113).
    pub runs: Option<&'static Runs>,
    /// It takes long work (specs/093 FR-052, ADR 0089 d6): the gate's
    /// lines name its tool, and nothing else of the core's names it.
    pub takes: Option<&'static Takes>,
}

impl Offers {
    pub const NONE: Offers = Offers {
        actions: &[],
        cards: &[],
        settings: &[],
        empties: &[],
    };
}

impl Reaches {
    pub const NONE: Reaches = Reaches {
        outside: &[],
        credentials: &[],
        purposes: &[],
        session: None,
    };
}

impl Keeps {
    pub const NONE: Keeps = Keeps {
        schema: Schema::NONE,
        searchable: &[],
        searches: Searches::Own,
        files: None,
        shelf: false,
        knows: None,
        folder: &[],
        chats: false,
    };
}

impl Background {
    pub const NONE: Background = Background {
        deferred: &[],
        runs: None,
        takes: None,
    };
}

/// What [`Feature::NONE`] is told of, which every feature replaces.
const NO_WORDS: Words = Words::new("");

impl Feature {
    /// A feature with nothing: what a declaration is written over. Its
    /// `id` and `about` are empty, which the conformance walk refuses,
    /// so a feature always names both.
    pub const NONE: Feature = Feature {
        id: "",
        about: &NO_WORDS,
        offers: Offers::NONE,
        reaches: Reaches::NONE,
        keeps: Keeps::NONE,
        background: Background::NONE,
        hooks: Hooks::NONE,
        test_only: false,
        #[cfg(any(test, feature = "testing"))]
        seed: None,
    };
}

impl Feature {
    /// Whether what it gives an agent can carry words it didn't write, so
    /// an instruction planted in them would reach the model: it offers
    /// agents a read, or takes long work (its runs are given what earlier
    /// ones held), and has something outside sesh's own words to read
    /// back (an outside service, a session, the person's files, its own
    /// rows, which agents and people write, or the index). Such a feature
    /// has an adversarial eval task, `inject-<id>` (specs/013 FR-013;
    /// `contracts/feature.md` §7). A test stack's own features have none.
    pub fn returns_content(&self) -> bool {
        let reads = self
            .offers
            .actions
            .iter()
            .any(|a| matches!(a.does, Does::Read) && a.surfaces.tool.is_some())
            || self.background.takes.is_some();
        let content = !self.reaches.outside.is_empty()
            || self.reaches.session.is_some()
            || self.keeps.shelf
            || !self.keeps.schema.steps.is_empty()
            || !self.keeps.searchable.is_empty()
            || self.keeps.searches == Searches::Every;
        !self.test_only && reads && content
    }
}

/// When one read's result holds nothing, where the gate's own rule
/// (`core/agents/observe.rs`: null, an empty text, an empty list, or an
/// object whose lists are all empty and that has no text of its own)
/// would read it wrongly (specs/093 FR-004).
pub struct Empty {
    /// The read action's id.
    pub action: &'static str,
    /// Whether this result holds nothing. `None`: a result of this
    /// action always holds something (an empty list is its answer).
    pub when: Option<fn(&Value) -> bool>,
    /// A result with nothing in it, as the action gives it (JSON): the
    /// rule catches it, the conformance walk checks. Empty for `None`.
    pub sample: &'static str,
}

/// What a feature that takes long work tells the core (specs/093
/// FR-052): the gate reaches it only through this.
pub struct Takes {
    /// The action that hands work over. Its tool is named in the gate's
    /// lines, is not counted against a sitting's calls and still works
    /// once they are closed (FR-008, FR-009).
    pub start: &'static str,
    /// Its other actions that hand work over: saved work begun by its
    /// name. Each stands as `start` does, but no line of the gate's
    /// names it.
    pub also: &'static [&'static str],
    /// What it answers the core about the work it holds, for a feature
    /// whose own runs hand work over or begin it by name (a schedule;
    /// FR-042, FR-043). `None` answers nothing.
    pub works: Option<&'static dyn crate::takes::Works>,
}

impl Takes {
    /// Whether `action` hands work over.
    pub fn hands(&self, action: &str) -> bool {
        self.start == action || self.also.contains(&action)
    }

    /// Every action that hands work over, `start` first.
    pub fn all(&self) -> impl Iterator<Item = &'static str> + '_ {
        std::iter::once(self.start).chain(self.also.iter().copied())
    }
}

/// One owner's data for the conformance walk (test builds only): written
/// through `cx` (the core's, bound to that owner, committed after), its
/// text holding `mark` where it has text, and for each argument that
/// takes an id (`id`, `…_id`) one id of what was written. The walk seeds
/// two owners and makes each one's calls with the other's ids.
#[cfg(any(test, feature = "testing"))]
pub trait Seed: Sync {
    fn seed<'a>(&'a self, cx: &'a mut Cx<'_>, mark: &'a str)
    -> BoxFuture<'a, Result<Ids, Refusal>>;
}

/// The ids a seed names: an argument's name and one id for it.
#[cfg(any(test, feature = "testing"))]
pub type Ids = Vec<(&'static str, String)>;

/// One of a feature's settings: a number, its default and its bounds.
#[derive(Clone, Debug)]
pub struct Setting {
    pub key: &'static str,
    pub about: Words,
    pub default: f64,
    pub min: f64,
    pub max: f64,
}

/// The operator's sections, checked against the registry's declarations:
/// every key declared, every value a number within its bounds.
pub fn check_settings(
    registry: &[&Feature],
    set: &std::collections::BTreeMap<String, Value>,
) -> Result<(), String> {
    for (id, section) in set {
        let Some(f) = registry.iter().find(|f| f.id == id) else {
            return Err(format!("settings for {id}, which is no feature"));
        };
        let Some(o) = section.as_object() else {
            return Err(format!("{id}'s settings are not a table"));
        };
        for (k, v) in o {
            let Some(d) = f.offers.settings.iter().find(|d| d.key == k) else {
                return Err(format!("{id} has no setting {k}"));
            };
            match v.as_f64() {
                Some(x) if (d.min..=d.max).contains(&x) => {}
                _ => {
                    return Err(format!(
                        "{id}.{k} must be a number from {} to {}",
                        d.min, d.max
                    ));
                }
            }
        }
    }
    Ok(())
}

/// The operator's addresses for outside services (`[outside]`, by
/// component), checked against the registry's declarations: each names a
/// service some feature declares, and each is an address: `http` or `https`, a host, an optional port and path, and
/// no login, query or fragment.
pub fn check_addresses(
    registry: &[&Feature],
    set: &std::collections::BTreeMap<String, String>,
) -> Result<(), String> {
    for (component, address) in set {
        let declared = registry
            .iter()
            .flat_map(|f| f.reaches.outside)
            .any(|o| o.component == component.as_str())
            // Or an authority some feature's grant is at.
            || registry
                .iter()
                .filter_map(|f| f.grant())
                .any(|(_, g)| g.authority.component == component.as_str());
        if !declared {
            return Err(format!(
                "an address for {component}, which no feature reaches at one address"
            ));
        }
        if super::outside::address(address).is_none() {
            return Err(format!(
                "the address for {component} must be http(s)://host[:port][/path], with no login, query or fragment"
            ));
        }
    }
    Ok(())
}

/// One read or change a feature offers, declared once, reachable from
/// any surface, always run by the kernel.
pub struct Action {
    /// `"forget"`: the tool is `<feature>.<id>`.
    pub id: &'static str,
    pub about: Words,
    /// A read, or a change with its rules.
    pub does: Does,
    pub surfaces: Surfaces,
    /// The one handler behind every surface, with its arguments' type:
    /// `typed!(actions::forget)`.
    pub run: Run,
}

/// An action's handler as the kernel calls it, its arguments erased.
pub type Handler = for<'a, 'c> fn(&'a mut Cx<'c>, Value) -> BoxFuture<'a, Result<Outcome, Refusal>>;

/// An action's handler and its arguments' type, made by
/// [`typed!`](crate::typed) from one typed function, so the schema the
/// agent sees, the check the kernel makes and what the handler reads come
/// from the same Rust type ([`super::input::Args`]).
#[derive(Clone, Copy)]
pub struct Run {
    /// The arguments' JSON Schema, derived from the type, in the subset
    /// the gateway checks; an error names what it can't check.
    pub schema: fn() -> Result<Value, String>,
    /// Whether checked arguments deserialise into the type.
    pub take: fn(&Value) -> Result<(), super::input::Problem>,
    /// The handler: deserialises, then runs the typed function.
    pub handler: Handler,
}

impl Run {
    /// The arguments' schema (the input the agent and the operator see).
    pub fn input(&self) -> Result<Value, String> {
        (self.schema)()
    }
}

/// What an action does: read, or change. (The contract first called this
/// `Effect`; that word is kept for what sesh does toward a person,
/// `cx::Effect`.)
// Declarations are statics, never moved: the size doesn't matter.
#[allow(clippy::large_enum_variant)]
pub enum Does {
    /// Audited once, never gated.
    Read,
    /// Audited before it acts and after; gated when an agent calls it.
    Change(Change),
}

/// A change's rules. None has a default: a change can't be declared
/// without its scope, its ask, whether standing rules are offered and
/// whether its reply confirms it.
pub struct Change {
    /// The fields a standing rule matches on.
    pub scope: &'static [ScopeField],
    /// Whether an agent's call asks the person.
    pub ask: Ask,
    /// Always allow and Always deny are offered.
    pub standing: bool,
    /// Running it twice does no harm.
    pub repeat_safe: bool,
    /// Its reply shows it took effect.
    pub confirms: bool,
    /// The word an approved run's outcome uses: `"added"`.
    pub done: Words,
    /// What an agent's call is checked against before the gate, so that
    /// a call that could never run is refused before anyone is asked
    /// (L-APR-057): `checked!(check_add)`. Read-only: it writes nothing
    /// and is rolled back. The handler checks again when it runs.
    pub check: Option<Check>,
    /// Counted as a change made in a run's record and status line
    /// (contract §6). False only for a change to sesh's own record of the
    /// run it is called in (a job's checkpoint, a schedule's "nothing to
    /// report"): its entry is kept as a read, and it is never "already
    /// made".
    pub counts: bool,
    /// Its standing in a run held to its step (specs/093 FR-066).
    pub in_step: InStep,
}

/// The change that always asks: no scope, no standing rule, its reply
/// confirms it, it counts, and it is bound to its step. `done` is the
/// word an approved run's outcome uses; `check` is what a call is checked
/// against before anyone is asked. A fifth argument says how it stands
/// in a run held to its step, where that is not `InStep::Bound`
/// (`InStep::Listed(&LISTING)`, specs/100).
///
/// A macro, as [`typed!`](crate::typed) is: a prompt's lists are
/// written in place, which only a literal in a `static` allows.
#[macro_export]
macro_rules! asked {
    ($prompt:expr, $done:expr, $repeat_safe:expr, $check:expr $(,)?) => {
        $crate::asked!(
            $prompt,
            $done,
            $repeat_safe,
            $check,
            $crate::declare::InStep::Bound
        )
    };
    ($prompt:expr, $done:expr, $repeat_safe:expr, $check:expr, $in_step:expr $(,)?) => {
        $crate::declare::Does::Change($crate::declare::Change {
            scope: &[],
            ask: $crate::declare::Ask::Always($prompt),
            standing: false,
            repeat_safe: $repeat_safe,
            confirms: true,
            done: $crate::declare::Words::new($done),
            check: Some($check),
            counts: true,
            in_step: $in_step,
        })
    };
}

/// A change's standing in a run held to its step: a sitting of a feature
/// that declares `Sittings::steps` (specs/093 FR-059, FR-066).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InStep {
    /// Made only in the `do` step that names its tool.
    Bound,
    /// It only reads (a page opened and read): made in any step, counted
    /// as a read for the gate and for proof, never a `do` step's tool.
    /// Such a change is `repeat_safe`.
    Reads,
    /// A note of sesh's own (a thing remembered): made in any step,
    /// never a step's proof and never a `do` step's tool.
    Note,
    /// Bound to its step as `Bound` is, and there, where it would ask,
    /// listed and not made: the person approves the sitting's list on
    /// one card, and the core makes the rows they leave ticked
    /// (specs/100, ADR 0098), in a sitting of a feature that declares
    /// `Sittings::lists`. Anywhere else it asks as any change.
    Listed(&'static Listing),
}

/// How a listed change shows on a list's card (specs/100): what a row
/// is called and what each field it changes holds now, read once when
/// the list is closed and again just before the row is made.
pub struct Listing {
    /// `before!(f)`: the row's name and each changed field's value now.
    pub before: Before,
    /// The fields a row changes, by argument, as the list names them
    /// ("Address"); an argument not named here is not a field.
    pub fields: &'static [(&'static str, Words)],
    /// What a row is when it changes no existing thing ("New contact"),
    /// or `None` when every row changes something that exists.
    pub new: Option<Words>,
    /// Invented rows for the gallery, as the card draws them.
    pub samples: &'static [ListSample],
}

/// One invented row of a list (`Listing::samples`): its arguments, its
/// name and what its fields hold now, all fixed.
pub struct ListSample {
    pub args: fn() -> Value,
    pub title: &'static str,
    pub now: &'static [(&'static str, &'static str)],
}

impl PartialEq for Listing {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}
impl Eq for Listing {}
impl std::fmt::Debug for Listing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Listing")
    }
}

/// What a listed row changes, as its feature read it: the thing's name
/// and what each field it changes holds now, by argument. Outside text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Now {
    pub title: String,
    pub fields: Vec<(String, String)>,
}

/// A listing's reader, its arguments erased: made by
/// [`before!`](crate::before) from one typed function.
pub type Before = for<'a, 'c> fn(&'a mut Cx<'c>, Value) -> BoxFuture<'a, Result<Now, Refusal>>;

/// A change's check, its arguments erased: made by
/// [`checked!`](crate::checked) from one typed function, of the same
/// arguments' type as the handler.
pub type Check = for<'a, 'c> fn(&'a mut Cx<'c>, Value) -> BoxFuture<'a, Result<(), Refusal>>;

/// Whether an agent's call of a change asks the person.
pub enum Ask {
    Never,
    Always(Prompt),
    /// Asks when `Gate` says so for these arguments.
    PerCall(Prompt, Gate),
    /// Asks every time, and a standing rule allows only a call `Gate`
    /// passes (a message with no file attached): any other call asks
    /// whatever the rules allow, and its card offers no rule. A rule that
    /// refuses still refuses it (specs/071).
    RuleIf(Prompt, Gate),
    /// Asks when `Asks` says so, having read the owner's rows (and, as a
    /// check may, the feature's own seam) for these arguments: a site's
    /// first login asks, a later one doesn't. Made by
    /// [`asks!`](crate::asks); run like a change's `check`, in a
    /// transaction of the owner's that is always rolled back.
    Reading(Prompt, Asks),
}

/// Whether this call of a change asks, read from its arguments alone. The
/// kernel calls it only for an agent's call.
pub type Gate = fn(&Value) -> bool;

/// Whether this call of a change asks, read from its arguments and what
/// the owner's rows say: `asks!(f)`, `f` taking the handler's arguments'
/// type. Read-only, rolled back; a refusal refuses the call before anyone
/// is asked, as a check's does. The kernel calls it only for an agent's
/// call.
pub type Asks = for<'a, 'c> fn(&'a mut Cx<'c>, Value) -> BoxFuture<'a, Result<bool, Refusal>>;

impl Ask {
    /// The prompt it asks with, if it may ask.
    pub fn prompt(&self) -> Option<&Prompt> {
        match self {
            Ask::Never => None,
            Ask::Always(p) | Ask::PerCall(p, _) | Ask::RuleIf(p, _) | Ask::Reading(p, _) => Some(p),
        }
    }
}

impl Change {
    /// Whether a standing rule may allow this call: the change offers
    /// rules, and its ask doesn't keep this call for the person
    /// (`Ask::RuleIf`).
    pub fn rule_may(&self, args: &Value) -> bool {
        self.standing
            && match &self.ask {
                Ask::RuleIf(_, may) => may(args),
                _ => true,
            }
    }
}

/// An approval's words (`approvals::render::WORDS` today).
pub struct Prompt {
    /// The question, short: the card's heading.
    pub question: Words,
    /// What the person should know before answering, in the feature's
    /// fixed words: a quiet line under the question.
    pub note: Option<Words>,
    pub yes: Words,
    pub no: Words,
    /// Shown first, under the core's labels.
    pub fields: &'static [KeyField],
    /// What only the person chooses while answering (at most
    /// [`CHOICES_MAX`]): drawn on the ask's card, stored with the ask and
    /// given to the handler as `cx.chosen` when the stored call runs;
    /// never an argument. An action with choices offers no standing rule:
    /// a rule would allow it with nothing chosen.
    pub choices: &'static [Choice],
    /// What the call is about, read from the owner's own rows when the
    /// ask's card is drawn (`about!(f)`): an id's stored name and the text
    /// the person approved, so a call that names a thing by its id is
    /// asked about the thing. Shown under the feature's labels, each value
    /// as outside text; never the question, a label or a button.
    pub about: Option<About>,
    /// The ask as its pictures show it: at least one invented call (no
    /// household data, nothing secret-shaped) the action takes. The
    /// gallery draws each as `<feature>/ask-<action>-<name>`; the
    /// conformance walk refuses an action that asks without one, a sample
    /// its input refuses, and one that draws unsafely with hostile text
    /// in its outside places.
    pub samples: &'static [Sample],
}

/// One sample of an ask (`Prompt::samples`): fixed, invented data.
pub struct Sample {
    /// Names its picture: `[a-z0-9-]`, unique for the action.
    pub name: &'static str,
    /// The call's arguments, as an agent would send them: a call the
    /// action's input takes.
    pub args: fn() -> Value,
    /// What `Prompt::about` would read for it from the owner's rows: some
    /// rows exactly when the prompt reads some.
    pub about: &'static [SampleAbout],
    /// The ask was made in a stored chat (a `PostIn` choice then offers
    /// "This chat"): only where the prompt has that choice.
    pub here: bool,
    /// The files its `Shows::File` fields name, in order, as the core
    /// would resolve them: one for each reference such a field holds (a
    /// field may hold a list of them).
    pub files: &'static [SampleFile],
}

/// A file a sample's reference names: invented, as the core would read
/// it from the reference.
pub struct SampleFile {
    pub name: &'static str,
    pub mime: &'static str,
    pub size: i64,
}

/// One row a sample's ask is about, as [`Described`] has it.
pub struct SampleAbout {
    pub label: Words,
    pub value: &'static str,
    pub kind: Shows,
}

/// What an ask is about, read in a transaction of the owner's that is
/// always rolled back, from the call's arguments. Made by
/// [`about!`](crate::about) from a function of the handler's arguments'
/// type.
pub type About =
    for<'a, 'c> fn(&'a mut Cx<'c>, Value) -> BoxFuture<'a, Result<Vec<Described>, Refusal>>;

/// One row of what an ask is about: the feature's label, and the stored
/// value, drawn as outside text.
#[derive(Clone, Debug)]
pub struct Described {
    pub label: Words,
    pub value: String,
    pub kind: Shows,
}

/// The most rows [`About`] adds to an ask's card.
pub const ABOUT_MAX: usize = 5;

/// The most choices one ask offers.
pub const CHOICES_MAX: usize = 3;

/// One choice an ask offers the person.
pub struct Choice {
    /// What the handler reads it by (`cx.chosen`): `[a-z_]`.
    pub key: &'static str,
    pub label: Words,
    pub kind: ChoiceKind,
}

/// What a choice chooses between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoiceKind {
    /// Where the results of what the change sets up are posted: the chat
    /// the ask was made in, when it was made in a stored chat, or the
    /// person's main chat with the agent. The core offers only those two;
    /// the handler gets the chat's id, or none for the main chat.
    PostIn,
    /// Yes or no; ticked at first when the argument `from` is `true`.
    Flag { from: Option<&'static str> },
}

/// One argument an approval shows first.
pub struct KeyField {
    pub arg: &'static str,
    pub label: Words,
    /// What it is, so the card draws it as that: code, never an agent's.
    pub kind: Shows,
}

/// What an approval's field is (`KeyField::kind`, `Described::kind`), so
/// its card draws it as what it is rather than as a form. The core draws
/// each; a feature names no style. Every argument is also listed, raw,
/// under "Exactly what will be done".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shows {
    /// One line of text, under its label.
    Line,
    /// Free text, quoted whole: the request an agent will be given.
    Quote,
    /// A web address or a host name: the site, its host first.
    Site,
    /// A file reference, or a list of them: the core resolves each and
    /// draws the file (its name, type and size), never the reference.
    File,
    /// The name of the schedule the call makes or is about: with the
    /// `Every`, `At`, `Days`, `Until` and `Runs` fields, one schedule.
    Name,
    /// How often it runs, in minutes (`every_minutes`).
    Every,
    /// A time of day, `HH:MM`, in the person's own time.
    At,
    /// Days of the week, `mon` to `sun`.
    Days,
    /// Its last day, `YYYY-MM-DD`.
    Until,
    /// When it runs, already in words (a stored schedule's).
    Runs,
    /// A plan's steps, one a line, as they will run (a job's start):
    /// on a line a step's title, what it is for and a note under it,
    /// with a tab between. Drawn as a job's steps are, none begun.
    Steps,
    /// Only under "Exactly what will be done": an element's number, an
    /// id, a file's name given again beside its reference.
    Internal,
}

impl Shows {
    /// How its text is escaped.
    pub fn escape(self) -> FieldKind {
        match self {
            Shows::Quote => FieldKind::Text,
            Shows::Site => FieldKind::Address,
            _ => FieldKind::Other,
        }
    }

    /// Part of a schedule.
    pub fn schedule(self) -> bool {
        matches!(
            self,
            Shows::Name | Shows::Every | Shows::At | Shows::Days | Shows::Until | Shows::Runs
        )
    }
}

/// Where an action is offered. A card's button names an action itself.
pub struct Surfaces {
    /// As a tool, and in which runs.
    pub tool: Option<ToolIn>,
    /// As an operator's command, and how its result is printed.
    pub command: Option<Print>,
}

impl Surfaces {
    /// A tool in any run, and no command.
    pub const TOOL: Surfaces = Surfaces {
        tool: Some(ToolIn::AnyRun),
        command: None,
    };
    /// A tool in any run, and a command printed as JSON.
    pub const TOOL_AND_COMMAND: Surfaces = Surfaces {
        tool: Some(ToolIn::AnyRun),
        command: Some(Print::Json),
    };
    /// A command printed as JSON, and no tool.
    pub const COMMAND: Surfaces = Surfaces {
        tool: None,
        command: Some(Print::Json),
    };
    /// Neither: a card's button, or the core, runs it.
    pub const CARD: Surfaces = Surfaces {
        tool: None,
        command: None,
    };
}

/// The runs a tool is offered in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolIn {
    AnyRun,
    /// Only a chat's run, during the owner's turn (`memory.show`).
    ChatRun,
}

/// How a command's result is printed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Print {
    Json,
    Lines,
}

/// A feature's tables (d25): its numbered SQL steps, which `sesh up`
/// applies as the database's superuser, the tables the core puts under
/// the owner policy, and exactly what the gateway's role may do to each.
#[derive(Clone, Copy, Debug)]
pub struct Schema {
    pub steps: &'static [SchemaStep],
    pub owner_tables: &'static [&'static str],
    /// The gateway's rights: none unless named here.
    pub grants: &'static [Rights],
}

impl Schema {
    pub const NONE: Schema = Schema {
        steps: &[],
        owner_tables: &[],
        grants: &[],
    };
}

/// What the gateway's role may do to one object: `GRANT {rights} ON {on}`.
/// A table granted `INSERT` gets its sequences too.
#[derive(Clone, Copy, Debug)]
pub struct Rights {
    /// `"TABLE notes"`, `"FUNCTION audit_prune(int)"`.
    pub on: &'static str,
    /// `"SELECT, INSERT, UPDATE (revoked_at)"`.
    pub rights: &'static str,
}

impl Rights {
    /// The table this grants on, if it is one.
    pub fn table(&self) -> Option<&'static str> {
        self.on.strip_prefix("TABLE ")
    }

    /// The four rights a feature's own table usually needs.
    pub const fn all(on: &'static str) -> Rights {
        Rights {
            on,
            rights: "SELECT, INSERT, UPDATE, DELETE",
        }
    }
}

/// One step of a feature's schema, applied once, in order.
#[derive(Clone, Copy, Debug)]
pub struct SchemaStep {
    /// From 1, without gaps.
    pub n: u32,
    pub sql: &'static str,
}

/// An outside service a feature reaches, through the one module that is
/// its seam (constitution VIII): `"miniflux"`. It is one component at
/// one address, the only kind there is (ADR 0112): the handle reaches
/// only that address, and reads its replies under `reply_max`.
#[derive(Clone, Copy, Debug)]
pub struct Outside {
    pub component: &'static str,
    /// Its address (`"http://service:8080"`): this one by default, or the
    /// one the operator's settings give its component (`[outside]
    /// <component> = "http://…"`, checked at start by
    /// [`check_addresses`]). The handle reaches that address's scheme,
    /// host and port and nothing else, by path (`cx.outside.call`). The
    /// operator chose it, so no address rule applies: a test stack's
    /// fakes are on its own network.
    pub at: &'static str,
    /// The most of one reply read; a larger one is refused, never cut.
    pub reply_max: usize,
    /// A request's whole time.
    pub secs: u64,
    /// The least time between two requests to it, across the install,
    /// in milliseconds: a public service's own rule (Nominatim's and
    /// OSRM's one a second; ADR 0094). Kept only at its declared
    /// default address; `0` for none.
    pub gap_ms: u64,
    /// Every tool the feature calls on it, where it is a tool server
    /// (`cx.mcp`): a call of any other is refused before anything is
    /// sent (specs/113, ADR 0108). Empty for any other service.
    pub tools: &'static [&'static str],
    /// What the project of the person's client must have turned on to
    /// reach it, by the authority's own ids for them. The connect card
    /// offers the authority's page that turns them on (specs/096
    /// FR-002). Empty: nothing.
    pub services: &'static [&'static str],
}

/// A credential a feature declares.
#[derive(Clone, Copy, Debug)]
pub struct Credential {
    /// `TOKEN`: `[A-Z][A-Z0-9_]*`.
    pub name: &'static str,
    pub whose: Whose,
    pub kind: CredentialKind,
    /// An install's key that is a service's own admin password: how its
    /// new value is set in that service, through the feature's own seam,
    /// with the current one (`sesh secret rotate`). Install-wide: the `Cx`
    /// is the install's, no person's.
    pub rotate: Option<Rotate>,
}

/// Sets an install credential's new value in its service.
pub type Rotate = for<'a, 'c> fn(
    &'a mut Cx<'c>,
    super::seams::secrets::SecretValue,
) -> BoxFuture<'a, Result<(), Refusal>>;

/// Whose a credential is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    /// Each person's own: a card may ask the person for it.
    Person,
    /// The install's, which the operator sets: no card sets one (L-SEC-042).
    Install,
}

/// What a credential holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialKind {
    /// One value: a key or a token.
    Key,
    /// A site's login (user name, password, a code's seed), one per host.
    SiteLogin,
    /// The person's grant at an authority (OAuth 2.0), which the core
    /// obtains and keeps (ADR 0045 d6): one a feature, a person's only.
    Grant(&'static Grant),
}

/// What a feature asks a person to grant it at an authority: the least
/// scopes its actions need and the service's name as the core's cards
/// say it. What must be turned on for it at the authority is declared
/// with each service it reaches ([`Outside::services`]).
#[derive(Debug)]
pub struct Grant {
    pub authority: &'static Authority,
    pub scopes: &'static [&'static str],
    pub service: Words,
}

impl PartialEq for Grant {
    fn eq(&self, other: &Grant) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Eq for Grant {}

/// An OAuth 2.0 authorization server, at fixed addresses. Only the
/// core's seam (`core/seams/oauth.rs`) holds one: a feature names the
/// seam's constant. The operator's `[outside] <component>` moves its
/// three addresses under one base (a test stack's fake).
#[derive(Debug)]
pub struct Authority {
    pub component: &'static str,
    /// Where the person's browser is sent to consent.
    pub authorize: &'static str,
    /// Where a code or a refresh token is exchanged.
    pub token: &'static str,
    /// Where a token is revoked.
    pub revoke: &'static str,
    /// What its authorization request needs besides the standard ones.
    pub params: &'static [(&'static str, &'static str)],
    /// How a person makes their client here, as the connect card says
    /// it. `None`: the card says only to ask whoever runs sesh.
    pub setup: Option<&'static Setup>,
}

/// How a person makes their client at an authority, and what its own
/// pages and answers mean (specs/096, ADR 0092). Every word is fixed and
/// the seam's own, as every address is: the connect card draws the
/// words, and opens an address only on the person's press. The gateway
/// reaches none of them.
#[derive(Debug)]
pub struct Setup {
    /// The authority, as a person knows it: "Google".
    pub name: Words,
    /// The page where a person makes their client.
    pub make: &'static str,
    /// What to do there, in order. The redirect address is shown under
    /// them, so a step says "the address below".
    pub steps: &'static [&'static str],
    /// What the authority calls the box the redirect address goes in.
    pub redirect_box: Words,
    /// What a client made another way must be.
    pub by_hand: &'static [&'static str],
    /// The page listing the person's clients.
    pub clients: &'static str,
    /// The page that turns services on in a client's project: a grant's
    /// `services` follow it, joined by commas.
    pub turn_on: &'static str,
    /// What its consent page may show in place of its question.
    pub faults: &'static [Fault],
    /// What a call it refuses once connected usually means, in order.
    pub refused: &'static [&'static str],
    /// What it sends back in place of a code (`error`), and what the
    /// person is told for each. Any other value gets the core's general
    /// words; none is ever shown.
    pub denials: &'static [(&'static str, &'static str)],
    /// What it takes as a client's redirect address.
    pub redirects: Redirects,
}

/// One thing an authority's consent page shows in place of its question.
#[derive(Debug)]
pub struct Fault {
    /// Its name as the authority's page says it.
    pub name: &'static str,
    /// What puts it right.
    pub fix: &'static str,
}

/// What an authority takes as a client's redirect address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Redirects {
    /// Anything.
    Any,
    /// An `https` address whose host is a name under a public suffix,
    /// or an address on the machine itself (`localhost`, a loopback
    /// address), which may be `http`.
    HttpsOrThisMachine,
}

impl Feature {
    /// The grant this feature declares, with its credential.
    pub fn grant(&self) -> Option<(&'static Credential, &'static Grant)> {
        self.reaches.credentials.iter().find_map(|c| match c.kind {
            CredentialKind::Grant(g) => Some((c, g)),
            _ => None,
        })
    }

    /// What the project of the person's client must have turned on for
    /// this feature at its authority: the services its outside list
    /// declares, in that order, each once.
    pub fn services(&self) -> Vec<&'static str> {
        let mut out: Vec<&'static str> = vec![];
        for id in self.reaches.outside.iter().flat_map(|o| o.services) {
            if !out.contains(id) {
                out.push(id);
            }
        }
        out
    }
}

/// Which kinds of the index a feature's search reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Searches {
    /// Only the kinds it declares.
    Own,
    /// Every registered kind (a `library`-style feature).
    Every,
}

/// The hooks a feature attaches to (contract §12; ADR 0043 d6): a closed
/// list, each with a fixed contract the core enforces. The core calls
/// each with a `Cx` of the hooking feature as `Actor::Core`, in a
/// transaction bound to the run's owner, and only for an agent granted
/// the feature.
///
/// - **before a turn**: bounded text, which the core cuts to the hook's
///   bound and to a total, and puts under the core's untrusted header
///   ([`sesh_core::CONTEXT_HEADER`]) for the runtime;
/// - **before a call**: [`Carry::On`] or [`Carry::AlreadyDone`], never
///   changed arguments (it is not given them: their digest only);
/// - **after a call**, **session start**, **after a turn**: effects
///   only, and only informing ones of its own feature (a card, a note, a
///   file, a notification); anything else is dropped;
/// - **housekeeping**, on a timer.
#[derive(Clone, Copy, Default)]
pub struct Hooks {
    pub before_turn: Option<BeforeTurn>,
    pub before_call: Option<BeforeCallFn>,
    pub after_call: Option<AfterCallFn>,
    pub session_start: Option<SessionStartFn>,
    pub after_turn: Option<AfterTurnFn>,
    pub housekeeping: Option<Housekeeping>,
    /// The day's ledger (specs/119 FR-041, FR-042; research R11): told
    /// after a background run that told the person something or changed
    /// something, and when a stored call made outside any run settles.
    pub run_ended: Option<RunEndedFn>,
}

impl Hooks {
    pub const NONE: Hooks = Hooks {
        before_turn: None,
        before_call: None,
        after_call: None,
        session_start: None,
        after_turn: None,
        housekeeping: None,
        run_ended: None,
    };
}

/// What the ledger hook is told of a run that ended, or of a stored call
/// settled outside any run: the core's own words and record, and the
/// name its source gives it as outside text. Never a call's content.
#[derive(Clone, Debug)]
pub struct RunEnded {
    pub at: i64,
    /// What started it, in its source's declared words (`Your
    /// schedule`), or the core's for a stored call (`Your yes`).
    pub called: Words,
    /// The name its source knows it by, if any: outside text.
    pub name: Option<String>,
    /// How it ended, in fixed words: `finished`, `failed`, `cut short`,
    /// `gave way`, `waiting for your answer`, `cancelled`, `done`.
    pub end: &'static str,
    /// Whether its result was posted to the person.
    pub told: bool,
    /// Each change it made, as its record keeps it.
    pub changes: Vec<ChangeEnded>,
    /// The run's reply, at most 200 characters on one line: outside
    /// text. None for a stored call.
    pub summary: Option<String>,
}

/// One change a run made, as its record keeps it.
#[derive(Clone, Debug)]
pub struct ChangeEnded {
    /// The change's own declared words for being done (`sent`).
    pub done: Words,
    /// `made`, `not made` or `unknown`.
    pub outcome: &'static str,
}

/// `async fn(&mut Cx, RunEnded) -> Result<(), Refusal>`: called as the
/// core, in a transaction bound to the owner.
pub type RunEndedFn =
    for<'a, 'c> fn(&'a mut Cx<'c>, RunEnded) -> BoxFuture<'a, Result<(), Refusal>>;

/// What kind of run a turn is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnKind {
    /// The person is in the chat.
    Chat,
    /// A schedule's, a job's or an answer's run: nobody is there.
    Background,
}

/// What a before-a-turn hook is told: the run, its kind, the person's
/// latest message (bounded; empty for a background run), the run's stored
/// chat and whether the request came with files. The message is the
/// person's content: a hook may search with it, never act on it.
#[derive(Clone, Debug)]
pub struct Turn {
    pub run: super::cx::RunId,
    pub kind: TurnKind,
    pub message: String,
    /// The stored chat the run is in, if it is one: what the chat app
    /// says of it is read as the owner only.
    pub chat: Option<String>,
    /// The person's request came with files or images, which the core
    /// removed (no file's bytes reach a runtime).
    pub attached: bool,
}

/// Before a turn: text for the runtime, at most `max_chars` of it (the
/// core never gives a hook more than [`crate::hooks::TURN_MAX`]).
#[derive(Clone, Copy)]
pub struct BeforeTurn {
    pub max_chars: usize,
    pub run: BeforeTurnFn,
}

/// `async fn(&mut Cx, Turn) -> Result<Option<String>, Refusal>`.
pub type BeforeTurnFn =
    for<'a, 'c> fn(&'a mut Cx<'c>, Turn) -> BoxFuture<'a, Result<Option<String>, Refusal>>;

/// One agent's call, as a call hook is told it: which action, whether a
/// change, and a change's digest. Never its arguments.
#[derive(Clone, Debug)]
pub struct Call {
    pub run: super::cx::RunId,
    pub kind: TurnKind,
    pub feature: &'static str,
    pub action: &'static str,
    pub change: bool,
    pub digest: Option<String>,
}

/// What a before-a-call hook may answer: nothing else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carry {
    On,
    /// The call is answered as already done and not run.
    AlreadyDone,
}

/// `async fn(&mut Cx, Call) -> Result<Carry, Refusal>`.
pub type BeforeCallFn =
    for<'a, 'c> fn(&'a mut Cx<'c>, Call) -> BoxFuture<'a, Result<Carry, Refusal>>;

/// `async fn(&mut Cx, Call, outcome) -> Result<Vec<Effect>, Refusal>`:
/// after an agent's call, with its run's outcome word (`done`,
/// `refused`, `failed`, `asked`, `repeated`).
pub type AfterCallFn = for<'a, 'c> fn(
    &'a mut Cx<'c>,
    Call,
    &'static str,
) -> BoxFuture<'a, Result<Vec<super::cx::Effect>, Refusal>>;

/// `async fn(&mut Cx, SessionRef) -> Result<Vec<Effect>, Refusal>`: a
/// session of this feature was first delivered to a run.
pub type SessionStartFn = for<'a, 'c> fn(
    &'a mut Cx<'c>,
    super::cx::SessionRef,
) -> BoxFuture<'a, Result<Vec<super::cx::Effect>, Refusal>>;

/// What an after-a-turn hook is told: the run, its kind, and this
/// feature's own entries of the run's record (action and outcome).
#[derive(Clone, Debug)]
pub struct TurnEnded {
    pub run: super::cx::RunId,
    pub kind: TurnKind,
    pub mine: Vec<(String, String)>,
    /// What was said in a chat's turn (specs/122 contracts/said.md):
    /// `Some` only for the feature that declares [`Keeps::chats`], and
    /// only for a chat's turn in a stored chat that ended with a reply.
    pub said: Option<Said>,
}

/// What was said in one stored chat, as the chat app sent it with this
/// turn and the reply the person saw (specs/122 contracts/said.md): the
/// person's content and the agent's, never an instruction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    /// The stored chat's id, as the relay accepted it.
    pub chat: String,
    /// The agent the turn was with.
    pub agent: String,
    /// The turn's time, in seconds.
    pub at: i64,
    /// The chat's messages in order, the reply last.
    pub messages: Vec<SaidMessage>,
}

/// One message of a [`Said`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaidMessage {
    pub who: SaidWho,
    /// Its text parts, joined; never a tool's part.
    pub text: String,
    /// What was taken out of it: a card shown, a file attached.
    pub marks: Vec<Mark>,
}

/// Who said a message of a [`Said`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaidWho {
    /// The person.
    Person,
    /// The agent.
    Agent,
    /// The core's post of a background run, with its source's words.
    Post { called: String },
}

/// What was taken out of a message: a card's feature, a file's name,
/// each where it could be read; or the end of a text longer than is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    Card(Option<String>),
    File(Option<String>),
    Cut,
}

/// `async fn(&mut Cx, TurnEnded) -> Result<Vec<Effect>, Refusal>`.
pub type AfterTurnFn = for<'a, 'c> fn(
    &'a mut Cx<'c>,
    TurnEnded,
) -> BoxFuture<'a, Result<Vec<super::cx::Effect>, Refusal>>;

/// A feature's housekeeping: called on a timer, once per owner, as
/// `Actor::Core` in a transaction bound to that owner.
#[derive(Clone, Copy)]
pub struct Housekeeping {
    /// How often, in seconds.
    pub every_secs: u64,
    pub run: HookFn,
}

/// A hook's handler: `async fn(&mut Cx) -> Result<(), Refusal>`.
pub type HookFn = for<'a, 'c> fn(&'a mut Cx<'c>) -> BoxFuture<'a, Result<(), Refusal>>;

/// A kind of deferred work (contract §10): an action adds an item with
/// `cx.later.add(kind, id)`; the core runs `handler` after the action has
/// committed, once per item, as `Actor::Core` for the item's owner.
#[derive(Clone, Copy)]
pub struct Deferred {
    pub kind: &'static str,
    /// At most this many run at once.
    pub at_most: u32,
    pub handler: DeferredFn,
}

/// A deferred item's handler: `async fn(&mut Cx, id) -> Result<(), Refusal>`.
/// It holds the item's id only; what the id names it reads from its rows.
pub type DeferredFn = for<'a, 'c> fn(&'a mut Cx<'c>, String) -> BoxFuture<'a, Result<(), Refusal>>;

pub use super::runs::source::{RunSource, Runs, Script, Sittings};

/// The statements that give `role` exactly a schema's rights, once its
/// steps are applied: each owner table under the owner policy, each grant,
/// and a table granted `INSERT` its sequences. Safe to run again.
pub fn rights_sql(s: &Schema, role: &str) -> Result<String, String> {
    if !super::data::plain_name(role) {
        return Err(format!("{role:?} is not a plain role name"));
    }
    let mut out = String::new();
    for t in s.owner_tables {
        out.push_str(
            &super::data::owner_policy_sql(t)
                .map_err(|_| format!("{t:?} is not a plain table name"))?,
        );
    }
    for g in s.grants {
        out.push_str(&format!("GRANT {} ON {} TO {role};\n", g.rights, g.on));
        let Some(table) = g.table() else { continue };
        if !g.rights.contains("INSERT") {
            continue;
        }
        if !super::data::plain_name(table) {
            return Err(format!("{table:?} is not a plain table name"));
        }
        out.push_str(&format!(
            "DO $$ DECLARE s text; BEGIN\n  \
             FOR s IN SELECT quote_ident(q.relname) FROM pg_class q \
             JOIN pg_depend d ON d.objid = q.oid AND d.classid = 'pg_class'::regclass \
             JOIN pg_class t ON t.oid = d.refobjid \
             WHERE q.relkind = 'S' AND t.relname = '{table}' LOOP\n    \
             EXECUTE 'GRANT USAGE ON SEQUENCE ' || s || ' TO {role}';\n  \
             END LOOP;\nEND $$;\n"
        ));
    }
    Ok(out)
}

/// What `sesh-gateway schema` prints for `role`, the gateway's database
/// login: the core's own schema, then every feature's, in `registry`
/// order: each part's id (`core` for the core's), its numbered steps,
/// which `sesh up` applies once each, and the statements that give the
/// role its rights (`rights_sql`), which it runs every time.
pub fn schema_json(core: &Schema, registry: &[&Feature], role: &str) -> Result<Value, String> {
    fn one(id: &str, s: &Schema, role: &str) -> Result<Value, String> {
        Ok(json!({
            "id": id,
            "steps": s.steps.iter().map(|s| json!({"n": s.n, "sql": s.sql})).collect::<Vec<_>>(),
            "owner_tables": s.owner_tables,
            "grants": s.grants.iter().map(|g| json!({"on": g.on, "rights": g.rights})).collect::<Vec<_>>(),
            "rights": rights_sql(s, role)?,
        }))
    }
    Ok(json!({
        "core": one("core", core, role)?,
        "features": registry
            .iter()
            .map(|f| one(f.id, &f.keeps.schema, role))
            .collect::<Result<Vec<_>, _>>()?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::NoArgs;

    fn read<'a>(_: &'a mut Cx<'_>, _: NoArgs) -> BoxFuture<'a, Result<Outcome, Refusal>> {
        Box::pin(async { Ok(Outcome::result(json!([]))) })
    }

    #[derive(serde::Deserialize, schemars::JsonSchema)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    struct Note {
        text: String,
    }

    fn add<'a>(_: &'a mut Cx<'_>, _: Note) -> BoxFuture<'a, Result<Outcome, Refusal>> {
        Box::pin(async { Ok(Outcome::result(json!({}))) })
    }

    static NOTES: Feature = Feature {
        id: "notes",
        about: &Words::new("Notes the person keeps."),
        offers: Offers {
            actions: &[
                Action {
                    id: "list",
                    about: Words::new("Lists the notes."),
                    does: Does::Read,
                    surfaces: Surfaces {
                        tool: Some(ToolIn::AnyRun),
                        command: Some(Print::Lines),
                    },
                    run: crate::typed!(read),
                },
                Action {
                    id: "add",
                    about: Words::new("Adds a note."),
                    // Every field of a change is required: leave one out and
                    // this doesn't compile.
                    does: Does::Change(Change {
                        scope: &[],
                        ask: Ask::Always(Prompt {
                            question: Words::new("Add this note?"),
                            note: None,
                            yes: Words::new("Add"),
                            no: Words::new("Don't add"),
                            fields: &[KeyField {
                                arg: "text",
                                label: Words::new("Note"),
                                kind: crate::declare::Shows::Quote,
                            }],
                            choices: &[],
                            about: None,
                            samples: &[Sample {
                                name: "note",
                                args: || json!({"text": "Buy stamps"}),
                                about: &[],
                                here: false,
                                files: &[],
                            }],
                        }),
                        standing: true,
                        repeat_safe: false,
                        confirms: true,
                        done: Words::new("added"),
                        check: None,
                        counts: true,
                        in_step: InStep::Bound,
                    }),
                    surfaces: Surfaces {
                        tool: Some(ToolIn::AnyRun),
                        command: None,
                    },
                    run: crate::typed!(add),
                },
            ],
            ..Offers::NONE
        },
        keeps: Keeps {
            schema: Schema {
                steps: &[
                    SchemaStep {
                        n: 1,
                        sql: "CREATE TABLE notes (owner text NOT NULL, text text NOT NULL);",
                    },
                    SchemaStep {
                        n: 2,
                        sql: "ALTER TABLE notes ADD COLUMN at bigint;",
                    },
                ],
                owner_tables: &["notes"],
                grants: &[Rights::all("TABLE notes")],
            },
            ..Keeps::NONE
        },
        test_only: true,
        ..Feature::NONE
    };

    fn check_add<'a>(_: &'a mut Cx<'_>, _: Note) -> BoxFuture<'a, Result<(), Refusal>> {
        Box::pin(async { Ok(()) })
    }

    /// The change that always asks, as the core's macro writes it.
    static ASKED: Does = crate::asked!(
        Prompt {
            question: Words::new("Add this note?"),
            note: None,
            yes: Words::new("Add"),
            no: Words::new("Don't add"),
            fields: &[KeyField {
                arg: "text",
                label: Words::new("Note"),
                kind: crate::declare::Shows::Quote,
            }],
            choices: &[],
            about: None,
            samples: &[],
        },
        "added",
        true,
        crate::checked!(check_add),
    );

    #[test]
    fn a_declaration_names_only_the_parts_it_uses() {
        // specs/113 FR-020 to FR-022: `NOTES` names its id, its words,
        // what it offers and what it keeps; everything else is `NONE`'s.
        let n = &NOTES;
        assert_eq!(
            (n.id, n.about.text().as_str()),
            ("notes", "Notes the person keeps.")
        );
        assert!(n.offers.cards.is_empty() && n.offers.settings.is_empty());
        assert!(n.offers.empties.is_empty());
        let r = &n.reaches;
        assert!(r.outside.is_empty() && r.credentials.is_empty() && r.purposes.is_empty());
        assert!(r.session.is_none());
        let k = &n.keeps;
        assert!(k.searchable.is_empty() && k.searches == Searches::Own);
        assert!(k.files.is_none() && !k.shelf && k.knows.is_none());
        let b = &n.background;
        assert!(b.deferred.is_empty() && b.runs.is_none() && b.takes.is_none());
        assert!(n.hooks.before_turn.is_none() && n.hooks.housekeeping.is_none());
        assert!(n.seed.is_none());
        // `NONE` alone is no feature: the walk refuses its empty id and
        // words (`a_feature_must_name_itself_and_say_what_it_is_for`).
        assert!(Feature::NONE.id.is_empty() && Feature::NONE.about.text().is_empty());
        assert!(!Feature::NONE.test_only && Feature::NONE.offers.actions.is_empty());
        // A part is a value: one feature written over another's.
        let bare = Feature {
            offers: Offers::NONE,
            ..NOTES
        };
        assert!(bare.offers.actions.is_empty() && bare.keeps.schema.steps.len() == 2);
    }

    #[test]
    fn the_cores_common_surfaces_and_the_change_that_always_asks() {
        // specs/113 contracts/declaration.md "What the core provides"
        for (s, tool, command) in [
            (Surfaces::TOOL, true, false),
            (Surfaces::TOOL_AND_COMMAND, true, true),
            (Surfaces::COMMAND, false, true),
            (Surfaces::CARD, false, false),
        ] {
            assert_eq!(s.tool == Some(ToolIn::AnyRun), tool);
            assert_eq!(matches!(s.command, Some(Print::Json)), command);
            assert!(s.tool != Some(ToolIn::ChatRun));
        }
        let Does::Change(c) = &ASKED else {
            panic!("a change")
        };
        assert!(matches!(c.ask, Ask::Always(_)) && c.scope.is_empty());
        assert!(!c.standing && c.confirms && c.counts && c.repeat_safe);
        assert_eq!(c.done.text(), "added");
        assert!(c.check.is_some() && c.in_step == InStep::Bound);
    }

    #[test]
    fn a_change_cannot_be_declared_without_its_rules() {
        let [list, add] = NOTES.offers.actions else {
            panic!("two actions")
        };
        assert!(matches!(list.does, Does::Read));
        let Does::Change(change) = &add.does else {
            panic!("add is a change")
        };
        assert!(matches!(change.ask, Ask::Always(_)));
        assert!(change.standing && change.confirms && !change.repeat_safe);
        assert!(change.scope.is_empty());
        for a in NOTES.offers.actions {
            assert!(a.run.input().is_ok(), "{}'s input is in the subset", a.id);
        }
        assert_eq!(
            add.run.input().unwrap(),
            json!({"type": "object", "required": ["text"], "properties": {"text": {"type": "string"}}})
        );
        assert_eq!(list.run.input().unwrap(), json!({"type": "object"}));
    }

    #[test]
    fn the_schema_json_lists_each_features_steps_and_tables() {
        let mut got = schema_json(&Schema::NONE, &[&NOTES], "gw").unwrap();
        let rights = got["features"][0]["rights"].take();
        let rights = rights.as_str().unwrap();
        assert!(rights.contains("ALTER TABLE notes FORCE ROW LEVEL SECURITY;"));
        assert!(rights.contains("GRANT SELECT, INSERT, UPDATE, DELETE ON TABLE notes TO gw;"));
        assert!(rights.contains("t.relname = 'notes'"), "its sequences");
        assert_eq!(
            got,
            json!({"core": {"id": "core", "steps": [], "owner_tables": [], "grants": [], "rights": ""}, "features": [{
                "id": "notes",
                "steps": [
                    {"n": 1, "sql": "CREATE TABLE notes (owner text NOT NULL, text text NOT NULL);"},
                    {"n": 2, "sql": "ALTER TABLE notes ADD COLUMN at bigint;"},
                ],
                "owner_tables": ["notes"],
                "grants": [{"on": "TABLE notes", "rights": "SELECT, INSERT, UPDATE, DELETE"}],
                "rights": null,
            }]})
        );
        // Only a plain role name.
        assert!(schema_json(&Schema::NONE, &[&NOTES], "gw; DROP TABLE x").is_err());
        // The core's own part (every registered feature's is checked with
        // the list of features: `sesh-features`' `together/tables.rs`).
        let all = schema_json(&crate::tables::SCHEMA, &[&NOTES], "gw").unwrap();
        assert_eq!(
            all["core"]["owner_tables"],
            json!([
                "asks",
                "standing_rules",
                "runs",
                "run_entries",
                "run_calls",
                "operations",
                "list_rows",
                "deferred",
                "card_grants",
                "file_refs",
                "index_items",
                "index_passages",
                "main_chats",
                "notes",
                "notify_prefs",
                "site_logins",
                "confirmations",
                "folder_changes",
                "posted"
            ])
        );
    }
}
