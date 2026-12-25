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
use crate::cx::{AgentId, Owner, RunId};
use crate::data::{self, AgentRef, Scope};
use crate::effects::{Delivery, Notification};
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
    /// The cards among them, as addresses with a grant issued for each
    /// (the secret in the fragment): Open WebUI shows them in frames
    /// under the message. Never in `text`.
    pub embeds: Vec<String>,
    /// The files handed over in the run, as the chat app's own file items
    /// (`Kernel::attachments`): shown as files under the message.
    pub files: Vec<Value>,
    /// The title a new chat gets: the agent's display name.
    pub title: String,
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

struct Note {
    id: i64,
    owner: Owner,
    agent: AgentId,
    feature: String,
    chat: Option<String>,
    text: String,
    card: Option<String>,
    notify: bool,
}

struct Waiting {
    run: RunId,
    /// The feature that started it: its source's words mark the post.
    feature: Option<String>,
    owner: Owner,
    agent: AgentId,
    chat: Option<String>,
    text: String,
    effects: Vec<Delivery>,
    /// Its notification rings through quiet hours (`Posting::PostRinging`).
    rings: bool,
}

impl Scheduler {
    /// Posts every result that waits, oldest first; a person whose chat
    /// can't be reached keeps theirs, in order, for the next pass. How
    /// many were posted.
    pub async fn post_pending(&self) -> usize {
        // One at a time: each waiting result is read and posted once,
        // however many runs end together.
        let _one = self.posting.lock().await;
        let Ok(waiting) = self.waiting().await else {
            return 0;
        };
        let mut blocked: HashSet<String> = HashSet::new();
        let mut posted = 0;
        for w in waiting {
            if blocked.contains(w.owner.as_str()) {
                continue;
            }
            let k = &self.kernel;
            let mut embeds = vec![];
            for d in &w.effects {
                if let Some(link) = k.card_address(&w.owner, Some(&w.agent), d).await
                    && !k.settings.cards_base.is_empty()
                {
                    embeds.push(link.address(&k.settings.cards_base));
                }
            }
            let title = k
                .directory
                .agent(&w.agent.0)
                .map(|a| a.name.clone())
                .unwrap_or_else(|| "sesh".into());
            let files = k.attachments(&w.owner, w.run).await;
            let main = self.main_chat(&w.owner, &w.agent).await;
            let mut post = Post {
                owner: w.owner.clone(),
                agent: w.agent.clone(),
                chat: w.chat.clone().or(main.clone()),
                text: w.text,
                effects: w.effects,
                embeds,
                files,
                title,
            };
            let mut r = self.chats.post(&post).await;
            // A chat that is gone or not the owner's gives way to the main
            // chat, and a main chat that is gone is made again.
            if r == Err(PostFailed::Gone) && w.chat.is_some() && main.is_some() {
                post.chat = main.clone();
                r = self.chats.post(&post).await;
            }
            if r == Err(PostFailed::Gone) && post.chat.is_some() {
                post.chat = None;
                r = self.chats.post(&post).await;
            }
            let Ok(to) = r else {
                blocked.insert(w.owner.0.clone());
                continue;
            };
            if post.chat.is_none() {
                self.set_main_chat(&w.owner, &w.agent, &to.chat).await;
            }
            let now = self.kernel.now();
            let (run, chat) = (w.run, to.chat.clone());
            let mark = digest(&post.text);
            let called = self.called(w.feature.as_deref());
            let who = w.owner.0.clone();
            let marked = self
                .kernel
                .in_tx(&w.owner, |rows| {
                    Box::pin(async move {
                        rows.execute(
                            "UPDATE runs SET posted_at = $2, posted_chat = $3, result = NULL, \
                             effects = '[]'::jsonb WHERE id = $1 AND posted_at IS NULL",
                            &[&run.0, &now, &chat],
                        )
                        .await?;
                        mark_posted(&rows, &who, &mark, Some(run), &called, now).await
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
                    rings: w.rings,
                })
                .await;
        }
        posted + self.post_notes(&mut blocked).await
    }

    /// Posts the features' notes that wait (`Cx::tell`), oldest first,
    /// after the results: the same chats, the same order kept for a person
    /// whose chat can't be reached. How many were posted.
    async fn post_notes(&self, blocked: &mut HashSet<String>) -> usize {
        let Ok(notes) = self.notes().await else {
            return 0;
        };
        let k = &self.kernel;
        let mut posted = 0;
        for n in notes {
            if blocked.contains(n.owner.as_str()) {
                continue;
            }
            let effects: Vec<Delivery> = n
                .card
                .iter()
                .map(|key| Delivery {
                    kind: crate::effects::DeliveryKind::Show,
                    feature: n.feature.clone(),
                    key: key.clone(),
                })
                .collect();
            let mut embeds = vec![];
            for d in &effects {
                if let Some(link) = k.card_address(&n.owner, Some(&n.agent), d).await
                    && !k.settings.cards_base.is_empty()
                {
                    embeds.push(link.address(&k.settings.cards_base));
                }
            }
            let title = k
                .directory
                .agent(&n.agent.0)
                .map(|a| a.name.clone())
                .unwrap_or_else(|| "sesh".into());
            let main = self.main_chat(&n.owner, &n.agent).await;
            let mut post = Post {
                owner: n.owner.clone(),
                agent: n.agent.clone(),
                chat: n.chat.clone().or(main.clone()),
                text: n.text,
                effects,
                embeds,
                files: vec![],
                title,
            };
            let mut r = self.chats.post(&post).await;
            if r == Err(PostFailed::Gone) && n.chat.is_some() && main.is_some() {
                post.chat = main.clone();
                r = self.chats.post(&post).await;
            }
            if r == Err(PostFailed::Gone) && post.chat.is_some() {
                post.chat = None;
                r = self.chats.post(&post).await;
            }
            let Ok(to) = r else {
                blocked.insert(n.owner.0.clone());
                continue;
            };
            if post.chat.is_none() {
                self.set_main_chat(&n.owner, &n.agent, &to.chat).await;
            }
            let (id, now) = (n.id, k.now());
            let mark = digest(&post.text);
            let called = self.called(Some(&n.feature));
            let who = n.owner.0.clone();
            let marked = k
                .in_tx(&n.owner, |rows| {
                    Box::pin(async move {
                        rows.execute(
                            "UPDATE notes SET posted_at = $2, text = NULL \
                             WHERE id = $1 AND posted_at IS NULL",
                            &[&id, &now],
                        )
                        .await?;
                        mark_posted(&rows, &who, &mark, None, &called, now).await
                    })
                })
                .await;
            if marked.is_err() {
                continue;
            }
            posted += 1;
            if n.notify {
                let _ = k
                    .notifier
                    .send(&Notification::Noted {
                        owner: n.owner,
                        agent: n.agent,
                        chat: to.chat,
                    })
                    .await;
            }
        }
        posted
    }

    /// The words a post of `feature`'s is kept under in a past chat: what
    /// its runs are called ("Your schedule"), or "sesh".
    fn called(&self, feature: Option<&str>) -> String {
        feature
            .and_then(|id| self.kernel.registry.iter().find(|f| f.id == id))
            .and_then(|f| f.background.runs)
            .map(|r| r.called.text().to_string())
            .unwrap_or_else(|| "sesh".into())
    }

    /// Every note waiting to be posted, oldest first: the core's read
    /// across owners.
    async fn notes(&self) -> Result<Vec<Note>, data::Error> {
        let mut conn = self.kernel.pool.sweep().await?;
        let tx = conn.begin(Scope::all_owners()).await?;
        let rows = tx
            .rows()
            .query(
                "SELECT id, owner, agent, feature, chat, text, card, notify FROM notes \
                 WHERE posted_at IS NULL ORDER BY id",
                &[],
            )
            .await?;
        rows.iter()
            .map(|r| {
                Ok(Note {
                    id: data::col(r, "id")?,
                    owner: Owner(data::col(r, "owner")?),
                    agent: data::col(r, "agent")?,
                    feature: data::col(r, "feature")?,
                    chat: data::col(r, "chat")?,
                    text: data::col::<Option<String>>(r, "text")?.unwrap_or_default(),
                    card: data::col(r, "card")?,
                    notify: data::col(r, "notify")?,
                })
            })
            .collect()
    }

    /// `owner`'s main chat with `agent`, if one was made.
    async fn main_chat(&self, owner: &Owner, agent: &AgentId) -> Option<String> {
        let a = agent.0.clone();
        self.kernel
            .in_tx(owner, |rows| {
                Box::pin(async move {
                    rows.query_opt(
                        "SELECT chat FROM main_chats WHERE agent = $1",
                        &[&AgentRef(&a)],
                    )
                    .await
                })
            })
            .await
            .ok()
            .flatten()
            .map(|r| r.get::<_, String>("chat"))
    }

    /// Remembers `chat` as `owner`'s main chat with `agent`.
    async fn set_main_chat(&self, owner: &Owner, agent: &AgentId, chat: &str) {
        let (o, a, c) = (owner.0.clone(), agent.0.clone(), chat.to_string());
        let _ = self
            .kernel
            .in_tx(owner, |rows| {
                Box::pin(async move {
                    rows.execute(
                        "INSERT INTO main_chats (owner, agent, chat) VALUES ($1, $2, $3) \
                         ON CONFLICT (owner, agent) DO UPDATE SET chat = EXCLUDED.chat",
                        &[&o, &AgentRef(&a), &c],
                    )
                    .await
                })
            })
            .await;
    }

    /// Every result waiting to be posted, oldest first: the core's read
    /// across owners.
    async fn waiting(&self) -> Result<Vec<Waiting>, data::Error> {
        let mut conn = self.kernel.pool.sweep().await?;
        let tx = conn.begin(Scope::all_owners()).await?;
        let rows = tx
            .rows()
            .query(
                "SELECT id, owner, agent, feature, chat, result, effects::text AS effects, rings FROM runs \
                 WHERE state = 'ended' AND post AND posted_at IS NULL ORDER BY id",
                &[],
            )
            .await?;
        rows.iter()
            .map(|r| {
                let effects: String = data::col(r, "effects")?;
                Ok(Waiting {
                    run: RunId(data::col(r, "id")?),
                    feature: data::col(r, "feature")?,
                    owner: Owner(data::col(r, "owner")?),
                    agent: data::col(r, "agent")?,
                    chat: data::col(r, "chat")?,
                    text: data::col::<Option<String>>(r, "result")?.unwrap_or_default(),
                    effects: Delivery::list(&serde_json::from_str(&effects).unwrap_or(Value::Null)),
                    rings: data::col(r, "rings")?,
                })
            })
            .collect()
    }
}

/// The digest a post is known by in `posted` (specs/122): the SHA-256 of
/// its text, as hex. The text itself is never kept.
pub fn digest(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.trim().as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Writes down that the core posted a text with `digest` for `run`.
async fn mark_posted(
    rows: &data::Rows<'_>,
    owner: &str,
    digest: &str,
    run: Option<RunId>,
    called: &str,
    at: i64,
) -> Result<u64, data::Error> {
    let called: String = called.chars().take(80).collect();
    rows.execute(
        "INSERT INTO posted (owner, digest, run, called, at) VALUES ($1, $2, $3, $4, $5)",
        &[&owner, &digest, &run.map(|r| r.0), &called, &at],
    )
    .await
}

/// Of the texts `digests`, those the core posted for `owner`, with the
/// words each is kept under (specs/122 contracts/said.md).
pub(crate) async fn posted_of(
    rows: &data::Rows<'_>,
    digests: &[String],
) -> Result<std::collections::HashMap<String, String>, data::Error> {
    if digests.is_empty() {
        return Ok(Default::default());
    }
    let found = rows
        .query(
            "SELECT digest, called FROM posted WHERE digest = ANY($1)",
            &[&digests],
        )
        .await?;
    found
        .iter()
        .map(|r| Ok((data::col(r, "digest")?, data::col(r, "called")?)))
        .collect()
}
