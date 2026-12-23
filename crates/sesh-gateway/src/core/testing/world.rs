//! A kernel on a fresh database, for the kernel and conformance tests: two
//! people (`ana`, `ben`), their agents, a notification channel that
//! records what it is given (the approval channel sends through it), and
//! a clock the test sets.
//!
//! - `a1` is ana's, granted every feature, shown as "Robin".
//! - `a2` is ana's, granted nothing.
//! - `b1` is ben's, granted every feature.
//!
//! Each agent has a runtime; each person's Open WebUI account is
//! `webui-<name>`.
//!
//! Each agent has chat runs in progress numbered 1 to 9 ([`World::agent`]
//! names one): `a1`'s are runs 1 to 9, `a2`'s 101 to 109, `b1`'s 201 to
//! 209. Runs the core starts are numbered from 1000.

use super::{TestDb, with_schemas};
use crate::core::audit::Audit;
use crate::core::cx::RunId;
use crate::core::declare::Feature;
use crate::core::directory::Fixed;
use crate::core::effects::{Notification, Notifier, NotifyAsks, NotifyDown};
use crate::core::kernel::{Authorised, Clock, Kernel, Seams, Settings};
use crate::core::seams::model::Channel;
use crate::core::tables;
use crate::core::testing::fakes::{FakeRouter, FakeStore};
use futures_util::future::BoxFuture;
use sesh_core::{Agent, AgentsFile, User, UsersFile, token_hash};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub(crate) const ADMIN: &str = "test-admin-token";
pub(crate) const START: i64 = 1_800_000_000;
/// Where every outside service declared at one address is in a world
/// until its test says otherwise: a closed port on loopback.
pub(crate) const CLOSED: &str = "http://127.0.0.1:9";

/// The notification channel (ntfy, faked): keeps every notification;
/// can be down. The approval channel sends each ask through it.
#[derive(Default)]
pub(crate) struct Recorder {
    sent: Mutex<Vec<Notification>>,
    pub down: AtomicBool,
    /// While set, a notification is kept and then held until [`go`] is
    /// told: a channel that is slow to answer.
    ///
    /// [`go`]: Recorder::go
    pub slow: AtomicBool,
    pub go: tokio::sync::Notify,
}

impl Recorder {
    /// The id of every ask it was given.
    pub fn all(&self) -> Vec<String> {
        self.sent()
            .into_iter()
            .filter_map(|n| match n {
                Notification::Ask { ask, .. } => Some(ask),
                _ => None,
            })
            .collect()
    }

    /// Every notification sent, in order.
    pub fn sent(&self) -> Vec<Notification> {
        self.sent.lock().unwrap().clone()
    }

    /// The last ask's id.
    pub fn last(&self) -> String {
        self.all().last().cloned().expect("an ask was made")
    }

    /// Whose ask `id` is: the one person whose signed-in chat may answer
    /// it (threat model F6).
    pub fn owner(&self, id: &str) -> crate::core::cx::Owner {
        self.sent()
            .into_iter()
            .find_map(|n| match n {
                Notification::Ask { owner, ask, .. } if ask == id => Some(owner),
                _ => None,
            })
            .expect("that ask was made")
    }
}

impl Notifier for Recorder {
    fn send<'a>(&'a self, n: &'a Notification) -> BoxFuture<'a, Result<(), NotifyDown>> {
        Box::pin(async move {
            if self.down.load(Ordering::SeqCst) {
                return Err(NotifyDown);
            }
            self.sent.lock().unwrap().push(n.clone());
            if self.slow.load(Ordering::SeqCst) {
                self.go.notified().await;
            }
            Ok(())
        })
    }
}

