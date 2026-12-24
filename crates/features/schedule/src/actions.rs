//! Schedules' actions: one handler each, whichever surface reached it.
//!
//! - `propose` is the agent's, and only ever runs as the stored call of
//!   the person's yes, with where results go as the person chose it
//!   (`cx.chosen`): never from the arguments. It is checked before
//!   anyone is asked, and again when it runs.
//! - `cancel` is also the agent's, when the person asks it to: it always
//!   asks them, naming the schedule from its stored row (`about_cancel`),
//!   and offers no standing rule. On the card and by the operator it
//!   cancels at once (a gate applies only to an agent's change, d5).
//! - `pause`, `resume`, `extend`, `run`, `ring` and `hush`, and the
//!   person's notification settings, are the person's (on the card) and
//!   the operator's (commands): no tool.
//! - `nothing` is a scheduled run's "nothing worth telling this time".

use super::store::{self, Move, New, Schedule};
use super::trigger::{self, Asked, Day, Trigger};
use super::{LIST, Limits, limits, watch};
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use sesh_gateway_core::cards::model::words::{Slot, Time, TimeStyle};
use sesh_gateway_core::cx::{Actor, CardRef, Cx, Effect, Outcome, Refusal};
use sesh_gateway_core::declare::{Described, Words};
use sesh_gateway_core::input::NoArgs;
use sesh_gateway_core::notify::NotifySettings;
use sesh_gateway_core::runs::Tell;

type Run<'a> = BoxFuture<'a, Result<Outcome, Refusal>>;

/// The choice of where results go (`Prompt::choices`).
pub const WHERE: &str = "where";
/// The choice of whether its results may notify the person during their
/// quiet hours (`Prompt::choices`): unticked unless they tick it.
pub const RINGS: &str = "rings";

// -- Arguments ----------------------------------------------------------------

/// `propose`'s arguments: a name, what it does (the request, or one of
/// the owner's recipes by name) and one of three triggers
/// (`every_minutes`; `at` with `days`; `watch` with `every_minutes`).
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Propose {
    #[schemars(length(min = 1, max = 60))]
    pub title: String,
    /// What you will be asked each time, written to make sense with nobody
    /// present.
    #[schemars(length(min = 1, max = 2000))]
    pub request: Option<String>,
    /// In place of `request`: one of your owner's recipes, by name, to start each time.
    #[schemars(length(min = 1, max = 60))]
    pub recipe: Option<String>,
    /// Run every this many minutes; with `watch`, check the page this often.
    #[schemars(range(min = 1, max = 10080))]
    pub every_minutes: Option<u32>,
    /// Run at this local time of day, like 07:00.
    #[schemars(length(min = 1, max = 40))]
    pub at: Option<String>,
    /// With `at`: the days it runs on (every day if left out).
    #[schemars(length(max = 7))]
    pub days: Option<Vec<Day>>,
    /// Run only when this public web page's text changes.
    #[schemars(length(min = 1, max = 2000))]
    pub watch: Option<String>,
    /// The last day it runs, like 2026-12-31.
    #[schemars(length(min = 1, max = 40))]
    pub ends: Option<String>,
}

/// One schedule, by its id.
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
    /// Also the cancelled and ended ones.
    #[serde(default)]
    pub all: bool,
    /// Also what each one asks.
    #[serde(default)]
    pub full: bool,
}

/// The person's notification settings.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Notifications {
    /// When quiet hours start, like 22:00; empty for none.
    #[schemars(length(max = 40))]
    #[serde(default)]
    pub quiet_from: String,
    /// When they end, like 07:00; empty for none.
    #[schemars(length(max = 40))]
    #[serde(default)]
    pub quiet_to: String,
    /// The most notifications of results a day.
    #[schemars(range(min = 0, max = 1000))]
    pub daily_max: i32,
    /// Whether results notify at all.
    pub results_on: bool,
}

// -- Words ----------------------------------------------------------------------

const ONLY_ON_YES: Words =
    Words::new("A schedule is made only by your owner's approval; nothing was made.");
