//! Memory's two cards: the list of what the person's agents remember
//! (`list`), with each fact's editor, profile mark, forgetting and
//! history; and the note under a reply in which memories changed
//! (`note`), whose one button puts the list in its place. Every fact is
//! outside text; every other word is memory's own.

use super::store::{self, Change, Fact};
use futures_util::future::BoxFuture;
use sesh_gateway_core::cards::model::words::{
    Line, OUTSIDE_MAX, Outside, Piece, Slot, Time, TimeStyle,
};
use sesh_gateway_core::cards::model::{Action, Block, Card, Field, Input, RowId, Style, Target};
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::{Fixture, Icon, Texts, Words};

pub const LABEL: Words = Words::new("Memory");

/// The person's facts, as the list card shows them.
pub struct Shown<'a> {
    pub facts: &'a [Fact],
    /// Every change kept, oldest first.
    pub history: &'a [Change],
    /// The profile's facts and characters.
    pub size: (i64, i64),
    pub bounds: Bounds,
    /// An agent's display name, by its id; none for one that is gone.
    pub name: &'a dyn Fn(&str) -> Option<String>,
}

/// The limits the card states.
#[derive(Clone, Copy)]
pub struct Bounds {
    pub max_chars: usize,
    pub profile_facts: i64,
    pub profile_chars: i64,
}

/// Who made a change: an agent by its display name (outside text), the
/// person, or the operator.
fn who(s: &Shown, c: &Change) -> Piece {
    match (&c.agent, c.place.as_str()) {
        (Some(a), _) => match (s.name)(a) {
            Some(n) => Outside::new(&n, 100).into(),
            None => "An agent that is gone".into(),
        },
        (None, "operator") => "The operator".into(),
        _ => "You".into(),
    }
}

/// One change as a sentence: "Robin updated this in a scheduled run".
fn said(s: &Shown, c: &Change, with_chat: bool) -> Line {
    let did = match c.kind.as_str() {
        "added" => " added this",
        "updated" => " updated this",
        "edited" => " edited this",
        "profile_on" => " put this in your profile",
        "profile_off" => " took this out of your profile",
        _ => " changed this",
    };
    let line = Line::from(who(s, c)).then(did);
    let line = match c.place.as_str() {
        "schedule" => line.then(" in a scheduled run"),
        "job" => line.then(" while working on a job"),
        "chat" if with_chat => line.then(" in a chat"),
        _ => line,
    };
    line.then(Words::fill(
        " · {}",
        vec![Slot::Time(Time::new(c.at, TimeStyle::DateTime))],
    ))
}

fn alt(verb: &'static str, label: &'static str, target: Target) -> Action {
    Action {
        verb,
        label: Words::new(label),
        style: Style::Alt,
        target,
    }
}

const ACT: Target = Target::Post {
    path: "act",
    collect: &[],
};

