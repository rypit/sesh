//! The job's card (specs/093 FR-049 to FR-051): its steps down one
//! line, each with its mark, built from the job's rows alone. A step's
//! title, what it is for, a question and the request are an agent's
//! words: outside text. Every other word, and every button, is the
//! gateway's. No button approves a change: they stop the job, answer its
//! question, or retry or skip the step it is stuck at.

use super::actions::Shown;
use super::plan::Kind;
use super::proof::Proof;
use super::store::{self, Counts, Job, Rest, Step};
use crate::core::cards::model::words::{Line, Outside, Slot, Time, TimeStyle};
use crate::core::cards::model::{
    Action, Block, Card, Field, Input, Mark, Row, RowId, Stage, Style, Target,
};
use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Fixture, Icon, Texts, Words};
use futures_util::future::BoxFuture;

pub const LABEL: Words = Words::new("Job");

/// How often the card redraws while its job is not finished.
const POLL: u16 = 5;

const ACT: Target = Target::Post {
    path: "act",
    collect: &[],
};

fn stop() -> Action {
    Action {
        verb: "stop",
        label: Words::new("Stop"),
        style: Style::Danger {
            ask: Words::new("Stop this job? It runs nothing more."),
            go: Words::new("Stop it"),
            keep: Words::new("Keep it"),
        },
        target: ACT,
    }
}

/// What proved a step, as a line: a do step's tool is the agent's word
/// for it, shown as outside text.
fn proved(p: &Proof) -> Line {
    let mut line = Line::new();
    if let Proof::Do { tool, .. } = p {
        line = line.then(Outside::new(tool, 128)).then(" ");
    }
    for (i, w) in p.words().into_iter().enumerate() {
        if i > 0 {
            line = line.then(", ");
        }
        line = line.then(w);
    }
    line
}

/// One step as the card shows it.
fn stage(job: &Job, s: &Step) -> Stage {
    let at = |t: i64| Slot::Time(Time::new(t, TimeStyle::DateTime));
    let current = s.n == job.step;
    let (mark, under) = match s.state.as_str() {
        "proven" => (
            Mark::Proven,
            Some(match &s.proof {
                Some(Proof::Ask) => Line::from("You answered"),
                Some(p) => proved(p),
                None => Line::from("Proven"),
            }),
        ),
        "skipped" => (Mark::Skipped, Some(Line::from("Skipped by you"))),
        "stuck" => (
            Mark::Stuck,
            Some(match s.why {
                Some(w) => Line::from("Stuck: ").then(w.words()),
                None => Line::from("Stuck"),
            }),
        ),
        _ if !current || job.state != "running" => (Mark::Open, None),
        _ if s.wait_run.is_some() => (
            Mark::Waiting,
            Some(Line::from("Waiting for your yes to what it asked")),
        ),
        _ => match (s.kind, s.began_at, s.wake_at) {
            (Kind::Ask, Some(_), _) => (Mark::Waiting, Some(Line::from("Waiting for your answer"))),
            (Kind::Wait, Some(_), Some(t)) if s.hours.is_some() => (
                Mark::Waiting,
                Some(Line::from(Words::fill("Waiting until {}", vec![at(t)]))),
            ),
            (Kind::Wait, Some(_), Some(t)) => (
                Mark::Waiting,
                Some(Line::from(Words::fill(
                    "Waiting for something to arrive. It looks again {}",
                    vec![at(t)],
                ))),
            ),
            (Kind::Ask | Kind::Wait, _, _) => (Mark::Waiting, None),
            _ => (
                Mark::Running,
                s.why
                    .map(|w| Line::from("The last try did not count: ").then(w.words())),
            ),
        },
    };
    let title = if s.kind == Kind::Final {
        Line::from("Final Review")
    } else {
        Line::from(Outside::new(&s.title, 60))
    };
    let about = (s.kind != Kind::Final && !s.about.trim().is_empty())
        .then(|| Line::from(Outside::new(&s.about, 200)));
    Stage {
        mark,
        title,
        about,
        under,
    }
}

