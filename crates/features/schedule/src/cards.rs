//! The schedules card (ADR 0029, ADR 0040, ADR 0043 d3; specs/119): the
//! person's schedules, each with the controls only they and the operator
//! have, and their notification settings. About one schedule, that one
//! comes first: when it runs and its next three times, its brief folded,
//! what its runs left (its last five log lines, its state and its whole
//! log), its file with Edit and its history, and Approve and Put back
//! when its file changed since they approved it. An ended one is shown
//! read-only, with Remove. The same card in a larger shell is their own
//! page (`/p/schedule/list/<grant>`). A name, the brief, the state and
//! the log are outside text; every other word is the feature's.

use super::actions::{self, FILES};
use super::file::{Brief, Def, What};
use super::store::{self, Schedule};
use futures_util::future::BoxFuture;
use sesh_gateway_core::cards::folder::{self as files, ChangeOf, LineOf};
use sesh_gateway_core::cards::model::words::{Line, Outside, Slot, Time, TimeStyle};
use sesh_gateway_core::cards::model::{
    Action, Block, Card, Fact, Field, Input, Row, RowId, Style, Target, Value,
};
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::{Fixture, Icon, Texts, Words};
use sesh_gateway_core::folders::header;
use sesh_gateway_core::notify::{NotifySettings, clock};

pub const LABEL: Words = Words::new("Schedules");

/// What the card shows of the schedule it is about, read from its files.
#[derive(Default)]
pub struct Opened {
    /// What its file says, if it reads.
    pub def: Option<Def>,
    /// Its next three times.
    pub next: Vec<i64>,
    /// Its file, its state and its log, as a file card shows them.
    pub schedule: Option<files::Shown>,
    pub state: Option<files::Shown>,
    pub log: Option<files::Shown>,
}

/// Everything the card is drawn from.
pub struct Shown<'a> {
    pub schedules: &'a [Schedule],
    /// The one it is about, first, with its files.
    pub focus: Option<(&'a Schedule, &'a Opened)>,
    pub settings: &'a NotifySettings,
    pub now: i64,
    /// An agent's display name, by its id; none for one that is gone.
    pub name: &'a dyn Fn(&str) -> Option<String>,
}

const ACT: Target = Target::Post {
    path: "act",
    collect: &[],
};

fn small(verb: &'static str, label: &'static str) -> Action {
    Action {
        verb,
        label: Words::new(label),
        style: Style::Small,
        target: ACT,
    }
}

/// The buttons a schedule in its state has: pausing (or resuming) and
/// ending in sight, extending and quiet hours under its "More". Ending
/// asks twice, in place. An ended one has Remove.
fn buttons(s: &Schedule) -> (Vec<Action>, Vec<Action>) {
    let mut seen = match s.state.as_str() {
        "active" => vec![small("pause", "Pause")],
        "paused" if s.paused_why == "changed" => vec![
            small("approve", "Approve the change"),
            small("put_back", "Put it back"),
        ],
        "paused" => vec![small("resume", "Resume")],
        _ => {
            return (
                vec![Action {
                    verb: "remove",
                    label: Words::new("Remove"),
                    style: Style::Danger {
                        ask: Words::new("Remove it and its files?"),
                        go: Words::new("Remove"),
                        keep: Words::new("Keep it"),
                    },
                    target: ACT,
                }],
                vec![],
            );
        }
    };
    let end = Action {
        verb: "cancel",
        label: Words::new("End"),
        style: Style::Danger {
            ask: Words::new("End it for good?"),
            go: Words::new("End it"),
            keep: Words::new("Keep it"),
        },
        target: ACT,
    };
    // Whether it may notify during quiet hours is the person's alone.
    let quiet = if s.rings {
        small("hush", "Keep it quiet in quiet hours")
    } else {
        small("ring", "Let it notify me in quiet hours")
    };
    seen.push(end);
    (seen, vec![quiet, small("extend", "Extend")])
}

