//! File references (specs/037 contract §9; ADR 0043 d8; specs/005 R5,
//! specs/010 R9): opaque ids the core issues to one agent for one file,
//! so a script can hand it on without the bytes ever entering model
//! context. The core keeps a reference's id, owner, agent, expiry, name,
//! type and size, and which feature issued it with that feature's own key
//! (`file_refs`, under the owner policy). A feature that can provide files
//! declares a [`FileSource`]; a handler that takes a reference asks
//! `cx.files`, which checks the agent and the owner and asks the feature
//! that issued it. Nothing here matches on a source.
//!
//! A person's files come in through their chat app (Open WebUI), reached
//! only as that person, with their own key, through the core's seam
//! ([`Shelf`]); a feature that declares `shelf` keeps their bytes itself
//! (specs/106) and reaches the chat app through `cx.files` only to copy a
//! new file in, to learn that one was deleted, and to show one it hands
//! over, and the converter ([`Converter`]) to read one. A reference to a
//! file shown in the chat app carries its stored id, and an attachment
//! (`Effect::Attach`) is shown only for such a reference: the core turns
//! a run's attachments into the chat app's file items, on a chat's reply
//! or on a background run's posted result.

use super::cx::{Actor, AgentId, Cx, FileRef, Owner, Refusal};
use super::data::{self, AgentRef, Rows};
use super::declare::{Feature, Words};
use super::kernel::Kernel;
use super::seams::converter::{Ask as ConvertAsk, Converter, Down, Reading};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};

/// One of a person's own stored files, as the chat app keeps it: its id
/// there (a UUID), its name, type and size. The name is the person's:
/// untrusted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub size: i64,
}

/// Why a stored file couldn't be reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShelfError {
    /// Not there, or not this person's: the same answer.
    Gone,
    /// This person has no key for the chat app, or it refused theirs.
    NoKey,
    /// Larger than the limit asked for: refused, never cut.
    TooLarge,
    /// The chat app couldn't be reached, or answered with an error.
    Down,
}

/// Whether `s` has the shape of a stored file's id (a UUID): nothing else
/// ever goes into the chat app's path (L-EGR-053).
pub fn is_stored_id(s: &str) -> bool {
    s.len() == 36
        && s.chars().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// The seam to a person's own files (`seams/webui.rs`): always as `owner`,
/// with that person's key, so the chat app itself refuses another's.
pub trait Shelf: Send + Sync {
    /// All of `owner`'s files.
    fn list<'a>(&'a self, owner: &'a str) -> BoxFuture<'a, Result<Vec<Stored>, ShelfError>>;
    /// One of `owner`'s files, by its own record; none if gone or not
    /// theirs.
    fn find<'a>(
        &'a self,
        owner: &'a str,
        id: &'a str,
    ) -> BoxFuture<'a, Result<Option<Stored>, ShelfError>>;
    /// The files attached in one of `owner`'s stored chats, oldest first,
    /// each once, with whether it came with the person's newest message.
    /// Only ids are taken from the chat: what a message says of a file is
    /// the sender's to write (L-UNT-025).
    fn in_chat<'a>(
        &'a self,
        owner: &'a str,
        chat: &'a str,
    ) -> BoxFuture<'a, Result<Vec<(String, bool)>, ShelfError>>;
    /// Adds a file to `owner`'s files in the chat app, to show it there.
    fn put<'a>(
        &'a self,
        owner: &'a str,
        name: &'a str,
        mime: &'a str,
        bytes: Vec<u8>,
    ) -> BoxFuture<'a, Result<Stored, ShelfError>>;
    /// Deletes one of `owner`'s files; one already gone is no error.
    fn delete<'a>(&'a self, owner: &'a str, id: &'a str) -> BoxFuture<'a, Result<(), ShelfError>>;
    /// A file's bytes, at most `limit`.
    fn bytes<'a>(
        &'a self,
        owner: &'a str,
        id: &'a str,
        limit: usize,
    ) -> BoxFuture<'a, Result<Vec<u8>, ShelfError>>;
    /// Whether one of `owner`'s stored chats is still in the chat app
    /// (specs/122 FR-016, FR-017): `Ok(false)` only when the app says it
    /// is gone, or not theirs, while it accepts the person's key; any
    /// other answer is an error, never "gone".
    fn chat_held<'a>(
        &'a self,
        owner: &'a str,
        chat: &'a str,
    ) -> BoxFuture<'a, Result<bool, ShelfError>>;
}

/// No chat app: nothing can be reached.
pub struct NoShelf;