/// Where the job stands, in one line.
fn stands(job: &Job, steps: &[Step]) -> Line {
    let skipped = steps.iter().filter(|s| s.state == "skipped").count() as i64;
    let n = |t: &'static str, a: i64, b: i64| {
        Line::from(Words::fill(t, vec![Slot::Num(a), Slot::Num(b)]))
    };
    match (job.state.as_str(), job.ended_why.as_str()) {
        ("running", _) => n(
            "Running: step {} of {}",
            i64::from(job.step),
            steps.len() as i64,
        ),
        ("stuck", _) => n(
            "Stuck at step {} of {}. It runs nothing until you choose.",
            i64::from(job.step),
            steps.len() as i64,
        ),
        ("done", "no_result") => {
            Line::from("Done, but no result was written. The steps' notes are in the chat.")
        }
        ("done", _) if skipped == 1 => Line::from("Done, with 1 step skipped by you."),
        ("done", _) if skipped > 1 => Line::from(Words::fill(
            "Done, with {} steps skipped by you.",
            vec![Slot::Num(skipped)],
        )),
        ("done", _) => Line::from("Done: every step is proven. The result is in the chat."),
        (_, "person") => Line::from("Stopped by you."),
        (_, "operator") => Line::from("Stopped by the operator."),
        (_, "sittings") => Line::from("Stopped: it used every sitting a job may have."),
        (_, "agent_gone") => Line::from("Stopped: its agent is gone."),
        _ => Line::from("Stopped."),
    }
}

/// The card of one job.
/// A skill's name, suggested from the job's request for the person to
/// keep or change (specs/101): its words up to the first stop (a colon,
/// a full stop, a semicolon or a line's end), whole words within the
/// name's 60 characters. None when nothing is left.
fn suggested(request: &str) -> Option<Outside> {
    const MAX: usize = 60;
    let head = request
        .split([':', '.', ';', '\n', '?', '!'])
        .next()
        .unwrap_or_default()
        .trim();
    let mut name = String::new();
    for w in head.split_whitespace() {
        let next = if name.is_empty() {
            w.to_string()
        } else {
            format!("{name} {w}")
        };
        if next.chars().count() > MAX {
            break;
        }
        name = next;
    }
    (!name.is_empty()).then(|| Outside::new(&name, MAX))
}

pub fn track(job: &Job, steps: &[Step]) -> Card {
    let mut c = Card::new(Icon::CheckCircle, LABEL)
        .touch()
        .with(Block::Heading(Line::from(Outside::new(&job.request, 300))))
        .with(Block::Note(stands(job, steps)))
        .with(Block::Track(steps.iter().map(|s| stage(job, s)).collect()));
    let at = steps.iter().find(|s| s.n == job.step);
    let mut blocks = vec![];
    match (job.state.as_str(), at) {
        ("running", Some(s)) if s.kind == Kind::Ask && s.began_at.is_some() => {
            blocks.push(Block::Quote(Outside::lines(
                s.question.as_deref().unwrap_or_default(),
                300,
            )));
            blocks.push(Block::Form(vec![Field {
                id: "text",
                label: Words::new("Your answer"),
                input: Input::Text {
                    value: None,
                    max: 300,
                },
            }]));
            blocks.push(Block::Buttons {
                actions: vec![
                    Action {
                        verb: "answer",
                        label: Words::new("Answer"),
                        style: Style::Main,
                        target: Target::Post {
                            path: "act",
                            collect: &["text"],
                        },
                    },
                    stop(),
                ],
                expires: None,
            });
        }
        ("running", _) => blocks.push(Block::Buttons {
            actions: vec![stop()],
            expires: None,
        }),
        ("stuck", _) => blocks.push(Block::Buttons {
            actions: vec![
                Action {
                    verb: "retry",
                    label: Words::new("Retry"),
                    style: Style::Main,
                    target: ACT,
                },
                Action {
                    verb: "skip",
                    label: Words::new("Skip this step"),
                    style: Style::Alt,
                    target: ACT,
                },
                stop(),
            ],
            expires: None,
        }),
        // A job that ended with every step proven offers its plan as a
        // skill, under a name the person types (FR-044), folded so the
        // card fits a phone (specs/101).
        _ if super::actions::savable(job, steps) => {
            blocks.push(Block::Details {
                key: "skill",
                summary: Words::new("Save this plan as a skill"),
                open: false,
                blocks: vec![
                    Block::Note("Run it again by name, in a chat or on a schedule.".into()),
                    Block::Form(vec![Field {
                        id: "name",
                        label: Words::new("Skill name"),
                        input: Input::Text {
                            value: suggested(&job.request),
                            max: 60,
                        },
                    }]),
                    Block::Buttons {
                        actions: vec![Action {
                            verb: "save",
                            label: Words::new("Save as skill"),
                            style: Style::Alt,
                            target: Target::Post {
                                path: "act",
                                collect: &["name"],
                            },
                        }],
                        expires: None,
                    },
                ],
            });
        }
        _ if job.skill.is_some() => blocks.push(Block::Buttons {
            actions: vec![Action {
                verb: "skills",
                label: Words::new("Your skills"),
                style: Style::Small,
                target: Target::Open,
            }],
            expires: None,
        }),
        _ => {}
    }
    if !blocks.is_empty() {
        c = c.with(Block::Group {
            id: RowId::new(&job.id),
            blocks,
            edit: vec![],
        });
    }
    if job.live() { c.poll(POLL) } else { c }
}

