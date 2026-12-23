//! Each person's folder (specs/108, ADR 0104): a volume per person, at
//! `<root>/<digest>`, holding a git repository for its text folders and
//! `files/` for files' bytes. Only the core names a path on disk; a
//! feature reaches the folder through `cx.folder()`, bound to the
//! transaction's owner and to the top folders it declares
//! (`Feature::folders`). No path comes from an argument but the one
//! relative to a declared top folder, checked before the disk
//! ([`paths::check`]).
//!
//! A change is written down before the disk ([`intents`]): a started
//! record, committed on its own; then the objects and the branch; then,
//! in the action's transaction, the record settled, the version noted
//! and the file put in the index. A restart finds a started record and
//! finishes or fails it by what the folder holds ([`recover`]).
//!
//! What a file says was written by people or agents: data, never an
//! instruction (constitution VI). No path or text goes in a table but the
//! index, in a log or in the audit.

pub mod git;
pub mod intents;
pub mod paths;

use super::cx::{Actor, Owner, Refusal, RunOf};
use super::data::{self, Rows};
use super::declare::{Feature, FolderDecl, Words};
use super::kernel::Kernel;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The volumes: one folder a person under `root`.
pub struct Folders {
    root: Option<PathBuf>,
    /// A person's volume must be there already (a mounted volume), or it
    /// is refused; a test's are made as needed.
    mounted: bool,
    locks: std::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

pub(in crate::core) const NO_VOLUME: Words =
    Words::new("The person's folder isn't available right now; nothing was changed.");
pub(in crate::core) const UNWRITABLE: Words =
    Words::new("The person's folder can't be written (it may be full); nothing was changed.");
const STALE: Words = Words::new(
    "The file changed since you read it, so nothing was changed. Read it again and make the change on what it says now.",
);
const EXISTS: Words = Words::new("There is a file of that name already; nothing was changed.");
const UNDECLARED: Words = Words::new("That folder isn't one this can reach.");
const NOT_THERE: Words = Words::new("The file doesn't say that; nothing was forgotten.");
const NO_TOPICS: Words = Words::new("That folder isn't one a topic has.");
const BAD_TOPIC: Words =
    Words::new("A topic's name is lower-case letters, digits and '-', at most 40.");

/// `text` taken out of `t`: a whole line with its line end first, then
/// anywhere else it stands.
pub fn without(t: &str, text: &str) -> String {
    t.replace(&format!("{text}\n"), "").replace(text, "")
}

const FIND_MISSING: Words =
    Words::new("find isn't in the file; nothing was changed. Read the file again.");
const FIND_MANY: Words = Words::new(
    "find appears more than once in the file; nothing was changed. Include more of the text around it.",
);

/// `text` with `find` replaced by `by`, if `find` appears exactly once
/// (FR-004): the one edit an agent makes to a file that exists.
pub fn replaced(text: &str, find: &str, by: &str) -> Result<String, Refusal> {
    match text.matches(find).count() {
        0 => Err(Refusal::Invalid(FIND_MISSING)),
        1 => Ok(text.replacen(find, by, 1)),
        _ => Err(Refusal::Invalid(FIND_MANY)),
    }
}

impl Folders {
    /// Volumes mounted under `root`: a person's must be there.
    pub fn mounted(root: impl Into<PathBuf>) -> Folders {
        Folders {
            root: Some(root.into()),
            mounted: true,
            locks: Default::default(),
        }
    }

    /// Folders under `root`, made as needed (a test's).
    pub fn at(root: impl Into<PathBuf>) -> Folders {
        Folders {
            root: Some(root.into()),
            mounted: false,
            locks: Default::default(),
        }
    }

    /// No volume: every call is refused.
    pub fn none() -> Folders {
        Folders {
            root: None,
            mounted: false,
            locks: Default::default(),
        }
    }

