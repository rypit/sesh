//! Goals' actions: one handler each, whichever surface reached it.
//!
//! - `start` is the agent's, in its owner's chat only (the kernel refuses
//!   it in any other run), and asks the person first, the request on the
//!   card (specs/071); a goal grants nothing, so every change its runs
//!   make asks as it would in the chat.
//! - `checkpoint` is a goal's run's "not finished yet"; `status` reads.
//! - `cancel` and `list` are the person's (on the card) and the
//!   operator's: no tool.

use super::store::{self, Goal, New};
use super::{LIST, Limits, limits};
use crate::core::cards::model::words::Slot;
use crate::core::cx::{Actor, AgentId, CardRef, Cx, Effect, Outcome, Refusal};
use crate::core::declare::Words;
use crate::core::runs::{Background, Came, SourceKind, Status, Tell};
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

type Run<'a> = BoxFuture<'a, Result<Outcome, Refusal>>;

// -- Arguments ----------------------------------------------------------------

/// `start`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Start {
    /// What the person will call it.
    #[schemars(length(min = 1, max = 60))]
    pub title: String,
    /// The whole errand, written so it makes sense later with nobody
    /// present.
    #[schemars(length(min = 1, max = 2000))]
    pub request: String,
}

/// `checkpoint`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    /// What remains, in your own words.
    #[schemars(length(min = 1, max = 500))]
    pub next: String,
}

/// `status`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Which {
    /// One goal; all of them if left out.
    #[schemars(length(min = 1, max = 64))]
    pub id: Option<String>,
}

/// One goal, by its id.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ById {
    #[schemars(length(min = 1, max = 64))]
    pub id: String,
}

/// `list`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct List {
    /// Also each one's title and request.
    #[serde(default)]
    pub full: bool,
}

// -- Words --------------------------------------------------------------------

const EMPTY: Words = Words::new("A goal needs a title and a request; nothing was started.");
const UNLINKED: Words = Words::new(
    "Your owner isn't linked to their chat account yet, so a result would have nowhere to go; \
the operator links them with sesh user link. Nothing was started.",
);
const NOT_LIVE: Words = Words::new("That goal has ended; nothing was changed.");
/// What the agent is told when its goal started: the card says so.
pub const STARTED: &str = "Started. The card on your reply shows your owner the goal: it \
carries on in the background, and its result will be posted in the chat. Don't describe, link \
to or repeat the card: a short reply is enough. Answer anything else they asked.";

fn full(n: i64) -> Refusal {
    Refusal::Conflict(Words::fill(
        "Your owner has {} goals in progress already, the most they may; nothing was started.",
        vec![Slot::Num(n)],
    ))
}

/// A goal's status line, from its state and the record of its runs
/// alone (L-RUN-038): only a finished goal says "Finished".
pub fn status_line(g: &Goal, s: &Status) -> Words {
    let nothing = matches!(s.came, Came::Nothing | Came::Prepared);
    Words::new(match (g.state.as_str(), s.came) {
        ("done", _) => s.headline(&crate::core::runs::End::Finished),
        ("due" | "waiting", Came::Nothing) => "Nothing has been changed yet",
        (_, _) if !g.live() && nothing => "Nothing was changed",
        _ => s.headline(&crate::core::runs::End::Finished),
    })
}

// -- Start --------------------------------------------------------------------

async fn checked(cx: &Cx<'_>, l: &Limits, a: &Start) -> Result<(String, String), Refusal> {
    let (title, request) = (a.title.trim(), a.request.trim());
    if title.is_empty() || request.is_empty() {
        return Err(Refusal::Invalid(EMPTY));
    }
    if !cx.owner_linked() {
        return Err(Refusal::Invalid(UNLINKED));
    }
    if store::live_count(&cx.rows).await? >= l.max_per_owner {
        return Err(full(l.max_per_owner));
    }
    Ok((title.to_string(), request.to_string()))
}

/// `goal.start`'s check, before the person is asked: a title and a
/// request, a linked owner, room under the cap.
pub fn check_start<'a>(cx: &'a mut Cx<'_>, a: Start) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        let l = limits(cx);
        checked(cx, &l, &a).await.map(|_| ())
    })
}

