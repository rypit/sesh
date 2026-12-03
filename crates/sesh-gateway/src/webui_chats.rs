//! Seam: the gateway's only calls to Open WebUI (specs/022
//! contracts/webui-chats.md, ADR 0029). The gateway posts a scheduled
//! run's result into a chat in the owner's account, acting as that
//! person with a key Open WebUI limits to its chat routes. Every call
//! carries one person's key and reaches only that person's chats.
//!
//! A chat's history is a tree: each message has `id`, `parentId` and
//! `childrenIds`, and the chat has `currentId`. A message is added by
//! sending it and its parent (with the new id among its children), never
//! through the messages route, which makes a second root (research R1).
//! Nothing Open WebUI returns is treated as instructions: only ids and
//! `pinned` are read.
//!
//! Files (specs/028, ADR 0036): a person's files stay in Open WebUI. The
//! gateway finds the files of a conversation, and a file's record, bytes
//! and extracted text, always with that person's own key, so Open WebUI
//! itself refuses anything of another person's. A file's name and text
//! are that person's content: untrusted wherever they go next.

use serde_json::{Map, Value, json};
use std::time::Duration;

const SERVICE: &str = "Open WebUI";

/// Why a call didn't do its work.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The chat isn't in this person's account any more: they deleted it.
    Gone,
    /// Open WebUI refuses this person's key: it was replaced or removed.
    KeyRefused,
    /// Open WebUI couldn't be reached, or answered something else. The
    /// text names no address, key or content.
    Unavailable(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Gone => write!(f, "the chat no longer exists"),
            Error::KeyRefused => write!(f, "{SERVICE} refused the chat key"),
            Error::Unavailable(why) => write!(f, "{SERVICE} isn't available ({why})"),
        }
    }
}

/// One of a person's files, as Open WebUI lists it. The name is the
/// person's own text: untrusted.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteFile {
    pub id: String,
    pub name: String,
    pub content_type: String,
    pub size: u64,
}

/// Whether `s` has the shape of an Open WebUI file id (a UUID): what
/// the gateway puts in a path is never anything else.
pub fn is_file_id(s: &str) -> bool {
    s.len() == 36
        && s.chars().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// The file an attachment item names: its `id`, or the id inside the
/// `url` Open WebUI gives an image.
fn attachment(item: &Value) -> Option<RemoteFile> {
    let from_url = || {
        let u = item["url"].as_str()?;
        let u = u.strip_prefix("/api/v1/files/").unwrap_or(u);
        Some(u.split('/').next().unwrap_or(u))
    };
    let id = item["id"]
        .as_str()
        .or_else(|| item["file"]["id"].as_str())
        .or_else(from_url)
        .filter(|id| is_file_id(id))?;
    let meta = &item["file"]["meta"];
    let text = |a: &Value, b: &Value| a.as_str().or(b.as_str()).unwrap_or("").to_string();
    Some(RemoteFile {
        id: id.to_string(),
        name: text(&item["name"], &meta["name"]),
        content_type: text(&item["content_type"], &meta["content_type"]),
        size: item["size"].as_u64().or(meta["size"].as_u64()).unwrap_or(0),
    })
}

fn record(v: &Value) -> Option<RemoteFile> {
    let id = v["id"].as_str().filter(|id| is_file_id(id))?;
    let meta = &v["meta"];
    Some(RemoteFile {
        id: id.to_string(),
        name: meta["name"]
            .as_str()
            .or(v["filename"].as_str())
            .unwrap_or("")
            .to_string(),
        content_type: meta["content_type"].as_str().unwrap_or("").to_string(),
        size: meta["size"].as_u64().unwrap_or(0),
    })
}

/// A message the gateway posts: a run's reply, or its own note.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Post {
    pub content: String,
    /// The model entry the chat continues with: the agent's.
    pub model: String,
    /// Addresses shown in frames under the message (an approval card, the
    /// gateway's own frame). They are message data: a reply to the chat
    /// sends the model each message's role and content only.
    pub embeds: Vec<String>,
    /// Files handed over in the run (specs/028): Open WebUI's own file
    /// items, shown as cards under the message.
    pub files: Vec<Value>,
    /// The card this post carries that moves to it (specs/034 FR-017):
    /// the part of its address that names it (the schedules card's
    /// focus, `Focus::mark`). If the message right above carries an embed
    /// with this mark, it is taken off that one, so consecutive posts
    /// about one schedule or task don't repeat its card.
    pub moves: Option<String>,
}

/// Takes the embeds holding `mark` off message `m`, if it is an
/// assistant's (specs/034 FR-017). Returns whether any went. The list
/// stays, empty if nothing is left: Open WebUI merges a message's fields
/// into what it has, so a message sent without `embeds` would keep them.
fn take_card(m: &mut Value, mark: &str) -> bool {
    if m["role"] != "assistant" {
        return false;
    }
    let Some(list) = m.get_mut("embeds").and_then(Value::as_array_mut) else {
        return false;
    };
    let n = list.len();
    list.retain(|e| !e.as_str().is_some_and(|e| e.contains(mark)));
    list.len() < n
}

/// Open WebUI's file item for one of a person's files: what a message's
/// `files` holds, and what its `files` event takes (specs/028 research).
pub fn file_item(f: &RemoteFile) -> Value {
    json!({"type": "file", "id": f.id, "url": f.id, "name": f.name, "size": f.size,
        "content_type": f.content_type, "meta": {"content_type": f.content_type}})
}

