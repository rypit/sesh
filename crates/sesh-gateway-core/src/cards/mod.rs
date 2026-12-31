//! Cards (specs/037 contract §8; ADR 0043 d3, d5, d8, d10, d20, d30;
//! ADR 0040, ADR 0041): the person's surface.
//!
//! - A feature declares its cards ([`CardDecl`]): an id, an icon, a label,
//!   the lifetime of its grant, a `draw` from a `Cx` to a [`Card`], the
//!   buttons it shows, each naming an action of the same feature, and its
//!   fixtures. It writes no route, handler, HTML, style or script.
//! - The core serves every card, once for all ([`routes`]): the shell at
//!   `/c/<feature>/<card>/<grant>`, its `/state` (`draw`, run as a read by
//!   the person and audited, never with content in the audit log) and its
//!   `/act` (the named button's action, run by the kernel as
//!   `Actor::Person`: audited before it acts, refused if the audit fails,
//!   never gated). A button names only its own feature's action. The
//!   danger style's two taps are the card's, never a gate.
//! - A card is opened by a grant the core issues ([`Kernel::card_address`])
//!   bound to one owner and one card, and to the one thing it is about if
//!   it is about one; its secret travels in the address's fragment and is
//!   stored hashed; it expires with the card's lifetime. Every bad grant
//!   gets one answer.
//! - The core's own cards: an ask's ([`ask`]), the person's answer to an
//!   agent's change, and the credential card ([`login`]), where a site's
//!   login is typed. They are served at `/c/core/ask/…` and
//!   `/c/core/login/…`; no feature may be called `core`.

pub mod ask;
pub mod confirm;
pub mod connect;
pub mod folder;
pub mod link;
pub mod list;
pub mod login;
pub mod map;
pub mod model;
pub mod routes;

use super::audit::{Entry, Outcome as Logged, Who};
use super::cx::{Actor, AgentId, Cx, Grant, Lost, Open, Owner, Refusal};
use super::data::{self, AgentRef, Scope};
use super::declare::{Feature, Words};
use super::effects::{Delivery, DeliveryKind};
use super::kernel::{Kernel, Refused};
use futures_util::future::BoxFuture;
use model::Card;
use model::icon::Icon;
use model::render;
use serde_json::{Value, json};

/// The id that names the core's own cards in an address. No feature may
/// take it.
pub const CORE: &str = "core";
/// The core's own cards.
pub const ASK: &str = "ask";
pub const LOGIN: &str = "login";
/// A session's live view (`core/sessions.rs`).
pub const LIVE: &str = "live";
/// Where a person gives a feature its grant ([`connect`]).
pub const CONNECT: &str = "connect";
/// A service's own confirmation ([`confirm`]).
pub const CONFIRM: &str = "confirm";
/// An outside link's page ([`link`]; specs/090).
pub const LINK: &str = "link";

/// A card a feature declares.
pub struct CardDecl {
    /// `"list"`: the address is `/c/<feature>/<id>/<grant>`.
    pub id: &'static str,
    pub icon: Icon,
    pub label: Words,
    /// How long its grant lasts.
    pub lifetime: Lifetime,
    /// The card now, for the person the grant is bound to; `about` is the
    /// one thing it is about, if any. Run as a read: nothing it writes is
    /// kept.
    pub draw: DrawFn,
    /// The buttons it may show: what each sends and the action it runs.
    pub buttons: &'static [Button],
    /// The buttons that put another of the feature's cards in its place
    /// (`Target::Open`): the verb, and the card.
    pub opens: &'static [Opens],
    /// The card in each state its screenshots show, with the outside text
    /// `Texts` gives: plain words for screenshots, hostile text for the
    /// check that every card draws safely.
    pub fixtures: fn(&Texts) -> Vec<Fixture>,
    /// It draws a forecast (`Block::Forecast`; specs/097): its shell
    /// carries the forecast's rules. A card that draws one and doesn't
    /// say so fails the walk.
    pub forecast: bool,
    /// It draws a route (`Block::Route`; specs/098, ADR 0095): its shell
    /// carries the route's rules and the map. A card that draws one and
    /// doesn't say so fails the walk.
    pub map: bool,
    /// The buttons that open an outside address (`Target::Out`; ADR
    /// 0096): each runs its action as the person, and the address it
    /// answers is opened only under one of its origins.
    pub outs: &'static [Out],
}

/// A button that opens an outside address on the person's press: the
/// `verb` its button sends, the action of the same feature that answers
/// the address (`{"address": "https://…"}`), and the origins the
/// address must start with, each `https` with its path's start
/// (`https://maps.apple.com/`).
#[derive(Clone, Copy, Debug)]
pub struct Out {
    pub verb: &'static str,
    pub action: &'static str,
    pub origins: &'static [&'static str],
}

/// A card's `draw`.
pub type DrawFn =
    for<'a, 'c> fn(&'a mut Cx<'c>, Option<String>) -> BoxFuture<'a, Result<Card, Refusal>>;

/// A grant's lifetime, in seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lifetime(pub i64);

/// One button a card may show: the `verb` its button sends, the id of the
/// action of the same feature it runs, and whether that can't be undone
/// (then the card must draw it with `Style::Danger`'s two taps).
#[derive(Clone, Copy, Debug)]
pub struct Button {
    pub verb: &'static str,
    pub action: &'static str,
    pub confirm: bool,
}

/// A button that opens another card of the same feature, for the same
/// person, in this one's place.
#[derive(Clone, Copy, Debug)]
pub struct Opens {
    pub verb: &'static str,
    pub card: &'static str,
    /// The card it opens is about the row or group the button is in:
    /// its id as the card sent it, a [`model::RowId`]'s characters only
    /// (specs/119: a file's own view). The card opened reads it as its
    /// `about` and checks it as it would any outside text.
    pub about: bool,
}

