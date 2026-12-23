//! The connect card (specs/039 contracts/grant.md; specs/096
//! contracts/connect-card.md; ADR 0045 d6, d7; ADR 0092; constitution
//! III): where a person gives a feature its grant.
//!
//! - It is opened by a grant of the core's bound to its owner and the
//!   feature, lasting `Settings::login_card_secs`. Every word on it is
//!   the core's, the feature's declared service or the setup its
//!   authority declares (`Authority::setup`): the card names no vendor.
//! - With no client stored, it says how the person makes one at the
//!   authority (the setup's steps, this install's redirect address, a
//!   button that opens the setup page) and is a one-time form for the
//!   client's id and secret. They go to the secret store; nothing typed
//!   is echoed in a reply, a later state, a notice or the audit log.
//! - With a client, Connect opens a window of the gateway's own
//!   (`Target::Leave`), which goes on to the authority's consent page:
//!   that page can't be framed. A closed section names what the
//!   authority may show in place of its question, and what puts each
//!   right.
//! - Connected, it disconnects: the grant is revoked at the authority
//!   if it answers, and forgotten here. A closed section says what a
//!   refused call usually means.
//! - An authority's page opens only by a button (`Target::Beside`): the
//!   press is answered with the seam's own address, and for turning
//!   services on the feature's declared ids after it. The card holds no
//!   link and no address but this install's redirect address, which is
//!   the operator's setting and so drawn as outside text.
//! - Each button is audited first, by owner and feature, never a value.

use super::model::icon::Icon;
use super::model::words::{Line, Outside, Slot, Words};
use super::model::{Action, Block, Card, Fact, Field, Input, Style, Target, Value};
use super::{Acted, Opened, bad};
use crate::core::audit::{Entry, Outcome as Logged, Who};
use crate::core::cx::Refusal;
use crate::core::declare::{Feature, Setup};
use crate::core::grants::{GO, Status};
use crate::core::kernel::{Kernel, Refused};
use crate::core::seams::oauth;
use serde_json::Value as Json;

pub(in crate::core) const LABEL: Words = Words::new("Connect an account");
pub(in crate::core) const ICON: Icon = Icon::AddLink;

/// The most of this install's redirect address a card shows.
const ADDRESS_MAX: usize = 300;

const NO_ADDRESS: &str = "sesh doesn't know its own address, so nothing can be connected yet. Whoever runs sesh sets approvals_base_url in sesh.toml and runs sesh up.";
const WONT_FIT: &str = "{} takes a redirect address only if it is https with a public name, or localhost, so it will refuse this install's. Whoever runs sesh sets approvals_base_url in sesh.toml to one (tailscale serve gives one) and runs sesh up.";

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

/// What a connect card is drawn from, besides where it stands.
pub(in crate::core) struct View<'a> {
    /// The service, as the feature declares it.
    pub service: &'a Words,
    /// How a client is made at the grant's authority, if it says.
    pub setup: Option<&'static Setup>,
    /// The redirect address a client must list: this install's own,
    /// from the operator's setting. `None`: the gateway doesn't know
    /// its address.
    pub redirect: Option<&'a str>,
    /// Whether the authority would take that address.
    pub fits: bool,
    /// Whether the grant names anything to turn on at the authority.
    pub turn_on: bool,
    /// Whether its closed section is drawn open: only for a picture of
    /// it. A card the core serves starts with it closed.
    pub open: bool,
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

/// A button that opens one of the authority's pages beside the card.
fn beside(verb: &'static str, template: &'static str, named: &Words, style: Style) -> Action {
    Action {
        verb,
        label: Words::fill(template, vec![Slot::Words(named.clone())]),
        style,
        target: Target::Beside,
    }
}

