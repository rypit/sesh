//! What a feature asks the core about runs (specs/093, ADR 0089;
//! specs/113, ADR 0108), without reading the core's tables: one handle,
//! [`Cx::runs`], given only to a feature that declares runs of its own
//! ([`Runs`]) or that it takes long work over ([`Takes`]). Each question
//! reads the owner's rows only, and only the asking feature's own runs.
//!
//! - [`RunsOf::calls`]: the calls a sitting may make.
//! - [`RunsOf::record`]: every call the gate kept and every change in
//!   the record of the runs this feature started for one of its ids
//!   (ids, labels, hashes and the first part of a held result) and, for
//!   a feature that takes work, of the run that id took over. A step's
//!   proof is read from these, never from a model's words.
//!
//! For a feature that takes work:
//!
//! - [`RunsOf::here`]: the run this call or hook is in: whether it is
//!   one of the feature's own, whether it has passed the hand-over
//!   point or closed, and whether it used up its calls with nothing
//!   handed over (FR-035).
//! - [`RunsOf::take`]: the run a plan was handed over in becomes the
//!   work's. Its record counts as the work's from then on (the guard
//!   against a change made twice, a step's proof), and every further
//!   call of it is answered with the gateway's line.
//! - [`RunsOf::tool`]: what a plan may name: a tool of the agent's
//!   own, how it stands in a step, and whether it takes the arguments
//!   a plan gives it.
//!
//! For a feature with runs of its own, about the work those runs handed
//! over, without naming who holds it. The feature that takes long work
//! answers through [`Works`], called only by the core, with a `Cx` of
//! that feature, as `Actor::Core`, for the same owner and in the same
//! transaction:
//!
//! - [`RunsOf::unfinished`]: whether work it began by name, or what the
//!   last run it started for one of its ids handed over, is unfinished
//!   (FR-043).
//! - [`RunsOf::known`] and [`RunsOf::begin`]: the person's saved work
//!   of a name, begun for an agent of theirs that is granted the
//!   feature that holds it (FR-042). The asker's own card carried that
//!   name to the person.
//!
//! [`Cx::began_under`] is open to any feature.
//!
//! [`Takes`]: super::declare::Takes
//! [`Runs`]: super::declare::Runs

use super::agents::{resolve, tool_name};
use super::cx::{Actor, AgentId, Cx, Refusal, RunId};
use super::data;
use super::declare::{Feature, Words};
use super::runs::Stands;
use futures_util::future::BoxFuture;
use serde_json::Value;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// Saved work to begin by its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Begin {
    /// The name the person gave it: untrusted text, looked up among
    /// the owner's own.
    pub name: String,
    /// The agent that does it.
    pub agent: AgentId,
    /// The chat its results go to, if the asker keeps one.
    pub chat: Option<String>,
}

/// What a feature that takes long work answers for the core.
pub trait Works: Sync {
    /// Whether the work `id` is the owner's and unfinished.
    fn unfinished<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        id: &'a str,
    ) -> BoxFuture<'a, Result<bool, Refusal>>;

    /// Whether the owner has saved work named `name`.
    fn known<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        name: &'a str,
    ) -> BoxFuture<'a, Result<bool, Refusal>>;

    /// Begins the owner's saved work `b.name`; the id of what began.
    /// `Refusal::NotFound` when no saved work has that name.
    fn begin<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        b: &'a Begin,
    ) -> BoxFuture<'a, Result<String, Refusal>>;
}

const NO_RUNS: Words = Words::new("Only a feature with runs of its own does that.");
const NOT_TAKING: Words = Words::new("Only a feature that takes long work does that.");
const NEITHER: Words =
    Words::new("Only a feature with runs of its own, or one that takes long work, does that.");

/// What a feature may ask about runs: [`Cx::runs`].
#[derive(Clone, Copy)]
pub struct RunsOf<'c, 'a> {
    cx: &'c Cx<'a>,
}

