//! The seam to Open WebUI as the owner (contracts/webui-chats.md; ADR
//! 0029; L-RUN-013, L-RUN-014, L-ISO-076, L-SEC-046, L-EGR-051): the only
//! module that knows Open WebUI's chat routes. The core posts a run's
//! result into a chat in the owner's own account, with that person's own
//! key, so Open WebUI itself refuses anything of another person's.
//!
//! - A stored chat is used only if Open WebUI, asked with the owner's key,
//!   says it is theirs; otherwise the post is `Gone` and the core gives way
//!   to the main chat. With no chat, a new one is made in the key's own
//!   account and pinned (pinning asked only when it isn't).
//! - A chat's history is a tree; a message is added after the newest one
//!   by sending it and its parent only. If the person wrote meanwhile,
//!   theirs is kept and ours follows it.
//! - The message carries the text in `content` and the cards as `embeds`
//!   (addresses with their secret in the fragment): never an address in
//!   the text.
//! - Every reply is read under a limit, and nothing Open WebUI returns is
//!   read but ids and `pinned`. A failure names no address, key or content.

use super::keys::Keys;
use crate::core::outside;
use crate::core::runs::post::{Chats, Post, PostFailed, Posted};
use futures_util::future::BoxFuture;
use serde_json::{Map, Value, json};
use std::sync::Arc;
use std::time::Duration;

/// What a call to Open WebUI came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Error {
    Gone,
    KeyRefused,
    Down,
}

impl From<Error> for PostFailed {
    fn from(e: Error) -> PostFailed {
        match e {
            Error::Gone => PostFailed::Gone,
            Error::KeyRefused => PostFailed::KeyRefused,
            Error::Down => PostFailed::Down,
        }
    }
}