    /// `owner`'s volume, if it can be used.
    pub fn volume(&self, owner: &str) -> Result<PathBuf, Refusal> {
        let root = self.root.as_ref().ok_or(Refusal::Unavailable(NO_VOLUME))?;
        if owner.is_empty() {
            return Err(Refusal::NotFound);
        }
        let v = root.join(super::blobs::owner_folder(owner));
        if !v.is_dir() {
            if self.mounted {
                return Err(Refusal::Unavailable(NO_VOLUME));
            }
            std::fs::create_dir_all(&v).map_err(|_| Refusal::Unavailable(UNWRITABLE))?;
        }
        Ok(v)
    }

    /// One change at a time in a person's folder.
    fn lock(&self, owner: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut m = self.locks.lock().unwrap_or_else(|p| p.into_inner());
        m.entry(owner.to_string()).or_default().clone()
    }
}

/// `f` on `owner`'s repository, off the async threads.
async fn on_repo<T: Send + 'static>(
    volume: PathBuf,
    f: impl FnOnce(&git::Repo) -> Result<T, git::GitError> + Send + 'static,
) -> Result<T, git::GitError> {
    tokio::task::spawn_blocking(move || {
        let repo = git::Repo::open(&volume)?;
        f(&repo)
    })
    .await
    .unwrap_or(Err(git::GitError::Disk))
}

fn git_refusal(e: git::GitError) -> Refusal {
    match e {
        git::GitError::Moved => Refusal::Conflict(STALE),
        git::GitError::Disk => Refusal::Unavailable(UNWRITABLE),
    }
}

/// A file's text and its version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub text: String,
    pub version: String,
}

/// A file in a top folder: its path (relative to the top folder), its
/// version and when it last changed (0 if no record says).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub path: String,
    pub version: String,
    pub at: i64,
}

/// A version of a file, newest first: who made it and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Was {
    pub version: String,
    pub at: i64,
    /// The agent's id, if an agent made it.
    pub agent: Option<String>,
    /// `chat`, `schedule`, `job`, `card`, `operator` or `core`.
    pub place: String,
}

/// One file to write: its path relative to `top`, the version it was
/// read at (`None` for a new file) and its new text.
#[derive(Debug, Clone)]
pub struct Write<'b> {
    pub top: &'b str,
    pub path: &'b str,
    pub from: Option<&'b str>,
    pub text: &'b str,
    /// The topic whose folder it is in (`topics/<slug>/<top>/…`); `None`
    /// is the handle's own place: the person's top folder, or the topic
    /// of [`Folder::within`]. So one change can write the person's file
    /// and a topic's.
    pub topic: Option<&'b str>,
}

/// The core's handle on a person's folder, for one feature's action.
pub struct Folder<'a> {
    k: &'a Kernel,
    f: &'static Feature,
    owner: &'a Owner,
    actor: &'a Actor,
    run: Option<&'a RunOf>,
    rows: Rows<'a>,
    now: i64,
    added: Arc<AtomicBool>,
    /// The topic this handle is in (`topics/<slug>/`), if it is in one.
    topic: Option<String>,
}

/// Who and where a change is made, as a version and a commit say it.
fn who_where(actor: &Actor, run: Option<&RunOf>) -> (Option<String>, &'static str) {
    match actor {
        Actor::Agent { agent, .. } => (
            Some(agent.0.clone()),
            run.map_or(super::runs::SourceKind::Chat.as_str(), |r| r.kind.as_str()),
        ),
        Actor::Person { .. } => (None, "card"),
        Actor::Operator { .. } => (None, "operator"),
        Actor::Core { .. } => (None, "core"),
    }
}

/// A commit's fixed message: the action, who, where; never a path or
/// text.
fn message(action: &str, actor: &Actor, place: &str) -> String {
    let who = match actor {
        Actor::Agent { .. } => "agent",
        Actor::Person { .. } => "person",
        Actor::Operator { .. } => "operator",
        Actor::Core { .. } => "sesh",
    };
    format!("{action} by {who} in {place}")
}