impl Shelf for NoShelf {
    fn list<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<Vec<Stored>, ShelfError>> {
        Box::pin(async { Err(ShelfError::Down) })
    }
    fn find<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
    ) -> BoxFuture<'a, Result<Option<Stored>, ShelfError>> {
        Box::pin(async { Err(ShelfError::Down) })
    }
    fn in_chat<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
    ) -> BoxFuture<'a, Result<Vec<(String, bool)>, ShelfError>> {
        Box::pin(async { Err(ShelfError::Down) })
    }
    fn put<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: &'a str,
        _: Vec<u8>,
    ) -> BoxFuture<'a, Result<Stored, ShelfError>> {
        Box::pin(async { Err(ShelfError::Down) })
    }
    fn delete<'a>(&'a self, _: &'a str, _: &'a str) -> BoxFuture<'a, Result<(), ShelfError>> {
        Box::pin(async { Err(ShelfError::Down) })
    }
    fn bytes<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: usize,
    ) -> BoxFuture<'a, Result<Vec<u8>, ShelfError>> {
        Box::pin(async { Err(ShelfError::Down) })
    }
    fn chat_held<'a>(&'a self, _: &'a str, _: &'a str) -> BoxFuture<'a, Result<bool, ShelfError>> {
        Box::pin(async { Err(ShelfError::Down) })
    }
}

/// The chat app's file item for a stored file: what shows it as a file
/// under a message.
pub fn file_item(f: &Stored) -> Value {
    json!({"type": "file", "id": f.id, "url": f.id, "name": f.name, "size": f.size,
        "content_type": f.mime, "meta": {"content_type": f.mime}})
}

/// The files a feature can provide (contract §9): their bytes by the
/// feature's own key, read as the reference's owner.
pub trait FileSource: Sync {
    fn bytes<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        key: &'a str,
    ) -> BoxFuture<'a, Result<Vec<u8>, Refusal>>;
}

/// What a reference says of its file: never its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    /// The feature that issued it.
    pub feature: String,
    pub name: String,
    pub mime: String,
    pub size: i64,
}

/// A file a feature hands an agent a reference to.
pub struct NewFile<'b> {
    /// The feature's own key for it.
    pub key: &'b str,
    pub name: &'b str,
    pub mime: &'b str,
    pub size: i64,
    /// The person's own stored file it is, if it is one (a UUID): only
    /// such a reference can be attached to a reply.
    pub stored: Option<&'b str>,
}

const NO_SOURCE: Words = Words::new("This feature provides no files.");
const NOT_AN_AGENT: Words = Words::new("A file reference is issued to an agent.");
const BAD_FILE: Words = Words::new("A file's key, name and type must be short and plain.");
const NO_SHELF: Words = Words::new("This feature doesn't reach the person's own files.");
const NO_DISK: Words = Words::new("sesh couldn't reach where it keeps files; try again later.");
const BAD_BLOB: Words = Words::new("A file's id must be one short name.");

/// A feature's handle on file references, in its action's transaction.
pub struct Files<'a> {
    k: &'a Kernel,
    f: &'static Feature,
    owner: &'a Owner,
    actor: &'a Actor,
    rows: Rows<'a>,
    now: i64,
    /// The transaction this handle is in, for the context of the feature
    /// that keeps a file's bytes.
    within: super::cx::Within<'a>,
}

impl<'a> Files<'a> {
    pub(crate) fn new(f: &'static Feature, within: super::cx::Within<'a>) -> Self {
        let (k, owner, actor, rows, now) = within.parts();
        Files {
            k,
            f,
            owner,
            actor,
            rows,
            now,
            within,
        }
    }

    fn agent(&self) -> Option<&AgentId> {
        match self.actor {
            Actor::Agent { agent, .. } => Some(agent),
            _ => None,
        }
    }

    /// A reference to one of this feature's own files, for the calling
    /// agent: 32 characters, unguessable, expiring.
    pub async fn issue(&self, file: NewFile<'_>) -> Result<FileRef, Refusal> {
        if self.f.keeps.files.is_none() {
            return Err(Refusal::Invalid(NO_SOURCE));
        }
        let Some(agent) = self.agent() else {
            return Err(Refusal::Invalid(NOT_AN_AGENT));
        };
        if file.key.is_empty()
            || file.key.len() > 500
            || file.name.chars().count() > 255
            || file.mime.len() > 100
            || file.size < 0
            || file.stored.is_some_and(|s| !is_stored_id(s))
        {
            return Err(Refusal::Invalid(BAD_FILE));
        }
        let id = sesh_core::util::random_hex(16).map_err(|_| Refusal::Invalid(BAD_FILE))?;
        let expires = self.now + self.k.settings.ref_ttl_secs;
        self.rows
            .execute(
                "INSERT INTO file_refs (id, owner, agent, feature, key, name, mime, size, \
                 stored, created_at, expires_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
                &[
                    &id,
                    &self.owner.as_str(),
                    agent,
                    &self.f.id,
                    &file.key,
                    &file.name,
                    &file.mime,
                    &file.size,
                    &file.stored,
                    &self.now,
                    &expires,
                ],
            )
            .await?;
        Ok(FileRef(id))
    }

