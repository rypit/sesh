//! Memory's three cards. `memory` lists the person's memory files by
//! kind (the long-term file, people, subjects, the days' notes) and
//! opens one. `file` shows one file: its text, Edit, Forget on an entry
//! and its history, drawn from the blocks the core builds for any file
//! of a person's folder. `note` is the line under a reply in which
//! memory changed, whose one button puts the `memory` card in its place.
//! Every word of a file is outside text; every other word is memory's
//! own.

use super::actions::{self, FileRow};
use super::store::{self, FileKind};
use futures_util::future::BoxFuture;
use sesh_gateway_core::cards::folder::{self, ChangeOf, LineOf, Shown};
use sesh_gateway_core::cards::model::words::{Line, Outside, Slot, Time, TimeStyle};
use sesh_gateway_core::cards::model::{Action, Block, Card, Row, RowId, Style, Target};
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::{Fixture, Icon, Texts, Words};

pub const LABEL: Words = Words::new("Memory");

/// How many of the days' notes the card shows before "Older notes".
const RECENT_NOTES: usize = 7;

/// What the `memory` card is drawn from.
pub struct Listed<'a> {
    pub files: &'a [FileRow],
    /// The long-term file's words, and the most it holds.
    pub long: (usize, usize),
}

fn entries(n: usize) -> Line {
    Line::from(Words::fill(
        if n == 1 { "{} entry" } else { "{} entries" },
        vec![Slot::Num(n as i64)],
    ))
}

/// One file's row: what it is called, what it holds, and Open.
fn row(f: &FileRow, long: (usize, usize)) -> Row {
    let sub = match f.kind {
        FileKind::Long => Line::from(Words::fill(
            "{} of {} words · given to your agents on every turn",
            vec![Slot::Num(long.0 as i64), Slot::Num(long.1 as i64)],
        )),
        _ if !f.summary.is_empty() => Line::from(Outside::new(&f.summary, 120)),
        _ => entries(f.entries),
    };
    Row {
        title: match f.kind {
            FileKind::Long => Line::from("Long-term memory"),
            _ => Line::from(Outside::new(&f.title, 80)),
        },
        sub: Some(sub),
        actions: vec![Action {
            verb: "file",
            label: Words::new("Open"),
            style: Style::Small,
            target: Target::Open,
        }],
        more: vec![],
        id: RowId::new(&store::key(&f.path)),
    }
}

/// The `memory` card: the files by kind, each a row that opens it.
pub fn memory(s: &Listed) -> Card {
    let mut c = Card::new(Icon::Psychology, LABEL)
        .touch()
        .with(Block::Heading("What I remember about you".into()))
        .with(Block::Note(
            "Plain files your agents write and you can read, edit and take back.".into(),
        ));
    if s.files.is_empty() {
        return c.with(Block::Note(
            "Your agents remember nothing about you yet.".into(),
        ));
    }
    let of = |k: FileKind| -> Vec<&FileRow> { s.files.iter().filter(|f| f.kind == k).collect() };
    let list = |rows: &[&FileRow]| Block::List {
        rows: rows.iter().map(|f| row(f, s.long)).collect(),
        more: 0,
    };
    let mut parts = vec![];
    let long = of(FileKind::Long);
    if !long.is_empty() {
        parts.push(list(&long));
    }
    for (title, kind) in [
        ("People", FileKind::Person),
        ("Subjects", FileKind::Subject),
        ("Places", FileKind::Place),
    ] {
        let rows = of(kind);
        if !rows.is_empty() {
            parts.push(Block::Subheading(Words::new(title)));
            parts.push(list(&rows));
        }
    }
    let notes = of(FileKind::Note);
    if !notes.is_empty() {
        parts.push(Block::Subheading(Words::new("Daily notes")));
        let (recent, older) = notes.split_at(notes.len().min(RECENT_NOTES));
        parts.push(list(recent));
        if !older.is_empty() {
            parts.push(Block::Details {
                key: "older",
                summary: Words::new("Older notes"),
                open: false,
                blocks: vec![list(older)],
            });
        }
    }
    c = c.with(Block::Scroll(parts));
    c
}

/// What the `file` card is drawn from.
pub struct FileShown {
    pub kind: FileKind,
    pub title: String,
    /// The file as recall names it: `people/sam.md`.
    pub name: String,
    /// When it last changed; 0 if nothing recorded it.
    pub at: i64,
    /// The long-term file's words and the most it holds.
    pub long: (usize, usize),
    pub shown: Shown,
}

