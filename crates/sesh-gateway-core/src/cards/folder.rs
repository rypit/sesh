//! A person's folder on their page (specs/119 research R12, ADR 0113).
//!
//! Two things, both the core's. The card `folder` lists each place a
//! feature declares (`Keeps.folder`) under that feature's own label, and
//! its one button opens the feature's card for the place. And a file's
//! blocks ([`file_blocks`]): its text with the version shown, Edit,
//! Forget on an entry, and its history with each change's lines before
//! and after and Put back. A feature draws them on its own card, and
//! their buttons run that feature's actions through the kernel, so every
//! change is still checked by the feature whose file it is.
//!
//! Every word of a file is outside text. A button sends the file and a
//! version as its row's id, never as text a page could change.

use super::model::icon::Icon;
use super::model::words::{Line, OUTSIDE_MAX, Outside, Slot, Time, TimeStyle, Words};
use super::model::{Action, Block, Card, Field, Input, Row, RowId, Style, Target};
use super::{Acted, Opened, bad};
use crate::audit::{Entry, Outcome as Logged, Who};
use crate::cx::{AgentId, Refusal};
use crate::declare::{Feature, Place};
use crate::folders::{Folder, MAX_TEXT, Was};
use crate::kernel::{Kernel, Refused};

/// The core's card of a person's folder.
pub const FOLDER: &str = "folder";
pub(crate) const LABEL: Words = Words::new("Your folder");
pub(crate) const ICON: Icon = Icon::Description;
/// How long the card stays, as a feature's own page does.
pub(crate) const LIFETIME: i64 = 3600;

/// The verbs of a file's buttons. A feature that draws [`file_blocks`]
/// declares a button for each it offers, naming its own action.
pub const EDIT: &str = "edit";
pub const PUT_BACK: &str = "put_back";
pub const FORGET: &str = "forget";

/// The most changes a file's history shows on its card.
pub const SHOWN_CHANGES: usize = 8;
/// The most lines of a change's before and after the card quotes.
const SHOWN_LINES: usize = 6;

/// One line of a file the person may forget on its own: the id its
/// button sends, and the line.
pub struct LineOf {
    pub id: String,
    pub text: String,
}

/// One change to a file, as its history shows it.
pub struct ChangeOf {
    pub at: i64,
    /// The change's kind, as the store names it.
    pub kind: String,
    /// Where it came from, in the gateway's words.
    pub from_where: String,
    /// The version before it, which Put back restores; none for the
    /// change that made the file.
    pub before: Option<String>,
    /// The lines it took out and the lines it put in.
    pub gone: Vec<String>,
    pub came: Vec<String>,
}

/// A file as its card shows it.
pub struct Shown {
    /// How the feature's card names the file in a row's id: letters,
    /// digits and `-_.:`.
    pub key: String,
    pub text: String,
    pub version: String,
    /// Whether the person may write its text here.
    pub edit: bool,
    /// The lines Forget is offered on.
    pub lines: Vec<LineOf>,
    /// Its changes, newest first, and how many more there are.
    pub history: Vec<ChangeOf>,
    pub more: u32,
    /// Whether the history is drawn open (a picture of it).
    pub open: bool,
}

/// The lines of `before` that `after` lacks, and the lines of `after`
/// that `before` lacks, each in its file's order: what a change took out
/// and what it put in.
pub fn differ(before: &str, after: &str) -> (Vec<String>, Vec<String>) {
    fn lacking(a: &str, b: &str) -> Vec<String> {
        let mut left: Vec<&str> = b.lines().collect();
        let mut out = vec![];
        for line in a.lines() {
            match left.iter().position(|l| *l == line) {
                Some(i) => {
                    left.remove(i);
                }
                None if line.trim().is_empty() => {}
                None => out.push(line.to_string()),
            }
        }
        out
    }
    (lacking(before, after), lacking(after, before))
}

