//! The connect card (specs/039 contracts/grant.md; ADR 0045 d6, d7;
//! constitution III): where a person gives a feature its grant.
//!
//! - It is opened by a grant of the core's bound to its owner and the
//!   feature, lasting `Settings::login_card_secs`. Every word on it is
//!   the core's, but the service's name, which the feature declares.
//! - With no client stored, it is a one-time form for the client's id
//!   and secret, which the person's operator made for them. They go to
//!   the secret store; nothing typed is echoed in a reply, a later
//!   state, a notice or the audit log.
//! - With a client, Connect opens a window of the gateway's own
//!   (`Target::Leave`), which goes on to the authority's consent page:
//!   that page can't be framed. The card names no address of the
//!   authority; the window's first address is good once.
//! - Connected, it disconnects: the grant is revoked at the authority
//!   if it answers, and forgotten here.
//! - Each button is audited first, by owner and feature, never a value.

use super::model::icon::Icon;
use super::model::words::{Line, Slot, Words};
use super::model::{Action, Block, Card, Field, Input, Style, Target};
use super::{Acted, Opened, bad};
use crate::core::audit::{Entry, Outcome as Logged, Who};
use crate::core::cx::Refusal;
use crate::core::declare::Feature;
use crate::core::grants::{GO, Status};
use crate::core::kernel::{Kernel, Refused};
use serde_json::Value;

pub(in crate::core) const LABEL: Words = Words::new("Connect an account");
pub(in crate::core) const ICON: Icon = Icon::AddLink;

/// Where a connect card stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::core) enum Stands {
    /// No client is stored for the person.
    NoClient,
    /// A client is; they haven't connected.
    Client,
    Connected,
}

impl From<Status> for Stands {
    fn from(s: Status) -> Stands {
        match (s.client, s.connected) {
            (_, true) => Stands::Connected,
            (true, false) => Stands::Client,
            (false, false) => Stands::NoClient,
        }
    }
}

fn post(verb: &'static str, label: &'static str, style: Style) -> Action {
    Action {
        verb,
        label: Words::new(label),
        style,
        target: Target::Post {
            path: "act",
            collect: &[],
        },
    }
}

/// The connect card for `service`, drawn from where it stands alone (and
/// so from a fixture).
pub(in crate::core) fn draw(service: &Words, stands: Stands) -> Card {
    let named = |template| Line::from(Words::fill(template, vec![Slot::Words(service.clone())]));
    let card = Card::new(ICON, LABEL);
    match stands {
        Stands::NoClient => card
            .with(Block::Heading(named("Connect {}")))
            .with(Block::Note(named(
                "First sesh needs the client that whoever runs sesh for you made at {}: ask them for its id and its secret. They go to sesh's secret store, and your agent never sees them.",
            )))
            .with(Block::Form(vec![
                Field {
                    id: "client_id",
                    label: Words::new("Client id"),
                    input: Input::Text {
                        value: None,
                        max: 300,
                    },
                },
                Field {
                    id: "client_secret",
                    label: Words::new("Client secret"),
                    input: Input::Password { max: 300 },
                },
            ]))
            .with(Block::Buttons {
                actions: vec![Action {
                    verb: "save",
                    label: Words::new("Save"),
                    style: Style::Main,
                    target: Target::Post {
                        path: "act",
                        collect: &["client_id", "client_secret"],
                    },
                }],
                expires: None,
            }),
        Stands::Client => card
            .with(Block::Heading(named("Connect {}")))
            .with(Block::Note(named(
                "A window opens where {} asks you to sign in and to say what sesh may do. Your agent works through sesh and never sees your sign-in.",
            )))
            .with(Block::Buttons {
                actions: vec![
                    Action {
                        verb: "connect",
                        label: Words::new("Connect"),
                        style: Style::Main,
                        target: Target::Leave { to: GO },
                    },
                    post(
                        "forget",
                        "Forget the client",
                        Style::Danger {
                            ask: Words::new(
                                "Forget the client? Everything you connected with it is disconnected, and you will need its id and secret again.",
                            ),
                            go: Words::new("Forget it"),
                            keep: Words::new("Keep"),
                        },
                    ),
                ],
                expires: None,
            }),
        Stands::Connected => card
            .with(Block::Heading(named("{} is connected")))
            .with(Block::Note(Line::from(
                "Your agent uses it through sesh, which asks you before anything is changed.",
            )))
            .with(Block::Buttons {
                actions: vec![post(
                    "disconnect",
                    "Disconnect",
                    Style::Danger {
                        ask: Words::new(
                            "Disconnect? Your agent can't use this account until you connect it again.",
                        ),
                        go: Words::new("Disconnect"),
                        keep: Words::new("Keep"),
                    },
                )],
                expires: None,
            }),
    }
}

