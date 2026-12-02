//! A person's files (specs/028, ADR 0036). The bytes stay in Open WebUI;
//! an [`Entry`] is what the gateway learned about one file: whose it is,
//! Open WebUI's id for it, and what was read from it. An agent knows a
//! file only by the entry's reference, which works for its owner's
//! agents and nobody else's; the owner comes from the agent's token,
//! never from arguments.
//!
//! A file's name, description and text are the person's content, or a
//! model's reading of it: untrusted everywhere (constitution VI).

pub mod block;
pub mod make;
pub mod out;
pub mod read;
pub mod store;

use crate::Gateway;
use crate::webui_chats::RemoteFile;
use sesh_core::util::Locked;
use std::sync::Mutex;
use std::time::Duration;

/// Where a file came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The person sent it in a chat.
    Sent,
    /// An agent made it (slice 2).
    Made,
    /// An agent passed it on from another source (slice 2).
    Passed,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Sent => "sent",
            Origin::Made => "made",
            Origin::Passed => "passed",
        }
    }

    fn of(s: &str) -> Origin {
        match s {
            "made" => Origin::Made,
            "passed" => Origin::Passed,
            _ => Origin::Sent,
        }
    }
}

/// Whether a file has been read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Not read yet.
    Waiting,
    /// Read: its text, or what a model saw in it, is kept.
    Read,
    /// It can't be read; `why` says so. It can still be passed on.
    Unread,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Waiting => "waiting",
            State::Read => "read",
            State::Unread => "unread",
        }
    }

    fn of(s: &str) -> State {
        match s {
            "read" => State::Read,
            "unread" => State::Unread,
            _ => State::Waiting,
        }
    }
}

/// What the gateway keeps about one file.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The reference agents use: opaque, and the owner's only.
    pub r#ref: String,
    pub owner: String,
    /// Open WebUI's id for the file.
    pub webui_id: String,
    pub name: String,
    pub kind: String,
    pub size: u64,
    pub origin: Origin,
    pub state: State,
    /// Why it couldn't be read; the gateway's own words.
    pub why: String,
    pub description: String,
    pub subjects: String,
    pub body: String,
    pub created_at: u64,
}

/// What reading a file gave.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Reading {
    pub description: String,
    pub subjects: String,
    pub body: String,
}

enum Store {
    Postgres {
        db: crate::db::Db,
    },
    /// Unit tests and the eval project.
    Memory {
        entries: Mutex<Vec<Entry>>,
    },
}

pub struct Files {
    store: Store,
    /// Woken when entries may be waiting to be read, and when one was.
    pub wake: tokio::sync::Notify,
    pub done: tokio::sync::Notify,
    /// What each agent wrote and handed over in its current turn.
    pub turns: out::Turns,
    /// Files removed by the age limit since the gateway started.
    pub aged: std::sync::atomic::AtomicU64,
}

const UNAVAILABLE: &str = "the file index is unavailable";
const COLUMNS: &str = "ref, owner, webui_id, name, kind, size, origin, state, why, description, subjects, body, created_at";

fn new_ref() -> String {
    let b = sesh_core::util::random_bytes(16).expect("OS random source");
    format!("f_{}", sesh_core::util::hex(&b))
}

/// Whether `s` has the shape of a file's reference.
pub fn is_ref(s: &str) -> bool {
    s.len() == 34 && s.starts_with("f_") && s[2..].chars().all(|c| c.is_ascii_hexdigit())
}

fn entry(r: &tokio_postgres::Row) -> Entry {
    Entry {
        r#ref: r.get(0),
        owner: r.get(1),
        webui_id: r.get(2),
        name: r.get(3),
        kind: r.get(4),
        size: r.get::<_, i64>(5) as u64,
        origin: Origin::of(r.get(6)),
        state: State::of(r.get(7)),
        why: r.get(8),
        description: r.get(9),
        subjects: r.get(10),
        body: r.get(11),
        created_at: r.get::<_, i64>(12) as u64,
    }
}

fn cut(s: &str, chars: usize) -> String {
    s.chars().take(chars).collect()
}

impl Files {
    pub fn postgres(url: String) -> Self {
        Self::with(Store::Postgres {
            db: crate::db::Db::new(url),
        })
    }

