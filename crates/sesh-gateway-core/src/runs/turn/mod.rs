//! A turn (specs/114, ADR 0109): one request to an agent, from what the
//! gateway tells it first to the end of its run. A chat, a background
//! run and the test stack's chat each go through this module and no
//! other way:
//!
//! - [`Turns::begin`] makes what the runtime is sent: who is talking,
//!   the time, the features' context and the notices, taken once
//!   ([`RunRequest`], the only writer of a runtime's request);
//! - [`Turn::ask`] asks the agent's runtime through its seam;
//! - [`Turn::next`] gives the reply as pieces, each reduced by the
//!   seam's allowlist and each address in it judged ([`linked`]); a
//!   reply that is kept is read to its end by [`Turn::text`], through
//!   the same check;
//! - [`Turn::close`] runs the after-turn steps and audits what the
//!   reply lost, once, however the turn went;
//! - [`Turn::end`] ends a chat's run from its record.
//!
//! What stays with its caller: the relay's are Open WebUI's (who is
//! signed in, an ask's answer, the cards under a reply, files), the
//! scheduler's a background run's (its time limit, making way for a
//! chat, a job's list, which end its record means).

mod linked;
pub mod request;
pub mod said;

pub use request::{Chat, RunRequest};

use super::{End, Run};
use crate::audit::{Entry, Outcome as Logged, Who};
use crate::declare::Words;
use crate::kernel::Kernel;
use crate::runs::scheduler::Runtime;
use crate::seams::runtime::reply::{self, Event, Kind};
use crate::seams::runtime::{Cut, Failed, Heard, RUN_TEXT_MAX};
use linked::Linked;
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

/// What the audit says of content dropped from a runtime's reply.
pub const DROPPED: &str = "dropped runtime content";
/// What the audit says of a reply that was cut for its length.
pub const TOO_LONG: &str = "the runtime's reply was too long; cut";

/// Where turns are made: the kernel and the runtimes' seam.
pub struct Turns {
    kernel: Arc<Kernel>,
    runtime: Arc<dyn Runtime>,
}

/// What a turn carries beyond the gateway's opening lines.
pub enum Asked {
    /// A chat's: the chat app's request, cleaned by its caller (no tool
    /// fields, no files, no cards or their answers), the headers passed
    /// on to the runtime, and whether files or images were taken out.
    Chat {
        body: Value,
        passed: reqwest::header::HeaderMap,
        attached: bool,
        /// What was taken out of each message (a card's feature, a file's
        /// name), in the order of `body`'s messages (`said::marks`).
        marks: Vec<Vec<crate::declare::Mark>>,
    },
    /// A background run's: its fixed words, the stored request, what
    /// was done so far, and the tools named for it, if any.
    Background {
        words: Words,
        request: String,
        so_far: String,
        tools: Option<Vec<String>>,
    },
}

/// The run's agent, or its owner, is no longer in the files: nothing
/// was taken and no runtime was asked.
#[derive(Debug, PartialEq, Eq)]
pub struct Gone;

/// One piece of a turn's reply, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    /// A chunk of the reply: reduced, every address in it judged.
    Said(Value),
    /// A comment of the runtime's (a keep-alive).
    Quiet(String),
    /// The reply's text is over and the after-turn steps have run: what
    /// rides on the reply (its cards, its files) can be read now.
    Turned,
    /// The runtime's end marker.
    Done,
}

impl Turns {
    pub fn new(kernel: Arc<Kernel>, runtime: Arc<dyn Runtime>) -> Turns {
        Turns { kernel, runtime }
    }

