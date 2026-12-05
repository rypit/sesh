//! The goals card (ADR 0030, ADR 0040, ADR 0043 d3): the person's goals,
//! each with its state and its status line from the record of its runs,
//! and the one control only they and the operator have: cancel. About one
//! goal, that one comes first with its errand; it rides on the reply that
//! started it, so the card, not the agent, tells the person it started.
//! A title or a request is outside text; every other word is the
//! feature's or the core's.

use super::actions::{SHOWN, status_line};
use super::store::{self, Goal};
use crate::core::cards::model::words::{Line, Outside, Slot, Time, TimeStyle};
use crate::core::cards::model::{Action, Block, Card, Fact, Row, RowId, Style, Target, Value};
use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Fixture, Icon, Texts, Words};
use crate::core::runs::{Background, Status};
use futures_util::future::BoxFuture;

pub const LABEL: Words = Words::new("Goals");

/// One goal as the card shows it: the goal and its status from the record.
pub struct One<'a> {
    pub goal: &'a Goal,
    pub status: Status,
}

/// Everything the card is drawn from.
pub struct Shown<'a> {
    pub goals: &'a [One<'a>],
    /// The one it is about, first.
    pub focus: Option<&'a str>,
    /// An agent's display name, by its id; none for one that is gone.
    pub name: &'a dyn Fn(&str) -> Option<String>,
}

fn buttons(g: &Goal) -> Vec<Action> {
    if !g.live() {
        return vec![];
    }
    vec![Action {
        verb: "cancel",
        label: Words::new("Cancel"),
        style: Style::Danger {
            ask: Words::new("Stop this goal?"),
            go: Words::new("Stop it"),
            keep: Words::new("Keep it"),
        },
        target: Target::Post {
            path: "act",
            collect: &[],
        },
    }]
}

/// Where a goal stands, then what its runs came to.
fn state(o: &One) -> Line {
    let g = o.goal;
    let said = match (g.state.as_str(), g.ended_by.as_str()) {
        ("due", _) => "In progress",
        ("waiting", _) => "Waiting for you",
        ("done", _) => "Done",
        ("failed", "agent_gone") => "Stopped: its agent is gone",
        ("failed", _) => "Stopped: it failed too many times",
        ("expired", _) => "Stopped at its limit",
        ("cancelled", "operator") => "Cancelled by the operator",
        _ => "Cancelled",
    };
    Line::from(said).then(" · ").then(status_line(g, &o.status))
}

fn focus(sh: &Shown, o: &One) -> Vec<Block> {
    let g = o.goal;
    let who = match (sh.name)(&g.agent) {
        Some(n) => Value::Outside(Outside::new(&n, 100)),
        None => Value::Words(Words::new("Its agent is gone")),
    };
    let mut details = vec![Block::Fields(vec![
        Fact::new("Asked of", who),
        Fact::new(
            "Started",
            Value::Time(Time::new(g.created_at, TimeStyle::DateTime)),
        ),
        Fact::new(
            "Runs so far",
            Value::Words(Words::fill("{}", vec![Slot::Num(i64::from(g.runs))])),
        ),
    ])];
    let lines = o.status.lines();
    if !lines.is_empty() {
        // The core's words of its record: what was made, what waits.
        details.push(Block::Steps(
            lines
                .iter()
                .map(|l| Line::from(Outside::new(l, 600)))
                .collect(),
        ));
    }
    vec![
        Block::Heading(Line::from(Outside::new(&g.title, 300))),
        Block::Note(state(o)),
        Block::Fields(vec![Fact::new(
            "What you asked for",
            Value::Quote(Outside::lines(&g.request, 4000)),
        )]),
        Block::Group {
            id: RowId::new(&g.id),
            blocks: vec![Block::Buttons {
                actions: buttons(g),
                expires: None,
            }],
            edit: vec![],
        },
        Block::Details {
            key: "details",
            summary: Words::new("Details"),
            open: false,
            blocks: details,
        },
    ]
}

fn row(o: &One) -> Row {
    Row {
        title: Line::from(Outside::new(&o.goal.title, 300)),
        sub: Some(state(o)),
        actions: buttons(o.goal),
        more: vec![],
        id: RowId::new(&o.goal.id),
    }
}

