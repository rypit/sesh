//! Schedules' actions: one handler each, whichever surface reached it.
//!
//! - `propose` is the agent's, and only ever runs as the stored call of
//!   the person's yes, with where results go as the person chose it
//!   (`cx.chosen`): never from the arguments. It is checked before
//!   anyone is asked, and again when it runs. The yes writes the
//!   schedule's file in the person's `schedules/` folder and its row,
//!   which keeps that file's version (specs/108 US7).
//! - `edit` is the agent's too: one find-and-replace in a schedule's
//!   file, put to the person every time with what it takes out, what it
//!   puts in and its next times after the change. Their yes writes the
//!   new version and moves the row to it; nothing else changes what a
//!   schedule does or when.
//! - `cancel` is also the agent's, when the person asks it to: it always
//!   asks them, naming the schedule from its stored row (`about_cancel`),
//!   and offers no standing rule. On the card and by the operator it
//!   cancels at once (a gate applies only to an agent's change, d5).
//! - `pause`, `resume`, `extend`, `run`, `ring` and `hush`, and the
//!   person's notification settings, are the person's (on the card) and
//!   the operator's (commands): no tool.
//! - `nothing` is a scheduled run's "nothing worth telling this time".

use super::file::{self, Def, Parts};
use super::store::{self, Move, New, Schedule};
use super::when::{self, When};
use super::{LIST, Limits, limits, watch};
use crate::core::cards::model::words::{Slot, Time, TimeStyle};
use crate::core::cx::{Actor, CardRef, Cx, Effect, Outcome, Refusal};
use crate::core::declare::{Described, Shows, Words};
use crate::core::folders::{Write, paths, replaced};
use crate::core::input::NoArgs;
use crate::core::notify::NotifySettings;
use crate::core::runs::{Background, SourceKind, Tell};
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

type Run<'a> = BoxFuture<'a, Result<Outcome, Refusal>>;

/// The choice of where results go (`Prompt::choices`).
pub const WHERE: &str = "where";
/// The choice of whether its results may notify the person during their
/// quiet hours (`Prompt::choices`): unticked unless they tick it.
pub const RINGS: &str = "rings";

// -- Arguments ----------------------------------------------------------------

/// `propose`'s arguments: a name, what it does (the request, or one of
/// the owner's skills by name) and when (a systemd calendar line).
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Propose {
    #[schemars(length(min = 1, max = 60))]
    pub title: String,
    /// What you are asked each time, written to make sense with nobody present.
    #[schemars(length(min = 1, max = 2000))]
    pub request: Option<String>,
    /// Or a skill of your owner's to start each time, by name.
    #[schemars(length(min = 1, max = 60))]
    pub skill: Option<String>,
    /// A systemd calendar line in your owner's time: Mon..Fri 07:00, *:0/30 (every half hour), 2026-12-24 09:00 (once).
    #[schemars(length(min = 1, max = 120))]
    pub when: String,
    /// A public web page: run only if its text changed.
    #[schemars(length(min = 1, max = 2000))]
    pub watch: Option<String>,
    /// Its last day, like 2026-12-31.
    #[schemars(length(min = 1, max = 40))]
    pub ends: Option<String>,
}

/// `edit`'s arguments.
#[derive(Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    #[schemars(length(min = 1, max = 64))]
    pub id: String,
    #[schemars(length(min = 1, max = 64))]
    pub version: String,
    #[schemars(length(min = 1, max = 4000))]
    pub find: String,
    #[schemars(length(min = 0, max = 4000))]
    pub replace: String,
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
    /// Also those cancelled or ended.
    #[serde(default)]
    pub all: bool,
    /// Also what each asks, its file's text and version.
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
    "A schedule needs a title and either a request or a skill, not both; nothing was proposed.",
);
const NO_SKILL: Words = Words::new("Your owner has no skill with that name; nothing was changed.");
const NAME_TAKEN: Words = Words::new(
    "Your owner has a schedule with that name already. Choose another title; nothing was proposed.",
);
const TOO_LATE: Words =
    Words::new("when names no time before the schedule ends; nothing was changed.");
const STALE: Words = Words::new(
    "The schedule changed since you read it, so nothing was changed. Read it again with schedule.list full.",
);
const NOT_APPROVED: Words = Words::new(
    "That schedule's file isn't the one your owner approved, so it can't be changed or run. Your owner cancels it and sets it up again; nothing was changed.",
);
const NO_FILE: Words = Words::new(
    "With that change the schedule's file would no longer read (name, when, tz, and a request or a skill); nothing was changed.",
);
const RENAMED: Words = Words::new(
    "A schedule's name can't be changed; nothing was changed. Propose one under the new name.",
);
const ONLY_ON_YES_EDIT: Words =
    Words::new("A schedule is changed only by your owner's approval; nothing was changed.");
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