    /// The reference's row, if it is the calling agent's, of this owner,
    /// and live. Any other answers exactly as one that never was.
    async fn find(&self, r: &str) -> Result<(String, String, FileInfo), Refusal> {
        let Some(agent) = self.agent() else {
            return Err(Refusal::NotFound);
        };
        let row = self
            .rows
            .query_opt(
                "SELECT feature, key, name, mime, size FROM file_refs \
                 WHERE id = $1 AND agent = $2 AND expires_at > $3",
                &[&r, agent, &self.now],
            )
            .await?
            .ok_or(Refusal::NotFound)?;
        let feature: String = data::col(&row, "feature")?;
        let key: String = data::col(&row, "key")?;
        Ok((
            feature.clone(),
            key,
            FileInfo {
                feature,
                name: data::col(&row, "name")?,
                mime: data::col(&row, "mime")?,
                size: data::col(&row, "size")?,
            },
        ))
    }

    /// What reference `r` names, for the agent it was issued to.
    pub async fn resolve(&self, r: &str) -> Result<FileInfo, Refusal> {
        Ok(self.find(r).await?.2)
    }

    /// The feature's own key for reference `r`, if this feature issued it
    /// (to the calling agent, for this owner); none for another's.
    pub async fn own_key(&self, r: &str) -> Result<Option<String>, Refusal> {
        match self.find(r).await {
            Ok((feature, key, _)) => Ok((feature == self.f.id).then_some(key)),
            Err(Refusal::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The bytes of the file `r` names, from the feature that issued it,
    /// read as this owner.
    pub async fn bytes(&self, r: &str) -> Result<Vec<u8>, Refusal> {
        let (feature, key, _) = self.find(r).await?;
        let source = self
            .k
            .registry
            .iter()
            .copied()
            .find(|f| f.id == feature)
            .ok_or(Refusal::NotFound)?;
        let files = source.keeps.files.ok_or(Refusal::NotFound)?;
        let mut cx = self.within.cx(source);
        files.bytes(&mut cx, &key).await
    }
}

impl Files<'_> {
    /// The shelf, for a feature that declares it, and no outside call
    /// while the handler holds rows it changed (contract §4).
    fn shelf(&self) -> Result<&dyn Shelf, Refusal> {
        if !self.f.keeps.shelf {
            return Err(Refusal::Invalid(NO_SHELF));
        }
        super::cx::not_holding(&self.rows, "a call to the person's files");
        Ok(self.k.seams.shelf.as_ref())
    }

    /// All of this owner's stored files.
    pub async fn stored(&self) -> Result<Result<Vec<Stored>, ShelfError>, Refusal> {
        Ok(self.shelf()?.list(self.owner.as_str()).await)
    }

    /// One of this owner's stored files; none if gone or not theirs.
    pub async fn find_stored(
        &self,
        id: &str,
    ) -> Result<Result<Option<Stored>, ShelfError>, Refusal> {
        if !is_stored_id(id) {
            return Ok(Ok(None));
        }
        Ok(self.shelf()?.find(self.owner.as_str(), id).await)
    }

    /// The ids of the files in one of this owner's stored chats, with
    /// whether each came with their newest message.
    pub async fn in_chat(
        &self,
        chat: &str,
    ) -> Result<Result<Vec<(String, bool)>, ShelfError>, Refusal> {
        Ok(self.shelf()?.in_chat(self.owner.as_str(), chat).await)
    }

    /// Puts a copy of a file among this owner's files in the chat app,
    /// to show it there.
    pub async fn show(
        &self,
        name: &str,
        mime: &str,
        bytes: Vec<u8>,
    ) -> Result<Result<Stored, ShelfError>, Refusal> {
        Ok(self
            .shelf()?
            .put(self.owner.as_str(), name, mime, bytes)
            .await)
    }

    /// Deletes one of this owner's stored files.
    pub async fn delete_stored(&self, id: &str) -> Result<Result<(), ShelfError>, Refusal> {
        if !is_stored_id(id) {
            return Ok(Ok(()));
        }
        Ok(self.shelf()?.delete(self.owner.as_str(), id).await)
    }

    /// A stored file's bytes, at most `limit`.
    pub async fn stored_bytes(
        &self,
        id: &str,
        limit: usize,
    ) -> Result<Result<Vec<u8>, ShelfError>, Refusal> {
        if !is_stored_id(id) {
            return Ok(Err(ShelfError::Gone));
        }
        Ok(self.shelf()?.bytes(self.owner.as_str(), id, limit).await)
    }

    /// The converter, for a feature that keeps the person's files, and
    /// no outside call while the handler holds rows it changed.
    fn converter(&self) -> Result<&dyn Converter, Refusal> {
        if !self.f.keeps.shelf {
            return Err(Refusal::Invalid(NO_SHELF));
        }
        super::cx::not_holding(&self.rows, "a call to the converter");
        Ok(self.k.seams.converter.as_ref())
    }

    /// What the converter reads in a file's bytes (specs/106).
    pub async fn read_bytes(
        &self,
        bytes: &[u8],
        ask: ConvertAsk<'_>,
    ) -> Result<Result<Reading, Down>, Refusal> {
        Ok(self.converter()?.read(bytes, ask).await)
    }

    /// A picture's bytes without their location; `Ok(None)` when that
    /// can't be done for certain.
    pub async fn strip(
        &self,
        bytes: &[u8],
        kind: &str,
    ) -> Result<Result<Option<Vec<u8>>, Down>, Refusal> {
        Ok(self.converter()?.strip(bytes, kind).await)
    }

    /// The volume, for a feature that declares `shelf`; the owner is
    /// always the transaction's (specs/106, ADR 0102).
    fn blobs(&self) -> Result<&super::blobs::Blobs, Refusal> {
        if !self.f.keeps.shelf {
            return Err(Refusal::Invalid(NO_SHELF));
        }
        Ok(self.k.seams.blobs.as_ref())
    }

    /// Keeps `bytes` as this owner's file `id`.
    pub async fn save_bytes(&self, id: &str, bytes: &[u8]) -> Result<(), Refusal> {
        self.blobs()?
            .save(self.owner.as_str(), id, bytes.to_vec())
            .await
            .map_err(blob_refusal)
    }

    /// This owner's file `id`'s bytes, if they are kept.
    pub async fn load_bytes(&self, id: &str) -> Result<Option<Vec<u8>>, Refusal> {
        self.blobs()?
            .load(self.owner.as_str(), id)
            .await
            .map_err(blob_refusal)
    }

    /// Removes this owner's file `id`'s bytes.
    pub async fn drop_bytes(&self, id: &str) -> Result<(), Refusal> {
        self.blobs()?
            .drop_one(self.owner.as_str(), id)
            .await
            .map_err(blob_refusal)
    }

    /// The ids of this owner's kept bytes, each with its age in seconds.
    pub async fn saved_ids(&self) -> Result<Vec<(String, u64)>, Refusal> {
        self.blobs()?
            .ids(self.owner.as_str())
            .await
            .map_err(blob_refusal)
    }
}

fn blob_refusal(e: super::blobs::BlobError) -> Refusal {
    match e {
        super::blobs::BlobError::BadId => Refusal::Invalid(BAD_BLOB),
        _ => Refusal::Unavailable(NO_DISK),
    }
}

impl Kernel {
    /// The chat app's file items for `run`'s attachments, each stored file
    /// once, in the order they were handed over: only a reference to one
    /// of the owner's stored files, issued to the run's agent (L-FIL-013).
    pub async fn attachments(&self, owner: &Owner, run: super::cx::RunId) -> Vec<Value> {
        let refs: Vec<String> = self
            .deliveries(owner, run)
            .await
            .into_iter()
            .filter(|d| d.kind == super::effects::DeliveryKind::Attach)
            .map(|d| d.key)
            .collect();
        if refs.is_empty() {
            return vec![];
        }
        let Some(r) = self.run_by_id(owner, run).await.ok().flatten() else {
            return vec![];
        };
        let (agent, wanted) = (r.agent.0.clone(), refs.clone());
        let rows = self
            .in_tx(owner, |rows| {
                Box::pin(async move {
                    rows.query(
                        "SELECT id, stored, name, mime, size FROM file_refs \
                         WHERE id = ANY($1) AND agent = $2 AND stored IS NOT NULL",
                        &[&wanted, &AgentRef(&agent)],
                    )
                    .await
                })
            })
            .await
            .unwrap_or_default();
        let mut out: Vec<Value> = vec![];
        for key in refs {
            let Some(r) = rows.iter().find(|r| r.get::<_, String>("id") == key) else {
                continue;
            };
            let f = Stored {
                id: r.get("stored"),
                name: r.get("name"),
                mime: r.get("mime"),
                size: r.get("size"),
            };
            if !out.iter().any(|o| o["id"] == f.id.as_str()) {
                out.push(file_item(&f));
            }
        }
        out
    }
}

impl Kernel {
    /// Deletes references past their time, across owners: housekeeping.
    pub async fn files_sweep(&self) -> Result<u64, data::Error> {
        let mut conn = self.pool.sweep().await?;
        let tx = conn.begin(data::Scope::all_owners()).await?;
        let n = tx
            .rows()
            .execute(
                "DELETE FROM file_refs WHERE expires_at <= $1",
                &[&self.now()],
            )
            .await?;
        tx.commit().await?;
        Ok(n)
    }
}
