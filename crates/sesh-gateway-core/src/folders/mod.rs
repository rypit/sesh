//! Each person's folder (specs/119, ADR 0113): a directory of plain
//! files on the gateway's one volume, at `<root>/<owner folder>/`, that
//! is its own git repository (`.git/` beside the files). The files are
//! the truth of what sesh remembers about the person, of each schedule
//! and of each saved plan; search, lists and cards are built from them.
//!
//! Only this module names a path under the folders root or opens a file
//! there. A feature reaches the folder through `cx.folder()`, bound to
//! the transaction's owner and to the places it declares
//! (`Keeps::folder`); no path comes from an argument but one relative to
//! the folder, checked before the disk ([`paths::check`]). No link is
//! followed and `.git` is never a path.
//!
//! A change is written down before the disk ([`changes`]): a started
//! row, committed on its own; then each file (a temporary file, synced
//! and renamed into place); then one commit ([`git`]); then, in the
//! action's transaction, the row settled. One change at a time in a
//! folder (the owner's lock). A started row whose action is over is
//! finished or failed by what the folder holds ([`recover`]), and a file
//! changed outside sesh is taken in as its own change ([`check`]). The
//! disk wins: a change that reached it stands.
//!
//! What a file says was written by people or agents: data, never an
//! instruction (constitution VI). No path or text goes in a table but
//! the index, in a log, in a commit's message or in the audit.

pub(crate) mod changes;
pub(crate) mod git;
pub mod header;
pub mod paths;

use crate::audit::{Entry, Outcome as Logged, Who};
use crate::blobs::owner_folder;
use crate::cx::{Actor, Owner, Refusal, RunOf, Within};
use crate::data::Rows;
use crate::declare::{Feature, Place, Words};
use crate::kernel::Kernel;
pub use changes::{Origin, Was, words as origin_words};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The most bytes of one file's text.
pub const MAX_TEXT: usize = 256 * 1024;

pub(crate) const NO_FOLDER: Words =
    Words::new("The person's folder isn't available right now; nothing was changed.");
pub(crate) const UNWRITABLE: Words =
    Words::new("The person's folder can't be written (it may be full); nothing was changed.");
const STALE: Words = Words::new(
    "The file changed since it was read, so nothing was changed. Read it again and make the change on what it says now.",
);
const EXISTS: Words = Words::new("There is a file of that name already; nothing was changed.");
const UNDECLARED: Words = Words::new("That place in the folder isn't one this can reach.");
const NOT_A_FILE: Words =
    Words::new("That path isn't a plain file in the folder; nothing was read or changed.");
const TOO_LONG: Words = Words::new("A file's text is at most 256 KiB, with no NUL character.");
const READ_ONLY: Words = Words::new("Nothing is changed while only reading.");
const NO_VERSION: Words = Words::new("That version isn't one of this file's.");
const AUDIT_DOWN: Words =
    Words::new("The audit log is unavailable; nothing in the folder was changed.");
#[cfg(any(test, feature = "testing"))]
const CUT_OFF: Words = Words::new("The test cut the write off here.");

/// The kind of a change, as its record and its commit say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Made,
    Changed,
    PutBack,
    Forgot,
    Moved,
    Removed,
    /// A line the gateway added to a log.
    Logged,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Made => "made",
            Kind::Changed => "changed",
            Kind::PutBack => "put_back",
            Kind::Forgot => "forgot",
            Kind::Moved => "moved",
            Kind::Removed => "removed",
            Kind::Logged => "logged",
        }
    }

    /// The word a commit's message starts with.
    fn said(self) -> &'static str {
        match self {
            Kind::PutBack => "put back",
            k => k.as_str(),
        }
    }
}

/// A commit's fixed message: the kind of change and where it came from;
/// never a file's text or a path.
fn message(kind: &str, from: &str) -> String {
    format!("{}, from {from}", kind.replace('_', " "))
}

/// Where a test cuts a write off, as an interruption would.
#[cfg(any(test, feature = "testing"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cut {
    /// The started rows are committed; no file is touched.
    AfterStarted,
    /// The files are written; no commit.
    AfterFile,
    /// The commit is written; the rows are not settled.
    AfterCommit,
}

/// The folders: one directory a person under `root`.
pub struct Folders {
    root: Option<PathBuf>,
    locks: std::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    #[cfg(any(test, feature = "testing"))]
    cut: std::sync::Mutex<Option<Cut>>,
}

impl Folders {
    /// Folders under `root`, each made with its repository on first use.
    pub fn at(root: impl Into<PathBuf>) -> Folders {
        Folders {
            root: Some(root.into()),
            locks: Default::default(),
            #[cfg(any(test, feature = "testing"))]
            cut: Default::default(),
        }
    }

    /// No root: every call is refused.
    pub fn none() -> Folders {
        Folders {
            root: None,
            locks: Default::default(),
            #[cfg(any(test, feature = "testing"))]
            cut: Default::default(),
        }
    }

    /// `owner`'s directory: named by the owner's digest, never their id.
    pub(crate) fn dir(&self, owner: &str) -> Result<PathBuf, Refusal> {
        let root = self.root.as_ref().ok_or(Refusal::Unavailable(NO_FOLDER))?;
        if owner.is_empty() {
            return Err(Refusal::NotFound);
        }
        Ok(root.join(owner_folder(owner)))
    }

    /// One change at a time in a person's folder.
    fn lock(&self, owner: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut m = self.locks.lock().unwrap_or_else(|p| p.into_inner());
        m.entry(owner.to_string()).or_default().clone()
    }

    /// The next write stops at `at`, as if the gateway had been
    /// interrupted there (tests only).
    #[cfg(any(test, feature = "testing"))]
    pub fn cut_next(&self, at: Option<Cut>) {
        *self.cut.lock().unwrap_or_else(|p| p.into_inner()) = at;
    }

