//! Schedules' actions: one handler each, whichever surface reached it.
//!
//! - `propose` is the agent's, and only ever runs as the stored call of
//!   the person's yes, with where results go as the person chose it
//!   (`cx.chosen`): never from the arguments. It is checked before
//!   anyone is asked, and again when it runs. The yes writes the
//!   schedule's file and keeps its version as the one approved.
//! - `change` is the agent's in a chat: it always asks, showing the lines
//!   that differ, and writes only if the file is still as the person saw
//!   it (specs/119 FR-027).
//! - `cancel` is also the agent's, when the person asks it to: it always
//!   asks them, naming the schedule from its stored row (`about_cancel`),
//!   and offers no standing rule. On the card and by the operator it
//!   cancels at once (a gate applies only to an agent's change, d5).
//! - `done` is a scheduled run's own word on how it went, and its state
//!   for next time: the only write a scheduled run makes to `schedules/`.
//! - `edit`, `approve`, `put_back`, `retime`, `forget`, `remove`, `pause`,
//!   `resume`, `extend`, `run`, `ring` and `hush`, and the person's
//!   notification settings, are the person's (on the card) and the
//!   operator's (commands): no tool.

use super::file::{self, Brief, Def, What};
use super::store::{self, Move, New, Ran, RunEnd, Schedule};
use super::when::Whens;
use super::{LIST, Limits, limits};
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use sesh_gateway_core::cards::folder::differ;
use sesh_gateway_core::cards::model::words::{Slot, Time, TimeStyle};
use sesh_gateway_core::cx::{Actor, CardRef, Cx, Effect, Outcome, Refusal};
use sesh_gateway_core::declare::{Described, Shows, Words};
use sesh_gateway_core::folders::{Edit, Kind, Write, paths};
use sesh_gateway_core::input::NoArgs;
use sesh_gateway_core::notify::NotifySettings;
use sesh_gateway_core::runs::Tell;

type Run<'a> = BoxFuture<'a, Result<Outcome, Refusal>>;

/// The choice of where results go (`Prompt::choices`).
pub const WHERE: &str = "where";
/// The choice of whether its results may notify the person during their
/// quiet hours (`Prompt::choices`): unticked unless they tick it.
pub const RINGS: &str = "rings";

/// The files of a schedule's directory, by the name a card's row uses.
pub const FILES: [&str; 3] = ["schedule", "state", "log"];

// -- Arguments ----------------------------------------------------------------

/// `propose`'s arguments: a name, what to do each time (the brief, or one
/// of the owner's skills by name) and when.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Propose {
    #[schemars(length(min = 1, max = 60))]
    pub title: String,
    /// What to do each time, for a run with nobody present.
    #[schemars(length(min = 1, max = 2000))]
    pub each_time: Option<String>,
    /// Or one of your owner's skills, by name.
    #[schemars(length(min = 1, max = 60))]
    pub skill: Option<String>,
    /// What to keep for next time.
    #[schemars(length(min = 1, max = 1000))]
    pub keep: Option<String>,
    #[schemars(length(min = 1, max = 1000))]
    pub changed: Option<String>,
    #[schemars(length(min = 1, max = 1000))]
    pub not_a_finding: Option<String>,
    #[schemars(length(min = 1, max = 1000))]
    pub finished: Option<String>,
    /// Calendar lines, like Mon..Fri 07:00, *-*-* 08,12,16,20:00 or
    /// 2026-12-31 09:00; times one line cannot hold take a line each.
    #[schemars(length(max = 6), inner(length(min = 1, max = 120)))]
    pub when: Vec<String>,
    /// Its last day, like 2026-12-31.
    #[schemars(length(min = 1, max = 40))]
    pub ends: Option<String>,
}

/// `change`'s arguments: a schedule and what to change.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Change {
    #[schemars(length(min = 1, max = 64))]
    pub id: String,
    #[schemars(length(min = 1, max = 60))]
    pub title: Option<String>,
    #[schemars(length(min = 1, max = 2000))]
    pub each_time: Option<String>,
    #[schemars(length(min = 1, max = 60))]
    pub skill: Option<String>,
    #[schemars(length(min = 1, max = 1000))]
    pub keep: Option<String>,
    #[schemars(length(min = 1, max = 1000))]
    pub changed: Option<String>,
    #[schemars(length(min = 1, max = 1000))]
    pub not_a_finding: Option<String>,
    #[schemars(length(min = 1, max = 1000))]
    pub finished: Option<String>,
    #[schemars(length(max = 6), inner(length(min = 1, max = 120)))]
    pub when: Option<Vec<String>>,
}

/// One schedule, by its id.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ById {
    #[schemars(length(min = 1, max = 64))]
    pub id: String,
}

