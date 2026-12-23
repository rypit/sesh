//! Memory's two cards: the person's memory files (`list`), each with its
//! text, who changed it last, and a way to correct or forget a line; and
//! the note under a reply in which memory changed (`note`), whose one
//! button puts the list in its place. Every path and every file's text
//! is outside text; every other word is memory's own.

use super::actions::row_id;
use super::{PROFILE, TOP};
use crate::core::cards::model::words::{Line, OUTSIDE_MAX, Outside, Slot, Time, TimeStyle};
use crate::core::cards::model::{Action, Block, Card, Field, Input, RowId, Style, Target};
use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Fixture, Icon, Texts, Words};
use futures_util::future::BoxFuture;

pub const LABEL: Words = Words::new("Memory");

/// One file as the card shows it.
pub struct File {
    pub path: String,
    pub version: String,
    pub text: String,
    /// When it last changed, and by whom: an agent's display name, the
    /// person, the operator, or nobody known.
    pub at: i64,
    pub by: By,
    pub versions: usize,
}

/// Who made a file's last version.
pub enum By {
    Agent(Option<String>),
    You,
    Operator,
    Sesh,
}

fn alt(verb: &'static str, label: &'static str, target: Target) -> Action {
    Action {
        verb,
        label: Words::new(label),
        style: Style::Alt,
        target,
    }
}

fn who(b: &By) -> Line {
    match b {
        By::Agent(Some(n)) => Line::from(Outside::new(n, 100)),
        By::Agent(None) => Line::from("An agent that is gone"),
        By::You => Line::from("You"),
        By::Operator => Line::from("The operator"),
        By::Sesh => Line::from("sesh"),
    }
}

/// One file: its path, its text, its last change, and its two editors
/// (correct a line, forget a line), a tap away.
fn file(f: &File) -> Block {
    let last = who(&f.by).then(Words::fill(
        " changed this · {} · {} versions",
        vec![
            Slot::Time(Time::new(f.at, TimeStyle::DateTime)),
            Slot::Num(f.versions as i64),
        ],
    ));
    let id = RowId::new(&row_id(&f.path, &f.version));
    let blocks = vec![
        Block::Note(Line::from(Outside::new(&f.path, 200))),
        Block::Quote(Outside::lines(&f.text, OUTSIDE_MAX)),
        Block::Note(last),
        Block::Buttons {
            actions: vec![
                alt("correct_open", "Correct a line", Target::Toggle),
                alt("strike_open", "Forget a line", Target::Toggle),
            ],
            expires: None,
        },
    ];
    let field = |id: &'static str, label: &'static str| Field {
        id,
        label: Words::new(label),
        input: Input::TextArea {
            value: None,
            max: 2000,
        },
    };
    let Some(id) = id else {
        return Block::Group {
            id: RowId::new("file"),
            blocks,
            edit: vec![],
        };
    };
    Block::Group {
        id: Some(id),
        blocks,
        edit: vec![
            Block::Form(vec![
                field("find", "The words as they are"),
                field("replace", "What they should say"),
            ]),
            Block::Buttons {
                actions: vec![
                    Action {
                        verb: "correct",
                        label: Words::new("Save"),
                        style: Style::Main,
                        target: Target::Post {
                            path: "act",
                            collect: &["find", "replace"],
                        },
                    },
                    alt("correct_cancel", "Cancel", Target::Toggle),
                ],
                expires: None,
            },
            Block::Form(vec![field("text", "The words to forget")]),
            Block::Buttons {
                actions: vec![
                    Action {
                        verb: "strike",
                        label: Words::new("Forget"),
                        style: Style::Danger {
                            ask: Words::new("Forget these words?"),
                            go: Words::new("Forget"),
                            keep: Words::new("Keep"),
                        },
                        target: Target::Post {
                            path: "act",
                            collect: &["text"],
                        },
                    },
                    alt("strike_cancel", "Cancel", Target::Toggle),
                ],
                expires: None,
            },
        ],
    }
}