/// One fact: its text, who changed it last, its buttons and its history;
/// a tap away, in its place, its editor.
fn fact(s: &Shown, f: &Fact) -> Block {
    let changes: Vec<&Change> = s.history.iter().filter(|c| c.memory == f.id).collect();
    // The line under a fact is about its text: who wrote or changed it
    // last. A profile mark alone is in the history.
    let last = changes
        .iter()
        .rev()
        .find(|c| !c.kind.starts_with("profile_"))
        .or(changes.last())
        .map(|c| said(s, c, false))
        .unwrap_or_else(|| {
            Line::from("Last changed").then(Words::fill(
                " {}",
                vec![Slot::Time(Time::new(f.updated_at, TimeStyle::DateTime))],
            ))
        });
    let mut blocks = vec![
        Block::Quote(Outside::lines(&f.text, OUTSIDE_MAX)),
        Block::Note(last),
        Block::Buttons {
            actions: vec![
                alt("edit_open", "Edit", Target::Toggle),
                if f.profile {
                    alt("unmark", "Take out of my profile", ACT)
                } else {
                    alt("mark", "Add to my profile", ACT)
                },
                Action {
                    verb: "forget",
                    label: Words::new("Forget"),
                    style: Style::Danger {
                        ask: Words::new("Forget it?"),
                        go: Words::new("Forget"),
                        keep: Words::new("Keep"),
                    },
                    target: ACT,
                },
            ],
            expires: None,
        },
    ];
    if !changes.is_empty() {
        blocks.push(Block::Details {
            key: "history",
            summary: Words::new("History"),
            open: false,
            blocks: vec![Block::Steps(
                changes.iter().map(|c| said(s, c, true)).collect(),
            )],
        });
    }
    Block::Group {
        id: RowId::new(&f.id.to_string()),
        blocks,
        edit: vec![
            Block::Form(vec![Field {
                id: "text",
                label: Words::new("The memory's text"),
                input: Input::TextArea {
                    value: Some(Outside::lines(&f.text, OUTSIDE_MAX)),
                    max: u32::try_from(s.bounds.max_chars).unwrap_or(u32::MAX),
                },
            }]),
            Block::Buttons {
                actions: vec![
                    Action {
                        verb: "edit",
                        label: Words::new("Save"),
                        style: Style::Main,
                        target: Target::Post {
                            path: "act",
                            collect: &["text"],
                        },
                    },
                    alt("edit_cancel", "Cancel", Target::Toggle),
                ],
                expires: None,
            },
        ],
    }
}

/// The list card: the profile's size, the profile's facts, then
/// everything else. Forgetting everything is not offered here: a frame
/// can't be asked for the words that confirm it.
pub fn list(s: &Shown) -> Card {
    let mut c = Card::new(Icon::Psychology, LABEL)
        .touch()
        .with(Block::Heading("What I remember about you".into()))
        .with(Block::Note(Line::from(Words::fill(
            "Your profile is what your agents are shown in every chat: {} of {} facts, {} of {} characters.",
            vec![
                Slot::Num(s.size.0),
                Slot::Num(s.bounds.profile_facts),
                Slot::Num(s.size.1),
                Slot::Num(s.bounds.profile_chars),
            ],
        ))));
    // The facts can be many: they scroll in their own box, so the card
    // fits a phone (specs/101).
    let mut facts = vec![];
    for (title, in_profile) in [("Your profile", true), ("Everything else", false)] {
        let part: Vec<&Fact> = s.facts.iter().filter(|f| f.profile == in_profile).collect();
        if part.is_empty() {
            continue;
        }
        facts.push(Block::Subheading(Words::new(title)));
        for f in part {
            facts.push(fact(s, f));
        }
    }
    if !facts.is_empty() {
        c = c.with(Block::Scroll(facts));
    }
    if s.facts.is_empty() {
        c = c.with(Block::Note(
            "Your agents remember nothing about you yet.".into(),
        ));
    }
    c
}

/// The note: `name`'s counts in memory's words, and the button that puts
/// the list in its place. No fact, no link.
pub fn note(name: &str, (added, updated, forgotten): (i64, i64, i64)) -> Card {
    let mut line = Line::from(Outside::new(name, 64));
    let mut first = true;
    for (n, one, many) in [
        (added, " saved {} memory", " saved {} memories"),
        (updated, " updated {} memory", " updated {} memories"),
        (forgotten, " forgot {} memory", " forgot {} memories"),
    ] {
        if n <= 0 {
            continue;
        }
        if !first {
            line = line.then(",");
        }
        first = false;
        line = line.then(Words::fill(
            if n == 1 { one } else { many },
            vec![Slot::Num(n)],
        ));
    }
    if first {
        line = line.then(" changed no memories");
    }
    Card::new(Icon::Psychology, LABEL)
        .with(Block::Heading(line.then(".")))
        .with(Block::Buttons {
            actions: vec![Action {
                verb: "open",
                label: Words::new("See what I remember"),
                style: Style::Small,
                target: Target::Open,
            }],
            expires: None,
        })
}

/// The note's counts as its `about` holds them: `added.updated.forgotten`.
pub fn counts_about(c: (i64, i64, i64)) -> String {
    format!("{}.{}.{}", c.0, c.1, c.2)
}

