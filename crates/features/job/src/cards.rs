//! The job's card (specs/093 FR-049 to FR-051): its steps down one
//! line, each with its mark, built from the job's rows alone. A step's
//! title, what it is for, a question and the request are an agent's
//! words: outside text. Every other word, and every button, is the
//! gateway's. No button approves a change: they stop the job, answer its
//! question, or retry or skip the step it is stuck at.

use super::plan::Kind;
use super::proof::Proof;
use super::skill::Skill;
use super::store::{self, Counts, Job, Rest, Step};
use futures_util::future::BoxFuture;
use sesh_gateway_core::cards::folder as files;
use sesh_gateway_core::cards::model::words::{Line, Outside, Slot, Time, TimeStyle};
use sesh_gateway_core::cards::model::{
    Action, Block, Card, Field, Input, Mark, Row, RowId, Stage, Style, Target,
};
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::{Fixture, Icon, Texts, Words};
use sesh_gateway_core::folders::paths;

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
        // skill, under a name the person types (FR-046), folded so the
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

// -- The skills card and a skill's page (FR-046 to FR-053) ------------------------

pub const SKILLS_LABEL: Words = Words::new("Skills");

/// The most skills the card lists.
const SHOWN: usize = 50;

fn times(n: i32) -> Words {
    match n {
        1 => Words::new("Used 1 time"),
        n => Words::fill("Used {} times", vec![Slot::Num(i64::from(n))]),
    }
}

/// One skill as the card lists it.
pub struct Listed {
    pub slug: String,
    /// What its file reads as; none for a file that is no plan.
    pub skill: Option<Skill>,
    pub counts: Option<Counts>,
    /// Its file is not at the version the person last made or approved.
    pub changed: bool,
}

/// Where a skill stands, in one line: what needs the person first.
fn standing(l: &Listed) -> Line {
    if l.skill.is_none() {
        return Line::from("Its file is no plan sesh can read; nothing runs it until you fix it");
    }
    if l.changed {
        return Line::from("Changed since you approved it; a schedule waits for your approval");
    }
    let Some(c) = &l.counts else {
        return Line::from(times(0));
    };
    let mut sub = Line::new();
    // Two jobs in a row that did not end with every step proven: said
    // first.
    if c.fails >= 2 {
        sub = sub.then(Words::fill(
            "Did not end fully proven the last {} times · ",
            vec![Slot::Num(i64::from(c.fails))],
        ));
    }
    sub.then(times(c.used)).then(" · ").then(Words::fill(
        "{} ended with every step proven",
        vec![Slot::Num(i64::from(c.proven))],
    ))
}

fn title_of(l: &Listed) -> Line {
    match &l.skill {
        Some(s) => Line::from(Outside::new(&s.name, 60)),
        None => Line::from(Outside::new(&l.slug, 80)),
    }
}

/// One skill: its name, where it stands, and Open.
fn skill_row(l: &Listed) -> Row {
    Row {
        title: title_of(l),
        sub: Some(standing(l)),
        actions: vec![Action {
            verb: "open",
            label: Words::new("Open"),
            style: Style::Small,
            target: Target::Open,
        }],
        more: vec![],
        id: RowId::new(&l.slug),
    }
}

/// The person's skills.
pub fn skills(all: &[Listed]) -> Card {
    let c = Card::new(Icon::CheckCircle, SKILLS_LABEL)
        .touch()
        .with(Block::Heading("Your skills".into()));
    if all.is_empty() {
        return c.with(Block::Note(
            "You have no skills. A job that ends with every step proven offers to save its plan as one.".into(),
        ));
    }
    c.with(Block::Note(
        "A skill is a plan that once ran to the end, kept as a file you can read and change. Ask your agent to run one by its name, and you are asked before it starts.".into(),
    ))
    .with(Block::List {
        rows: all.iter().take(SHOWN).map(skill_row).collect(),
        more: all.len().saturating_sub(SHOWN) as u32,
    })
}

/// One skill's page.
pub struct Page {
    pub listed: Listed,
    /// The line that does not read, for a file that is no plan.
    pub bad_line: Option<usize>,
    pub file: files::Shown,
}