fn none() -> Card {
    Card::new(Icon::CheckCircle, LABEL)
        .touch()
        .with(Block::Heading("Your jobs".into()))
        .with(Block::Note(
            "No job is running. Your agent hands one over when work can't finish in one sitting, and asks you before it starts.".into(),
        ))
}

// -- Drawing, from the person's rows -----------------------------------------

pub fn draw_track<'a>(
    cx: &'a mut Cx<'_>,
    about: Option<String>,
) -> BoxFuture<'a, Result<Card, Refusal>> {
    Box::pin(async move {
        // What it is about, looked up as the owner; with nothing named,
        // the newest job that is not finished, else the newest.
        let job = match &about {
            Some(id) => store::get(&cx.rows, id).await?,
            None => {
                let all = store::list(&cx.rows, true).await?;
                all.iter().find(|j| j.live()).or(all.first()).cloned()
            }
        };
        let Some(job) = job else {
            return Ok(none());
        };
        let steps = store::steps(&cx.rows, &job.id).await?;
        Ok(track(&job, &steps))
    })
}

// -- The skills card (specs/108 US6; specs/093 FR-045, FR-048) ---------------------

pub const SKILLS_LABEL: Words = Words::new("Skills");

/// The most skills the card lists.
const SHOWN: usize = 50;

fn times(n: i32) -> Words {
    match n {
        1 => Words::new("Used 1 time"),
        n => Words::fill("Used {} times", vec![Slot::Num(i64::from(n))]),
    }
}

/// One skill: the person's name for it, how it has done, and Remove.
fn skill_row(s: &Shown) -> Row {
    let mut sub = Line::new();
    if !s.reads {
        // Its file is no plan any more: said in place of its counts.
        sub = sub.then("Its file can no longer be read as a plan");
    } else {
        // Two jobs in a row that did not end with every step proven:
        // said first (FR-048).
        if s.counts.fails >= 2 {
            sub = sub.then(Words::fill(
                "Did not end fully proven the last {} times · ",
                vec![Slot::Num(i64::from(s.counts.fails))],
            ));
        }
        sub = sub.then(times(s.counts.used)).then(" · ").then(Words::fill(
            "{} ended with every step proven",
            vec![Slot::Num(i64::from(s.counts.proven))],
        ));
    }
    Row {
        title: Line::from(Outside::new(&s.name, 60)),
        sub: Some(sub),
        actions: vec![Action {
            verb: "remove",
            label: Words::new("Remove"),
            style: Style::Danger {
                ask: Words::new("Remove this skill? A schedule that runs it is paused."),
                go: Words::new("Remove it"),
                keep: Words::new("Keep it"),
            },
            target: ACT,
        }],
        more: vec![],
        id: RowId::new(&s.slug),
    }
}

/// The person's skills.
pub fn skills(all: &[Shown]) -> Card {
    let c = Card::new(Icon::CheckCircle, SKILLS_LABEL)
        .touch()
        .with(Block::Heading("Your skills".into()));
    if all.is_empty() {
        return c.with(Block::Note(
            "You have no skills. A job that ends with every step proven offers to save its plan as one.".into(),
        ));
    }
    c.with(Block::Note(
        "A skill is a plan your agent wrote that once ran to the end, kept as a file in your folder. Ask your agent to run one by its name, and you are asked before it starts. A schedule you approve with a skill starts it each time.".into(),
    ))
    .with(Block::List {
        rows: all.iter().take(SHOWN).map(skill_row).collect(),
        more: all.len().saturating_sub(SHOWN) as u32,
    })
}

