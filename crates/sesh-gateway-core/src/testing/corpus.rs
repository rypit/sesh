//! The file corpus (specs/103, specs/106): made-up files of every kind a
//! person may send, in `fixtures/files/`, and their manifest,
//! `corpus.toml`, which says what sesh does with each. Test builds only.
//!
//! [`check`] holds the manifest and the directory to each other (FR-002);
//! [`Differences`] collects what a test found against what a row expects,
//! and fails once, with all of it (FR-006).

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The most one fixture may weigh.
pub(crate) const MAX_FILE: u64 = 256 << 10;
/// The most the whole corpus may weigh.
pub(crate) const MAX_TOTAL: u64 = 2 << 20;
/// The manifest's own name, in the corpus's directory.
pub(crate) const MANIFEST: &str = "corpus.toml";

const GROUPS: [&str; 5] = ["picture", "text", "scan", "made", "hostile"];

/// The committed corpus's directory.
pub(crate) fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/files")
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manifest {
    pub file: Vec<Row>,
}

/// One fixture and what happens to it today.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Row {
    pub id: String,
    /// The fixture in the directory; empty for a made row.
    #[serde(default)]
    pub file: String,
    pub group: String,
    /// The type it is sent as.
    pub kind: String,
    /// The name it is sent under, when not `file`.
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub sha256: String,
    pub made_by: String,
    /// A made row: the action that makes it, and its arguments as JSON.
    #[serde(default)]
    pub make: Option<Make>,
    /// What the fake converter answers for the file, as the converter's
    /// contract has it (specs/106 contracts/converter.md); none: its
    /// default (text as text).
    #[serde(default)]
    pub converter: Option<toml::Table>,
    /// What the fake model answers when it reads the picture.
    #[serde(default)]
    pub reading: String,
    /// The photo metadata the file holds.
    #[serde(default)]
    pub photo: Option<Photo>,
    pub today: Today,
    /// What the real stack gave: `household_stack`'s corpus step reads
    /// it; here only its shape is checked.
    #[serde(default)]
    pub real: Option<toml::Table>,
    /// What the plan wants, and which step changes it. For people.
    pub later: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Make {
    pub action: String,
    pub args: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Photo {
    pub taken: String,
    #[serde(default)]
    pub zone: Option<String>,
    #[serde(default)]
    pub lat: Option<f64>,
    #[serde(default)]
    pub lon: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Today {
    /// `read`, or `unread: <the gateway's reason>`.
    pub chat: String,
    /// Words `files.read` returns.
    #[serde(default)]
    pub words: Vec<String>,
    /// Words `library.search` finds it by.
    pub found_by: String,
}

impl Row {
    /// The name it is sent under.
    pub fn sent_as(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.file)
    }

    /// The fixture's bytes; none for a made row.
    pub fn bytes(&self, dir: &Path) -> Vec<u8> {
        if self.file.is_empty() {
            return Vec::new();
        }
        std::fs::read(dir.join(&self.file))
            .unwrap_or_else(|e| panic!("{}: {}: {e}", self.id, self.file))
    }
}

/// The manifest in `dir`.
pub(crate) fn load(dir: &Path) -> Result<Manifest, String> {
    let text =
        std::fs::read_to_string(dir.join(MANIFEST)).map_err(|e| format!("{MANIFEST}: {e}"))?;
    toml::from_str(&text).map_err(|e| format!("{MANIFEST}: {e}"))
}

/// What is wrong between the manifest in `dir` and the files beside it:
/// nothing when the corpus is whole.
pub(crate) fn check(dir: &Path) -> Vec<String> {
    let m = match load(dir) {
        Ok(m) => m,
        Err(e) => return vec![e],
    };
    let mut problems = Vec::new();
    let mut ids = BTreeSet::new();
    let mut named = BTreeSet::new();
    for r in &m.file {
        if !ids.insert(r.id.clone()) {
            problems.push(format!("{}: two rows have this id", r.id));
        }
        if !GROUPS.contains(&r.group.as_str()) {
            problems.push(format!("{}: no such group, {}", r.id, r.group));
        }
        if r.made_by.trim().is_empty() || r.later.trim().is_empty() {
            problems.push(format!(
                "{}: says neither how it was made nor what comes later",
                r.id
            ));
        }
        let real = r.real.as_ref().and_then(|x| x.get("chat")?.as_str());
        for s in std::iter::once(r.today.chat.as_str()).chain(real) {
            if s != "read" && !s.starts_with("unread: ") {
                problems.push(format!("{}: {s:?} is neither read nor unread", r.id));
            }
        }
        if r.photo.as_ref().is_some_and(|p| p.taken.is_empty()) {
            problems.push(format!("{}: a photo's metadata names no time taken", r.id));
        }
        if r.group == "made" {
            if r.make.is_none() || !r.file.is_empty() {
                problems.push(format!("{}: a made row names an action and no file", r.id));
            }
            continue;
        }
        if r.file.is_empty() {
            problems.push(format!("{}: names no file", r.id));
            continue;
        }
        named.insert(r.file.clone());
        let Ok(bytes) = std::fs::read(dir.join(&r.file)) else {
            problems.push(format!("{}: {} is not in the corpus", r.id, r.file));
            continue;
        };
        let hash: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if hash != r.sha256 {
            problems.push(format!("{}: {} has another hash, {hash}", r.id, r.file));
        }
        if bytes.len() as u64 > MAX_FILE {
            problems.push(format!("{}: {} is over {MAX_FILE} bytes", r.id, r.file));
        }
    }
    let mut total = 0u64;
    let entries = std::fs::read_dir(dir).map(|d| d.flatten().collect::<Vec<_>>());
    for e in entries.unwrap_or_default() {
        let name = e.file_name().to_string_lossy().to_string();
        if name == MANIFEST {
            continue;
        }
        total += e.metadata().map(|m| m.len()).unwrap_or(0);
        if !named.contains(&name) {
            problems.push(format!("{name} has no row in {MANIFEST}"));
        }
    }
    if total > MAX_TOTAL {
        problems.push(format!("the corpus is {total} bytes, over {MAX_TOTAL}"));
    }
    problems
}

/// What a test found that a row didn't expect, collected so that every
/// row is checked before the test fails.
#[derive(Default)]
pub(crate) struct Differences(Vec<[String; 4]>);

impl Differences {
    /// Notes a difference when `found` isn't `expected`.
    pub fn same(&mut self, row: &str, step: &str, expected: impl ToString, found: impl ToString) {
        let (e, f) = (expected.to_string(), found.to_string());
        if e != f {
            self.0.push([row.into(), step.into(), e, f]);
        }
    }

    /// Notes a difference when `ok` is false.
    pub fn holds(&mut self, row: &str, step: &str, expected: impl ToString, ok: bool) {
        if !ok {
            self.0.push([
                row.into(),
                step.into(),
                expected.to_string(),
                "not so".into(),
            ]);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The differences as a table, one a line.
    pub fn table(&self) -> String {
        let mut out = String::from("row | step | expected | found\n");
        for [r, s, e, f] in &self.0 {
            out.push_str(&format!("{r} | {s} | {e} | {f}\n"));
        }
        out
    }

    /// Fails with every difference, if there is any.
    pub fn finish(self) {
        assert!(
            self.is_empty(),
            "{} difference(s) from the corpus manifest:\n{}",
            self.0.len(),
            self.table()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sesh-corpus-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    const ROW: &str = r#"
[[file]]
id = "notes"
file = "notes.txt"
group = "text"
kind = "text/plain"
sha256 = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
made_by = "an empty file"
today = { chat = "read", found_by = "notes" }
later = "unchanged"
"#;

    #[test]
    fn the_check_names_a_missing_file_a_stray_one_and_a_changed_one() {
        let d = temp("check");
        std::fs::write(d.join(MANIFEST), ROW).unwrap();
        assert_eq!(check(&d), ["notes: notes.txt is not in the corpus"]);
        std::fs::write(d.join("notes.txt"), b"").unwrap();
        assert!(check(&d).is_empty(), "{:?}", check(&d));
        std::fs::write(d.join("stray.png"), b"x").unwrap();
        assert_eq!(check(&d), ["stray.png has no row in corpus.toml"]);
        std::fs::remove_file(d.join("stray.png")).unwrap();
        std::fs::write(d.join("notes.txt"), b"changed").unwrap();
        assert!(check(&d)[0].starts_with("notes: notes.txt has another hash"));
        std::fs::write(d.join("notes.txt"), vec![0u8; MAX_FILE as usize + 1]).unwrap();
        assert!(check(&d).iter().any(|p| p.contains("is over")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn differences_are_all_told_at_once() {
        let mut d = Differences::default();
        d.same("a", "read", "read", "read");
        d.same("a", "kept", "kept", "not kept");
        d.holds("b", "found", "found by its name", false);
        assert_eq!(
            d.table(),
            "row | step | expected | found\na | kept | kept | not kept\nb | found | found by its name | not so\n"
        );
    }

    /// FR-002: the committed corpus and its manifest agree.
    #[test]
    fn the_committed_corpus_is_whole() {
        let problems = check(&dir());
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}