pub(crate) struct World {
    pub db: TestDb,
    pub kernel: Arc<Kernel>,
    pub dir: Arc<Fixed>,
    pub channel: Arc<Recorder>,
    pub clock: Clock,
    /// The secret store, faked.
    pub store: Arc<FakeStore>,
    /// The model router, faked: it serves the aliases the world was
    /// given, with the gateway's key.
    pub router: Arc<FakeRouter>,
    /// Open WebUI, faked: each person's chats and files, reached through
    /// the core's real seam with their own key (`ck-ana`, `ck-ben`).
    pub webui: crate::core::seams::webui::fake::St,
    /// The converter, faked (specs/106).
    pub converter: Arc<super::fakes::FakeConverter>,
    /// The folder standing for the gateway's volume (ADR 0102).
    pub files_dir: std::path::PathBuf,
}

/// The id of agent `name`'s chat run `n`.
pub(crate) fn chat_run(name: &str, n: i64) -> i64 {
    match short(name) {
        "a2" => 100 + n,
        "b1" => 200 + n,
        _ => n,
    }
}

/// Agent `a1`'s id. An agent's id is a UUID and every agent column is a
/// Postgres `uuid` (ADR 0073), so each of the world's agents has one,
/// ending in its short name; tests name an agent by that short name.
pub(crate) const A1: &str = "00000000-0000-4000-8000-0000000000a1";
/// Agent `a2`'s id.
pub(crate) const A2: &str = "00000000-0000-4000-8000-0000000000a2";
/// Agent `b1`'s id.
pub(crate) const B1: &str = "00000000-0000-4000-8000-0000000000b1";

/// The id of the world's agent `name` (`a1`, `a2`, `b1`).
pub(crate) fn id(name: &str) -> &'static str {
    match name {
        "a1" => A1,
        "a2" => A2,
        "b1" => B1,
        _ => panic!("no agent {name} in the world"),
    }
}

/// The short name of the world's agent `name`, given its short name or
/// its id.
fn short(name: &str) -> &str {
    match name {
        A1 => "a1",
        A2 => "a2",
        B1 => "b1",
        _ => name,
    }
}

/// The token of the world's agent `name`, given its short name or its id.
pub(crate) fn token(name: &str) -> String {
    format!("tok-{}", short(name))
}

/// Agent `name`: a1 is called Robin, the others `sesh`, so ana's two
/// agents and ben's share a name across owners only.
fn agent(name: &str, owner: &str, features: &[&str]) -> Agent {
    Agent {
        id: id(name).into(),
        name: if name == "a1" { "Robin" } else { "sesh" }.into(),
        token_sha256: token_hash(&format!("tok-{name}")),
        features: features.iter().map(|s| s.to_string()).collect(),
        runtime: Some("agents-sdk".into()),
        scripts: false,
        owner: owner.into(),
        persona: None,
    }
}

fn user(name: &str) -> User {
    User {
        name: name.into(),
        topic: format!("topic-{name}"),
        email: None,
        webui_id: Some(format!("webui-{name}")),
        language: None,
        units: None,
        dates: None,
    }
}

/// A kernel serving `registry` on a fresh database with the core's schema
/// and each feature's. `hold` and the ask limits come from `tune`.
pub(crate) async fn world(
    registry: &'static [&'static Feature],
    tune: impl FnOnce(&mut Settings),
) -> World {
    world_serving(registry, tune, &[]).await
}