/// A random id in the form Open WebUI gives its messages.
pub fn new_message_id() -> String {
    let h = sesh_core::util::random_hex(16).unwrap_or_else(|_| "0".repeat(32));
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

fn message(id: &str, parent: Option<&str>, p: &Post, at: i64) -> Value {
    let mut m = json!({
        "id": id,
        "parentId": parent,
        "childrenIds": [],
        "role": "assistant",
        "content": p.text,
        "model": p.agent.0,
        "modelName": p.agent.0,
        "timestamp": at,
        "done": true,
    });
    if !p.embeds.is_empty() {
        m["embeds"] = json!(p.embeds);
    }
    m
}

struct Tree {
    current: Option<String>,
    messages: Map<String, Value>,
}

impl Tree {
    fn children_of(&self, parent: Option<&str>) -> Vec<String> {
        self.messages
            .iter()
            .filter(|(_, m)| m.get("parentId").and_then(Value::as_str) == parent)
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// The newest message under `from`, following each last child.
    fn leaf(&self, from: &str) -> String {
        let mut at = from.to_string();
        for _ in 0..self.messages.len() {
            let next = self.messages.get(&at).and_then(|m| {
                m.get("childrenIds")
                    .and_then(Value::as_array)
                    .and_then(|c| c.last())
                    .and_then(Value::as_str)
            });
            match next {
                Some(n) if self.messages.contains_key(n) => at = n.to_string(),
                _ => break,
            }
        }
        at
    }
}

/// Open WebUI, as each person.
pub struct Webui {
    base: String,
    keys: Arc<Keys>,
    http: reqwest::Client,
    /// The most of one reply read: a chat comes back whole.
    reply_limit: usize,
}

impl Webui {
    pub fn new(base: &str, keys: Arc<Keys>) -> Webui {
        Webui {
            base: base.trim_end_matches('/').to_string(),
            keys,
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(20))
                .no_proxy()
                .build()
                .unwrap_or_default(),
            reply_limit: 8 << 20,
        }
    }

    /// The same, reading at most `bytes` of a reply.
    pub fn with_reply_limit(mut self, bytes: usize) -> Webui {
        self.reply_limit = bytes;
        self
    }

    async fn send(
        &self,
        key: &str,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<(u16, Value), Error> {
        if self.base.is_empty() || key.is_empty() {
            return Err(Error::Down);
        }
        let mut r = self
            .http
            .request(method, format!("{}{path}", self.base))
            .bearer_auth(key);
        if let Some(b) = body {
            r = r.json(&b);
        }
        let resp = r.send().await.map_err(|_| Error::Down)?;
        let status = resp.status().as_u16();
        // Over its limit: refused unparsed (L-EGR-051).
        let body = outside::read(resp, self.reply_limit)
            .await
            .map_err(|_| Error::Down)?;
        Ok((status, serde_json::from_slice(&body).unwrap_or(Value::Null)))
    }

    /// Whether Open WebUI takes `key`.
    async fn check_key(&self, key: &str) -> Result<(), Error> {
        let (s, _) = self
            .send(key, reqwest::Method::GET, "/api/v1/chats/pinned", None)
            .await?;
        match s {
            200..300 => Ok(()),
            401 | 403 => Err(Error::KeyRefused),
            _ => Err(Error::Down),
        }
    }

    /// A refusal on one chat: the key's, or the chat is gone.
    async fn refused(&self, key: &str) -> Error {
        match self.check_key(key).await {
            Ok(()) => Error::Gone,
            Err(e) => e,
        }
    }

    /// A stored chat of the key's person, or `Gone`.
    async fn read(&self, key: &str, chat: &str) -> Result<Tree, Error> {
        if !chat.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || chat.len() > 64 {
            return Err(Error::Gone);
        }
        let (s, v) = self
            .send(
                key,
                reqwest::Method::GET,
                &format!("/api/v1/chats/{chat}"),
                None,
            )
            .await?;
        match s {
            200..300 if v.get("id").and_then(Value::as_str) == Some(chat) => {}
            200..300 | 401 | 403 | 404 => return Err(self.refused(key).await),
            _ => return Err(Error::Down),
        }
        let h = &v["chat"]["history"];
        Ok(Tree {
            current: h["currentId"].as_str().map(str::to_string),
            messages: h["messages"].as_object().cloned().unwrap_or_default(),
        })
    }

    async fn update(&self, key: &str, chat: &str, history: Value) -> Result<(), Error> {
        let (s, _) = self
            .send(
                key,
                reqwest::Method::POST,
                &format!("/api/v1/chats/{chat}"),
                Some(json!({"chat": {"history": history}})),
            )
            .await?;
        match s {
            200..300 => Ok(()),
            401 | 403 | 404 => Err(self.refused(key).await),
            _ => Err(Error::Down),
        }
    }

    /// Makes a chat in the key's own account, opening with `first`.
    async fn create(&self, key: &str, first: &Post, at: i64) -> Result<String, Error> {
        let id = new_message_id();
        let mut messages = Map::new();
        messages.insert(id.clone(), message(&id, None, first, at));
        let body = json!({"chat": {
            "title": first.title,
            "models": [first.agent.0],
            "history": {"currentId": id, "messages": messages},
            "messages": [],
            "timestamp": at * 1000,
        }});
        let (s, v) = self
            .send(key, reqwest::Method::POST, "/api/v1/chats/new", Some(body))
            .await?;
        match (s, v["id"].as_str()) {
            (200..300, Some(chat)) => Ok(chat.to_string()),
            (401 | 403, _) => Err(Error::KeyRefused),
            _ => Err(Error::Down),
        }
    }

    /// Pins the chat if it isn't pinned (Open WebUI's pin is a toggle).
    async fn pin(&self, key: &str, chat: &str) -> Result<(), Error> {
        let (s, v) = self
            .send(
                key,
                reqwest::Method::GET,
                &format!("/api/v1/chats/{chat}/pinned"),
                None,
            )
            .await?;
        match s {
            200..300 => {}
            401 | 403 | 404 => return Err(self.refused(key).await),
            _ => return Err(Error::Down),
        }
        if v.as_bool() == Some(true) {
            return Ok(());
        }
        let (s, _) = self
            .send(
                key,
                reqwest::Method::POST,
                &format!("/api/v1/chats/{chat}/pin"),
                None,
            )
            .await?;
        match s {
            200..300 => Ok(()),
            401 | 403 | 404 => Err(self.refused(key).await),
            _ => Err(Error::Down),
        }
    }

    /// Adds `post` after the chat's newest message, sending only it and
    /// its parent; if the person wrote meanwhile, ours follows theirs.
    async fn add(&self, key: &str, chat: &str, post: &Post, at: i64) -> Result<(), Error> {
        let before = self.read(key, chat).await?;
        let id = new_message_id();
        let parent = before.current.clone();
        let mut patch = Map::new();
        patch.insert(id.clone(), message(&id, parent.as_deref(), post, at));
        if let Some(p) = parent.as_deref()
            && let Some(mut pm) = before.messages.get(p).cloned()
        {
            let mut kids: Vec<Value> = pm["childrenIds"].as_array().cloned().unwrap_or_default();
            kids.push(json!(id));
            pm["childrenIds"] = json!(kids);
            patch.insert(p.to_string(), pm);
        }
        self.update(key, chat, json!({"currentId": id, "messages": patch}))
            .await?;
        let after = self.read(key, chat).await?;
        let known = before.children_of(parent.as_deref());
        let raced: Vec<String> = after
            .children_of(parent.as_deref())
            .into_iter()
            .filter(|c| *c != id && !known.contains(c))
            .collect();
        let Some(theirs) = raced.last() else {
            return Ok(());
        };
        // The parent's children as the person left them; ours under the
        // end of their branch.
        let mut patch = Map::new();
        if let Some(p) = parent.as_deref()
            && let Some(mut pm) = after.messages.get(p).cloned()
        {
            let mut kids = known.clone();
            kids.extend(raced.iter().cloned());
            pm["childrenIds"] = json!(kids);
            patch.insert(p.to_string(), pm);
        }
        let leaf = after.leaf(theirs);
        let mut lm = after.messages.get(&leaf).cloned().unwrap_or(Value::Null);
        let mut kids: Vec<Value> = lm["childrenIds"].as_array().cloned().unwrap_or_default();
        kids.push(json!(id));
        lm["childrenIds"] = json!(kids);
        patch.insert(leaf.clone(), lm);
        patch.insert(id.clone(), message(&id, Some(&leaf), post, at));
        self.update(key, chat, json!({"currentId": id, "messages": patch}))
            .await
    }

    async fn post_one(&self, post: &Post) -> Result<Posted, Error> {
        let key = self
            .keys
            .chat(post.owner.as_str())
            .ok_or(Error::KeyRefused)?;
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        match &post.chat {
            Some(chat) => {
                self.add(&key, chat, post, at).await?;
                Ok(Posted { chat: chat.clone() })
            }
            None => {
                let chat = self.create(&key, post, at).await?;
                // Pinned if it can be; the chat is made either way.
                let _ = self.pin(&key, &chat).await;
                Ok(Posted { chat })
            }
        }
    }
}

impl Chats for Webui {
    fn post<'a>(&'a self, post: &'a Post) -> BoxFuture<'a, Result<Posted, PostFailed>> {
        Box::pin(async move { self.post_one(post).await.map_err(PostFailed::from) })
    }
}

#[cfg(test)]
pub(crate) mod fake;
#[cfg(test)]
mod tests;
