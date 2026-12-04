//! Posting a background run's result into its owner's chat (contract §6;
//! L-RUN-010, L-RUN-011, L-RUN-015): only the core posts, through the
//! seam to Open WebUI ([`Chats`]), with the run's deliveries attached.
//!
//! A result waits in its run's row until it is posted, then its text is
//! erased (the schema refuses a posted row that still holds one). Results
//! are posted oldest first; while a person's chat can't be reached their
//! results wait, in order, and nobody is notified meanwhile. A chat that
//! is gone, or that isn't the owner's, gives way to the owner's main chat
//! with the agent.

use super::scheduler::Scheduler;
use crate::core::cx::{AgentId, Owner, RunId};
use crate::core::data::{self, Scope};
use crate::core::effects::{Delivery, Notification};
use futures_util::future::BoxFuture;
use serde_json::Value;
use std::collections::HashSet;

/// One message the core posts.
#[derive(Clone, Debug)]
pub struct Post {
    pub owner: Owner,
    /// Whose chat: the message is the agent's.
    pub agent: AgentId,
    /// The chat to post in, if the run has one: used only if Open WebUI
    /// says it is the owner's. `None` is the owner's main chat with the
    /// agent, made and pinned if need be.
    pub chat: Option<String>,
    /// The core's status line, then the agent's reply.
    pub text: String,
    /// What rides on the message: the run's cards, files and asks.
    pub effects: Vec<Delivery>,
}

/// Where a post went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Posted {
    pub chat: String,
}

/// Why a post didn't go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostFailed {
    /// The chat was deleted, or is not the owner's.
    Gone,
    /// Open WebUI refused the person's key (they replaced it).
    KeyRefused,
    /// Open WebUI couldn't be reached.
    Down,
}

/// The seam to Open WebUI's chats, posting as the owner with their key.
pub trait Chats: Send + Sync {
    fn post<'a>(&'a self, post: &'a Post) -> BoxFuture<'a, Result<Posted, PostFailed>>;
}

struct Waiting {
    run: RunId,
    owner: Owner,
    agent: AgentId,
    chat: Option<String>,
    text: String,
    effects: Vec<Delivery>,
}

impl Scheduler {
    /// Posts every result that waits, oldest first; a person whose chat
    /// can't be reached keeps theirs, in order, for the next pass. How
    /// many were posted.
    pub async fn post_pending(&self) -> usize {
        let Ok(waiting) = self.waiting().await else {
            return 0;
        };
        let mut blocked: HashSet<String> = HashSet::new();
        let mut posted = 0;
        for w in waiting {
            if blocked.contains(w.owner.as_str()) {
                continue;
            }
            let mut post = Post {
                owner: w.owner.clone(),
                agent: w.agent.clone(),
                chat: w.chat.clone(),
                text: w.text,
                effects: w.effects,
            };
            let mut r = self.chats.post(&post).await;
            if r == Err(PostFailed::Gone) && post.chat.is_some() {
                post.chat = None;
                r = self.chats.post(&post).await;
            }
            let Ok(to) = r else {
                blocked.insert(w.owner.0.clone());
                continue;
            };
            let now = self.kernel.now();
            let (run, chat) = (w.run, to.chat.clone());
            let marked = self
                .kernel
                .in_tx(&w.owner, |rows| {
                    Box::pin(async move {
                        rows.execute(
                            "UPDATE runs SET posted_at = $2, posted_chat = $3, result = NULL, \
                             effects = '[]'::jsonb WHERE id = $1 AND posted_at IS NULL",
                            &[&run.0, &now, &chat],
                        )
                        .await
                    })
                })
                .await;
            if marked.is_err() {
                continue;
            }
            posted += 1;
            let _ = self
                .kernel
                .notifier
                .send(&Notification::Posted {
                    owner: w.owner,
                    agent: w.agent,
                    chat: to.chat,
                })
                .await;
        }
        posted
    }

    /// Every result waiting to be posted, oldest first: the core's read
    /// across owners.
    async fn waiting(&self) -> Result<Vec<Waiting>, data::Error> {
        let mut conn = self.kernel.pool.conn().await?;
        let tx = conn.begin(Scope::all_owners()).await?;
        let rows = tx
            .rows()
            .query(
                "SELECT id, owner, agent, chat, result, effects::text AS effects FROM runs \
                 WHERE state = 'ended' AND post AND posted_at IS NULL ORDER BY id",
                &[],
            )
            .await?;
        rows.iter()
            .map(|r| {
                let effects: String = data::col(r, "effects")?;
                Ok(Waiting {
                    run: RunId(data::col(r, "id")?),
                    owner: Owner(data::col(r, "owner")?),
                    agent: AgentId(data::col(r, "agent")?),
                    chat: data::col(r, "chat")?,
                    text: data::col::<Option<String>>(r, "result")?.unwrap_or_default(),
                    effects: Delivery::list(&serde_json::from_str(&effects).unwrap_or(Value::Null)),
                })
            })
            .collect()
    }
}