/// A file's changes for its card: the newest [`SHOWN_CHANGES`] of
/// `path`, each with the lines it took out and put in, read from the two
/// versions it went between; and how many more there are.
pub async fn changes(folder: &Folder<'_>, path: &str) -> Result<(Vec<ChangeOf>, u32), Refusal> {
    let all: Vec<Was> = folder.history(path, 200).await?;
    let more = all.len().saturating_sub(SHOWN_CHANGES) as u32;
    let mut out = vec![];
    for w in all.into_iter().take(SHOWN_CHANGES) {
        let text = |v: &Option<String>| {
            let v = v.clone();
            async move {
                match v {
                    Some(v) => folder.kept(&v).await.map(Option::unwrap_or_default),
                    None => Ok(String::new()),
                }
            }
        };
        let (before, after) = (text(&w.before).await?, text(&w.after).await?);
        let (gone, came) = differ(&before, &after);
        out.push(ChangeOf {
            at: w.at,
            kind: w.kind,
            from_where: w.from_where,
            before: w.before,
            gone,
            came,
        });
    }
    Ok((out, more))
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

/// A change's kind, in the card's words.
fn did(kind: &str) -> &'static str {
    match kind {
        "made" => "Made",
        "put_back" => "Put back",
        "forgot" => "An entry forgotten",
        "moved" => "Moved",
        "removed" => "Removed",
        "logged" => "Added to",
        _ => "Changed",
    }
}

fn quoted(lines: &[String]) -> Outside {
    let mut text = lines
        .iter()
        .take(SHOWN_LINES)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    if lines.len() > SHOWN_LINES {
        text.push_str("\n…");
    }
    Outside::lines(&text, 2000)
}

/// One change: what it was, where from and when; what it took out and
/// put in; and Put back, to the file as it was before.
fn change(s: &Shown, c: &ChangeOf) -> Block {
    let mut blocks = vec![Block::Note(
        Line::from(did(&c.kind))
            .then(" from ")
            .then(Outside::new(&c.from_where, 80))
            .then(Words::fill(
                " · {}",
                vec![Slot::Time(Time::new(c.at, TimeStyle::DateTime))],
            )),
    )];
    if !c.gone.is_empty() {
        blocks.push(Block::Note("Before".into()));
        blocks.push(Block::Quote(quoted(&c.gone)));
    }
    if !c.came.is_empty() {
        blocks.push(Block::Note("After".into()));
        blocks.push(Block::Quote(quoted(&c.came)));
    }
    let id = c
        .before
        .as_deref()
        .filter(|v| *v != s.version && s.edit)
        .and_then(|v| RowId::new(&format!("{}:{v}", s.key)));
    if id.is_some() {
        blocks.push(Block::Buttons {
            actions: vec![alt(PUT_BACK, "Put back as it was before", ACT)],
            expires: None,
        });
    }
    Block::Group {
        id,
        blocks,
        edit: vec![],
    }
}

