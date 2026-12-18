//! A wait step that looks (specs/093 FR-025, FR-026): one read on a
//! timer until it brings something.
//!
//! - A look is a run with no model: the core makes the step's one read
//!   as the agent's own call, through the gate and the kernel, so every
//!   rule on that read holds, and ends the run.
//! - A look whose result has something in it (the gate's `none` or
//!   `cut`) proves the step; the first part of what it brought is the
//!   step's note, shown on the job's page as outside data.
//! - A look that comes back empty or failed is no failed try: the next
//!   one is made after the feature's `look_minutes`. A look whose read
//!   asks the person waits for their answer; their no leaves the job
//!   stuck.
//! - A wait that nothing came for in `wait_days` leaves the job stuck.

use super::Limits;
use super::proof::{Proof, Why};
use super::source::{NOTE_MAX, cut, fail};
use super::store::{self, Job, Step};
use crate::core::cx::{AgentId, Cx, Refusal, RunId};
use crate::core::declare::Words;
use crate::core::runs::{Background, Due, End, Ended, Look, Posting, Waits};

/// Never read by a model: a look's run has none.
const LOOK_WORDS: Words = Words::new("A wait's look: one read, made by the gateway.");

/// Moves a wait step that looks: its look when one is due, `None`
/// while it waits.
pub async fn wait(cx: &Cx<'_>, l: &Limits, job: &Job, step: &Step) -> Result<Option<Due>, Refusal> {
    let Some(tool) = step.tool.clone() else {
        return Ok(None);
    };
    if let Some(run) = step.wait_run {
        match cx.waiting(RunId(run)).await? {
            // The read asked the person: their yes starts the next look.
            Waits::Pending | Waits::Answered => return Ok(None),
            // They said no, or never answered: it can't look without them.
            Waits::Settled => {
                fail(cx, l, job, step, Why::Declined, true).await?;
                return Ok(None);
            }
            Waits::No => store::waits(&cx.rows, &job.id, step.n, None).await?,
        }
    }
    match (step.began_at, step.wake_at) {
        // Its first look is made at once.
        (None, _) => store::began(&cx.rows, &job.id, step.n, cx.now, Some(cx.now)).await?,
        (Some(t), _) if cx.now - t >= l.wait_days * 86_400 => {
            fail(cx, l, job, step, Why::NoArrival, true).await?;
            return Ok(None);
        }
        (Some(_), Some(wake)) if wake > cx.now => return Ok(None),
        _ => {}
    }
    Ok(Some(Due {
        kind: Background::Job,
        id: job.id.clone(),
        agent: AgentId(job.agent.clone()),
        words: LOOK_WORDS,
        request: String::new(),
        chat: job.chat.clone(),
        look: Some(Look {
            tool,
            args: step.args.clone().unwrap_or_else(|| serde_json::json!({})),
        }),
    }))
}

/// A look's run ended: the step is proven by what it brought, or looks
/// again later.
pub async fn ended(
    cx: &Cx<'_>,
    l: &Limits,
    job: &Job,
    step: &Step,
    e: &Ended,
) -> Result<Posting, Refusal> {
    // The read asked the person something (a new site): their answer
    // starts the next look.
    if matches!(e.end, End::Waiting(_)) {
        store::waits(&cx.rows, &job.id, step.n, Some(e.run.0)).await?;
        return Ok(Posting::Post);
    }
    let calls = cx.job_calls(&job.id).await?;
    let last = calls.iter().rev().find(|c| c.run == e.run.0);
    let next = cx.now + l.look_minutes.max(1) * 60;
    match last {
        Some(c) if matches!(c.label.as_str(), "none" | "cut") => {
            let note = cut(c.held.as_deref().unwrap_or_default(), NOTE_MAX);
            store::proven(&cx.rows, &job.id, step.n, &Proof::Arrived, &note, cx.now).await?;
        }
        _ => store::looked(&cx.rows, &job.id, step.n, next, &step.note).await?,
    }
    Ok(Posting::Nothing)
}
