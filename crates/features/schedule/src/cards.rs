//! The schedules card (ADR 0029, ADR 0040, ADR 0043 d3): the person's
//! schedules, each with the controls only they and the operator have
//! (pause or resume and cancel in sight; extend, and whether it may notify
//! them during quiet hours, under the schedule's "More"), and their
//! notification settings. About
//! one schedule, that one comes first with its details; the same card in a
//! larger shell is their own page (`/p/schedule/list/<grant>`). A name or
//! a request is outside text; every other word is the feature's.

use super::store::{self, Schedule};
use futures_util::future::BoxFuture;
use sesh_gateway_core::cards::model::words::{Line, Outside, Slot, Time, TimeStyle};
use sesh_gateway_core::cards::model::{
    Action, Block, Card, Fact, Field, Input, Row, RowId, SiteView, Style, Target, Value,
};
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::{Fixture, Icon, Texts, Words};
use sesh_gateway_core::notify::{NotifySettings, clock};

pub const LABEL: Words = Words::new("Schedules");

/// Everything the card is drawn from.
pub struct Shown<'a> {
    pub schedules: &'a [Schedule],
    /// The one it is about, first.
    pub focus: Option<&'a Schedule>,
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
        ("paused", "recipe_gone") => Line::from("Paused: its recipe is gone"),
        ("paused", "operator") => Line::from("Paused by the operator"),
        ("paused", _) => Line::from("Paused"),
        ("cancelled", "") if s.ended_by == "operator" => Line::from("Cancelled by the operator"),
        ("cancelled", _) => Line::from("Cancelled"),
        _ => Line::from(Words::fill("Ended {}", vec![at(s.ends_at)])),
    }
}

/// How it runs, in the gateway's words (shown as text it made).
fn runs(s: &Schedule) -> Outside {
    let w = s.trigger.as_ref().map(|t| t.words()).unwrap_or_default();
    let mut c = w.chars();
    let first: String = c
        .next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default();
    Outside::new(&first, 200)
}

fn focus(sh: &Shown, s: &Schedule) -> Vec<Block> {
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
    if let Some(url) = s.trigger.as_ref().and_then(|t| t.watched()) {
        details.push(Fact::new("Watches", Value::Site(SiteView::of(url))));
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
    vec![
        Block::Heading(Line::from(Outside::new(&s.name, 300))),
        Block::Note(Line::from(runs(s)).then(" · ").and(state(s))),
        Block::Fields(vec![match &s.recipe {
            Some(r) => Fact::new(
                "Each time, it starts your recipe",
                Value::Outside(Outside::new(r, 100)),
            ),
            None => Fact::new(
                "Each time, your agent is asked",
                Value::Quote(Outside::lines(&s.request, 4000)),
            ),
        }]),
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
    ]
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
        .filter(|s| sh.focus.is_none_or(|f| f.id != s.id))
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

pub fn sample(t: &Texts) -> Vec<Schedule> {
    use super::trigger::{Asked, Day, Trigger};
    let one = |id: &str, name: String, request: String, trigger: Trigger, state: &str| Schedule {
        id: id.into(),
        agent: "robin".into(),
        name,
        request,
        trigger: Some(trigger),
        recipe: None,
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
    };
    let weekdays = [Day::Mon, Day::Tue, Day::Wed, Day::Thu, Day::Fri];
    let morning = Trigger::of(
        Asked {
            at: Some("07:00"),
            days: Some(&weekdays),
            ..Asked::default()
        },
        1,
    )
    .expect("a trigger");
    let parcel = Trigger::Watch {
        url: t.t("https://parcels.example/track/1"),
        minutes: 240,
    };
    vec![
        one(
            "0123456789abcdef0123456789abcdef",
            t.t("Ferry times"),
            t.t("Tell me the first sailing from Lauvik each morning."),
            morning,
            "active",
        ),
        one(
            "fedcba9876543210fedcba9876543210",
            t.t("Parcel"),
            t.t("Tell me when the parcel's status changes."),
            parcel,
            "paused",
        ),
    ]
}

pub fn list_fixtures(t: &Texts) -> Vec<Fixture> {
    let schedules = sample(t);
    let recipe: Vec<Schedule> = schedules
        .first()
        .map(|s| Schedule {
            name: t.t("Sunday hike"),
            request: String::new(),
            recipe: Some(t.t("Weekend hike plan")),
            ..s.clone()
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
        // One that starts a recipe each time, in place of a request.
        Fixture {
            state: Some("recipe"),
            card: list(&Shown {
                schedules: &recipe,
                focus: recipe.first(),
                settings: &quiet,
                now: DAY,
                name: &name,
            }),
        },
    ]
}