pub fn draw_skills<'a>(
    cx: &'a mut Cx<'_>,
    _: Option<String>,
) -> BoxFuture<'a, Result<Card, Refusal>> {
    Box::pin(async move { Ok(skills(&super::actions::all(cx).await?)) })
}

pub fn skills_fixtures(t: &Texts) -> Vec<Fixture> {
    let of = |slug: &'static str, name: &'static str, used, proven, fails| Shown {
        slug: slug.into(),
        name: t.t(name),
        request: t.t("Plan Saturday's hike."),
        steps: 3,
        counts: Counts {
            used,
            proven,
            fails,
        },
        reads: true,
    };
    vec![
        Fixture {
            state: None,
            card: skills(&[
                of("saturday-hike", "Saturday hike", 6, 5, 0),
                of("month-end-invoices", "Month-end invoices", 3, 1, 2),
                of("weekly-shop", "Weekly shop", 1, 0, 1),
            ]),
        },
        Fixture {
            state: Some("none"),
            card: skills(&[]),
        },
        Fixture {
            state: Some("unreadable"),
            card: skills(&[
                of("saturday-hike", "Saturday hike", 6, 5, 0),
                Shown {
                    reads: false,
                    ..of("weekly-shop", "weekly-shop", 1, 0, 1)
                },
            ]),
        },
    ]
}

// -- The continue card (FR-035) ---------------------------------------------------

pub const REST_LABEL: Words = Words::new("Out of calls");

fn holds(results: i32) -> Words {
    match results {
        0 => Words::new("Its record holds no results."),
        1 => Words::new("Its record holds 1 result."),
        n => Words::fill(
            "Its record holds {} results.",
            vec![Slot::Num(i64::from(n))],
        ),
    }
}

/// The card of a run that used up its calls: what happened, in the
/// gateway's words, and the one button that takes the work up again.
pub fn rest(r: &Rest) -> Card {
    let c = Card::new(Icon::CheckCircle, REST_LABEL)
        .touch()
        .with(Block::Heading(
            "Your agent used every call one sitting has".into(),
        ))
        .with(Block::Note(
            Line::from("It stopped before it finished. ").then(holds(r.results)),
        ));
    match r.state.as_str() {
        "offered" => c
            .with(Block::Note(
                "Continue lets it carry on in the background with what it found. If more steps are needed, it asks you first.".into(),
            ))
            .with(Block::Group {
                id: RowId::new(&r.id),
                blocks: vec![Block::Buttons {
                    actions: vec![Action {
                        verb: "continue",
                        label: Words::new("Continue"),
                        style: Style::Main,
                        target: ACT,
                    }],
                    expires: None,
                }],
                edit: vec![],
            }),
        "due" => c
            .with(Block::Note(
                "Continuing in the background. What comes of it is posted in this chat.".into(),
            ))
            .poll(POLL),
        _ => c.with(Block::Note(
            "Continued. What came of it is in the chat.".into(),
        )),
    }
}

fn no_rest() -> Card {
    Card::new(Icon::CheckCircle, REST_LABEL)
        .touch()
        .with(Block::Note("Nothing is waiting to be continued.".into()))
}

pub fn draw_rest<'a>(
    cx: &'a mut Cx<'_>,
    about: Option<String>,
) -> BoxFuture<'a, Result<Card, Refusal>> {
    Box::pin(async move {
        let found = match &about {
            Some(id) => store::rest(&cx.rows, id).await?,
            None => None,
        };
        Ok(found.as_ref().map(rest).unwrap_or_else(no_rest))
    })
}

pub fn rest_fixtures(_: &Texts) -> Vec<Fixture> {
    let of = |state: &str, results| Rest {
        id: "0123456789abcdef0123456789abcdef".into(),
        agent: "robin".into(),
        chat: None,
        run: 1,
        results,
        state: state.into(),
    };
    vec![
        Fixture {
            state: None,
            card: rest(&of("offered", 7)),
        },
        Fixture {
            state: Some("continuing"),
            card: rest(&of("due", 1)),
        },
        Fixture {
            state: Some("continued"),
            card: rest(&of("done", 0)),
        },
        Fixture {
            state: Some("none"),
            card: no_rest(),
        },
    ]
}

// -- Fixtures ------------------------------------------------------------------

/// The fixtures' "now".
const DAY: i64 = 1_768_539_600;