    #[cfg(any(test, feature = "testing"))]
    fn cut_here(&self, at: Cut) -> Result<(), Refusal> {
        let mut c = self.cut.lock().unwrap_or_else(|p| p.into_inner());
        if *c == Some(at) {
            *c = None;
            return Err(Refusal::Unavailable(CUT_OFF));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// The disk. Everything here is blocking and takes the owner's directory.

/// Why the disk refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Disk {
    /// A link, a directory where a file should be, or a file where a
    /// directory should be: nothing is followed or read.
    Shape,
    Io,
}

impl From<Disk> for Refusal {
    fn from(d: Disk) -> Refusal {
        match d {
            Disk::Shape => Refusal::Invalid(NOT_A_FILE),
            Disk::Io => Refusal::Unavailable(UNWRITABLE),
        }
    }
}

impl From<git::GitError> for Refusal {
    fn from(e: git::GitError) -> Refusal {
        match e {
            git::GitError::Moved => Refusal::Conflict(STALE),
            git::GitError::Disk => Refusal::Unavailable(UNWRITABLE),
        }
    }
}

/// What is at `p`, not following a link: `None` when nothing is.
fn kind_of(p: &Path) -> Result<Option<std::fs::Metadata>, Disk> {
    match std::fs::symlink_metadata(p) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(Disk::Io),
    }
}

/// The directory that holds `path`'s file, each piece on the way a real
/// directory (never a link). `None` when one is missing.
fn parent_of(dir: &Path, path: &str) -> Result<Option<(PathBuf, String)>, Disk> {
    let pieces = paths::check(path).map_err(|_| Disk::Shape)?;
    let (name, dirs) = pieces.split_last().ok_or(Disk::Shape)?;
    let mut at = dir.to_path_buf();
    for d in dirs {
        at.push(d);
        match kind_of(&at)? {
            None => return Ok(None),
            Some(m) if m.is_dir() => {}
            Some(_) => return Err(Disk::Shape),
        }
    }
    Ok(Some((at, name.to_string())))
}

/// `path`'s bytes, if it is a plain file.
fn disk_read(dir: &Path, path: &str) -> Result<Option<Vec<u8>>, Disk> {
    let Some((parent, name)) = parent_of(dir, path)? else {
        return Ok(None);
    };
    let file = parent.join(name);
    match kind_of(&file)? {
        None => Ok(None),
        Some(m) if m.is_file() => std::fs::read(&file).map(Some).map_err(|_| Disk::Io),
        Some(_) => Err(Disk::Shape),
    }
}

/// Every plain file under `prefix` (a directory ending `/`, or `""`),
/// with its size. A link, a hidden name and anything that is not a path
/// is passed over; `.git` is never entered.
fn disk_walk(dir: &Path, prefix: &str) -> Result<Vec<(String, u64)>, Disk> {
    let mut out = vec![];
    let mut start = dir.to_path_buf();
    if let Some(d) = prefix.strip_suffix('/') {
        for piece in paths::check(d).map_err(|_| Disk::Shape)? {
            start.push(piece);
            match kind_of(&start)? {
                None => return Ok(out),
                Some(m) if m.is_dir() => {}
                Some(_) => return Err(Disk::Shape),
            }
        }
    } else if kind_of(&start)?.is_none() {
        return Ok(out);
    }
    let mut todo = vec![(start, prefix.to_string())];
    while let Some((at, rel)) = todo.pop() {
        let read = std::fs::read_dir(&at).map_err(|_| Disk::Io)?;
        for e in read.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !paths::piece_ok(&name) {
                continue;
            }
            let path = format!("{rel}{name}");
            let Some(m) = kind_of(&e.path())? else {
                continue;
            };
            if m.is_dir() {
                if path.split('/').count() < paths::MAX_PIECES {
                    todo.push((e.path(), format!("{path}/")));
                }
            } else if m.is_file() && paths::check(&path).is_ok() {
                out.push((path, m.len()));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Writes `bytes` as `path`: beside it and renamed into place, both
/// synced, so the file is its old text or its new and never half of one.
fn disk_write(dir: &Path, path: &str, bytes: &[u8]) -> Result<(), Disk> {
    use std::io::Write;
    let pieces = paths::check(path).map_err(|_| Disk::Shape)?;
    let (name, dirs) = pieces.split_last().ok_or(Disk::Shape)?;
    let mut parent = dir.to_path_buf();
    for d in dirs {
        parent.push(d);
        match kind_of(&parent)? {
            None => std::fs::create_dir(&parent).map_err(|_| Disk::Io)?,
            Some(m) if m.is_dir() => {}
            Some(_) => return Err(Disk::Shape),
        }
    }
    let file = parent.join(name);
    match kind_of(&file)? {
        None => {}
        Some(m) if m.is_file() => {}
        Some(_) => return Err(Disk::Shape),
    }
    let suffix = sesh_core::util::random_hex(8).map_err(|_| Disk::Io)?;
    // A dot first: never a path, so never read, listed or checked.
    let tmp = parent.join(format!(".{name}.{suffix}"));
    let done = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(&tmp, &file)?;
        std::fs::File::open(&parent)?.sync_all()
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err(Disk::Io);
    }
    Ok(())
}

/// Takes `path`'s file out, and each directory it leaves empty up to
/// (not including) its first piece. None there is no error.
fn disk_remove(dir: &Path, path: &str) -> Result<(), Disk> {
    let Some((parent, name)) = parent_of(dir, path)? else {
        return Ok(());
    };
    let file = parent.join(name);
    match kind_of(&file)? {
        None => return Ok(()),
        Some(m) if m.is_file() => std::fs::remove_file(&file).map_err(|_| Disk::Io)?,
        Some(_) => return Err(Disk::Shape),
    }
    let _ = std::fs::File::open(&parent).and_then(|d| d.sync_all());
    let depth = path.split('/').count();
    let mut at = parent;
    for _ in 2..depth {
        if std::fs::remove_dir(&at).is_err() {
            break;
        }
        if !at.pop() {
            break;
        }
    }
    Ok(())
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, Refusal> + Send + 'static,
) -> Result<T, Refusal> {
    tokio::task::spawn_blocking(f)
        .await
        .unwrap_or(Err(Refusal::Unavailable(UNWRITABLE)))
}

// ---------------------------------------------------------------------------
// What a feature holds.

/// A file's text and its version (its git blob id).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub text: String,
    pub version: String,
}

/// The files a change was given to read, by path.
pub type Files = BTreeMap<String, Text>;

/// A file under a place: its path, its size and when it last changed (0
/// if no record says).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub path: String,
    pub size: u64,
    pub at: i64,
}

/// One file to write: its path, the version it was read at (`None` for
/// a new file) and its new text.
#[derive(Debug, Clone)]
pub struct Write<'b> {
    pub path: &'b str,
    pub text: &'b str,
    pub from: Option<&'b str>,
}