/// `goal.start`: in the owner's chat, a goal the core works in runs until
/// it ends. Its card rides on the reply and says it started; the agent is
/// told so, and that a short reply is enough. Nothing is stored when it
/// is refused.
pub fn start<'a>(cx: &'a mut Cx<'_>, a: Start) -> Run<'a> {
    Box::pin(async move {
        let l = limits(cx);
        let Actor::Agent { agent, .. } = cx.actor else {
            return Err(Refusal::Invalid(Words::new(
                "Only an agent starts a goal, in its owner's chat.",
            )));
        };
        let (title, request) = checked(cx, &l, &a).await?;
        let id = sesh_core::util::random_hex(16).map_err(|_| {
            Refusal::Unavailable(Words::new("No id could be made; nothing was started."))
        })?;
        // The chat it was started in: the run's own, if it is a stored one.
        let chat = cx.run.as_ref().and_then(|r| r.chat.clone());
        store::insert(
            &cx.rows,
            &New {
                id: &id,
                agent: &agent.0,
                title: &title,
                request: &request,
                chat: chat.as_deref(),
                deadline: cx.now + l.max_hours * 3600,
                now: cx.now,
            },
        )
        .await?;
        Ok(Outcome::with(
            json!({"id": id, "state": "due", "note": STARTED}),
            vec![Effect::Show(CardRef::about(LIST, id))],
        ))
    })
}

/// `goal.checkpoint`: in a goal's run, the goal isn't finished: `next`
/// is what remains, and its next run is due. Anywhere else it does
/// nothing and says so.
pub fn checkpoint<'a>(cx: &'a mut Cx<'_>, a: Checkpoint) -> Run<'a> {
    Box::pin(async move {
        let next = a.next.trim();
        match &cx.run {
            Some(r) if r.kind == SourceKind::Goal && !next.is_empty() => {
                store::checkpoint(&cx.rows, r.id.0, next).await?;
                Ok(Outcome::result(json!({"noted": true})))
            }
            _ => Ok(Outcome::result(json!({
                "noted": false,
                "why": "no goal's run is in progress; this does nothing here",
            }))),
        }
    })
}

// -- Reads ----------------------------------------------------------------------

async fn goal_json(cx: &Cx<'_>, g: &Goal, title: bool) -> Result<Value, Refusal> {
    let s = cx.record_status(Background::Goal, &g.id).await?;
    let mut v = json!({
        "id": g.id,
        "state": g.state,
        "status": status_line(g, &s).text(),
        "waiting_for_owner": g.state == "waiting",
        "runs": g.runs,
        "started": g.created_at,
        "ended": g.ended_at,
    });
    if title {
        // What the agent wrote: data, like any stored text.
        v["title"] = json!(g.title);
        v["request"] = json!(g.request);
    }
    Ok(v)
}

/// The most goals listed.
pub const SHOWN: i64 = 20;

/// `goal.status`: the owner's goals (those in progress, then the newest
/// ended), or one; each with its status line from the record.
pub fn status<'a>(cx: &'a mut Cx<'_>, a: Which) -> Run<'a> {
    Box::pin(async move {
        if let Some(id) = &a.id {
            let g = store::get(&cx.rows, id).await?.ok_or(Refusal::NotFound)?;
            return Ok(Outcome::result(
                json!({"goal": goal_json(cx, &g, true).await?}),
            ));
        }
        let mut out = vec![];
        for g in store::list(&cx.rows, SHOWN).await? {
            out.push(goal_json(cx, &g, true).await?);
        }
        Ok(Outcome::result(json!({"goals": out})))
    })
}

/// `list` (the operator's): the owner's goals; titles and requests only
/// with `full`.
pub fn list<'a>(cx: &'a mut Cx<'_>, a: List) -> Run<'a> {
    Box::pin(async move {
        let mut out = vec![];
        for g in store::list(&cx.rows, SHOWN).await? {
            out.push(goal_json(cx, &g, a.full).await?);
        }
        Ok(Outcome::result(json!(out)))
    })
}

/// `cancel`: the goal does nothing more; a run of it in progress changes
/// nothing afterwards and is followed by none, and an ask it waits on is
/// withdrawn. The operator's cancel is told to the person.
pub fn cancel<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    Box::pin(async move {
        let g = store::get(&cx.rows, &a.id)
            .await?
            .ok_or(Refusal::NotFound)?;
        let by = match cx.actor {
            Actor::Operator { .. } => "operator",
            _ => "person",
        };
        let Some(g) = store::end(&cx.rows, &g.id, "cancelled", by, None, cx.now).await? else {
            return Err(Refusal::Conflict(NOT_LIVE));
        };
        cx.cancel_runs(Background::Goal, &g.id).await?;
        if by == "operator" && cx.agent_shown(&g.agent).is_some() {
            cx.tell(Tell {
                agent: AgentId(g.agent.clone()),
                chat: g.chat.clone(),
                words: Words::new("The operator cancelled this goal. It does nothing more."),
                card: Some(CardRef::about(LIST, g.id.clone())),
                notify: false,
            })
            .await?;
        }
        Ok(Outcome::result(json!({"id": g.id, "state": g.state}))
            .saying(Words::new("Cancelled. It does nothing more.")))
    })
}