impl<'a> Cx<'a> {
    /// The feature's questions about runs. Refused unless it declares
    /// runs of its own or that it takes long work over.
    pub fn runs(&self) -> Result<RunsOf<'_, 'a>, Refusal> {
        let f = self.feature();
        if f.runs.is_none() && f.takes.is_none() {
            return Err(Refusal::Invalid(NEITHER));
        }
        Ok(RunsOf { cx: self })
    }
}

impl RunsOf<'_, '_> {
    fn has_runs(&self) -> Result<(), Refusal> {
        match self.cx.feature().runs {
            Some(_) => Ok(()),
            None => Err(Refusal::Invalid(NO_RUNS)),
        }
    }

    fn taking(&self) -> Result<(), Refusal> {
        match self.cx.feature().takes {
            Some(_) => Ok(()),
            None => Err(Refusal::Invalid(NOT_TAKING)),
        }
    }

    /// The feature that takes long work and answers for it, with a `Cx`
    /// of its own for the same owner and transaction.
    fn works(&self) -> Option<(&'static Feature, &'static dyn Works)> {
        self.cx
            .kernel()
            .registry
            .iter()
            .copied()
            .find_map(|f| f.takes.and_then(|t| t.works).map(|w| (f, w)))
    }

    /// Whether the work `id` is the owner's and unfinished, asked of the
    /// feature that holds it. `false` when nothing holds long work.
    async fn work_unfinished(&self, id: &str) -> Result<bool, Refusal> {
        let Some((f, works)) = self.works() else {
            return Ok(false);
        };
        let cx = self.cx;
        let actor = Actor::Core {
            owner: cx.owner.clone(),
        };
        let mut theirs = Cx::new(
            cx.kernel(),
            f,
            cx.owner,
            &actor,
            cx.rows,
            cx.now,
            Arc::new(AtomicBool::new(false)),
        );
        works.unfinished(&mut theirs, id).await
    }

    /// Whether work is unfinished: `began`, if given (work begun with
    /// [`RunsOf::begin`]), or what the last run this feature's source
    /// started for its id `source` handed over (specs/093 FR-043).
    /// `false` when nothing holds long work.
    pub async fn unfinished(&self, source: &str, began: Option<&str>) -> Result<bool, Refusal> {
        self.has_runs()?;
        if let Some(id) = began
            && self.work_unfinished(id).await?
        {
            return Ok(true);
        }
        let cx = self.cx;
        let row = cx
            .rows
            .query_opt(
                "SELECT taken_by FROM runs WHERE feature = $1 AND source = $2 \
                 AND started_by <> 'chat' ORDER BY id DESC LIMIT 1",
                &[&cx.feature().id, &source],
            )
            .await?;
        let taken: Option<String> = match row {
            Some(r) => data::col(&r, "taken_by")?,
            None => None,
        };
        match taken {
            Some(id) => self.work_unfinished(&id).await,
            None => Ok(false),
        }
    }

    /// Whether the owner has saved work named `name` that
    /// [`RunsOf::begin`] could begin. `false` when nothing holds any.
    pub async fn known(&self, name: &str) -> Result<bool, Refusal> {
        self.has_runs()?;
        let Some((f, works)) = self.works() else {
            return Ok(false);
        };
        let cx = self.cx;
        let actor = Actor::Core {
            owner: cx.owner.clone(),
        };
        let mut theirs = Cx::new(
            cx.kernel(),
            f,
            cx.owner,
            &actor,
            cx.rows,
            cx.now,
            Arc::new(AtomicBool::new(false)),
        );
        works.known(&mut theirs, name).await
    }

