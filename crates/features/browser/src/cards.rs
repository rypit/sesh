//! The browser's one card, "Your logins" (specs/033 US5; ADR 0039,
//! ADR 0041): the sites the person has a login stored for, by host name
//! only (validated when it was saved), when and by whom, with a way to
//! replace each (the credential card takes its place) or forget it (a
//! second tap, in place). Nothing of a login is on it.

use super::LOGIN;
use futures_util::future::BoxFuture;
use sesh_gateway_core::cards::model::words::{Host, Line, Slot, Time, TimeStyle, Words};
use sesh_gateway_core::cards::model::{Action, Block, Card, Row, RowId, Style, Target};
use sesh_gateway_core::credentials::StoredLogin;
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::{Fixture, Icon, Texts};

pub const LABEL: Words = Words::new("Your logins");

/// The card for these stored logins.
pub fn card_of(sites: &[StoredLogin]) -> Card {
    let card = Card::new(Icon::Key, LABEL);
    if sites.is_empty() {
        return card
            .with(Block::Heading(Line::from("sesh keeps no login for you")))
            .with(Block::Note(Line::from(
                "When your agent needs one, it asks you on a card in the chat.",
            )));
    }
    card.with(Block::Heading(Line::from("What sesh keeps for you")))
        .with(Block::Note(Line::from(
            "Your agent can use each only on its own site, and never sees it.",
        )))
        .with(Block::List {
            rows: sites.iter().map(row).collect(),
            more: 0,
        })
}

fn row(l: &StoredLogin) -> Row {
    let saved = Slot::Time(Time::new(l.saved_at, TimeStyle::Date));
    let sub = if l.by_person {
        Words::fill("Saved {} by you", vec![saved])
    } else {
        Words::fill("Saved {} by the operator", vec![saved])
    };
    Row {
        title: Line::from(Words::fill("{}", vec![Slot::Host(l.host.clone())])),
        sub: Some(Line::from(sub)),
        actions: vec![
            Action {
                verb: "replace",
                label: Words::new("Replace"),
                style: Style::Small,
                target: Target::Post {
                    path: "act",
                    collect: &[],
                },
            },
            Action {
                verb: "forget",
                label: Words::new("Forget"),
                style: Style::Danger {
                    ask: Words::new(
                        "Forget this login? Your agent can't log in there until you add one again.",
                    ),
                    go: Words::new("Forget it"),
                    keep: Words::new("Keep"),
                },
                target: Target::Post {
                    path: "act",
                    collect: &[],
                },
            },
        ],
        more: vec![],
        id: RowId::new(l.host.as_str()),
    }
}

/// The card now, from the person's own list.
pub fn draw<'a>(
    cx: &'a mut Cx<'_>,
    _about: Option<String>,
) -> BoxFuture<'a, Result<Card, Refusal>> {
    Box::pin(async move { Ok(card_of(&cx.secrets.logins(LOGIN).await?)) })
}

/// Its fixtures: none stored, and two sites. Every site on it is a host
/// name the core validated, so no outside text is on it at all.
pub fn fixtures(_: &Texts) -> Vec<Fixture> {
    let stored = |h: &str, at: i64, by_person: bool| StoredLogin {
        host: Host::new(h).expect("a host name"),
        saved_at: at,
        by_person,
    };
    vec![
        Fixture {
            state: None,
            card: card_of(&[
                stored("bank.example", 1_768_471_200, true),
                stored("shop.example", 1_768_384_800, false),
            ]),
        },
        Fixture {
            state: Some("none"),
            card: card_of(&[]),
        },
    ]
}