/// What came of a button pressed: the words for the person, or the card
/// that takes this one's place.
#[derive(Debug)]
pub enum Acted {
    Said(String),
    Open(CardLink),
    /// A window of the gateway's own to open, by its path
    /// (`Target::Leave`); the card stays.
    Leave(String),
    /// The one-use code of what the person pressed: the card hands it to
    /// the chat app's page that frames it, which sends it back signed in
    /// as that person (an ask's or a confirmation's answer, threat model
    /// F6; specs/123 contracts/card-messages.md). The card stays.
    Answer(String),
    /// A live view's larger window, by its own grant: the stream opens
    /// it at `<path>/control`, the secret in the fragment. The card stays.
    Control(CardLink),
    /// An outside address the person chose to open (`Target::Out`): the
    /// card's script opens it only if it is a web one. The card stays.
    Out(String),
}

/// One state of a card, for its screenshot.
pub struct Fixture {
    pub state: Option<&'static str>,
    pub card: Card,
}

/// The outside text a fixture shows: its own plain words, or one hostile
/// text in every outside place.
pub enum Texts<'h> {
    Plain,
    Hostile(&'h str),
}

impl Texts<'_> {
    /// The text for one outside place: `plain`, unless hostile.
    pub fn t(&self, plain: &'static str) -> String {
        match self {
            Texts::Plain => plain.to_string(),
            Texts::Hostile(h) => h.to_string(),
        }
    }
}

/// A card's address, as the relay or a post gives it to the person:
/// `path` on the approvals listener, `secret` for its fragment only.
#[derive(Clone, PartialEq, Eq)]
pub struct CardLink {
    pub path: String,
    pub secret: String,
}

impl CardLink {
    /// The whole address on `base`: the secret in the fragment, never in
    /// the request.
    pub fn address(&self, base: &str) -> String {
        format!(
            "{}{}#{}",
            base.trim_end_matches('/'),
            self.path,
            self.secret
        )
    }
}

impl std::fmt::Debug for CardLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CardLink({} #…)", self.path)
    }
}

/// The one answer every bad grant gets: wrong, expired, another card's or
/// another person's (L-CRD-017, L-ISO-055).
pub const BAD_GRANT: &str =
    "This card has expired or isn't yours. Ask your agent to show it again.";
/// The most cards one grant opens through its buttons (`opens`, and a
/// live view's "Open"): each press issues a grant, and the core keeps
/// only a grant's hash, so it can't hand one out again (ADR 0077 d4).
pub const OPENS_MAX: i64 = 20;
/// What a press past [`OPENS_MAX`] is told.
pub const OPENED_ENOUGH: &str =
    "This card has opened as many cards as it may. Ask your agent to show it again.";
/// A one-time card already answered.
pub const USED: &str = "This card was already answered.";

/// A grant the core checked: whose, which card, about what.
#[derive(Clone, Debug)]
pub(crate) struct Opened {
    /// The grant's id: every card opens only through one.
    pub grant: String,
    pub owner: Owner,
    pub feature: String,
    pub card: String,
    pub about: Option<String>,
    pub agent: Option<String>,
    pub used: bool,
    /// A live view's control grant: the larger window's (ADR 0077 d3).
    pub control: bool,
    /// The grant whose button issued this one, if one did.
    pub opened_by: Option<String>,
    /// An outside link's address (`core/link` only).
    pub link: Option<String>,
}

fn bad() -> Refused {
    Refused {
        status: 403,
        message: BAD_GRANT.into(),
    }
}

/// Whether a grant's id could be one (the core makes 32 hex characters).
fn plain_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric())
}

impl Kernel {
    /// The card `card` of `feature`, if it declares it.
    pub(crate) fn card_decl(
        &self,
        feature: &str,
        card: &str,
    ) -> Option<(&'static Feature, &'static CardDecl)> {
        let f = self.registry.iter().copied().find(|f| f.id == feature)?;
        let c = f.offers.cards.iter().find(|c| c.id == card)?;
        Some((f, c))
    }

    /// Whether `/c/<feature>/<card>/` is a card's address: a declared card
    /// or one of the core's.
    pub(crate) fn is_card(&self, feature: &str, card: &str) -> bool {
        (feature == CORE
            && matches!(
                card,
                ASK | LOGIN | LIVE | CONNECT | CONFIRM | LINK | folder::FOLDER
            ))
            || self.card_decl(feature, card).is_some()
    }