/// As [`world`], with a model router that serves `aliases`.
pub(crate) async fn world_serving(
    registry: &'static [&'static Feature],
    tune: impl FnOnce(&mut Settings),
    aliases: &[&str],
) -> World {
    let mut schemas = vec![&tables::SCHEMA];
    schemas.extend(registry.iter().map(|f| &f.schema));
    let db = with_schemas(&schemas).await;
    let all: Vec<&str> = registry.iter().map(|f| f.id).collect();
    let dir = Arc::new(Fixed::new(
        AgentsFile {
            agents: vec![
                agent("a1", "ana", &all),
                agent("a2", "ana", &[]),
                agent("b1", "ben", &all),
            ],
        },
        UsersFile {
            users: vec![user("ana"), user("ben")],
        },
    ));
    let channel = Arc::new(Recorder::default());
    let clock = Clock::at(START);
    let mut settings = Settings {
        hold: std::time::Duration::ZERO,
        admin_token: Some(ADMIN.into()),
        ..Settings::default()
    };
    // No test reaches a service's declared address (the real one): each
    // is a closed port until the test puts its fake there.
    for o in registry.iter().flat_map(|f| f.outside) {
        if matches!(o.hosts, crate::core::declare::Hosts::At(_)) {
            settings.outside.insert(o.component.into(), CLOSED.into());
        }
    }
    // Nor an authority a grant is at.
    for (_, g) in registry.iter().filter_map(|f| f.grant()) {
        settings
            .outside
            .insert(g.authority.component.into(), CLOSED.into());
    }
    tune(&mut settings);
    let store = Arc::new(FakeStore::default());
    let (url, router) = FakeRouter::start().await;
    let webui = crate::core::seams::webui::fake::St::default();
    {
        let mut s = webui.lock().unwrap();
        s.keys.insert("ck-ana".into(), "ana".into());
        s.keys.insert("ck-ben".into(), "ben".into());
    }
    let webui_base = crate::core::seams::webui::fake::serve(webui.clone()).await;
    let converter = Arc::new(super::fakes::FakeConverter::default());
    let files_dir = std::env::temp_dir().join(format!(
        "sesh-files-{}",
        sesh_core::util::random_hex(8).expect("random")
    ));
    let model = Channel::new(
        &sesh_core::ChannelSettings {
            router_url: url,
            aliases: aliases.iter().map(|a| a.to_string()).collect(),
            ..Default::default()
        },
        Some("sk-gateway".into()),
    );
    let webui_client = Arc::new(crate::core::seams::webui::Webui::new(
        &webui_base,
        Arc::new(crate::core::seams::keys::Keys::fixed(
            &[],
            &[("ana", "ck-ana"), ("ben", "ck-ben")],
        )),
    ));
    let kernel = Arc::new(
        Kernel::new(
            db.pool.clone(),
            Audit::new(db.audit.clone()),
            dir.clone(),
            registry,
            Arc::new(NotifyAsks::new(channel.clone())),
            channel.clone(),
            settings,
            clock.clone(),
        )
        .with_seams(Seams {
            secrets: store.clone(),
            model: Arc::new(model),
            shelf: webui_client.clone(),
            converter: converter.clone(),
            blobs: Arc::new(crate::core::blobs::Blobs::at(&files_dir)),
            folders: Arc::new(crate::core::folders::Folders::at(&files_dir)),
            names: webui_client,
        }),
    );
    // Each agent's chat runs, in progress.
    db.admin(&format!(
        "INSERT INTO runs (id, owner, agent, started_by, source_kind, source, chat, state, \
           queued_at, started_at) OVERRIDING SYSTEM VALUE \
         SELECT base + n, owner, agent, 'chat', 'chat', 'chat-' || short || '-' || n, \
           'chat-' || short || '-' || n, 'running', {START}, {START} \
         FROM (VALUES (0, 'ana', 'a1', '{A1}'::uuid), (100, 'ana', 'a2', '{A2}'::uuid), \
           (200, 'ben', 'b1', '{B1}'::uuid)) AS a(base, owner, short, agent), \
           generate_series(1, 9) AS n;
         SELECT setval(pg_get_serial_sequence('runs', 'id'), 999);"
    ))
    .await;
    World {
        db,
        kernel,
        dir,
        channel,
        clock,
        store,
        router,
        webui,
        converter,
        files_dir,
    }
}

impl World {
    /// The bytes kept for file `id`, read from its owner's folder's
    /// `files/` as the admin sees the entry's owner (specs/106).
    pub async fn kept_bytes(&self, id: &str) -> Option<Vec<u8>> {
        let owner: String = self
            .db
            .admin_rows(&format!("SELECT owner FROM files WHERE id = '{id}'"))
            .await
            .first()?
            .get("owner");
        std::fs::read(
            self.files_dir
                .join(crate::core::blobs::owner_folder(&owner))
                .join(crate::core::blobs::FILES)
                .join(id),
        )
        .ok()
    }