    /// Begins the owner's saved work `b.name` for `b.agent`; the id of
    /// what began. `Refusal::NotFound` when nothing holds saved work,
    /// the agent is not the owner's or lacks the feature that holds it,
    /// or no saved work has that name.
    pub async fn begin(&self, b: &Begin) -> Result<String, Refusal> {
        self.has_runs()?;
        let (f, works) = self.works().ok_or(Refusal::NotFound)?;
        let cx = self.cx;
        let k = cx.kernel();
        let granted = k.directory.agent(&b.agent.0).ok_or(Refusal::NotFound)?;
        if granted.owner != cx.owner.as_str() || !granted.features.iter().any(|g| g == f.id) {
            return Err(Refusal::NotFound);
        }
        let actor = Actor::Core {
            owner: cx.owner.clone(),
        };
        let mut theirs = Cx::new(
            k,
            f,
            cx.owner,
            &actor,
            cx.rows,
            cx.now,
            Arc::new(AtomicBool::new(false)),
        );
        works.begin(&mut theirs, b).await
    }
}

/// One call of a piece of work's runs, as the gate kept it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    /// Its id: calls are in the order they were made.
    pub id: i64,
    pub run: i64,
    /// The tool's name.
    pub tool: String,
    /// A read, or a change that only reads.
    pub reads: bool,
    /// Counted among its sitting's calls.
    pub counts: bool,
    /// The gate's label; empty while the call is being made.
    pub label: String,
    /// The hash of its result.
    pub result: String,
    /// The first part of its result, where the gate kept it: untrusted.
    pub held: Option<String>,
    /// The first part of its arguments, where the gate kept them:
    /// untrusted.
    pub args: Option<String>,
}

/// One change of a piece of work's runs, from the record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    pub run: i64,
    /// The tool's name.
    pub tool: String,
    /// The record's outcome: `done`, `asked`, `refused`, ...
    pub outcome: String,
    /// Its reply shows it took effect (`Change::confirms`).
    pub confirms: bool,
}

/// A tool of an agent's own, as a plan may name it.
#[derive(Clone)]
pub struct ToolOf {
    pub name: String,
    pub stands: Stands,
    action: &'static super::declare::Action,
}

impl ToolOf {
    /// Whether the tool takes `args`.
    pub fn takes(&self, args: &Value) -> bool {
        super::kernel::takes_args(self.action, args)
    }
}

/// What the gate and the record hold of a piece of work's runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    /// Every call, oldest first.
    pub calls: Vec<Call>,
    /// Every change, oldest first.
    pub changes: Vec<Made>,
}

/// The run a call or a hook is in, as a feature that takes work may
/// know it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Here {
    pub run: RunId,
    /// The feature's own id for it, when the run is one its source
    /// started (one of its sittings); `None` in any other run.
    pub of: Option<String>,
    /// It has passed the hand-over point or closed its calls (specs/093
    /// FR-034).
    pub spent: bool,
    /// It used up its calls and handed nothing over (FR-035): never one
    /// of a feature's own sittings. A plan put to the person in it that
    /// still waits for them counts as handed over.
    pub ran_out: Option<RanOut>,
}

/// What became of the run a piece of work took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Took {
    pub run: RunId,
    /// It is still in progress: its agent reads the answer.
    pub running: bool,
}

impl Cx<'_> {
    /// What the chat a piece of work was started in keeps things under
    /// (`chat:<id>`), in a sitting of that work: it begins with what its
    /// chat had (specs/093 FR-067). `None` in any other run, and for
    /// work no stored chat's run handed over.
    pub async fn began_under(&self) -> Result<Option<String>, Refusal> {
        let Some(job) = self.run.as_ref().and_then(|r| r.work()) else {
            return Ok(None);
        };
        let row = self
            .rows
            .query_opt(
                "SELECT chat FROM runs WHERE taken_by = $1 AND feature IS NULL \
                 AND chat IS NOT NULL AND chat <> '' ORDER BY id LIMIT 1",
                &[&job],
            )
            .await?;
        Ok(match row {
            Some(r) => Some(format!("chat:{}", data::col::<String>(&r, "chat")?)),
            None => None,
        })
    }
}

/// A run that used up its calls with nothing handed over (specs/093
/// FR-035).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RanOut {
    pub run: RunId,
    pub agent: AgentId,
    /// The stored chat it was in, if it was in one.
    pub chat: Option<String>,
    /// How many results its record holds.
    pub results: i64,
}

