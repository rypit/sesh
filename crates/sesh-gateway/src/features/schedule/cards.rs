//! The schedules card (ADR 0029, ADR 0040, ADR 0043 d3): the person's
//! schedules, each with the controls only they and the operator have
//! (pause or resume and cancel in sight; extend, and whether it may notify
//! them during quiet hours, under the schedule's "More"), and their
//! notification settings. About
//! one schedule, that one comes first with its details; the same card in a
//! larger shell is their own page (`/p/schedule/list/<grant>`). A name or
//! a request is outside text; every other word is the feature's. What a
//! schedule is called, does and when comes from its file at the version
//! its row names, which the folder's history keeps after the file has
//! gone (specs/108 FR-047); one whose version can't be read says so.

use super::actions::{self, Shown as Item};
use super::file::{self, Def};
use super::store::{self, Schedule};
use crate::core::cards::model::words::{Line, Outside, Slot, Time, TimeStyle};
use crate::core::cards::model::{
    Action, Block, Card, Fact, Field, Input, Row, RowId, SiteView, Style, Target, Value,
};
use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Fixture, Icon, Texts, Words};
use crate::core::notify::{NotifySettings, clock};
use futures_util::future::BoxFuture;

pub const LABEL: Words = Words::new("Schedules");

/// Everything the card is drawn from.
pub struct Shown<'a> {
    pub schedules: &'a [Item],
    /// The one it is about, first.
    pub focus: Option<&'a Item>,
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
/// cancelling in sight, extending and quiet hours under its "More".
/// Cancelling asks twice, in place.
fn buttons(s: &Schedule) -> (Vec<Action>, Vec<Action>) {
    let first = match s.state.as_str() {
        "active" => small("pause", "Pause"),
        "paused" => small("resume", "Resume"),
        _ => return (vec![], vec![]),
    };
    let cancel = Action {
        verb: "cancel",
        label: Words::new("Cancel"),
        style: Style::Danger {
            ask: Words::new("Cancel it for good?"),
            go: Words::new("Cancel it"),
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
    (vec![first, cancel], vec![quiet, small("extend", "Extend")])
}

/// One line on where a schedule stands.
fn state(s: &Schedule) -> Line {
    let at = |t: i64| Slot::Time(Time::new(t, TimeStyle::DateTime));
    match (s.state.as_str(), s.paused_why.as_str()) {
        ("active", _) => match s.next_run_at {
            Some(t) => Line::from(Words::fill("Next run {}", vec![at(t)])),
            None => Line::from("Active"),
        },
        ("paused", "failures") => Line::from("Paused: it failed too many times in a row"),
        ("paused", "agent_gone") => Line::from("Paused: its agent is gone"),
        ("paused", "skill_gone") => Line::from("Paused: its skill is gone"),
        ("paused", "file") => Line::from("Paused: its file isn't the one you approved"),
        ("paused", "operator") => Line::from("Paused by the operator"),
        ("paused", _) => Line::from("Paused"),
        ("cancelled", "") if s.ended_by == "operator" => Line::from("Cancelled by the operator"),
        ("cancelled", _) => Line::from("Cancelled"),
        ("ended", _) if s.ended_by == "once" => Line::from("Done: its one time came"),
        _ => Line::from(Words::fill("Ended {}", vec![at(s.ends_at)])),
    }
}

/// How it runs, in the gateway's words (shown as text it made).
fn runs(def: &Def) -> Outside {
    Outside::new(&def.when.words(), 200)
}

/// A schedule's name, or that its file can't be read.
fn title(i: &Item) -> Line {
    match &i.def {
        Some(d) => Line::from(Outside::new(&d.name, 300)),
        None => Line::from("A schedule whose file can't be read"),
    }
}

/// When it runs and where it stands.
fn sub(i: &Item) -> Line {
    match &i.def {
        Some(d) => Line::from(runs(d)).then(" · ").and(state(&i.row)),
        None => state(&i.row),
    }
}

/// A live schedule's next three times, none past its end: their days
/// alone where it runs at one time of day, which its line already says.
fn next_times(i: &Item, now: i64) -> Option<Fact> {
    let def = i.def.as_ref().filter(|_| i.row.state == "active")?;
    let times = actions::next_three(def, now, i.row.ends_at);
    if times.is_empty() {
        return None;
    }
    let style = if actions::one_clock(def, &times) {
        TimeStyle::Date
    } else {
        TimeStyle::DateTime
    };
    let mut line = Line::default();
    for (n, t) in times.iter().enumerate() {
        if n > 0 {
            line = line.then(", ");
        }
        line = line.and(Line::from(Words::fill(
            "{}",
            vec![Slot::Time(Time::new(*t, style))],
        )));
    }
    Some(Fact::new("Next times", Value::Line(line)))
}

fn focus(sh: &Shown, i: &Item) -> Vec<Block> {
    let s = &i.row;
    let who = match (sh.name)(&s.agent) {
        Some(n) => Value::Outside(Outside::new(&n, 100)),
        None => Value::Words(Words::new("Its agent is gone")),
    };
    let posts = if s.chat.is_some() {
        "In the chat it was set up in"
    } else {
        "In your main chat with its agent"
    };
    let mut details = vec![
        Fact::new("Asked of", who),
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
    ];
    if let Some(next) = next_times(i, sh.now) {
        details.insert(0, next);
    }
    if let Some(url) = i.def.as_ref().and_then(|d| d.watch.as_deref()) {
        details.push(Fact::new("Watches", Value::Site(SiteView::of(url))));
    }
    if let (true, Some(def)) = (s.live(), &i.def) {
        // Made of the name's letters and digits alone, and shown as text
        // sesh didn't write all the same.
        let path = format!("{}/{}", file::TOP, file::path(&file::slug(&def.name)));
        details.push(Fact::new(
            "Its times are in",
            Value::Outside(Outside::new(&def.zone, 64)),
        ));
        details.push(Fact::new(
            "Its file in your folder",
            Value::Outside(Outside::new(&path, 120)),
        ));
    }
    if s.skipped > 0 {
        details.push(Fact::new(
            "Skipped",
            Value::Words(Words::fill(
                "{} times: its agent was busy when they came",
                vec![Slot::Num(i64::from(s.skipped))],
            )),
        ));
    }
    let (seen, more) = buttons(s);
    let mut out = vec![Block::Heading(title(i)), Block::Note(sub(i))];
    if let Some(def) = &i.def {
        out.push(Block::Fields(vec![match &def.skill {
            Some(r) => Fact::new(
                "Each time, it starts your skill",
                Value::Outside(Outside::new(r, 100)),
            ),
            None => Fact::new(
                "Each time, your agent is asked",
                Value::Quote(Outside::lines(&def.request, 4000)),
            ),
        }]));
    }
    out.extend([
        Block::Group {
            id: RowId::new(&s.id),
            blocks: if seen.is_empty() {
                vec![]
            } else {
                vec![
                    Block::Buttons {
                        actions: seen,
                        expires: None,
                    },
                    Block::Details {
                        key: "more",
                        summary: Words::new("More"),
                        open: false,
                        blocks: vec![Block::Buttons {
                            actions: more,
                            expires: None,
                        }],
                    },
                ]
            },
            edit: vec![],
        },
        Block::Details {
            key: "details",
            summary: Words::new("Details"),
            open: false,
            blocks: vec![Block::Fields(details)],
        },
    ]);
    out
}

fn row(i: &Item) -> Row {
    let (actions, more) = buttons(&i.row);
    Row {
        title: title(i),
        sub: Some(sub(i)),
        actions,
        more,
        id: RowId::new(&i.row.id),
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
        Some(s) => {
            for b in focus(sh, s) {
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
        .filter(|s| sh.focus.is_none_or(|f| f.row.id != s.row.id))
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
        let schedules = actions::shown(cx, false).await?;
        // What it is about, looked up as the owner: anything else is no
        // focus. One that is over is still shown, from its file's last
        // version.
        let focus = match &about {
            Some(id) => match store::get(&cx.rows, id).await? {
                Some(row) => Some(Item {
                    def: actions::def_of(cx, &row).await?,
                    row,
                }),
                None => None,
            },
            None => None,
        };
        let settings = cx.notify_settings().await.unwrap_or_default();
        let name = |a: &str| cx.agent_shown(a);
        Ok(list(&Shown {
            schedules: &schedules,
            focus: focus.as_ref(),
            settings: &settings,
            now: cx.now,
            name: &name,
        }))
    })
}

// -- Fixtures ------------------------------------------------------------------

/// The fixtures' "now": the morning after the gallery's, so the next run
/// reads as tomorrow at 07:00 in the gallery's Oslo.
const DAY: i64 = 1_768_539_600;

pub fn sample(t: &Texts) -> Vec<Item> {
    let one = |id: &str, parts: file::Parts<'_>, state: &str| Item {
        def: file::read(&file::write(&parts)),
        row: Schedule {
            id: id.into(),
            agent: "robin".into(),
            path_digest: "0".repeat(32),
            version: "0".repeat(40),
            job: None,
            chat: None,
            state: state.into(),
            paused_why: String::new(),
            ended_by: String::new(),
            next_run_at: (state == "active").then_some(DAY + 3_600),
            offered_at: None,
            ends_at: DAY + 60 * 86_400,
            period_secs: 90 * 86_400,
            extend_offered: false,
            failures: 0,
            skipped: 0,
            page_digest: String::new(),
            seen_digest: String::new(),
            last_run_at: None,
            last_end: None,
            run_now: false,
            rings: state == "active",
            created_at: DAY - 30 * 86_400,
        },
    };
    // A name, a request and an address are what a file holds of anyone's
    // words; a hostile one that is no address is no file, and its card
    // says so.
    vec![
        one(
            "0123456789abcdef0123456789abcdef",
            file::Parts {
                name: &t.t("Ferry times"),
                when: "Mon..Fri 07:00",
                zone: "Europe/Oslo",
                watch: None,
                skill: None,
                request: &t.t("Tell me the first sailing from Lauvik each morning."),
            },
            "active",
        ),
        one(
            "fedcba9876543210fedcba9876543210",
            file::Parts {
                name: &t.t("Parcel"),
                when: "0/4:00",
                zone: "Europe/Oslo",
                watch: Some("https://parcels.example/track/1"),
                skill: None,
                request: &t.t("Tell me when the parcel's status changes."),
            },
            "paused",
        ),
    ]
}

pub fn list_fixtures(t: &Texts) -> Vec<Fixture> {
    let schedules = sample(t);
    let skill: Vec<Item> = schedules
        .first()
        .map(|s| Item {
            def: file::read(&file::write(&file::Parts {
                name: &t.t("Sunday hike"),
                when: "Sun 08:00",
                zone: "Europe/Oslo",
                watch: None,
                skill: Some("weekend-hike-plan"),
                request: "",
            })),
            row: s.row.clone(),
        })
        .into_iter()
        .collect();
    // One whose file's version can no longer be read.
    let unreadable: Vec<Item> = schedules
        .first()
        .map(|s| Item {
            def: None,
            row: Schedule {
                state: "paused".into(),
                paused_why: "file".into(),
                next_run_at: None,
                ..s.row.clone()
            },
        })
        .into_iter()
        .collect();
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
            card: list(&Shown {
                schedules: &schedules,
                focus: None,
                settings: &quiet,
                now: DAY,
                name: &name,
            }),
        },
        Fixture {
            state: Some("about"),
            card: list(&Shown {
                schedules: &schedules,
                focus: schedules.first(),
                settings: &quiet,
                now: DAY,
                name: &name,
            }),
        },
        // One that starts a skill each time, in place of a request.
        Fixture {
            state: Some("skill"),
            card: list(&Shown {
                schedules: &skill,
                focus: skill.first(),
                settings: &quiet,
                now: DAY,
                name: &name,
            }),
        },
        Fixture {
            state: Some("unreadable"),
            card: list(&Shown {
                schedules: &unreadable,
                focus: unreadable.first(),
                settings: &quiet,
                now: DAY,
                name: &name,
            }),
        },
    ]
}
