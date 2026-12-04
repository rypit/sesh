//! A kernel on a fresh database, for the kernel and conformance tests: two
//! people (`ana`, `ben`), their agents, an approval channel that records
//! what it is given, and a clock the test sets.
//!
//! - `a1` is ana's, granted every feature, shown as "Robin".
//! - `a2` is ana's, granted nothing.
//! - `b1` is ben's, granted every feature.

use super::{TestDb, with_schemas};
use crate::core::audit::Audit;
use crate::core::cx::RunId;
use crate::core::declare::Feature;
use crate::core::directory::Fixed;
use crate::core::kernel::{AskChannel, AskNote, Authorised, ChannelDown, Clock, Kernel, Settings};
use crate::core::tables;
use futures_util::future::BoxFuture;
use sesh_core::{Agent, AgentsFile, User, UsersFile, token_hash};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub(crate) const ADMIN: &str = "test-admin-token";
pub(crate) const START: i64 = 1_800_000_000;

/// The approval channel: keeps each ask's id and secret; can be down.
#[derive(Default)]
pub(crate) struct Recorder {
    asks: Mutex<Vec<(String, String)>>,
    pub down: AtomicBool,
}

impl Recorder {
    /// Every ask it was given: (id, secret).
    pub fn all(&self) -> Vec<(String, String)> {
        self.asks.lock().unwrap().clone()
    }

    /// The last ask's id and secret.
    pub fn last(&self) -> (String, String) {
        self.all().last().cloned().expect("an ask was made")
    }

    /// The secret of ask `id`.
    pub fn secret(&self, id: &str) -> String {
        self.all()
            .into_iter()
            .find(|(i, _)| i == id)
            .map(|(_, s)| s)
            .expect("that ask was made")
    }
}

impl AskChannel for Recorder {
    fn ask<'a>(&'a self, note: &'a AskNote) -> BoxFuture<'a, Result<(), ChannelDown>> {
        Box::pin(async move {
            if self.down.load(Ordering::SeqCst) {
                return Err(ChannelDown);
            }
            self.asks
                .lock()
                .unwrap()
                .push((note.id.clone(), note.secret.expose().to_string()));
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
}

fn agent(name: &str, owner: &str, features: &[&str]) -> Agent {
    Agent {
        name: name.into(),
        token_sha256: token_hash(&format!("tok-{name}")),
        connectors: features.iter().map(|s| s.to_string()).collect(),
        runtime: None,
        owner: owner.into(),
        display_name: (name == "a1").then(|| "Robin".to_string()),
        persona: None,
    }
}

fn user(name: &str) -> User {
    User {
        name: name.into(),
        topic: format!("topic-{name}"),
        email: None,
        webui_id: None,
        home: None,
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
    tune(&mut settings);
    let kernel = Arc::new(Kernel::new(
        db.pool.clone(),
        Audit::new(db.audit.clone()),
        dir.clone(),
        registry,
        channel.clone(),
        settings,
        clock.clone(),
    ));
    World {
        db,
        kernel,
        dir,
        channel,
        clock,
    }
}

impl World {
    /// Agent `name` (`a1`, `a2`, `b1`), in `run`.
    pub fn agent(&self, name: &str, run: i64) -> Authorised {
        self.kernel
            .agent(&format!("tok-{name}"), RunId(run))
            .expect("a known agent")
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