/// One file of a change: its new text, or `None` to take it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub path: String,
    pub text: Option<String>,
}

impl Edit {
    pub fn put(path: impl Into<String>, text: impl Into<String>) -> Edit {
        Edit {
            path: path.into(),
            text: Some(text.into()),
        }
    }

    pub fn remove(path: impl Into<String>) -> Edit {
        Edit {
            path: path.into(),
            text: None,
        }
    }
}

/// A file a change wrote: its path and its new version (`None`: gone).
pub type Written = Vec<(String, Option<String>)>;

/// A file's bytes, or none where there is no file.
type Bytes = Option<Vec<u8>>;
/// One path to write: its new bytes and the bytes it held.
type Swap = (String, Bytes, Bytes);
/// A path that differs from the history: the version the tip holds and
/// the bytes the disk holds.
type Drift = (String, Option<String>, Bytes);
/// What the folder holds of one path: the path, its version and bytes on
/// the disk, and its version at the tip.
type Holds = (String, Option<(String, Vec<u8>)>, Option<String>);

/// The core's handle on a person's folder, for one feature's action.
pub struct Folder<'a> {
    w: Within<'a>,
    f: &'static Feature,
    run: Option<RunOf>,
    /// Its changes come from the chat app (specs/122 FR-016).
    chat_app: bool,
}

/// Where a change made by `actor` in `run` comes from (D6).
fn origin_of(k: &Kernel, actor: &Actor, run: Option<&RunOf>) -> Origin {
    match actor {
        Actor::Person { .. } => Origin {
            word: "person",
            source: None,
            agent: None,
            run: None,
        },
        Actor::Operator { .. } => Origin {
            word: "operator",
            source: None,
            agent: None,
            run: None,
        },
        Actor::Core { .. } => Origin {
            word: "core",
            source: None,
            agent: None,
            run: run.map(|r| r.id.0),
        },
        Actor::Agent { agent, run: id } => {
            let source = run.and_then(|r| r.started_by.as_deref()).map(|by| {
                k.registry
                    .iter()
                    .find(|f| f.id == by)
                    .and_then(|f| f.background.runs)
                    .map(|r| r.called.text())
                    .unwrap_or_default()
            });
            Origin {
                word: if source.is_some() { "run" } else { "chat" },
                source: source.filter(|s| !s.is_empty()),
                agent: Some(agent.0.clone()),
                run: Some(id.0),
            }
        }
    }
}

/// The place of `f` that holds `path`.
fn place_of(f: &'static Feature, path: &str) -> Option<&'static Place> {
    f.keeps.folder.iter().find(|p| path.starts_with(p.at))
}

/// The feature whose place holds `path`, among `registry`.
fn owner_of(
    registry: &'static [&'static Feature],
    path: &str,
) -> Option<(&'static Feature, &'static Place)> {
    registry
        .iter()
        .find_map(|f| place_of(f, path).map(|p| (*f, p)))
}

fn text_of(bytes: &[u8]) -> Text {
    Text {
        version: git::blob_id(bytes),
        text: String::from_utf8_lossy(bytes).into_owned(),
    }
}

impl<'a> Folder<'a> {
    pub(crate) fn new(
        w: Within<'a>,
        f: &'static Feature,
        run: Option<RunOf>,
    ) -> Result<Self, Refusal> {
        if f.keeps.folder.is_empty() {
            return Err(Refusal::Invalid(UNDECLARED));
        }
        Ok(Folder {
            w,
            f,
            run,
            chat_app: false,
        })
    }

    /// This handle, its changes recorded as the person's: a chat they
    /// named or deleted in the chat app (specs/123). Only for the
    /// feature that keeps past chats, through the core; any other is
    /// left as it was.
    pub fn from_the_chat_app(mut self) -> Self {
        self.chat_app = self.f.keeps.chats;
        self
    }