/// A file of a schedule's, by its card's id: `<id>.<file>:<version>`, or
/// the schedule's id with `file` and `version`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FileAt {
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    #[serde(default)]
    #[schemars(length(max = 20))]
    pub file: Option<String>,
    #[serde(default)]
    #[schemars(length(max = 40))]
    pub version: Option<String>,
}

/// The person's Save of a file's text.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EditFile {
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    #[serde(default)]
    #[schemars(length(max = 20))]
    pub file: Option<String>,
    #[serde(default)]
    #[schemars(length(max = 40))]
    pub version: Option<String>,
    #[schemars(length(max = 12000))]
    pub text: String,
}

/// The person's new times for a schedule: one calendar line a line.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Retime {
    #[schemars(length(min = 1, max = 64))]
    pub id: String,
    #[schemars(length(min = 1, max = 800))]
    pub when: String,
}

/// A line of a schedule's state or log the person forgets: by the card's
/// id, `<id>.<file>:<line's mark>`, or the schedule's id with `file` and
/// `ref`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Forget {
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    #[serde(default)]
    #[schemars(length(max = 20))]
    pub file: Option<String>,
    #[serde(default, rename = "ref")]
    #[schemars(length(max = 40))]
    pub mark: Option<String>,
}

// How a scheduled run went: nothing changed (nothing is posted), changed
// (the reply is posted), cannot_check (not a finding), or finished (the
// reply is posted and the person is offered to end it).
#[derive(Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Went {
    Nothing,
    Changed,
    CannotCheck,
    Finished,
}

impl Went {
    pub fn as_str(self) -> &'static str {
        match self {
            Went::Nothing => "nothing",
            Went::Changed => "changed",
            Went::CannotCheck => "cannot_check",
            Went::Finished => "finished",
        }
    }
}

/// `done`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Done {
    /// cannot_check when a page would not load.
    pub outcome: Went,
    /// What to keep for the next run.
    #[schemars(length(max = 8000))]
    pub state: Option<String>,
    /// One line for its log.
    #[schemars(length(max = 200))]
    pub note: Option<String>,
}

/// `list`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct List {
    #[serde(default)]
    pub all: bool,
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
    "A schedule needs a title and either each_time or a skill, not both; nothing was proposed.",
);
const SKILL_PARTS: Words = Words::new(
    "A schedule that begins a skill takes no keep, changed, not_a_finding or finished; nothing was proposed.",
);
const NO_SKILL: Words = Words::new("Your owner has no skill with that name; nothing was proposed.");
const NOT_LIVE: Words = Words::new("That schedule has ended; nothing was changed.");
const NOT_ENDED: Words = Words::new("That schedule hasn't ended; nothing was removed.");
const NOT_PAUSED: Words = Words::new("That schedule isn't paused; nothing was changed.");
const NOT_ACTIVE: Words = Words::new("That schedule isn't running; nothing was changed.");
const AT_LIMIT: Words =
    Words::new("That schedule already ends as late as it may; nothing was changed.");
const NOTHING_TO_CHANGE: Words = Words::new("Name something to change; nothing was changed.");
const MOVED_ON: Words = Words::new(
    "The schedule's file changed after the person was asked, so nothing was changed. Make the call again to ask them from the file as it stands.",
);
const STALE: Words = Words::new(
    "The file changed since it was shown; nothing was saved. Open it again to see it as it stands.",
);
const NOT_RUN: Words = Words::new(
    "Only a run of a schedule says how it went; nothing was noted. In a chat, just reply.",
);
const NO_FILE: Words = Words::new("That schedule has no such file; nothing was changed.");
const GONE_FILE: Words = Words::new(
    "That schedule's file isn't there; put it back from the card first. Nothing was changed.",
);

fn full(n: i64) -> Refusal {
    Refusal::Conflict(Words::fill(
        "Your owner has {} schedules already, the most they may; nothing was proposed.",
        vec![Slot::Num(n)],
    ))
}

fn state_long(n: usize) -> Refusal {
    Refusal::Invalid(Words::fill(
        "state is longer than {} characters, the most it may be; the old state stands.",
        vec![Slot::Num(n as i64)],
    ))
}

/// A time as the agent reads it: in the schedule's zone `tz`, with its
/// offset and the zone named (specs/124 FR-022):
/// `Wednesday 23 December 2026, 05:30 -05:00 America/New_York`.
pub fn local(tz: &str, t: i64) -> String {
    let at = sesh_core::time::At::in_zone(t, tz);
    format!(
        "{} {} {}",
        at.wall().strftime("%A %-d %B %Y, %H:%M"),
        sesh_core::time::offset_text(at.offset()),
        at.zone()
    )
}