// -- A schedule's file ---------------------------------------------------------

/// The household's time zone by its name, as a file's `tz:` writes it.
fn zone(cx: &Cx<'_>) -> String {
    cx.time_zone().iana_name().unwrap_or("UTC").to_string()
}

fn digest_of(slug: &str) -> String {
    paths::digest(&format!("{}/{}", file::TOP, file::path(slug)))
}

/// What the version of its file a schedule's row names says: the
/// definition the person approved, read from the folder's history
/// whether or not the file is still there. `None` when it can't be read.
pub(super) async fn def_of(cx: &Cx<'_>, s: &Schedule) -> Result<Option<Def>, Refusal> {
    Ok(cx
        .folder()
        .kept(file::TOP, &s.version)
        .await?
        .as_deref()
        .and_then(file::read))
}

/// A schedule's approved definition, where its file is, and whether the
/// folder holds that file at the version the person approved.
pub(super) struct Loaded {
    pub def: Option<Def>,
    /// Its file's path under `schedules/`, when the approved version
    /// names the file the row is for.
    pub path: Option<String>,
    /// The folder's file is the approved version: only then does it
    /// fire, or change.
    pub current: bool,
}

pub(super) async fn load(cx: &Cx<'_>, s: &Schedule) -> Result<Loaded, Refusal> {
    let def = def_of(cx, s).await?;
    let path = def
        .as_ref()
        .map(|d| file::path(&file::slug(&d.name)))
        .filter(|p| paths::digest(&format!("{}/{p}", file::TOP)) == s.path_digest);
    let current = match &path {
        Some(p) => cx
            .folder()
            .read(file::TOP, p)
            .await?
            .is_some_and(|t| t.version == s.version),
        None => false,
    };
    Ok(Loaded { def, path, current })
}

/// A schedule's file is taken out of the folder: it was cancelled, it
/// ended, or its one time came (FR-047). Its row keeps the version.
pub(super) async fn file_goes(cx: &Cx<'_>, s: &Schedule, action: &str) -> Result<(), Refusal> {
    if let Some(p) = load(cx, s).await?.path {
        cx.folder().remove(action, file::TOP, &p).await?;
    }
    Ok(())
}

/// The next three times of `def` after `from`, none past `ends_at`.
pub(super) fn next_three(def: &Def, from: i64, ends_at: i64) -> Vec<i64> {
    def.upcoming(from, 3)
        .into_iter()
        .filter(|t| *t <= ends_at)
        .collect()
}

/// Whether `times` are two or more at one time of day in `def`'s zone:
/// then the words for when it runs say the time, and a card needs only
/// the days.
pub(super) fn one_clock(def: &Def, times: &[i64]) -> bool {
    let clock = |t: i64| {
        jiff::Timestamp::from_second(t)
            .ok()
            .map(|ts| ts.to_zoned_datetime(def.tz.clone()).datetime().time())
    };
    times.len() > 1 && times.windows(2).all(|w| clock(w[0]) == clock(w[1]))
}

/// When a schedule runs, and its next three times: what its cards say.
fn runs(cx: &Cx<'_>, def: &Def, ends_at: i64) -> Vec<Described> {
    let next = next_three(def, cx.now, ends_at);
    vec![
        Described {
            label: Words::new("Runs"),
            value: def.when.words(),
            kind: Shows::Runs,
        },
        Described {
            label: Words::new("Next"),
            value: next
                .iter()
                .map(|t| t.to_string())
                .collect::<Vec<_>>()
                .join(","),
            kind: if one_clock(def, &next) {
                Shows::Days
            } else {
                Shows::Times
            },
        },
    ]
}

/// A definition checked as a schedule's: its times come no closer than
/// the operator's shortest interval and one comes before it ends, its
/// watched page is on the public internet, and its skill is the
/// owner's.
async fn sound(cx: &Cx<'_>, l: &Limits, def: &Def, ends_at: i64) -> Result<i64, Refusal> {
    def.when
        .checked(cx.now, &def.tz, l.min_minutes)
        .map_err(Refusal::Invalid)?;
    let next = def
        .next_after(cx.now)
        .ok_or(Refusal::Invalid(when::NEVER))?;
    if next > ends_at {
        return Err(Refusal::Invalid(TOO_LATE));
    }
    if let Some(url) = &def.watch {
        watch::address_ok(url).await.map_err(Refusal::Invalid)?;
    }
    if let Some(skill) = &def.skill
        && !cx.work_known(skill).await?
    {
        return Err(Refusal::Invalid(NO_SKILL));
    }
    Ok(next)
}