    fn k(&self) -> &'a Kernel {
        self.w.parts().0
    }

    fn owner(&self) -> &'a Owner {
        self.w.parts().1
    }

    fn rows(&self) -> Rows<'a> {
        self.w.parts().3
    }

    fn now(&self) -> i64 {
        self.w.parts().4
    }

    fn dir(&self) -> Result<PathBuf, Refusal> {
        self.k().seams.folders.dir(self.owner().as_str())
    }

    /// `path`, checked and inside one of the feature's places.
    fn allowed(&self, path: &str) -> Result<(), Refusal> {
        paths::check(path).map_err(|e| Refusal::Invalid(Words::new(e.words())))?;
        place_of(self.f, path)
            .map(|_| ())
            .ok_or(Refusal::Invalid(UNDECLARED))
    }

    /// `prefix` (a directory ending `/`), inside one of the feature's
    /// places.
    fn allowed_prefix(&self, prefix: &str) -> Result<(), Refusal> {
        if prefix.is_empty() {
            return Err(Refusal::Invalid(UNDECLARED));
        }
        paths::check_prefix(prefix).map_err(|e| Refusal::Invalid(Words::new(e.words())))?;
        self.f
            .keeps
            .folder
            .iter()
            .any(|p| prefix.starts_with(p.at))
            .then_some(())
            .ok_or(Refusal::Invalid(UNDECLARED))
    }

    /// Where a change this handle makes comes from.
    pub fn origin(&self) -> Origin {
        if self.chat_app {
            return Origin::BY_PERSON;
        }
        origin_of(self.k(), self.w.parts().2, self.run.as_ref())
    }

    /// The words for where this call comes from, as an entry's stamp
    /// says it: `you`, `chat`, `your schedule`, `operator`, `sesh`.
    pub fn stamp(&self) -> String {
        self.origin().words()
    }

    /// `path`'s text and version, or none.
    pub async fn read(&self, path: &str) -> Result<Option<Text>, Refusal> {
        self.allowed(path)?;
        let dir = self.dir()?;
        let p = path.to_string();
        let bytes = blocking(move || Ok(disk_read(&dir, &p)?)).await?;
        Ok(bytes.map(|b| text_of(&b)))
    }

    /// Every file under `prefix`, with its size and when it last
    /// changed, by path.
    pub async fn list(&self, prefix: &str) -> Result<Vec<Listed>, Refusal> {
        self.allowed_prefix(prefix)?;
        let dir = self.dir()?;
        let p = prefix.to_string();
        let found = blocking(move || Ok(disk_walk(&dir, &p)?)).await?;
        let digests: Vec<String> = found.iter().map(|(p, _)| paths::digest(p)).collect();
        let when = changes::last_changed(&self.rows(), &digests).await?;
        Ok(found
            .into_iter()
            .zip(digests)
            .map(|((path, size), d)| Listed {
                path,
                size,
                at: when.get(&d).copied().unwrap_or(0),
            })
            .collect())
    }

    /// Every file under `prefix` with its text, by path.
    pub async fn read_all(&self, prefix: &str) -> Result<Files, Refusal> {
        self.allowed_prefix(prefix)?;
        let dir = self.dir()?;
        let p = prefix.to_string();
        blocking(move || {
            let mut out = Files::new();
            for (path, _) in disk_walk(&dir, &p)? {
                if let Some(b) = disk_read(&dir, &path)? {
                    out.insert(path, text_of(&b));
                }
            }
            Ok(out)
        })
        .await
    }

    /// The one way files change (contracts/folder.md "`write`"). Under
    /// the owner's lock it reads each of `reads` (a file's path, or a
    /// directory's prefix ending `/`, for every file under it) and hands
    /// them to `f`, which answers the files to write or take out and
    /// anything it wants back. They are made as one change of `kind`:
    /// recorded before the disk, written, committed once, and settled in
    /// this transaction. Text equal to what is there writes nothing; a
    /// change with nothing left to write records nothing.
    ///
    /// `f` runs while the folder is locked: it works out text and does
    /// nothing else. What follows from the change (search, the feature's
    /// own rows) is the caller's, after this returns.
    pub async fn change<T: Send + 'static>(
        &self,
        kind: Kind,
        reads: &[&str],
        f: impl FnOnce(&Files) -> Result<(Vec<Edit>, T), Refusal> + Send,
    ) -> Result<(Written, T), Refusal> {
        for r in reads {
            if r.ends_with('/') {
                self.allowed_prefix(r)?;
            } else {
                self.allowed(r)?;
            }
        }
        // A read, a check or a card's draw changes no file: its
        // transaction is rolled back, and the file would stand without it.
        if self.w.reads() {
            return Err(Refusal::Invalid(READ_ONLY));
        }
        let k = self.k();
        let owner = self.owner();
        let dir = self.dir()?;
        // What an earlier change left half made is finished first.
        recover(&self.w).await?;
        let lock = k.seams.folders.lock(owner.as_str());
        let held = lock.lock().await;
        let wanted: Vec<String> = reads.iter().map(|r| r.to_string()).collect();
        let d = dir.clone();
        let (tip, tip_files, files) = blocking(move || {
            let repo = git::Repo::open(&d)?;
            let mut files = Files::new();
            for r in &wanted {
                if r.ends_with('/') {
                    for (path, _) in disk_walk(&d, r)? {
                        if let Some(b) = disk_read(&d, &path)? {
                            files.insert(path, text_of(&b));
                        }
                    }
                } else if let Some(b) = disk_read(&d, r)? {
                    files.insert(r.clone(), text_of(&b));
                }
            }
            Ok((repo.tip()?, repo.files()?, files))
        })
        .await?;
        let (edits, back) = f(&files)?;
        // Each edit checked, and what is there now read for any path the
        // caller did not ask to read.
        let mut todo: Vec<(String, Option<String>, Option<Text>)> = vec![];
        let mut seen = BTreeSet::new();
        for e in edits {
            self.allowed(&e.path)?;
            if !seen.insert(e.path.clone()) {
                continue;
            }
            if let Some(t) = &e.text
                && (t.len() > MAX_TEXT || t.contains('\0'))
            {
                return Err(Refusal::Invalid(TOO_LONG));
            }
            let was = match files.get(&e.path) {
                Some(t) => Some(t.clone()),
                None => {
                    let (d, p) = (dir.clone(), e.path.clone());
                    blocking(move || Ok(disk_read(&d, &p)?))
                        .await?
                        .map(|b| text_of(&b))
                }
            };
            let same = match (&e.text, &was) {
                (Some(new), Some(old)) => *new == old.text,
                (None, None) => true,
                _ => false,
            };
            if !same {
                todo.push((e.path, e.text, was));
            }
        }
        if todo.is_empty() {
            return Ok((vec![], back));
        }
        // A file changed outside sesh since the last commit is taken in
        // as its own change first, so this one's "before" is true.
        let drift: Vec<(String, Option<String>, Option<Vec<u8>>)> = todo
            .iter()
            .filter(|(p, _, was)| tip_files.get(p) != was.as_ref().map(|t| &t.version))
            .map(|(p, _, was)| {
                (
                    p.clone(),
                    tip_files.get(p).cloned(),
                    was.as_ref().map(|t| t.text.clone().into_bytes()),
                )
            })
            .collect();
        let mut tip = tip;
        // The files taken in, which their feature is told of once this
        // change is made.
        let taken: Vec<String> = drift.iter().map(|d| d.0.clone()).collect();
        if !drift.is_empty() {
            let (ids, new_tip) = take_in(k, owner, &dir, tip.clone(), &drift, self.now()).await?;
            changes::settle(&self.rows(), &ids, Some(&new_tip), self.now()).await?;
            tip = Some(new_tip);
        }
        // Written down first, on its own.
        let origin = self.origin();
        let planned: Vec<changes::Planned> = todo
            .iter()
            .map(|(p, new, was)| changes::Planned {
                feature: self.f.id,
                digest: paths::digest(p),
                from: was.as_ref().map(|t| t.version.clone()),
                to: new.as_ref().map(|t| git::blob_id(t.as_bytes())),
                kind: match (kind, was, new) {
                    (Kind::Changed, None, Some(_)) => Kind::Made.as_str(),
                    (Kind::Changed, Some(_), None) => Kind::Removed.as_str(),
                    _ => kind.as_str(),
                },
            })
            .collect();
        let now = self.now();
        // The commit carries the owner's offset then (specs/124 FR-006).
        let at = sesh_core::time::At::in_zone(now, self.w.parts().3.zone());
        let (pl, og) = (planned.clone(), origin.clone());
        let ids = k
            .in_tx(owner, move |rows| {
                Box::pin(async move { changes::start(&rows, &pl, &og, now).await })
            })
            .await?;
        #[cfg(any(test, feature = "testing"))]
        k.seams.folders.cut_here(Cut::AfterStarted)?;
        // The files, then the commit. If either fails, each file is put
        // back as it was and the rows are failed.
        let writes: Vec<Swap> = todo
            .iter()
            .map(|(p, new, was)| {
                (
                    p.clone(),
                    new.as_ref().map(|t| t.clone().into_bytes()),
                    was.as_ref().map(|t| t.text.clone().into_bytes()),
                )
            })
            .collect();
        let msg = message(kind.said(), &origin.words());
        #[cfg(any(test, feature = "testing"))]
        let cut = *k
            .seams
            .folders
            .cut
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        #[cfg(not(any(test, feature = "testing")))]
        let cut: Option<()> = None;
        let d = dir.clone();
        let made = blocking(move || {
            let put_back = |upto: usize| {
                for (p, _, was) in writes.iter().take(upto) {
                    let _ = match was {
                        Some(b) => disk_write(&d, p, b),
                        None => disk_remove(&d, p),
                    };
                }
            };
            for (i, (p, new, _)) in writes.iter().enumerate() {
                let r = match new {
                    Some(b) => disk_write(&d, p, b),
                    None => disk_remove(&d, p),
                };
                if let Err(e) = r {
                    put_back(i + 1);
                    return Err(Refusal::from(e));
                }
            }
            #[cfg(any(test, feature = "testing"))]
            if cut == Some(Cut::AfterFile) {
                return Ok(None);
            }
            let _ = &cut;
            let repo = git::Repo::open(&d).map_err(Refusal::from);
            let done = repo.and_then(|r| {
                let changes: Vec<(String, Option<Vec<u8>>)> = writes
                    .iter()
                    .map(|(p, new, _)| (p.clone(), new.clone()))
                    .collect();
                r.commit(tip.as_deref(), &changes, &msg, &at)
                    .map_err(Refusal::from)
            });
            match done {
                Ok((tip, _)) => Ok(Some(tip)),
                Err(e) => {
                    put_back(writes.len());
                    Err(e)
                }
            }
        })
        .await;
        let commit = match made {
            Ok(Some(c)) => c,
            #[allow(unreachable_patterns)]
            Ok(None) => {
                #[cfg(any(test, feature = "testing"))]
                k.seams.folders.cut_here(Cut::AfterFile)?;
                return Err(Refusal::Unavailable(UNWRITABLE));
            }
            Err(e) => {
                let ids2 = ids.clone();
                let _ = k
                    .in_tx(owner, move |rows| {
                        Box::pin(async move { changes::fail(&rows, &ids2, now).await })
                    })
                    .await;
                return Err(e);
            }
        };
        #[cfg(any(test, feature = "testing"))]
        k.seams.folders.cut_here(Cut::AfterCommit)?;
        // Settled with the action.
        changes::settle(&self.rows(), &ids, Some(&commit), now).await?;
        let written = planned
            .into_iter()
            .zip(&todo)
            .map(|(p, (path, _, _))| (path.clone(), p.to))
            .collect();
        // A file that was changed outside sesh is its feature's to bring
        // in step, as the check would have it: told with the lock free,
        // since it may write.
        drop(held);
        if !taken.is_empty() {
            tell(&self.w, &taken).await?;
        }
        Ok((written, back))
    }

    /// Writes `writes` as one change: each new file must not exist, each
    /// other must still be at the version it names. Each file's new
    /// version, in order (an unchanged file's is the one it has).
    pub async fn write(&self, kind: Kind, writes: &[Write<'_>]) -> Result<Vec<String>, Refusal> {
        let reads: Vec<&str> = writes.iter().map(|w| w.path).collect();
        let owned: Vec<(String, String, Option<String>)> = writes
            .iter()
            .map(|w| {
                (
                    w.path.to_string(),
                    w.text.to_string(),
                    w.from.map(String::from),
                )
            })
            .collect();
        let versions: Vec<String> = owned
            .iter()
            .map(|(_, t, _)| git::blob_id(t.as_bytes()))
            .collect();
        self.change(kind, &reads, move |files| {
            let mut edits = vec![];
            for (path, text, from) in owned {
                match (from.as_deref(), files.get(&path)) {
                    (None, Some(_)) => return Err(Refusal::Conflict(EXISTS)),
                    (Some(_), None) => return Err(Refusal::NotFound),
                    (Some(a), Some(b)) if a != b.version => {
                        return Err(Refusal::Conflict(STALE));
                    }
                    _ => {}
                }
                edits.push(Edit::put(path, text));
            }
            Ok((edits, ()))
        })
        .await?;
        Ok(versions)
    }

    /// Under the lock: reads `path`, gives its text (if it is there) to
    /// `f`, and writes what `f` answers; `None` leaves it as it is. For a
    /// caller that names no version. The file's new version, if it was
    /// written.
    pub async fn update(
        &self,
        path: &str,
        kind: Kind,
        f: impl FnOnce(Option<&str>) -> Result<Option<String>, Refusal> + Send,
    ) -> Result<Option<String>, Refusal> {
        let p = path.to_string();
        let (written, _) = self
            .change(kind, &[path], move |files| {
                let new = f(files.get(&p).map(|t| t.text.as_str()))?;
                Ok((new.map(|t| Edit::put(p, t)).into_iter().collect(), ()))
            })
            .await?;
        Ok(written.into_iter().next().and_then(|(_, v)| v))
    }

    /// The settled changes to `path`, newest first.
    pub async fn history(&self, path: &str, limit: usize) -> Result<Vec<Was>, Refusal> {
        self.allowed(path)?;
        Ok(changes::history(
            &self.rows(),
            self.f.id,
            &paths::digest(path),
            limit.clamp(1, 200) as i64,
        )
        .await?)
    }

    /// The text of `version`, if a change in this feature's places went
    /// from or to it: what a file said then, whether or not the file is
    /// still there. Another feature's version, and another person's,
    /// answer `None`.
    pub async fn kept(&self, version: &str) -> Result<Option<String>, Refusal> {
        if !git::is_version(version) {
            return Ok(None);
        }
        if !changes::knows(&self.rows(), self.f.id, version).await? {
            return Ok(None);
        }
        let dir = self.dir()?;
        let v = version.to_string();
        blocking(move || {
            if kind_of(&dir.join(".git")).map_err(Refusal::from)?.is_none() {
                return Ok(None);
            }
            let repo = git::Repo::open(&dir)?;
            Ok(repo
                .blob(&v)?
                .map(|t| String::from_utf8_lossy(&t).into_owned()))
        })
        .await
    }

    /// Puts `version`'s text back as `path`: itself a change, of kind
    /// `put_back`. The file's new version.
    pub async fn put_back(&self, path: &str, version: &str) -> Result<String, Refusal> {
        self.allowed(path)?;
        let known =
            self.history(path, 200).await?.iter().any(|w| {
                w.before.as_deref() == Some(version) || w.after.as_deref() == Some(version)
            });
        if !known {
            return Err(Refusal::Invalid(NO_VERSION));
        }
        let text = self
            .kept(version)
            .await?
            .ok_or(Refusal::Invalid(NO_VERSION))?;
        let p = path.to_string();
        self.change(Kind::PutBack, &[path], move |_| {
            Ok((vec![Edit::put(p, text)], ()))
        })
        .await?;
        Ok(version.to_string())
    }

    /// Moves every file under directory `from` to the same name under
    /// `to` (both ending `/`), as one change. How many files moved.
    pub async fn move_to(&self, from: &str, to: &str) -> Result<usize, Refusal> {
        self.allowed_prefix(from)?;
        self.allowed_prefix(to)?;
        let (from_, to_) = (from.to_string(), to.to_string());
        let (written, n) = self
            .change(Kind::Moved, &[from, to], move |files| {
                if files.keys().any(|p| p.starts_with(&to_)) {
                    return Err(Refusal::Conflict(EXISTS));
                }
                let mut edits = vec![];
                for (path, t) in files.iter().filter(|(p, _)| p.starts_with(&from_)) {
                    let rest = &path[from_.len()..];
                    edits.push(Edit::remove(path.clone()));
                    edits.push(Edit::put(format!("{to_}{rest}"), t.text.clone()));
                }
                let n = edits.len() / 2;
                Ok((edits, n))
            })
            .await?;
        let _ = written;
        Ok(n)
    }

    /// Takes `path` out as one change; its history keeps what it said.
    /// `false` when there was no such file (nothing is recorded).
    pub async fn remove(&self, path: &str) -> Result<bool, Refusal> {
        let p = path.to_string();
        let (written, _) = self
            .change(Kind::Removed, &[path], move |files| {
                Ok((
                    files
                        .contains_key(&p)
                        .then(|| Edit::remove(p))
                        .into_iter()
                        .collect(),
                    (),
                ))
            })
            .await?;
        Ok(!written.is_empty())
    }
}