impl RunsOf<'_, '_> {
    /// Marks the run this call is in as taken by `id`, the feature's
    /// own id for the work. `None` when the call is in no run.
    pub async fn take(&self, id: &str) -> Result<Option<Took>, Refusal> {
        self.taking()?;
        let cx = self.cx;
        let Some(run) = cx.run.as_ref().map(|r| r.id) else {
            return Ok(None);
        };
        let row = cx
            .rows
            .query_opt(
                "UPDATE runs SET taken_by = $2 WHERE id = $1 AND taken_by IS NULL \
                 RETURNING state",
                &[&run.0, &id],
            )
            .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let state: String = data::col(&row, "state")?;
        Ok(Some(Took {
            run,
            running: state == "running",
        }))
    }

    /// Every call and every change of the runs this feature started for
    /// its id `id`, oldest first; for a feature that takes work, also
    /// of the run `id` took over.
    pub async fn record(&self, id: &str) -> Result<Record, Refusal> {
        let cx = self.cx;
        // The run work was taken from counts only for a feature that
        // takes work (FR-012).
        let taken = cx.feature().takes.is_some();
        let rows = cx
            .rows
            .query(
                "SELECT c.id, c.run, c.feature, c.action, c.reads, c.counts, c.label, c.result, \
                 c.held, c.args FROM run_calls c JOIN runs r ON r.id = c.run \
                 WHERE (r.source = $1 AND r.feature = $2) OR ($3 AND r.taken_by = $1) \
                 ORDER BY c.id",
                &[&id, &cx.feature().id, &taken],
            )
            .await?;
        let mut calls = Vec::with_capacity(rows.len());
        for r in &rows {
            let (feature, action): (String, String) =
                (data::col(r, "feature")?, data::col(r, "action")?);
            let label: Option<String> = data::col(r, "label")?;
            let result: Option<String> = data::col(r, "result")?;
            calls.push(Call {
                id: data::col(r, "id")?,
                run: data::col(r, "run")?,
                tool: tool_name(&feature, &action),
                reads: data::col(r, "reads")?,
                counts: data::col(r, "counts")?,
                label: label.unwrap_or_default(),
                result: result.unwrap_or_default(),
                held: data::col(r, "held")?,
                args: data::col(r, "args")?,
            });
        }
        let rows = cx
            .rows
            .query(
                "SELECT e.run, e.feature, e.action, e.outcome, e.confirms FROM run_entries e \
                 JOIN runs r ON r.id = e.run \
                 WHERE e.does = 'change' AND ((r.source = $1 AND r.feature = $2) \
                 OR ($3 AND r.taken_by = $1)) ORDER BY e.id",
                &[&id, &cx.feature().id, &taken],
            )
            .await?;
        let mut changes = Vec::with_capacity(rows.len());
        for r in &rows {
            let (feature, action): (String, String) =
                (data::col(r, "feature")?, data::col(r, "action")?);
            changes.push(Made {
                run: data::col(r, "run")?,
                tool: tool_name(&feature, &action),
                outcome: data::col(r, "outcome")?,
                confirms: data::col(r, "confirms")?,
            });
        }
        Ok(Record { calls, changes })
    }

    /// The tool `name` of `agent`'s own: an action of a feature it is
    /// granted, offered as a tool in any run.
    pub fn tool(&self, agent: &AgentId, name: &str) -> Option<ToolOf> {
        self.taking().ok()?;
        let cx = self.cx;
        let k = cx.kernel();
        let granted = k.directory.agent(&agent.0)?;
        if granted.owner != cx.owner.as_str() {
            return None;
        }
        let (feature, action) = resolve(k.registry, name)?;
        if !granted.features.iter().any(|g| g == feature) {
            return None;
        }
        let f = k.registry.iter().copied().find(|f| f.id == feature)?;
        let a = f.actions.iter().find(|a| a.id == action)?;
        (a.surfaces.tool == Some(super::declare::ToolIn::AnyRun)).then(|| ToolOf {
            name: name.to_string(),
            stands: Stands::of(a),
            action: a,
        })
    }