/// A time, short: `Wed 23 Dec 05:30`, in `tz`.
pub fn short(t: i64, tz: &jiff::tz::TimeZone) -> String {
    jiff::Timestamp::from_second(t)
        .map(|ts| {
            ts.to_zoned_datetime(tz.clone())
                .strftime("%a %-d %b %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

/// The household's time zone, by its name.
fn zone_name(cx: &Cx<'_>) -> String {
    cx.time_zone().iana_name().unwrap_or("UTC").to_string()
}

/// A schedule's times in words and its next three, in the person's
/// time zone: the gateway's words and the lines' own parts.
pub fn runs_words(whens: &Whens, zone: &jiff::tz::TimeZone, cx: &Cx<'_>) -> String {
    let next: Vec<String> = whens
        .upcoming(cx.now, zone, 3)
        .into_iter()
        .map(|t| short(t, zone))
        .collect();
    // The schedule's times are in its own zone, which it names (specs/124
    // FR-021, FR-022).
    let name = zone.iana_name().unwrap_or("UTC");
    match next.is_empty() {
        true => format!("{} ({name})", whens.words()),
        false => format!("{} · next {} ({name})", whens.words(), next.join(", ")),
    }
}

// -- Propose --------------------------------------------------------------------

fn brief_of(
    each_time: &str,
    keep: &Option<String>,
    changed: &Option<String>,
    not_a_finding: &Option<String>,
    finished: &Option<String>,
) -> Brief {
    Brief {
        each_time: each_time.to_string(),
        keep: keep.clone(),
        changed: changed.clone(),
        not_a_finding: not_a_finding.clone(),
        finished: finished.clone(),
    }
}

/// A proposal as the gateway reads it.
pub struct Read {
    pub def: Def,
    pub ends_at: i64,
}

/// Checks a schedule's times: some time to come, none too close.
fn check_times(cx: &Cx<'_>, l: &Limits, def: &Def) -> Result<(), Refusal> {
    def.whens
        .checked(cx.now, &def.zone, l.min_minutes)
        .map_err(Refusal::Invalid)
}

/// Reads and checks a proposal: before anyone is asked, and again when the
/// person's yes runs it. Nothing is written.
async fn read(cx: &Cx<'_>, l: &Limits, a: &Propose) -> Result<Read, Refusal> {
    let each = a.each_time.as_deref().map(str::trim).unwrap_or_default();
    let skill = a.skill.as_deref().map(str::trim).unwrap_or_default();
    // What it does is a brief or a skill's name: one of the two.
    if a.title.trim().is_empty() || each.is_empty() == skill.is_empty() {
        return Err(Refusal::Invalid(ONE_WHAT));
    }
    let what = match skill.is_empty() {
        true => What::Brief(brief_of(
            each,
            &a.keep,
            &a.changed,
            &a.not_a_finding,
            &a.finished,
        )),
        false => {
            if a.keep.is_some()
                || a.changed.is_some()
                || a.not_a_finding.is_some()
                || a.finished.is_some()
            {
                return Err(Refusal::Invalid(SKILL_PARTS));
            }
            What::Skill(skill.to_string())
        }
    };
    let def = Def::new(&a.title, &a.when, &zone_name(cx), what).map_err(Refusal::Invalid)?;
    check_times(cx, l, &def)?;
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
    if !cx.owner_linked() {
        return Err(Refusal::Invalid(UNLINKED));
    }
    let n = store::live_count(&cx.rows).await?;
    if n >= l.max_per_owner {
        return Err(full(l.max_per_owner));
    }
    // A skill is the owner's own, by its name: one that isn't there is
    // refused before anyone is asked.
    if !skill.is_empty() && !cx.runs()?.known(skill).await? {
        return Err(Refusal::Invalid(NO_SKILL));
    }
    Ok(Read { def, ends_at })
}

/// The end of a local date (`2026-12-31`) in `tz`, if it is one.
pub fn end_of_day(date: &str, tz: &jiff::tz::TimeZone) -> Option<i64> {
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

/// What a `propose` ask shows beside its fields: each `when` line in
/// words and the next three times over all of them, in the person's time
/// zone.
pub fn about_propose<'a>(
    cx: &'a mut Cx<'_>,
    a: Propose,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let whens = Whens::parse(&a.when).map_err(Refusal::Invalid)?;
        Ok(vec![Described {
            label: Words::new("When"),
            value: runs_words(&whens, &cx.time_zone(), cx),
            kind: Shows::Runs,
        }])
    })
}

/// A directory of its own for a new schedule named `name`: its slug, or
/// with `-2`, `-3` when that is a live schedule's or holds files.
async fn free_folder(cx: &Cx<'_>, name: &str) -> Result<String, Refusal> {
    let base = paths::slug(name);
    let folder = cx.folder()?;
    for n in 1..100 {
        let f = match n {
            1 => base.clone(),
            n => format!("{base}-{n}"),
        };
        if store::folder_taken(&cx.rows, &f).await? {
            continue;
        }
        if folder.list(&format!("{}{f}/", file::TOP)).await?.is_empty() {
            return Ok(f);
        }
    }
    Err(Refusal::Conflict(Words::new(
        "No directory is free for that name; nothing was made.",
    )))
}

/// `schedule.propose`: made only by the person's yes, with the chat they
/// chose for its results. The yes writes `schedules/<name>/schedule.md`
/// with the household's time zone, and its version is the one approved.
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
        let dir = free_folder(cx, &p.def.name).await?;
        let path = format!("{}{dir}/schedule.md", file::TOP);
        let text = p.def.text();
        let version = cx
            .folder()?
            .write(
                Kind::Made,
                &[Write {
                    path: &path,
                    text: &text,
                    from: None,
                }],
            )
            .await?
            .remove(0);
        super::search::sync(cx, &format!("{}{dir}/", file::TOP)).await?;
        let next = p
            .def
            .whens
            .next_after(cx.now, &p.def.zone)
            .unwrap_or(cx.now);
        let chat = chosen.post_in(WHERE);
        store::insert(
            &cx.rows,
            &New {
                id: &id,
                agent: &agent.0,
                name: &p.def.name,
                folder: &dir,
                approved: &version,
                when_lines: &p.def.when,
                tz: &p.def.tz,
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
                "name": p.def.name,
                "runs": p.def.whens.words(),
                "next_run": local(&p.def.tz, next),
                "ends": local(&p.def.tz, p.ends_at),
                "note": "Approved and set up. The card on your reply shows your owner the schedule; a short reply is enough.",
            }),
            vec![Effect::Show(CardRef::about(LIST, id))],
        ))
    })
}