/// The counts in a note's `about`; anything else counts nothing.
pub fn counts_of(about: Option<&str>) -> (i64, i64, i64) {
    let n: Vec<i64> = about
        .unwrap_or_default()
        .split('.')
        .map(|x| x.parse::<i64>().unwrap_or(0).clamp(0, 999))
        .collect();
    match n.as_slice() {
        [a, u, f] => (*a, *u, *f),
        _ => (0, 0, 0),
    }
}

// -- Drawing, from the person's rows -----------------------------------------

pub fn draw_list<'a>(
    cx: &'a mut Cx<'_>,
    _: Option<String>,
) -> BoxFuture<'a, Result<Card, Refusal>> {
    Box::pin(async move {
        let l = super::limits(cx);
        let facts = store::newest(&cx.rows, l.max_facts).await?;
        let size = store::profile_size(&cx.rows).await?;
        // A history that can't be read leaves the facts shown without it.
        let history = store::history(&cx.rows).await.unwrap_or_default();
        let name = |a: &str| cx.agent_shown(a);
        Ok(list(&Shown {
            facts: &facts,
            history: &history,
            size,
            bounds: l.bounds(),
            name: &name,
        }))
    })
}

pub fn draw_note<'a>(
    cx: &'a mut Cx<'_>,
    about: Option<String>,
) -> BoxFuture<'a, Result<Card, Refusal>> {
    Box::pin(async move {
        let name = cx
            .agent
            .as_ref()
            .map(|a| a.shown.clone())
            .unwrap_or_else(|| sesh_core::DEFAULT_AGENT_NAME.to_string());
        Ok(note(&name, counts_of(about.as_deref())))
    })
}

// -- Fixtures ------------------------------------------------------------------

/// The fixtures' day: an hour and a half before the gallery's "now".
const DAY: i64 = 1_768_462_200;

fn sample(t: &Texts) -> (Vec<Fact>, Vec<Change>) {
    let f = |id: i64, text: String, profile: bool| Fact {
        id,
        text,
        profile,
        updated_at: DAY,
        updated: "2026-01-15".into(),
    };
    let facts = vec![
        f(1, t.t("Ana's daughter Mia is allergic to peanuts."), true),
        f(2, t.t("The bins go out on Tuesday evenings."), false),
        f(3, t.t("Ana prefers the window seat on trains."), false),
    ];
    let c = |memory: i64, kind: &str, agent: Option<&str>, place: &str, at: i64| Change {
        memory,
        kind: kind.into(),
        agent: agent.map(String::from),
        place: place.into(),
        at,
    };
    let history = vec![
        c(1, "added", Some("robin"), "chat", DAY - 86_400),
        c(1, "profile_on", None, "card", DAY - 3_600),
        c(2, "added", Some("robin"), "schedule", DAY - 7_200),
        c(2, "edited", None, "card", DAY),
        c(3, "updated", None, "operator", DAY),
    ];
    (facts, history)
}

pub fn list_fixtures(t: &Texts) -> Vec<Fixture> {
    let (facts, history) = sample(t);
    let hostile = match t {
        Texts::Hostile(h) => Some(h.to_string()),
        Texts::Plain => None,
    };
    let name = move |_: &str| Some(hostile.clone().unwrap_or_else(|| "Robin".into()));
    let bounds = super::Limits::default().bounds();
    vec![
        Fixture {
            state: Some("empty"),
            card: list(&Shown {
                facts: &[],
                history: &[],
                size: (0, 0),
                bounds,
                name: &name,
            }),
        },
        Fixture {
            state: None,
            card: list(&Shown {
                facts: &facts,
                history: &history,
                size: (1, 42),
                bounds,
                name: &name,
            }),
        },
    ]
}

pub fn note_fixtures(t: &Texts) -> Vec<Fixture> {
    vec![
        Fixture {
            state: None,
            card: note(&t.t("Robin"), (2, 1, 0)),
        },
        Fixture {
            state: Some("forgot"),
            card: note(&t.t("Robin"), (0, 0, 1)),
        },
    ]
}