    /// The run this call or hook is in: whether it is one of the
    /// feature's own sittings, whether it has passed the hand-over
    /// point or closed its calls (specs/093 FR-034), and whether it
    /// used up its calls and handed nothing over (FR-035). `None`
    /// outside a run.
    pub async fn here(&self) -> Result<Option<Here>, Refusal> {
        self.taking()?;
        let cx = self.cx;
        let Some(run) = cx.run.as_ref() else {
            return Ok(None);
        };
        let hands: Vec<&str> = cx
            .feature()
            .takes
            .map(|t| t.all().collect())
            .unwrap_or_default();
        let r = cx
            .rows
            .query_one(
                "SELECT r.agent::text AS agent, r.chat, r.taken_by, \
                 (SELECT count(*) FILTER (WHERE counts) FROM run_calls WHERE run = r.id) AS made, \
                 (SELECT coalesce(bool_or(shut), false) FROM run_calls WHERE run = r.id) AS shut, \
                 (SELECT count(*) FROM run_calls WHERE run = r.id AND held IS NOT NULL) AS held, \
                 EXISTS (SELECT 1 FROM asks a WHERE a.run = r.id AND a.feature = $2 \
                 AND a.action = ANY($3)) AS asked \
                 FROM runs r WHERE r.id = $1",
                &[&run.id.0, &cx.feature().id, &hands],
            )
            .await?;
        let taken: Option<String> = data::col(&r, "taken_by")?;
        let (made, shut, asked): (i64, bool, bool) = (
            data::col(&r, "made")?,
            data::col(&r, "shut")?,
            data::col(&r, "asked")?,
        );
        let s = &cx.kernel().settings;
        // Never one of a feature's own sittings: those hand nothing over.
        let out = run.work().is_none() && taken.is_none() && !asked && (shut || made >= s.calls);
        let chat: Option<String> = data::col(&r, "chat")?;
        let ran_out = match out {
            true => Some(RanOut {
                run: run.id,
                agent: AgentId(data::col(&r, "agent")?),
                chat: chat.filter(|c| !c.is_empty()),
                results: data::col(&r, "held")?,
            }),
            false => None,
        };
        let mine = run.started_by.as_deref() == Some(cx.feature().id);
        Ok(Some(Here {
            run: run.id,
            of: mine.then(|| run.work().map(str::to_string)).flatten(),
            spent: shut || made >= s.hand_over.min(s.calls),
            ran_out,
        }))
    }

    /// The calls a sitting may make.
    pub fn calls(&self) -> i64 {
        self.cx.kernel().settings.calls
    }
}

#[cfg(test)]
mod tests {
    //! `cx.runs()` (specs/113 contracts/runs.md): who may ask what, and
    //! that each answer holds only the asking feature's own runs.

    use super::*;
    use crate::core::cx::Owner;
    use crate::core::data::Scope;
    use crate::core::declare::{Hooks, Runs, Schema, Script, Searches, Sittings, Takes};
    use crate::core::testing::probe::{PROBE, PROBE_WORK, WORK};
    use crate::core::testing::world::{A1, B1, START, World, world};

    /// A feature with neither runs nor a hand-over.
    static PLAIN: Feature = Feature {
        id: "plain",
        about: Words::new("Declares neither runs nor a hand-over."),
        actions: &[],
        cards: &[],
        hooks: Hooks::NONE,
        knows: None,
        schema: Schema::NONE,
        outside: &[],
        credentials: &[],
        purposes: &[],
        searchable: &[],
        searches: Searches::Own,
        files: None,
        shelf: false,
        deferred: &[],
        runs: None,
        empties: &[],
        takes: None,
        settings: &[],
        session: None,
        test_only: true,
        seed: None,
    };