/// Commits `drift` (each path with the version the tip holds and the
/// bytes the disk holds) as one change from outside sesh, recorded
/// before and left started: the caller settles the rows it is given.
/// The rows' ids and the new tip. The caller holds the owner's lock.
async fn take_in(
    k: &Kernel,
    owner: &Owner,
    dir: &Path,
    tip: Option<String>,
    drift: &[Drift],
    now: i64,
) -> Result<(Vec<i64>, String), Refusal> {
    let mut planned = vec![];
    for (path, was, bytes) in drift {
        let Some((f, _)) = owner_of(k.registry, path) else {
            continue;
        };
        planned.push(changes::Planned {
            feature: f.id,
            digest: paths::digest(path),
            from: was.clone(),
            to: bytes.as_ref().map(|b| git::blob_id(b)),
            kind: match (was, bytes) {
                (None, Some(_)) => Kind::Made.as_str(),
                (Some(_), None) => Kind::Removed.as_str(),
                _ => Kind::Changed.as_str(),
            },
        });
    }
    let mut row = Entry::new(Who::Core, Logged::Attempted);
    row.owner = Some(owner.0.clone());
    row.feature = Some("folder".into());
    row.action = Some("check".into());
    row.args = serde_json::json!({ "count": planned.len() });
    row.reason = Some("take in files changed outside sesh".into());
    let step = async {
        let pl = planned.clone();
        let ids = k
            .in_tx(owner, move |rows| {
                Box::pin(async move { changes::start(&rows, &pl, &Origin::OUTSIDE, now).await })
            })
            .await?;
        let changes: Vec<(String, Option<Vec<u8>>)> = drift
            .iter()
            .map(|(p, _, b)| (p.clone(), b.clone()))
            .collect();
        let d = dir.to_path_buf();
        let msg = message(Kind::Changed.said(), &Origin::OUTSIDE.words());
        let at = k.at(owner, now).await;
        let made = blocking(move || {
            let repo = git::Repo::open(&d)?;
            Ok(repo.commit(tip.as_deref(), &changes, &msg, &at)?.0)
        })
        .await;
        match made {
            Ok(tip) => Ok((ids, tip)),
            Err(e) => {
                let ids2 = ids.clone();
                let _ = k
                    .in_tx(owner, move |rows| {
                        Box::pin(async move { changes::fail(&rows, &ids2, now).await })
                    })
                    .await;
                Err(e)
            }
        }
    };
    k.audit
        .step(
            row,
            step,
            |r: &Result<(Vec<i64>, String), Refusal>| match r {
                Ok(_) => (Logged::Allowed, None),
                Err(_) => (Logged::Failed, None),
            },
        )
        .await
        .map_err(|_| Refusal::Unavailable(AUDIT_DOWN))?
}