fn job(t: &Texts, state: &str, step: i32, why: &str) -> Job {
    Job {
        id: "0123456789abcdef0123456789abcdef".into(),
        agent: "robin".into(),
        chat: None,
        request: t
            .t("Plan Saturday's hike: check the weather and the ferry, and ask me which trail."),
        state: state.into(),
        step,
        sittings: step,
        taken_run: None,
        skill: None,
        ended_why: why.into(),
        made_at: DAY - 3_600,
        moved_at: DAY,
        ended_at: (!matches!(state, "running" | "stuck")).then_some(DAY),
    }
}

fn step(t: &Texts, n: i32, kind: Kind, title: &'static str, about: &'static str) -> Step {
    Step {
        n,
        kind,
        title: t.t(title),
        about: t.t(about),
        tool: (kind == Kind::Do).then(|| "google_calendar_add".to_string()),
        args: None,
        hours: None,
        question: (kind == Kind::Ask).then(|| t.t("Which trail: the ridge or the lake?")),
        state: "open".into(),
        proof: None,
        note: String::new(),
        tries: 0,
        sittings: 0,
        why: None,
        wait_run: None,
        wake_at: None,
        began_at: None,
    }
}

/// The sample plan: five steps and Final Review, the first `proven` of
/// them proven.
fn plan(t: &Texts, proven: i32) -> Vec<Step> {
    let mut steps = vec![
        step(
            t,
            1,
            Kind::Find,
            "Check the weather",
            "Saturday's forecast for the hills",
        ),
        step(
            t,
            2,
            Kind::Find,
            "Check the ferry",
            "The first sailing and the last one back",
        ),
        step(
            t,
            3,
            Kind::Ask,
            "Choose the trail",
            "You pick between the two",
        ),
        step(
            t,
            4,
            Kind::Wait,
            "Wait for the forecast",
            "Friday evening's is the one that counts",
        ),
        step(
            t,
            5,
            Kind::Do,
            "Put it in the calendar",
            "The hike, with the ferry times",
        ),
        step(t, 6, Kind::Final, "Final Review", ""),
    ];
    let proofs = [
        Proof::Find {
            new: 2,
            before: 1,
            empty: 0,
        },
        Proof::Find {
            new: 1,
            before: 0,
            empty: 1,
        },
        Proof::Ask,
        Proof::Waited { hours: 20 },
        Proof::Do {
            tool: "google_calendar_add".into(),
            before: false,
            looked: false,
        },
        Proof::Result,
    ];
    for (s, p) in steps.iter_mut().zip(proofs).take(proven.max(0) as usize) {
        s.state = "proven".into();
        s.proof = Some(p);
    }
    steps
}

pub fn track_fixtures(t: &Texts) -> Vec<Fixture> {
    use super::proof::Why;
    let fixture = |state: &'static str, job: Job, steps: Vec<Step>| Fixture {
        state: Some(state),
        card: track(&job, &steps),
    };
    let asking = {
        let mut s = plan(t, 2);
        s[2].began_at = Some(DAY);
        s
    };
    let waiting = {
        let mut s = plan(t, 3);
        s[3].hours = Some(20);
        s[3].began_at = Some(DAY);
        s[3].wake_at = Some(DAY + 20 * 3_600);
        s
    };
    let stuck = {
        let mut s = plan(t, 1);
        s[1].state = "stuck".into();
        s[1].why = Some(Why::NoNew);
        s[1].tries = 2;
        s
    };
    let skipped = {
        let mut s = plan(t, 6);
        s[1].state = "skipped".into();
        s[1].proof = None;
        s
    };
    vec![
        Fixture {
            state: Some("none"),
            card: none(),
        },
        fixture("running", job(t, "running", 2, ""), plan(t, 1)),
        fixture("asking", job(t, "running", 3, ""), asking),
        fixture("waiting", job(t, "running", 4, ""), waiting),
        fixture("stuck", job(t, "stuck", 2, ""), stuck),
        fixture("skipped", job(t, "done", 6, ""), skipped),
        Fixture {
            state: None,
            card: track(&job(t, "done", 6, ""), &plan(t, 6)),
        },
        fixture("stopped", job(t, "stopped", 2, "person"), plan(t, 1)),
        fixture(
            "saved",
            Job {
                skill: Some("0123456789abcdef0123456789abcdef".into()),
                ..job(t, "done", 6, "")
            },
            plan(t, 6),
        ),
    ]
}