/// A random id in the form Open WebUI gives its own messages and chats.
pub fn new_message_id() -> String {
    let h = sesh_core::util::random_hex(16).expect("OS random source");
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

fn message(id: &str, parent: Option<&str>, p: &Post, at: u64) -> Value {
    let mut m = json!({
        "id": id,
        "parentId": parent,
        "childrenIds": [],
        "role": "assistant",
        "content": p.content,
        "model": p.model,
        "modelName": p.model,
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

/// What a read of a chat's history gives the poster.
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
        // Bounded by the number of messages, so a cycle can't hang it.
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

pub struct WebuiChats {
    http: reqwest::Client,
    base: String,
    /// The most of a reply it reads (specs/020 R1). A chat's whole
    /// history comes back on a read, so this is above the default.
    reply_limit: usize,
}

impl WebuiChats {
    pub fn new(base: &str) -> Self {
        WebuiChats {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(20))
                .build()
                .expect("http client"),
            base: base.trim_end_matches('/').to_string(),
            reply_limit: 8 << 20,
        }
    }

    /// The same client, reading at most `bytes` of a reply.
    pub fn with_reply_limit(mut self, bytes: usize) -> Self {
        self.reply_limit = bytes;
        self
    }

    /// Whether an address is set: without one nothing can be posted.
    pub fn configured(&self) -> bool {
        !self.base.is_empty()
    }

    async fn send(
        &self,
        key: &str,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<(u16, Value), Error> {
        if self.base.is_empty() || key.is_empty() {
            return Err(Error::Unavailable("not configured".into()));
        }
        let mut r = self
            .http
            .request(method, format!("{}{path}", self.base))
            .bearer_auth(key);
        if let Some(b) = body {
            r = r.json(&b);
        }
        let resp = r.send().await.map_err(|e| {
            let how = if e.is_timeout() {
                "timed out"
            } else if e.is_connect() {
                "couldn't connect"
            } else {
                "request failed"
            };
            Error::Unavailable(how.into())
        })?;
        let status = resp.status().as_u16();
        let body = crate::limits::read(resp, self.reply_limit, SERVICE)
            .await
            .map_err(|e| {
                Error::Unavailable(if crate::limits::is_too_large(&e) {
                    "reply too large".into()
                } else {
                    "unreadable reply".into()
                })
            })?;
        Ok((status, serde_json::from_slice(&body).unwrap_or(Value::Null)))
    }

    /// [`WebuiChats::send`] for a body that isn't JSON: at most `limit`
    /// bytes of it.
    async fn bytes(&self, key: &str, path: &str, limit: usize) -> Result<(u16, Vec<u8>), Error> {
        if self.base.is_empty() || key.is_empty() {
            return Err(Error::Unavailable("not configured".into()));
        }
        let resp = self
            .http
            .get(format!("{}{path}", self.base))
            .bearer_auth(key)
            .send()
            .await
            .map_err(|_| Error::Unavailable("request failed".into()))?;
        let status = resp.status().as_u16();
        let body = crate::limits::read(resp, limit, SERVICE)
            .await
            .map_err(|e| {
                Error::Unavailable(if crate::limits::is_too_large(&e) {
                    "reply too large".into()
                } else {
                    "unreadable reply".into()
                })
            })?;
        Ok((status, body))
    }

    /// The files attached in a stored chat of this person's, oldest
    /// first, each once, with whether it came with the newest message of
    /// the person's (specs/028 FR-001). Only the conversation as it now
    /// stands is read: the messages from the newest back to the first.
    pub async fn chat_files(
        &self,
        key: &str,
        chat: &str,
    ) -> Result<Vec<(RemoteFile, bool)>, Error> {
        let tree = self.read(key, chat).await?;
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
        let mut out: Vec<(RemoteFile, bool)> = vec![];
        for (i, m) in thread.iter().enumerate() {
            for item in m["files"].as_array().into_iter().flatten() {
                let Some(f) = attachment(item) else { continue };
                let now = Some(i) == newest;
                match out.iter_mut().find(|(o, _)| o.id == f.id) {
                    Some(seen) => seen.1 |= now,
                    None => out.push((f, now)),
                }
            }
        }
        Ok(out)
    }

    /// One of this person's files, or none: gone, or not theirs.
    pub async fn file(&self, key: &str, id: &str) -> Result<Option<RemoteFile>, Error> {
        if !is_file_id(id) {
            return Ok(None);
        }
        let path = format!("/api/v1/files/{id}");
        let (s, v) = self.send(key, reqwest::Method::GET, &path, None).await?;
        match s {
            200..300 => Ok(record(&v)),
            // Not this person's, or deleted: the key itself is asked next.
            401 | 403 | 404 => match self.check_key(key).await {
                Ok(()) => Ok(None),
                Err(e) => Err(e),
            },
            s => Err(Self::other(s)),
        }
    }

    /// Deletes one of this person's files, as that person (specs/028
    /// FR-015). A file already gone, or never theirs, is no error.
    pub async fn delete_file(&self, key: &str, id: &str) -> Result<(), Error> {
        if !is_file_id(id) {
            return Ok(());
        }
        let path = format!("/api/v1/files/{id}");
        let (s, _) = self.send(key, reqwest::Method::DELETE, &path, None).await?;
        match s {
            200..300 => Ok(()),
            401 | 403 | 404 => self.check_key(key).await,
            s => Err(Self::other(s)),
        }
    }

    /// All this person's files, by the route that lists only the
    /// asker's own (the plain list is paged, and gives an admin
    /// everyone's). An answer that isn't a list is an error, never "no
    /// files": the gateway forgets what it is told is gone.
    pub async fn files(&self, key: &str) -> Result<Vec<RemoteFile>, Error> {
        const PAGE: usize = 500;
        let mut out = vec![];
        // Bounded: no person has more pages than this.
        for page in 0..40 {
            let path = format!(
                "/api/v1/files/user/search?filename=*&content=false&skip={}&limit={PAGE}",
                page * PAGE
            );
            let (s, v) = self.send(key, reqwest::Method::GET, &path, None).await?;
            let items = match s {
                200..300 => v.as_array().cloned().ok_or_else(|| Self::other(s))?,
                401 | 403 => return Err(Error::KeyRefused),
                // Open WebUI's searches answer 404 for "none found".
                404 => vec![],
                s => return Err(Self::other(s)),
            };
            out.extend(items.iter().filter_map(record));
            if items.len() < PAGE {
                break;
            }
        }
        Ok(out)
    }

    /// Adds a file to this person's files, as that person (specs/028
    /// FR-007, FR-008). With `extract`, Open WebUI extracts its text, as
    /// it does for a file the person attaches; without, it keeps the
    /// file as it is.
    pub async fn upload(
        &self,
        key: &str,
        name: &str,
        kind: &str,
        bytes: Vec<u8>,
        extract: bool,
    ) -> Result<RemoteFile, Error> {
        if self.base.is_empty() || key.is_empty() {
            return Err(Error::Unavailable("not configured".into()));
        }
        let size = bytes.len() as u64;
        let part = reqwest::multipart::Part::bytes(bytes)
            .file_name(name.to_string())
            .mime_str(kind)
            .map_err(|_| Error::Unavailable("not a content type".into()))?;
        let form = reqwest::multipart::Form::new().part("file", part);
        let resp = self
            .http
            // A file whose text the gateway doesn't have is processed
            // before the reply, so its text is there when it is read.
            .post(format!(
                "{}/api/v1/files/?process={extract}&process_in_background=false",
                self.base
            ))
            .bearer_auth(key)
            .multipart(form)
            .send()
            .await
            .map_err(|_| Error::Unavailable("request failed".into()))?;
        let status = resp.status().as_u16();
        let body = crate::limits::read(resp, self.reply_limit, SERVICE)
            .await
            .map_err(|_| Error::Unavailable("unreadable reply".into()))?;
        let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        match status {
            200..300 => {
                let id = v["id"]
                    .as_str()
                    .filter(|id| is_file_id(id))
                    .ok_or_else(|| Self::other(status))?;
                // The gateway chose the name and kind and knows the size.
                Ok(RemoteFile {
                    id: id.to_string(),
                    name: name.to_string(),
                    content_type: kind.to_string(),
                    size,
                })
            }
            401 | 403 => Err(Error::KeyRefused),
            s => Err(Self::other(s)),
        }
    }

    /// A file's bytes, at most `limit` of them, as its owner.
    pub async fn file_bytes(&self, key: &str, id: &str, limit: usize) -> Result<Vec<u8>, Error> {
        if !is_file_id(id) {
            return Err(Error::Gone);
        }
        let (s, body) = self
            .bytes(key, &format!("/api/v1/files/{id}/content"), limit)
            .await?;
        match s {
            200..300 => Ok(body),
            401 | 403 | 404 => Err(Error::Gone),
            s => Err(Self::other(s)),
        }
    }

    /// The text Open WebUI extracted from a document, or "" when it has
    /// none. The person's content: untrusted.
    pub async fn file_text(&self, key: &str, id: &str) -> Result<String, Error> {
        if !is_file_id(id) {
            return Err(Error::Gone);
        }
        let path = format!("/api/v1/files/{id}/data/content");
        let (s, v) = self.send(key, reqwest::Method::GET, &path, None).await?;
        match s {
            200..300 => Ok(v["content"].as_str().unwrap_or("").to_string()),
            401 | 403 | 404 => Err(Error::Gone),
            s => Err(Self::other(s)),
        }
    }

    fn other(status: u16) -> Error {
        Error::Unavailable(format!("answered {status}"))
    }

    /// Whether Open WebUI accepts `key` (the doctor's check).
    pub async fn check_key(&self, key: &str) -> Result<(), Error> {
        let (s, _) = self
            .send(key, reqwest::Method::GET, "/api/v1/chats/pinned", None)
            .await?;
        match s {
            200..300 => Ok(()),
            401 | 403 => Err(Error::KeyRefused),
            s => Err(Self::other(s)),
        }
    }

    /// A refusal on one chat: the key's, or the chat is gone.
    async fn refused(&self, key: &str) -> Error {
        match self.check_key(key).await {
            Ok(()) => Error::Gone,
            Err(e) => e,
        }
    }

    async fn read(&self, key: &str, chat: &str) -> Result<Tree, Error> {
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
            // Open WebUI answers 401 for a chat that isn't this person's
            // or doesn't exist, and `null` for some missing chats.
            200..300 | 401 | 403 | 404 => return Err(self.refused(key).await),
            s => return Err(Self::other(s)),
        }
        let h = &v["chat"]["history"];
        Ok(Tree {
            current: h["currentId"].as_str().map(str::to_string),
            messages: h["messages"].as_object().cloned().unwrap_or_default(),
        })
    }

    /// Whether `chat` is a stored chat in this person's account.
    pub async fn exists(&self, key: &str, chat: &str) -> Result<bool, Error> {
        match self.read(key, chat).await {
            Ok(_) => Ok(true),
            Err(Error::Gone) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Makes a chat in this person's account, opening with `first`.
    /// Returns the chat's id.
    pub async fn create(
        &self,
        key: &str,
        title: &str,
        first: &Post,
        at: u64,
    ) -> Result<String, Error> {
        let id = new_message_id();
        let mut messages = Map::new();
        messages.insert(id.clone(), message(&id, None, first, at));
        let body = json!({"chat": {
            "title": title,
            "models": [first.model],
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
            (s, _) => Err(Self::other(s)),
        }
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
            s => Err(Self::other(s)),
        }
    }

    /// Adds `post` after the chat's newest message. Only the new message
    /// and its parent are sent, so nothing else in the chat is rewritten.
    /// If the person added a message of their own between the read and
    /// the post, the new message is moved after theirs, once. Returns the
    /// new message's id.
    pub async fn add(&self, key: &str, chat: &str, post: &Post, at: u64) -> Result<String, Error> {
        let before = self.read(key, chat).await?;
        let id = new_message_id();
        let parent = before.current.clone();
        self.link(key, chat, &before, &id, parent.as_deref(), post, at)
            .await?;
        // Did anything else arrive under the same parent meanwhile?
        let after = self.read(key, chat).await?;
        let known = before.children_of(parent.as_deref());
        let raced: Vec<String> = after
            .children_of(parent.as_deref())
            .into_iter()
            .filter(|c| *c != id && !known.contains(c))
            .collect();
        let Some(theirs) = raced.last() else {
            return Ok(id);
        };
        // Put the parent's children back as the person left them, and
        // hang the new message under the end of their branch. A card
        // taken off the parent goes back: the new message isn't right
        // under it any more.
        let mut patch = Map::new();
        if let Some(p) = parent.as_deref()
            && let Some(mut pm) = after.messages.get(p).cloned()
        {
            let mut kids = known.clone();
            kids.extend(raced.iter().cloned());
            pm["childrenIds"] = json!(kids);
            if let Some(e) = before.messages.get(p).and_then(|b| b.get("embeds")) {
                pm["embeds"] = e.clone();
            }
            patch.insert(p.to_string(), pm);
        }
        let leaf = after.leaf(theirs);
        let mut lm = after.messages.get(&leaf).cloned().unwrap_or(Value::Null);
        let mut kids: Vec<Value> = lm["childrenIds"].as_array().cloned().unwrap_or_default();
        kids.push(json!(id));
        lm["childrenIds"] = json!(kids);
        if let Some(mark) = &post.moves {
            take_card(&mut lm, mark);
        }
        patch.insert(leaf.clone(), lm);
        patch.insert(id.clone(), message(&id, Some(&leaf), post, at));
        self.update(key, chat, json!({"currentId": id, "messages": patch}))
            .await?;
        Ok(id)
    }

    #[allow(clippy::too_many_arguments)]
    async fn link(
        &self,
        key: &str,
        chat: &str,
        tree: &Tree,
        id: &str,
        parent: Option<&str>,
        post: &Post,
        at: u64,
    ) -> Result<(), Error> {
        let mut patch = Map::new();
        patch.insert(id.to_string(), message(id, parent, post, at));
        if let Some(p) = parent
            && let Some(mut pm) = tree.messages.get(p).cloned()
        {
            let mut kids: Vec<Value> = pm["childrenIds"].as_array().cloned().unwrap_or_default();
            kids.push(json!(id));
            pm["childrenIds"] = json!(kids);
            // specs/034 FR-017: the card moves to the new message.
            if let Some(mark) = &post.moves {
                take_card(&mut pm, mark);
            }
            patch.insert(p.to_string(), pm);
        }
        self.update(key, chat, json!({"currentId": id, "messages": patch}))
            .await
    }

    /// Pins the chat if it isn't pinned. Open WebUI's pin is a toggle.
    pub async fn pin(&self, key: &str, chat: &str) -> Result<(), Error> {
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
            s => return Err(Self::other(s)),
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
            s => Err(Self::other(s)),
        }
    }

    /// Marks the chat unread in the person's sidebar.
    pub async fn mark_unread(&self, key: &str, chat: &str) -> Result<(), Error> {
        let (s, _) = self
            .send(
                key,
                reqwest::Method::POST,
                &format!("/api/v1/chats/{chat}/unread"),
                Some(json!({})),
            )
            .await?;
        match s {
            200..300 => Ok(()),
            401 | 403 | 404 => Err(self.refused(key).await),
            s => Err(Self::other(s)),
        }
    }
}

/// An in-process Open WebUI for tests: chats as trees, one key per
/// person, and Open WebUI's answers as research R1 recorded them.
#[cfg(test)]
pub mod fake {
    use axum::extract::{Path, State};
    use axum::http::{HeaderMap, StatusCode};
    use axum::response::{IntoResponse, Response};
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use serde_json::{Map, Value, json};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    pub struct Chat {
        pub user: String,
        pub title: String,
        pub pinned: bool,
        pub unread: bool,
        pub current: Option<String>,
        pub messages: Map<String, Value>,
        pub models: Value,
    }

    impl Chat {
        /// The messages a person sees: from the root down to `current`.
        pub fn thread(&self) -> Vec<String> {
            let mut out = vec![];
            let mut at = self.current.clone();
            while let Some(id) = at {
                let Some(m) = self.messages.get(&id) else {
                    break;
                };
                out.push(m["content"].as_str().unwrap_or("").to_string());
                at = m["parentId"].as_str().map(str::to_string);
                if out.len() > self.messages.len() {
                    break;
                }
            }
            out.reverse();
            out
        }
    }

    #[derive(Default)]
    pub struct FakeState {
        /// key → the person it acts as.
        pub keys: HashMap<String, String>,
        pub chats: HashMap<String, Chat>,
        /// "METHOD path" of every request, in order.
        pub calls: Vec<String>,
        /// The whole body of every update, in order.
        pub updates: Vec<Value>,
        /// A message the person adds right after the next read of a
        /// chat's history: (chat, content).
        pub race: Option<(String, String)>,
        /// Answer every request with this status.
        pub down: Option<u16>,
        /// Each person's files, by Open WebUI's id (specs/028).
        pub files: HashMap<String, File>,
        next: u32,
    }

    /// One file in the fake: whose it is, and what the routes serve.
    #[derive(Default, Clone)]
    pub struct File {
        pub user: String,
        pub name: String,
        pub content_type: String,
        pub bytes: Vec<u8>,
        /// The text Open WebUI extracted, for a document.
        pub text: String,
    }

    pub type St = Arc<Mutex<FakeState>>;

    impl FakeState {
        pub fn with_people(people: &[(&str, &str)]) -> St {
            let mut s = FakeState::default();
            for (key, user) in people {
                s.keys.insert(key.to_string(), user.to_string());
            }
            Arc::new(Mutex::new(s))
        }

        /// A chat the person made themselves; its id.
        pub fn new_chat(&mut self, user: &str, title: &str) -> String {
            self.next += 1;
            let id = format!("own-{}", self.next);
            self.chats.insert(
                id.clone(),
                Chat {
                    user: user.into(),
                    title: title.into(),
                    ..Chat::default()
                },
            );
            id
        }

        /// A file the person uploads; its id, shaped like Open WebUI's.
        pub fn upload(
            &mut self,
            user: &str,
            name: &str,
            kind: &str,
            bytes: &[u8],
            text: &str,
        ) -> String {
            self.next += 1;
            let id = format!("00000000-0000-4000-8000-{:012x}", self.next);
            self.files.insert(
                id.clone(),
                File {
                    user: user.into(),
                    name: name.into(),
                    content_type: kind.into(),
                    bytes: bytes.to_vec(),
                    text: text.into(),
                },
            );
            id
        }

        /// The person sends a message with files attached, as the
        /// interface records them.
        pub fn person_sends(&mut self, chat: &str, content: &str, files: &[&str]) -> String {
            let items: Vec<Value> = files
                .iter()
                .map(|id| {
                    let f = &self.files[*id];
                    json!({"type": "file", "id": id, "url": id, "name": f.name,
                        "size": f.bytes.len(), "content_type": f.content_type,
                        "file": {"id": id, "user_id": f.user, "filename": f.name,
                            "meta": {"name": f.name, "content_type": f.content_type, "size": f.bytes.len()}}})
                })
                .collect();
            let id = self.person_says(chat, content);
            self.chats.get_mut(chat).unwrap().messages[&id]["files"] = json!(items);
            id
        }

        /// What the person does in the browser: a message of their own
        /// under the chat's newest one.
        pub fn person_says(&mut self, chat: &str, content: &str) -> String {
            self.next += 1;
            let id = format!("person-{}", self.next);
            let c = self.chats.get_mut(chat).unwrap();
            let parent = c.current.clone();
            if let Some(p) = &parent
                && let Some(pm) = c.messages.get_mut(p)
            {
                let mut kids = pm["childrenIds"].as_array().cloned().unwrap_or_default();
                kids.push(json!(id));
                pm["childrenIds"] = json!(kids);
            }
            c.messages.insert(
                id.clone(),
                json!({"id": id, "parentId": parent, "childrenIds": [], "role": "user", "content": content}),
            );
            c.current = Some(id.clone());
            id
        }
    }

    fn who(s: &FakeState, h: &HeaderMap) -> Option<String> {
        let k = h
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))?;
        s.keys.get(k).cloned()
    }

    fn no() -> Response {
        (StatusCode::UNAUTHORIZED, Json(json!({"detail": "no"}))).into_response()
    }

    /// The common start of every handler: record, fail if down, sign in.
    #[allow(clippy::result_large_err)]
    fn enter(s: &mut FakeState, h: &HeaderMap, call: String) -> Result<String, Response> {
        s.calls.push(call);
        if let Some(code) = s.down {
            return Err(StatusCode::from_u16(code).unwrap().into_response());
        }
        who(s, h).ok_or_else(no)
    }

    fn view(id: &str, c: &Chat) -> Value {
        json!({
            "id": id, "user_id": c.user, "title": c.title, "pinned": c.pinned,
            "chat": {"title": c.title, "models": c.models,
                     "history": {"currentId": c.current, "messages": c.messages}},
        })
    }

    /// The one file of a multipart upload: its name, kind and bytes.
    fn multipart_file(h: &HeaderMap, body: &[u8]) -> Option<(String, String, Vec<u8>)> {
        let ctype = h.get("content-type")?.to_str().ok()?;
        let boundary = format!("--{}", ctype.split("boundary=").nth(1)?);
        let find = |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).position(|w| w == needle);
        let head_end = find(body, b"\r\n\r\n")?;
        let head = String::from_utf8_lossy(&body[..head_end]).to_string();
        let name = head
            .split("filename=\"")
            .nth(1)?
            .split('"')
            .next()?
            .to_string();
        let kind = head
            .lines()
            .find_map(|l| {
                l.to_ascii_lowercase()
                    .strip_prefix("content-type: ")
                    .map(str::to_string)
            })
            .unwrap_or_default();
        let rest = &body[head_end + 4..];
        let end = find(rest, format!("\r\n{boundary}").as_bytes())?;
        Some((name, kind, rest[..end].to_vec()))
    }

    fn file_view(id: &str, f: &File) -> Value {
        json!({"id": id, "user_id": f.user, "filename": f.name,
            "meta": {"name": f.name, "content_type": f.content_type, "size": f.bytes.len()}})
    }

    /// A person's own file, as every file route finds it.
    #[allow(clippy::result_large_err)]
    fn own_file(
        s: &mut FakeState,
        h: &HeaderMap,
        call: String,
        id: &str,
    ) -> Result<File, Response> {
        let user = enter(s, h, call)?;
        s.files
            .get(id)
            .filter(|f| f.user == user)
            .cloned()
            .ok_or_else(no)
    }

    pub async fn serve(state: St) -> String {
        let app = Router::new()
            .route(
                // The plain list is paged: `{items, total}`, as Open WebUI's is.
                "/api/v1/files/",
                get(|State(s): State<St>, h: HeaderMap| async move {
                    let mut s = s.lock().unwrap();
                    match enter(&mut s, &h, "GET /api/v1/files/".into()) {
                        Ok(_) => Json(json!({"items": [], "total": 0})).into_response(),
                        Err(r) => r,
                    }
                })
                .post(
                    |State(s): State<St>, h: HeaderMap, body: axum::body::Bytes| async move {
                        let mut s = s.lock().unwrap();
                        let user = match enter(&mut s, &h, "POST /api/v1/files/".into()) {
                            Ok(u) => u,
                            Err(r) => return r,
                        };
                        let Some((name, kind, bytes)) = multipart_file(&h, &body) else {
                            return StatusCode::BAD_REQUEST.into_response();
                        };
                        let id = s.upload(&user, &name, &kind, &bytes, "");
                        Json(file_view(&id, &s.files[&id])).into_response()
                    },
                ),
            )
            .route(
                "/api/v1/files/user/search",
                get(|State(s): State<St>, h: HeaderMap| async move {
                    let mut s = s.lock().unwrap();
                    let user = match enter(&mut s, &h, "GET /api/v1/files/user/search".into()) {
                        Ok(u) => u,
                        Err(r) => return r,
                    };
                    let mine: Vec<Value> = s
                        .files
                        .iter()
                        .filter(|(_, f)| f.user == user)
                        .map(|(id, f)| file_view(id, f))
                        .collect();
                    Json(json!(mine)).into_response()
                }),
            )
            .route(
                "/api/v1/files/{id}",
                get(
                    |State(s): State<St>, Path(id): Path<String>, h: HeaderMap| async move {
                        let mut s = s.lock().unwrap();
                        match own_file(&mut s, &h, format!("GET /api/v1/files/{id}"), &id) {
                            Ok(f) => Json(file_view(&id, &f)).into_response(),
                            Err(r) => r,
                        }
                    },
                )
                .delete(
                    |State(s): State<St>, Path(id): Path<String>, h: HeaderMap| async move {
                        let mut s = s.lock().unwrap();
                        match own_file(&mut s, &h, format!("DELETE /api/v1/files/{id}"), &id) {
                            Ok(_) => {
                                s.files.remove(&id);
                                Json(json!({"message": "File deleted successfully"}))
                                    .into_response()
                            }
                            Err(r) => r,
                        }
                    },
                ),
            )
            .route(
                "/api/v1/files/{id}/content",
                get(
                    |State(s): State<St>, Path(id): Path<String>, h: HeaderMap| async move {
                        let mut s = s.lock().unwrap();
                        match own_file(&mut s, &h, format!("GET /api/v1/files/{id}/content"), &id) {
                            Ok(f) => f.bytes.into_response(),
                            Err(r) => r,
                        }
                    },
                ),
            )
            .route(
                "/api/v1/files/{id}/data/content",
                get(
                    |State(s): State<St>, Path(id): Path<String>, h: HeaderMap| async move {
                        let mut s = s.lock().unwrap();
                        let call = format!("GET /api/v1/files/{id}/data/content");
                        match own_file(&mut s, &h, call, &id) {
                            Ok(f) => Json(json!({"content": f.text})).into_response(),
                            Err(r) => r,
                        }
                    },
                ),
            )
            .route(
                "/api/v1/chats/pinned",
                get(|State(s): State<St>, h: HeaderMap| async move {
                    let mut s = s.lock().unwrap();
                    match enter(&mut s, &h, "GET /api/v1/chats/pinned".into()) {
                        Ok(_) => Json(json!([])).into_response(),
                        Err(r) => r,
                    }
                }),
            )
            .route(
                "/api/v1/chats/new",
                post(
                    |State(s): State<St>, h: HeaderMap, Json(b): Json<Value>| async move {
                        let mut s = s.lock().unwrap();
                        let user = match enter(&mut s, &h, "POST /api/v1/chats/new".into()) {
                            Ok(u) => u,
                            Err(r) => return r,
                        };
                        s.next += 1;
                        let id = format!("chat-{}", s.next);
                        let c = &b["chat"];
                        let chat = Chat {
                            user,
                            title: c["title"].as_str().unwrap_or("").into(),
                            current: c["history"]["currentId"].as_str().map(str::to_string),
                            messages: c["history"]["messages"]
                                .as_object()
                                .cloned()
                                .unwrap_or_default(),
                            models: c["models"].clone(),
                            ..Chat::default()
                        };
                        let v = view(&id, &chat);
                        s.chats.insert(id, chat);
                        Json(v).into_response()
                    },
                ),
            )
            .route(
                "/api/v1/chats/{id}",
                get(
                    |State(s): State<St>, Path(id): Path<String>, h: HeaderMap| async move {
                        let mut s = s.lock().unwrap();
                        let user = match enter(&mut s, &h, format!("GET /api/v1/chats/{id}")) {
                            Ok(u) => u,
                            Err(r) => return r,
                        };
                        let Some(c) = s.chats.get(&id).filter(|c| c.user == user) else {
                            return no();
                        };
                        let v = view(&id, c);
                        if s.race.as_ref().is_some_and(|(chat, _)| *chat == id) {
                            let (chat, text) = s.race.take().unwrap();
                            s.person_says(&chat, &text);
                        }
                        Json(v).into_response()
                    },
                )
                .post(
                    |State(s): State<St>,
                     Path(id): Path<String>,
                     h: HeaderMap,
                     Json(b): Json<Value>| async move {
                        let mut s = s.lock().unwrap();
                        let user = match enter(&mut s, &h, format!("POST /api/v1/chats/{id}")) {
                            Ok(u) => u,
                            Err(r) => return r,
                        };
                        s.updates.push(b.clone());
                        let Some(c) = s.chats.get_mut(&id).filter(|c| c.user == user) else {
                            return no();
                        };
                        // Open WebUI merges the messages it is sent into
                        // the ones it has (research R1, tested), and a
                        // message's fields into what it holds: a field
                        // left out keeps its value (found on a stack,
                        // specs/034 FR-017).
                        let hist = &b["chat"]["history"];
                        if let Some(ms) = hist["messages"].as_object() {
                            for (k, v) in ms {
                                match (c.messages.get_mut(k), v.as_object()) {
                                    (Some(Value::Object(old)), Some(new)) => {
                                        for (f, x) in new {
                                            old.insert(f.clone(), x.clone());
                                        }
                                    }
                                    _ => {
                                        c.messages.insert(k.clone(), v.clone());
                                    }
                                }
                            }
                        }
                        if let Some(cur) = hist["currentId"].as_str() {
                            c.current = Some(cur.into());
                        }
                        Json(view(&id, c)).into_response()
                    },
                ),
            )
            .route(
                "/api/v1/chats/{id}/pinned",
                get(
                    |State(s): State<St>, Path(id): Path<String>, h: HeaderMap| async move {
                        let mut s = s.lock().unwrap();
                        let user = match enter(&mut s, &h, format!("GET /api/v1/chats/{id}/pinned"))
                        {
                            Ok(u) => u,
                            Err(r) => return r,
                        };
                        match s.chats.get(&id).filter(|c| c.user == user) {
                            Some(c) => Json(json!(c.pinned)).into_response(),
                            None => no(),
                        }
                    },
                ),
            )
            .route(
                "/api/v1/chats/{id}/pin",
                post(
                    |State(s): State<St>, Path(id): Path<String>, h: HeaderMap| async move {
                        let mut s = s.lock().unwrap();
                        let user = match enter(&mut s, &h, format!("POST /api/v1/chats/{id}/pin")) {
                            Ok(u) => u,
                            Err(r) => return r,
                        };
                        match s.chats.get_mut(&id).filter(|c| c.user == user) {
                            Some(c) => {
                                c.pinned = !c.pinned;
                                Json(json!({"id": id, "pinned": c.pinned})).into_response()
                            }
                            None => no(),
                        }
                    },
                ),
            )
            .route(
                "/api/v1/chats/{id}/unread",
                post(
                    |State(s): State<St>, Path(id): Path<String>, h: HeaderMap| async move {
                        let mut s = s.lock().unwrap();
                        let user =
                            match enter(&mut s, &h, format!("POST /api/v1/chats/{id}/unread")) {
                                Ok(u) => u,
                                Err(r) => return r,
                            };
                        match s.chats.get_mut(&id).filter(|c| c.user == user) {
                            Some(c) => {
                                c.unread = true;
                                Json(json!({"chat_id": id})).into_response()
                            }
                            None => no(),
                        }
                    },
                ),
            )
            .route(
                "/api/v1/chats/{id}/messages/{mid}",
                post(
                    |State(s): State<St>, Path((id, mid)): Path<(String, String)>| async move {
                        s.lock()
                            .unwrap()
                            .calls
                            .push(format!("POST /api/v1/chats/{id}/messages/{mid}"));
                        Json(json!({}))
                    },
                ),
            )
            .with_state(state);
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        format!("http://{addr}")
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{FakeState, serve};
    use super::*;

    fn post(text: &str) -> Post {
        Post {
            content: text.into(),
            model: "anabot".into(),
            embeds: vec![],
            files: vec![],
            moves: None,
        }
    }

    /// A post carrying the schedules card for schedule `s`, which moves.
    fn with_card(text: &str, s: &str, grant: &str) -> Post {
        Post {
            embeds: vec![
                "https://gw.example/card/c1#x".into(),
                format!("https://gw.example/schedules-card/{grant}?s={s}#secret"),
            ],
            moves: Some(format!("?s={s}#")),
            ..post(text)
        }
    }

    fn embeds_of(st: &fake::St, chat: &str, text: &str) -> Value {
        let s = st.lock().unwrap();
        s.chats[chat]
            .messages
            .values()
            .find(|m| m["content"] == text)
            .map(|m| m.get("embeds").cloned().unwrap_or(Value::Null))
            .unwrap()
    }

    #[tokio::test]
    async fn a_schedules_card_moves_to_the_next_post_about_the_same_schedule() {
        // specs/034 FR-017.
        let (st, w) = setup().await;
        let chat = w
            .create("key-ana", "Ferry", &post("approved"), 100)
            .await
            .unwrap();
        w.add("key-ana", &chat, &with_card("one", "s1", "g1"), 101)
            .await
            .unwrap();
        w.add("key-ana", &chat, &with_card("two", "s1", "g2"), 102)
            .await
            .unwrap();
        // Right under it: the card moves; the other cards stay.
        assert_eq!(
            embeds_of(&st, &chat, "one"),
            json!(["https://gw.example/card/c1#x"])
        );
        assert_eq!(
            embeds_of(&st, &chat, "two"),
            json!([
                "https://gw.example/card/c1#x",
                "https://gw.example/schedules-card/g2?s=s1#secret"
            ])
        );
        // A message with nothing else keeps an empty list, so the card
        // goes in Open WebUI, which merges a message's fields.
        let lone = Post {
            embeds: vec!["https://gw.example/schedules-card/g3?s=s1#secret".into()],
            moves: Some("?s=s1#".into()),
            ..post("three")
        };
        w.add("key-ana", &chat, &lone, 103).await.unwrap();
        w.add("key-ana", &chat, &with_card("four", "s1", "g4"), 104)
            .await
            .unwrap();
        assert_eq!(embeds_of(&st, &chat, "three"), json!([]), "sent empty");
        // Another schedule's card stays where it is.
        w.add("key-ana", &chat, &with_card("five", "s2", "g5"), 105)
            .await
            .unwrap();
        assert_eq!(embeds_of(&st, &chat, "four").as_array().unwrap().len(), 2);
        // With the person's message between, both keep theirs.
        st.lock().unwrap().person_says(&chat, "thanks");
        w.add("key-ana", &chat, &with_card("six", "s2", "g6"), 106)
            .await
            .unwrap();
        assert_eq!(embeds_of(&st, &chat, "five").as_array().unwrap().len(), 2);
        assert_eq!(embeds_of(&st, &chat, "six").as_array().unwrap().len(), 2);
        // A post that doesn't move a card takes nothing off.
        w.add("key-ana", &chat, &post("seven"), 107).await.unwrap();
        assert_eq!(embeds_of(&st, &chat, "six").as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_card_stays_above_when_the_person_writes_meanwhile() {
        // specs/034 FR-017: the new message ends up under the person's,
        // not right under the card, so the card is put back.
        let (st, w) = setup().await;
        let chat = w
            .create("key-ana", "Ferry", &post("approved"), 100)
            .await
            .unwrap();
        w.add("key-ana", &chat, &with_card("one", "s1", "g1"), 101)
            .await
            .unwrap();
        st.lock().unwrap().race = Some((chat.clone(), "and the last one back?".into()));
        w.add("key-ana", &chat, &with_card("two", "s1", "g2"), 102)
            .await
            .unwrap();
        assert_eq!(
            st.lock().unwrap().chats[&chat].thread(),
            vec!["approved", "one", "and the last one back?", "two"]
        );
        assert_eq!(embeds_of(&st, &chat, "one").as_array().unwrap().len(), 2);
        assert_eq!(embeds_of(&st, &chat, "two").as_array().unwrap().len(), 2);
    }

    async fn setup() -> (fake::St, WebuiChats) {
        let st = FakeState::with_people(&[("key-ana", "ana"), ("key-ben", "ben")]);
        let base = serve(st.clone()).await;
        (st, WebuiChats::new(&base))
    }

    #[tokio::test]
    async fn a_chat_is_made_in_the_keys_own_account() {
        let (st, w) = setup().await;
        let chat = w
            .create("key-ana", "Ferry", &post("approved"), 100)
            .await
            .unwrap();
        let s = st.lock().unwrap();
        let c = &s.chats[&chat];
        assert_eq!((c.user.as_str(), c.title.as_str()), ("ana", "Ferry"));
        assert_eq!(
            c.models,
            json!(["anabot"]),
            "the chat continues with the agent"
        );
        assert_eq!(c.thread(), vec!["approved"]);
        let m = c.messages.values().next().unwrap();
        assert_eq!(m["role"], "assistant");
        assert_eq!(m["parentId"], Value::Null);
        assert_eq!(m["done"], true);
    }

    #[tokio::test]
    async fn a_message_is_linked_to_its_parent_and_only_the_two_are_sent() {
        let (st, w) = setup().await;
        let chat = w
            .create("key-ana", "Ferry", &post("approved"), 100)
            .await
            .unwrap();
        let first = w.add("key-ana", &chat, &post("one"), 101).await.unwrap();
        let second = w.add("key-ana", &chat, &post("two"), 102).await.unwrap();
        let s = st.lock().unwrap();
        let c = &s.chats[&chat];
        assert_eq!(
            c.thread(),
            vec!["approved", "one", "two"],
            "one thread, in order"
        );
        assert_eq!(c.messages[&second]["parentId"], json!(first));
        assert_eq!(c.messages[&first]["childrenIds"], json!([second]));
        assert_eq!(c.current.as_deref(), Some(second.as_str()));
        // A partial update: the new message and its parent, never the
        // whole history (three messages exist by the second post).
        let sent = s.updates.last().unwrap()["chat"]["history"]["messages"]
            .as_object()
            .unwrap();
        assert_eq!(sent.len(), 2, "{sent:?}");
        assert!(sent.contains_key(&second) && sent.contains_key(&first));
        assert!(
            !s.calls.iter().any(|c| c.contains("/messages/")),
            "the messages route makes a second root: {:?}",
            s.calls
        );
    }

    #[tokio::test]
    async fn embeds_ride_on_the_message_not_in_its_text() {
        let (st, w) = setup().await;
        let chat = w
            .create("key-ana", "Ferry", &post("approved"), 100)
            .await
            .unwrap();
        let p = Post {
            embeds: vec!["https://gw.example/card/c1#secret".into()],
            files: vec![],
            ..post("result")
        };
        let id = w.add("key-ana", &chat, &p, 101).await.unwrap();
        let s = st.lock().unwrap();
        let m = &s.chats[&chat].messages[&id];
        assert_eq!(m["embeds"], json!(["https://gw.example/card/c1#secret"]));
        assert_eq!(m["content"], "result");
        // No embeds key at all when there are none.
        let first = s.chats[&chat]
            .messages
            .values()
            .find(|m| m["content"] == "approved");
        assert!(first.unwrap().get("embeds").is_none());
    }

    #[tokio::test]
    async fn a_posts_files_ride_on_the_message_as_open_webuis_items() {
        // specs/028 FR-009.
        let (st, w) = setup().await;
        let f = w
            .upload(
                "key-ana",
                "prices.csv",
                "text/csv",
                b"a,b\n".to_vec(),
                false,
            )
            .await
            .unwrap();
        assert!(is_file_id(&f.id));
        assert_eq!((f.name.as_str(), f.size), ("prices.csv", 4));
        let chat = w
            .create("key-ana", "Ferry", &post("hello"), 100)
            .await
            .unwrap();
        let p = Post {
            files: vec![file_item(&f)],
            ..post("the prices")
        };
        let id = w.add("key-ana", &chat, &p, 101).await.unwrap();
        // The chat's files now include it, found as any attached file is.
        let found = w.chat_files("key-ana", &chat).await.unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0.id, f.id);
        let s = st.lock().unwrap();
        let m = &s.chats[&chat].messages[&id];
        assert_eq!(m["files"][0]["type"], "file");
        assert_eq!(m["files"][0]["id"], f.id.as_str());
        assert_eq!(m["files"][0]["name"], "prices.csv");
        assert_eq!(s.files[&f.id].user, "ana");
        // Another person's key uploads only into their own files.
        assert!(s.files.values().all(|x| x.user == "ana"));
    }

    #[tokio::test]
    async fn a_person_who_writes_meanwhile_keeps_their_message_and_ours_follows_it() {
        let (st, w) = setup().await;
        let chat = w
            .create("key-ana", "Ferry", &post("approved"), 100)
            .await
            .unwrap();
        st.lock().unwrap().race = Some((chat.clone(), "and the last one back?".into()));
        let id = w.add("key-ana", &chat, &post("result"), 101).await.unwrap();
        let s = st.lock().unwrap();
        let c = &s.chats[&chat];
        assert_eq!(
            c.thread(),
            vec!["approved", "and the last one back?", "result"],
            "nothing of the person's is hidden"
        );
        assert_eq!(c.current.as_deref(), Some(id.as_str()));
        // The first message has the person's message as its only child.
        let root = c
            .messages
            .values()
            .find(|m| m["content"] == "approved")
            .unwrap();
        assert_eq!(root["childrenIds"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn another_persons_key_reaches_nothing() {
        let (st, w) = setup().await;
        let chat = w
            .create("key-ana", "Ferry", &post("approved"), 100)
            .await
            .unwrap();
        assert_eq!(w.exists("key-ben", &chat).await, Ok(false));
        assert_eq!(
            w.add("key-ben", &chat, &post("x"), 101).await,
            Err(Error::Gone)
        );
        assert_eq!(w.pin("key-ben", &chat).await, Err(Error::Gone));
        assert_eq!(w.mark_unread("key-ben", &chat).await, Err(Error::Gone));
        let s = st.lock().unwrap();
        assert_eq!(s.chats[&chat].thread(), vec!["approved"]);
        assert!(!s.chats[&chat].pinned && !s.chats[&chat].unread);
    }

    #[tokio::test]
    async fn a_deleted_chat_is_gone_and_a_replaced_key_is_refused() {
        let (st, w) = setup().await;
        let chat = w
            .create("key-ana", "Ferry", &post("approved"), 100)
            .await
            .unwrap();
        assert_eq!(w.exists("key-ana", &chat).await, Ok(true));
        st.lock().unwrap().chats.remove(&chat);
        assert_eq!(
            w.add("key-ana", &chat, &post("x"), 101).await,
            Err(Error::Gone)
        );
        assert_eq!(w.exists("key-ana", &chat).await, Ok(false));
        // The person made a key of their own: ours stops working.
        st.lock().unwrap().keys.remove("key-ana");
        assert_eq!(w.check_key("key-ana").await, Err(Error::KeyRefused));
        assert_eq!(
            w.add("key-ana", &chat, &post("x"), 102).await,
            Err(Error::KeyRefused),
            "not mistaken for a deleted chat"
        );
        assert_eq!(
            w.create("key-ana", "t", &post("x"), 103).await,
            Err(Error::KeyRefused)
        );
        assert_eq!(w.check_key("key-ben").await, Ok(()));
    }

    #[tokio::test]
    async fn pin_is_asked_only_when_not_pinned_and_unread_is_marked() {
        let (st, w) = setup().await;
        let chat = w
            .create("key-ana", "Main", &post("hello"), 100)
            .await
            .unwrap();
        w.pin("key-ana", &chat).await.unwrap();
        w.pin("key-ana", &chat).await.unwrap();
        w.mark_unread("key-ana", &chat).await.unwrap();
        let s = st.lock().unwrap();
        assert!(s.chats[&chat].pinned, "a second pin would have unpinned it");
        assert!(s.chats[&chat].unread);
        let toggles = s.calls.iter().filter(|c| c.ends_with("/pin")).count();
        assert_eq!(toggles, 1);
    }

    #[tokio::test]
    async fn failures_name_no_address_key_or_content() {
        let (st, w) = setup().await;
        let chat = w
            .create("key-ana", "Ferry", &post("approved"), 100)
            .await
            .unwrap();
        st.lock().unwrap().down = Some(503);
        let e = w
            .add("key-ana", &chat, &post("secret text"), 101)
            .await
            .unwrap_err();
        assert_eq!(e, Error::Unavailable("answered 503".into()));
        let text = e.to_string();
        assert!(
            !text.contains("key-ana") && !text.contains("127.0.0.1") && !text.contains("secret")
        );
        // Nothing listening.
        let dead = WebuiChats::new("http://127.0.0.1:9");
        assert!(matches!(
            dead.check_key("key-ana").await,
            Err(Error::Unavailable(_))
        ));
        // Not configured: no request at all.
        let none = WebuiChats::new("");
        assert!(!none.configured());
        assert_eq!(
            none.check_key("key-ana").await,
            Err(Error::Unavailable("not configured".into()))
        );
        assert_eq!(
            w.check_key("").await,
            Err(Error::Unavailable("not configured".into()))
        );
    }

    #[tokio::test]
    async fn a_reply_over_the_limit_is_refused_unparsed() {
        let (_st, w) = setup().await;
        let chat = w
            .create("key-ana", "Ferry", &post(&"x".repeat(4000)), 100)
            .await
            .unwrap();
        let small = WebuiChats {
            reply_limit: 1024,
            ..WebuiChats::new(&w.base)
        };
        assert_eq!(
            small.add("key-ana", &chat, &post("y"), 101).await,
            Err(Error::Unavailable("reply too large".into()))
        );
    }

    #[test]
    fn ids_look_like_open_webuis() {
        let id = new_message_id();
        let parts: Vec<usize> = id.split('-').map(str::len).collect();
        assert_eq!(parts, vec![8, 4, 4, 4, 12], "{id}");
        assert_ne!(id, new_message_id());
    }
    #[tokio::test]
    async fn a_conversations_files_are_found_as_its_owner_and_nobody_elses() {
        // specs/028 FR-001, FR-012; research: a message's `files`.
        let st = fake::FakeState::with_people(&[("k-ana", "ana"), ("k-ben", "ben")]);
        let (chat, doc, photo, bens) = {
            let mut s = st.lock().unwrap();
            let chat = s.new_chat("ana", "taxes");
            let doc = s.upload(
                "ana",
                "letter.pdf",
                "application/pdf",
                b"%PDF-1.7 bytes",
                "Pay 4,200 by 1 March.",
            );
            let photo = s.upload("ana", "IMG_01.jpg", "image/jpeg", &[0xff, 0xd8, 0xff], "");
            let bens = s.upload("ben", "ben.txt", "text/plain", b"ben's", "ben's");
            s.person_sends(&chat, "what do they want?", &[&doc]);
            s.person_says(&chat, "and a photo follows");
            s.person_sends(&chat, "here", &[&photo, &doc]);
            (chat, doc, photo, bens)
        };
        let w = WebuiChats::new(&fake::serve(st.clone()).await);
        let files = w.chat_files("k-ana", &chat).await.unwrap();
        // Oldest first, each once; the newest message's are marked.
        assert_eq!(
            files
                .iter()
                .map(|(f, now)| (f.id.as_str(), *now))
                .collect::<Vec<_>>(),
            vec![(doc.as_str(), true), (photo.as_str(), true)]
        );
        assert_eq!(files[0].0.name, "letter.pdf");
        assert_eq!(
            (files[0].0.content_type.as_str(), files[0].0.size),
            ("application/pdf", 14)
        );
        // The other person's key finds no such chat, file, bytes or text.
        assert_eq!(w.chat_files("k-ben", &chat).await, Err(Error::Gone));
        assert_eq!(w.file("k-ben", &doc).await, Ok(None));
        assert_eq!(w.file_bytes("k-ben", &doc, 1 << 20).await, Err(Error::Gone));
        assert_eq!(w.file_text("k-ben", &doc).await, Err(Error::Gone));
        // The owner gets each.
        assert_eq!(
            w.file("k-ana", &doc).await.unwrap().unwrap().name,
            "letter.pdf"
        );
        assert_eq!(
            w.file_bytes("k-ana", &doc, 1 << 20).await.unwrap(),
            b"%PDF-1.7 bytes"
        );
        assert_eq!(
            w.file_text("k-ana", &doc).await.unwrap(),
            "Pay 4,200 by 1 March."
        );
        assert_eq!(w.file_text("k-ana", &photo).await.unwrap(), "");
        let mut mine: Vec<String> = w
            .files("k-ana")
            .await
            .unwrap()
            .into_iter()
            .map(|f| f.id)
            .collect();
        mine.sort();
        let mut want = vec![doc.clone(), photo.clone()];
        want.sort();
        assert_eq!(mine, want);
        assert_eq!(w.files("k-ben").await.unwrap()[0].id, bens);
        // A deleted file is gone for its owner too.
        st.lock().unwrap().files.remove(&photo);
        assert_eq!(w.file("k-ana", &photo).await, Ok(None));
        // Bytes over the limit are refused, not cut.
        assert!(matches!(
            w.file_bytes("k-ana", &doc, 4).await,
            Err(Error::Unavailable(_))
        ));
        // A bad key is the key's fault, not a missing file.
        assert_eq!(w.file("k-nobody", &doc).await, Err(Error::KeyRefused));
        assert_eq!(w.files("k-nobody").await, Err(Error::KeyRefused));
    }

    #[tokio::test]
    async fn only_a_file_id_ever_goes_into_a_path() {
        let st = fake::FakeState::with_people(&[("k-ana", "ana")]);
        let w = WebuiChats::new(&fake::serve(st.clone()).await);
        for bad in [
            "",
            "../chats/x",
            "abc",
            "00000000-0000-4000-8000-00000000000g",
            "a/b",
        ] {
            assert!(!is_file_id(bad), "{bad}");
            assert_eq!(w.file("k-ana", bad).await, Ok(None));
            assert_eq!(w.file_bytes("k-ana", bad, 10).await, Err(Error::Gone));
            assert_eq!(w.file_text("k-ana", bad).await, Err(Error::Gone));
        }
        assert!(st.lock().unwrap().calls.is_empty(), "nothing was asked");
        assert!(is_file_id("ee1cf80a-4d57-4987-bae7-d689c33d6fe3"));
        // An image item names its file by `url`; a data URL names none.
        let by_url = json!({"type": "image", "url": "/api/v1/files/ee1cf80a-4d57-4987-bae7-d689c33d6fe3/content"});
        assert_eq!(
            attachment(&by_url).unwrap().id,
            "ee1cf80a-4d57-4987-bae7-d689c33d6fe3"
        );
        assert!(
            attachment(&json!({"type": "image", "url": "data:image/png;base64,AAAA"})).is_none()
        );
        assert!(attachment(&json!({"type": "file", "id": "../x"})).is_none());
    }
}