    pub fn memory() -> Self {
        Self::with(Store::Memory {
            entries: Mutex::default(),
        })
    }

    fn with(store: Store) -> Self {
        Files {
            store,
            wake: tokio::sync::Notify::new(),
            done: tokio::sync::Notify::new(),
            turns: out::Turns::default(),
            aged: Default::default(),
        }
    }

    async fn with_client<T>(
        db: &crate::db::Db,
        f: impl AsyncFnOnce(&tokio_postgres::Client) -> Result<T, tokio_postgres::Error>,
    ) -> Result<T, String> {
        let mut guard = db.lock().await.map_err(|_| UNAVAILABLE.to_string())?;
        let r = f(guard.as_ref().expect("client")).await;
        crate::db::Db::done(&mut guard, r).map_err(|e| {
            tracing::warn!("files: {}", e.code().map(|c| c.code()).unwrap_or("io"));
            UNAVAILABLE.to_string()
        })
    }

    /// The owner's entry for one of their files in Open WebUI, made if
    /// there is none yet. `None` when the owner has `max` entries already.
    pub async fn ensure(
        &self,
        owner: &str,
        f: &RemoteFile,
        origin: Origin,
        now: u64,
        max: u32,
    ) -> Result<Option<Entry>, String> {
        let fresh = Entry {
            r#ref: new_ref(),
            owner: owner.into(),
            webui_id: f.id.clone(),
            name: cut(&f.name, 300),
            kind: cut(&f.content_type, 200),
            size: f.size,
            origin,
            state: State::Waiting,
            why: String::new(),
            description: String::new(),
            subjects: String::new(),
            body: String::new(),
            created_at: now,
        };
        match &self.store {
            Store::Memory { entries } => {
                let mut all = entries.locked();
                if let Some(e) = all.iter().find(|e| e.owner == owner && e.webui_id == f.id) {
                    return Ok(Some(e.clone()));
                }
                if all.iter().filter(|e| e.owner == owner).count() as u32 >= max {
                    return Ok(None);
                }
                // A person's entries are in the order they were made, even
                // within one second: each is later than the one before.
                let mut fresh = fresh;
                let last = all
                    .iter()
                    .filter(|e| e.owner == owner)
                    .map(|e| e.created_at)
                    .max();
                fresh.created_at = fresh.created_at.max(last.map_or(0, |t| t + 1));
                all.push(fresh.clone());
                Ok(Some(fresh))
            }
            Store::Postgres { db } => {
                let (size, now, max) = (f.size as i64, now as i64, i64::from(max));
                Self::with_client(db, async |c| {
                    let have = format!("SELECT {COLUMNS} FROM files WHERE owner = $1 AND webui_id = $2");
                    if let Some(r) = c.query_opt(&have, &[&owner, &f.id]).await? {
                        return Ok(Some(entry(&r)));
                    }
                    let n = c
                        .execute(
                            "INSERT INTO files (ref, owner, webui_id, name, kind, size, origin, state, created_at) \
                             SELECT $1, $2, $3, $4, $5, $6, $7, 'waiting', \
                               GREATEST($8, (SELECT COALESCE(max(created_at), 0) + 1 FROM files WHERE owner = $2)) \
                             WHERE (SELECT count(*) FROM files WHERE owner = $2) < $9 \
                             ON CONFLICT (owner, webui_id) DO NOTHING",
                            &[&fresh.r#ref, &owner, &f.id, &fresh.name, &fresh.kind, &size, &origin.as_str(), &now, &max],
                        )
                        .await?;
                    // None when full; else the entry, ours or one made at
                    // the same moment by another turn. Its time is the
                    // database's: later than the person's last entry, so
                    // their files list in the order they were made even
                    // within one second.
                    let _ = n;
                    Ok(c.query_opt(&have, &[&owner, &f.id]).await?.map(|r| entry(&r)))
                })
                .await
            }
        }
    }

    /// The owner's entry for Open WebUI's file `webui_id`, if there is one.
    pub async fn known(&self, owner: &str, webui_id: &str) -> Result<Option<Entry>, String> {
        match &self.store {
            Store::Memory { entries } => Ok(entries
                .locked()
                .iter()
                .find(|e| e.owner == owner && e.webui_id == webui_id)
                .cloned()),
            Store::Postgres { db } => {
                Self::with_client(db, async |c| {
                    let q =
                        format!("SELECT {COLUMNS} FROM files WHERE owner = $1 AND webui_id = $2");
                    Ok(c.query_opt(&q, &[&owner, &webui_id])
                        .await?
                        .map(|r| entry(&r)))
                })
                .await
            }
        }
    }

    /// The owner's entry with this reference. Another person's reference
    /// is as unknown as one that doesn't exist.
    pub async fn get(&self, owner: &str, r#ref: &str) -> Result<Option<Entry>, String> {
        if !is_ref(r#ref) {
            return Ok(None);
        }
        match &self.store {
            Store::Memory { entries } => Ok(entries
                .locked()
                .iter()
                .find(|e| e.owner == owner && e.r#ref == r#ref)
                .cloned()),
            Store::Postgres { db } => {
                Self::with_client(db, async |c| {
                    let q = format!("SELECT {COLUMNS} FROM files WHERE owner = $1 AND ref = $2");
                    Ok(c.query_opt(&q, &[&owner, &r#ref]).await?.map(|r| entry(&r)))
                })
                .await
            }
        }
    }

    /// The owner's entries, oldest first.
    pub async fn list(&self, owner: &str) -> Result<Vec<Entry>, String> {
        match &self.store {
            Store::Memory { entries } => Ok(entries
                .locked()
                .iter()
                .filter(|e| e.owner == owner)
                .cloned()
                .collect()),
            Store::Postgres { db } => {
                Self::with_client(db, async |c| {
                    let q = format!(
                        "SELECT {COLUMNS} FROM files WHERE owner = $1 ORDER BY created_at, ref"
                    );
                    Ok(c.query(&q, &[&owner]).await?.iter().map(entry).collect())
                })
                .await
            }
        }
    }

    /// Entries made before `cutoff`, of anyone, oldest first: for the
    /// age limit.
    pub async fn older_than(&self, cutoff: u64, limit: usize) -> Result<Vec<Entry>, String> {
        match &self.store {
            Store::Memory { entries } => Ok(entries
                .locked()
                .iter()
                .filter(|e| e.created_at < cutoff)
                .take(limit)
                .cloned()
                .collect()),
            Store::Postgres { db } => {
                let (cutoff, limit) = (cutoff as i64, limit as i64);
                Self::with_client(db, async |c| {
                    let q = format!(
                        "SELECT {COLUMNS} FROM files WHERE created_at < $1 ORDER BY created_at, ref LIMIT $2"
                    );
                    Ok(c.query(&q, &[&cutoff, &limit]).await?.iter().map(entry).collect())
                })
                .await
            }
        }
    }

    /// For each person: how many entries, how many wait to be read, and
    /// when the oldest of those was made. No name or text.
    pub async fn counts(&self) -> Result<Vec<(String, u64, u64, Option<u64>)>, String> {
        match &self.store {
            Store::Memory { entries } => {
                let mut by: std::collections::BTreeMap<String, (u64, u64, Option<u64>)> =
                    Default::default();
                for e in entries.locked().iter() {
                    let c = by.entry(e.owner.clone()).or_default();
                    c.0 += 1;
                    if e.state == State::Waiting {
                        c.1 += 1;
                        c.2 = Some(c.2.map_or(e.created_at, |t| t.min(e.created_at)));
                    }
                }
                Ok(by.into_iter().map(|(o, c)| (o, c.0, c.1, c.2)).collect())
            }
            Store::Postgres { db } => {
                Self::with_client(db, async |c| {
                    let rows = c
                        .query(
                            "SELECT owner, count(*), count(*) FILTER (WHERE state = 'waiting'), min(created_at) FILTER (WHERE state = 'waiting') FROM files GROUP BY owner ORDER BY owner",
                            &[],
                        )
                        .await?;
                    Ok(rows
                        .iter()
                        .map(|r| {
                            let n = |i: usize| r.get::<_, i64>(i) as u64;
                            (
                                r.get(0),
                                n(1),
                                n(2),
                                r.get::<_, Option<i64>>(3).map(|t| t as u64),
                            )
                        })
                        .collect())
                })
                .await
            }
        }
    }

    /// Entries not read yet, of anyone, oldest first: for the reader.
    pub async fn waiting(&self, limit: usize) -> Result<Vec<Entry>, String> {
        match &self.store {
            Store::Memory { entries } => Ok(entries
                .locked()
                .iter()
                .filter(|e| e.state == State::Waiting)
                .take(limit)
                .cloned()
                .collect()),
            Store::Postgres { db } => {
                let limit = limit as i64;
                Self::with_client(db, async |c| {
                    let q = format!(
                        "SELECT {COLUMNS} FROM files WHERE state = 'waiting' ORDER BY created_at, ref LIMIT $1"
                    );
                    Ok(c.query(&q, &[&limit]).await?.iter().map(entry).collect())
                })
                .await
            }
        }
    }

    /// Records what reading a file gave, or why it couldn't be read.
    pub async fn finish(
        &self,
        r#ref: &str,
        state: State,
        why: &str,
        reading: &Reading,
        now: u64,
    ) -> Result<(), String> {
        let (description, subjects) = (cut(&reading.description, 400), cut(&reading.subjects, 400));
        match &self.store {
            Store::Memory { entries } => {
                if let Some(e) = entries.locked().iter_mut().find(|e| e.r#ref == r#ref) {
                    e.state = state;
                    e.why = why.into();
                    e.description = description;
                    e.subjects = subjects;
                    e.body = reading.body.clone();
                }
            }
            Store::Postgres { db } => {
                let now = now as i64;
                Self::with_client(db, async |c| {
                    c.execute(
                        "UPDATE files SET state = $2, why = $3, description = $4, subjects = $5, body = $6, read_at = $7 WHERE ref = $1",
                        &[&r#ref, &state.as_str(), &why, &description, &subjects, &reading.body, &now],
                    )
                    .await
                })
                .await?;
            }
        }
        self.done.notify_waiters();
        Ok(())
    }

    /// Removes the owner's entry; whether there was one.
    pub async fn remove(&self, owner: &str, r#ref: &str) -> Result<bool, String> {
        match &self.store {
            Store::Memory { entries } => {
                let mut all = entries.locked();
                let before = all.len();
                all.retain(|e| !(e.owner == owner && e.r#ref == r#ref));
                Ok(all.len() != before)
            }
            Store::Postgres { db } => {
                Self::with_client(db, async |c| {
                    c.execute(
                        "DELETE FROM files WHERE owner = $1 AND ref = $2",
                        &[&owner, &r#ref],
                    )
                    .await
                    .map(|n| n > 0)
                })
                .await
            }
        }
    }
}

/// Forgets a file that Open WebUI no longer has for its owner: the entry
/// and what the index held of it (FR-014).
pub async fn forget(gw: &Gateway, e: &Entry) {
    let _ = gw.files.remove(&e.owner, &e.r#ref).await;
    let _ = gw
        .index
        .remove(&e.owner, crate::index::kinds::FILE.name, &e.r#ref)
        .await;
}

/// Removes one of the owner's files for good: from their files in Open
/// WebUI, as them, then the entry and what the index held (FR-015).
/// Whether there was such a file.
pub async fn delete(gw: &Gateway, owner: &str, r#ref: &str) -> Result<bool, String> {
    let Some(e) = gw.files.get(owner, r#ref).await? else {
        return Ok(false);
    };
    store::delete(gw, &e).await?;
    forget(gw, &e).await;
    Ok(true)
}

/// Removes every file older than the age limit, for everyone, a batch
/// at a time (FR-015). With no limit set, nothing. Returns how many
/// went; one that can't be reached now is left for the next sweep.
pub async fn sweep(gw: &Gateway, now: u64) -> usize {
    let days = u64::from(gw.settings.files.max_age_days);
    if days == 0 {
        return 0;
    }
    let cutoff = now.saturating_sub(days * 86_400);
    let mut gone = 0;
    for e in gw.files.older_than(cutoff, 200).await.unwrap_or_default() {
        if store::delete(gw, &e).await.is_ok() {
            forget(gw, &e).await;
            gone += 1;
        }
    }
    if gone > 0 {
        gw.files
            .aged
            .fetch_add(gone as u64, std::sync::atomic::Ordering::Relaxed);
        tracing::info!(removed = gone, "files past the age limit were removed");
    }
    gone
}

/// Entries for the files of one stored chat of the owner's, oldest
/// first, with whether each came with the newest message. New files
/// start waiting to be read. `Err` when the chat can't be reached as
/// the owner (a temporary chat, no key, Open WebUI down).
pub async fn of_chat(gw: &Gateway, owner: &str, chat: &str) -> Result<Vec<(Entry, bool)>, ()> {
    let remote = store::chat_files(gw, owner, chat).await.map_err(|_| ())?;
    let now = crate::approvals::now();
    let max = gw.settings.files.max_per_owner;
    let mut out = vec![];
    for (f, newest) in &remote {
        // A message only names a file. Its name, kind and size come from
        // the file's own record, read as the owner: what a message says
        // of them is the sender's to write.
        let e = match gw.files.known(owner, &f.id).await {
            Ok(Some(e)) => Some(e),
            _ => match store::record(gw, owner, &f.id).await {
                Ok(Some(own)) => gw
                    .files
                    .ensure(owner, &own, Origin::Sent, now, max)
                    .await
                    .ok()
                    .flatten(),
                // Not this person's file, or gone: nothing to tell of it.
                _ => None,
            },
        };
        if let Some(e) = e {
            out.push((e, *newest));
        }
    }
    gw.files.wake.notify_one();
    Ok(out)
}

/// The owner's entries, brought in step with their files in Open WebUI:
/// one for each file there, none for a file that is gone.
pub async fn all(gw: &Gateway, owner: &str) -> Result<Vec<Entry>, String> {
    let remote = store::listed(gw, owner).await?;
    let now = crate::approvals::now();
    let max = gw.settings.files.max_per_owner;
    for f in &remote {
        gw.files.ensure(owner, f, Origin::Sent, now, max).await?;
    }
    gw.files.wake.notify_one();
    let mut out = vec![];
    for e in gw.files.list(owner).await? {
        if remote.iter().any(|f| f.id == e.webui_id) {
            out.push(e);
        } else {
            forget(gw, &e).await;
        }
    }
    Ok(out)
}

/// The owner's file with this reference, if Open WebUI still has it for
/// them; an entry whose file is gone is forgotten here.
pub async fn one(gw: &Gateway, owner: &str, r#ref: &str) -> Result<Option<Entry>, String> {
    let Some(e) = gw.files.get(owner, r#ref).await? else {
        return Ok(None);
    };
    if store::exists(gw, &e).await? {
        Ok(Some(e))
    } else {
        forget(gw, &e).await;
        Ok(None)
    }
}

/// Waits, at most `secs` in all, for these entries to be read; returns
/// them as they then are.
pub async fn wait_read(gw: &Gateway, owner: &str, refs: &[String], secs: u64) -> Vec<Entry> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
    loop {
        let mut now = vec![];
        for r in refs {
            if let Ok(Some(e)) = gw.files.get(owner, r).await {
                now.push(e);
            }
        }
        let waiting = now.iter().any(|e| e.state == State::Waiting);
        if !waiting || tokio::time::Instant::now() >= deadline {
            return now;
        }
        let slice = Duration::from_millis(500).min(deadline - tokio::time::Instant::now());
        let _ = tokio::time::timeout(slice, gw.files.done.notified()).await;
    }
}

/// Reads what waits, one file at a time; then sleeps until woken.
pub async fn reader(gw: std::sync::Arc<Gateway>) {
    let mut swept = 0;
    loop {
        // The age limit, at most once an hour.
        let now = crate::approvals::now();
        if now.saturating_sub(swept) >= 3600 {
            swept = now;
            sweep(&gw, now).await;
        }
        let waiting = gw.files.waiting(8).await.unwrap_or_default();
        let mut stuck = waiting.is_empty();
        for e in &waiting {
            // A file that can't be reached now is tried again later.
            if read::read(&gw, e).await.is_err() {
                stuck = true;
            }
        }
        if stuck {
            let nap = tokio::time::sleep(Duration::from_secs(30));
            tokio::select! {
                _ = gw.files.wake.notified() => {}
                _ = nap => {}
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
