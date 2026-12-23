//! Long work a feature takes over (specs/093, ADR 0089): what the core
//! tells the one feature that declares [`Takes`] about the runs whose
//! work it holds, without the feature reading the core's tables.
//!
//! - [`Cx::take_run`]: the run a plan was handed over in becomes the
//!   job's. Its record counts as the job's from then on (the guard
//!   against a change made twice, a step's proof), and every further
//!   call of it is answered with the gateway's line.
//! - [`Cx::job_calls`] and [`Cx::job_made`]: what the gate and the
//!   record hold of a job's runs, and of the run it took over: ids,
//!   labels, hashes and the first part of a held result. A step's proof
//!   is read from these, never from a model's words.
//! - [`Cx::tool`] and [`Cx::tool_takes`]: what a plan may name: a tool
//!   of the agent's own, how it stands in a job, and whether it takes
//!   the arguments a plan gives it.
//! - [`Cx::sitting_spent`]: whether the calling run has passed the
//!   hand-over point or closed.
//! - [`Cx::ran_out`]: whether the run a turn's hook is told of used up
//!   its calls with no plan handed over (FR-035), and [`Cx::sitting_of`]:
//!   whose run a call is in, when it is one of the feature's own.
//!
//! Each of those is for a feature that declares `takes`, and reads the
//! owner's rows only.
//!
//! The other way round, a feature with runs of its own (a schedule)
//! asks about the work those runs handed over, without naming who
//! holds it. The feature that takes long work answers through
//! [`Works`], called only by the core, with a `Cx` of that feature, as
//! `Actor::Core`, for the same owner and in the same transaction:
//!
//! - [`Cx::work_left_by`]: whether the last run the asking feature
//!   started for one of its ids handed over work that is unfinished
//!   (FR-043), and [`Cx::work_unfinished`] for work it began by name.
//! - [`Cx::work_begin`]: begins the person's saved work of a name, for
//!   an agent of theirs that is granted the feature that holds it
//!   (FR-042). The asker's own card carried that name to the person.
//!
//! [`Takes`]: super::declare::Takes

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

