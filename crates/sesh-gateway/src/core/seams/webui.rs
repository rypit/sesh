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
//!   read but ids, `pinned` and, for a chat's topic, its `title` and
//!   whether it holds a reply ([`ChatNames`], specs/108 US8, ADR 0104
//!   d12). A failure names no address, key or content.
//! - A person's own files ([`Shelf`], specs/028, ADR 0036) are reached the
//!   same way, as their owner with their own key: listed by the route that
//!   lists only the asker's own, their bytes read once to be copied into
//!   sesh's own store (specs/106), added to show a handed-over file,
//!   deleted. No file's text is ever asked for. Only a well-formed
//!   file id (a UUID) ever goes into a path (L-EGR-053); a file that isn't
//!   the person's reads exactly as one that is gone, and a refused key is
//!   a refused key, never a missing file (L-ISO-032). A chat's files are
//!   taken from the chat's own record, by id only.

use super::keys::Keys;
use crate::core::outside;
use crate::core::refs::{Shelf, ShelfError, Stored, is_stored_id};
use crate::core::runs::post::{Chats, Post, PostFailed, Posted};
use crate::core::topics::{ChatNames, NameError, Named};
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
    if !p.files.is_empty() {
        m["files"] = json!(p.files);
    }
    m
}

struct Tree {
    current: Option<String>,
    messages: Map<String, Value>,
    /// The chat's name, as Open WebUI or the person gave it.
    title: String,
}