    /// Issues a grant for one card of one owner: its id and its secret,
    /// of which only the hash is kept.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn grant_card(
        &self,
        owner: &Owner,
        feature: &str,
        card: &str,
        about: Option<&str>,
        agent: Option<&AgentId>,
        lifetime: i64,
        one_use: bool,
    ) -> Result<CardLink, data::Error> {
        let id = sesh_core::util::random_hex(16).unwrap_or_default();
        let secret = super::asks::new_secret();
        let now = self.now();
        let sha = super::asks::sha256_hex(&secret);
        let (f, c) = (feature.to_string(), card.to_string());
        let about = about.map(str::to_string);
        let agent = agent.map(|a| a.0.clone());
        let o = owner.0.clone();
        let rid = id.clone();
        self.in_tx(owner, |rows| {
            Box::pin(async move {
                rows.execute(
                    "INSERT INTO card_grants (id, owner, feature, card, about, agent, secret_sha256, \
                     created_at, expires_at, one_use) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                    &[&rid, &o, &f, &c, &about, &agent.as_deref().map(AgentRef), &sha, &now, &(now + lifetime), &one_use],
                )
                .await
            })
        })
        .await?;
        Ok(CardLink {
            path: format!("/c/{feature}/{card}/{id}"),
            secret,
        })
    }

    /// A grant that the opened grant `from`'s button issues, for the same
    /// owner, recording `from`: `None` once `from` has issued
    /// [`OPENS_MAX`] (ADR 0077 d4). `control` marks a live view's larger
    /// window's (d3).
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn grant_from(
        &self,
        from: &Opened,
        feature: &str,
        card: &str,
        about: Option<&str>,
        agent: Option<&AgentId>,
        lifetime: i64,
        control: bool,
    ) -> Result<Option<CardLink>, data::Error> {
        let id = sesh_core::util::random_hex(16).unwrap_or_default();
        let secret = super::asks::new_secret();
        let now = self.now();
        let sha = super::asks::sha256_hex(&secret);
        let (f, c) = (feature.to_string(), card.to_string());
        let about = about.map(str::to_string);
        let agent = agent.map(|a| a.0.clone());
        let o = from.owner.0.clone();
        let (rid, parent) = (id.clone(), from.grant.clone());
        let made = self
            .in_tx(&from.owner, |rows| {
                Box::pin(async move {
                    // One press at a time per opening grant, so the count
                    // holds.
                    rows.query_opt(
                        "SELECT id FROM card_grants WHERE id = $1 FOR UPDATE",
                        &[&parent],
                    )
                    .await?;
                    let n: i64 = data::col(
                        &rows
                            .query_one(
                                "SELECT count(*) AS n FROM card_grants WHERE opened_by = $1",
                                &[&parent],
                            )
                            .await?,
                        "n",
                    )?;
                    if n >= OPENS_MAX {
                        return Ok(false);
                    }
                    rows.execute(
                        "INSERT INTO card_grants (id, owner, feature, card, about, agent, secret_sha256, \
                         created_at, expires_at, one_use, control, opened_by) \
                         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
                        // A control grant is good for one window.
                        &[&rid, &o, &f, &c, &about, &agent.as_deref().map(AgentRef), &sha, &now, &(now + lifetime), &control, &control, &parent],
                    )
                    .await?;
                    Ok(true)
                })
            })
            .await?;
        Ok(made.then(|| CardLink {
            path: format!("/c/{feature}/{card}/{id}"),
            secret,
        }))
    }

    /// The address of a delivered effect that is a card, with a grant
    /// issued for it now (contract §7, §8): a feature's card, an ask's
    /// card, a credential card, or a session's live view. A file is not a
    /// card here: `None`. `agent` is the run's, for a credential card's notice.
    pub async fn card_address(
        &self,
        owner: &Owner,
        agent: Option<&AgentId>,
        d: &Delivery,
    ) -> Option<CardLink> {
        match d.kind {
            DeliveryKind::Show | DeliveryKind::Note => {
                let (card, about) = match d.key.split_once('/') {
                    Some((c, a)) => (c, Some(a)),
                    None => (d.key.as_str(), None),
                };
                let (_, c) = self.card_decl(&d.feature, card)?;
                self.grant_card(owner, &d.feature, c.id, about, agent, c.lifetime.0, false)
                    .await
                    .ok()
            }
            DeliveryKind::Ask => {
                let id = d.key.clone();
                let ask = self
                    .in_tx(owner, |rows| {
                        Box::pin(async move { super::asks::get(&rows, &id).await })
                    })
                    .await
                    .ok()
                    .flatten()?;
                let left = (ask.expires_at - self.now()).max(60);
                self.grant_card(owner, CORE, ASK, Some(&ask.id), agent, left, false)
                    .await
                    .ok()
            }
            DeliveryKind::Login => {
                let host = super::cards::model::words::Host::new(&d.key)?;
                self.login_link(owner, &d.feature, &host, agent).await
            }
            DeliveryKind::Session => self.live_link(owner, agent, &d.feature, &d.key).await,
            DeliveryKind::Connect => self.connect_link(owner, &d.feature, agent).await,
            DeliveryKind::Confirm => {
                let c = self.confirmation(owner, &d.key).await.ok().flatten()?;
                let left = (c.expires_at - self.now()).max(60);
                self.grant_card(owner, CORE, CONFIRM, Some(&c.id), agent, left, false)
                    .await
                    .ok()
            }
            DeliveryKind::Attach => None,
        }
    }

    /// A credential card for `owner`'s login to `host` under `feature`'s
    /// site-login credential: a one-use grant, issued now. `agent` is the
    /// one told how it ended.
    pub(crate) async fn login_link(
        &self,
        owner: &Owner,
        feature: &str,
        host: &super::cards::model::words::Host,
        agent: Option<&AgentId>,
    ) -> Option<CardLink> {
        let f = self.registry.iter().find(|f| f.id == feature)?;
        login::credential_of(f)?;
        let about = format!("{}/{}", f.id, host.as_str());
        self.grant_card(
            owner,
            CORE,
            LOGIN,
            Some(&about),
            agent,
            self.settings.login_card_secs,
            true,
        )
        .await
        .ok()
    }

    /// A connect card for `owner`'s grant to `feature`, which declares
    /// one. `agent` is the one told how it ended.
    pub(crate) async fn connect_link(
        &self,
        owner: &Owner,
        feature: &str,
        agent: Option<&AgentId>,
    ) -> Option<CardLink> {
        let f = self.registry.iter().find(|f| f.id == feature)?;
        f.grant()?;
        self.grant_card(
            owner,
            CORE,
            CONNECT,
            Some(f.id),
            agent,
            self.settings.login_card_secs,
            false,
        )
        .await
        .ok()
    }

    /// Checks a grant for `/c/<feature>/<card>/<id>` with `secret`: the
    /// core's read across owners, then the hash compared in constant time.
    /// Only a grant opens a card: an ask has no secret of its own.
    pub(crate) async fn open_card(
        &self,
        feature: &str,
        card: &str,
        id: &str,
        secret: &str,
    ) -> Result<Opened, Refused> {
        if !plain_id(id) || secret.is_empty() || !self.is_card(feature, card) {
            return Err(bad());
        }
        let read_id = id.to_string();
        let found = async {
            let mut conn = self.pool.sweep().await?;
            let tx = conn.begin(Scope::all_owners()).await?;
            tx.rows()
                .query_opt(
                    "SELECT owner, feature, card, about, agent, secret_sha256, expires_at, \
                     used_at, control, opened_by, link FROM card_grants WHERE id = $1",
                    &[&read_id],
                )
                .await
        }
        .await
        .map_err(|_| Refused {
            status: 503,
            message: "Cards are unavailable.".into(),
        })?;
        let now = self.now();
        let sha = super::asks::sha256_hex(secret);
        let Some(g) = found else {
            return Err(bad());
        };
        let ok = super::asks::ct_eq(&sha, &g.get::<_, String>("secret_sha256"))
            && g.get::<_, String>("feature") == feature
            && g.get::<_, String>("card") == card
            && g.get::<_, i64>("expires_at") > now;
        if !ok {
            return Err(bad());
        }
        let opened = Opened {
            grant: id.to_string(),
            owner: Owner(g.get("owner")),
            feature: feature.into(),
            card: card.into(),
            about: g.get("about"),
            agent: data::agent_col_opt(&g, "agent").map_err(|_| bad())?,
            used: g.get::<_, Option<i64>>("used_at").is_some(),
            control: g.get("control"),
            opened_by: g.get("opened_by"),
            link: g.get("link"),
        };
        // The person must still be one.
        if self.directory.user(opened.owner.as_str()).is_none() {
            return Err(bad());
        }
        Ok(opened)
    }

    /// The person acting through an opened card.
    fn person_of(o: &Opened) -> Actor {
        Actor::Person {
            owner: o.owner.clone(),
            via: Grant(o.grant.clone()),
        }
    }

    /// A card drawn for the person who opened it: a read, audited with no
    /// content (the card's id, never what it shows).
    pub(crate) async fn draw_card(&self, o: &Opened) -> Result<Card, Refused> {
        let mut e = Entry::new(Who::Person, Logged::Allowed);
        e.owner = Some(o.owner.0.clone());
        e.feature = Some(o.feature.clone());
        e.action = Some(o.card.clone());
        e.reason = Some("card drawn".into());
        let card = match (o.feature.as_str(), o.card.as_str()) {
            (CORE, ASK) => self.ask_card(o).await,
            (CORE, LOGIN) => self.login_card(o).await,
            (CORE, LIVE) => self.live_card(o).await,
            (CORE, CONNECT) => self.connect_card(o).await,
            (CORE, CONFIRM) => self.confirm_card(o).await,
            (CORE, LINK) => self.link_card(o),
            (CORE, folder::FOLDER) => self.folder_card(o).await,
            _ => self.feature_card(o).await,
        };
        let card = match card {
            Ok(c) => c.at(self.clock_of(&o.owner).await),
            Err(why) => {
                e.outcome = Logged::Failed;
                e.reason = Some("card not drawn".into());
                self.audit.note(&e).await;
                return Err(why);
            }
        };
        if self.audit.write(&e).await.is_err() {
            return Err(Refused {
                status: 503,
                message: "The audit log is unavailable; nothing was shown.".into(),
            });
        }
        Ok(card)
    }

    /// What a card's times are read against for `owner`: now, their zone
    /// (specs/124; none when they gave none, so a time says UTC) and how
    /// the person writes dates.
    pub(crate) async fn clock_of(&self, owner: &Owner) -> model::words::Clock {
        let zone = self.zone_of(owner).await;
        model::words::Clock::new(
            self.now(),
            (zone != sesh_core::time::UTC)
                .then(|| jiff::tz::TimeZone::get(&zone).ok())
                .flatten(),
            self.directory
                .user(owner.as_str())
                .and_then(|u| u.dates)
                .unwrap_or_default(),
        )
    }

    async fn feature_card(&self, o: &Opened) -> Result<Card, Refused> {
        let (f, c) = self.card_decl(&o.feature, &o.card).ok_or_else(bad)?;
        let unavailable = || Refused {
            status: 503,
            message: "This card is unavailable.".into(),
        };
        let actor = Self::person_of(o);
        let about = o.about.clone();
        // A draw is a read: nothing it wrote is kept.
        self.with_cx(
            Open::read(f, &o.owner, &actor).for_agent(o.agent.as_deref()),
            move |cx| (c.draw)(cx, about),
        )
        .await
        .map_err(|lost| match lost {
            Lost::Code(Refusal::NotFound) => Refused {
                status: 404,
                message: "That is no longer there.".into(),
            },
            Lost::Open(_) | Lost::Code(_) | Lost::Commit(_) => unavailable(),
        })
    }

    /// The person presses `verb` on an opened card: the card's declared
    /// button, its action run by the kernel as the person (audited before
    /// it acts; no gate). The arguments are the ones the action declares,
    /// taken from what the card sent; what the card is about is the
    /// grant's, never the card's.
    pub(crate) async fn act_on_card(
        &self,
        o: &Opened,
        verb: &str,
        sent: &Value,
    ) -> Result<Acted, Refused> {
        match (o.feature.as_str(), o.card.as_str()) {
            (CORE, ASK) => return self.ask_act(o, verb, sent).await,
            (CORE, LOGIN) => return self.login_act(o, verb, sent).await.map(Acted::Said),
            (CORE, CONNECT) => return self.connect_act(o, verb, sent).await,
            (CORE, CONFIRM) => return self.confirm_act(o, verb).await,
            (CORE, LINK) => return self.link_act(o, verb).await,
            (CORE, folder::FOLDER) => return self.folder_act(o, verb, sent).await,
            // The live view's one button issues its larger window a grant
            // of its own, which the stream opens (ADR 0077 d3).
            (CORE, LIVE) if verb == "open" => return self.live_open(o).await.map(Acted::Control),
            // Its "Stop" ends the session, and the card is drawn again;
            // its "Start again" opens the same session's card afresh
            // (specs/126, ADR 0119 d6, d7).
            (CORE, LIVE) if verb == "stop" => {
                return self.live_stop(o).await.map(|()| Acted::Said(String::new()));
            }
            (CORE, LIVE) if verb == "again" => return self.live_again(o).await.map(Acted::Open),
            (CORE, LIVE) => {
                return Err(Refused {
                    status: 400,
                    message: "This card has no such button.".into(),
                });
            }
            _ => {}
        }
        let (f, c) = self.card_decl(&o.feature, &o.card).ok_or_else(bad)?;
        if let Some(to) = c.opens.iter().find(|x| x.verb == verb) {
            // Another of its cards, for the same person: a grant issued
            // now, audited as the person's.
            let (_, other) = self.card_decl(f.id, to.card).ok_or_else(bad)?;
            let about = match to.about {
                true => Some(
                    sent["id"]
                        .as_str()
                        .and_then(model::RowId::new)
                        .ok_or_else(|| Refused {
                            status: 400,
                            message: "This card has no such button.".into(),
                        })?
                        .as_str()
                        .to_string(),
                ),
                false => None,
            };
            let mut e = Entry::new(Who::Person, Logged::Allowed);
            e.owner = Some(o.owner.0.clone());
            e.feature = Some(f.id.into());
            e.action = Some(other.id.into());
            e.reason = Some("card opened from another".into());
            let unavailable = || Refused {
                status: 503,
                message: "This card is unavailable.".into(),
            };
            self.audit.write(&e).await.map_err(|_| unavailable())?;
            let agent = o.agent.clone().map(AgentId);
            let link = self
                .grant_from(
                    o,
                    f.id,
                    other.id,
                    about.as_deref(),
                    agent.as_ref(),
                    other.lifetime.0,
                    false,
                )
                .await
                .map_err(|_| unavailable())?
                .ok_or_else(|| Refused {
                    status: 429,
                    message: OPENED_ENOUGH.into(),
                })?;
            return Ok(Acted::Open(link));
        }
        // A button that opens an outside address (ADR 0096): its action,
        // run as the person, answers the address, opened only under one
        // of the button's declared origins. Never audited or logged.
        if let Some(out) = c.outs.iter().find(|x| x.verb == verb) {
            let a = f
                .offers
                .actions
                .iter()
                .find(|a| a.id == out.action)
                .ok_or_else(|| Refused {
                    status: 400,
                    message: "This card has no such button.".into(),
                })?;
            let who = Kernel::person(o.owner.clone(), Grant(o.grant.clone()));
            // It is told the card's `about` and the button pressed, and
            // nothing the page sent.
            let mut args = serde_json::Map::new();
            if let Some(about) = &o.about {
                args.insert("about".into(), json!(about));
            }
            args.insert("verb".into(), json!(verb));
            let done = self.act(&who, f.id, a.id, Value::Object(args)).await?;
            let address = done.result["address"].as_str().unwrap_or_default();
            return out_address(out.origins, address).map(Acted::Out);
        }
        let Some(b) = c.buttons.iter().find(|b| b.verb == verb) else {
            return Err(Refused {
                status: 400,
                message: "This card has no such button.".into(),
            });
        };
        let a = f
            .offers
            .actions
            .iter()
            .find(|a| a.id == b.action)
            .ok_or_else(|| Refused {
                status: 400,
                message: "This card has no such button.".into(),
            })?;
        let args = button_args(a, o, sent);
        let who = Kernel::person(o.owner.clone(), Grant(o.grant.clone()));
        let done = self.act(&who, f.id, a.id, args).await?;
        // An action that asks the person for a login (replacing one) puts
        // the credential card in this one's place.
        if let Some(host) = done.effects.iter().find_map(|e| match e {
            super::cx::Effect::NeedCredential(h) => Some(h.clone()),
            _ => None,
        }) {
            let agent = o.agent.clone().map(AgentId);
            let link = self
                .login_link(&o.owner, f.id, &host, agent.as_ref())
                .await
                .ok_or_else(|| Refused {
                    status: 503,
                    message: "This card is unavailable.".into(),
                })?;
            return Ok(Acted::Open(link));
        }
        Ok(Acted::Said(
            done.said
                .map(|w| w.text())
                .unwrap_or_else(|| "Done.".into()),
        ))
    }

    /// Marks a one-time card answered: only one answer wins.
    pub(crate) async fn use_grant(&self, o: &Opened) -> Result<bool, data::Error> {
        let id = o.grant.clone();
        let now = self.now();
        self.in_tx(&o.owner, |rows| {
            Box::pin(async move {
                rows.execute(
                    "UPDATE card_grants SET used_at = $2 WHERE id = $1 AND used_at IS NULL",
                    &[&id, &now],
                )
                .await
                .map(|n| n == 1)
            })
        })
        .await
    }

    /// Removes grants expired a day ago, across owners: housekeeping,
    /// through the one function that may (the gateway can't delete one).
    pub async fn grants_sweep(&self) -> Result<i64, data::Error> {
        let mut c = self.pool.conn().await?;
        Ok(c.query_one_core("SELECT card_grants_prune() AS n", &[])
            .await?
            .get("n"))
    }
}