/// The list card: the profile first, then every other file, newest
/// change first.
pub fn list(files: &[File]) -> Card {
    let mut c = Card::new(Icon::Psychology, LABEL)
        .touch()
        .with(Block::Heading("What I remember about you".into()))
        .with(Block::Note(Line::from(
            "Your profile is what your agents are shown in every chat. Everything else they find when it helps.",
        )));
    let mut blocks = vec![];
    for f in files.iter().filter(|f| f.path == PROFILE) {
        blocks.push(Block::Subheading(Words::new("Your profile")));
        blocks.push(file(f));
    }
    let in_topic = |f: &&File| crate::core::folders::paths::split_topic(&f.path).is_some();
    let rest: Vec<&File> = files
        .iter()
        .filter(|f| f.path != PROFILE && !in_topic(f))
        .collect();
    if !rest.is_empty() {
        blocks.push(Block::Subheading(Words::new("Everything else")));
        for f in rest {
            blocks.push(file(f));
        }
    }
    // A topic's files, each under its full path (specs/108 FR-078).
    let topics: Vec<&File> = files.iter().filter(in_topic).collect();
    if !topics.is_empty() {
        blocks.push(Block::Subheading(Words::new("From your chats' topics")));
        for f in topics {
            blocks.push(file(f));
        }
    }
    if !blocks.is_empty() {
        c = c.with(Block::Scroll(blocks));
    } else {
        c = c.with(Block::Note(
            "Your agents remember nothing about you yet.".into(),
        ));
    }
    c
}

/// The note: `name`'s counts in memory's words, and the button that puts
/// the list in its place. No file, no link.
pub fn note(name: &str, (added, changed, forgotten): (i64, i64, i64)) -> Card {
    let mut line = Line::from(Outside::new(name, 64));
    let mut first = true;
    for (n, one, many) in [
        (added, " made {} note", " made {} notes"),
        (changed, " changed {} note", " changed {} notes"),
        (
            forgotten,
            " forgot something from {} note",
            " forgot something from {} notes",
        ),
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
        line = line.then(" changed no notes");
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

/// The note's counts as its `about` holds them: `added.changed.forgotten`.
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

// -- Drawing, from the person's folder ------------------------------------------

/// The most files the card shows.
const SHOWN: usize = 200;

pub fn draw_list<'a>(
    cx: &'a mut Cx<'_>,
    _: Option<String>,
) -> BoxFuture<'a, Result<Card, Refusal>> {
    Box::pin(async move {
        let listed = super::actions::every_file(cx).await?;
        let mut files = vec![];
        for (reference, l) in listed.into_iter().take(SHOWN) {
            let fo = super::place::Place::of_reference(&reference).folder(cx)?;
            let Some(t) = fo.read(TOP, &l.path).await? else {
                continue;
            };
            let versions = fo.versions(TOP, &l.path).await.unwrap_or_default();
            let by = match versions.first() {
                Some(w) => match (&w.agent, w.place.as_str()) {
                    (Some(a), _) => By::Agent(cx.agent_shown(a)),
                    (None, "operator") => By::Operator,
                    (None, "card") => By::You,
                    _ => By::Sesh,
                },
                None => By::Sesh,
            };
            files.push(File {
                path: reference,
                version: t.version,
                text: t.text,
                at: l.at,
                by,
                versions: versions.len().max(1),
            });
        }
        Ok(list(&files))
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

// -- Fixtures ----------------------------------------------------------------------

/// The fixtures' day: an hour and a half before the gallery's "now".
const DAY: i64 = 1_768_462_200;

fn sample(t: &Texts) -> Vec<File> {
    let name = match t {
        Texts::Hostile(h) => h.to_string(),
        Texts::Plain => "Robin".into(),
    };
    vec![
        File {
            path: t.t("profile.md"),
            version: "1".repeat(40),
            text: t.t(
                "Ana lives in Lauvik, by the harbour.\nHer daughter Mia is allergic to peanuts.\n",
            ),
            at: DAY - 3_600,
            by: By::You,
            versions: 3,
        },
        File {
            path: t.t("people/dad.md"),
            version: "2".repeat(40),
            text: t.t("Dad drives a blue truck.\nHe fishes on Sundays.\n"),
            at: DAY - 7_200,
            by: By::Agent(Some(name)),
            versions: 1,
        },
        File {
            path: t.t("house.md"),
            version: "3".repeat(40),
            text: t.t("The bins go out on Tuesday evenings.\n"),
            at: DAY - 86_400,
            by: By::Operator,
            versions: 2,
        },
        File {
            path: match t {
                Texts::Hostile(_) => t.t("topics/rentals/deals.md"),
                Texts::Plain => "topics/rentals/deals.md".into(),
            },
            version: "4".repeat(40),
            text: t.t("The duplex on Elm Street is listed at 140,000.\n"),
            at: DAY - 172_800,
            by: By::Agent(Some("Robin".into())),
            versions: 1,
        },
    ]
}

pub fn list_fixtures(t: &Texts) -> Vec<Fixture> {
    vec![
        Fixture {
            state: Some("empty"),
            card: list(&[]),
        },
        Fixture {
            state: None,
            card: list(&sample(t)),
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