/// A file's blocks: its text (with Edit, whose Save sends the version
/// shown), the entries Forget is offered on, and its history.
pub fn file_blocks(s: &Shown) -> Vec<Block> {
    let mut out = vec![];
    let text = match s.text.trim().is_empty() {
        true => Block::Note("This file is empty.".into()),
        false => Block::Scroll(vec![Block::Quote(Outside::lines(&s.text, OUTSIDE_MAX))]),
    };
    match s.edit {
        false => out.push(text),
        true => out.push(Block::Group {
            id: RowId::new(&format!("{}:{}", s.key, s.version)),
            blocks: vec![
                text,
                Block::Buttons {
                    actions: vec![alt("edit_open", "Edit", Target::Toggle)],
                    expires: None,
                },
            ],
            edit: vec![
                Block::Form(vec![Field {
                    id: "text",
                    label: Words::new("The file's text"),
                    input: Input::TextArea {
                        value: Some(Outside::lines(&s.text, OUTSIDE_MAX)),
                        max: MAX_TEXT as u32,
                    },
                }]),
                Block::Buttons {
                    actions: vec![
                        Action {
                            verb: EDIT,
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
        }),
    }
    if !s.lines.is_empty() {
        out.push(Block::Details {
            key: "entries",
            summary: Words::new("Forget an entry"),
            open: false,
            blocks: vec![Block::Scroll(
                s.lines
                    .iter()
                    .map(|l| Block::Group {
                        id: RowId::new(&l.id),
                        blocks: vec![
                            Block::Quote(Outside::lines(&l.text, 2000)),
                            Block::Buttons {
                                actions: vec![Action {
                                    verb: FORGET,
                                    label: Words::new("Forget"),
                                    style: Style::Danger {
                                        ask: Words::new("Forget it?"),
                                        go: Words::new("Forget"),
                                        keep: Words::new("Keep"),
                                    },
                                    target: ACT,
                                }],
                                expires: None,
                            },
                        ],
                        edit: vec![],
                    })
                    .collect(),
            )],
        });
    }
    if !s.history.is_empty() {
        let mut blocks: Vec<Block> = s.history.iter().map(|c| change(s, c)).collect();
        if s.more > 0 {
            blocks.push(Block::Note(Line::from(Words::fill(
                "{} earlier changes are kept in the folder's history.",
                vec![Slot::Num(i64::from(s.more))],
            ))));
        }
        out.push(Block::Details {
            key: "history",
            summary: Words::new("History"),
            open: s.open,
            blocks: vec![Block::Scroll(blocks)],
        });
    }
    out
}

/// One place on the folder card: whose it is, its declaration and how
/// many files it holds.
pub(crate) struct PlaceOf {
    pub feature: &'static str,
    pub label: Words,
    pub files: i64,
    /// Whether its feature has a card for it.
    pub opens: bool,
}

/// The folder card: each declared place, with its feature's label and
/// how many files it holds; a place with a card of its own opens it.
pub(crate) fn draw(places: &[PlaceOf]) -> Card {
    let mut c = Card::new(ICON, LABEL)
        .touch()
        .with(Block::Heading("What sesh keeps for you as files".into()))
        .with(Block::Note(
            "Plain files in a folder of your own, each change kept in its history.".into(),
        ));
    if places.is_empty() {
        return c.with(Block::Note("Nothing here keeps files yet.".into()));
    }
    c = c.with(Block::List {
        rows: places
            .iter()
            .map(|p| Row {
                title: Line::from(p.label.clone()),
                sub: Some(Line::from(Words::fill(
                    if p.files == 1 { "{} file" } else { "{} files" },
                    vec![Slot::Num(p.files)],
                ))),
                actions: match p.opens {
                    true => vec![Action {
                        verb: "open",
                        label: Words::new("Open"),
                        style: Style::Small,
                        target: Target::Open,
                    }],
                    false => vec![],
                },
                more: vec![],
                id: RowId::new(p.feature),
            })
            .collect(),
        more: 0,
    });
    c
}

/// Every declared place, in the registry's order.
fn declared(registry: &'static [&'static Feature]) -> Vec<(&'static Feature, &'static Place)> {
    registry
        .iter()
        .flat_map(|f| f.keeps.folder.iter().map(move |p| (*f, p)))
        .collect()
}

impl Kernel {
    /// The folder card for the person who opened it.
    pub(crate) async fn folder_card(&self, o: &Opened) -> Result<Card, Refused> {
        let unavailable = || Refused {
            status: 503,
            message: "This card is unavailable.".into(),
        };
        let files = self
            .with_core(&o.owner, |w| {
                Box::pin(async move { crate::folders::whole::list(&w).await })
            })
            .await
            .map_err(|_| unavailable())?;
        let places: Vec<PlaceOf> = declared(self.registry)
            .into_iter()
            .map(|(f, p)| PlaceOf {
                feature: f.id,
                label: p.label.clone(),
                files: files.iter().filter(|l| l.path.starts_with(p.at)).count() as i64,
                opens: p.card.is_some(),
            })
            .collect();
        Ok(draw(&places))
    }

    /// "Open" on a place's row: that feature's card for it, by a grant
    /// issued now and audited as the person's.
    pub(crate) async fn folder_act(
        &self,
        o: &Opened,
        verb: &str,
        sent: &serde_json::Value,
    ) -> Result<Acted, Refused> {
        let none = || Refused {
            status: 400,
            message: "This card has no such button.".into(),
        };
        let unavailable = || Refused {
            status: 503,
            message: "This card is unavailable.".into(),
        };
        let id = sent["id"].as_str().ok_or_else(none)?;
        let (f, card) = declared(self.registry)
            .into_iter()
            .find(|(f, _)| f.id == id)
            .and_then(|(f, p)| Some((f, p.card?)))
            .filter(|_| verb == "open")
            .ok_or_else(none)?;
        let (_, decl) = self.card_decl(f.id, card).ok_or_else(bad)?;
        let mut e = Entry::new(Who::Person, Logged::Allowed);
        e.owner = Some(o.owner.0.clone());
        e.feature = Some(f.id.into());
        e.action = Some(decl.id.into());
        e.reason = Some("card opened from another".into());
        self.audit.write(&e).await.map_err(|_| unavailable())?;
        let agent = o.agent.clone().map(AgentId);
        let link = self
            .grant_from(
                o,
                f.id,
                decl.id,
                None,
                agent.as_ref(),
                decl.lifetime.0,
                false,
            )
            .await
            .map_err(|_| unavailable())?
            .ok_or_else(|| Refused {
                status: 429,
                message: super::OPENED_ENOUGH.into(),
            })?;
        Ok(Acted::Open(link))
    }
}

/// The card's fixtures: the places as an install with memory, schedules
/// and skills has them, and an install that keeps no files.
pub(crate) fn fixtures() -> Vec<(Option<&'static str>, Card)> {
    let place = |feature, label, files, opens| PlaceOf {
        feature,
        label: Words::new(label),
        files,
        opens,
    };
    vec![
        (
            None,
            draw(&[
                place("first", "Memory", 12, true),
                place("second", "Schedules", 1, true),
                place("third", "Skills", 0, false),
            ]),
        ),
        (Some("empty"), draw(&[])),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_the_lines_it_took_out_and_put_in() {
        let (gone, came) = differ("a\nb\nc\n", "a\nB\nc\nd\n");
        assert_eq!(gone, vec!["b"]);
        assert_eq!(came, vec!["B", "d"]);
        // A line that was there twice and is there once went once.
        let (gone, came) = differ("x\nx\n", "x\n");
        assert_eq!((gone.len(), came.len()), (1, 0));
        // A file made, and a file emptied.
        assert_eq!(differ("", "one\n"), (vec![], vec!["one".to_string()]));
        assert_eq!(differ("one\n", ""), (vec!["one".to_string()], vec![]));
    }

    fn shown(edit: bool) -> Shown {
        Shown {
            key: "people:sam.md".into(),
            text: "# Sam\n- Likes <b>tea</b> (2026-01-15, chat)\n".into(),
            version: "a".repeat(40),
            edit,
            lines: vec![LineOf {
                id: "people:sam.md:0123456789ab".into(),
                text: "- Likes <b>tea</b> (2026-01-15, chat)".into(),
            }],
            history: vec![ChangeOf {
                at: 1_768_462_200,
                kind: "changed".into(),
                from_where: "chat".into(),
                before: Some("b".repeat(40)),
                gone: vec!["- Likes coffee".into()],
                came: vec!["- Likes <b>tea</b>".into()],
            }],
            more: 3,
            open: false,
        }
    }

    #[test]
    fn a_files_blocks_send_the_version_shown_and_draw_its_text_as_outside_text() {
        let card = Card::new(ICON, LABEL);
        let card = file_blocks(&shown(true))
            .into_iter()
            .fold(card, |c, b| c.with(b));
        let html = super::super::model::render::card(&card);
        // Save's row names the file and the version shown.
        assert!(html.contains(&format!("data-id=people:sam.md:{}", "a".repeat(40))));
        // Put back's names the version before.
        assert!(html.contains(&format!("data-id=people:sam.md:{}", "b".repeat(40))));
        assert!(html.contains("data-id=people:sam.md:0123456789ab"));
        assert!(!html.contains("<b>tea"), "{html}");
        assert!(html.contains("&lt;b&gt;tea"));
        assert!(html.contains("3 earlier changes"));
    }

    #[test]
    fn a_file_nobody_edits_here_has_no_save_and_no_put_back() {
        let card = file_blocks(&shown(false))
            .into_iter()
            .fold(Card::new(ICON, LABEL), |c, b| c.with(b));
        let html = super::super::model::render::card(&card);
        assert!(!html.contains("Save"));
        assert!(!html.contains("Put back as it was"));
    }

    #[test]
    fn the_folder_card_opens_only_a_place_with_a_card() {
        let cards = fixtures();
        let html = super::super::model::render::card(&cards[0].1);
        assert_eq!(html.matches(">Open<").count(), 2, "{html}");
        assert!(html.contains("12 files") && html.contains("1 file<"));
    }
}