/// The card: the goal it is about first, then the others.
pub fn list(sh: &Shown) -> Card {
    let mut c = Card::new(Icon::Schedule, LABEL).touch();
    let focused = sh
        .focus
        .and_then(|id| sh.goals.iter().find(|o| o.goal.id == id));
    match focused {
        Some(o) => {
            for b in focus(sh, o) {
                c = c.with(b);
            }
        }
        None => {
            c = c.with(Block::Heading("Your goals".into()));
            if sh.goals.is_empty() {
                c = c.with(Block::Note(
                    "You have no goals. Ask your agent for an errand that takes a while.".into(),
                ));
            }
        }
    }
    let others: Vec<Row> = sh
        .goals
        .iter()
        .filter(|o| focused.is_none_or(|f| f.goal.id != o.goal.id))
        .map(row)
        .collect();
    if !others.is_empty() {
        // Under the card's own title the list needs no heading of its own.
        if focused.is_some() {
            c = c.with(Block::Subheading(Words::fill(
                "Other goals ({})",
                vec![Slot::Num(others.len() as i64)],
            )));
        }
        c = c.with(Block::List {
            rows: others,
            more: 0,
        });
    }
    c
}

// -- Drawing, from the person's rows -----------------------------------------

pub fn draw_list<'a>(
    cx: &'a mut Cx<'_>,
    about: Option<String>,
) -> BoxFuture<'a, Result<Card, Refusal>> {
    Box::pin(async move {
        let mut goals = store::list(&cx.rows, SHOWN).await?;
        // What it is about, looked up as the owner: anything else is no
        // focus.
        if let Some(id) = &about
            && !goals.iter().any(|g| &g.id == id)
            && let Some(g) = store::get(&cx.rows, id).await?
        {
            goals.insert(0, g);
        }
        let mut ones = vec![];
        for g in &goals {
            let status = cx.record_status(Background::Goal, &g.id).await?;
            ones.push(One { goal: g, status });
        }
        let name = |a: &str| cx.agent_shown(a);
        Ok(list(&Shown {
            goals: &ones,
            focus: about.as_deref(),
            name: &name,
        }))
    })
}

// -- Fixtures ------------------------------------------------------------------

/// The fixtures' day: half an hour before the gallery's "now".
const DAY: i64 = 1_768_465_800;

fn sample(t: &Texts) -> Vec<Goal> {
    let one = |id: &str, title: String, request: String, state: &str, runs: i32| Goal {
        id: id.into(),
        agent: "robin".into(),
        title,
        request,
        chat: None,
        state: state.into(),
        waiting_run: None,
        next: String::new(),
        runs,
        failures: 0,
        deadline: DAY + 86_400,
        ended_by: if state == "done" { "agent" } else { "" }.into(),
        created_at: DAY - 3_600,
        ended_at: (state == "done").then_some(DAY),
    };
    vec![
        one(
            "0123456789abcdef0123456789abcdef",
            t.t("Plan the cabin weekend"),
            t.t("Find three cabins near Geilo for 14 to 16 March, and list the prices."),
            "waiting",
            2,
        ),
        one(
            "fedcba9876543210fedcba9876543210",
            t.t("Sort the receipts"),
            t.t("File this month's receipts by shop."),
            "done",
            3,
        ),
    ]
}

fn status(made: bool) -> Status {
    Status {
        came: if made {
            crate::core::runs::Came::Confirmed
        } else {
            crate::core::runs::Came::Prepared
        },
        made: if made {
            vec![("docs.upload".into(), true)]
        } else {
            vec![]
        },
        waiting: if made {
            vec![]
        } else {
            vec!["news.add".into()]
        },
        not_made: vec![],
    }
}

pub fn list_fixtures(t: &Texts) -> Vec<Fixture> {
    let goals = sample(t);
    let ones: Vec<One> = goals
        .iter()
        .map(|g| One {
            goal: g,
            status: status(g.state == "done"),
        })
        .collect();
    let hostile = match t {
        Texts::Hostile(h) => Some(h.to_string()),
        Texts::Plain => None,
    };
    let name = move |_: &str| Some(hostile.clone().unwrap_or_else(|| "Robin".into()));
    vec![
        Fixture {
            state: Some("empty"),
            card: list(&Shown {
                goals: &[],
                focus: None,
                name: &name,
            }),
        },
        Fixture {
            state: None,
            card: list(&Shown {
                goals: &ones,
                focus: None,
                name: &name,
            }),
        },
        Fixture {
            state: Some("about"),
            card: list(&Shown {
                goals: &ones,
                focus: Some(&goals[0].id),
                name: &name,
            }),
        },
    ]
}