/// Tells each feature whose place holds one of `told` that those files
/// changed without it (`Place::changed`), as the core, in this
/// transaction.
async fn tell(w: &Within<'_>, told: &[String]) -> Result<(), Refusal> {
    let (k, owner, _, _, _) = w.parts();
    let mut by: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    for path in told {
        if let Some((f, _)) = owner_of(k.registry, path) {
            by.entry(f.id).or_default().push(path.clone());
        }
    }
    let core = Actor::Core {
        owner: owner.clone(),
    };
    for (id, paths) in by {
        let Some(f) = k.registry.iter().find(|f| f.id == id) else {
            continue;
        };
        // One call a feature: each of its places is told of its files.
        for place in f.keeps.folder {
            let mine: Vec<String> = paths
                .iter()
                .filter(|p| p.starts_with(place.at))
                .cloned()
                .collect();
            if let (Some(changed), false) = (place.changed, mine.is_empty()) {
                let mut cx = w.cx_as(f, &core);
                changed(&mut cx, mine).await?;
            }
        }
    }
    Ok(())
}

/// Finishes what an earlier change left half made (contracts/folder.md
/// "Recovery"): each started row of this owner whose own transaction is
/// over is settled if the folder holds its new version (the commit
/// written if it is missing, its place's feature told) and failed if
/// not. How many of each.
pub(crate) async fn recover(w: &Within<'_>) -> Result<(u64, u64), Refusal> {
    let (k, owner, _, rows, now) = w.parts();
    // A look first, claiming nothing: most calls find nothing started.
    if !changes::any_started(&rows).await? {
        return Ok((0, 0));
    }
    // The folder, then the rows: a change in progress holds the folder
    // until its row is settled, so claiming a row first would hold the
    // row it has yet to settle while waiting for the folder it holds.
    let lock = k.seams.folders.lock(owner.as_str());
    let held = lock.lock().await;
    let orphans = changes::orphans(&rows).await?;
    if orphans.is_empty() {
        return Ok((0, 0));
    }
    let dir = k.seams.folders.dir(owner.as_str())?;
    let places: Vec<&'static str> = k
        .registry
        .iter()
        .flat_map(|f| f.keeps.folder.iter().map(|p| p.at))
        .collect();
    let d = dir.clone();
    let wanted: Vec<(String, Option<String>)> = orphans
        .iter()
        .map(|o| (o.digest.clone(), o.to.clone()))
        .collect();
    // What the folder holds: each path's version on the disk and at the
    // tip, and for a version neither holds, whether its path ever did.
    type Held = (
        Option<String>,
        HashMap<String, Holds>,
        BTreeSet<(String, String)>,
    );
    let (tip, by_digest, once): Held = blocking(move || {
        let mut by: HashMap<String, Holds> = HashMap::new();
        if kind_of(&d).map_err(Refusal::from)?.is_none() {
            return Ok((None, by, BTreeSet::new()));
        }
        let repo = git::Repo::open(&d)?;
        for place in &places {
            for (path, _) in disk_walk(&d, place)? {
                if let Some(b) = disk_read(&d, &path)? {
                    let v = git::blob_id(&b);
                    by.insert(paths::digest(&path), (path, Some((v, b)), None));
                }
            }
        }
        for (path, v) in repo.files()? {
            by.entry(paths::digest(&path))
                .or_insert_with(|| (path.clone(), None, None))
                .2 = Some(v);
        }
        let mut once = BTreeSet::new();
        for (digest, to) in &wanted {
            let (Some(to), Some((path, disk, tip))) = (to, by.get(digest)) else {
                continue;
            };
            let here = disk.as_ref().map(|(v, _)| v) == Some(to) || tip.as_ref() == Some(to);
            if !here && repo.versions(path)?.iter().any(|v| v.blob == *to) {
                once.insert((digest.clone(), to.clone()));
            }
        }
        Ok((repo.tip()?, by, once))
    })
    .await?;
    let (mut reached, mut lost, mut commit, mut told) = (vec![], vec![], vec![], vec![]);
    for o in &orphans {
        let held = by_digest.get(&o.digest);
        let disk = held.and_then(|h| h.1.as_ref());
        let at_tip = held.and_then(|h| h.2.as_ref());
        let made = match &o.to {
            Some(to) => {
                disk.map(|(v, _)| v) == Some(to)
                    || at_tip == Some(to)
                    || once.contains(&(o.digest.clone(), to.clone()))
            }
            None => disk.is_none(),
        };
        if !made {
            lost.push(o.id);
            continue;
        }
        reached.push(o.id);
        if let Some((path, _, _)) = held {
            told.push(path.clone());
            // The disk holds it and the history does not yet.
            match (&o.to, disk) {
                (Some(to), Some((v, bytes))) if v == to && at_tip != Some(to) => {
                    commit.push((path.clone(), Some(bytes.clone())));
                }
                (None, None) if at_tip.is_some() => commit.push((path.clone(), None)),
                _ => {}
            }
        }
    }
    let mut new_tip = None;
    if !commit.is_empty() {
        let first = orphans
            .iter()
            .find(|o| reached.contains(&o.id))
            .expect("a reached row");
        let msg = message(
            &first.kind,
            &changes::words(&first.origin, first.source.as_deref()),
        );
        let mut row = Entry::new(Who::Core, Logged::Attempted);
        row.owner = Some(owner.0.clone());
        row.feature = Some("folder".into());
        row.action = Some("recover".into());
        row.args = serde_json::json!({ "count": commit.len() });
        row.reason = Some("finish a change the disk holds".into());
        let d = dir.clone();
        let at = sesh_core::time::At::in_zone(now, rows.zone());
        let step = blocking(move || {
            let repo = git::Repo::open(&d)?;
            Ok(repo.commit(tip.as_deref(), &commit, &msg, &at)?.0)
        });
        new_tip = Some(
            k.audit
                .step(row, step, |r: &Result<String, Refusal>| match r {
                    Ok(_) => (Logged::Allowed, None),
                    Err(_) => (Logged::Failed, None),
                })
                .await
                .map_err(|_| Refusal::Unavailable(AUDIT_DOWN))??,
        );
    }
    drop(held);
    changes::settle(&rows, &reached, new_tip.as_deref(), now).await?;
    changes::fail(&rows, &lost, now).await?;
    tell(w, &told).await?;
    Ok((reached.len() as u64, lost.len() as u64))
}

