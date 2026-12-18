//! Jobs' actions: one handler each, whichever surface reached it.
//!
//! - `start` is the agent's, and only ever runs as the stored call of
//!   the person's yes: a plan is put to them every time, and nothing of
//!   one they did not start is kept. It is checked before anyone is
//!   asked (its shape, whether it is long work, how many jobs the person
//!   has), and its shape again when it runs.
//! - `stop` is the person's (on the card) and the operator's; `answer`,
//!   `retry` and `skip` are the person's alone, on the card.
//! - `page` and `list` are the operator's. No tool reads a job.

use super::plan::{self, Planned, Start, Tools};
use super::proof::Proof;
use super::source;
use super::store::{self, Job, New, Rest};
use super::{Limits, REST, TRACK, limits};
use crate::core::cards::model::words::Slot;
use crate::core::cx::{Actor, AgentId, CardRef, Cx, Effect, Outcome, Refusal};
use crate::core::declare::{Described, Shows, TurnEnded, Words};
use crate::core::runs::{Background, Stands, Tell};
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

type Run<'a> = BoxFuture<'a, Result<Outcome, Refusal>>;

// -- Arguments ----------------------------------------------------------------

/// One job, by its id.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ById {
    #[schemars(length(min = 1, max = 64))]
    pub id: String,
}

/// The person's answer to a job's question.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    #[schemars(length(min = 1, max = 64))]
    pub id: String,
    #[schemars(length(min = 1, max = 300))]
    pub text: String,
}

/// `list`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct List {
    /// Also the finished and stopped ones.
    #[serde(default)]
    pub all: bool,
}

// -- Words ----------------------------------------------------------------------

const ONLY_ON_YES: Words =
    Words::new("A job is started only by your owner's yes; nothing was started.");
const STARTED: &str =
    "Started. Its steps run after this sitting, one a sitting. Reply to your owner in one line.";
const TOLD: Words = Words::new(
    "Your job has started. Its steps run one a sitting, and the card in this message follows it.",
);
const ENDED: Words = Words::new("That job has ended; nothing was changed.");
const NOT_STUCK: Words = Words::new("That job isn't stuck; nothing was changed.");
const NO_QUESTION: Words = Words::new("That job isn't waiting for an answer; nothing was changed.");
const EMPTY: Words = Words::new("An answer needs some text; nothing was changed.");
const YOURS: Words = Words::new("Only the person skips a step, on the job's card.");

fn new_id() -> Result<String, Refusal> {
    sesh_core::util::random_hex(16)
        .map_err(|_| Refusal::Unavailable(Words::new("No id could be made; nothing was started.")))
}

fn full(n: i64) -> Refusal {
    Refusal::Conflict(Words::fill(
        "Your owner has {} jobs that are not finished, the most they may. Nothing was started. \
Reply with what you have.",
        vec![Slot::Num(n)],
    ))
}

// -- Start ----------------------------------------------------------------------

/// The calling agent's tools, as a plan may name them.
struct Its<'a, 'b> {
    cx: &'a Cx<'b>,
    agent: &'a AgentId,
}

impl Tools for Its<'_, '_> {
    fn stands(&self, name: &str) -> Option<Stands> {
        self.cx.tool(self.agent, name).map(|t| t.stands)
    }

    fn takes(&self, name: &str, args: &Value) -> bool {
        self.cx.tool_takes(self.agent, name, args)
    }
}

/// Reads and checks a plan's shape for the calling agent: the plan as
/// it will run. Nothing is written.
fn read(cx: &Cx<'_>, l: &Limits, a: &Start) -> Result<Vec<Planned>, Refusal> {
    // The calling agent, or (on the start card) the agent that asked.
    let Some(agent) = cx.agent.as_ref().map(|a| &a.id) else {
        return Err(Refusal::Invalid(ONLY_ON_YES));
    };
    if a.request.trim().is_empty() {
        return Err(Refusal::Invalid(Words::new(
            "The plan was not taken. A job needs the request it is for.",
        )));
    }
    plan::shape(&a.steps, l.steps, &Its { cx, agent }).map_err(Refusal::Invalid)
}

/// The rest whose run this call is in: the run the person continued.
async fn continued(cx: &Cx<'_>) -> Result<Option<Rest>, Refusal> {
    match cx.sitting_of() {
        Some(id) => store::rest(&cx.rows, &id).await,
        None => Ok(None),
    }
}

/// `start`'s check, before anyone is asked: the plan's shape, that it
/// is long work (unless the sitting has passed its hand-over point,
/// FR-034), and how many unfinished jobs the person has.
pub fn check_start<'a>(cx: &'a mut Cx<'_>, a: Start) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        let l = limits(cx);
        let planned = read(cx, &l, &a)?;
        // A plan handed over once the sitting is spent, or in a run the
        // person continued, is a job whatever its shape (FR-034, FR-035).
        if !plan::long(&planned) && !cx.sitting_spent().await? && continued(cx).await?.is_none() {
            return Err(Refusal::Invalid(plan::SMALL));
        }
        if store::unfinished(&cx.rows).await? >= l.unfinished {
            return Err(full(l.unfinished));
        }
        Ok(())
    })
}

