//! files' one card (specs/108 FR-031, FR-032): the person's files in
//! which something looks like a key, a token or a password, each with
//! the kinds of value found and the button that says it's fine. A file's
//! name is outside text; a kind is gitleaks's rule's words, shown through
//! the same escape; the value itself is never on the card.

use super::store;
use crate::core::cards::model::words::{Line, Outside};
use crate::core::cards::model::{Action, Block, Card, RowId, Style, Target};
use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Fixture, Icon, Texts, Words};
use futures_util::future::BoxFuture;

pub const LABEL: Words = Words::new("Files");

/// One file as the card shows it.
pub struct Held {
    pub id: String,
    pub name: String,
    pub kinds: Vec<String>,
}

fn row(h: &Held) -> Block {
    let blocks = vec![
        Block::Note(Line::from(Outside::new(&h.name, 200))),
        Block::Note(Line::from("Looks like: ").then(Outside::new(&h.kinds.join(", "), 200))),
        Block::Buttons {
            actions: vec![
                Action {
                    verb: "to_secrets",
                    label: Words::new("Move to secrets"),
                    style: Style::Danger {
                        ask: Words::new(
                            "Keep these values in sesh's secrets and search the file without them?",
                        ),
                        go: Words::new("Move"),
                        keep: Words::new("Keep"),
                    },
                    target: Target::Post {
                        path: "act",
                        collect: &[],
                    },
                },
                Action {
                    verb: "fine",
                    label: Words::new("It's fine"),
                    style: Style::Alt,
                    target: Target::Post {
                        path: "act",
                        collect: &[],
                    },
                },
            ],
            expires: None,
        },
    ];
    Block::Group {
        id: RowId::new(&h.id),
        blocks,
        edit: vec![],
    }
}

/// The card: every held file, newest first.
pub fn withheld(files: &[Held]) -> Card {
    let mut c = Card::new(Icon::Key, LABEL).with(Block::Heading("Left out of search".into()));
    if files.is_empty() {
        return c.with(Block::Note(
            "No file of yours holds anything that looks like a key or a password.".into(),
        ));
    }
    c = c.with(Block::Note(Line::from(
        "Something in each looks like a key, a token or a password. Search skips the file and your agents are asked before sharing it, until you move the values into secrets or say it's fine.",
    )));
    c.with(Block::Scroll(files.iter().map(row).collect()))
}

/// The most files the card shows.
const SHOWN: usize = 20;

pub fn draw_withheld<'a>(
    cx: &'a mut Cx<'_>,
    _: Option<String>,
) -> BoxFuture<'a, Result<Card, Refusal>> {
    Box::pin(async move {
        let mut held: Vec<Held> = store::all(&cx.rows)
            .await?
            .into_iter()
            .rev()
            .filter(|e| e.withheld())
            .take(SHOWN)
            .map(|e| Held {
                kinds: crate::core::secret_scan::kinds(&format!(
                    "{}\n{}\n{}\n{}",
                    e.title, e.description, e.subjects, e.body
                )),
                name: e.name,
                id: e.id,
            })
            .collect();
        for h in &mut held {
            if h.kinds.is_empty() {
                h.kinds.push("a secret".into());
            }
        }
        Ok(withheld(&held))
    })
}

pub fn fixtures(t: &Texts) -> Vec<Fixture> {
    vec![
        Fixture {
            state: None,
            card: withheld(&[
                Held {
                    id: "f_00000000000000000000000000000001".into(),
                    name: t.t("deploy-notes.txt"),
                    kinds: vec![t.t("github pat")],
                },
                Held {
                    id: "f_00000000000000000000000000000002".into(),
                    name: t.t("router setup.pdf"),
                    kinds: vec![t.t("generic api key"), t.t("private key")],
                },
            ]),
        },
        Fixture {
            state: Some("empty"),
            card: withheld(&[]),
        },
    ]
}