// -- Change -----------------------------------------------------------------------

async fn known(cx: &Cx<'_>, id: &str) -> Result<Schedule, Refusal> {
    store::get(&cx.rows, id).await?.ok_or(Refusal::NotFound)
}

/// A schedule's file as it stands: its text, version and what it says.
async fn current(cx: &Cx<'_>, s: &Schedule) -> Result<(String, String, Def), Refusal> {
    let t = cx
        .folder()?
        .read(&s.path())
        .await?
        .ok_or(Refusal::Conflict(GONE_FILE))?;
    let def = Def::read(&t.text).map_err(Refusal::Conflict)?;
    Ok((t.text, t.version, def))
}

/// The schedule `a` makes of `old`: what it names in place of what was.
fn changed_def(old: &Def, a: &Change) -> Result<Def, Refusal> {
    let any = a.title.is_some()
        || a.each_time.is_some()
        || a.skill.is_some()
        || a.keep.is_some()
        || a.changed.is_some()
        || a.not_a_finding.is_some()
        || a.finished.is_some()
        || a.when.is_some();
    if !any {
        return Err(Refusal::Invalid(NOTHING_TO_CHANGE));
    }
    let what = match (&a.skill, &old.what) {
        (Some(s), _) => What::Skill(s.clone()),
        (None, What::Skill(s)) if a.each_time.is_none() => What::Skill(s.clone()),
        (None, w) => {
            let mut b = match w {
                What::Brief(b) => b.clone(),
                What::Skill(_) => Brief::default(),
            };
            if let Some(t) = &a.each_time {
                b.each_time = t.clone();
            }
            for (from, to) in [
                (&a.keep, &mut b.keep),
                (&a.changed, &mut b.changed),
                (&a.not_a_finding, &mut b.not_a_finding),
                (&a.finished, &mut b.finished),
            ] {
                if from.is_some() {
                    *to = from.clone();
                }
            }
            What::Brief(b)
        }
    };
    let name = a.title.as_deref().unwrap_or(&old.name);
    let when = a.when.as_ref().unwrap_or(&old.when);
    Def::new(name, when, &old.tz, what).map_err(Refusal::Invalid)
}

/// Whether an agent's `change` asks: always, in a chat, once the change
/// reads. It leaves the file's version as the ask's mark, so the yes
/// counts only for the file as the person saw it.
pub fn asks_change<'a>(cx: &'a mut Cx<'_>, a: Change) -> BoxFuture<'a, Result<bool, Refusal>> {
    Box::pin(async move {
        let l = limits(cx);
        let s = known(cx, &a.id).await?;
        if !s.live() {
            return Err(Refusal::Conflict(NOT_LIVE));
        }
        let (_, version, old) = current(cx, &s).await?;
        let new = changed_def(&old, &a)?;
        check_times(cx, &l, &new)?;
        cx.see(version);
        Ok(true)
    })
}