/// What `start` asks about: the plan as it will run, Final Review last.
pub fn about_start<'a>(
    cx: &'a mut Cx<'_>,
    a: Start,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let l = limits(cx);
        let planned = read(cx, &l, &a)?;
        Ok(vec![Described {
            label: Words::new("The plan"),
            value: plan::lines(&planned),
            kind: Shows::Steps,
        }])
    })
}

/// `job_start`: started only by the person's yes. The run the plan was
/// handed over in becomes the job's; its steps are the runs that follow.
pub fn start<'a>(cx: &'a mut Cx<'_>, a: Start) -> Run<'a> {
    Box::pin(async move {
        if cx.chosen.is_none() {
            return Err(Refusal::Invalid(ONLY_ON_YES));
        }
        let Actor::Agent { agent, .. } = cx.actor else {
            return Err(Refusal::Invalid(ONLY_ON_YES));
        };
        let agent = agent.clone();
        let l = limits(cx);
        let planned = read(cx, &l, &a)?;
        if store::unfinished(&cx.rows).await? >= l.unfinished {
            return Err(full(l.unfinished));
        }
        // A plan that comes of a run the person continued takes that
        // rest's id: the run that used up its calls is the job's already.
        let rest = continued(cx).await?;
        let id = match &rest {
            Some(r) => r.id.clone(),
            None => new_id()?,
        };
        let chat = cx.run.as_ref().and_then(|r| r.chat.clone());
        store::insert(
            &cx.rows,
            &New {
                id: &id,
                agent: &agent.0,
                chat: chat.as_deref(),
                request: a.request.trim(),
                steps: &planned,
                now: cx.now,
            },
        )
        .await?;
        let took = cx.take_run(&id).await?;
        // What was read before the job is the first step's record: the
        // run that handed over, or the one that used up its calls.
        if let Some(run) = rest.as_ref().map(|r| r.run).or(took.map(|t| t.run.0)) {
            store::took(&cx.rows, &id, run).await?;
        }
        let card = CardRef::about(TRACK, id.clone());
        if took.is_some_and(|t| t.running) {
            // Its agent reads the answer and replies: the card rides on
            // that reply.
            return Ok(Outcome::with(
                json!({"id": id, "steps": planned.len(), "note": STARTED}),
                vec![Effect::Show(card)],
            ));
        }
        cx.tell(Tell {
            agent,
            chat,
            words: TOLD,
            card: Some(card),
            notify: false,
        })
        .await?;
        Ok(Outcome::result(json!({"id": id, "steps": planned.len()})))
    })
}

// -- A run that used up its calls ----------------------------------------------

const CONTINUED: Words = Words::new("That was continued already; nothing was changed.");
const THEIRS: Words = Words::new("Only the person continues, on the card.");

/// After a turn: a chat's or a schedule's run that used up its calls
/// with no plan handed over gets the continue card (FR-035). The run's
/// record is kept for what may come of it.
pub fn after_turn<'a>(
    cx: &'a mut Cx<'_>,
    _: TurnEnded,
) -> BoxFuture<'a, Result<Vec<Effect>, Refusal>> {
    Box::pin(async move {
        let Some(out) = cx.ran_out().await? else {
            return Ok(vec![]);
        };
        let id = new_id()?;
        if cx.take_run(&id).await?.is_none() {
            return Ok(vec![]);
        }
        store::rested(
            &cx.rows,
            &id,
            &out.agent.0,
            out.chat.as_deref(),
            out.run.0,
            out.results.min(i64::from(i32::MAX)) as i32,
            cx.now,
        )
        .await?;
        Ok(vec![Effect::Show(CardRef::about(REST, id))])
    })
}

/// `continue` (the person's, on the card): one background run takes up
/// what the sitting that ran out found.
pub fn go_on<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    Box::pin(async move {
        if !matches!(cx.actor, Actor::Person { .. }) {
            return Err(Refusal::Invalid(THEIRS));
        }
        if store::rest(&cx.rows, &a.id).await?.is_none() {
            return Err(Refusal::NotFound);
        }
        if !store::rest_moved(&cx.rows, &a.id, "offered", "due").await? {
            return Err(Refusal::Conflict(CONTINUED));
        }
        Ok(Outcome::result(json!({"id": a.id})).saying(Words::new(
            "Continuing. What comes of it is posted in this chat.",
        )))
    })
}

// -- The person's and the operator's ------------------------------------------