fn steps(lines: &[&'static str]) -> Block {
    Block::Steps(lines.iter().map(|l| Line::from(*l)).collect())
}

/// The connect card, drawn from its view and where it stands alone (and
/// so from a fixture).
pub(in crate::core) fn draw(v: &View, stands: Stands) -> Card {
    let service = v.service;
    let named = |template| Line::from(Words::fill(template, vec![Slot::Words(service.clone())]));
    let mut card = Card::new(ICON, LABEL);
    // What stands in the way before any step, said first; then the
    // card's own note is cut to what a secret needs said (specs/101).
    let warned =
        v.setup.is_some() && stands != Stands::Connected && (v.redirect.is_none() || !v.fits);
    if let Some(s) = v.setup.filter(|_| stands != Stands::Connected) {
        match v.redirect {
            None => card = card.with(Block::Warn(Words::new(NO_ADDRESS))),
            Some(_) if !v.fits => {
                let name = || Slot::Words(s.name.clone());
                card = card.with(Block::Warn(Words::fill(WONT_FIT, vec![name()])));
            }
            Some(_) => {}
        }
    }
    // This install's redirect address, under the authority's name for
    // the box it goes in.
    let address = |s: &Setup| {
        v.redirect.map(|r| {
            Block::Fields(vec![Fact::new(
                s.redirect_box.clone(),
                Value::Quote(Outside::address(r, ADDRESS_MAX)),
            )])
        })
    };
    let turn_on = |style| beside("turn_on", "Turn on services for {}", service, style);
    let clients = |s: &Setup| beside("clients", "Open your clients at {}", &s.name, Style::Small);
    let form = || {
        Block::Form(vec![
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
        ])
    };
    let save = || Block::Buttons {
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
    };
    match (stands, v.setup) {
        (Stands::NoClient, None) => card
            .with(Block::Heading(named("Connect {}")))
            .with(Block::Note(named(
                "First sesh needs the client that whoever runs sesh for you made at {}: ask them for its id and its secret. They go to sesh's secret store, and your agent never sees them.",
            )))
            .with(form())
            .with(save()),
        (Stands::NoClient, Some(s)) => {
            card = card
                .with(Block::Heading(named("Connect {}")))
                .with(Block::Note(Line::from(if warned {
                    Words::new("Its id and secret go to sesh's secret store, never to your agent.")
                } else {
                    Words::fill(
                        "sesh reaches {} with a client of your own at {}: an id and a secret you make once and type here. They go to sesh's secret store, never to your agent.",
                        vec![Slot::Words(service.clone()), Slot::Words(s.name.clone())],
                    )
                })));
            // Making the client is done once, at the authority: its steps,
            // the address they paste and the button to its page are
            // folded, so the card with its form fits a phone (specs/101).
            let mut make = vec![
                Block::Note(Line::from(
                    "If someone else runs sesh for you, make it together.",
                )),
                steps(s.steps),
            ];
            make.extend(address(s));
            make.push(Block::Buttons {
                actions: vec![beside("make", "Open {}'s setup page", &s.name, Style::Alt)],
                expires: None,
            });
            card = card
                .with(Block::Details {
                    key: "make",
                    summary: Words::fill(
                        "Make your client at {}: {} steps",
                        vec![
                            Slot::Words(s.name.clone()),
                            Slot::Num(s.steps.len() as i64),
                        ],
                    ),
                    open: false,
                    blocks: make,
                })
                .with(form())
                .with(save());
            let mut other = vec![
                Block::Note(Line::from("That works too, if all of this holds:")),
                steps(s.by_hand),
            ];
            other.extend(address(s));
            if v.turn_on {
                other.push(Block::Buttons {
                    actions: vec![turn_on(Style::Small)],
                    expires: None,
                });
            }
            card.with(Block::Details {
                key: "byhand",
                summary: Words::new("Made your client another way?"),
                open: v.open,
                blocks: other,
            })
        }
        (Stands::Client, setup) => {
            card = card
                .with(Block::Heading(named("Connect {}")))
                .with(Block::Note(named(
                    "A window opens where {} asks you to sign in and to say what sesh may do. Your agent works through sesh and never sees your sign-in.",
                )));
            if let Some(s) = setup {
                let name = || vec![Slot::Words(s.name.clone())];
                card = card.with(Block::Steps(vec![
                    Line::from(Words::fill(
                        "Sign in with the {} account your client was made with.",
                        name(),
                    )),
                    Line::from(Words::fill(
                        "Allow everything {} lists. If any of it is left out, sesh connects nothing.",
                        name(),
                    )),
                ]));
            }
            card = card.with(Block::Buttons {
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
            });
            let Some(s) = setup else {
                return card;
            };
            let mut trouble = vec![Block::Fields(
                s.faults
                    .iter()
                    .map(|f| Fact::new(Words::new(f.name), Value::Words(Words::new(f.fix))))
                    .collect(),
            )];
            trouble.extend(address(s));
            let mut pages = vec![clients(s)];
            if v.turn_on {
                pages.push(turn_on(Style::Small));
            }
            trouble.push(Block::Buttons {
                actions: pages,
                expires: None,
            });
            card.with(Block::Details {
                key: "trouble",
                summary: Words::fill(
                    "If {} shows an error instead",
                    vec![Slot::Words(s.name.clone())],
                ),
                open: v.open,
                blocks: trouble,
            })
        }
        (Stands::Connected, setup) => {
            card = card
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
                });
            let Some(s) = setup else {
                return card;
            };
            let mut pages = vec![];
            if v.turn_on {
                pages.push(turn_on(Style::Small));
            }
            pages.push(clients(s));
            card.with(Block::Details {
                key: "refused",
                summary: Words::fill(
                    "If your agent says {} refused",
                    vec![Slot::Words(service.clone())],
                ),
                open: v.open,
                blocks: vec![
                    Block::Note(Line::from(Words::fill(
                        "A call refused once you are connected is usually one of two things in your client's project at {}:",
                        vec![Slot::Words(s.name.clone())],
                    ))),
                    steps(s.refused),
                    Block::Buttons {
                        actions: pages,
                        expires: None,
                    },
                ],
            })
        }
    }
}