/// One line on where a schedule stands.
fn state(s: &Schedule) -> Line {
    let at = |t: i64| Slot::Time(Time::new(t, TimeStyle::DateTime));
    match (s.state.as_str(), s.paused_why.as_str()) {
        ("active", _) if s.finished_at.is_some() => Line::from("A run said it is finished"),
        ("active", _) => match s.next_run_at {
            Some(t) => Line::from(Words::fill("Next run {}", vec![at(t)])),
            None => Line::from("Active"),
        },
        ("paused", "failures") => Line::from("Paused: it failed too many times in a row"),
        ("paused", "agent_gone") => Line::from("Paused: its agent is gone"),
        ("paused", "changed") => Line::from("Paused: its file changed since you approved it"),
        ("paused", "skill") => Line::from("Paused: its skill is gone or changed"),
        ("paused", "operator") => Line::from("Paused by the operator"),
        ("paused", _) => Line::from("Paused"),
        ("cancelled", "") if s.ended_by == "operator" => Line::from("Ended by the operator"),
        ("cancelled", _) => Line::from("Ended"),
        _ if s.ended_by == "once" => Line::from("Ended after its last time"),
        _ => Line::from(Words::fill("Ended {}", vec![at(s.ends_at)])),
    }
}

/// How it runs, in the gateway's words (shown as text it made).
fn runs(s: &Schedule) -> Outside {
    let w = s.whens().map(|(w, _)| w.words()).unwrap_or_default();
    Outside::new(&w, 300)
}

/// The brief's parts, each under its label.
fn brief(b: &Brief) -> Vec<Fact> {
    b.parts()
        .into_iter()
        .map(|(_, label, t)| Fact::new(label, Value::Quote(Outside::lines(t, 2000))))
        .collect()
}

fn focus(sh: &Shown, s: &Schedule, o: &Opened) -> Vec<Block> {
    let who = match (sh.name)(&s.agent) {
        Some(n) => Value::Outside(Outside::new(&n, 100)),
        None => Value::Words(Words::new("Its agent is gone")),
    };
    let posts = if s.chat.is_some() {
        "In the chat it was set up in"
    } else {
        "In your main chat with its agent"
    };
    let mut details = vec![Fact::new("Asked of", who)];
    if s.state == "active" && !o.next.is_empty() {
        let slots: Vec<Slot> = o
            .next
            .iter()
            .take(3)
            .map(|t| Slot::Time(Time::new(*t, TimeStyle::DateTime)))
            .collect();
        let template = match slots.len() {
            1 => "{}",
            2 => "{}, {}",
            _ => "{}, {}, {}",
        };
        details.push(Fact::new(
            "Its next times",
            Value::Words(Words::fill(template, slots)),
        ));
    }
    details.extend([
        Fact::new(
            "Ends",
            Value::Time(Time::new(s.ends_at, TimeStyle::DateTime)),
        ),
        Fact::new("Its results", Value::Words(Words::new(posts))),
        Fact::new(
            "During your quiet hours",
            Value::Words(Words::new(if s.rings {
                "It may notify you"
            } else {
                "Its results wait to notify you until they end"
            })),
        ),
    ]);
    if s.skipped > 0 {
        details.push(Fact::new(
            "Skipped",
            Value::Words(Words::fill(
                "{} times: its agent was busy when they came",
                vec![Slot::Num(i64::from(s.skipped))],
            )),
        ));
    }
    let mut out = vec![
        Block::Heading(Line::from(Outside::new(&s.name, 300))),
        Block::Note(Line::from(runs(s)).then(" · ").and(state(s))),
    ];
    match o.def.as_ref().map(|d| &d.what) {
        Some(What::Brief(b)) => out.push(Block::Details {
            key: "brief",
            summary: Words::new("What it does each time"),
            open: false,
            blocks: vec![Block::Fields(brief(b))],
        }),
        Some(What::Skill(n)) => out.push(Block::Fields(vec![Fact::new(
            "Each time, it begins your skill",
            Value::Outside(Outside::new(n, 100)),
        )])),
        None if s.live() => out.push(Block::Warn(Words::new(
            "Its file doesn't read as a schedule just now, so it doesn't run.",
        ))),
        None => {}
    }
    // What its runs left: the last five, its state and its whole log.
    let mut left = vec![];
    if let Some(log) = &o.log {
        let last: Vec<&str> = super::source::log_body(&log.text)
            .lines()
            .filter(|l| !l.trim().is_empty())
            .take(5)
            .collect();
        if !last.is_empty() {
            left.push(Block::Quote(Outside::lines(&last.join("\n"), 2000)));
        }
    }
    if let Some(st) = &o.state {
        left.push(Block::Subheading(Words::new("State")));
        left.extend(files::file_blocks(st));
    }
    if let Some(log) = &o.log {
        left.push(Block::Subheading(Words::new("Whole log")));
        left.extend(files::file_blocks(log));
    }
    if !left.is_empty() {
        out.push(Block::Details {
            key: "left",
            summary: Words::new("What its runs left"),
            open: false,
            blocks: left,
        });
    }
    if let Some(f) = &o.schedule {
        out.push(Block::Details {
            key: "file",
            summary: Words::new("Its file"),
            open: false,
            blocks: files::file_blocks(f),
        });
    }
    let (seen, mut more) = buttons(s);
    let mut more_blocks = vec![];
    if s.live() {
        more.push(Action {
            verb: "retime",
            label: Words::new("Change time"),
            style: Style::Small,
            target: Target::Post {
                path: "act",
                collect: &["when"],
            },
        });
        more_blocks.push(Block::Form(vec![Field {
            id: "when",
            label: Words::new("Calendar lines, one a line"),
            input: Input::TextArea {
                value: Some(Outside::lines(&s.when_lines.join("\n"), 800)),
                max: 800,
            },
        }]));
    }
    more_blocks.push(Block::Buttons {
        actions: more,
        expires: None,
    });
    out.push(Block::Group {
        id: RowId::new(&s.id),
        blocks: if seen.is_empty() {
            vec![]
        } else {
            let mut b = vec![Block::Buttons {
                actions: seen,
                expires: None,
            }];
            if s.live() {
                b.push(Block::Details {
                    key: "more",
                    summary: Words::new("More"),
                    open: false,
                    blocks: more_blocks,
                });
            }
            b
        },
        edit: vec![],
    });
    out.push(Block::Details {
        key: "details",
        summary: Words::new("Details"),
        open: false,
        blocks: vec![Block::Fields(details)],
    });
    out
}