/// A client's id or secret as typed: one line of printable ASCII.
fn typed(v: &Value, max: usize) -> Option<&str> {
    let s = v.as_str()?.trim();
    (!s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_graphic())).then_some(s)
}

fn refused(status: u16, m: &str) -> Refused {
    Refused {
        status,
        message: m.into(),
    }
}

fn why(r: Refusal) -> Refused {
    match r {
        Refusal::Unavailable(w) | Refusal::Outside(w) => refused(503, &w.text()),
        _ => refused(503, "This card is unavailable."),
    }
}

impl Kernel {
    /// The feature a connect card is for: one that declares a grant.
    fn connect_of(&self, o: &Opened) -> Result<&'static Feature, Refused> {
        let about = o.about.as_deref().ok_or_else(bad)?;
        self.registry
            .iter()
            .copied()
            .find(|f| f.id == about && f.grant().is_some())
            .ok_or_else(bad)
    }

    pub(in crate::core) async fn connect_card(&self, o: &Opened) -> Result<Card, Refused> {
        let f = self.connect_of(o)?;
        let (_, g) = f.grant().ok_or_else(bad)?;
        let status = self.grant_status(f, &o.owner).await.map_err(why)?;
        Ok(draw(&g.service, status.into()))
    }

    pub(in crate::core) async fn connect_act(
        &self,
        o: &Opened,
        verb: &str,
        sent: &Value,
    ) -> Result<Acted, Refused> {
        let f = self.connect_of(o)?;
        let stands: Stands = self.grant_status(f, &o.owner).await.map_err(why)?.into();
        // Each button belongs to one state of the card: the store says
        // which, never the card.
        let fits = matches!(
            (verb, stands),
            ("save", Stands::NoClient)
                | ("connect" | "forget", Stands::Client)
                | ("disconnect", Stands::Connected)
        );
        if !fits {
            return Err(refused(
                if matches!(verb, "save" | "connect" | "forget" | "disconnect") {
                    409
                } else {
                    400
                },
                "This card has no such button.",
            ));
        }
        let client = if verb == "save" {
            match (
                typed(&sent["client_id"], 300),
                typed(&sent["client_secret"], 300),
            ) {
                (Some(id), Some(secret)) => Some((id, secret)),
                _ => {
                    return Err(refused(
                        400,
                        "The client's id and its secret are both needed, each on one line. Nothing was saved.",
                    ));
                }
            }
        } else {
            None
        };
        if verb == "connect" && self.settings.cards_base.is_empty() {
            return Err(refused(
                503,
                "sesh doesn't know its own address, so it can't be connected.",
            ));
        }
        let mut e = Entry::new(Who::Person, Logged::Attempted);
        e.owner = Some(o.owner.0.clone());
        e.feature = Some(f.id.into());
        e.action = Some("connect".into());
        e.reason = Some(format!("connect card: {verb}"));
        if self.audit.write(&e).await.is_err() {
            return Err(refused(
                503,
                "The audit log is unavailable; nothing was done.",
            ));
        }
        let done = match (verb, client) {
            ("save", Some((id, secret))) => self
                .grant_save_client(f, &o.owner, id, secret)
                .await
                .map(|()| Acted::Said("Saved.".into())),
            ("connect", _) => self
                .grant_begin(f, &o.owner, o.agent.as_deref())
                .await
                .map(Acted::Leave),
            ("forget", _) => self
                .grant_forget_client(f, &o.owner)
                .await
                .map(|()| Acted::Said("Forgotten.".into())),
            _ => self
                .grant_forget(f, &o.owner)
                .await
                .map(|()| Acted::Said("Disconnected.".into())),
        };
        e.outcome = if done.is_ok() {
            Logged::Allowed
        } else {
            Logged::Failed
        };
        e.reason = Some(format!("connect card: {verb} done"));
        let _ = self.audit.write(&e).await;
        done.map_err(why)
    }
}