    /// Writes `text` at `path` in `owner`'s folder, or removes the file
    /// for `None`, behind sesh's back: a commit no action made, so no
    /// record, version or index entry follows it (specs/108).
    pub fn behind(&self, owner: &str, path: &str, text: Option<&str>) {
        let vol = self.kernel.seams.folders.volume(owner).expect("a folder");
        let repo = crate::core::folders::git::Repo::open(&vol).expect("a repository");
        let tip = repo.tip().expect("a tip");
        repo.commit(
            tip.as_deref(),
            &[(path.to_string(), text.map(|t| t.as_bytes().to_vec()))],
            "behind sesh's back",
            0,
        )
        .expect("a commit");
    }

    /// The commit that wrote `path`'s current version in `owner`'s
    /// folder: two files of one change name the same one.
    pub fn commit_of(&self, owner: &str, path: &str) -> Option<String> {
        let vol = self.kernel.seams.folders.volume(owner).ok()?;
        let repo = crate::core::folders::git::Repo::open(&vol).ok()?;
        repo.versions(path).ok()?.first().map(|v| v.commit.clone())
    }

    /// `path`'s text in `owner`'s folder, as its repository holds it now.
    pub fn in_folder(&self, owner: &str, path: &str) -> Option<String> {
        let vol = self.kernel.seams.folders.volume(owner).ok()?;
        let repo = crate::core::folders::git::Repo::open(&vol).ok()?;
        repo.read(path)
            .ok()?
            .map(|(t, _)| String::from_utf8_lossy(&t).into_owned())
    }

    /// Agent `name` (`a1`, `a2`, `b1`, or its id), in its chat run `n`
    /// (1 to 9).
    pub fn agent(&self, name: &str, n: i64) -> Authorised {
        self.kernel
            .agent(&format!("tok-{}", short(name)), RunId(chat_run(name, n)))
            .expect("a known agent")
    }

    /// Agent `name` in run `run`, which the core started.
    pub fn agent_in(&self, name: &str, run: RunId) -> Authorised {
        self.kernel
            .agent(&format!("tok-{}", short(name)), run)
            .expect("a known agent")
    }

    /// Agent `name` as the agents file has it.
    pub fn dir_agent(&self, name: &str) -> sesh_core::Agent {
        use crate::core::directory::Directory;
        self.dir.agent(id(short(name))).expect("a known agent")
    }

    /// The operator, for `owner`.
    pub async fn operator(&self, owner: &str) -> Authorised {
        self.kernel
            .operator(ADMIN, owner)
            .await
            .expect("the admin token")
    }

    /// The person `owner`, as a card would make them.
    pub fn person(&self, owner: &str) -> Authorised {
        Kernel::person(
            crate::core::cx::Owner(owner.into()),
            crate::core::cx::Grant("test-grant".into()),
        )
    }
}

/// A card opened through a grant, as a feature's tests drive it: the
/// person's side of the card routes, without the routes' HTTP.
#[derive(Clone, Debug)]
pub(crate) struct TestCard {
    pub feature: String,
    pub card: String,
    grant: String,
    secret: String,
}

/// What pressing a card's button came to.
#[derive(Debug)]
pub(crate) enum Pressed {
    /// The words for the person.
    Said(String),
    /// Another card in this one's place.
    Opened(TestCard),
    /// A window of the gateway's own to open, by its path.
    Left(String),
}

impl TestCard {
    pub(crate) fn of(link: &crate::core::cards::CardLink) -> Option<TestCard> {
        let mut parts = link.path.strip_prefix("/c/")?.split('/');
        Some(TestCard {
            feature: parts.next()?.to_string(),
            card: parts.next()?.to_string(),
            grant: parts.next()?.to_string(),
            secret: link.secret.clone(),
        })
    }
}

impl World {
    /// The provider's id the newest done record of `feature.action`
    /// kept (specs/105 FR-005), if any.
    pub async fn made(&self, feature: &str, action: &str) -> Option<String> {
        self.db
            .admin_rows(&format!(
                "SELECT made FROM operations WHERE feature = '{feature}' \
                 AND action = '{action}' AND state = 'done' ORDER BY id DESC LIMIT 1"
            ))
            .await
            .first()
            .and_then(|r| r.get(0))
    }

