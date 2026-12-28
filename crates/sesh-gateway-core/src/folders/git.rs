//! The one module that reaches git (specs/119 research R2, ADR 0113):
//! each person's folder is a git repository written by `gix`, with no C
//! library and no `git` program. The person's files are plain files in
//! the folder and the repository is beside them (`.git/`); this module
//! writes objects and the branch, never the files themselves and never
//! an index. History is one branch of first-parent commits (sesh never
//! merges), never rewritten, with no reflog and no remote.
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

/// The branch every folder's history is on, and what `HEAD` names.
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

/// Whether `s` is shaped like a version: 40 hex digits.
pub fn is_version(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// sesh's signature at `at`, with the owner's offset then (specs/124).
fn signature(at: i64, offset: i32) -> gix::actor::Signature {
    gix::actor::Signature {
        name: "sesh".into(),
        email: "sesh".into(),
        time: gix::date::Time {
            seconds: at,
            offset,
        },
    }
}

/// How a repository is opened: nothing of the machine's or a user's git
/// configuration is read, and no reflog is kept.
fn options() -> gix::open::Options {
    gix::open::Options::isolated().config_overrides(["core.logAllRefUpdates=false"])
}

impl Repo {
    /// The repository of the folder `dir` (its `.git`, beside the files),
    /// made if there is none.
    pub fn open(dir: &Path) -> Result<Repo, GitError> {
        let repo = if dir.join(".git").join("HEAD").exists() {
            gix::open_opts(dir, options())?
        } else {
            std::fs::create_dir_all(dir)?;
            gix::ThreadSafeRepository::init_opts(
                dir,
                gix::create::Kind::WithWorktree,
                gix::create::Options::default(),
                options(),
            )?
            .to_thread_local()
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
        // Group by the first piece; recurse for directories.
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

    /// `path`'s text and version at the tip: the tests' way to see what
    /// a commit holds (the store reads the file itself).
    #[cfg(test)]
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
        at: &sesh_core::time::At,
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

    fn write_commit(
        &self,
        tree: ObjectId,
        parent: Option<ObjectId>,
        message: &str,
        at: &sesh_core::time::At,
    ) -> Result<ObjectId, GitError> {
        let commit = gix::objs::Commit {
            tree,
            parents: parent.into_iter().collect(),
            author: signature(at.secs(), at.offset()),
            committer: signature(at.secs(), at.offset()),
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
pub(crate) mod tests {
    use super::*;

    /// A directory under the system's temporary one, removed after.
    pub(crate) struct Dir(pub std::path::PathBuf);

    impl Dir {
        pub(crate) fn new() -> Dir {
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

    const WORDS: &str = "changed, from chat";

    fn put(r: &Repo, tip: Option<&str>, path: &str, text: &str, at: i64) -> String {
        r.commit(
            tip,
            &[(path.to_string(), Some(text.as_bytes().to_vec()))],
            WORDS,
            &sesh_core::time::At::utc(at),
        )
        .unwrap()
        .0
    }

    /// An ordinary `git` in `dir`, reading nothing of the machine's
    /// configuration: its output, or `None` where there is no `git`.
    pub(crate) fn git(dir: &Path, args: &[&str]) -> Option<String> {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .ok()?;
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    #[test]
    fn a_commit_lands_on_a_fresh_repository_whose_files_are_beside_it() {
        // specs/119 T005 (research R2 "To prove first")
        let d = Dir::new();
        // The person's file is a plain file in the folder; git's objects
        // are beside it.
        std::fs::create_dir_all(d.0.join("memory/people")).unwrap();
        std::fs::write(d.0.join("memory/people/dad.md"), "Drives a blue truck.\n").unwrap();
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
        assert!(is_version(&v));
        assert_eq!(v, blob_id(b"Drives a blue truck.\n"));
        assert_eq!(r.read("memory/nothing.md").unwrap(), None);
        // The file is untouched, and the repository is `.git` beside it.
        assert_eq!(
            std::fs::read_to_string(d.0.join("memory/people/dad.md")).unwrap(),
            "Drives a blue truck.\n"
        );
        assert!(d.0.join(".git/HEAD").exists());
        // Opened again, it is the same repository.
        let again = Repo::open(&d.0).unwrap();
        assert_eq!(again.tip().unwrap(), Some(tip));
        // No reflog is kept, and no remote is named.
        assert!(!d.0.join(".git/logs/refs/heads/main").exists());
        let config = std::fs::read_to_string(d.0.join(".git/config")).unwrap();
        assert!(!config.contains("[remote"), "{config}");
    }

    #[test]
    fn a_second_commit_replaces_one_paths_blob_and_keeps_the_rest() {
        let d = Dir::new();
        let r = Repo::open(&d.0).unwrap();
        let t1 = put(&r, None, "memory/a.md", "one\n", 100);
        let t2 = put(&r, Some(&t1), "memory/people/b.md", "other\n", 200);
        let t3 = put(&r, Some(&t2), "memory/a.md", "two\n", 300);
        let files = r.files().unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files["memory/a.md"], blob_id(b"two\n"));
        assert_eq!(files["memory/people/b.md"], blob_id(b"other\n"));
        // A path's history, newest first, and a blob by its id.
        let v = r.versions("memory/a.md").unwrap();
        assert_eq!(v.len(), 2, "b's commit isn't a version of a");
        assert_eq!(v[0].commit, t3);
        assert_eq!(v[0].at, 300);
        assert_eq!(v[1].at, 100);
        assert_eq!(v[0].message, WORDS, "exactly the fixed words given");
        assert_eq!(r.blob(&v[1].blob).unwrap().unwrap(), b"one\n");
        // A removal takes the path out and keeps its earlier versions.
        let (t4, _) = r
            .commit(
                Some(&t3),
                &[("memory/a.md".into(), None)],
                "removed, from you",
                &sesh_core::time::At::utc(400),
            )
            .unwrap();
        assert_eq!(r.files().unwrap().len(), 1);
        assert_eq!(r.versions("memory/a.md").unwrap().len(), 2);
        assert_eq!(r.tip().unwrap(), Some(t4));
    }

    #[test]
    fn a_commit_carries_the_owners_offset() {
        // specs/124 FR-006.
        let d = Dir::new();
        let r = Repo::open(&d.0).unwrap();
        let (tip, _) = r
            .commit(
                None,
                &[("x.md".into(), Some(b"x".to_vec()))],
                WORDS,
                &sesh_core::time::At::in_zone(1_798_398_660, "America/New_York"),
            )
            .unwrap();
        let c = r.repo.find_commit(id(&tip).unwrap()).unwrap();
        let t = c.time().unwrap();
        assert_eq!((t.seconds, t.offset), (1_798_398_660, -18_000));
    }

    #[test]
    fn a_commit_on_a_tip_that_moved_is_refused() {
        let d = Dir::new();
        let r = Repo::open(&d.0).unwrap();
        let t1 = put(&r, None, "memory/a.md", "one\n", 100);
        put(&r, Some(&t1), "memory/a.md", "two\n", 200);
        let late = r.commit(
            Some(&t1),
            &[("memory/a.md".into(), Some(b"three\n".to_vec()))],
            WORDS,
            &sesh_core::time::At::utc(300),
        );
        assert_eq!(late, Err(GitError::Moved));
        let first = r.commit(
            None,
            &[("x.md".into(), Some(b"x".to_vec()))],
            WORDS,
            &sesh_core::time::At::utc(1),
        );
        assert_eq!(first, Err(GitError::Moved));
    }

    #[test]
    fn an_ordinary_git_reads_what_was_written_and_sesh_reads_on_after_a_gc() {
        // SC-011: a plain `git log` and `git show` in the folder read
        // every change; after `git gc` the module still reads and writes.
        let d = Dir::new();
        let r = Repo::open(&d.0).unwrap();
        let t1 = put(&r, None, "memory/a.md", "one\n", 1_766_500_000);
        let t2 = put(&r, Some(&t1), "memory/a.md", "two\n", 1_766_500_060);
        let Some(log) = git(&d.0, &["log", "--format=%H %an %s"]) else {
            eprintln!("no git program here: the ordinary-git half is not run");
            return;
        };
        assert_eq!(
            log.lines().collect::<Vec<_>>(),
            vec![
                format!("{t2} sesh {WORDS}").as_str(),
                format!("{t1} sesh {WORDS}").as_str()
            ]
        );
        assert_eq!(
            git(&d.0, &["show", &format!("{t1}:memory/a.md")]).unwrap(),
            "one\n"
        );
        assert_eq!(
            git(&d.0, &["show", "HEAD:memory/a.md"]).unwrap(),
            "two\n",
            "HEAD names sesh's branch"
        );
        // No message holds a file's text or a path.
        let all = git(&d.0, &["log", "--format=%B"]).unwrap();
        assert!(!all.contains("memory") && !all.contains("one") && !all.contains("two"));
        git(&d.0, &["gc", "--quiet"]).unwrap();
        let after = Repo::open(&d.0).unwrap();
        assert_eq!(after.tip().unwrap().as_deref(), Some(t2.as_str()));
        assert_eq!(after.read("memory/a.md").unwrap().unwrap().0, b"two\n");
        assert_eq!(after.versions("memory/a.md").unwrap().len(), 2);
        let t3 = put(&after, Some(&t2), "memory/a.md", "three\n", 1_766_500_120);
        assert_eq!(
            git(&d.0, &["show", &format!("{t3}:memory/a.md")]).unwrap(),
            "three\n"
        );
        assert_eq!(after.versions("memory/a.md").unwrap().len(), 3);
    }
}