// -- Propose --------------------------------------------------------------------

/// A proposal as the gateway reads it.
pub struct Read {
    /// Its file's name, made from its title.
    pub slug: String,
    /// Its file, whole.
    pub text: String,
    pub def: Def,
    pub next: i64,
    pub ends_at: i64,
}

/// Reads and checks a proposal: before anyone is asked, and again when the
/// person's yes runs it. Nothing is written.
async fn read(cx: &Cx<'_>, l: &Limits, a: &Propose) -> Result<Read, Refusal> {
    let name = a.title.trim();
    let request = a.request.as_deref().map(str::trim).unwrap_or_default();
    let skill = a.skill.as_deref().map(str::trim).unwrap_or_default();
    // What it does is words or a skill's name: one of the two.
    if name.is_empty() || request.is_empty() == skill.is_empty() {
        return Err(Refusal::Invalid(ONE_WHAT));
    }
    // Said first for a line that is none, in its own words.
    When::parse(&a.when).map_err(Refusal::Invalid)?;
    let latest = cx.now + l.max_days * 86_400;
    let ends_at = match &a.ends {
        None => latest,
        Some(d) => {
            let end = end_of_day(d, &cx.time_zone()).ok_or(Refusal::Invalid(BAD_DATE))?;
            if end <= cx.now {
                return Err(Refusal::Invalid(PAST));
            }
            end.min(latest)
        }
    };
    let skill = (!skill.is_empty()).then(|| file::slug(skill));
    let text = file::write(&Parts {
        name,
        when: &a.when,
        zone: &zone(cx),
        watch: a.watch.as_deref().map(str::trim),
        skill: skill.as_deref(),
        request,
    });
    // A watch that is no address is said as one, not as a bad file.
    if let Some(url) = a.watch.as_deref() {
        watch::address_ok(url.trim())
            .await
            .map_err(Refusal::Invalid)?;
    }
    let def = file::read(&text).ok_or(Refusal::Invalid(NO_FILE))?;
    let next = sound(cx, l, &def, ends_at).await?;
    if !cx.owner_linked() {
        return Err(Refusal::Invalid(UNLINKED));
    }
    let n = store::live_count(&cx.rows).await?;
    if n >= l.max_per_owner {
        return Err(full(l.max_per_owner));
    }
    // One name once a person: a live schedule's file is in the folder.
    let slug = file::slug(name);
    if cx
        .folder()
        .read(file::TOP, &file::path(&slug))
        .await?
        .is_some()
    {
        return Err(Refusal::Conflict(NAME_TAKEN));
    }
    Ok(Read {
        slug,
        text,
        def,
        next,
        ends_at,
    })
}

/// The end of a local date (`2026-12-31`) in `tz`, if it is one.
fn end_of_day(date: &str, tz: &jiff::tz::TimeZone) -> Option<i64> {
    date.parse::<jiff::civil::Date>()
        .ok()?
        .at(23, 59, 59, 0)
        .to_zoned_datetime(tz.clone())
        .ok()
        .map(|z| z.timestamp().as_second())
}

/// `propose`'s check, before anyone is asked (L-APR-057).
pub fn check_propose<'a>(cx: &'a mut Cx<'_>, a: Propose) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        let l = limits(cx);
        read(cx, &l, &a).await.map(|_| ())
    })
}

/// What `propose` asks about: when it runs, in words, and its next three
/// times (specs/108 FR-043).
pub fn about_propose<'a>(
    cx: &'a mut Cx<'_>,
    a: Propose,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let l = limits(cx);
        let p = read(cx, &l, &a).await?;
        Ok(runs(cx, &p.def, p.ends_at))
    })
}

/// `schedule.propose`: made only by the person's yes, with the chat they
/// chose for its results. Its file is written and its row keeps that
/// file's version. The card about it rides on the reply.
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
        let version = cx
            .folder()
            .write(
                "propose",
                &[Write {
                    top: file::TOP,
                    path: &file::path(&p.slug),
                    from: None,
                    text: &p.text,
                    topic: None,
                }],
            )
            .await?;
        let chat = chosen.post_in(WHERE);
        store::insert(
            &cx.rows,
            &New {
                id: &id,
                agent: &agent.0,
                path_digest: &digest_of(&p.slug),
                version: &version[0],
                chat: chat.as_deref(),
                next_run_at: p.next,
                ends_at: p.ends_at,
                rings: chosen.flag(RINGS),
                now: cx.now,
            },
        )
        .await?;
        Ok(Outcome::with(
            json!({
                "id": id,
                "name": p.def.name,
                "runs": p.def.when.words(),
                "next_run": local(cx, p.next),
                "ends": local(cx, p.ends_at),
                "note": "Approved and set up. The card on your reply shows your owner the schedule; a short reply is enough.",
            }),
            vec![Effect::Show(CardRef::about(LIST, id))],
        ))
    })
}