/// A button's arguments: what the card sent that its action declares,
/// never `about`, `secret` or `action`, and the grant's own `about`
/// where the action takes one.
fn button_args(a: &crate::declare::Action, o: &Opened, sent: &Value) -> Value {
    let schema = a.run.input().unwrap_or(Value::Null);
    let declared = schema["properties"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let mut args = serde_json::Map::new();
    if let Some(sent) = sent.as_object() {
        for (k, v) in sent {
            if declared.contains_key(k) && !matches!(k.as_str(), "about" | "secret" | "action") {
                args.insert(k.clone(), v.clone());
            }
        }
    }
    if declared.contains_key("about")
        && let Some(about) = &o.about
    {
        args.insert("about".into(), json!(about));
    }
    Value::Object(args)
}

/// What a card can't open.
pub const CANT_OPEN: &str = "This card can't open that.";

/// The outside address a button may open (ADR 0096 d2): `https`, with
/// no login, starting with one of the button's declared origins. Else
/// refused, the address said nowhere.
pub fn out_address(origins: &[&str], address: &str) -> Result<String, Refused> {
    let refused = || Refused {
        status: 502,
        message: CANT_OPEN.into(),
    };
    let u = url::Url::parse(address).map_err(|_| refused())?;
    let fine = u.scheme() == "https"
        && u.username().is_empty()
        && u.password().is_none()
        && u.as_str() == address
        && origins
            .iter()
            .any(|o| o.starts_with("https://") && address.starts_with(o));
    if fine {
        Ok(address.to_string())
    } else {
        Err(refused())
    }
}

// ---------------------------------------------------------------------------
// The gallery: every card in every state its screenshots show

/// The screenshots' "now": Thursday 15 January 2026, 09:00 UTC.
pub const GALLERY_NOW: i64 = 1_768_467_600;

/// When every sample ask's card expires: an hour after the screenshots'
/// "now".
const SAMPLE_EXPIRES: i64 = GALLERY_NOW + 3600;

/// The clock every page of the gallery is drawn against: its "now", in a
/// household in Oslo that writes dates day first. Fixed, so the pages are
/// the same every time.
pub fn gallery_clock() -> model::words::Clock {
    model::words::Clock::new(
        GALLERY_NOW,
        jiff::tz::TimeZone::get("Europe/Oslo").ok(),
        sesh_core::Dates::Dmy,
    )
}

impl Texts<'_> {
    /// A sample's arguments with every string in them outside text: as
    /// they are, or each one hostile.
    fn args(&self, v: Value) -> Value {
        match (self, v) {
            (Texts::Plain, v) => v,
            (Texts::Hostile(h), Value::String(_)) => json!(h),
            (Texts::Hostile(_), Value::Array(a)) => {
                Value::Array(a.into_iter().map(|x| self.args(x)).collect())
            }
            (Texts::Hostile(_), Value::Object(m)) => {
                Value::Object(m.into_iter().map(|(k, x)| (k, self.args(x))).collect())
            }
            (_, v) => v,
        }
    }
}

