//! Long tasks (specs/023, ADR 0030): an errand an agent started in its
//! owner's chat, which the gateway works in bounded pieces after the
//! reply has ended.

pub mod store;
#[cfg(test)]
pub(crate) mod tests;

use crate::Gateway;
use serde_json::Value;
use store::{SUMMARY_MAX, Step};

/// A change's identity within a task: its method and its arguments. A
/// later call with the same digest is the same change (research R5).
pub fn digest(connector: &str, method: &str, args: &Value) -> String {
    sesh_core::util::sha256_hex(format!("{connector}.{method}\n{args}").as_bytes())
}

/// The status of a gated call's reply while the person hasn't decided
/// (specs/021).
const PENDING: u16 = 202;

/// Records one call as a step of the scheduled run or the task's piece
/// `agent` has in progress; nothing otherwise. `result` is what the agent
/// got: the result, or the refusal's or failure's status and message.
pub async fn record_step(
    gw: &Gateway,
    agent: &str,
    (connector, method, args): (&str, &str, &Value),
    result: Result<&Value, (u16, &str)>,
) {
    let Some(run) = gw.runs.of(agent) else {
        return;
    };
    let change = crate::connectors::effect(connector, method) == Some(sesh_core::Effect::Change);
    let (outcome, text) = match result {
        Ok(v) => ("ok", v.to_string()),
        // Asked of the person: only the request's id is kept.
        Err((PENDING, why)) => (
            "pending",
            why.rsplit_once("(request ")
                .map(|(_, id)| format!("request {}", id.trim_end_matches(')')))
                .unwrap_or_default(),
        ),
        // The gateway said no (4xx), or the call ran and failed.
        Err((status, why)) if status < 500 => ("refused", why.to_string()),
        Err((_, why)) => ("error", why.to_string()),
    };
    let step = Step {
        long_task: Some(run.long_task.clone()).filter(|t| !t.is_empty()),
        run: run.long_task.is_empty().then(|| run.task.clone()),
        piece: run.piece,
        at: crate::approvals::now(),
        connector: connector.into(),
        method: method.into(),
        effect: if change { "change" } else { "read" }.into(),
        outcome: outcome.into(),
        confirmed: change && result.is_ok() && crate::connectors::confirms(connector, method),
        digest: if change {
            digest(connector, method, args)
        } else {
            String::new()
        },
        summary: text.chars().take(SUMMARY_MAX).collect(),
        ..Step::default()
    };
    if gw.tasks.add_step(&step).await.is_err() {
        tracing::warn!(agent, "a step couldn't be recorded");
    }
}