const PAST: Words = Words::new("ends must be a date still to come; nothing was proposed.");
const BAD_DATE: Words = Words::new("ends must be a date like 2026-12-31; nothing was proposed.");
const UNLINKED: Words = Words::new(
    "Your owner isn't linked to their chat account yet, so results would have nowhere to go; \
the operator links them with sesh user link. Nothing was proposed.",
);
const ONE_WHAT: Words = Words::new(
    "A schedule needs a title and either a request or a recipe, not both; nothing was proposed.",
);
const NO_RECIPE: Words =
    Words::new("Your owner has no recipe with that name; nothing was proposed.");
const NOT_LIVE: Words = Words::new("That schedule has ended; nothing was changed.");
const NOT_PAUSED: Words = Words::new("That schedule isn't paused; nothing was changed.");
const NOT_ACTIVE: Words = Words::new("That schedule isn't running; nothing was changed.");
const AT_LIMIT: Words =
    Words::new("That schedule already ends as late as it may; nothing was changed.");

fn full(n: i64) -> Refusal {
    Refusal::Conflict(Words::fill(
        "Your owner has {} schedules already, the most they may; nothing was proposed.",
        vec![Slot::Num(n)],
    ))
}

/// A time as the agent reads it: local, in the household's time zone.
pub fn local(cx: &Cx<'_>, t: i64) -> String {
    jiff::Timestamp::from_second(t)
        .map(|ts| {
            ts.to_zoned_datetime(cx.time_zone())
                .strftime("%A %-d %B %Y, %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

// -- Propose --------------------------------------------------------------------

/// A proposal as the gateway reads it.
pub struct Read {
    pub name: String,
    /// Empty with a recipe.
    pub request: String,
    pub recipe: Option<String>,
    pub trigger: Trigger,
    pub ends_at: i64,
}

/// Reads and checks a proposal: before anyone is asked, and again when the
/// person's yes runs it. Nothing is written.
async fn read(cx: &Cx<'_>, l: &Limits, a: &Propose) -> Result<Read, Refusal> {
    let name = a.title.trim();
    let request = a.request.as_deref().map(str::trim).unwrap_or_default();
    let recipe = a.recipe.as_deref().map(str::trim).unwrap_or_default();
    // What it does is words or a recipe's name: one of the two (FR-040).
    if name.is_empty() || request.is_empty() == recipe.is_empty() {
        return Err(Refusal::Invalid(ONE_WHAT));
    }
    let trigger = Trigger::of(
        Asked {
            every_minutes: a.every_minutes,
            at: a.at.as_deref(),
            days: a.days.as_deref(),
            watch: a.watch.as_deref(),
        },
        l.min_minutes,
    )
    .map_err(Refusal::Invalid)?;
    let latest = cx.now + l.max_days * 86_400;
    let ends_at = match &a.ends {
        None => latest,
        Some(d) => {
            let end = trigger::end_of_day(d, &cx.time_zone()).ok_or(Refusal::Invalid(BAD_DATE))?;
            if end <= cx.now {
                return Err(Refusal::Invalid(PAST));
            }
            end.min(latest)
        }
    };
    if let Some(url) = trigger.watched() {
        watch::address_ok(url).await.map_err(Refusal::Invalid)?;
    }
    if !cx.owner_linked() {
        return Err(Refusal::Invalid(UNLINKED));
    }
    let n = store::live_count(&cx.rows).await?;
    if n >= l.max_per_owner {
        return Err(full(l.max_per_owner));
    }
    // A recipe is the owner's own, by its name: one that isn't there is
    // refused before anyone is asked.
    if !recipe.is_empty() && !cx.runs()?.known(recipe).await? {
        return Err(Refusal::Invalid(NO_RECIPE));
    }
    Ok(Read {
        name: name.to_string(),
        request: request.to_string(),
        recipe: (!recipe.is_empty()).then(|| recipe.to_string()),
        trigger,
        ends_at,
    })
}

/// `propose`'s check, before anyone is asked (L-APR-057).
pub fn check_propose<'a>(cx: &'a mut Cx<'_>, a: Propose) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        let l = limits(cx);
        read(cx, &l, &a).await.map(|_| ())
    })
}

/// `schedule.propose`: made only by the person's yes, with the chat they
/// chose for its results. The card about it rides on the reply.
pub fn propose<'a>(cx: &'a mut Cx<'_>, a: Propose) -> Run<'a> {
    Box::pin(async move {
        let Some(chosen) = cx.chosen.clone() else {
            return Err(Refusal::Invalid(ONLY_ON_YES));
        };
        let Actor::Agent { agent, .. } = cx.actor else {
            return Err(Refusal::Invalid(ONLY_ON_YES));
        };
        let l = limits(cx);
        let p = read(cx, &l, &a).await?;
        let id = sesh_core::util::random_hex(16).map_err(|_| {
            Refusal::Unavailable(Words::new("No id could be made; nothing was made."))
        })?;
        let next = p.trigger.next_after(cx.now, &cx.time_zone());
        let chat = chosen.post_in(WHERE);
        store::insert(
            &cx.rows,
            &New {
                id: &id,
                agent: &agent.0,
                name: &p.name,
                request: &p.request,
                trigger: &p.trigger,
                recipe: p.recipe.as_deref(),
                chat: chat.as_deref(),
                next_run_at: next,
                ends_at: p.ends_at,
                rings: chosen.flag(RINGS),
                now: cx.now,
            },
        )
        .await?;
        Ok(Outcome::with(
            json!({
                "id": id,
                "name": p.name,
                "runs": p.trigger.words(),
                "next_run": local(cx, next),
                "ends": local(cx, p.ends_at),
                "note": "Approved and set up. The card on your reply shows your owner the schedule; a short reply is enough.",
            }),
            vec![Effect::Show(CardRef::about(LIST, id))],
        ))
    })
}

// -- Reads ------------------------------------------------------------------------

fn schedule_json(cx: &Cx<'_>, s: &Schedule, full: bool) -> Value {
    let mut v = json!({
        "id": s.id,
        "name": s.name,
        "runs": s.trigger.as_ref().map(Trigger::words),
        "next_run": s.next_run_at.map(|t| local(cx, t)),
        "ends": local(cx, s.ends_at),
        "state": s.state,
        "paused_why": s.paused_why,
        "skipped": s.skipped,
        "notifies_in_quiet_hours": s.rings,
    });
    if full {
        // What the agent wrote and the person approved: data, like any
        // stored text.
        v["request"] = json!(s.request);
        v["recipe"] = json!(s.recipe);
        v["watches"] = json!(s.trigger.as_ref().and_then(Trigger::watched));
    }
    v
}

/// `schedule.list` (and `sesh schedule list <owner>`): the owner's
/// schedules; what each asks only with `full`.
pub fn list<'a>(cx: &'a mut Cx<'_>, a: List) -> Run<'a> {
    Box::pin(async move {
        let all = store::list(&cx.rows, a.all).await?;
        Ok(Outcome::result(json!(
            all.iter()
                .map(|s| schedule_json(cx, s, a.full))
                .collect::<Vec<_>>()
        )))
    })
}

/// `schedule.show`: the person's card, and what it shows (each schedule's
/// id, name, state and next run). A read, never refused for where it is
/// made: the core says where the card went.
pub fn show<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> Run<'a> {
    Box::pin(async move {
        let all = store::list(&cx.rows, false).await?;
        let rows = all
            .iter()
            .map(|s| {
                json!({
                    "id": s.id,
                    "name": s.name,
                    "state": s.state,
                    "next_run": s.next_run_at.map(|t| local(cx, t)),
                })
            })
            .collect();
        Ok(Outcome::with(
            sesh_gateway_core::shown::summary(vec![("schedules", rows)], &[]),
            vec![Effect::Show(CardRef::of(LIST))],
        ))
    })
}