/// The icon of the feature that asks: its first card's, by the
/// declaration, never by any text.
pub(crate) fn ask_icon(f: &Feature) -> Icon {
    f.offers
        .cards
        .first()
        .map(|c| c.icon)
        .unwrap_or(Icon::VerifiedUser)
}

/// The ask's card for sample `s` of `f`'s action `a`, as the person sees
/// it in `state`, with `t`'s outside text: hostile, every string the
/// agent sent is the hostile text, it sends one more argument named by
/// it, and the agent's names and what the ask is about are it too. None
/// when `a` doesn't ask.
pub(crate) fn sample_ask(
    f: &Feature,
    a: &super::declare::Action,
    s: &super::declare::Sample,
    t: &Texts,
    state: ask::Settled,
) -> Option<Card> {
    sample_ask_during(f, a, s, t, state, None)
}

/// What a sample ask made outside any chat is labelled with, where no
/// registered feature's words are at hand.
#[cfg(any(test, feature = "testing"))]
pub(crate) const SAMPLE_CALLED: Words = Words::new("Your work");

/// As [`sample_ask`], made by a feature's run outside any chat, which
/// that feature calls `called`, with its title as `t` has it
/// (specs/091).
pub(crate) fn sample_ask_in_run(
    f: &Feature,
    a: &super::declare::Action,
    s: &super::declare::Sample,
    t: &Texts,
    called: &Words,
) -> Option<Card> {
    let during = ask::During {
        called: called.clone(),
        name: Some(t.t("Find a quiet table for Friday")),
    };
    sample_ask_during(f, a, s, t, ask::Settled::Pending, Some(during))
}

