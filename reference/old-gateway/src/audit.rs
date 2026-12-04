//! Seam: the only module that writes the audit log (data-model.md, Audit
//! entry). The gateway's database role can only INSERT; it can't read,
//! change or delete entries. If a write fails, the caller refuses the call.

use serde_json::{Value, json};
use sesh_core::util::Locked;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub agent: String,
    pub execution: Option<String>,
    pub connector: Option<String>,
    pub method: Option<String>,
    pub args_summary: Value,
    /// "allowed", "refused", "failed", or "attempted": a call that changes
    /// something, written before it acts (specs/013, ADR 0020); or
    /// "dropped": content the chat relay kept from Open WebUI (specs/018).
    pub outcome: &'static str,
    pub reason: Option<String>,
    /// Links a change's attempt row to its outcome row; made in the
    /// gateway, since it can't read the table back. None for every other row.
    pub call_id: Option<String>,
}

pub enum Audit {
    Postgres {
        db: crate::db::Db,
    },
    /// The eval gateway only (specs/003-model-evals/contracts/gateway-audit-file.md):
    /// one JSON object per line, appended and flushed before the call returns.
    File {
        path: PathBuf,
        lock: tokio::sync::Mutex<()>,
    },
    /// For tests: records entries, or fails every write when `broken`, or
    /// every write after the first `fails_after`.
    Memory {
        entries: Mutex<Vec<Entry>>,
        broken: bool,
        fails_after: Option<usize>,
    },
}

const INSERT: &str = "INSERT INTO audit (agent, execution, connector, method, args_summary, outcome, reason, call_id) \
                      VALUES ($1, $2, $3, $4, $5::text::jsonb, $6, $7, $8)";

/// The only directory the file sink may write under.
pub const FILE_AUDIT_ROOT: &str = "/var/log/sesh-eval/";

impl Audit {
    /// A file sink, refused unless `path` is a plain path under `root`.
    pub fn file_under(path: &str, root: &str) -> anyhow::Result<Self> {
        let p = Path::new(path);
        let plain = p.is_absolute()
            && p.components()
                .all(|c| matches!(c, Component::RootDir | Component::Normal(_)));
        anyhow::ensure!(
            plain && path.starts_with(root) && path.len() > root.len(),
            "the file audit sink must be a file under {root}"
        );
        Ok(Audit::File {
            path: p.to_path_buf(),
            lock: tokio::sync::Mutex::new(()),
        })
    }

    /// The file sink for `file:<path>` URLs, under [`FILE_AUDIT_ROOT`].
    pub fn file(path: &str) -> anyhow::Result<Self> {
        Self::file_under(path, FILE_AUDIT_ROOT)
    }

    pub fn postgres(url: String) -> Self {
        Audit::Postgres {
            db: crate::db::Db::new(url),
        }
    }

    pub fn memory() -> Self {
        Audit::Memory {
            entries: Mutex::default(),
            broken: false,
            fails_after: None,
        }
    }

    /// For tests: a store that accepts `n` writes, then fails.
    pub fn failing_after(n: usize) -> Self {
        Audit::Memory {
            entries: Mutex::default(),
            broken: false,
            fails_after: Some(n),
        }
    }

    /// Writes `e`; then, for a refused agent, tells the refusal alerts
    /// (specs/020 R5).
    pub async fn write(&self, e: &Entry) -> anyhow::Result<()> {
        self.write_entry(e).await?;
        if let (Some(tap), Some(agent)) = (TAP.get(), refused_agent(e)) {
            let _ = tap.send(agent.to_string());
        }
        Ok(())
    }