/// A step of a skill as its page draws it: open, as a job's plan is.
fn planned(s: &super::plan::Step) -> Stage {
    let under = match (&s.question, s.hours) {
        (Some(q), _) => Some(Line::from("Asks you: ").then(Outside::new(q, 300))),
        (None, Some(h)) => Some(Line::from(Words::fill(
            "Waits {} hours",
            vec![Slot::Num(i64::from(h))],
        ))),
        _ => None,
    };
    Stage {
        mark: Mark::Open,
        title: Line::from(Outside::new(&s.title, 60)),
        about: Some(Line::from(Outside::new(&s.about, 200))),
        under,
    }
}

/// A skill's page: what it is for, its plan, its file with Edit, History
/// and Put back, and the buttons that need the person.
pub fn page(p: &Page) -> Card {
    let l = &p.listed;
    let mut c = Card::new(Icon::CheckCircle, SKILLS_LABEL)
        .touch()
        .with(Block::Heading(title_of(l)))
        .with(Block::Note(standing(l)));
    match &l.skill {
        Some(s) => {
            c = c.with(Block::Quote(Outside::lines(&s.request, 2000)));
            let mut stages: Vec<Stage> = s.steps.iter().map(planned).collect();
            stages.push(Stage {
                mark: Mark::Open,
                title: Line::from("Final Review"),
                about: None,
                under: None,
            });
            c = c.with(Block::Track(stages));
        }
        None => {
            if let Some(n) = p.bad_line {
                c = c.with(Block::Note(Line::from(Words::fill(
                    "Line {} does not read as a plan: a name line, the request, a steps heading and numbered steps.",
                    vec![Slot::Num(n as i64)],
                ))));
            }
        }
    }
    c = c.with(Block::Details {
        key: "file",
        summary: Words::new("Its file"),
        open: false,
        blocks: files::file_blocks(&p.file),
    });
    let mut actions = vec![];
    if l.changed && l.counts.is_some() {
        if l.skill.is_some() {
            actions.push(Action {
                verb: "approve",
                label: Words::new("Approve the change"),
                style: Style::Main,
                target: ACT,
            });
        }
        actions.push(Action {
            verb: "put_back",
            label: Words::new("Put it back"),
            style: Style::Alt,
            target: ACT,
        });
    }
    let mut blocks = vec![];
    if !actions.is_empty() {
        blocks.push(Block::Buttons {
            actions,
            expires: None,
        });
    }
    blocks.push(Block::Details {
        key: "more",
        summary: Words::new("More"),
        open: false,
        blocks: vec![Block::Buttons {
            actions: vec![
                Action {
                    verb: "remove",
                    label: Words::new("Remove"),
                    style: Style::Danger {
                        ask: Words::new("Remove this skill? A schedule that runs it is paused."),
                        go: Words::new("Remove it"),
                        keep: Words::new("Keep it"),
                    },
                    target: ACT,
                },
                Action {
                    verb: "skills",
                    label: Words::new("Your skills"),
                    style: Style::Small,
                    target: Target::Open,
                },
            ],
            expires: None,
        }],
    });
    c.with(Block::Group {
        id: RowId::new(&l.slug),
        blocks,
        edit: vec![],
    })
}