/// `schedule.nothing`: in a scheduled run, nothing is posted this time and
/// nobody is notified; anywhere else it does nothing and says so.
pub fn nothing<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> Run<'a> {
    Box::pin(async move {
        match &cx.run {
            Some(r) if r.started_by.as_deref() == Some(super::SCHEDULE.id) => {
                store::quiet(&cx.rows, r.id.0).await?;
                Ok(Outcome::result(json!({"noted": true})))
            }
            _ => Ok(Outcome::result(json!({
                "noted": false,
                "why": "no scheduled run is in progress; this does nothing here",
            }))),
        }
    })
}

// -- The person's and the operator's ------------------------------------------------

/// Who did it, as the schedule keeps it.
fn by(cx: &Cx<'_>) -> &'static str {
    match cx.actor {
        Actor::Operator { .. } => "operator",
        _ => "person",
    }
}

/// What the person is told in the chat when the operator changes their
/// schedule (the person's own change on the card is not a note).
async fn tell_if_operator(cx: &Cx<'_>, s: &Schedule, words: Words) -> Result<(), Refusal> {
    if !matches!(cx.actor, Actor::Operator { .. }) {
        return Ok(());
    }
    if cx.agent_shown(&s.agent).is_none() {
        return Ok(());
    }
    cx.tell(Tell {
        agent: sesh_gateway_core::cx::AgentId(s.agent.clone()),
        chat: s.chat.clone(),
        words,
        card: Some(CardRef::about(LIST, s.id.clone())),
        notify: false,
    })
    .await
}

async fn known(cx: &Cx<'_>, id: &str) -> Result<Schedule, Refusal> {
    store::get(&cx.rows, id).await?.ok_or(Refusal::NotFound)
}

pub fn pause<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    Box::pin(async move {
        let s = known(cx, &a.id).await?;
        let why = by(cx);
        let Some(s) = store::change(&cx.rows, &s.id, Move::Pause(why)).await? else {
            return Err(Refusal::Conflict(NOT_ACTIVE));
        };
        tell_if_operator(
            cx,
            &s,
            Words::new("The operator paused this schedule. It won't run until it is resumed."),
        )
        .await?;
        Ok(Outcome::result(json!({"id": s.id, "state": s.state})).saying(Words::new("Paused.")))
    })
}