/// Who did it, as the job keeps it.
fn by(cx: &Cx<'_>) -> &'static str {
    match cx.actor {
        Actor::Operator { .. } => "operator",
        _ => "person",
    }
}

async fn known(cx: &Cx<'_>, id: &str) -> Result<Job, Refusal> {
    store::get(&cx.rows, id).await?.ok_or(Refusal::NotFound)
}

/// `stop`: the job runs nothing more and keeps its rows; a run of it in
/// progress or queued is cancelled with it.
pub fn stop<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    Box::pin(async move {
        let job = known(cx, &a.id).await?;
        if !store::end(&cx.rows, &job.id, "stopped", by(cx), cx.now).await? {
            return Err(Refusal::Conflict(ENDED));
        }
        cx.cancel_runs(Background::Job, &job.id).await?;
        if matches!(cx.actor, Actor::Operator { .. }) && cx.agent_shown(&job.agent).is_some() {
            cx.tell(Tell {
                agent: AgentId(job.agent.clone()),
                chat: job.chat.clone(),
                words: Words::new("The operator stopped this job. It runs nothing more."),
                card: Some(CardRef::about(TRACK, job.id.clone())),
                notify: false,
            })
            .await?;
        }
        Ok(Outcome::result(json!({"id": job.id, "state": "stopped"}))
            .saying(Words::new("Stopped. It runs nothing more.")))
    })
}

/// `answer`: the person's answer to the question the job is at. It is
/// the step's proof, and goes on the job's page as outside text.
pub fn answer<'a>(cx: &'a mut Cx<'_>, a: Answer) -> Run<'a> {
    Box::pin(async move {
        if !matches!(cx.actor, Actor::Person { .. }) {
            return Err(Refusal::Invalid(NO_QUESTION));
        }
        let job = known(cx, &a.id).await?;
        let steps = store::steps(&cx.rows, &job.id).await?;
        let asked = steps
            .iter()
            .find(|s| s.n == job.step && s.kind == plan::Kind::Ask && s.began_at.is_some());
        let (Some(step), "running") = (asked, job.state.as_str()) else {
            return Err(Refusal::Conflict(NO_QUESTION));
        };
        let text = a.text.trim();
        if text.is_empty() {
            return Err(Refusal::Invalid(EMPTY));
        }
        store::proven(&cx.rows, &job.id, step.n, &Proof::Ask, text, cx.now).await?;
        Ok(Outcome::result(json!({"id": job.id, "step": step.n}))
            .saying(Words::new("Thanks. The job goes on from here.")))
    })
}

/// `retry`: a stuck job's step gets its tries again.
pub fn retry<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    Box::pin(async move {
        let job = known(cx, &a.id).await?;
        if !store::retry(&cx.rows, &job.id, job.step, cx.now).await? {
            return Err(Refusal::Conflict(NOT_STUCK));
        }
        Ok(Outcome::result(json!({"id": job.id, "state": "running"}))
            .saying(Words::new("The step will be tried again.")))
    })
}

/// `skip`: the person alone skips a stuck job's step; it is never
/// proven, and the job goes on at the next.
pub fn skip<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    Box::pin(async move {
        if !matches!(cx.actor, Actor::Person { .. }) {
            return Err(Refusal::Invalid(YOURS));
        }
        let job = known(cx, &a.id).await?;
        if !store::skip(&cx.rows, &job.id, job.step, cx.now).await? {
            return Err(Refusal::Conflict(NOT_STUCK));
        }
        Ok(Outcome::result(json!({"id": job.id, "state": "running"}))
            .saying(Words::new("Skipped. The job goes on at the next step.")))
    })
}

/// `page` (the operator's): the job's page as its next run would read
/// it, one line an item.
pub fn page<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    Box::pin(async move {
        let l = limits(cx);
        let job = known(cx, &a.id).await?;
        let steps = store::steps(&cx.rows, &job.id).await?;
        let page = source::page_of(cx, &l, &job, &steps).await?;
        Ok(Outcome::result(json!(
            page.lines().map(str::to_string).collect::<Vec<_>>()
        )))
    })
}

/// `list` (the operator's): the owner's jobs and where each stands.
pub fn list<'a>(cx: &'a mut Cx<'_>, a: List) -> Run<'a> {
    Box::pin(async move {
        let all = store::list(&cx.rows, a.all).await?;
        let mut out = vec![];
        for j in all {
            let steps = store::steps(&cx.rows, &j.id).await?;
            out.push(json!({
                "id": j.id,
                "state": j.state,
                "ended_why": j.ended_why,
                "step": j.step,
                "steps": steps.len(),
                "sittings": j.sittings,
                // What the agent wrote and the person started: data.
                "request": j.request,
            }));
        }
        Ok(Outcome::result(json!(out)))
    })
}