    /// `owner`'s card `feature/card`, about `about`, put up for `agent`:
    /// a grant issued as the core issues one for a delivered card.
    pub async fn card(
        &self,
        owner: &str,
        feature: &str,
        card: &str,
        about: Option<&str>,
        agent: Option<&str>,
    ) -> TestCard {
        let lifetime = self
            .kernel
            .card_decl(feature, card)
            .map(|(_, c)| c.lifetime.0)
            .unwrap_or(600);
        let link = self
            .kernel
            .grant_card(
                &crate::core::cx::Owner(owner.into()),
                feature,
                card,
                about,
                agent.map(|a| crate::core::cx::AgentId(a.into())).as_ref(),
                lifetime,
                false,
            )
            .await
            .expect("a grant");
        TestCard::of(&link).expect("a card's address")
    }

    /// The card a run's delivery puts up, as the relay would address it.
    pub async fn delivered(
        &self,
        owner: &str,
        agent: &str,
        d: &crate::core::effects::Delivery,
    ) -> Option<TestCard> {
        let link = self
            .kernel
            .card_address(
                &crate::core::cx::Owner(owner.into()),
                Some(&crate::core::cx::AgentId(agent.into())),
                d,
            )
            .await?;
        TestCard::of(&link)
    }

    /// The card drawn now, as its `/state` would answer: its markup.
    pub async fn draw(&self, c: &TestCard) -> Result<String, crate::core::kernel::Refused> {
        let o = self
            .kernel
            .open_card(&c.feature, &c.card, &c.grant, &c.secret)
            .await?;
        let card = self.kernel.draw_card(&o).await?;
        Ok(crate::core::cards::model::render::card(&card))
    }

    /// The card's grant, checked, as its routes open it.
    pub(in crate::core) async fn opened(
        &self,
        c: &TestCard,
    ) -> Result<crate::core::cards::Opened, crate::core::kernel::Refused> {
        self.kernel
            .open_card(&c.feature, &c.card, &c.grant, &c.secret)
            .await
    }

    /// Presses `verb` on the card, sending `sent` as its `/act` would; an
    /// ask's answer is then sent from the owner's chat, as the person
    /// confirming it there would.
    pub async fn press(
        &self,
        c: &TestCard,
        verb: &str,
        sent: serde_json::Value,
    ) -> Result<Pressed, crate::core::kernel::Refused> {
        let o = self
            .kernel
            .open_card(&c.feature, &c.card, &c.grant, &c.secret)
            .await?;
        Ok(match self.kernel.act_on_card(&o, verb, &sent).await? {
            crate::core::cards::Acted::Said(m) => Pressed::Said(m),
            crate::core::cards::Acted::Open(link) => {
                Pressed::Opened(TestCard::of(&link).expect("a card's address"))
            }
            crate::core::cards::Acted::Leave(path) => Pressed::Left(path),
            // An outside link the person chose to open (specs/090).
            crate::core::cards::Acted::Out(address) => Pressed::Left(address),
            // A live view's larger window, by its own grant.
            crate::core::cards::Acted::Control(link) => {
                Pressed::Left(format!("{}/control", link.path))
            }
            // An ask's answer: the person confirms the words in Open WebUI,
            // which sends them in their signed-in chat (threat model F6).
            crate::core::cards::Acted::Chat(words) => {
                let said = self
                    .kernel
                    .answer_in_chat(&o.owner, &words)
                    .await
                    .expect("an answer's words")?;
                match said.card {
                    Some(link) => Pressed::Opened(TestCard::of(&link).expect("a card's address")),
                    None => Pressed::Said(said.said.to_string()),
                }
            }
        })
    }

    /// The same card with a wrong secret: what anyone without the grant has.
    pub fn forged(&self, c: &TestCard) -> TestCard {
        TestCard {
            secret: "not-the-secret".into(),
            ..c.clone()
        }
    }
}
