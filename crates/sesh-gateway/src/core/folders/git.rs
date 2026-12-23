//! The one module that reaches git (specs/108 research R1, ADR 0104):
//! each person's folder is a bare repository written by `gix`, with no C
//! library and no `git` binary. History is one branch of first-parent
//! commits (sesh never merges), never rewritten (research R3), with no
//! reflog.
//!
//! Everything here is blocking: callers run it off the async threads.
//! Every commit's message is fixed words the core gives, never a file's
//! text or a path.

use gix::ObjectId;
use gix::objs::tree::{Entry, EntryKind};
use gix::refs::transaction::{Change, LogChange, PreviousValue, RefEdit, RefLog};
use gix::refs::{FullName, Target};
use std::collections::BTreeMap;
use std::path::Path;

/// The branch every folder's history is on.
const BRANCH: &str = "refs/heads/main";

/// Why git couldn't do it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitError {
    /// The branch moved since the caller read it: someone else's change
    /// came first.
    Moved,
    /// The disk or the repository refused (full, unwritable, damaged).
    Disk,
}

impl<E: std::error::Error> From<E> for GitError {
    fn from(_: E) -> Self {
        GitError::Disk
    }
}

/// A version of one file: the commit it is in, its blob and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub commit: String,
    pub blob: String,
    /// Seconds since the epoch, the change's own time.
    pub at: i64,
    /// The commit's fixed message.
    pub message: String,
}

/// One person's folder's history.
pub struct Repo {
    repo: gix::Repository,
}

fn hex(id: impl AsRef<gix::oid>) -> String {
    id.as_ref().to_hex().to_string()
}

fn id(s: &str) -> Result<ObjectId, GitError> {
    ObjectId::from_hex(s.as_bytes()).map_err(|_| GitError::Disk)
}

/// The version (blob id) `text` would have, computed without writing.
pub fn blob_id(text: &[u8]) -> String {
    gix::objs::compute_hash(gix::hash::Kind::Sha1, gix::object::Kind::Blob, text)
        .map(hex)
        .unwrap_or_default()
}

fn signature(at: i64) -> gix::actor::Signature {
    gix::actor::Signature {
        name: "sesh".into(),
        email: "sesh".into(),
        time: gix::date::Time {
            seconds: at,
            offset: 0,
        },
    }
}

impl Repo {
    /// The repository at `dir` (its `.git`), made if there is none.
    pub fn open(dir: &Path) -> Result<Repo, GitError> {
        let git = dir.join(".git");
        let repo = if git.join("HEAD").exists() {
            gix::open(&git)?
        } else {
            std::fs::create_dir_all(dir)?;
            gix::init_bare(&git)?
        };
        Ok(Repo { repo })
    }

    /// The branch's tip, if anything was ever written.
    pub fn tip(&self) -> Result<Option<String>, GitError> {
        match self.repo.try_find_reference(BRANCH)? {
            Some(r) => Ok(r.target().try_id().map(hex)),
            None => Ok(None),
        }
    }

    fn tree_of(&self, commit: ObjectId) -> Result<ObjectId, GitError> {
        let c = self.repo.find_commit(commit)?;
        Ok(c.tree_id()?.detach())
    }

    /// Every file of the tree `tree`, by its path, with its blob.
    fn flatten(&self, tree: ObjectId) -> Result<BTreeMap<String, ObjectId>, GitError> {
        let mut out = BTreeMap::new();
        let mut todo = vec![(String::new(), tree)];
        while let Some((prefix, t)) = todo.pop() {
            let tree = self.repo.find_tree(t)?;
            for e in tree.decode()?.entries.iter() {
                let name = format!("{prefix}{}", e.filename);
                if e.mode.is_tree() {
                    todo.push((format!("{name}/"), e.oid.to_owned()));
                } else if e.mode.is_blob() {
                    out.insert(name, e.oid.to_owned());
                }
            }
        }
        Ok(out)
    }

    /// Writes the trees for `files` and returns the top one's id.
    fn build(&self, files: &BTreeMap<String, ObjectId>) -> Result<ObjectId, GitError> {
        // Group by the first segment; recurse for folders.
        let mut here: BTreeMap<String, ObjectId> = BTreeMap::new();
        let mut below: BTreeMap<String, BTreeMap<String, ObjectId>> = BTreeMap::new();
        for (path, blob) in files {
            match path.split_once('/') {
                Some((dir, rest)) => {
                    below
                        .entry(dir.to_string())
                        .or_default()
                        .insert(rest.to_string(), *blob);
                }
                None => {
                    here.insert(path.clone(), *blob);
                }
            }
        }
        let mut entries = vec![];
        for (name, blob) in here {
            entries.push(Entry {
                mode: EntryKind::Blob.into(),
                filename: name.into(),
                oid: blob,
            });
        }
        for (name, sub) in below {
            entries.push(Entry {
                mode: EntryKind::Tree.into(),
                filename: name.into(),
                oid: self.build(&sub)?,
            });
        }
        entries.sort();
        Ok(self
            .repo
            .write_object(gix::objs::Tree { entries })?
            .detach())
    }

