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
//!
//! Each is for a feature that declares `takes`, and reads the owner's
//! rows only.
//!
//! [`Takes`]: super::declare::Takes

use super::agents::{resolve, tool_name};
use super::cx::{AgentId, Cx, Refusal, RunId};
use super::data;
use super::declare::Words;
use super::runs::Stands;
use serde_json::Value;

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
    /// What the chat a job was started in keeps things under
    /// (`chat:<id>`), in a run of that job: a job begins with what its
    /// chat had (specs/093 FR-067). `None` in any other run, and for a
    /// job no stored chat's run handed over.
    pub async fn began_under(&self) -> Result<Option<String>, Refusal> {
        let Some(job) = self.run.as_ref().and_then(|r| r.job()) else {
            return Ok(None);
        };
        let row = self
            .rows
            .query_opt(
                "SELECT chat FROM runs WHERE taken_by = $1 AND source_kind = 'chat' \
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
                 WHERE (r.source_kind = 'job' AND r.source = $1 AND r.feature = $2) \
                    OR r.taken_by = $1 ORDER BY c.id",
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
                "SELECT e.run, e.feature, e.action, e.outcome FROM run_entries e \
                 JOIN runs r ON r.id = e.run \
                 WHERE e.does = 'change' AND ((r.source_kind = 'job' AND r.source = $1 \
                 AND r.feature = $2) OR r.taken_by = $1) ORDER BY e.id",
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

    /// The calls a sitting may make.
    pub fn sitting_calls(&self) -> i64 {
        self.kernel().settings.calls
    }
}