fn row(s: &Schedule) -> Row {
    let (actions, more) = buttons(s);
    Row {
        title: Line::from(Outside::new(&s.name, 300)),
        sub: Some(Line::from(runs(s)).then(" · ").and(state(s))),
        actions,
        more,
        id: RowId::new(&s.id),
    }
}

/// The notification settings, as a form only the person sends.
fn settings(set: &NotifySettings) -> Vec<Block> {
    let time = |s: &str| clock(s).map(|(h, m)| (h as u8, m as u8));
    vec![
        Block::Note(Line::from(
            "Quiet hours hold notifications until they end, but for a request that waits for your answer and the results of a schedule you let notify you then. The daily limit and the switch are for results.",
        )),
        Block::Form(vec![
            Field {
                id: "quiet_from",
                label: Words::new("Quiet from"),
                input: Input::Time {
                    value: time(&set.quiet_from),
                },
            },
            Field {
                id: "quiet_to",
                label: Words::new("Quiet until"),
                input: Input::Time {
                    value: time(&set.quiet_to),
                },
            },
            Field {
                id: "daily_max",
                label: Words::new("Most result notifications a day"),
                input: Input::Number {
                    value: i64::from(set.daily_max),
                    min: 0,
                    max: 1000,
                },
            },
            Field {
                id: "results_on",
                label: Words::new("Notify me of results"),
                input: Input::Checkbox {
                    checked: set.results_on,
                },
            },
        ]),
        Block::Buttons {
            actions: vec![Action {
                verb: "save",
                label: Words::new("Save"),
                style: Style::Main,
                target: Target::Post {
                    path: "act",
                    collect: &["quiet_from", "quiet_to", "daily_max", "results_on"],
                },
            }],
            expires: None,
        },
    ]
}

/// The card: the schedule it is about first, then the others, then the
/// notification settings.
pub fn list(sh: &Shown) -> Card {
    let mut c = Card::new(Icon::EventRepeat, LABEL).touch();
    match sh.focus {
        Some((s, o)) => {
            for b in focus(sh, s, o) {
                c = c.with(b);
            }
        }
        None => {
            c = c.with(Block::Heading("Your schedules".into()));
            if sh.schedules.is_empty() {
                c = c.with(Block::Note(
                    "You have no schedules. Ask your agent to set one up.".into(),
                ));
            }
        }
    }
    let others: Vec<Row> = sh
        .schedules
        .iter()
        .filter(|s| sh.focus.is_none_or(|(f, _)| f.id != s.id))
        .map(row)
        .collect();
    if !others.is_empty() {
        // Under the card's own title the list needs no heading of its own.
        if sh.focus.is_some() {
            c = c.with(Block::Subheading(Words::fill(
                "Other schedules ({})",
                vec![Slot::Num(others.len() as i64)],
            )));
        }
        c = c.with(Block::List {
            rows: others,
            more: 0,
        });
    }
    let _ = sh.now;
    c.with(Block::Details {
        key: "notify",
        summary: Words::new("Notifications"),
        open: false,
        blocks: settings(sh.settings),
    })
}