/// The `file` card: one file, with the core's blocks for any file.
pub fn file(f: &FileShown) -> Card {
    let mut c = Card::new(Icon::Psychology, LABEL)
        .touch()
        .with(Block::Heading(match f.kind {
            FileKind::Long => Line::from("Long-term memory"),
            _ => Line::from(Outside::new(&f.title, 80)),
        }));
    let mut under = Line::from(Outside::new(&f.name, 200));
    if f.at > 0 {
        under = under.then(Words::fill(
            " · last changed {}",
            vec![Slot::Time(Time::new(f.at, TimeStyle::DateTime))],
        ));
    }
    c = c.with(Block::Note(under));
    match f.kind {
        FileKind::Long if f.long.0 > f.long.1 => {
            c = c.with(Block::Warn(Words::fill(
                "This file holds {} words, over its limit of {}. Your agents are given it only up to the limit, and save nothing more to it until it is shorter.",
                vec![Slot::Num(f.long.0 as i64), Slot::Num(f.long.1 as i64)],
            )));
        }
        FileKind::Long => {
            c = c.with(Block::Note(Line::from(Words::fill(
                "{} of {} words. Your agents are given this file on every turn.",
                vec![Slot::Num(f.long.0 as i64), Slot::Num(f.long.1 as i64)],
            ))));
        }
        FileKind::List => {
            c = c.with(Block::Note(
                "sesh writes this list from the pages' headers.".into(),
            ));
        }
        _ => {}
    }
    for b in folder::file_blocks(&f.shown) {
        c = c.with(b);
    }
    c.with(Block::Buttons {
        actions: vec![Action {
            verb: "back",
            label: Words::new("All memory files"),
            style: Style::Small,
            target: Target::Open,
        }],
        expires: None,
    })
}

/// The note: `name`'s counts in memory's words, and the button that puts
/// the memory card in its place. Nothing of an entry, no link.
pub fn note(name: &str, (saved, forgotten): (i64, i64)) -> Card {
    let mut line = Line::from(Outside::new(name, 64));
    let mut first = true;
    for (n, one, many) in [
        (saved, " saved {} entry", " saved {} entries"),
        (forgotten, " forgot {} entry", " forgot {} entries"),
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
        line = line.then(" changed nothing in memory");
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

/// The note's counts as its `about` holds them: `saved.forgotten`.
pub fn counts_about(c: (i64, i64)) -> String {
    format!("{}.{}", c.0, c.1)
}

/// The counts in a note's `about`; anything else counts nothing.
pub fn counts_of(about: Option<&str>) -> (i64, i64) {
    let n: Vec<i64> = about
        .unwrap_or_default()
        .split('.')
        .map(|x| x.parse::<i64>().unwrap_or(0).clamp(0, 999))
        .collect();
    match n.as_slice() {
        [s, f] => (*s, *f),
        _ => (0, 0),
    }
}

// -- Drawing, from the person's files ------------------------------------------

/// The long-term file's words, and the most it holds.
async fn long_of(cx: &Cx<'_>) -> Result<(usize, usize), Refusal> {
    let words = cx
        .folder()?
        .read(store::LONG)
        .await?
        .map(|t| store::word_count(&t.text))
        .unwrap_or(0);
    Ok((words, super::limits(cx).long_words))
}

pub fn draw_memory<'a>(
    cx: &'a mut Cx<'_>,
    _: Option<String>,
) -> BoxFuture<'a, Result<Card, Refusal>> {
    Box::pin(async move {
        let files = actions::files(cx).await?;
        let long = long_of(cx).await?;
        Ok(memory(&Listed {
            files: &files,
            long,
        }))
    })
}

pub fn draw_file<'a>(
    cx: &'a mut Cx<'_>,
    about: Option<String>,
) -> BoxFuture<'a, Result<Card, Refusal>> {
    Box::pin(async move {
        let key = about.ok_or(Refusal::NotFound)?;
        let path = store::path_of_key(&key).ok_or(Refusal::NotFound)?;
        let kind = store::kind_of(&path).ok_or(Refusal::NotFound)?;
        let folder = cx.folder()?;
        let now = folder.read(&path).await?.ok_or(Refusal::NotFound)?;
        let at = folder
            .list(&path_dir(&path))
            .await?
            .into_iter()
            .find(|l| l.path == path)
            .map(|l| l.at)
            .unwrap_or(0);
        // A history that can't be read leaves the file shown without it.
        let (history, more) = folder::changes(&folder, &path).await.unwrap_or_default();
        let lines = store::entries(kind, &now.text)
            .into_iter()
            .filter(|e| !e.gateways)
            .map(|e| LineOf {
                id: store::reference(&path, &e.raw),
                text: e.raw,
            })
            .collect();
        let long = long_of(cx).await?;
        Ok(file(&FileShown {
            kind,
            title: store::title_of(kind, &path, &now.text),
            name: store::short(&path).to_string(),
            at,
            long,
            shown: Shown {
                key: store::key(&path),
                text: now.text,
                version: now.version,
                edit: kind != FileKind::List,
                lines,
                history,
                more,
                open: false,
            },
        }))
    })
}

