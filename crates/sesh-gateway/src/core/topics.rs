//! A chat's name is its topic (specs/108 US8, ADR 0104 d12 to d14). The
//! owner, 2026-12-22: "We use openwebuis chat names. If a user renames
//! the chat, the directory we maintain is also renamed to match.
//! Directory names are lower case slug versions of the chat title".
//!
//! At the start of each turn of a stored chat the relay asks here which
//! topic the chat is in. The chat's name is asked of Open WebUI with the
//! person's own key ([`ChatNames`], answered by `core/seams/webui.rs`),
//! made into a slug ([`paths::slug`]) and kept as `chat_topics (owner,
//! chat, slug)`. When the slug changes, the chat moves, and its folder
//! `topics/<slug>/` is renamed with it while no other chat has the old
//! name (`folders::rename_topic`, research R14).
//!
//! The name is a model's or a person's words: only its slug is kept, and
//! nothing here stores, shows, logs or follows it (constitution VI).
//! Nothing here fails a turn: when Open WebUI can't be asked, the chat
//! keeps the topic it had.

use super::cx::Owner;
use super::data;
use super::folders::{self, paths};
use super::kernel::Kernel;
use futures_util::future::BoxFuture;
use std::time::Duration;

/// What Open WebUI says of one stored chat of the person's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    /// The chat's name: what Open WebUI or the person called it.
    pub title: String,
    /// Whether the chat holds a reply yet. Open WebUI names a chat after
    /// its first one; before, its name is a placeholder.
    pub replied: bool,
}

/// Why a chat's name wasn't read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    /// No such chat of this person's: gone, or someone else's.
    Gone,
    /// Open WebUI didn't answer, or refused the person's key.
    Unreadable,
}

/// The chat app's names for a person's stored chats.
pub trait ChatNames: Send + Sync {
    /// `chat`'s name, asked as `owner` with their own key.
    fn named<'a>(
        &'a self,
        owner: &'a str,
        chat: &'a str,
    ) -> BoxFuture<'a, Result<Named, NameError>>;
}

/// No chat app: no chat has a name.
pub struct NoNames;

impl ChatNames for NoNames {
    fn named<'a>(&'a self, _: &'a str, _: &'a str) -> BoxFuture<'a, Result<Named, NameError>> {
        Box::pin(async { Err(NameError::Unreadable) })
    }
}

/// How long a turn's start waits for a chat's name.
const NAME_WAIT: Duration = Duration::from_secs(3);
/// The name Open WebUI gives a chat before it has made one.
const UNNAMED: &str = "New Chat";
/// The most other chats of a name asked about at a rename; with more,
/// the name counts as still had.
const HOLDERS_ASKED: usize = 5;

/// The topic a chat's name makes: none before Open WebUI has named it.
pub fn slug_of(n: &Named) -> Option<String> {
    let t = n.title.trim();
    if !n.replied || t.is_empty() || t == UNNAMED {
        return None;
    }
    Some(paths::slug(t))
}