// -- Drawing, from the person's rows -----------------------------------------

pub fn draw_list<'a>(
    cx: &'a mut Cx<'_>,
    about: Option<String>,
) -> BoxFuture<'a, Result<Card, Refusal>> {
    Box::pin(async move {
        let schedules = store::list(&cx.rows, false).await?;
        // What it is about, looked up as the owner: anything else is no
        // focus.
        let focus = match &about {
            Some(id) => store::get(&cx.rows, id).await?,
            None => None,
        };
        let opened = match &focus {
            Some(s) => opened(cx, s).await?,
            None => Opened::default(),
        };
        let settings = cx.notify_settings().await.unwrap_or_default();
        let name = |a: &str| cx.agent_shown(a);
        Ok(list(&Shown {
            schedules: &schedules,
            focus: focus.as_ref().map(|s| (s, &opened)),
            settings: &settings,
            now: cx.now,
            name: &name,
        }))
    })
}

/// A schedule's files, as its card shows them.
async fn opened(cx: &Cx<'_>, s: &Schedule) -> Result<Opened, Refusal> {
    let folder = cx.folder()?;
    let live = s.live();
    let mut o = Opened::default();
    for f in FILES {
        let path = format!("{}{f}.md", s.dir());
        let Some(t) = folder.read(&path).await? else {
            continue;
        };
        let key = format!("{}.{f}", s.id);
        let (history, more) = match f {
            "schedule" => files::changes(&folder, &path).await.unwrap_or_default(),
            _ => (vec![], 0),
        };
        let shown = files::Shown {
            lines: match f {
                "schedule" => vec![],
                "log" => lines(&key, super::source::log_body(&t.text)),
                _ => lines(&key, &t.text),
            },
            edit: live && f != "log",
            key,
            text: t.text.clone(),
            version: t.version.clone(),
            history,
            more,
            open: false,
        };
        match f {
            "schedule" => {
                o.def = Def::read(&t.text).ok();
                o.schedule = Some(shown);
            }
            "state" => o.state = Some(shown),
            _ => o.log = Some(shown),
        }
    }
    if let Some(d) = &o.def {
        o.next = d.upcoming(cx.now, 3);
    }
    Ok(o)
}

/// The lines Forget is offered on, by their marks.
fn lines(key: &str, text: &str) -> Vec<LineOf> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .take(50)
        .map(|l| LineOf {
            id: format!("{key}:{}", actions::mark(l)),
            text: l.to_string(),
        })
        .collect()
}

// -- Fixtures ------------------------------------------------------------------

/// The fixtures' "now": the morning after the gallery's, so the next run
/// reads as tomorrow at 07:00 in the gallery's Oslo.
const DAY: i64 = 1_768_539_600;

pub fn sample(t: &Texts) -> Vec<Schedule> {
    let one = |id: &str, name: String, when: &[&str], state: &str, why: &str| Schedule {
        id: id.into(),
        agent: "robin".into(),
        name,
        folder: "ferry-times".into(),
        approved: "0".repeat(40),
        when_lines: when.iter().map(|w| w.to_string()).collect(),
        tz: "Europe/Oslo".into(),
        job: None,
        chat: None,
        state: state.into(),
        paused_why: why.into(),
        ended_by: if state == "ended" {
            "once".into()
        } else {
            String::new()
        },
        next_run_at: (state == "active").then_some(DAY + 3_600),
        offered_at: None,
        ends_at: DAY + 60 * 86_400,
        period_secs: 90 * 86_400,
        extend_offered: false,
        failures: 0,
        skipped: 0,
        last_run_at: None,
        last_end: None,
        run_now: false,
        rings: state == "active",
        unread: 0,
        unread_told: false,
        finished_at: None,
        created_at: DAY - 30 * 86_400,
    };
    vec![
        one(
            "0123456789abcdef0123456789abcdef",
            t.t("Ferry times"),
            &["Mon..Fri 07:00"],
            "active",
            "",
        ),
        one(
            "fedcba9876543210fedcba9876543210",
            t.t("Bike repair check"),
            &["*-*-* 08,12,16,20:00"],
            "paused",
            "changed",
        ),
    ]
}

