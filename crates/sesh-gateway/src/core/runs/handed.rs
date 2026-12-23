//! A test stack's hand-over of turns (specs/093 FR-057; specs/114): the
//! eval's harness plays the agent's runtime in a run nobody watches, as
//! it plays it in a chat.
//!
//! [`Handed`] stands in front of the runtimes' seam. It passes every
//! turn on untouched but two kinds:
//!
//! - the background runs of an agent a harness named
//!   ([`Handed::attach`]): each waits here until the harness takes it
//!   ([`Handed::take`]), makes the agent's calls itself, and gives the
//!   reply ([`Handed::end`]);
//! - a chat's turn the test stack's chat route began and said to expect
//!   ([`Handed::expect`]): it waits here the same way, taken by its run
//!   ([`Handed::take_run`]).
//!
//! The reply the harness gives is heard as any runtime's is, so it goes
//! through the turn's check and its ending. A turn nobody answers is
//! cut short by its caller's own time limit, like any turn.
//!
//! Only a test stack's gateway builds one (`Settings::test_stack`), and
//! only its admin routes reach it (`core/commands.rs`).

use super::turn::RunRequest;
use crate::core::seams::runtime::{Failed, Heard, Runtime};
use futures_util::future::BoxFuture;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use tokio::sync::{Notify, oneshot};

pub struct Handed {
    inner: Arc<dyn Runtime>,
    /// The agents a harness plays.
    agents: Mutex<HashSet<String>>,
    /// The chats' runs whose turn waits here, whoever their agent.
    expected: Mutex<HashSet<i64>>,
    /// Turns waiting to be taken, oldest first.
    waiting: Mutex<VecDeque<(RunRequest, oneshot::Sender<String>)>>,
    /// Turns taken, by run, until their reply comes.
    taken: Mutex<HashMap<i64, oneshot::Sender<String>>>,
    came: Notify,
}

impl Handed {
    pub fn new(inner: Arc<dyn Runtime>) -> Handed {
        Handed {
            inner,
            agents: Mutex::default(),
            expected: Mutex::default(),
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

    /// The turn of the chat's run `run` waits here when it is asked.
    pub fn expect(&self, run: i64) {
        self.expected.lock().unwrap().insert(run);
    }

    fn take_where(&self, which: impl Fn(&RunRequest) -> bool) -> Option<RunRequest> {
        let mut waiting = self.waiting.lock().unwrap();
        waiting.retain(|(_, reply)| !reply.is_closed());
        let at = waiting.iter().position(|(r, _)| which(r))?;
        let (req, reply) = waiting.remove(at)?;
        self.taken.lock().unwrap().insert(req.run.0, reply);
        Some(req)
    }

    /// The oldest background run of `agent` that still waits, now the
    /// caller's to answer. A run its scheduler gave up on is dropped.
    pub fn take(&self, agent: &str) -> Option<RunRequest> {
        self.take_where(|r| r.chat.is_none() && r.agent.0 == agent)
    }

    /// The turn of the chat's run `run`, if it waits, now the caller's
    /// to answer.
    pub fn take_run(&self, run: i64) -> Option<RunRequest> {
        self.take_where(|r| r.chat.is_some() && r.run.0 == run)
    }

    /// Gives a taken turn its reply; false if it isn't one, or its
    /// caller gave up on it.
    pub fn end(&self, run: i64, text: String) -> bool {
        let reply = self.taken.lock().unwrap().remove(&run);
        reply.is_some_and(|r| r.send(text).is_ok())
    }

    /// Resolves when a turn has come to wait since the last look.
    pub async fn came(&self) {
        self.came.notified().await;
    }
}

impl Runtime for Handed {
    fn turn<'a>(&'a self, req: &'a RunRequest) -> BoxFuture<'a, Result<Heard, Failed>> {
        let held = match req.chat {
            Some(_) => self.expected.lock().unwrap().remove(&req.run.0),
            None => self.attached(&req.agent.0),
        };
        if !held {
            return self.inner.turn(req);
        }
        let (tx, rx) = oneshot::channel();
        self.waiting.lock().unwrap().push_back((req.clone(), tx));
        self.came.notify_one();
        // The harness's reply is heard as a runtime's is: one chunk
        // that carries its finish, then the end.
        Box::pin(async move {
            rx.await
                .map(|text| Heard::said(&text))
                .map_err(|_| Failed::Unreachable)
        })
    }
}