    /// Every file at the tip, by its path, with its version.
    pub fn files(&self) -> Result<BTreeMap<String, String>, GitError> {
        let Some(tip) = self.tip()? else {
            return Ok(BTreeMap::new());
        };
        let tree = self.tree_of(id(&tip)?)?;
        Ok(self
            .flatten(tree)?
            .into_iter()
            .map(|(p, b)| (p, hex(b)))
            .collect())
    }

    /// The text of the blob `version`.
    pub fn blob(&self, version: &str) -> Result<Option<Vec<u8>>, GitError> {
        match self.repo.try_find_object(id(version)?)? {
            Some(o) if o.kind == gix::object::Kind::Blob => Ok(Some(o.data.clone())),
            _ => Ok(None),
        }
    }

    /// `path`'s text and version at the tip.
    pub fn read(&self, path: &str) -> Result<Option<(Vec<u8>, String)>, GitError> {
        let Some(v) = self.files()?.remove(path) else {
            return Ok(None);
        };
        Ok(self.blob(&v)?.map(|t| (t, v)))
    }

    /// Writes one commit on the tip `expected` (`None` for the first):
    /// each `(path, Some(text))` is written, each `(path, None)` removed.
    /// Refused as [`GitError::Moved`] if the branch is no longer there.
    /// Returns the new tip and each written path's version.
    pub fn commit(
        &self,
        expected: Option<&str>,
        changes: &[(String, Option<Vec<u8>>)],
        message: &str,
        at: i64,
    ) -> Result<(String, Vec<(String, String)>), GitError> {
        let parent = expected.map(id).transpose()?;
        let mut files = match parent {
            Some(p) => self.flatten(self.tree_of(p)?)?,
            None => BTreeMap::new(),
        };
        let mut written = vec![];
        for (path, text) in changes {
            match text {
                Some(t) => {
                    let b = self.repo.write_blob(t)?.detach();
                    files.insert(path.clone(), b);
                    written.push((path.clone(), hex(b)));
                }
                None => {
                    files.remove(path);
                }
            }
        }
        let tree = self.build(&files)?;
        let tip = self.write_commit(tree, parent, message, at)?;
        self.move_branch(parent, tip)?;
        Ok((hex(tip), written))
    }

    /// Writes one commit on the tip `expected` that moves each `(from,
    /// to)`: the same blob at the new path and nothing at the old, so no
    /// version changes. Refused as [`GitError::Moved`] if the branch is
    /// no longer there. The new tip.
    pub fn rename(
        &self,
        expected: Option<&str>,
        moves: &[(String, String)],
        message: &str,
        at: i64,
    ) -> Result<String, GitError> {
        let parent = expected.map(id).transpose()?;
        let mut files = match parent {
            Some(p) => self.flatten(self.tree_of(p)?)?,
            None => BTreeMap::new(),
        };
        for (from, to) in moves {
            if let Some(b) = files.remove(from) {
                files.insert(to.clone(), b);
            }
        }
        let tree = self.build(&files)?;
        let tip = self.write_commit(tree, parent, message, at)?;
        self.move_branch(parent, tip)?;
        Ok(hex(tip))
    }

    fn write_commit(
        &self,
        tree: ObjectId,
        parent: Option<ObjectId>,
        message: &str,
        at: i64,
    ) -> Result<ObjectId, GitError> {
        let commit = gix::objs::Commit {
            tree,
            parents: parent.into_iter().collect(),
            author: signature(at),
            committer: signature(at),
            encoding: None,
            message: message.into(),
            extra_headers: vec![],
        };
        Ok(self.repo.write_object(&commit)?.detach())
    }

    /// Moves the branch from `from` to `to`, only if it is still at
    /// `from` (or absent, for `None`).
    fn move_branch(&self, from: Option<ObjectId>, to: ObjectId) -> Result<(), GitError> {
        let expected = match from {
            Some(f) => PreviousValue::MustExistAndMatch(Target::Object(f)),
            None => PreviousValue::MustNotExist,
        };
        let edit = RefEdit {
            change: Change::Update {
                log: LogChange {
                    mode: RefLog::AndReference,
                    force_create_reflog: false,
                    message: "".into(),
                },
                expected,
                new: Target::Object(to),
            },
            name: FullName::try_from(BRANCH).map_err(|_| GitError::Disk)?,
            deref: false,
        };
        match self.repo.edit_references_as(Some(edit), None) {
            Ok(_) => Ok(()),
            Err(_) => {
                // Whether it failed because someone else moved it.
                let now = self.tip()?;
                if now.as_deref() != from.map(hex).as_deref() {
                    Err(GitError::Moved)
                } else {
                    Err(GitError::Disk)
                }
            }
        }
    }