// -- Edit -------------------------------------------------------------------------

/// An edit, checked.
struct Edited {
    schedule: Schedule,
    /// Its file's path under `schedules/`.
    path: String,
    /// The file after the edit, and what it then says.
    text: String,
    def: Def,
    next: i64,
}

/// The schedule an edit names and its file after the edit, checked: the
/// schedule is live and its file is the version the person approved and
/// the agent read, `find` is there once, and what is left is a sound
/// schedule of the same name. Nothing is written.
async fn edited(cx: &Cx<'_>, a: &Edit) -> Result<Edited, Refusal> {
    let l = limits(cx);
    let s = known(cx, &a.id).await?;
    if !s.live() {
        return Err(Refusal::Conflict(NOT_LIVE));
    }
    if s.version != a.version {
        return Err(Refusal::Conflict(STALE));
    }
    let loaded = load(cx, &s).await?;
    let (Some(old), Some(path), true) = (&loaded.def, &loaded.path, loaded.current) else {
        return Err(Refusal::Conflict(NOT_APPROVED));
    };
    let Some(before) = cx.folder().kept(file::TOP, &s.version).await? else {
        return Err(Refusal::Conflict(NOT_APPROVED));
    };
    let text = replaced(&before, &a.find, &a.replace)?;
    let def = file::read(&text).ok_or(Refusal::Invalid(NO_FILE))?;
    if file::slug(&def.name) != file::slug(&old.name) {
        return Err(Refusal::Invalid(RENAMED));
    }
    let next = sound(cx, &l, &def, s.ends_at).await?;
    Ok(Edited {
        path: path.clone(),
        schedule: s,
        text,
        def,
        next,
    })
}

/// `edit`'s check, before anyone is asked.
pub fn check_edit<'a>(cx: &'a mut Cx<'_>, a: Edit) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { edited(cx, &a).await.map(|_| ()) })
}

/// What `edit` asks about: the schedule by the name its file gives, and
/// when it would run with the change made.
pub fn about_edit<'a>(
    cx: &'a mut Cx<'_>,
    a: Edit,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let e = edited(cx, &a).await?;
        let mut out = vec![Described {
            label: Words::new("Schedule"),
            value: e.def.name.clone(),
            kind: Shows::Name,
        }];
        out.extend(runs(cx, &e.def, e.schedule.ends_at));
        Ok(out)
    })
}

/// `schedule.edit`: one find-and-replace in a schedule's file, made only
/// by the person's yes, in any run, and checked again when it runs. The
/// row moves to the new version with it.
pub fn edit<'a>(cx: &'a mut Cx<'_>, a: Edit) -> Run<'a> {
    Box::pin(async move {
        if cx.chosen.is_none() || !matches!(cx.actor, Actor::Agent { .. }) {
            return Err(Refusal::Invalid(ONLY_ON_YES_EDIT));
        }
        let e = edited(cx, &a).await?;
        let v = cx
            .folder()
            .write(
                "edit",
                &[Write {
                    top: file::TOP,
                    path: &e.path,
                    from: Some(&e.schedule.version),
                    text: &e.text,
                    topic: None,
                }],
            )
            .await?;
        if !store::approved(
            &cx.rows,
            &e.schedule.id,
            &e.schedule.version,
            &v[0],
            Some(e.next),
        )
        .await?
        {
            return Err(Refusal::Conflict(STALE));
        }
        Ok(Outcome::with(
            json!({
                "id": e.schedule.id,
                "version": v[0],
                "runs": e.def.when.words(),
                "next_run": local(cx, e.next),
            }),
            vec![Effect::Show(CardRef::about(LIST, e.schedule.id.clone()))],
        ))
    })
}

// -- Reads ------------------------------------------------------------------------

/// A schedule with what its approved file says.
pub(super) struct Shown {
    pub row: Schedule,
    /// None when the version the row names can't be read.
    pub def: Option<Def>,
}