/// What a `change` ask shows: the lines that go and the lines that come
/// and, when the times change, the next three after it.
pub fn about_change<'a>(
    cx: &'a mut Cx<'_>,
    a: Change,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let s = known(cx, &a.id).await?;
        let (text, _, old) = current(cx, &s).await?;
        let new = changed_def(&old, &a)?;
        let (gone, came) = differ(&text, &new.text());
        let mut out = vec![Described {
            label: Words::new("Schedule"),
            value: s.name.clone(),
            kind: Shows::Name,
        }];
        if !gone.is_empty() {
            out.push(Described {
                label: Words::new("Takes out"),
                value: gone.join("\n"),
                kind: Shows::Quote,
            });
        }
        if !came.is_empty() {
            out.push(Described {
                label: Words::new("Puts in"),
                value: came.join("\n"),
                kind: Shows::Quote,
            });
        }
        if new.when != old.when || new.tz != old.tz {
            out.push(Described {
                label: Words::new("When"),
                value: runs_words(&new.whens, &new.zone, cx),
                kind: Shows::Runs,
            });
        }
        Ok(out)
    })
}

/// Writes `def` over schedule `s`'s file at `from`, approves it, and
/// takes its next time from the new lines. Its new version.
async fn write_approved(
    cx: &Cx<'_>,
    s: &Schedule,
    def: &Def,
    kind: Kind,
    from: &str,
) -> Result<String, Refusal> {
    let path = s.path();
    let text = def.text();
    let from = from.to_string();
    let at = from.clone();
    let p = path.clone();
    let (written, _) = cx
        .folder()?
        .change(kind, &[path.as_str()], move |files| {
            match files.get(&p) {
                Some(t) if t.version == at => {}
                _ => return Err(Refusal::Conflict(STALE)),
            }
            Ok((vec![Edit::put(p, text)], ()))
        })
        .await?;
    super::search::sync(cx, &s.dir()).await?;
    let version = written
        .into_iter()
        .next()
        .and_then(|(_, v)| v)
        .unwrap_or(from);
    approved(cx, s, def, &version).await?;
    Ok(version)
}

/// `version` of `s`'s file, which says `def`, is approved: kept as such,
/// with its times; a schedule paused for its file runs again.
async fn approved(cx: &Cx<'_>, s: &Schedule, def: &Def, version: &str) -> Result<(), Refusal> {
    store::approve(&cx.rows, &s.id, version, &def.when, &def.tz).await?;
    store::rename(&cx.rows, &s.id, &def.name).await?;
    let next = def.whens.next_after(cx.now, &def.zone);
    if s.state == "paused" && s.paused_why == "changed" {
        store::change(
            &cx.rows,
            &s.id,
            Move::Resume {
                next_run_at: next.unwrap_or(cx.now),
            },
        )
        .await?;
    } else if s.state == "active" && def.when != s.when_lines {
        store::ran(
            &cx.rows,
            &s.id,
            &Ran {
                next_run_at: next,
                offered_at: None,
                failures: s.failures,
                skipped: s.skipped,
                run_now: s.run_now,
            },
        )
        .await?;
    }
    Ok(())
}

/// `schedule.change`: only on the person's yes, and only to the file as
/// they saw it; otherwise nothing is written and the next call asks again.
pub fn change<'a>(cx: &'a mut Cx<'_>, a: Change) -> Run<'a> {
    Box::pin(async move {
        let l = limits(cx);
        let seen = cx.seen().map(str::to_string);
        let s = known(cx, &a.id).await?;
        if !s.live() {
            return Err(Refusal::Conflict(NOT_LIVE));
        }
        let (_, version, old) = current(cx, &s).await?;
        if seen.as_deref().is_some_and(|v| v != version) {
            return Err(Refusal::Conflict(MOVED_ON));
        }
        let new = changed_def(&old, &a)?;
        check_times(cx, &l, &new)?;
        write_approved(cx, &s, &new, Kind::Changed, &version).await?;
        Ok(Outcome::with(
            json!({"id": s.id, "runs": new.whens.words(), "changed": true}),
            vec![Effect::Show(CardRef::about(LIST, s.id.clone()))],
        )
        .saying(Words::new("Changed.")))
    })
}

// -- The person's files ---------------------------------------------------------------

/// Which schedule and which of its files a card's id names, and the
/// rest of the id (a version, or a line's mark).
fn file_of(
    id: &str,
    file: &Option<String>,
    rest: &Option<String>,
) -> Option<(String, String, String)> {
    let (key, tail) = match id.split_once(':') {
        Some((k, t)) => (k, Some(t.to_string())),
        None => (id, None),
    };
    let (sched, f) = match key.split_once('.') {
        Some((s, f)) => (s.to_string(), f.to_string()),
        None => (key.to_string(), file.clone()?),
    };
    let tail = tail.or_else(|| rest.clone())?;
    FILES.contains(&f.as_str()).then_some((sched, f, tail))
}

fn path_of(s: &Schedule, f: &str) -> String {
    format!("{}{f}.md", s.dir())
}