/// The skills card: the list, or one skill's page when it is `about` a
/// skill's slug.
pub fn draw_skills<'a>(
    cx: &'a mut Cx<'_>,
    about: Option<String>,
) -> BoxFuture<'a, Result<Card, Refusal>> {
    Box::pin(async move {
        let counts = store::counts(&cx.rows).await?;
        let listed = |f: &super::actions::Found| {
            let digest = paths::digest(&f.path);
            let c = counts.iter().find(|c| c.path_digest == digest).cloned();
            Listed {
                slug: super::skill::slug_of(&f.path).to_string(),
                skill: f.skill.clone(),
                changed: c.as_ref().is_some_and(|c| c.approved != f.version),
                counts: c,
            }
        };
        let Some(slug) = about else {
            let all = super::actions::skills_all(cx).await?;
            let mut rows: Vec<Listed> = all.iter().map(listed).collect();
            rows.sort_by_key(|l| {
                l.skill
                    .as_ref()
                    .map_or(l.slug.clone(), |s| s.name.to_lowercase())
            });
            return Ok(skills(&rows));
        };
        let path = format!("{}{slug}.md", super::skill::TOP);
        let ok = slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        let found = match ok {
            true => super::actions::skill_at(cx, &path).await?,
            false => None,
        };
        let Some(f) = found else {
            return Err(Refusal::NotFound);
        };
        let folder = cx.folder()?;
        let (history, more) = files::changes(&folder, &path).await.unwrap_or_default();
        let bad_line = super::skill::bad_line(&f.text);
        Ok(page(&Page {
            file: files::Shown {
                key: slug.clone(),
                text: f.text.clone(),
                version: f.version.clone(),
                edit: true,
                lines: vec![],
                history,
                more,
                open: false,
            },
            listed: listed(&f),
            bad_line,
        }))
    })
}

pub fn skills_fixtures(t: &Texts) -> Vec<Fixture> {
    use super::plan::{Asked, Step as Planned};
    let counts = |used, proven, fails| Counts {
        path_digest: "0".repeat(32),
        approved: "a".repeat(40),
        used,
        proven,
        fails,
        made_at: DAY,
    };
    let step = |kind, title: &'static str, about: &'static str| Planned {
        kind,
        title: t.t(title),
        about: t.t(about),
        tool: None,
        args: None,
        hours: None,
        question: None,
    };
    let hike = || Skill {
        name: t.t("Saturday hike"),
        request: t
            .t("Plan Saturday's hike: check the weather and the ferry, and ask me which trail."),
        steps: vec![
            step(
                Asked::Find,
                "Check the weather",
                "Saturday's forecast for the hills",
            ),
            step(
                Asked::Find,
                "Check the ferry",
                "The first sailing and the last one back",
            ),
            Planned {
                question: Some(t.t("Which trail: the ridge or the lake?")),
                ..step(Asked::Ask, "Choose the trail", "You pick between the two")
            },
        ],
    };
    let of = |slug: &str, skill: Option<Skill>, c: Option<Counts>, changed| Listed {
        slug: slug.to_string(),
        skill,
        counts: c,
        changed,
    };
    let text = super::skill::write(&hike().name, &hike().request, &hike().steps);
    let shown = |text: String| files::Shown {
        key: "saturday-hike".into(),
        text,
        version: "b".repeat(40),
        edit: true,
        lines: vec![],
        history: vec![],
        more: 0,
        open: false,
    };
    let invoices = Skill {
        name: t.t("Month-end invoices"),
        ..hike()
    };
    vec![
        Fixture {
            state: None,
            card: skills(&[
                of("saturday-hike", Some(hike()), Some(counts(6, 5, 0)), false),
                of(
                    "month-end-invoices",
                    Some(invoices),
                    Some(counts(3, 1, 2)),
                    false,
                ),
                of(
                    "weekly-shop",
                    Some(Skill {
                        name: t.t("Weekly shop"),
                        ..hike()
                    }),
                    Some(counts(1, 0, 1)),
                    true,
                ),
                of("garden-plan", None, Some(counts(0, 0, 0)), true),
            ]),
        },
        Fixture {
            state: Some("none"),
            card: skills(&[]),
        },
        Fixture {
            state: Some("page"),
            card: page(&Page {
                listed: of("saturday-hike", Some(hike()), Some(counts(6, 5, 0)), false),
                bad_line: None,
                file: shown(text.clone()),
            }),
        },
        Fixture {
            state: Some("changed"),
            card: page(&Page {
                listed: of("saturday-hike", Some(hike()), Some(counts(6, 5, 0)), true),
                bad_line: None,
                file: shown(text.clone()),
            }),
        },
        Fixture {
            state: Some("unreadable"),
            card: page(&Page {
                listed: of("saturday-hike", None, Some(counts(6, 5, 0)), true),
                bad_line: Some(9),
                file: shown(text.replace("2. find", "2. look")),
            }),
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