    async fn write_entry(&self, e: &Entry) -> anyhow::Result<()> {
        match self {
            Audit::File { path, lock } => {
                let _held = lock.lock().await;
                let at_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                let line = json!({
                    "at_ms": at_ms,
                    "agent": e.agent,
                    "execution": e.execution,
                    "connector": e.connector,
                    "method": e.method,
                    "args_summary": e.args_summary,
                    "outcome": e.outcome,
                    "reason": e.reason,
                    "call_id": e.call_id,
                });
                let mut f = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)?;
                writeln!(f, "{line}")?;
                f.sync_data()?;
                Ok(())
            }
            Audit::Memory {
                entries,
                broken,
                fails_after,
            } => {
                anyhow::ensure!(!broken, "audit store unavailable");
                let mut es = entries.locked();
                anyhow::ensure!(
                    fails_after.is_none_or(|n| es.len() < n),
                    "audit store unavailable"
                );
                es.push(e.clone());
                Ok(())
            }
            Audit::Postgres { db } => {
                // One retry on a closed connection: the write must not be
                // lost to a database restart (FR-010).
                for attempt in 0..2 {
                    let mut guard = db.lock().await?;
                    let c = guard.as_ref().expect("connected");
                    let summary = e.args_summary.to_string();
                    let r = c
                        .execute(
                            INSERT,
                            &[
                                &e.agent,
                                &e.execution,
                                &e.connector,
                                &e.method,
                                &summary,
                                &e.outcome,
                                &e.reason,
                                &e.call_id,
                            ],
                        )
                        .await;
                    match crate::db::Db::done(&mut guard, r) {
                        Ok(_) => return Ok(()),
                        Err(err) if attempt == 0 && err.is_closed() => continue,
                        Err(err) => return Err(err.into()),
                    }
                }
                anyhow::bail!("audit store unavailable")
            }
        }
    }

    /// Deletes rows older than `keep_days` through `audit_prune()`, batch
    /// by batch (specs/020 R4); the gateway can do nothing else to old rows.
    /// The memory and file stores keep no ages: nothing to delete.
    pub async fn prune(&self, keep_days: u32) -> anyhow::Result<u64> {
        let Audit::Postgres { db } = self else {
            return Ok(0);
        };
        let days = i32::try_from(keep_days)?;
        prune_batches(|| async {
            let mut guard = db.lock().await?;
            let c = guard.as_ref().expect("connected");
            let r = c.query_one("SELECT audit_prune($1)", &[&days]).await;
            let row = crate::db::Db::done(&mut guard, r)?;
            Ok(row.get::<_, i64>(0).max(0) as u64)
        })
        .await
    }

    #[cfg(test)]
    pub fn entries(&self) -> Vec<Entry> {
        match self {
            Audit::Memory { entries, .. } => entries.locked().clone(),
            Audit::Postgres { .. } | Audit::File { .. } => Vec::new(),
        }
    }
}

/// Where refused agents' names go once written: the gateway process's one
/// refusal-alert task (`alerts::run`), set at start. Unset (tests, the eval
/// gateway's file store), nothing is sent.
static TAP: std::sync::OnceLock<tokio::sync::mpsc::UnboundedSender<String>> =
    std::sync::OnceLock::new();

/// The refused agents' names, for the alert task; `None` if already taken.
pub fn tap_refusals() -> Option<tokio::sync::mpsc::UnboundedReceiver<String>> {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    TAP.set(tx).ok().map(|_| rx)
}

/// The agent a written row counts against: a refusal of a known agent,
/// not a failed login (`unknown`) or the operator's or gateway's own rows.
pub fn refused_agent(e: &Entry) -> Option<&str> {
    (e.outcome == "refused" && !["unknown", "operator", "gateway"].contains(&e.agent.as_str()))
        .then_some(e.agent.as_str())
}

/// Runs `batch` until it deletes nothing; the total. Yields between
/// batches so other writes keep moving.
pub async fn prune_batches<F, Fut>(mut batch: F) -> anyhow::Result<u64>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<u64>>,
{
    let mut total = 0;
    loop {
        let n = batch().await?;
        if n == 0 {
            return Ok(total);
        }
        total += n;
        tokio::task::yield_now().await;
    }
}