    /// Begins a turn of `run`, which is in progress: takes the agent's
    /// notices (told once), runs the before-turn hooks, and for a chat
    /// notes the addresses the person wrote as read. The owner and the
    /// agent are the run's.
    pub async fn begin(&self, run: &Run, asked: Asked) -> Result<Turn, Gone> {
        let k = &self.kernel;
        let (Some(agent), Some(user)) = (
            k.directory.agent(&run.agent.0),
            k.directory.user(run.owner.as_str()),
        ) else {
            return Err(Gone);
        };
        use sesh_core::identity::Kind as Who;
        let (kind, message, attached) = match &asked {
            Asked::Chat { body, attached, .. } => {
                // The addresses the person wrote pass (specs/090 FR-003).
                for said in request::person(body) {
                    k.reads.note(run.id.0, &said);
                }
                (Who::Chat, request::latest(body), *attached)
            }
            // The line its feature declares for its runs; the core's
            // own for a run no feature started (a chat's follow-up).
            Asked::Background { .. } => (
                Who::Away(
                    k.runs_of(run)
                        .map_or(sesh_core::identity::AWAY, |(_, r)| r.turn),
                ),
                String::new(),
                false,
            ),
        };
        // What came of the agent's earlier asks, and the core's other
        // news since it last heard: taken here and marked told, so this
        // request is where the agent hears (specs/111).
        let notices = k.notices(&run.owner, &run.agent).await;
        let context = k
            .before_turn(&run.owner, run.id, &message, attached)
            .await
            .unwrap_or_default();
        let mut request = RunRequest {
            run: run.id,
            owner: run.owner.clone(),
            agent: run.agent.clone(),
            identity: sesh_core::identity::block(&agent, &user, kind),
            // The time apart from the block, so the block reads the
            // same all day (specs/104 FR-007).
            now: sesh_core::identity::now(k.now().max(0) as u64, k.settings.zone.as_deref()),
            words: Words::new(""),
            request: String::new(),
            so_far: String::new(),
            notices,
            context,
            tools: None,
            chat: None,
        };
        let mut marks = vec![];
        let chat = match asked {
            Asked::Chat {
                body,
                passed,
                marks: m,
                ..
            } => {
                marks = m;
                request.chat = Some(Chat { body, passed });
                true
            }
            Asked::Background {
                words,
                request: stored,
                so_far,
                tools,
            } => {
                request.words = words;
                request.request = stored;
                request.so_far = so_far;
                request.tools = tools;
                false
            }
        };
        Ok(Turn {
            kernel: k.clone(),
            runtime: self.runtime.clone(),
            linked: Linked::new(k.clone(), run),
            feature: run.feature.clone(),
            request,
            chat,
            heard: None,
            asked: false,
            refused: None,
            streamed: false,
            failed: false,
            cut: false,
            dropped: BTreeMap::new(),
            ready: VecDeque::new(),
            turning: false,
            marked: false,
            over: false,
            closed: false,
            ended: false,
            marks,
            reply: String::new(),
        })
    }
}

/// One turn in progress. It goes only forwards: begun, asked, over,
/// closed, ended.
pub struct Turn {
    kernel: Arc<Kernel>,
    runtime: Arc<dyn Runtime>,
    request: RunRequest,
    /// The feature whose source made the run due; none for a chat.
    feature: Option<String>,
    /// A chat's turn: ended failed if it is dropped before its end.
    chat: bool,
    linked: Linked,
    heard: Option<Heard>,
    asked: bool,
    /// Why the runtime gave no reply, kept for a second `ask`.
    refused: Option<Failed>,
    streamed: bool,
    failed: bool,
    /// The reply was cut for its length.
    cut: bool,
    /// What the reply lost, by kind's name.
    dropped: BTreeMap<String, u64>,
    ready: VecDeque<Piece>,
    /// The reply's text is over; the turn's end is still to be said.
    turning: bool,
    /// The runtime sent its end marker.
    marked: bool,
    over: bool,
    closed: bool,
    ended: bool,
    /// What was taken out of each of a chat's messages (`said::marks`).
    marks: Vec<Vec<crate::declare::Mark>>,
    /// The reply as the person saw it, after the link check: what was
    /// said in a chat's turn ends with it (`said::messages`).
    reply: String,
}

impl Turn {
    /// What the runtime is sent.
    pub fn request(&self) -> &RunRequest {
        &self.request
    }