    /// A feature that takes work over and has no runs of its own.
    static TAKES_ONLY: Feature = Feature {
        id: "takes_only",
        about: Words::new("Takes work over; has no runs."),
        runs: None,
        takes: Some(&Takes {
            start: "start",
            also: &[],
            works: None,
        }),
        actions: &[],
        cards: &[],
        hooks: Hooks::NONE,
        knows: None,
        schema: Schema::NONE,
        outside: &[],
        credentials: &[],
        purposes: &[],
        searchable: &[],
        searches: Searches::Own,
        files: None,
        shelf: false,
        deferred: &[],
        empties: &[],
        settings: &[],
        session: None,
        test_only: true,
        seed: None,
    };

    /// A feature that takes work over and does it in sittings.
    static HOLDER: Feature = Feature {
        id: "holder",
        about: Words::new("Takes work over and does it in sittings."),
        runs: Some(&Runs {
            source: &WORK,
            called: Words::new("Your held work"),
            turn: None,
            sittings: Some(Sittings {
                script: None::<Script>,
                steps: false,
                lists: false,
            }),
            latest_only: false,
        }),
        takes: Some(&Takes {
            start: "start",
            also: &[],
            works: None,
        }),
        actions: &[],
        cards: &[],
        hooks: Hooks::NONE,
        knows: None,
        schema: Schema::NONE,
        outside: &[],
        credentials: &[],
        purposes: &[],
        searchable: &[],
        searches: Searches::Own,
        files: None,
        shelf: false,
        deferred: &[],
        empties: &[],
        settings: &[],
        session: None,
        test_only: true,
        seed: None,
    };

    static REG: &[&Feature] = &[&PROBE, &PROBE_WORK, &PLAIN, &TAKES_ONLY, &HOLDER];

    /// A `Cx` of `f` for ana as the core, in run `run` if given, handed
    /// to `ask`; what it wrote is committed.
    async fn asking<T>(
        w: &World,
        f: &'static Feature,
        run: Option<i64>,
        ask: impl for<'a, 'c> FnOnce(&'a Cx<'c>) -> BoxFuture<'a, T>,
    ) -> T {
        let k = &w.kernel;
        let owner = Owner("ana".into());
        let run = match run {
            Some(n) => Some(k.run_by_id(&owner, RunId(n)).await.unwrap().unwrap()),
            None => None,
        };
        let mut conn = k.pool.conn().await.unwrap();
        let tx = conn
            .begin(Scope::owner(owner.as_str()).unwrap())
            .await
            .unwrap();
        let actor = Actor::Core {
            owner: owner.clone(),
        };
        let out = {
            let cx = Cx::new(
                k,
                f,
                &owner,
                &actor,
                tx.rows(),
                k.now(),
                Arc::new(AtomicBool::new(false)),
            );
            let cx = match &run {
                Some(r) => cx.in_run(r),
                None => cx,
            };
            ask(&cx).await
        };
        tx.commit().await.unwrap();
        out
    }

    /// A call the gate kept for `run`, and a change in its record.
    async fn kept(w: &World, owner: &str, run: i64, call: &str, counts: bool) {
        w.db.admin(&format!(
            "INSERT INTO run_calls (owner, run, at, feature, action, reads, counts, call, label, \
               held) VALUES ('{owner}', {run}, 0, 'probe', 'add', false, {counts}, '{call}', \
               'none', 'kept');
             INSERT INTO run_entries (owner, run, at, feature, action, does, outcome, confirms) \
             VALUES ('{owner}', {run}, 0, 'probe', 'add', 'change', 'done', true);"
        ))
        .await;
    }

    fn invalid<T>(r: &Result<T, Refusal>) -> bool {
        matches!(r, Err(Refusal::Invalid(_)))
    }