impl Cx<'_> {
    /// The feature that takes long work and answers for it.
    fn works(&self) -> Option<(&'static Feature, &'static dyn Works)> {
        self.kernel()
            .registry
            .iter()
            .copied()
            .find_map(|f| f.takes.and_then(|t| t.works).map(|w| (f, w)))
    }

    fn has_runs(&self) -> Result<(), Refusal> {
        match self.feature().runs {
            Some(_) => Ok(()),
            None => Err(Refusal::Invalid(NO_RUNS)),
        }
    }

    /// Whether the work `id`, begun with [`Cx::work_begin`], is
    /// unfinished. `false` when nothing holds long work.
    pub async fn work_unfinished(&self, id: &str) -> Result<bool, Refusal> {
        self.has_runs()?;
        let Some((f, works)) = self.works() else {
            return Ok(false);
        };
        let actor = Actor::Core {
            owner: self.owner.clone(),
        };
        let mut cx = Cx::new(
            self.kernel(),
            f,
            self.owner,
            &actor,
            self.rows,
            self.now,
            Arc::new(AtomicBool::new(false)),
        );
        works.unfinished(&mut cx, id).await
    }

    /// Whether the last run this feature's source started for its id
    /// `source` handed over work that is unfinished (specs/093 FR-043).
    pub async fn work_left_by(&self, source: &str) -> Result<bool, Refusal> {
        self.has_runs()?;
        let row = self
            .rows
            .query_opt(
                "SELECT taken_by FROM runs WHERE feature = $1 AND source = $2 \
                 AND started_by <> 'chat' ORDER BY id DESC LIMIT 1",
                &[&self.feature().id, &source],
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
    /// [`Cx::work_begin`] could begin. `false` when nothing holds any.
    pub async fn work_known(&self, name: &str) -> Result<bool, Refusal> {
        self.has_runs()?;
        let Some((f, works)) = self.works() else {
            return Ok(false);
        };
        let actor = Actor::Core {
            owner: self.owner.clone(),
        };
        let mut cx = Cx::new(
            self.kernel(),
            f,
            self.owner,
            &actor,
            self.rows,
            self.now,
            Arc::new(AtomicBool::new(false)),
        );
        works.known(&mut cx, name).await
    }

    /// Begins the owner's saved work `b.name` for `b.agent`; the id of
    /// what began. `Refusal::NotFound` when nothing holds saved work,
    /// the agent is not the owner's or lacks the feature that holds it,
    /// or no saved work has that name.
    pub async fn work_begin(&self, b: &Begin) -> Result<String, Refusal> {
        self.has_runs()?;
        let (f, works) = self.works().ok_or(Refusal::NotFound)?;
        let k = self.kernel();
        let granted = k.directory.agent(&b.agent.0).ok_or(Refusal::NotFound)?;
        if granted.owner != self.owner.as_str() || !granted.features.iter().any(|g| g == f.id) {
            return Err(Refusal::NotFound);
        }
        let actor = Actor::Core {
            owner: self.owner.clone(),
        };
        let mut cx = Cx::new(
            k,
            f,
            self.owner,
            &actor,
            self.rows,
            self.now,
            Arc::new(AtomicBool::new(false)),
        );
        works.begin(&mut cx, b).await
    }
}

/// One call of a job's runs, as the gate kept it.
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

/// One change of a job's runs, from the record.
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolOf {
    pub name: String,
    pub stands: Stands,
}

/// What became of the run a job took.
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

const NOT_TAKING: Words = Words::new("Only a feature that takes long work does that.");

impl Cx<'_> {
    fn taking(&self) -> Result<(), Refusal> {
        match self.feature().takes {
            Some(_) => Ok(()),
            None => Err(Refusal::Invalid(NOT_TAKING)),
        }
    }

    /// Marks the run this call is in as taken by `job`. `None` when the
    /// call is in no run.
    pub async fn take_run(&self, job: &str) -> Result<Option<Took>, Refusal> {
        self.taking()?;
        let Some(run) = self.run.as_ref().map(|r| r.id) else {
            return Ok(None);
        };
        let row = self
            .rows
            .query_opt(
                "UPDATE runs SET taken_by = $2 WHERE id = $1 AND taken_by IS NULL \
                 RETURNING state",
                &[&run.0, &job],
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

    /// Every call of `job`'s runs and of the run it took, oldest first.
    pub async fn job_calls(&self, job: &str) -> Result<Vec<Call>, Refusal> {
        self.taking()?;
        let rows = self
            .rows
            .query(
                "SELECT c.id, c.run, c.feature, c.action, c.reads, c.counts, c.label, c.result, \
                 c.held, c.args FROM run_calls c JOIN runs r ON r.id = c.run \
                 WHERE (r.source = $1 AND r.feature = $2) OR r.taken_by = $1 \
                 ORDER BY c.id",
                &[&job, &self.feature().id],
            )
            .await?;
        let mut out = Vec::with_capacity(rows.len());
        for r in &rows {
            let (feature, action): (String, String) =
                (data::col(r, "feature")?, data::col(r, "action")?);
            let label: Option<String> = data::col(r, "label")?;
            let result: Option<String> = data::col(r, "result")?;
            out.push(Call {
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
        Ok(out)
    }

    /// Every change in the record of `job`'s runs and of the run it took,
    /// oldest first.
    pub async fn job_made(&self, job: &str) -> Result<Vec<Made>, Refusal> {
        self.taking()?;
        let rows = self
            .rows
            .query(
                "SELECT e.run, e.feature, e.action, e.outcome, e.confirms FROM run_entries e \
                 JOIN runs r ON r.id = e.run \
                 WHERE e.does = 'change' AND ((r.source = $1 AND r.feature = $2) \
                 OR r.taken_by = $1) ORDER BY e.id",
                &[&job, &self.feature().id],
            )
            .await?;
        let mut out = Vec::with_capacity(rows.len());
        for r in &rows {
            let (feature, action): (String, String) =
                (data::col(r, "feature")?, data::col(r, "action")?);
            out.push(Made {
                run: data::col(r, "run")?,
                tool: tool_name(&feature, &action),
                outcome: data::col(r, "outcome")?,
                confirms: data::col(r, "confirms")?,
            });
        }
        Ok(out)
    }

    /// The tool `name` of `agent`'s own: an action of a feature it is
    /// granted, offered as a tool in any run.
    pub fn tool(&self, agent: &AgentId, name: &str) -> Option<ToolOf> {
        let (_, a) = self.action_of(agent, name)?;
        Some(ToolOf {
            name: name.to_string(),
            stands: Stands::of(a),
        })
    }

    /// Whether the tool `name` of `agent`'s own takes `args`.
    pub fn tool_takes(&self, agent: &AgentId, name: &str, args: &Value) -> bool {
        self.action_of(agent, name)
            .is_some_and(|(_, a)| super::kernel::takes_args(a, args))
    }

    fn action_of(
        &self,
        agent: &AgentId,
        name: &str,
    ) -> Option<(
        &'static super::declare::Feature,
        &'static super::declare::Action,
    )> {
        self.taking().ok()?;
        let k = self.kernel();
        let granted = k.directory.agent(&agent.0)?;
        if granted.owner != self.owner.as_str() {
            return None;
        }
        let (feature, action) = resolve(k.registry, name)?;
        if !granted.features.iter().any(|g| g == feature) {
            return None;
        }
        let f = k.registry.iter().copied().find(|f| f.id == feature)?;
        let a = f.actions.iter().find(|a| a.id == action)?;
        (a.surfaces.tool == Some(super::declare::ToolIn::AnyRun)).then_some((f, a))
    }

    /// Whether the run this call is in has passed the hand-over point
    /// or closed its calls (specs/093 FR-034).
    pub async fn sitting_spent(&self) -> Result<bool, Refusal> {
        self.taking()?;
        let Some(run) = self.run.as_ref().map(|r| r.id) else {
            return Ok(false);
        };
        let r = self
            .rows
            .query_one(
                "SELECT count(*) FILTER (WHERE counts) AS made, \
                 coalesce(bool_or(shut), false) AS shut FROM run_calls WHERE run = $1",
                &[&run.0],
            )
            .await?;
        let (made, shut): (i64, bool) = (data::col(&r, "made")?, data::col(&r, "shut")?);
        let s = &self.kernel().settings;
        Ok(shut || made >= s.hand_over.min(s.calls))
    }

    /// The run this hook is told of, if it used up its calls and handed
    /// nothing over: a chat's or a schedule's run, never one of a job's
    /// own (specs/093 FR-035). A plan put to the person in it that
    /// still waits for them counts as handed over.
    pub async fn ran_out(&self) -> Result<Option<RanOut>, Refusal> {
        self.taking()?;
        let Some(run) = self.run.as_ref() else {
            return Ok(None);
        };
        if run.work().is_some() {
            return Ok(None);
        }
        let hands: Vec<&str> = self
            .feature()
            .takes
            .map(|t| t.all().collect())
            .unwrap_or_default();
        let r = self
            .rows
            .query_one(
                "SELECT r.agent::text AS agent, r.chat, r.taken_by, \
                 (SELECT count(*) FILTER (WHERE counts) FROM run_calls WHERE run = r.id) AS made, \
                 (SELECT coalesce(bool_or(shut), false) FROM run_calls WHERE run = r.id) AS shut, \
                 (SELECT count(*) FROM run_calls WHERE run = r.id AND held IS NOT NULL) AS held, \
                 EXISTS (SELECT 1 FROM asks a WHERE a.run = r.id AND a.feature = $2 \
                 AND a.action = ANY($3)) AS asked \
                 FROM runs r WHERE r.id = $1",
                &[&run.id.0, &self.feature().id, &hands],
            )
            .await?;
        let taken: Option<String> = data::col(&r, "taken_by")?;
        let (made, shut, asked): (i64, bool, bool) = (
            data::col(&r, "made")?,
            data::col(&r, "shut")?,
            data::col(&r, "asked")?,
        );
        if taken.is_some() || asked || !(shut || made >= self.kernel().settings.calls) {
            return Ok(None);
        }
        let chat: Option<String> = data::col(&r, "chat")?;
        Ok(Some(RanOut {
            run: run.id,
            agent: AgentId(data::col(&r, "agent")?),
            chat: chat.filter(|c| !c.is_empty()),
            results: data::col(&r, "held")?,
        }))
    }

    /// The feature's own id for the run this call is in, when the run
    /// is one its source started (a job's sitting); `None` in a chat's
    /// or a schedule's run.
    pub fn sitting_of(&self) -> Option<String> {
        self.taking().ok()?;
        let run = self.run.as_ref()?;
        (run.started_by.as_deref() == Some(self.feature().id))
            .then(|| run.work().map(str::to_string))
            .flatten()
    }

    /// The calls a sitting may make.
    pub fn sitting_calls(&self) -> i64 {
        self.kernel().settings.calls
    }
}