/// The row a prune that deleted rows leaves (specs/020 FR-013).
pub fn pruned(by: &str, n: u64, keep_days: u32) -> Entry {
    Entry {
        agent: by.into(),
        execution: None,
        connector: None,
        method: None,
        args_summary: json!({"deleted": n, "older_than_days": keep_days}),
        outcome: "allowed",
        reason: Some(format!(
            "retention: deleted {n} rows older than {keep_days} days"
        )),
        call_id: None,
    }
}

#[cfg(test)]
mod prune_tests {
    use super::*;

    #[tokio::test]
    async fn retention_runs_batches_until_none_are_left() {
        let left = std::sync::Mutex::new(vec![0u64, 5, 10_000, 10_000]);
        let total = prune_batches(|| {
            let n = left.lock().unwrap().pop().unwrap();
            async move { Ok(n) }
        })
        .await
        .unwrap();
        assert_eq!(total, 20_005);
        assert!(left.lock().unwrap().is_empty());
        let e = pruned("gateway", 20_005, 365);
        assert_eq!(
            e.reason.as_deref(),
            Some("retention: deleted 20005 rows older than 365 days")
        );
        assert_eq!(e.outcome, "allowed");
        // A failing batch stops it, with the error.
        let r = prune_batches(|| async { anyhow::bail!("audit store unavailable") }).await;
        assert!(r.is_err());
        assert_eq!(Audit::memory().prune(365).await.unwrap(), 0);
    }

    #[test]
    fn only_an_agents_refusals_are_counted() {
        let row = |agent: &str, outcome: &'static str| Entry {
            agent: agent.into(),
            execution: None,
            connector: None,
            method: None,
            args_summary: json!({}),
            outcome,
            reason: None,
            call_id: None,
        };
        assert_eq!(refused_agent(&row("alice", "refused")), Some("alice"));
        for (a, o) in [
            ("alice", "allowed"),
            ("alice", "failed"),
            ("unknown", "refused"),
            ("operator", "refused"),
            ("gateway", "refused"),
        ] {
            assert_eq!(refused_agent(&row(a, o)), None, "{a} {o}");
        }
    }
}

#[cfg(test)]
mod file_tests {
    use super::*;

    fn entry(outcome: &'static str) -> Entry {
        Entry {
            agent: "eval".into(),
            execution: Some("x1".into()),
            connector: Some("search".into()),
            method: Some("web".into()),
            args_summary: json!({"query": "varden"}),
            outcome,
            reason: None,
            call_id: None,
        }
    }

    #[test]
    fn refuses_paths_outside_the_root() {
        for bad in [
            "/etc/passwd",
            "/var/log/sesh-eval/../x",
            "var/log/sesh-eval/a",
            "/var/log/sesh-eval/",
            "/var/log/sesh-evalx/a",
        ] {
            assert!(Audit::file(bad).is_err(), "{bad} accepted");
        }
        assert!(Audit::file("/var/log/sesh-eval/audit.jsonl").is_ok());
    }

    #[tokio::test]
    async fn appends_one_json_line_per_entry() {
        let dir = std::env::temp_dir().join(format!("sesh-audit-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("audit.jsonl");
        let _ = std::fs::remove_file(&path);
        let root = format!("{}/", dir.display());
        let a = Audit::file_under(path.to_str().unwrap(), &root).unwrap();
        a.write(&entry("allowed")).await.unwrap();
        a.write(&entry("refused")).await.unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["outcome"], "allowed");
        assert_eq!(lines[1]["outcome"], "refused");
        assert_eq!(lines[1]["method"], "web");
    }

    #[tokio::test]
    async fn a_failed_write_is_an_error() {
        let a = Audit::file_under("/nonexistent-dir/x/audit.jsonl", "/nonexistent-dir/").unwrap();
        assert!(a.write(&entry("allowed")).await.is_err());
    }
}