    /// Asks the runtime. Once asked, says the same again without
    /// asking. A failure marks the turn failed; its caller still ends
    /// it.
    pub async fn ask(&mut self) -> Result<(), Failed> {
        if self.asked || self.closed {
            return match (&self.refused, &self.heard) {
                (Some(f), _) => Err(f.clone()),
                (None, None) if !self.asked => Err(Failed::Cut),
                _ => Ok(()),
            };
        }
        self.asked = true;
        match self.runtime.turn(&self.request).await {
            Ok(heard) => {
                self.streamed = heard.streamed;
                self.heard = Some(heard);
                Ok(())
            }
            Err(f) => {
                self.failed = true;
                self.refused = Some(f.clone());
                Err(f)
            }
        }
    }

    /// Whether the runtime answered with a stream; false for a whole
    /// reply, and before it was asked.
    pub fn streamed(&self) -> bool {
        self.streamed
    }

    /// Whether the ask failed, or the reply broke or was cut.
    pub fn failed(&self) -> bool {
        self.failed
    }

    fn lost(&mut self, kind: &Kind) {
        *self.dropped.entry(kind.name()).or_default() += 1;
    }

    fn cut_by(&mut self, cut: Cut) {
        self.failed = true;
        self.cut |= cut == Cut::TooLong;
    }

    /// The reply's text is over: what the check still held goes first,
    /// then the turn's end.
    async fn wind_up(&mut self) {
        self.over = true;
        self.heard = None;
        if let Some(held) = self.linked.flush().await {
            self.heard_said(&held);
            self.ready.push_back(Piece::Said(held));
        }
        self.turning = true;
    }

    /// The reply's next piece: its chunks as they come; when its text
    /// is over (its marker, its end, a break, a cut), what was held,
    /// then [`Piece::Turned`] (the turn is closed by then), then
    /// [`Piece::Done`] if the runtime sent its marker. Nothing after
    /// the marker is read. Asks the runtime if nothing has. Not cancel
    /// safe: a caller that stops listening closes or ends the turn.
    pub async fn next(&mut self) -> Option<Piece> {
        loop {
            if let Some(p) = self.ready.pop_front() {
                return Some(p);
            }
            if self.turning {
                self.turning = false;
                self.close().await;
                if self.marked {
                    self.ready.push_back(Piece::Done);
                }
                return Some(Piece::Turned);
            }
            if self.over {
                return None;
            }
            if !self.asked {
                let _ = self.ask().await;
            }
            let Some(heard) = self.heard.as_mut() else {
                self.wind_up().await;
                continue;
            };
            match heard.next().await {
                Some(Ok(Event::Chunk(v))) => {
                    let v = self.linked.chunk(v).await;
                    self.heard_said(&v);
                    self.ready.push_back(Piece::Said(v));
                }
                Some(Ok(Event::Comment(c))) => self.ready.push_back(Piece::Quiet(c)),
                Some(Ok(Event::Dropped(kind))) => self.lost(&kind),
                Some(Ok(Event::Done)) => {
                    self.marked = true;
                    self.wind_up().await;
                }
                Some(Err(cut)) => {
                    self.cut_by(cut);
                    self.wind_up().await;
                }
                None => self.wind_up().await,
            }
        }
    }

    /// The whole reply, for a caller that keeps it: asks, reads to the
    /// end and gives the answer (choice 0's `content`), every address
    /// in it judged by the one check, as a text's end. The model's
    /// thinking is dropped before the check. `Err` if the ask failed,
    /// the reply broke or was cut, or the answer passed
    /// [`RUN_TEXT_MAX`]; the turn is then failed. Its caller may drop
    /// it part way (a time limit, making way), and closes the turn
    /// either way.
    pub async fn text(&mut self) -> Result<String, Failed> {
        self.ask().await?;
        let mut said = String::new();
        while let Some(heard) = self.heard.as_mut() {
            match heard.next().await {
                Some(Ok(Event::Chunk(v))) => {
                    said.push_str(reply::answer(&v).unwrap_or(""));
                    if said.len() > RUN_TEXT_MAX {
                        self.cut_by(Cut::TooLong);
                        break;
                    }
                }
                Some(Ok(Event::Dropped(kind))) => self.lost(&kind),
                Some(Ok(Event::Comment(_))) => {}
                Some(Ok(Event::Done)) | None => break,
                Some(Err(cut)) => {
                    self.cut_by(cut);
                    break;
                }
            }
        }
        self.over = true;
        self.heard = None;
        if self.failed {
            return Err(Failed::Cut);
        }
        // Nobody watched it come, so nothing went before its end: the
        // whole answer is checked as one piece that carries its finish.
        let whole = json!({"choices": [{"index": 0, "delta": {"content": said},
            "finish_reason": "stop"}]});
        let checked = self.linked.chunk(whole).await;
        let answer = reply::answer(&checked).unwrap_or("").to_string();
        self.reply = answer.clone();
        Ok(answer)
    }

