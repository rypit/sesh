//! A test stack's hand-over of background runs (specs/093 FR-057): the
//! eval's harness plays the agent's runtime in a run nobody watches, as
//! it plays it in a chat.
//!
//! [`Handed`] stands in front of the runtimes' seam. Until a harness
//! names an agent ([`Handed::attach`]) it passes every run on untouched.
//! From then on that agent's background runs wait here: the harness
//! takes one ([`Handed::take`]), makes the agent's calls itself, and
//! gives the reply ([`Handed::end`]). A run nobody answers is cut short
//! by the scheduler's own time limit, like any run.
//!
//! Only a test stack's gateway builds one (`Settings::test_stack`), and
//! only its admin routes reach it (`core/commands.rs`).

use super::scheduler::{Reply, RunRequest, Runtime, RuntimeFailed};
use crate::core::seams::runtime::{Failed, Heard};
use futures_util::future::BoxFuture;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use tokio::sync::{Notify, oneshot};

pub struct Handed {
    inner: Arc<dyn Runtime>,
    /// The agents a harness plays.
    agents: Mutex<HashSet<String>>,
    /// Runs waiting to be taken, oldest first.
    waiting: Mutex<VecDeque<(RunRequest, oneshot::Sender<Reply>)>>,
    /// Runs taken, by id, until their reply comes.
    taken: Mutex<HashMap<i64, oneshot::Sender<Reply>>>,
    came: Notify,
}

impl Handed {
    pub fn new(inner: Arc<dyn Runtime>) -> Handed {
        Handed {
            inner,
            agents: Mutex::default(),
            waiting: Mutex::default(),
            taken: Mutex::default(),
            came: Notify::new(),
        }
    }

    /// From now on `agent`'s background runs wait here.
    pub fn attach(&self, agent: &str) {
        self.agents.lock().unwrap().insert(agent.to_string());
    }

    fn attached(&self, agent: &str) -> bool {
        self.agents.lock().unwrap().contains(agent)
    }

    /// The oldest run of `agent` that still waits, now the caller's to
    /// answer. A run its scheduler gave up on is dropped.
    pub fn take(&self, agent: &str) -> Option<RunRequest> {
        let mut waiting = self.waiting.lock().unwrap();
        waiting.retain(|(_, reply)| !reply.is_closed());
        let at = waiting.iter().position(|(r, _)| r.agent.0 == agent)?;
        let (req, reply) = waiting.remove(at)?;
        self.taken.lock().unwrap().insert(req.run.0, reply);
        Some(req)
    }

    /// Gives a taken run its reply; false if it isn't one, or its
    /// scheduler gave up on it.
    pub fn end(&self, run: i64, text: String) -> bool {
        let reply = self.taken.lock().unwrap().remove(&run);
        reply.is_some_and(|r| r.send(Reply { text }).is_ok())
    }

    /// Resolves when a run has come to wait since the last look.
    pub async fn came(&self) {
        self.came.notified().await;
    }
}

impl Runtime for Handed {
    fn run<'a>(&'a self, req: &'a RunRequest) -> BoxFuture<'a, Result<Reply, RuntimeFailed>> {
        if !self.attached(&req.agent.0) {
            return self.inner.run(req);
        }
        let (tx, rx) = oneshot::channel();
        self.waiting.lock().unwrap().push_back((req.clone(), tx));
        self.came.notify_one();
        Box::pin(async move { rx.await.map_err(|_| RuntimeFailed) })
    }

    fn turn<'a>(&'a self, req: &'a RunRequest) -> BoxFuture<'a, Result<Heard, Failed>> {
        Box::pin(async move {
            match self.run(req).await {
                Ok(reply) => Ok(Heard::said(&reply.text)),
                Err(RuntimeFailed) => Err(Failed::Unreachable),
            }
        })
    }
}