/// A line's mark: a hash of it, as a card names it.
pub fn mark(line: &str) -> String {
    paths::digest(line)[..12].to_string()
}

/// `edit`: the person's Save of one of a schedule's files, over the
/// version they were shown. The schedule's own file must read, and is
/// approved as saved.
pub fn edit<'a>(cx: &'a mut Cx<'_>, a: EditFile) -> Run<'a> {
    Box::pin(async move {
        let l = limits(cx);
        let (sched, f, version) =
            file_of(&a.id, &a.file, &a.version).ok_or(Refusal::Invalid(NO_FILE))?;
        let s = known(cx, &sched).await?;
        if !s.live() {
            return Err(Refusal::Conflict(NOT_LIVE));
        }
        let text = a.text.replace("\r\n", "\n");
        match f.as_str() {
            "schedule" => {
                let def = Def::read(&text).map_err(Refusal::Invalid)?;
                check_times(cx, &l, &def)?;
                write_approved(cx, &s, &def, Kind::Changed, &version).await?;
            }
            "state" => {
                if text.chars().count() > l.state_max {
                    return Err(state_long(l.state_max));
                }
                let p = path_of(&s, "state");
                let path = p.clone();
                cx.folder()?
                    .change(Kind::Changed, &[path.as_str()], move |files| {
                        match files.get(&p) {
                            Some(t) if t.version == version => {}
                            _ => return Err(Refusal::Conflict(STALE)),
                        }
                        Ok((vec![Edit::put(p, text)], ()))
                    })
                    .await?;
            }
            // The log is the gateway's: lines are forgotten, not written.
            _ => return Err(Refusal::Invalid(NO_FILE)),
        }
        super::search::sync(cx, &s.dir()).await?;
        Ok(Outcome::result(json!({"id": s.id, "edited": f})).saying(Words::new("Saved.")))
    })
}

/// `approve`: the schedule's file as it stands is approved, if it reads
/// and its times pass; a schedule paused for its file runs again.
pub fn approve<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    Box::pin(async move {
        let l = limits(cx);
        let s = known(cx, &a.id).await?;
        if !s.live() {
            return Err(Refusal::Conflict(NOT_LIVE));
        }
        let (_, version, def) = current(cx, &s).await?;
        check_times(cx, &l, &def)?;
        approved(cx, &s, &def, &version).await?;
        Ok(Outcome::result(json!({"id": s.id, "approved": true}))
            .saying(Words::new("Approved. It runs as the file now says.")))
    })
}

/// `put_back`: a file of a schedule's as one of its versions had it (the
/// approved one, for its own file, unless another is named). The
/// schedule's own file is approved as put back.
pub fn put_back<'a>(cx: &'a mut Cx<'_>, a: FileAt) -> Run<'a> {
    Box::pin(async move {
        let l = limits(cx);
        let (sched, f, version) = match file_of(&a.id, &a.file, &a.version) {
            Some(x) => x,
            None => (a.id.clone(), "schedule".to_string(), String::new()),
        };
        let s = known(cx, &sched).await?;
        if !s.live() {
            return Err(Refusal::Conflict(NOT_LIVE));
        }
        let version = match version.is_empty() {
            true => s.approved.clone(),
            false => version,
        };
        let path = path_of(&s, &f);
        let folder = cx.folder()?;
        let text = folder
            .kept(&version)
            .await?
            .ok_or(Refusal::Invalid(NO_FILE))?;
        if f == "schedule" {
            let def = Def::read(&text).map_err(Refusal::Invalid)?;
            check_times(cx, &l, &def)?;
            folder.put_back(&path, &version).await?;
            approved(cx, &s, &def, &version).await?;
        } else if f == "state" {
            folder.put_back(&path, &version).await?;
        } else {
            return Err(Refusal::Invalid(NO_FILE));
        }
        super::search::sync(cx, &s.dir()).await?;
        Ok(Outcome::result(json!({"id": s.id, "put_back": f})).saying(Words::new("Put back.")))
    })
}

/// `retime`: the person's new times, one calendar line a line, written
/// into the file and approved.
pub fn retime<'a>(cx: &'a mut Cx<'_>, a: Retime) -> Run<'a> {
    Box::pin(async move {
        let l = limits(cx);
        let s = known(cx, &a.id).await?;
        if !s.live() {
            return Err(Refusal::Conflict(NOT_LIVE));
        }
        let (_, version, old) = current(cx, &s).await?;
        let when: Vec<String> = a
            .when
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();
        let new =
            Def::new(&old.name, &when, &old.tz, old.what.clone()).map_err(Refusal::Invalid)?;
        check_times(cx, &l, &new)?;
        write_approved(cx, &s, &new, Kind::Changed, &version).await?;
        Ok(
            Outcome::result(json!({"id": s.id, "runs": new.whens.words()}))
                .saying(Words::new("Its times are changed.")),
        )
    })
}