fn sample_ask_during(
    f: &Feature,
    a: &super::declare::Action,
    s: &super::declare::Sample,
    t: &Texts,
    state: ask::Settled,
    during: Option<ask::During>,
) -> Option<Card> {
    let super::declare::Does::Change(change) = &a.does else {
        return None;
    };
    let prompt = change.ask.prompt()?;
    let mut args = t.args((s.args)());
    if let (Texts::Hostile(h), Value::Object(m)) = (t, &mut args) {
        m.insert(h.to_string(), json!(h));
    }
    let about = s
        .about
        .iter()
        .map(|r| super::declare::Described {
            label: r.label.clone(),
            value: t.t(r.value),
            kind: r.kind,
        })
        .collect();
    Some(ask::draw(&ask::AskView {
        prompt,
        change,
        icon: ask_icon(f),
        who: ask::Who::Agent {
            shown: t.t("Robin"),
            id: t.t("robin"),
        },
        args,
        expires_at: SAMPLE_EXPIRES,
        state,
        here: s.here,
        about: Some(about),
        files: s
            .files
            .iter()
            .map(|f| {
                Some(ask::AskFile {
                    name: t.t(f.name),
                    mime: f.mime.to_string(),
                    size: f.size,
                })
            })
            .collect(),
        during,
    }))
}

/// A job's list of `f`'s action `a` (specs/100), drawn from its
/// listing's samples, and, for a change, one more row whose "now"
/// couldn't be read, all with `t`'s outside text. None when `a` isn't
/// listed in a job.
pub(crate) fn sample_list(f: &Feature, a: &super::declare::Action, t: &Texts) -> Option<Card> {
    let super::declare::Does::Change(change) = &a.does else {
        return None;
    };
    let super::declare::InStep::Listed(listing) = change.in_step else {
        return None;
    };
    let mut rows: Vec<list::RowView> = listing
        .samples
        .iter()
        .enumerate()
        .map(|(i, s)| list::RowView {
            place: u32::try_from(i + 1).unwrap_or(0),
            args: t.args((s.args)()),
            now: Some(super::declare::Now {
                title: t.t(s.title),
                fields: s
                    .now
                    .iter()
                    .map(|(arg, v)| (arg.to_string(), t.t(v)))
                    .collect(),
            }),
        })
        .collect();
    if listing.new.is_none() {
        let last = listing.samples.last()?;
        rows.push(list::RowView {
            place: u32::try_from(rows.len() + 1).unwrap_or(0),
            args: t.args((last.args)()),
            now: None,
        });
    }
    Some(list::draw(&list::ListView {
        listing,
        icon: ask_icon(f),
        who: ask::Who::Agent {
            shown: t.t("Robin"),
            id: t.t("robin"),
        },
        rows,
        expires_at: SAMPLE_EXPIRES,
        state: ask::Settled::Pending,
        job: Some(t.t("Bring the sheet's addresses into my contacts")),
    }))
}