/// The owner's schedules with their definitions: the live ones, or all.
pub(super) async fn shown(cx: &Cx<'_>, all: bool) -> Result<Vec<Shown>, Refusal> {
    let mut out = vec![];
    for row in store::list(&cx.rows, all).await? {
        let def = def_of(cx, &row).await?;
        out.push(Shown { row, def });
    }
    Ok(out)
}

async fn schedule_json(cx: &Cx<'_>, sh: &Shown, full: bool) -> Result<Value, Refusal> {
    let s = &sh.row;
    let mut v = json!({
        "id": s.id,
        // The person's name for it: data.
        "name": sh.def.as_ref().map(|d| d.name.clone()),
        "runs": sh.def.as_ref().map(|d| d.when.words()),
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
        v["request"] = json!(sh.def.as_ref().map(|d| d.request.clone()));
        v["skill"] = json!(sh.def.as_ref().and_then(|d| d.skill.clone()));
        v["watches"] = json!(sh.def.as_ref().and_then(|d| d.watch.clone()));
        v["when"] = json!(sh.def.as_ref().map(|d| d.line.clone()));
        // Its file and the version an edit names, while it is live.
        if s.live() {
            v["text"] = json!(cx.folder().kept(file::TOP, &s.version).await?);
            v["version"] = json!(s.version);
        }
    }
    Ok(v)
}

/// `schedule.list` (and `sesh schedule list <owner>`): the owner's
/// schedules; what each asks, and its file, only with `full`.
pub fn list<'a>(cx: &'a mut Cx<'_>, a: List) -> Run<'a> {
    Box::pin(async move {
        let all = shown(cx, a.all).await?;
        let mut out = vec![];
        for sh in &all {
            out.push(schedule_json(cx, sh, a.full).await?);
        }
        Ok(Outcome::result(json!(out)))
    })
}

/// `schedule.show`: the person's card, and what it shows (each schedule's
/// id, name, state and next run). A read, never refused for where it is
/// made: the core says where the card went.
pub fn show<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> Run<'a> {
    Box::pin(async move {
        let all = shown(cx, false).await?;
        let rows = all
            .iter()
            .map(|sh| {
                json!({
                    "id": sh.row.id,
                    "name": sh.def.as_ref().map(|d| d.name.clone()),
                    "state": sh.row.state,
                    "next_run": sh.row.next_run_at.map(|t| local(cx, t)),
                })
            })
            .collect();
        Ok(Outcome::with(
            crate::core::shown::summary(vec![("schedules", rows)], &[]),
            vec![Effect::Show(CardRef::of(LIST))],
        ))
    })
}

/// `schedule.nothing`: in a scheduled run, nothing is posted this time and
/// nobody is notified; anywhere else it does nothing and says so.
pub fn nothing<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> Run<'a> {
    Box::pin(async move {
        match &cx.run {
            Some(r) if r.kind == SourceKind::Schedule => {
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
        agent: crate::core::cx::AgentId(s.agent.clone()),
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
        if s.state != "paused" {
            return Err(Refusal::Conflict(NOT_PAUSED));
        }
        // Only the file the person approved runs again (FR-046).
        let loaded = load(cx, &s).await?;
        let (Some(def), true) = (&loaded.def, loaded.current) else {
            return Err(Refusal::Conflict(NOT_APPROVED));
        };
        let Some(next) = def.next_after(cx.now) else {
            return Err(Refusal::Conflict(Words::new(
                "That schedule has no time still to come; nothing was changed.",
            )));
        };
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
        let Some(def) = def_of(cx, &s).await? else {
            // Its file can't be read: it is named by what the card can
            // still say.
            return Ok(vec![Described {
                label: Words::new("Schedule"),
                value: "One whose file can no longer be read".into(),
                kind: Shows::Line,
            }]);
        };
        Ok(vec![
            Described {
                label: Words::new("Schedule"),
                value: def.name.clone(),
                kind: Shows::Name,
            },
            match &def.skill {
                Some(r) => Described {
                    label: Words::new("Each time, it starts your skill"),
                    value: r.clone(),
                    kind: Shows::Line,
                },
                None => Described {
                    label: Words::new("Each time, your agent is asked"),
                    value: def.request.clone(),
                    kind: Shows::Quote,
                },
            },
            Described {
                label: Words::new("Runs"),
                value: def.when.words(),
                kind: Shows::Runs,
            },
        ])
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
        cx.cancel_runs(Background::Schedule, &s.id).await?;
        // Its file goes with it; its row keeps what it was (FR-047).
        file_goes(cx, &s, "cancel").await?;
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