/// The most characters of a chat's name that are read.
const TITLE_MAX: usize = 300;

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
        let title = v["title"]
            .as_str()
            .or_else(|| v["chat"]["title"].as_str())
            .unwrap_or_default();
        Ok(Tree {
            current: h["currentId"].as_str().map(str::to_string),
            messages: h["messages"].as_object().cloned().unwrap_or_default(),
            title: title.chars().take(TITLE_MAX).collect(),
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

/// A file's record as Open WebUI answers it: its id, name, type and size.
fn record(v: &Value) -> Option<Stored> {
    let id = v["id"].as_str().filter(|id| is_stored_id(id))?;
    let meta = &v["meta"];
    Some(Stored {
        id: id.to_string(),
        name: meta["name"]
            .as_str()
            .or(v["filename"].as_str())
            .unwrap_or("")
            .to_string(),
        mime: meta["content_type"].as_str().unwrap_or("").to_string(),
        size: meta["size"].as_i64().unwrap_or(0).max(0),
    })
}

/// The id of the file a message's attachment item names: its `id`, its
/// `file`'s, or the one in the `url` Open WebUI gives an image. Nothing
/// else of the item is read: the message is the sender's to write.
fn attachment(item: &Value) -> Option<String> {
    let from_url = || {
        let u = item["url"].as_str()?;
        let u = u.strip_prefix("/api/v1/files/").unwrap_or(u);
        Some(u.split('/').next().unwrap_or(u))
    };
    item["id"]
        .as_str()
        .or_else(|| item["file"]["id"].as_str())
        .or_else(from_url)
        .filter(|id| is_stored_id(id))
        .map(str::to_string)
}

impl From<Error> for ShelfError {
    fn from(e: Error) -> ShelfError {
        match e {
            Error::Gone => ShelfError::Gone,
            Error::KeyRefused => ShelfError::NoKey,
            Error::Down => ShelfError::Down,
        }
    }
}

impl Webui {
    fn key_of(&self, owner: &str) -> Result<String, ShelfError> {
        self.keys.chat(owner).ok_or(ShelfError::NoKey)
    }

    /// A refusal on one file: the key's, or the file isn't theirs.
    async fn file_refused(&self, key: &str) -> ShelfError {
        match self.check_key(key).await {
            Ok(()) => ShelfError::Gone,
            Err(e) => e.into(),
        }
    }

    /// A GET whose body is read whole under `limit`, unparsed.
    async fn raw(&self, key: &str, path: &str, limit: usize) -> Result<(u16, Vec<u8>), ShelfError> {
        if self.base.is_empty() || key.is_empty() {
            return Err(ShelfError::Down);
        }
        let resp = self
            .http
            .get(format!("{}{path}", self.base))
            .bearer_auth(key)
            .send()
            .await
            .map_err(|_| ShelfError::Down)?;
        let status = resp.status().as_u16();
        let body = outside::read(resp, limit).await.map_err(|e| match e {
            outside::ReadFailed::TooLarge => ShelfError::TooLarge,
            _ => ShelfError::Down,
        })?;
        Ok((status, body))
    }

    async fn shelf_list(&self, owner: &str) -> Result<Vec<Stored>, ShelfError> {
        const PAGE: usize = 500;
        let key = self.key_of(owner)?;
        let mut out = vec![];
        // Bounded: no person has more pages than this.
        for page in 0..40 {
            let path = format!(
                "/api/v1/files/user/search?filename=*&content=false&skip={}&limit={PAGE}",
                page * PAGE
            );
            let (s, v) = self.send(&key, reqwest::Method::GET, &path, None).await?;
            // An answer that isn't a list is an error, never "no files":
            // what it is told is gone, the gateway forgets.
            let items = match s {
                200..300 => v.as_array().cloned().ok_or(ShelfError::Down)?,
                401 | 403 => return Err(ShelfError::NoKey),
                // Open WebUI's searches answer 404 for "none found".
                404 => vec![],
                _ => return Err(ShelfError::Down),
            };
            out.extend(items.iter().filter_map(record));
            if items.len() < PAGE {
                break;
            }
        }
        Ok(out)
    }

    async fn shelf_find(&self, owner: &str, id: &str) -> Result<Option<Stored>, ShelfError> {
        if !is_stored_id(id) {
            return Ok(None);
        }
        let key = self.key_of(owner)?;
        let path = format!("/api/v1/files/{id}");
        let (s, v) = self.send(&key, reqwest::Method::GET, &path, None).await?;
        match s {
            200..300 => Ok(record(&v)),
            401 | 403 | 404 => match self.file_refused(&key).await {
                ShelfError::Gone => Ok(None),
                e => Err(e),
            },
            _ => Err(ShelfError::Down),
        }
    }

    async fn shelf_in_chat(
        &self,
        owner: &str,
        chat: &str,
    ) -> Result<Vec<(String, bool)>, ShelfError> {
        let key = self.key_of(owner)?;
        let tree = self.read(&key, chat).await?;
        // The conversation as it now stands: from the newest message back.
        let mut thread = vec![];
        let mut at = tree.current.clone();
        while let Some(id) = at {
            let Some(m) = tree.messages.get(&id) else {
                break;
            };
            thread.push(m);
            at = m["parentId"].as_str().map(str::to_string);
            if thread.len() > tree.messages.len() {
                break;
            }
        }
        thread.reverse();
        let newest = thread.iter().rposition(|m| m["role"] == "user");
        let mut out: Vec<(String, bool)> = vec![];
        for (i, m) in thread.iter().enumerate() {
            for id in m["files"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(attachment)
            {
                let now = Some(i) == newest;
                match out.iter_mut().find(|(o, _)| *o == id) {
                    Some(seen) => seen.1 |= now,
                    None => out.push((id, now)),
                }
            }
        }
        Ok(out)
    }

    async fn shelf_put(
        &self,
        owner: &str,
        name: &str,
        mime: &str,
        bytes: Vec<u8>,
    ) -> Result<Stored, ShelfError> {
        let key = self.key_of(owner)?;
        if self.base.is_empty() {
            return Err(ShelfError::Down);
        }
        let size = bytes.len() as i64;
        let part = reqwest::multipart::Part::bytes(bytes)
            .file_name(name.to_string())
            .mime_str(mime)
            .map_err(|_| ShelfError::Down)?;
        let form = reqwest::multipart::Form::new().part("file", part);
        // Shown only: sesh reads its own copy, so Open WebUI takes no
        // text out of it.
        let resp = self
            .http
            .post(format!(
                "{}/api/v1/files/?process=false&process_in_background=false",
                self.base
            ))
            .bearer_auth(&key)
            .multipart(form)
            .send()
            .await
            .map_err(|_| ShelfError::Down)?;
        let status = resp.status().as_u16();
        let body = outside::read(resp, 1 << 20)
            .await
            .map_err(|_| ShelfError::Down)?;
        let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        match status {
            200..300 => {
                let id = v["id"]
                    .as_str()
                    .filter(|id| is_stored_id(id))
                    .ok_or(ShelfError::Down)?;
                // The gateway chose the name and type and knows the size.
                Ok(Stored {
                    id: id.to_string(),
                    name: name.to_string(),
                    mime: mime.to_string(),
                    size,
                })
            }
            401 | 403 => Err(ShelfError::NoKey),
            _ => Err(ShelfError::Down),
        }
    }

    async fn shelf_delete(&self, owner: &str, id: &str) -> Result<(), ShelfError> {
        if !is_stored_id(id) {
            return Ok(());
        }
        let key = self.key_of(owner)?;
        let path = format!("/api/v1/files/{id}");
        let (s, _) = self
            .send(&key, reqwest::Method::DELETE, &path, None)
            .await?;
        match s {
            200..300 => Ok(()),
            401 | 403 | 404 => match self.file_refused(&key).await {
                ShelfError::Gone => Ok(()),
                e => Err(e),
            },
            _ => Err(ShelfError::Down),
        }
    }

    async fn shelf_bytes(
        &self,
        owner: &str,
        id: &str,
        limit: usize,
    ) -> Result<Vec<u8>, ShelfError> {
        if !is_stored_id(id) {
            return Err(ShelfError::Gone);
        }
        let key = self.key_of(owner)?;
        let (s, body) = self
            .raw(&key, &format!("/api/v1/files/{id}/content"), limit)
            .await?;
        match s {
            200..300 => Ok(body),
            401 | 403 | 404 => Err(self.file_refused(&key).await),
            _ => Err(ShelfError::Down),
        }
    }
}

impl Shelf for Webui {
    fn list<'a>(&'a self, owner: &'a str) -> BoxFuture<'a, Result<Vec<Stored>, ShelfError>> {
        Box::pin(self.shelf_list(owner))
    }
    fn find<'a>(
        &'a self,
        owner: &'a str,
        id: &'a str,
    ) -> BoxFuture<'a, Result<Option<Stored>, ShelfError>> {
        Box::pin(self.shelf_find(owner, id))
    }
    fn in_chat<'a>(
        &'a self,
        owner: &'a str,
        chat: &'a str,
    ) -> BoxFuture<'a, Result<Vec<(String, bool)>, ShelfError>> {
        Box::pin(self.shelf_in_chat(owner, chat))
    }
    fn put<'a>(
        &'a self,
        owner: &'a str,
        name: &'a str,
        mime: &'a str,
        bytes: Vec<u8>,
    ) -> BoxFuture<'a, Result<Stored, ShelfError>> {
        Box::pin(self.shelf_put(owner, name, mime, bytes))
    }
    fn delete<'a>(&'a self, owner: &'a str, id: &'a str) -> BoxFuture<'a, Result<(), ShelfError>> {
        Box::pin(self.shelf_delete(owner, id))
    }
    fn bytes<'a>(
        &'a self,
        owner: &'a str,
        id: &'a str,
        limit: usize,
    ) -> BoxFuture<'a, Result<Vec<u8>, ShelfError>> {
        Box::pin(self.shelf_bytes(owner, id, limit))
    }
}

impl ChatNames for Webui {
    fn named<'a>(
        &'a self,
        owner: &'a str,
        chat: &'a str,
    ) -> BoxFuture<'a, Result<Named, NameError>> {
        Box::pin(async move {
            let key = self.keys.chat(owner).ok_or(NameError::Unreadable)?;
            match self.read(&key, chat).await {
                Ok(t) => Ok(Named {
                    // A reply: a message that isn't the person's, with
                    // words in it (Open WebUI keeps an empty one while
                    // the first answer is on its way).
                    replied: t.messages.values().any(|m| {
                        m["role"] != "user"
                            && m["content"].as_str().is_some_and(|c| !c.trim().is_empty())
                    }),
                    title: t.title,
                }),
                Err(Error::Gone) => Err(NameError::Gone),
                Err(_) => Err(NameError::Unreadable),
            }
        })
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