    /// The first-parent commits from the tip back, newest first.
    fn chain(&self) -> Result<Vec<ObjectId>, GitError> {
        let mut out = vec![];
        let mut next = self.tip()?.map(|t| id(&t)).transpose()?;
        while let Some(c) = next {
            out.push(c);
            let commit = self.repo.find_commit(c)?;
            next = commit.parent_ids().next().map(|p| p.detach());
        }
        Ok(out)
    }

    /// `path`'s versions, newest first: each commit where its blob
    /// changed (a removal is not a version).
    pub fn versions(&self, path: &str) -> Result<Vec<Version>, GitError> {
        let chain = self.chain()?;
        let mut out: Vec<Version> = vec![];
        // Oldest first, so each version is the commit that wrote it.
        let mut last: Option<ObjectId> = None;
        for c in chain.iter().rev() {
            let blob = self.flatten(self.tree_of(*c)?)?.remove(path);
            if let Some(b) = blob
                && blob != last
            {
                let commit = self.repo.find_commit(*c)?;
                let decoded = commit.decode()?;
                out.push(Version {
                    commit: hex(c),
                    blob: hex(b),
                    at: decoded.time()?.seconds,
                    message: decoded.message.to_string(),
                });
            }
            last = blob;
        }
        out.reverse();
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> tempdir::Dir {
        tempdir::Dir::new()
    }

    mod tempdir {
        /// A folder under the system's temp folder, removed after.
        pub struct Dir(pub std::path::PathBuf);
        impl Dir {
            pub fn new() -> Dir {
                use std::sync::atomic::{AtomicU64, Ordering};
                static N: AtomicU64 = AtomicU64::new(0);
                let p = std::env::temp_dir().join(format!(
                    "sesh-git-{}-{}",
                    std::process::id(),
                    N.fetch_add(1, Ordering::Relaxed)
                ));
                std::fs::create_dir_all(&p).unwrap();
                Dir(p)
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    fn put(r: &Repo, tip: Option<&str>, path: &str, text: &str, at: i64) -> String {
        r.commit(
            tip,
            &[(path.to_string(), Some(text.as_bytes().to_vec()))],
            "edit by agent in chat",
            at,
        )
        .unwrap()
        .0
    }

    #[test]
    fn gix_writes_a_commit_on_a_new_repository_and_reads_it_back() {
        let d = dir();
        let r = Repo::open(&d.0).unwrap();
        assert_eq!(r.tip().unwrap(), None);
        let tip = put(
            &r,
            None,
            "memory/people/dad.md",
            "Drives a blue truck.\n",
            100,
        );
        assert_eq!(r.tip().unwrap().as_deref(), Some(tip.as_str()));
        let (text, v) = r.read("memory/people/dad.md").unwrap().unwrap();
        assert_eq!(text, b"Drives a blue truck.\n");
        assert_eq!(v.len(), 40);
        assert_eq!(r.read("memory/nothing.md").unwrap(), None);
        // Opened again, it is the same repository.
        let again = Repo::open(&d.0).unwrap();
        assert_eq!(again.tip().unwrap(), Some(tip));
        // No reflog is kept.
        assert!(!d.0.join(".git/logs/refs/heads/main").exists());
    }

    #[test]
    fn gix_reads_a_paths_versions_newest_first() {
        let d = dir();
        let r = Repo::open(&d.0).unwrap();
        let t1 = put(&r, None, "memory/a.md", "one\n", 100);
        let t2 = put(&r, Some(&t1), "memory/b.md", "other\n", 200);
        let t3 = put(&r, Some(&t2), "memory/a.md", "two\n", 300);
        let v = r.versions("memory/a.md").unwrap();
        assert_eq!(v.len(), 2, "b's commit isn't a version of a");
        assert_eq!(v[0].commit, t3);
        assert_eq!(v[0].at, 300);
        assert_eq!(v[1].at, 100);
        assert_eq!(v[0].message, "edit by agent in chat");
        assert_eq!(r.blob(&v[1].blob).unwrap().unwrap(), b"one\n");
    }

    #[test]
    fn a_commit_on_a_tip_that_moved_is_refused() {
        let d = dir();
        let r = Repo::open(&d.0).unwrap();
        let t1 = put(&r, None, "memory/a.md", "one\n", 100);
        put(&r, Some(&t1), "memory/a.md", "two\n", 200);
        let late = r.commit(
            Some(&t1),
            &[("memory/a.md".into(), Some(b"three\n".to_vec()))],
            "edit",
            300,
        );
        assert_eq!(late, Err(GitError::Moved));
        let first = r.commit(None, &[("x.md".into(), Some(b"x".to_vec()))], "add", 1);
        assert_eq!(first, Err(GitError::Moved));
    }
}