/// A client's id or secret as typed: one line of printable ASCII.
fn typed(v: &Json, max: usize) -> Option<&str> {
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
    /// What `feature`'s connect page does, in a line for the operator
    /// who hands its link on (specs/096 FR-011). `None` for a feature
    /// with no grant.
    pub(in crate::core) fn connect_says(&self, feature: &str) -> Option<String> {
        let (_, g) = self.registry.iter().find(|f| f.id == feature)?.grant()?;
        let service = || Slot::Words(g.service.clone());
        Some(
            match g.authority.setup {
                Some(s) => Words::fill(
                    "The page walks them through it: making their own client at {} (it shows the address to paste there), connecting {}, and what to put right if {} refuses.",
                    vec![
                        Slot::Words(s.name.clone()),
                        service(),
                        Slot::Words(s.name.clone()),
                    ],
                ),
                None => Words::fill(
                    "The page takes their client's id and secret, then connects {}.",
                    vec![service()],
                ),
            }
            .text(),
        )
    }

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
        let redirect = self.grant_redirect();
        Ok(draw(
            &View {
                service: &g.service,
                setup: g.authority.setup,
                redirect: redirect.as_deref(),
                fits: redirect
                    .as_deref()
                    .is_some_and(|r| oauth::takes_redirect(g.authority, &self.settings.outside, r)),
                turn_on: oauth::turn_on_address(g.authority, &f.services()).is_some(),
                open: false,
            },
            status.into(),
        ))
    }

    pub(in crate::core) async fn connect_act(
        &self,
        o: &Opened,
        verb: &str,
        sent: &Json,
    ) -> Result<Acted, Refused> {
        let f = self.connect_of(o)?;
        let (_, g) = f.grant().ok_or_else(bad)?;
        let stands: Stands = self.grant_status(f, &o.owner).await.map_err(why)?.into();
        // One of the authority's pages, for a button that opens it: the
        // seam's own address, and for turning on the feature's declared
        // ids after it. Nothing of the request is in it.
        let page = g.authority.setup.and_then(|s| match verb {
            "make" => Some(s.make.to_string()),
            "clients" => Some(s.clients.to_string()),
            "turn_on" => oauth::turn_on_address(g.authority, &f.services()),
            _ => None,
        });
        // Each button belongs to one state of the card: the store says
        // which, never the card.
        let fits = match (verb, stands) {
            ("save", Stands::NoClient)
            | ("connect" | "forget", Stands::Client)
            | ("disconnect", Stands::Connected) => true,
            ("make", Stands::NoClient)
            | ("clients", Stands::Client | Stands::Connected)
            | ("turn_on", _) => page.is_some(),
            _ => false,
        };
        if !fits {
            let known = matches!(verb, "save" | "connect" | "forget" | "disconnect")
                || (page.is_some() && matches!(verb, "make" | "clients"));
            return Err(refused(
                if known { 409 } else { 400 },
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
        if verb == "connect" && self.grant_redirect().is_none() {
            return Err(refused(503, NO_ADDRESS));
        }
        let mut e = Entry::new(Who::Person, Logged::Attempted);
        e.owner = Some(o.owner.0.clone());
        e.feature = Some(f.id.into());
        e.action = Some("connect".into());
        e.reason = Some(format!("connect card: {verb}"));
        let act = async {
            match (verb, client) {
                // The page opens in the person's browser, beside the card.
                ("make" | "clients" | "turn_on", _) => {
                    page.map(Acted::Out).ok_or(Refusal::NotFound)
                }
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
            }
        };
        // Its attempt, the press, its outcome: nothing is done without
        // the first (ADR 0107 d4).
        let done = self
            .audit
            .step(e, act, |done| {
                let how = if done.is_ok() {
                    Logged::Allowed
                } else {
                    Logged::Failed
                };
                (how, Some(format!("connect card: {verb} done")))
            })
            .await
            .map_err(|_| refused(503, "The audit log is unavailable; nothing was done."))?;
        done.map_err(why)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cards::model::render;
    use crate::core::seams::oauth::GOOGLE;

    fn html(redirect: Option<&str>, fits: bool, stands: Stands) -> String {
        let service = Words::new("Google Calendar");
        render::card(&draw(
            &View {
                service: &service,
                setup: GOOGLE.setup,
                redirect,
                fits,
                turn_on: true,
                open: false,
            },
            stands,
        ))
    }

    #[test]
    fn an_address_the_authority_wont_take_is_said_before_any_step() {
        // specs/096 FR-007
        let fine = html(
            Some("https://sesh.example.net/grant/back"),
            true,
            Stands::NoClient,
        );
        assert!(!fine.contains("class=warn"), "{fine}");
        assert!(fine.contains("<dt>Authorized redirect URI</dt>"), "{fine}");
        assert!(fine.contains("https://sesh.example.net/grant/back"));
        for stands in [Stands::NoClient, Stands::Client] {
            let wont = html(Some("http://192.168.1.20:7002/grant/back"), false, stands);
            let (warn, heading) = (wont.find("class=warn").unwrap(), wont.find("<h1").unwrap());
            assert!(warn < heading, "the warning comes first: {wont}");
            assert!(wont.contains("Google takes a redirect address only if it is https"));
            assert!(wont.contains("approvals_base_url"));
            // The address is still shown: it is what the operator changes.
            assert!(wont.contains("http://192.168.1.20:7002/grant/back"));
            let none = html(None, false, stands);
            assert!(none.contains("sesh doesn&#39;t know its own address"));
            assert!(!none.contains("grant/back"));
            assert!(!none.contains("<dt>Authorized redirect URI</dt>"), "{none}");
        }
        // Once connected the address no longer matters.
        let connected = html(None, false, Stands::Connected);
        assert!(!connected.contains("class=warn"), "{connected}");
    }

    #[test]
    fn the_installs_address_is_drawn_as_outside_text_and_no_state_holds_a_link() {
        // specs/096 FR-006, FR-007; specs/035 FR-022. The address is the
        // operator's setting: whatever it holds, it is escaped, and the
        // authority's own pages are never in the card.
        let hostile = "https://sesh.example/\"><a href=https://evil.example>x</a><script>";
        let console = url::Url::parse(GOOGLE.setup.expect("a setup").make).unwrap();
        let console = console.host_str().expect("the console's host").to_string();
        for stands in [Stands::NoClient, Stands::Client, Stands::Connected] {
            for redirect in [Some(hostile), Some("https://sesh.example/grant/back"), None] {
                let h = html(redirect, true, stands);
                render::check(&h).unwrap_or_else(|why| panic!("{stands:?}: {why}: {h}"));
                assert!(!h.contains(&console), "{stands:?}: {h}");
            }
        }
        let h = html(Some(hostile), true, Stands::NoClient);
        assert!(h.contains("&lt;a href=https://evil.example&gt;"), "{h}");
    }

    #[test]
    fn googles_steps_end_at_the_cards_own_form() {
        // specs/096 FR-003: the card for a grant at Google, with no
        // client: Google's steps, then the address, the button, the form.
        let h = html(
            Some("https://sesh.example.net/grant/back"),
            true,
            Stands::NoClient,
        );
        let at = |needle: &str| h.find(needle).unwrap_or_else(|| panic!("{needle}: {h}"));
        let order = [
            at("a client of your own at Google"),
            at("Press Open Google&#39;s setup page"),
            at("Use this client for an AI-powered agent"),
            at("https://sesh.example.net/grant/back"),
            at("data-act=make data-out=beside"),
            at("Client secret"),
            at("data-act=save"),
            at("Made your client another way?"),
        ];
        assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}: {h}");
    }
}
