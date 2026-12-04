//! File references (specs/037 contract §9; ADR 0043 d8; specs/005 R5,
//! specs/010 R9): opaque ids the core issues to one agent for one file,
//! so a script can hand it on without the bytes ever entering model
//! context. The core keeps a reference's id, owner, agent, expiry, name,
//! type and size, and which feature issued it with that feature's own key
//! (`file_refs`, under the owner policy). A feature that can provide files
//! declares a [`FileSource`]; a handler that takes a reference asks
//! `cx.files`, which checks the agent and the owner and asks the feature
//! that issued it. Nothing here matches on a source.

use super::cx::{Actor, AgentId, Cx, FileRef, Owner, Refusal};
use super::data::{self, Rows};
use super::declare::{Feature, Words};
use super::kernel::Kernel;
use futures_util::future::BoxFuture;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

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
}

const NO_SOURCE: Words = Words::new("This feature provides no files.");
const NOT_AN_AGENT: Words = Words::new("A file reference is issued to an agent.");
const BAD_FILE: Words = Words::new("A file's key, name and type must be short and plain.");

/// A feature's handle on file references, in its action's transaction.
pub struct Files<'a> {
    k: &'a Kernel,
    f: &'static Feature,
    owner: &'a Owner,
    actor: &'a Actor,
    rows: Rows<'a>,
    now: i64,
    added: Arc<AtomicBool>,
}

impl<'a> Files<'a> {
    pub(in crate::core) fn new(
        k: &'a Kernel,
        f: &'static Feature,
        owner: &'a Owner,
        actor: &'a Actor,
        rows: Rows<'a>,
        now: i64,
        added: Arc<AtomicBool>,
    ) -> Self {
        Files {
            k,
            f,
            owner,
            actor,
            rows,
            now,
            added,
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
        if self.f.files.is_none() {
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
        {
            return Err(Refusal::Invalid(BAD_FILE));
        }
        let id = sesh_core::util::random_hex(16).map_err(|_| Refusal::Invalid(BAD_FILE))?;
        let expires = self.now + self.k.settings.ref_ttl_secs;
        self.rows
            .execute(
                "INSERT INTO file_refs (id, owner, agent, feature, key, name, mime, size, \
                 created_at, expires_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                &[
                    &id,
                    &self.owner.as_str(),
                    &agent.0,
                    &self.f.id,
                    &file.key,
                    &file.name,
                    &file.mime,
                    &file.size,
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
                &[&r, &agent.0, &self.now],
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
        let files = source.files.ok_or(Refusal::NotFound)?;
        let mut cx = Cx::new(
            self.k,
            source,
            self.owner,
            self.actor,
            self.rows,
            self.now,
            self.added.clone(),
        );
        files.bytes(&mut cx, &key).await
    }
}

impl Kernel {
    /// Deletes references past their time, across owners: housekeeping.
    pub async fn files_sweep(&self) -> Result<u64, data::Error> {
        let mut conn = self.pool.conn().await?;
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