impl<'a> Folder<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::core) fn new(
        k: &'a Kernel,
        f: &'static Feature,
        owner: &'a Owner,
        actor: &'a Actor,
        run: Option<&'a RunOf>,
        rows: Rows<'a>,
        now: i64,
        added: Arc<AtomicBool>,
    ) -> Self {
        Folder {
            k,
            f,
            owner,
            actor,
            run,
            rows,
            now,
            added,
            topic: None,
        }
    }

    /// This handle in topic `slug`: the same top folders, under
    /// `topics/<slug>/` (specs/108 FR-072). Only a top folder declared
    /// for topics is reached there.
    pub fn within(mut self, slug: &str) -> Result<Self, Refusal> {
        if !paths::topic_ok(slug) {
            return Err(Refusal::Invalid(BAD_TOPIC));
        }
        self.topic = Some(slug.to_string());
        Ok(self)
    }

    /// The topics that hold a file of this feature's, by name.
    pub async fn topics(&self) -> Result<Vec<String>, Refusal> {
        let files = on_repo(self.volume()?, |r| r.files())
            .await
            .map_err(git_refusal)?;
        let mut out: Vec<String> = files
            .keys()
            .filter_map(|p| {
                let (slug, rest) = paths::split_topic(p)?;
                let top = rest.split_once('/')?.0;
                self.f
                    .folders
                    .iter()
                    .any(|d| d.topics && d.top == top)
                    .then(|| slug.to_string())
            })
            .collect();
        out.dedup();
        Ok(out)
    }

    fn decl_in(&self, topic: Option<&str>, top: &str) -> Result<&'static FolderDecl, Refusal> {
        let d = self
            .f
            .folders
            .iter()
            .find(|d| d.top == top)
            .ok_or(Refusal::Invalid(UNDECLARED))?;
        match topic {
            Some(_) if !d.topics => Err(Refusal::Invalid(NO_TOPICS)),
            Some(s) if !paths::topic_ok(s) => Err(Refusal::Invalid(BAD_TOPIC)),
            _ => Ok(d),
        }
    }

    fn decl(&self, top: &str) -> Result<&'static FolderDecl, Refusal> {
        self.decl_in(self.topic.as_deref(), top)
    }

    fn path_in(&self, topic: Option<&str>, top: &str, rel: &str) -> Result<String, Refusal> {
        self.decl_in(topic, top)?;
        let p = paths::check(top, rel).map_err(|e| Refusal::Invalid(Words::new(e.words())))?;
        Ok(paths::placed(topic, &p))
    }

    fn path(&self, top: &str, rel: &str) -> Result<String, Refusal> {
        self.path_in(self.topic.as_deref(), top, rel)
    }

    fn volume(&self) -> Result<PathBuf, Refusal> {
        self.k.seams.folders.volume(self.owner.as_str())
    }

    /// `rel`'s text and version, under top folder `top`.
    pub async fn read(&self, top: &str, rel: &str) -> Result<Option<Text>, Refusal> {
        let path = self.path(top, rel)?;
        let found = on_repo(self.volume()?, move |r| r.read(&path))
            .await
            .map_err(git_refusal)?;
        Ok(found.map(|(t, v)| Text {
            text: String::from_utf8_lossy(&t).into_owned(),
            version: v,
        }))
    }

    /// Every file under `top`, newest change first.
    pub async fn list(&self, top: &str) -> Result<Vec<Listed>, Refusal> {
        self.decl(top)?;
        let prefix = paths::placed(self.topic.as_deref(), &format!("{top}/"));
        let files = on_repo(self.volume()?, |r| r.files())
            .await
            .map_err(git_refusal)?;
        let mut out: Vec<Listed> = files
            .into_iter()
            .filter_map(|(p, v)| {
                p.strip_prefix(&prefix).map(|rel| Listed {
                    path: rel.to_string(),
                    version: v,
                    at: 0,
                })
            })
            .collect();
        if out.is_empty() {
            return Ok(out);
        }
        let digests: Vec<String> = out
            .iter()
            .map(|l| paths::digest(&format!("{prefix}{}", l.path)))
            .collect();
        let rows = self
            .rows
            .query(
                "SELECT path_digest, max(at) AS at FROM folder_versions \
                 WHERE path_digest = ANY($1) GROUP BY path_digest",
                &[&digests],
            )
            .await?;
        let mut when: HashMap<String, i64> = HashMap::new();
        for r in &rows {
            when.insert(data::col(r, "path_digest")?, data::col(r, "at")?);
        }
        for (l, d) in out.iter_mut().zip(&digests) {
            l.at = when.get(d).copied().unwrap_or(0);
        }
        out.sort_by(|a, b| b.at.cmp(&a.at).then(a.path.cmp(&b.path)));
        Ok(out)
    }

    /// `rel`'s versions, newest first, with who made each and where.
    pub async fn versions(&self, top: &str, rel: &str) -> Result<Vec<Was>, Refusal> {
        let path = self.path(top, rel)?;
        let digest = paths::digest(&path);
        let rows = self
            .rows
            .query(
                "SELECT version, at, agent::text AS agent, place FROM folder_versions \
                 WHERE path_digest = $1 ORDER BY at DESC, id DESC",
                &[&digest],
            )
            .await?;
        let mut out = vec![];
        for r in &rows {
            out.push(Was {
                version: data::col(r, "version")?,
                at: data::col(r, "at")?,
                agent: data::col(r, "agent")?,
                place: data::col(r, "place")?,
            });
        }
        Ok(out)
    }

    /// A version's text, if it is one of `rel`'s.
    pub async fn version_text(
        &self,
        top: &str,
        rel: &str,
        version: &str,
    ) -> Result<Option<String>, Refusal> {
        let path = self.path(top, rel)?;
        if !self
            .versions(top, rel)
            .await?
            .iter()
            .any(|w| w.version == version)
        {
            return Ok(None);
        }
        let v = version.to_string();
        let _ = path;
        Ok(on_repo(self.volume()?, move |r| r.blob(&v))
            .await
            .map_err(git_refusal)?
            .map(|t| String::from_utf8_lossy(&t).into_owned()))
    }

    /// Writes `writes` as one change named `action` (lower-case words):
    /// each new file must not exist, each other must still be at the
    /// version it was read at. Recorded before the disk, settled, noted
    /// and indexed in this transaction after. Each file's new version.
    pub async fn write(&self, action: &str, writes: &[Write<'_>]) -> Result<Vec<String>, Refusal> {
        let mut paths_ = vec![];
        for w in writes {
            let topic = w.topic.or(self.topic.as_deref());
            paths_.push((self.path_in(topic, w.top, w.path)?, w));
        }
        let volume = self.volume()?;
        let lock = self.k.seams.folders.lock(self.owner.as_str());
        let _held = lock.lock().await;
        // What is there now.
        let (tip, files) = on_repo(volume.clone(), |r| Ok((r.tip()?, r.files()?)))
            .await
            .map_err(git_refusal)?;
        for (p, w) in &paths_ {
            match (w.from, files.get(p)) {
                (None, Some(_)) => return Err(Refusal::Conflict(EXISTS)),
                (Some(_), None) => return Err(Refusal::NotFound),
                (Some(a), Some(b)) if a != b => return Err(Refusal::Conflict(STALE)),
                _ => {}
            }
        }
        // Written down first, on its own.
        let planned: Vec<intents::Planned> = paths_
            .iter()
            .map(|(p, w)| intents::Planned {
                feature: self.f.id.to_string(),
                top: w.top.to_string(),
                digest: paths::digest(p),
                from: w.from.map(String::from),
                to: Some(git::blob_id(w.text.as_bytes())),
                action: action.to_string(),
            })
            .collect();
        let now = self.now;
        let ids = self
            .k
            .in_tx(self.owner, |rows| {
                Box::pin(async move { intents::start(&rows, &planned, now).await })
            })
            .await
            .map_err(Refusal::Data)?;
        let (_, place) = who_where(self.actor, self.run);
        let msg = message(action, self.actor, place);
        let changes: Vec<(String, Option<Vec<u8>>)> = paths_
            .iter()
            .map(|(p, w)| (p.clone(), Some(w.text.as_bytes().to_vec())))
            .collect();
        let at = self.now;
        let done = on_repo(volume, move |r| {
            r.commit(tip.as_deref(), &changes, &msg, at)
        })
        .await;
        let written = match done {
            Ok((_, written)) => written,
            Err(e) => {
                let ids2 = ids.clone();
                let _ = self
                    .k
                    .in_tx(self.owner, |rows| {
                        Box::pin(async move { intents::fail(&rows, &ids2, now).await })
                    })
                    .await;
                return Err(git_refusal(e));
            }
        };
        // Settled, noted and indexed with the action.
        intents::settle(&self.rows, &ids, self.now).await?;
        let mut versions = vec![];
        for ((p, w), (_, v)) in paths_.iter().zip(&written) {
            self.noted(p, v).await?;
            let topic = w.topic.or(self.topic.as_deref());
            self.indexed(w.top, &paths::reference(topic, w.path), w.text)
                .await?;
            versions.push(v.clone());
        }
        Ok(versions)
    }

    /// Takes `rel` out of the folder as one change named `action`,
    /// recorded before the disk like any change and out of the index
    /// with it. Its earlier versions stay in the history. `false` when
    /// there was no such file (nothing is recorded).
    pub async fn remove(&self, action: &str, top: &str, rel: &str) -> Result<bool, Refusal> {
        let decl = self.decl(top)?;
        let path = self.path(top, rel)?;
        let volume = self.volume()?;
        let lock = self.k.seams.folders.lock(self.owner.as_str());
        let _held = lock.lock().await;
        let (tip, files) = on_repo(volume.clone(), |r| Ok((r.tip()?, r.files()?)))
            .await
            .map_err(git_refusal)?;
        let Some(from) = files.get(&path).cloned() else {
            return Ok(false);
        };
        let planned = vec![intents::Planned {
            feature: self.f.id.to_string(),
            top: top.to_string(),
            digest: paths::digest(&path),
            from: Some(from),
            to: None,
            action: action.to_string(),
        }];
        let now = self.now;
        let ids = self
            .k
            .in_tx(self.owner, |rows| {
                Box::pin(async move { intents::start(&rows, &planned, now).await })
            })
            .await
            .map_err(Refusal::Data)?;
        let (_, place) = who_where(self.actor, self.run);
        let msg = message(action, self.actor, place);
        let done = on_repo(volume, move |r| {
            r.commit(tip.as_deref(), &[(path, None)], &msg, now)
        })
        .await;
        if let Err(e) = done {
            let ids2 = ids.clone();
            let _ = self
                .k
                .in_tx(self.owner, |rows| {
                    Box::pin(async move { intents::fail(&rows, &ids2, now).await })
                })
                .await;
            return Err(git_refusal(e));
        }
        intents::settle(&self.rows, &ids, self.now).await?;
        if let Some(kind) = decl.kind {
            super::index::Index::new(
                self.k,
                self.f,
                self.rows,
                self.now,
                self.added.clone(),
                None,
            )
            .remove(kind, &paths::reference(self.topic.as_deref(), rel))
            .await?;
        }
        Ok(true)
    }

    /// The text of `version`, if a change of this feature under `top`
    /// wrote it: what a file said at a version its feature kept, whether
    /// or not the file is still there. Another feature's version, another
    /// folder's and another person's all answer `None`.
    pub async fn kept(&self, top: &str, version: &str) -> Result<Option<String>, Refusal> {
        self.decl(top)?;
        if version.len() != 40 || !version.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(None);
        }
        let wrote = self
            .rows
            .query_opt(
                "SELECT 1 FROM folder_changes WHERE feature = $1 AND top = $2 \
                 AND to_version = $3 AND state = 'done' LIMIT 1",
                &[&self.f.id, &top, &version],
            )
            .await?;
        if wrote.is_none() {
            return Ok(None);
        }
        let v = version.to_string();
        Ok(on_repo(self.volume()?, move |r| r.blob(&v))
            .await
            .map_err(git_refusal)?
            .map(|t| String::from_utf8_lossy(&t).into_owned()))
    }

    /// Notes who made version `v` of `path`, and where.
    async fn noted(&self, path: &str, v: &str) -> Result<(), Refusal> {
        let (agent, place) = who_where(self.actor, self.run);
        let run = self.run.map(|r| r.id.0);
        self.rows
            .execute(
                "INSERT INTO folder_versions (owner, path_digest, version, agent, place, run, at) \
                 VALUES ($1, $2, $3, $4::text::uuid, $5, $6, $7)",
                &[
                    &self.owner.as_str(),
                    &paths::digest(path),
                    &v,
                    &agent,
                    &place,
                    &run,
                    &self.now,
                ],
            )
            .await?;
        Ok(())
    }

    /// Puts the file with reference `rel` ([`paths::reference`]) in the
    /// index under its folder's kind, if it has one.
    async fn indexed(&self, top: &str, rel: &str, text: &str) -> Result<(), Refusal> {
        put_index(
            self.k,
            self.f,
            self.rows,
            self.now,
            self.added.clone(),
            top,
            rel,
            text,
        )
        .await
    }

    /// Forgets `text` from `rel` (research R3): a plain edit that takes it
    /// out of the current version and the index. Earlier versions keep it
    /// (owner, 2026-12-22: no history rewrite). `version` is the one the
    /// caller read. The file's new version.
    pub async fn forget(
        &self,
        top: &str,
        rel: &str,
        version: &str,
        text: &str,
    ) -> Result<String, Refusal> {
        if text.trim().is_empty() {
            return Err(Refusal::Invalid(NOT_THERE));
        }
        let now = self.read(top, rel).await?.ok_or(Refusal::NotFound)?;
        if now.version != version {
            return Err(Refusal::Conflict(STALE));
        }
        if !now.text.contains(text) {
            return Err(Refusal::Invalid(NOT_THERE));
        }
        let after = without(&now.text, text);
        let v = self
            .write(
                "forget",
                &[Write {
                    top,
                    path: rel,
                    from: Some(version),
                    text: &after,
                    topic: None,
                }],
            )
            .await?;
        Ok(v[0].clone())
    }
}