/// Takes in what changed outside sesh (contracts/folder.md
/// "`check(owner)`"): after [`recover`], each file under a declared
/// place whose text differs from the tip's (changed, new or gone) is
/// committed as one change from outside sesh, recorded, and its place's
/// feature told. Files outside every declared place are left alone.
/// How many files were taken in.
pub(crate) async fn check(w: &Within<'_>) -> Result<u64, Refusal> {
    let (k, owner, _, rows, now) = w.parts();
    recover(w).await?;
    let dir = k.seams.folders.dir(owner.as_str())?;
    let lock = k.seams.folders.lock(owner.as_str());
    let held = lock.lock().await;
    let places: Vec<&'static str> = k
        .registry
        .iter()
        .flat_map(|f| f.keeps.folder.iter().map(|p| p.at))
        .collect();
    let d = dir.clone();
    type Found = (
        Option<String>,
        Vec<(String, Option<String>, Option<Vec<u8>>)>,
    );
    let (tip, drift): Found = blocking(move || {
        if kind_of(&d).map_err(Refusal::from)?.is_none() {
            return Ok((None, vec![]));
        }
        let repo = git::Repo::open(&d)?;
        let at_tip = repo.files()?;
        let mut drift = vec![];
        let mut on_disk = BTreeSet::new();
        for place in &places {
            for (path, _) in disk_walk(&d, place)? {
                let Some(b) = disk_read(&d, &path)? else {
                    continue;
                };
                on_disk.insert(path.clone());
                let was = at_tip.get(&path).cloned();
                if was.as_deref() != Some(git::blob_id(&b).as_str()) {
                    drift.push((path, was, Some(b)));
                }
            }
        }
        for (path, v) in &at_tip {
            if places.iter().any(|p| path.starts_with(p)) && !on_disk.contains(path) {
                drift.push((path.clone(), Some(v.clone()), None));
            }
        }
        Ok((repo.tip()?, drift))
    })
    .await?;
    if drift.is_empty() {
        return Ok(0);
    }
    let (ids, new_tip) = take_in(k, owner, &dir, tip, &drift, now).await?;
    drop(held);
    changes::settle(&rows, &ids, Some(&new_tip), now).await?;
    let told: Vec<String> = drift.iter().map(|(p, _, _)| p.clone()).collect();
    tell(w, &told).await?;
    Ok(told.len() as u64)
}