    /// Keeps a checked piece's text of a chat's reply, within what is
    /// kept of a message.
    fn heard_said(&mut self, piece: &Value) {
        if !self.chat || self.reply.len() > said::TEXT_MAX {
            return;
        }
        self.reply.push_str(reply::answer(piece).unwrap_or(""));
    }

    /// What was said in a chat's turn that ended with a reply: the chat's
    /// messages and the reply, as the person saw them; none for a
    /// background run or a turn that failed or said nothing.
    fn said(&self) -> Option<Vec<crate::declare::SaidMessage>> {
        if !self.chat || self.failed || self.reply.trim().is_empty() {
            return None;
        }
        let body = &self.request.chat.as_ref()?.body;
        Some(said::messages(body, &self.marks, &self.reply))
    }

    /// Closes the turn, once: the runtime is read no further (its
    /// request is dropped), the after-turn steps run whether or not it
    /// answered, and what the reply lost is audited without content.
    pub async fn close(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        self.over = true;
        self.heard = None;
        let (owner, run) = (self.request.owner.clone(), self.request.run);
        let said = self.said();
        // After the turn, before its run ends: the features' hooks.
        self.kernel.after_turn(&owner, run, said).await;
        let mut rows: Vec<Entry> = std::mem::take(&mut self.dropped)
            .into_iter()
            .map(|(kind, n)| self.row(DROPPED, json!({"kind": kind, "count": n})))
            .collect();
        if self.cut {
            rows.push(self.row(TOO_LONG, json!({})));
        }
        for e in rows {
            // A row nothing waits on: a loss is counted and said.
            self.kernel.audit.note(&e).await;
        }
    }

    /// One content-free audit row of the turn's.
    fn row(&self, reason: &str, args: Value) -> Entry {
        let mut e = Entry::new(Who::Core, Logged::Refused);
        e.agent = Some(self.request.agent.0.clone());
        e.owner = Some(self.request.owner.0.clone());
        e.run = Some(self.request.run.0);
        e.feature = Some(self.feature.clone().unwrap_or_else(|| "chat".into()));
        e.action = Some("reply".into());
        e.reason = Some(reason.to_string());
        e.args = args;
        e
    }

    /// Ends a chat's turn and its run: closed, then failed if the turn
    /// failed, waiting if one of its asks is unanswered, else finished.
    /// A background run's turn is closed by its scheduler, which ends
    /// the run.
    pub async fn end(mut self) -> End {
        self.close().await;
        let (owner, run) = (self.request.owner.clone(), self.request.run);
        let end = self.kernel.end_chat(&owner, run, self.failed).await;
        self.ended = end.is_ok();
        end.unwrap_or(End::Failed)
    }
}

impl Drop for Turn {
    /// A chat's turn dropped before its end never leaves its run in
    /// progress: the run is ended, failed.
    fn drop(&mut self) {
        if self.ended || !self.chat {
            return;
        }
        let (k, owner, run) = (
            self.kernel.clone(),
            self.request.owner.clone(),
            self.request.run,
        );
        if let Ok(h) = tokio::runtime::Handle::try_current() {
            h.spawn(async move {
                let _ = k.end_chat(&owner, run, true).await;
            });
        }
    }
}

#[cfg(test)]
mod tests;