/// A stored chat's id, as the relay and the table hold one.
fn chat_ok(chat: &str) -> bool {
    !chat.is_empty()
        && chat.len() <= 64
        && chat.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

impl Kernel {
    async fn chat_named(&self, owner: &Owner, chat: &str) -> Result<Named, NameError> {
        tokio::time::timeout(NAME_WAIT, self.seams.names.named(owner.as_str(), chat))
            .await
            .unwrap_or(Err(NameError::Unreadable))
    }

    async fn kept_topic(&self, owner: &Owner, chat: &str) -> Result<Option<String>, data::Error> {
        let chat = chat.to_string();
        self.in_tx(owner, |rows| {
            Box::pin(async move {
                let r = rows
                    .query_opt("SELECT slug FROM chat_topics WHERE chat = $1", &[&chat])
                    .await?;
                r.map(|r| data::col(&r, "slug")).transpose()
            })
        })
        .await
    }

    /// Keeps `chat` under `slug` (`None`: under nothing).
    async fn keep_topic(
        &self,
        owner: &Owner,
        chat: &str,
        slug: Option<&str>,
    ) -> Result<(), data::Error> {
        let (chat, slug, now) = (chat.to_string(), slug.map(String::from), self.now());
        let o = owner.as_str().to_string();
        self.in_tx(owner, |rows| {
            Box::pin(async move {
                match slug {
                    Some(s) => {
                        rows.execute(
                            "INSERT INTO chat_topics (owner, chat, slug, at) VALUES ($1, $2, $3, $4) \
                             ON CONFLICT (owner, chat) DO UPDATE SET slug = $3, at = $4",
                            &[&o, &chat, &s, &now],
                        )
                        .await?
                    }
                    None => {
                        rows.execute("DELETE FROM chat_topics WHERE chat = $1", &[&chat])
                            .await?
                    }
                };
                Ok(())
            })
        })
        .await
    }

    /// Whether another chat than `chat` still has the name that makes
    /// `slug`, asked of Open WebUI now. A chat that is gone, or whose
    /// name makes another slug, is no longer kept under it: it takes its
    /// topic afresh at its own next turn.
    async fn name_still_had(&self, owner: &Owner, chat: &str, slug: &str) -> bool {
        let (c, s) = (chat.to_string(), slug.to_string());
        let others: Vec<String> = match self
            .in_tx(owner, |rows| {
                Box::pin(async move {
                    let rows = rows
                        .query(
                            "SELECT chat FROM chat_topics WHERE slug = $1 AND chat <> $2 \
                             ORDER BY at DESC, chat LIMIT $3",
                            &[&s, &c, &(HOLDERS_ASKED as i64 + 1)],
                        )
                        .await?;
                    rows.iter().map(|r| data::col(r, "chat")).collect()
                })
            })
            .await
        {
            Ok(o) => o,
            Err(_) => return true,
        };
        if others.len() > HOLDERS_ASKED {
            return true;
        }
        for other in &others {
            match self.chat_named(owner, other).await {
                Err(NameError::Gone) => {}
                Ok(n) if slug_of(&n).is_some_and(|x| x != slug) => {}
                _ => return true,
            }
            if self.keep_topic(owner, other, None).await.is_err() {
                return true;
            }
        }
        false
    }

    /// The topic `owner`'s stored chat is in, set from its name as Open
    /// WebUI has it now (specs/108 FR-071, FR-076). A chat not yet
    /// named, or whose name can't be read, keeps what it had; one that
    /// isn't the person's has none.
    pub async fn topic_of_chat(&self, owner: &Owner, chat: &str) -> Option<String> {
        if !chat_ok(chat) {
            return None;
        }
        let kept = self.kept_topic(owner, chat).await.ok()?;
        let want = match self.chat_named(owner, chat).await {
            Ok(n) => match slug_of(&n) {
                Some(s) => s,
                None => return kept,
            },
            Err(NameError::Gone) => {
                if kept.is_some() {
                    let _ = self.keep_topic(owner, chat, None).await;
                }
                return None;
            }
            Err(NameError::Unreadable) => return kept,
        };
        match kept {
            Some(k) if k == want => return Some(want),
            Some(old) => {
                // Renamed. Its folder goes with it while it alone has it.
                if !self.name_still_had(owner, chat, &old).await
                    && let Err(e) = folders::rename_topic(self, owner, &old, &want).await
                {
                    // Nothing moved (the disk refused): the chat stays
                    // where its files are, and the next turn tries again.
                    let _ = e;
                    tracing::warn!("a topic's folder was not renamed; its chat stays in it");
                    return Some(old);
                }
            }
            None => {}
        }
        match self.keep_topic(owner, chat, Some(&want)).await {
            Ok(()) => Some(want),
            Err(_) => None,
        }
    }
}

#[cfg(test)]
mod tests;