/// Puts a folder file in the index under its folder's kind (one item a
/// file, the path its reference), or nothing for a folder with none.
#[allow(clippy::too_many_arguments)]
async fn put_index(
    k: &Kernel,
    f: &'static Feature,
    rows: Rows<'_>,
    now: i64,
    added: Arc<AtomicBool>,
    top: &str,
    // The file's reference: its path under the top folder, its topic
    // first if it is in one.
    rel: &str,
    text: &str,
) -> Result<(), Refusal> {
    let Some(kind) = f.folders.iter().find(|d| d.top == top).and_then(|d| d.kind) else {
        return Ok(());
    };
    let index = super::index::Index::new(k, f, rows, now, added, None);
    index
        .put(super::index::Put {
            kind,
            r#ref: rel,
            // No title: a path alone, as a passage of its own, comes close
            // in meaning to anything (specs/108); the path is the hit's
            // reference and its way to read on.
            title: "",
            fields: serde_json::json!({}),
            body: text,
            ttl: None,
        })
        .await
}

/// Renames topic `old`'s folder to `new` in `owner`'s folder as one
/// change (specs/108 FR-076, research R14): every file of a top folder
/// declared for topics at its new path, with the same version, and
/// nothing left at the old. Recorded before the disk, a file leaving and
/// a file arriving; then settled, each file's versions and its index
/// reference following. `false`, with nothing changed, when the old
/// folder holds no file or the new one holds any.
pub(in crate::core) async fn rename_topic(
    k: &Kernel,
    owner: &Owner,
    old: &str,
    new: &str,
) -> Result<bool, Refusal> {
    if !paths::topic_ok(old) || !paths::topic_ok(new) || old == new {
        return Ok(false);
    }
    let volume = k.seams.folders.volume(owner.as_str())?;
    let lock = k.seams.folders.lock(owner.as_str());
    let _held = lock.lock().await;
    let (tip, files) = on_repo(volume.clone(), |r| Ok((r.tip()?, r.files()?)))
        .await
        .map_err(git_refusal)?;
    let (from, to) = (paths::topic_root(old), paths::topic_root(new));
    if files.keys().any(|p| p.starts_with(&to)) {
        return Ok(false);
    }
    // Each file of a top folder some feature declares for topics.
    let declared = |top: &str| {
        k.registry
            .iter()
            .find(|f| f.folders.iter().any(|d| d.topics && d.top == top))
            .map(|f| f.id)
    };
    let mut moves: Vec<(String, String)> = vec![];
    let mut planned = vec![];
    for (p, v) in &files {
        let Some(rest) = p.strip_prefix(&from) else {
            continue;
        };
        let Some((top, feature)) = rest
            .split_once('/')
            .and_then(|(top, _)| declared(top).map(|f| (top, f)))
        else {
            continue;
        };
        let n = format!("{to}{rest}");
        for (path, was, is) in [(p, Some(v), None), (&n, None, Some(v))] {
            planned.push(intents::Planned {
                feature: feature.to_string(),
                top: top.to_string(),
                digest: paths::digest(path),
                from: was.cloned(),
                to: is.cloned(),
                action: "rename".to_string(),
            });
        }
        moves.push((p.clone(), n));
    }
    if moves.is_empty() {
        return Ok(false);
    }
    let now = k.now();
    let ids = k
        .in_tx(owner, |rows| {
            Box::pin(async move { intents::start(&rows, &planned, now).await })
        })
        .await
        .map_err(Refusal::Data)?;
    let pairs = moves.clone();
    let done = on_repo(volume, move |r| {
        r.rename(tip.as_deref(), &pairs, "rename by sesh in core", now)
    })
    .await;
    if let Err(e) = done {
        let ids2 = ids.clone();
        let _ = k
            .in_tx(owner, |rows| {
                Box::pin(async move { intents::fail(&rows, &ids2, now).await })
            })
            .await;
        return Err(git_refusal(e));
    }
    let kinds: Vec<&'static str> = k
        .registry
        .iter()
        .flat_map(|f| f.folders.iter())
        .filter(|d| d.topics)
        .filter_map(|d| d.kind)
        .collect();
    k.in_tx(owner, |rows| {
        Box::pin(async move {
            intents::settle(&rows, &ids, now).await?;
            for (p, n) in &moves {
                rows.execute(
                    "UPDATE folder_versions SET path_digest = $2 WHERE path_digest = $1",
                    &[&paths::digest(p), &paths::digest(n)],
                )
                .await?;
            }
            for kind in &kinds {
                // Nothing is at the new folder, so nothing of it is
                // rightly in the index; then each item follows its file.
                rows.execute(
                    "DELETE FROM index_items WHERE kind = $1 AND starts_with(ref, $2)",
                    &[kind, &to],
                )
                .await?;
                rows.execute(
                    "UPDATE index_items SET ref = $3 || substr(ref, char_length($2) + 1) \
                     WHERE kind = $1 AND starts_with(ref, $2)",
                    &[kind, &from, &to],
                )
                .await?;
            }
            Ok(())
        })
    })
    .await
    .map_err(Refusal::Data)?;
    Ok(true)
}