/// `forget`: a line of a schedule's state or log, by the person only; a
/// plain edit, as in memory.
pub fn forget<'a>(cx: &'a mut Cx<'_>, a: Forget) -> Run<'a> {
    Box::pin(async move {
        let (sched, f, m) = file_of(&a.id, &a.file, &a.mark).ok_or(Refusal::Invalid(NO_FILE))?;
        if f == "schedule" {
            return Err(Refusal::Invalid(NO_FILE));
        }
        let s = known(cx, &sched).await?;
        let p = path_of(&s, &f);
        let path = p.clone();
        let (written, _) = cx
            .folder()?
            .change(Kind::Forgot, &[path.as_str()], move |files| {
                let t = files.get(&p).ok_or(Refusal::NotFound)?;
                let mut gone = false;
                let kept: Vec<&str> = t
                    .text
                    .lines()
                    .filter(|l| {
                        let hit = !gone && !l.trim().is_empty() && mark(l) == m;
                        gone |= hit;
                        !hit
                    })
                    .collect();
                if !gone {
                    return Err(Refusal::NotFound);
                }
                let mut text = kept.join("\n");
                if !text.is_empty() {
                    text.push('\n');
                }
                Ok((vec![Edit::put(p, text)], ()))
            })
            .await?;
        let _ = written;
        super::search::sync(cx, &s.dir()).await?;
        Ok(Outcome::result(json!({"id": s.id, "forgotten": f})).saying(Words::new("Forgotten.")))
    })
}

/// `remove`: an ended schedule's kept files and its row go.
pub fn remove<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    Box::pin(async move {
        let s = known(cx, &a.id).await?;
        if s.live() {
            return Err(Refusal::Conflict(NOT_ENDED));
        }
        let dir = s.dir();
        let d = dir.clone();
        cx.folder()?
            .change(Kind::Removed, &[dir.as_str()], move |files| {
                Ok((
                    files
                        .keys()
                        .filter(|p| p.starts_with(&d))
                        .map(|p| Edit::remove(p.clone()))
                        .collect(),
                    (),
                ))
            })
            .await?;
        super::search::sync(cx, &dir).await?;
        store::forget_ended(&cx.rows, &s.id).await?;
        Ok(Outcome::result(json!({"id": s.id, "removed": true})).saying(Words::new("Removed.")))
    })
}

// -- A scheduled run's own ---------------------------------------------------------------

/// `schedule.done`: how a run of a schedule went, and what to keep for the
/// next one. Only in a run this feature's source started; the last call
/// stands. With `state` and any outcome but `cannot_check`, `state.md` is
/// replaced; over the cap, refused, and the old state stands.
pub fn done<'a>(cx: &'a mut Cx<'_>, a: Done) -> Run<'a> {
    Box::pin(async move {
        let l = limits(cx);
        let (Some(id), Some(run)) = (cx.own_source().map(str::to_string), cx.run.clone()) else {
            return Err(Refusal::Conflict(NOT_RUN));
        };
        let s = known(cx, &id).await?;
        let note = a
            .note
            .as_deref()
            .map(sesh_gateway_core::folders::header::one_line)
            .unwrap_or_default();
        let note: String = note.chars().take(200).collect();
        let mut wrote = false;
        if let Some(state) = &a.state
            && a.outcome != Went::CannotCheck
        {
            if state.chars().count() > l.state_max {
                return Err(state_long(l.state_max));
            }
            let mut text = state.trim().replace("\r\n", "\n");
            if !text.is_empty() {
                text.push('\n');
            }
            let p = path_of(&s, "state");
            cx.folder()?
                .update(&p, Kind::Changed, move |_| Ok(Some(text)))
                .await?;
            super::search::sync(cx, &s.dir()).await?;
            wrote = true;
        }
        store::say_end(
            &cx.rows,
            run.id.0,
            &RunEnd {
                outcome: a.outcome.as_str().to_string(),
                note,
                wrote_state: wrote,
            },
        )
        .await?;
        Ok(Outcome::result(json!({
            "noted": a.outcome.as_str(),
            "state_kept": wrote,
        })))
    })
}

// -- Reads ------------------------------------------------------------------------

async fn schedule_json(cx: &Cx<'_>, s: &Schedule, full: bool) -> Result<Value, Refusal> {
    let runs = s.whens().map(|(w, _)| w.words());
    let mut v = json!({
        "id": s.id,
        "name": s.name,
        "runs": runs,
        "next_run": s.next_run_at.map(|t| local(&s.tz, t)),
        "ends": local(&s.tz, s.ends_at),
        "state": s.state,
        "paused_why": s.paused_why,
        "skipped": s.skipped,
        "notifies_in_quiet_hours": s.rings,
    });
    if full {
        // What the agent wrote and the person approved: data, like any
        // stored text.
        let def = match cx.folder()?.read(&s.path()).await? {
            Some(t) => Def::read(&t.text).ok(),
            None => None,
        };
        v["does"] = json!(def.as_ref().map(Def::handed));
        // The skill it begins, by name, when it names one.
        if let Some(Def {
            what: crate::file::What::Skill(name),
            ..
        }) = &def
        {
            v["skill"] = json!(name);
        }
    }
    Ok(v)
}