    #[tokio::test]
    async fn a_feature_without_runs_or_a_hand_over_is_refused_every_question() {
        // FR-011
        let w = world(REG, |_| {}).await;
        assert!(
            asking(&w, &PLAIN, Some(1), |cx| Box::pin(async move {
                cx.runs().is_err()
            }))
            .await
        );
        // Runs of its own, no hand-over: nothing about taking work.
        let refused = asking(&w, &PROBE, Some(1), |cx| {
            Box::pin(async move {
                let runs = cx.runs().unwrap();
                let agent = AgentId(A1.into());
                (
                    invalid(&runs.here().await),
                    invalid(&runs.take("x").await),
                    runs.tool(&agent, "probe_add").is_none(),
                    runs.calls() > 0,
                    runs.record("x").await.unwrap() == Record::default(),
                )
            })
        })
        .await;
        assert_eq!(refused, (true, true, true, true, true));
        // A hand-over, no runs of its own: nothing about work begun.
        let refused = asking(&w, &TAKES_ONLY, Some(1), |cx| {
            Box::pin(async move {
                let runs = cx.runs().unwrap();
                let b = Begin {
                    name: "n".into(),
                    agent: AgentId(A1.into()),
                    chat: None,
                };
                (
                    invalid(&runs.unfinished("s", None).await),
                    invalid(&runs.known("n").await),
                    invalid(&runs.begin(&b).await),
                    runs.tool(&AgentId(A1.into()), "probe_add").is_some(),
                    runs.here().await.unwrap().is_some(),
                )
            })
        })
        .await;
        assert_eq!(refused, (true, true, true, true, true));
        assert_eq!(
            asking(&w, &PLAIN, Some(1), |cx| Box::pin(async move {
                cx.run.is_some()
            }))
            .await,
            true
        );
    }

    #[tokio::test]
    async fn only_a_feature_that_takes_work_takes_a_run_or_reads_the_run_it_took() {
        // FR-011, FR-012
        let w = world(REG, |_| {}).await;
        kept(&w, "ana", 1, "c1", true).await;
        let took = asking(&w, &HOLDER, Some(1), |cx| {
            Box::pin(async move {
                let runs = cx.runs().unwrap();
                (
                    runs.take("h1").await.unwrap(),
                    runs.take("h2").await.unwrap(),
                )
            })
        })
        .await;
        assert_eq!(
            took,
            (
                Some(Took {
                    run: RunId(1),
                    running: true
                }),
                None
            ),
            "a run is taken once"
        );
        // The feature that took it reads its record as the work's own.
        let mine = asking(&w, &HOLDER, None, |cx| {
            Box::pin(async move { cx.runs().unwrap().record("h1").await.unwrap() })
        })
        .await;
        assert_eq!((mine.calls.len(), mine.changes.len()), (1, 1));
        assert_eq!(
            (mine.calls[0].run, mine.calls[0].tool.as_str()),
            (1, "probe_add")
        );
        assert_eq!(mine.calls[0].held.as_deref(), Some("kept"));
        assert!(mine.changes[0].confirms && mine.changes[0].outcome == "done");
        // A feature that takes no work never does, whatever id it asks.
        for f in [&PROBE, &PROBE_WORK] {
            let theirs = asking(&w, f, None, |cx| {
                Box::pin(async move { cx.runs().unwrap().record("h1").await.unwrap() })
            })
            .await;
            assert_eq!(theirs, Record::default(), "{}", f.id);
        }
    }