pub fn resume<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    Box::pin(async move {
        let s = known(cx, &a.id).await?;
        let next = s
            .trigger
            .as_ref()
            .map(|t| t.next_after(cx.now, &cx.time_zone()))
            .unwrap_or(cx.now);
        let Some(s) = store::change(&cx.rows, &s.id, Move::Resume { next_run_at: next }).await?
        else {
            return Err(Refusal::Conflict(NOT_PAUSED));
        };
        tell_if_operator(
            cx,
            &s,
            Words::new("The operator resumed this schedule. It runs again from its next time."),
        )
        .await?;
        Ok(Outcome::result(json!({"id": s.id, "state": s.state}))
            .saying(Words::new("Resumed. It runs again from its next time.")))
    })
}

/// `extend`: the end moves on by the schedule's own period, never past
/// the operator's limit from now and never earlier; nothing else changes.
pub fn extend<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    Box::pin(async move {
        let l = limits(cx);
        let s = known(cx, &a.id).await?;
        if !s.live() {
            return Err(Refusal::Conflict(NOT_LIVE));
        }
        let to = (s.ends_at + s.period_secs).min(cx.now + l.max_days * 86_400);
        if !store::extend(&cx.rows, &s.id, to).await? {
            return Err(Refusal::Conflict(AT_LIMIT));
        }
        tell_if_operator(
            cx,
            &s,
            Words::fill(
                "The operator extended this schedule: it now ends {}.",
                vec![Slot::Time(Time::new(to, TimeStyle::DateTime))],
            ),
        )
        .await?;
        Ok(
            Outcome::result(json!({"id": s.id, "ends": local(cx, to)})).saying(Words::fill(
                "Extended: it now ends {}.",
                vec![Slot::Time(Time::new(to, TimeStyle::DateTime))],
            )),
        )
    })
}

/// `cancel`'s check, before the person is asked about an agent's call:
/// the schedule is the owner's and has not ended.
pub fn check_cancel<'a>(cx: &'a mut Cx<'_>, a: ById) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        if known(cx, &a.id).await?.live() {
            Ok(())
        } else {
            Err(Refusal::Conflict(NOT_LIVE))
        }
    })
}