/// What the operator's commands read of a folder, for the core alone:
/// every declared place, whoever's it is.
pub(crate) mod whole {
    // The operator's `sesh folder` commands (`core/commands.rs`).
    use super::*;

    /// Where `owner`'s folder is on the gateway's volume.
    pub(crate) fn place(k: &Kernel, owner: &Owner) -> Result<String, Refusal> {
        Ok(k.seams
            .folders
            .dir(owner.as_str())?
            .to_string_lossy()
            .into_owned())
    }

    fn places(k: &Kernel) -> Vec<&'static str> {
        k.registry
            .iter()
            .flat_map(|f| f.keeps.folder.iter().map(|p| p.at))
            .collect()
    }

    /// Every file under every declared place, with its size and when it
    /// last changed.
    pub(crate) async fn list(w: &Within<'_>) -> Result<Vec<Listed>, Refusal> {
        let (k, owner, _, rows, _) = w.parts();
        let dir = k.seams.folders.dir(owner.as_str())?;
        let places = places(k);
        let found = blocking(move || {
            let mut out = vec![];
            for p in places {
                out.extend(disk_walk(&dir, p)?);
            }
            Ok(out)
        })
        .await?;
        let digests: Vec<String> = found.iter().map(|(p, _)| paths::digest(p)).collect();
        let when = changes::last_changed(&rows, &digests).await?;
        Ok(found
            .into_iter()
            .zip(digests)
            .map(|((path, size), d)| Listed {
                path,
                size,
                at: when.get(&d).copied().unwrap_or(0),
            })
            .collect())
    }

    /// One file under a declared place.
    pub(crate) async fn read(w: &Within<'_>, path: &str) -> Result<Option<Text>, Refusal> {
        let (k, owner, _, _, _) = w.parts();
        paths::check(path).map_err(|e| Refusal::Invalid(Words::new(e.words())))?;
        if owner_of(k.registry, path).is_none() {
            return Err(Refusal::Invalid(UNDECLARED));
        }
        let dir = k.seams.folders.dir(owner.as_str())?;
        let p = path.to_string();
        let bytes = blocking(move || Ok(disk_read(&dir, &p)?)).await?;
        Ok(bytes.map(|b| text_of(&b)))
    }

    /// Tells every place whose feature follows its files (`changed`) of
    /// every file under it, even none, so each brings its search items in
    /// step with the files alone (specs/120 FR-014). How many places.
    pub(crate) async fn reindex(w: &Within<'_>) -> Result<u64, Refusal> {
        let (k, owner, _, _, _) = w.parts();
        let dir = k.seams.folders.dir(owner.as_str())?;
        let core = Actor::Core {
            owner: owner.clone(),
        };
        let mut told = 0;
        for f in k.registry {
            for place in f.keeps.folder {
                let Some(changed) = place.changed else {
                    continue;
                };
                let (d, at) = (dir.clone(), place.at);
                let paths: Vec<String> = blocking(move || Ok(disk_walk(&d, at)?))
                    .await?
                    .into_iter()
                    .map(|(p, _)| p)
                    .collect();
                let mut cx = w.cx_as(f, &core);
                changed(&mut cx, paths).await?;
                told += 1;
            }
        }
        Ok(told)
    }

    /// Removes the folder whole: the directory with its repository, and
    /// every record of a change to it. Each place's feature is told of
    /// the files that went, so its search items go. How many files.
    pub(crate) async fn remove(w: &Within<'_>) -> Result<u64, Refusal> {
        let (k, owner, _, rows, _) = w.parts();
        let dir = k.seams.folders.dir(owner.as_str())?;
        let lock = k.seams.folders.lock(owner.as_str());
        let held = lock.lock().await;
        let places = places(k);
        let d = dir.clone();
        let gone = blocking(move || {
            let mut out = vec![];
            for p in places {
                out.extend(disk_walk(&d, p)?.into_iter().map(|(p, _)| p));
            }
            match std::fs::remove_dir_all(&d) {
                Ok(()) => Ok(out),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(out),
                Err(_) => Err(Refusal::Unavailable(UNWRITABLE)),
            }
        })
        .await?;
        drop(held);
        changes::forget_all(&rows).await?;
        tell(w, &gone).await?;
        Ok(gone.len() as u64)
    }
}

impl Kernel {
    /// Recovery and the check for every person, as housekeeping
    /// (FR-020): at start and on its timer. How many files were taken
    /// in; a person whose folder can't be checked is passed over.
    pub async fn folders_check(&self) -> u64 {
        let mut taken = 0;
        for name in self.directory.owners() {
            let owner = Owner(name);
            taken += self.folder_check(&owner).await.unwrap_or(0);
        }
        taken
    }

    /// Recovery and the check for one person.
    pub async fn folder_check(&self, owner: &Owner) -> Result<u64, Refusal> {
        self.with_core(owner, |w| Box::pin(async move { check(&w).await }))
            .await
            .map_err(Refusal::from)
    }
}

#[cfg(test)]
mod tests;