/// The directory a file is in, ending `/`.
fn path_dir(path: &str) -> String {
    match path.rsplit_once('/') {
        Some((dir, _)) => format!("{dir}/"),
        None => store::ROOT.to_string(),
    }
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

fn sample_files(t: &Texts) -> Vec<FileRow> {
    let f = |path: &str, kind, title: String, summary: String, entries, at| FileRow {
        path: path.into(),
        kind,
        title,
        summary,
        entries,
        at,
    };
    let plain = String::new;
    vec![
        f(store::LONG, FileKind::Long, plain(), plain(), 6, DAY),
        f(
            "memory/people/mia.md",
            FileKind::Person,
            t.t("Mia"),
            t.t("Ana's daughter; allergic to peanuts"),
            4,
            DAY - 3_600,
        ),
        f(
            "memory/people/sam.md",
            FileKind::Person,
            t.t("Sam"),
            t.t("Ana's brother, in Lauvik"),
            2,
            DAY - 86_400,
        ),
        f(
            "memory/subjects/garden.md",
            FileKind::Subject,
            t.t("Garden"),
            t.t("What is planted where, and when it was last fed"),
            9,
            DAY - 7_200,
        ),
        f(
            "memory/daily-notes/2026-01-15.md",
            FileKind::Note,
            "2026-01-15".into(),
            plain(),
            3,
            DAY,
        ),
        f(
            "memory/daily-notes/2026-01-14.md",
            FileKind::Note,
            "2026-01-14".into(),
            plain(),
            5,
            DAY - 86_400,
        ),
    ]
}

pub fn memory_fixtures(t: &Texts) -> Vec<Fixture> {
    let long = super::Limits::default().long_words;
    vec![
        Fixture {
            state: Some("empty"),
            card: memory(&Listed {
                files: &[],
                long: (0, long),
            }),
        },
        Fixture {
            state: None,
            card: memory(&Listed {
                files: &sample_files(t),
                long: (84, long),
            }),
        },
    ]
}

fn sample_file(t: &Texts, open: bool) -> FileShown {
    let entry = t.t("- Likes her tea with oat milk (2026-01-14, chat)");
    let text = sesh_gateway_core::folders::header::write(
        &[
            ("name", &t.t("Mia")),
            ("summary", &t.t("Ana's daughter; allergic to peanuts")),
        ],
        &format!("{entry}\n- Plays football on Thursdays (2026-01-15, chat)\n"),
    );
    FileShown {
        kind: FileKind::Person,
        title: t.t("Mia"),
        name: "people/mia.md".into(),
        at: DAY,
        long: (0, 300),
        shown: Shown {
            key: "people:mia.md".into(),
            text,
            version: "4b825dc642cb6eb9a060e54bf8d69288fbee4904".into(),
            edit: true,
            lines: vec![
                LineOf {
                    id: "people:mia.md:0123456789ab".into(),
                    text: entry.clone(),
                },
                LineOf {
                    id: "people:mia.md:ba9876543210".into(),
                    text: "- Plays football on Thursdays (2026-01-15, chat)".into(),
                },
            ],
            history: vec![
                ChangeOf {
                    at: DAY,
                    kind: "changed".into(),
                    from_where: "chat".into(),
                    before: Some("8ab686eafeb1f44702738c8b0f24f2567c36da6d".into()),
                    gone: vec![],
                    came: vec!["- Plays football on Thursdays (2026-01-15, chat)".into()],
                },
                ChangeOf {
                    at: DAY - 3_600,
                    kind: "changed".into(),
                    from_where: "you".into(),
                    before: Some("e69de29bb2d1d6434b8b29ae775ad8c2e48c5391".into()),
                    gone: vec![t.t("- Likes her tea with milk (2026-01-14, chat)")],
                    came: vec![entry],
                },
            ],
            more: 0,
            open,
        },
    }
}

pub fn file_fixtures(t: &Texts) -> Vec<Fixture> {
    let mut long = sample_file(t, false);
    long.kind = FileKind::Long;
    long.name = "MEMORY.md".into();
    long.long = (312, 300);
    long.shown.key = "MEMORY.md".into();
    long.shown.history.clear();
    vec![
        Fixture {
            state: None,
            card: file(&sample_file(t, false)),
        },
        Fixture {
            state: Some("history"),
            card: file(&sample_file(t, true)),
        },
        Fixture {
            state: Some("long-over-its-limit"),
            card: file(&long),
        },
    ]
}

pub fn note_fixtures(t: &Texts) -> Vec<Fixture> {
    vec![
        Fixture {
            state: None,
            card: note(&t.t("Robin"), (2, 0)),
        },
        Fixture {
            state: Some("forgot"),
            card: note(&t.t("Robin"), (0, 1)),
        },
    ]
}