/// What an agent's `cancel` asks about: the schedule's stored name and the
/// request the person approved, read from its row, never from the call.
pub fn about_cancel<'a>(
    cx: &'a mut Cx<'_>,
    a: ById,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let s = known(cx, &a.id).await?;
        let mut out = vec![
            Described {
                label: Words::new("Schedule"),
                value: s.name.clone(),
                kind: sesh_gateway_core::declare::Shows::Name,
            },
            match &s.recipe {
                Some(r) => Described {
                    label: Words::new("Each time, it starts your recipe"),
                    value: r.clone(),
                    kind: sesh_gateway_core::declare::Shows::Line,
                },
                None => Described {
                    label: Words::new("Each time, your agent is asked"),
                    value: s.request.clone(),
                    kind: sesh_gateway_core::declare::Shows::Quote,
                },
            },
        ];
        if let Some(t) = &s.trigger {
            out.push(Described {
                label: Words::new("Runs"),
                value: t.words(),
                kind: sesh_gateway_core::declare::Shows::Runs,
            });
        }
        Ok(out)
    })
}

/// `cancel`: it never runs again; a run of it in progress or queued is
/// cancelled with it. An agent's call gets here only with the person's
/// yes.
pub fn cancel<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    Box::pin(async move {
        let s = known(cx, &a.id).await?;
        let Some(s) = store::change(&cx.rows, &s.id, Move::Cancel(by(cx))).await? else {
            return Err(Refusal::Conflict(NOT_LIVE));
        };
        cx.cancel_runs(&s.id).await?;
        tell_if_operator(
            cx,
            &s,
            Words::new("The operator cancelled this schedule. It won't run again."),
        )
        .await?;
        Ok(Outcome::result(json!({"id": s.id, "state": s.state}))
            .saying(Words::new("Cancelled. It won't run again.")))
    })
}

/// `ring` and `hush`: whether a live schedule's results may notify the
/// person during their quiet hours.
fn rings<'a>(cx: &'a mut Cx<'_>, a: ById, on: bool) -> Run<'a> {
    Box::pin(async move {
        let s = known(cx, &a.id).await?;
        if !store::set_rings(&cx.rows, &s.id, on).await? {
            return Err(Refusal::Conflict(NOT_LIVE));
        }
        let (said, told) = if on {
            (
                "It may now notify you during quiet hours.",
                "The operator let this schedule notify you during quiet hours.",
            )
        } else {
            (
                "Its results now wait for your quiet hours to end.",
                "The operator made this schedule's results wait for your quiet hours to end.",
            )
        };
        tell_if_operator(cx, &s, Words::new(told)).await?;
        Ok(Outcome::result(json!({"id": s.id, "rings": on})).saying(Words::new(said)))
    })
}

pub fn ring<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    rings(cx, a, true)
}

pub fn hush<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    rings(cx, a, false)
}

/// `run` (the operator's): a run now, whatever the time; its next time
/// stays as it is.
pub fn run_now<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    Box::pin(async move {
        let s = known(cx, &a.id).await?;
        if !store::ask_run(&cx.rows, &s.id).await? {
            return Err(Refusal::Conflict(NOT_ACTIVE));
        }
        Ok(Outcome::result(
            json!({"id": s.id, "run": "at the scheduler's next pass"}),
        ))
    })
}

/// `notifications`: the person's notification settings.
pub fn notifications<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> Run<'a> {
    Box::pin(async move {
        let s = cx.notify_settings().await?;
        Ok(Outcome::result(json!({
            "quiet_from": s.quiet_from,
            "quiet_to": s.quiet_to,
            "daily_max": s.daily_max,
            "results_on": s.results_on,
        })))
    })
}

/// `set_notifications`: quiet hours (both times, or neither), the daily
/// limit and whether results notify; a malformed value changes nothing.
pub fn set_notifications<'a>(cx: &'a mut Cx<'_>, a: Notifications) -> Run<'a> {
    Box::pin(async move {
        let s = NotifySettings {
            quiet_from: a.quiet_from.trim().to_string(),
            quiet_to: a.quiet_to.trim().to_string(),
            daily_max: a.daily_max,
            results_on: a.results_on,
        };
        cx.set_notify_settings(&s).await?;
        Ok(Outcome::result(json!({"saved": true})).saying(Words::new("Saved.")))
    })
}