    #[tokio::test]
    async fn a_features_record_holds_only_the_runs_it_started() {
        // FR-012: the same id of another feature's, and another owner's.
        let w = world(REG, |_| {}).await;
        w.db.admin(&format!(
            "INSERT INTO runs (id, owner, agent, started_by, source, feature, state, end_state, \
             queued_at, started_at) OVERRIDING SYSTEM VALUE VALUES \
             (5001, 'ana', '{A1}', 'source', 'w1', 'probe_work', 'ended', 'finished', {START}, {START}), \
             (5002, 'ana', '{A1}', 'source', 'w1', 'probe', 'ended', 'finished', {START}, {START}), \
             (5003, 'ana', '{A1}', 'answer', 'w1', 'probe_work', 'ended', 'finished', {START}, {START}), \
             (5004, 'ben', '{B1}', 'source', 'w1', 'probe_work', 'ended', 'finished', {START}, {START}), \
             (5005, 'ana', '{A1}', 'source', 'w2', 'probe_work', 'ended', 'finished', {START}, {START})"
        ))
        .await;
        for (owner, run) in [
            ("ana", 5001),
            ("ana", 5002),
            ("ana", 5003),
            ("ben", 5004),
            ("ana", 5005),
        ] {
            kept(&w, owner, run, &format!("c{run}"), true).await;
        }
        let of = |f: &'static Feature| {
            let w = &w;
            async move {
                let r = asking(w, f, None, |cx| {
                    Box::pin(async move { cx.runs().unwrap().record("w1").await.unwrap() })
                })
                .await;
                (
                    r.calls.iter().map(|c| c.run).collect::<Vec<_>>(),
                    r.changes.iter().map(|c| c.run).collect::<Vec<_>>(),
                )
            }
        };
        assert_eq!(of(&PROBE_WORK).await, (vec![5001, 5003], vec![5001, 5003]));
        assert_eq!(of(&PROBE).await, (vec![5002], vec![5002]));
        assert_eq!(of(&HOLDER).await, (vec![], vec![]));
    }

    #[tokio::test]
    async fn here_says_whose_run_it_is_whether_it_is_spent_and_whether_it_ran_out() {
        // contracts/runs.md `here()`; specs/093 FR-034, FR-035
        let w = world(REG, |s| {
            s.calls = 4;
            s.hand_over = 2;
        })
        .await;
        let here = |f: &'static Feature, run: Option<i64>| {
            let w = &w;
            async move {
                asking(w, f, run, |cx| {
                    Box::pin(async move { cx.runs().unwrap().here().await.unwrap() })
                })
                .await
            }
        };
        assert_eq!(here(&HOLDER, None).await, None, "outside a run");
        let fresh = Here {
            run: RunId(1),
            of: None,
            spent: false,
            ran_out: None,
        };
        assert_eq!(here(&HOLDER, Some(1)).await, Some(fresh.clone()));
        // Past the hand-over point: spent, not yet out.
        kept(&w, "ana", 1, "c1", true).await;
        kept(&w, "ana", 1, "c2", true).await;
        let spent = Here {
            spent: true,
            ..fresh.clone()
        };
        assert_eq!(here(&HOLDER, Some(1)).await, Some(spent.clone()));
        // Every call used and nothing handed over: it ran out, with what
        // the gate kept of it.
        kept(&w, "ana", 1, "c3", true).await;
        kept(&w, "ana", 1, "c4", true).await;
        let out = here(&HOLDER, Some(1)).await.unwrap();
        assert_eq!(
            out.ran_out,
            Some(RanOut {
                run: RunId(1),
                agent: AgentId(A1.into()),
                chat: Some("chat-a1-1".into()),
                results: 4,
            })
        );
        assert!(out.spent && out.of.is_none());
        // Once taken, it handed over: no longer out.
        w.db.admin("UPDATE runs SET taken_by = 'h1' WHERE id = 1")
            .await;
        assert_eq!(here(&HOLDER, Some(1)).await, Some(spent));
        // One of its own sittings is named by its id, and never ran out;
        // another feature's sitting is not its own.
        w.db.admin(
            "UPDATE runs SET started_by = 'source', feature = 'holder', source = 'h9' WHERE id = 2;
             UPDATE runs SET started_by = 'source', feature = 'probe_work', source = 'w9' WHERE id = 3;",
        )
        .await;
        for run in [2, 3] {
            for n in 1..=4 {
                kept(&w, "ana", run, &format!("s{run}-{n}"), true).await;
            }
        }
        let own = here(&HOLDER, Some(2)).await.unwrap();
        assert_eq!(
            (own.of.as_deref(), own.spent, own.ran_out),
            (Some("h9"), true, None)
        );
        let other = here(&HOLDER, Some(3)).await.unwrap();
        assert_eq!((other.of, other.spent, other.ran_out), (None, true, None));
    }
}