/// A schedule's files as a fixture draws them.
fn opened_fixture(t: &Texts, s: &Schedule, what: What) -> Opened {
    let def = Def {
        name: s.name.clone(),
        when: s.when_lines.clone(),
        whens: super::when::Whens::parse(&s.when_lines).expect("a fixture's lines"),
        tz: s.tz.clone(),
        zone: jiff::tz::TimeZone::get(&s.tz).expect("a fixture's zone"),
        what,
    };
    let shown = |f: &str, text: String, edit: bool| {
        let key = format!("{}.{f}", s.id);
        files::Shown {
            lines: match f {
                "schedule" => vec![],
                _ => lines(&key, &text),
            },
            key,
            version: "1".repeat(40),
            text,
            edit,
            history: match f {
                "schedule" => vec![ChangeOf {
                    at: DAY - 86_400,
                    kind: "made".into(),
                    from_where: "chat".into(),
                    before: None,
                    gone: vec![],
                    came: vec![header::one_line(&s.name)],
                }],
                _ => vec![],
            },
            more: 0,
            open: false,
        }
    };
    let live = s.live();
    Opened {
        next: def.upcoming(DAY, 3),
        schedule: Some(shown("schedule", def.text(), live)),
        state: Some(shown(
            "state",
            format!("{}\n", t.t("First sailing 06:40, on time.")),
            live,
        )),
        log: Some(shown(
            "log",
            format!(
                "- 2026-01-15 07:00 nothing changed · not told\n- 2026-01-14 07:00 changed · told · \"{}\"\n- 2026-01-13 07:00 could not check · not told\n",
                t.t("The first sailing moved to 06:40.")
            ),
            false,
        )),
        def: Some(def),
    }
}

pub fn list_fixtures(t: &Texts) -> Vec<Fixture> {
    let schedules = sample(t);
    let brief = What::Brief(Brief {
        each_time: t.t(
            "Read the ferry company's timetable page and tell me the first sailing from Lauvik.",
        ),
        keep: Some(t.t("The first sailing's time.")),
        changed: Some(t.t("A different first sailing, or a cancellation.")),
        not_a_finding: Some(t.t("A page that would not load.")),
        finished: None,
    });
    let first = schedules[0].clone();
    let changed = schedules[1].clone();
    let skill = Schedule {
        name: t.t("Sunday hike"),
        ..first.clone()
    };
    let ended = Schedule {
        state: "ended".into(),
        ended_by: "once".into(),
        next_run_at: None,
        ..first.clone()
    };
    let about = opened_fixture(t, &first, brief.clone());
    let about_changed = opened_fixture(t, &changed, brief.clone());
    let about_skill = opened_fixture(t, &skill, What::Skill(t.t("Weekend hike plan")));
    let about_ended = opened_fixture(t, &ended, brief);
    let hostile = match t {
        Texts::Hostile(h) => Some(h.to_string()),
        Texts::Plain => None,
    };
    let name = move |_: &str| Some(hostile.clone().unwrap_or_else(|| "Robin".into()));
    let quiet = NotifySettings {
        quiet_from: "22:00".into(),
        quiet_to: "07:00".into(),
        ..NotifySettings::default()
    };
    let card = |list_of: &[Schedule], focus: Option<(&Schedule, &Opened)>| {
        list(&Shown {
            schedules: list_of,
            focus,
            settings: &quiet,
            now: DAY,
            name: &name,
        })
    };
    vec![
        Fixture {
            state: Some("empty"),
            card: list(&Shown {
                schedules: &[],
                focus: None,
                settings: &NotifySettings::default(),
                now: DAY,
                name: &name,
            }),
        },
        Fixture {
            state: None,
            card: card(&schedules, None),
        },
        Fixture {
            state: Some("about"),
            card: card(std::slice::from_ref(&first), Some((&first, &about))),
        },
        // Its file changed since the person approved it.
        Fixture {
            state: Some("changed"),
            card: card(
                std::slice::from_ref(&changed),
                Some((&changed, &about_changed)),
            ),
        },
        // One that begins a skill each time, in place of a brief.
        Fixture {
            state: Some("skill"),
            card: card(std::slice::from_ref(&skill), Some((&skill, &about_skill))),
        },
        // An ended one, read-only, with Remove.
        Fixture {
            state: Some("ended"),
            card: card(&[], Some((&ended, &about_ended))),
        },
    ]
}