/// The settled states of an ask's card the gallery shows once, as the
/// core's: their words are the core's, the question the first sample's.
const SETTLED: [(&str, ask::Settled); 3] = [
    ("done", ask::Settled::Done),
    ("declined", ask::Settled::Declined),
    ("expired", ask::Settled::Expired),
];

/// One page of the gallery: its stem (`<feature>/<card>[-<state>]`), the
/// card, and for a live view what its stream had put on it.
pub struct Shot {
    pub stem: String,
    pub card: Card,
    pub streamed: Option<super::sessions::Streamed>,
}

impl Shot {
    fn new(stem: String, card: Card) -> Self {
        Shot {
            stem,
            card: card.at(gallery_clock()),
            streamed: None,
        }
    }

    /// The card as drawn, with the stream's status line in place: what
    /// the card check reads.
    pub fn html(&self) -> String {
        let html = render::card(&self.card);
        match &self.streamed {
            // An ended session's card: the stream says nothing on it.
            Some(s) if s.state.is_empty() => html,
            Some(s) => html.replacen(
                "<p id=result role=status></p>",
                &format!(
                    "<p id=result role=status data-state={}>{}</p>",
                    s.state,
                    s.status.html()
                ),
                1,
            ),
            None => html,
        }
    }
}

/// Every card in every state its screenshots show, with `t`'s outside
/// text. For each feature of `registry`, in order: each card's fixtures
/// (`<feature>/<card>[-<state>]`), each sample of each action that asks
/// (`<feature>/ask-<action>-<sample>`), and its session's live view
/// (`<feature>/live[-<state>]`). Then the core's own (`core/…`): an ask's
/// settled states, drawn from the first sample, and the credential card.
pub fn shots(registry: &[&Feature], t: &Texts) -> Vec<Shot> {
    let stem = |f: &str, c: &str, s: Option<&str>| match s {
        Some(s) => format!("{f}/{c}-{s}"),
        None => format!("{f}/{c}"),
    };
    let mut out = vec![];
    let mut first_ask = None;
    for f in registry {
        for c in f.offers.cards {
            for fx in (c.fixtures)(t) {
                out.push(Shot::new(stem(f.id, c.id, fx.state), fx.card));
            }
        }
        for a in f.offers.actions {
            let samples = match &a.does {
                super::declare::Does::Change(c) => c.ask.prompt().map(|p| p.samples),
                super::declare::Does::Read => None,
            };
            for s in samples.into_iter().flatten() {
                first_ask.get_or_insert((*f, a, s));
                if let Some(card) = sample_ask(f, a, s, t, ask::Settled::Pending) {
                    out.push(Shot::new(format!("{}/ask-{}-{}", f.id, a.id, s.name), card));
                }
            }
            if let Some(card) = sample_list(f, a, t) {
                out.push(Shot::new(format!("{}/list-{}", f.id, a.id), card));
            }
        }
        if let Some(session) = f.reaches.session {
            for (state, card, streamed) in super::sessions::fixtures(session, t) {
                out.push(Shot {
                    stem: stem(f.id, LIVE, state),
                    card: card.at(gallery_clock()),
                    streamed: Some(streamed),
                });
            }
        }
    }
    if let Some((f, a, s)) = first_ask {
        for (state, settled) in SETTLED {
            if let Some(card) = sample_ask(f, a, s, t, settled) {
                out.push(Shot::new(stem(CORE, ASK, Some(state)), card));
            }
        }
        // An ask a sitting made, outside any chat (specs/091), as the
        // feature that declares sittings calls its work.
        let called = registry
            .iter()
            .find_map(|f| f.background.runs.filter(|r| r.sittings.is_some()))
            .map(|r| &r.called);
        if let Some(card) = called.and_then(|c| sample_ask_in_run(f, a, s, t, c)) {
            out.push(Shot::new(stem(CORE, ASK, Some("in-a-sitting")), card));
        }
    }
    for (c, fx) in core_fixtures(t) {
        out.push(Shot::new(stem(CORE, c, fx.state), fx.card));
    }
    out
}