/// `schedule.list` (and `sesh schedule list <owner>`): the owner's
/// schedules; what each does only with `full`.
pub fn list<'a>(cx: &'a mut Cx<'_>, a: List) -> Run<'a> {
    Box::pin(async move {
        let all = store::list(&cx.rows, a.all).await?;
        let mut out = vec![];
        for s in &all {
            out.push(schedule_json(cx, s, a.full).await?);
        }
        Ok(Outcome::result(json!(out)))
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
                    "next_run": s.next_run_at.map(|t| local(&s.tz, t)),
                })
            })
            .collect();
        Ok(Outcome::with(
            sesh_gateway_core::shown::summary(vec![("schedules", rows)], &[]),
            vec![Effect::Show(CardRef::of(LIST))],
        ))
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
        // One paused for its file runs again only once the file is
        // approved or put back.
        if s.paused_why == "changed" {
            return Err(Refusal::Conflict(Words::new(
                "Its file changed since it was approved: approve the change or put it back. Nothing was changed.",
            )));
        }
        let next = s
            .whens()
            .and_then(|(w, z)| w.next_after(cx.now, &z))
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
            Outcome::result(json!({"id": s.id, "ends": local(&s.tz, to)})).saying(Words::fill(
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

/// What an agent's `cancel` asks about: the schedule's stored name, what
/// its file says it does and when, never from the call.
pub fn about_cancel<'a>(
    cx: &'a mut Cx<'_>,
    a: ById,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let s = known(cx, &a.id).await?;
        let mut out = vec![Described {
            label: Words::new("Schedule"),
            value: s.name.clone(),
            kind: Shows::Name,
        }];
        if let Some(t) = cx.folder()?.read(&s.path()).await?
            && let Ok(def) = Def::read(&t.text)
        {
            out.push(match &def.what {
                What::Skill(n) => Described {
                    label: Words::new("Each time, it begins your skill"),
                    value: n.clone(),
                    kind: Shows::Line,
                },
                What::Brief(b) => Described {
                    label: Words::new("Each time"),
                    value: b.each_time.clone(),
                    kind: Shows::Quote,
                },
            });
        }
        if let Some((w, _)) = s.whens() {
            out.push(Described {
                label: Words::new("Runs"),
                value: w.words(),
                kind: Shows::Runs,
            });
        }
        Ok(out)
    })
}

/// Moves `s`'s directory under `schedules/ended/`, as one change, and
/// keeps where it went.
pub async fn file_away(cx: &Cx<'_>, s: &Schedule) -> Result<(), Refusal> {
    if s.folder.starts_with(file::ENDED) {
        return Ok(());
    }
    // The day it ended, in its own zone (specs/124).
    let day = sesh_core::time::At::in_zone(cx.now, &s.tz)
        .day()
        .to_string();
    let folder = cx.folder()?;
    if folder.list(&s.dir()).await?.is_empty() {
        return Ok(());
    }
    let base = format!("{}{}-{day}", file::ENDED, s.folder);
    for n in 1..100 {
        let to = match n {
            1 => base.clone(),
            n => format!("{base}-{n}"),
        };
        let dir = format!("{}{to}/", file::TOP);
        if !folder.list(&dir).await?.is_empty() {
            continue;
        }
        folder.move_to(&s.dir(), &dir).await?;
        super::search::sync(cx, &s.dir()).await?;
        super::search::sync(cx, &dir).await?;
        store::moved(&cx.rows, &s.id, &to).await?;
        return Ok(());
    }
    Ok(())
}

/// `cancel`: it never runs again; a run of it in progress or queued is
/// cancelled with it, and its files are kept under `schedules/ended/`.
/// An agent's call gets here only with the person's yes.
pub fn cancel<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    Box::pin(async move {
        let s = known(cx, &a.id).await?;
        let Some(s) = store::change(&cx.rows, &s.id, Move::Cancel(by(cx))).await? else {
            return Err(Refusal::Conflict(NOT_LIVE));
        };
        cx.cancel_runs(&s.id).await?;
        file_away(cx, &s).await?;
        tell_if_operator(
            cx,
            &s,
            Words::new("The operator ended this schedule. It won't run again."),
        )
        .await?;
        Ok(Outcome::result(json!({"id": s.id, "state": s.state}))
            .saying(Words::new("Ended. It won't run again.")))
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