/// At start: each change still started is finished, if the folder holds
/// its new version (settled, noted as the core's, indexed), or failed.
/// How many of each.
pub(in crate::core) async fn recover(k: &Kernel) -> Result<(u64, u64), data::Error> {
    let owners: Vec<String> = {
        let mut conn = k.pool.sweep().await?;
        let tx = conn.begin(data::Scope::all_owners()).await?;
        let rows = tx
            .rows()
            .query(
                "SELECT DISTINCT owner FROM folder_changes WHERE state = 'started'",
                &[],
            )
            .await?;
        let mut out = vec![];
        for r in &rows {
            out.push(data::col::<String>(r, "owner")?);
        }
        tx.commit().await?;
        out
    };
    let (mut finished, mut failed) = (0, 0);
    for o in owners {
        let owner = Owner(o);
        let volume = k.seams.folders.volume(owner.as_str()).ok();
        let files = match volume {
            Some(v) => on_repo(v, |r| r.files()).await.ok(),
            None => None,
        };
        let mut conn = k.pool.conn().await?;
        let tx = conn.begin(data::Scope::owner(owner.as_str())?).await?;
        let (fin, fail) = intents::recover_owner(k, tx.rows(), files.as_ref(), k.now()).await?;
        tx.commit().await?;
        finished += fin;
        failed += fail;
    }
    Ok((finished, failed))
}

#[cfg(test)]
mod tests;