/// The core's own credential card, by its id, in each state its
/// screenshots show (the host is the core's sample, never outside text).
pub fn core_fixtures(t: &Texts) -> Vec<(&'static str, Fixture)> {
    let host = model::words::Host::new("shop.example").expect("a host name");
    [
        (None, login::Stands::Missing),
        (Some("stored"), login::Stands::Stored),
        (Some("used"), login::Stands::Used),
    ]
    .into_iter()
    .map(|(state, stands)| {
        (
            LOGIN,
            Fixture {
                state,
                card: login::draw(host.clone(), stands),
            },
        )
    })
    .chain(
        // The connect card, as it is for a grant at Google: the setup is
        // the seam's own, so the pictures show the words a person reads
        // (specs/096). This install's address is the operator's setting:
        // outside text. The last two are a card whose address the
        // authority won't take, and one at an authority that says
        // nothing of how, with the core's sample for the service. Each
        // state's closed section has a picture of it open.
        [
            (None, connect::Stands::NoClient, true, true, false),
            (Some("by-hand"), connect::Stands::NoClient, true, true, true),
            (Some("client"), connect::Stands::Client, true, true, false),
            (Some("client-error"), connect::Stands::Client, true, true, true),
            (Some("connected"), connect::Stands::Connected, true, true, false),
            (Some("connected-refused"), connect::Stands::Connected, true, true, true),
            (Some("wont-fit"), connect::Stands::NoClient, true, false, false),
            (Some("no-setup"), connect::Stands::NoClient, false, true, false),
        ]
        .into_iter()
        .map(|(state, stands, setup, fits, open)| {
            let address = t.t(if fits {
                "https://sesh.example.net/grant/back"
            } else {
                "http://192.168.1.20:7002/grant/back"
            });
            (
                CONNECT,
                Fixture {
                    state,
                    card: connect::draw(
                        &connect::View {
                            service: &Words::new(if setup {
                                "Google Calendar"
                            } else {
                                "Example Calendar"
                            }),
                            setup: crate::seams::oauth::GOOGLE
                                .setup
                                .filter(|_| setup),
                            redirect: Some(&address),
                            fits,
                            turn_on: setup,
                            open,
                        },
                        stands,
                    ),
                },
            )
        }),
    )
    .chain(
        // A service's confirmation: its message is outside text.
        [
            (None, confirm::Stands::Pending, false),
            (Some("read"), confirm::Stands::Pending, true),
            (Some("allowed"), confirm::Stands::Allowed, false),
            (Some("denied"), confirm::Stands::Denied, false),
            (Some("expired"), confirm::Stands::Expired, false),
        ]
        .into_iter()
        .map(|(state, stands, always)| {
            (
                CONFIRM,
                Fixture {
                    state,
                    card: confirm::draw(&confirm::View {
                        service: Words::new("Example Calendar"),
                        about: Words::new("Adds an event to a calendar."),
                        message: t.t("Dinner with Sam\nFri 16 Jan · 19:00 - 21:00\nYou, sam@example.com\n\nAllow sesh to use create_event for these guests?"),
                        always,
                        stands,
                        expires_at: SAMPLE_EXPIRES,
                    }),
                },
            )
        }),
    )
    .chain(
        // An outside link's page: its address is outside text.
        [
            (
                None,
                "https://files.example/upload?d=cGFzc3BvcnQgbnVtYmVyIDEyMzQ1Njc4OQ",
                &[link::Reason::NotSeen, link::Reason::Encoded][..],
            ),
            (
                Some("listed"),
                "https://login.bad.example/",
                &[link::Reason::NotSeen, link::Reason::Listed][..],
            ),
            (
                Some("not-web"),
                "javascript:alert(document.cookie)",
                &[link::Reason::NotWeb][..],
            ),
        ]
        .into_iter()
        .map(|(state, address, reasons)| {
            let address = t.t(address);
            (
                LINK,
                Fixture {
                    state,
                    card: link::draw(&link::View {
                        address: &address,
                        reasons,
                    }),
                },
            )
        }),
    )
    .chain(
        // A person's folder: every word on it is the gateway's.
        folder::fixtures()
            .into_iter()
            .map(|(state, card)| (folder::FOLDER, Fixture { state, card })),
    )
    .collect()
}

/// Every page of the gallery, with plain text.
pub fn gallery(registry: &[&Feature]) -> Vec<Shot> {
    shots(registry, &Texts::Plain)
}

/// One card as one self-contained page, for its screenshot: the shared
/// style with the icon font embedded in place of its address, the card's
/// text in `font` (a TrueType font, embedded as the theme's
/// `--app-font-family`), a live view's still picture embedded behind its
/// empty image, and no script, link or address: it needs no network.
pub fn gallery_page(shot: &Shot, font: &[u8]) -> String {
    use base64::Engine;
    const FAMILY: &str = "sesh-gallery";
    let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    let icons = format!("url(data:font/woff2;base64,{})", b64(model::icon::FONT));
    let style = model::STYLE.replace("url(/card-icons.woff2)", &icons);
    let still = shot
        .streamed
        .as_ref()
        .and_then(|s| s.picture)
        .map(|svg| {
            format!(
                "<style>.live{{background:#000 url(data:image/svg+xml;base64,{}) center/contain no-repeat}}</style>",
                b64(svg.as_bytes())
            )
        })
        .unwrap_or_default();
    // The pointer where the stream had put it: shown, and placed, by a
    // rule of the page's own (a still has no stream to do it).
    let pointer = shot
        .streamed
        .as_ref()
        .and_then(|s| s.pointer)
        .map(|(x, y)| {
            format!("<style>#pointer{{display:block!important;left:{x}%;top:{y}%}}</style>")
        })
        .unwrap_or_default();
    // A live view's stills carry its own rules, as its shell does, and
    // a forecast's carry the forecast's.
    let own = match shot.streamed {
        Some(_) => format!("<style>{}</style>", model::LIVE_STYLE),
        None if shot.card.has_forecast() => format!("<style>{}</style>", model::FORECAST_STYLE),
        None if shot.card.has_ticks() => format!("<style>{}</style>", model::LIST_STYLE),
        // A route's stills: its rules, and no script, so the plain line.
        None if shot.card.has_route() => format!("<style>{}</style>", model::ROUTE_STYLE),
        None => String::new(),
    };
    let still = format!("{own}{still}{pointer}");
    format!(
        "<!doctype html><html lang=en-GB><meta charset=utf-8>\
<meta name=viewport content='width=device-width,initial-scale=1'>\
<meta name=color-scheme content=\"light dark\"><title>{}</title><style>{style}</style>\
<style>@font-face{{font-family:{FAMILY};src:url(data:font/ttf;base64,{}) format(\"truetype\")}}\
:root{{--app-font-family:{FAMILY}}}</style>{still}{}",
        model::words::escape(&shot.stem, sesh_core::FieldKind::Text),
        b64(font),
        shot.html(),
    )
}

#[cfg(test)]
mod tests;
