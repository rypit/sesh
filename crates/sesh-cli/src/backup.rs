//! `sesh backup` and `sesh restore` (specs/017, ADR 0024): one archive of
//! everything the household's sesh holds, and a stack rebuilt from it.
//!
//! The archive (data-model.md) holds a `pg_dump` of each database, each
//! data volume, sesh's files, and a manifest with versions and a SHA-256 per
//! entry. It holds every secret, so it is written for the operator only,
//! and nothing here prints a value. It is staged first and packed last, so
//! a failure never leaves a partial archive.

use crate::host::compose::Compose;
use crate::secrets::{self, Secrets, refuse};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Where archives go, beside the secrets' own backups.
pub const DIR: &str = "backups";
/// Every database the stack holds (research.md R1).
pub const DATABASES: [&str; 6] = [
    "gateway",
    "openwebui",
    "litellm",
    "infisical",
    "paperless",
    "miniflux",
];
/// sesh's files in its data directory: everything else there is generated
/// by `sesh up`, downloaded, or a backup itself.
pub const FILES: [&str; 6] = [
    "sesh.toml",
    "secrets.env",
    "secrets-meta.toml",
    "gateway",
    "agents",
    // The operator's stylesheet (specs/035).
    sesh_core::THEME_FILE,
];
/// Automatic archives made before a schema step that are kept.
pub const KEEP_PRE_UPGRADE: usize = 5;
pub const PRE_UPGRADE: &str = "-pre-upgrade";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub sesh: String,
    pub schema: u32,
    pub created_at: u64,
    pub databases: Vec<String>,
    pub volumes: Vec<String>,
    /// Every entry but the manifest, by path, with its SHA-256.
    pub entries: BTreeMap<String, String>,
}

/// Whether a volume holds data the archive keeps: not the Postgres volume
/// (the dumps replace it) and not a Redis volume (caches and queues).
pub fn is_data_volume(v: &str) -> bool {
    v != crate::up::POSTGRES_VOLUME && !v.starts_with("redis-")
}

/// The service that writes a volume: its name without the last part
/// (`paperless-media` → `paperless`, `browser-ana-bot-profile` → `browser-ana-bot`).
pub fn writer_of(volume: &str) -> &str {
    for suffix in ["-data", "-media", "-profile"] {
        if let Some(s) = volume.strip_suffix(suffix) {
            return s;
        }
    }
    volume
}

/// `a.b.c` as numbers, for comparing versions.
fn version(v: &str) -> Vec<u64> {
    v.split(['.', '-', '+'])
        .take(3)
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

fn sha256_file(p: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut h = Sha256::new();
    let mut f = std::fs::File::open(p)?;
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Files under `root`, relative, sorted.
fn walk(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = vec![];
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d)? {
            let e = e?;
            let t = e.file_type()?;
            if t.is_dir() {
                stack.push(e.path());
            } else if t.is_file() {
                out.push(e.path().strip_prefix(root)?.to_path_buf());
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Copies a file or a folder, with each file's mode (secrets stay 0600).
fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            let t = e.file_type()?;
            if t.is_dir() || t.is_file() {
                copy_tree(&e.path(), &to.join(e.file_name()))?;
            }
        }
    } else if from.is_file() {
        if let Some(p) = to.parent() {
            std::fs::create_dir_all(p)?;
        }
        // `copy` keeps the permissions.
        std::fs::copy(from, to).with_context(|| format!("can't copy {}", from.display()))?;
    }
    Ok(())
}

/// Free space at `path`, in bytes, if `df` can tell.
fn free_bytes(path: &Path) -> Option<u64> {
    let out = std::process::Command::new("df")
        .args(["-Pk"])
        .arg(path)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let kb: u64 = text
        .lines()
        .nth(1)?
        .split_whitespace()
        .nth(3)?
        .parse()
        .ok()?;
    Some(kb * 1024)
}

fn dir_size(root: &Path) -> Result<u64> {
    let mut n = 0;
    for f in walk(root)? {
        n += std::fs::metadata(root.join(f))?.len();
    }
    Ok(n)
}

fn timestamp(now: u64) -> String {
    // UTC, without a date library: days since the epoch to a calendar date.
    let (days, secs) = (now / 86_400, now % 86_400);
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(mo <= 2);
    format!("{y:04}{mo:02}{d:02}T{h:02}{m:02}{s:02}Z")
}

/// A private folder for staging, removed when dropped.
struct Staging(PathBuf);

impl Staging {
    fn new(dir: &Path, kind: &str) -> Result<Staging> {
        let p = dir
            .join(DIR)
            .join(format!(".{kind}-{}", sesh_core::util::random_hex(6)?));
        secrets::ensure_private_dir(&p)?;
        Ok(Staging(p))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What a backup wrote.
#[derive(Debug)]
pub struct Written {
    pub path: PathBuf,
    pub size: u64,
    pub databases: usize,
    pub volumes: usize,
}

impl Written {
    pub fn report(&self, dir: &Path) -> Vec<String> {
        let shown = self.path.strip_prefix(dir).unwrap_or(&self.path);
        vec![
            format!(
                "backed up to {} ({} MB): {} databases, {} volumes, sesh's files",
                shown.display(),
                self.size.div_ceil(1 << 20),
                self.databases,
                self.volumes
            ),
            "keep it as safe as the server: it holds every secret".into(),
        ]
    }
}

/// `sesh backup` (research.md R1-R4). `label` is empty, or [`PRE_UPGRADE`]
/// for the backup `sesh up` makes before a schema step.
pub fn backup(dir: &Path, compose: &dyn Compose, label: &str) -> Result<Written> {
    let _lock =
        secrets::RotationLock::take(dir).map_err(|e| refuse(format!("can't back up now: {e}")))?;
    backup_locked(dir, compose, label)
}

/// A backup by a command that already holds the lock, or runs within one
/// (`sesh up` before a schema step, which `sesh secret rotate` may run).
pub fn backup_unlocked(dir: &Path, compose: &dyn Compose, label: &str) -> Result<Written> {
    backup_locked(dir, compose, label)
}

fn backup_locked(dir: &Path, compose: &dyn Compose, label: &str) -> Result<Written> {
    secrets::ensure_private_dir(&dir.join(DIR))?;
    let stage = Staging::new(dir, "backup")?;
    let s = &stage.0;
    let image = crate::up::postgres_image();
    let running: Vec<String> = compose
        .ps()?
        .into_iter()
        .filter(|x| x.state == "running")
        .map(|x| x.service)
        .collect();
    // A stopped stack is left stopped (US1 scenario 5).
    let started = !running.iter().any(|x| x == "postgres");
    if started {
        compose.up(&["postgres"])?;
    }
    let result = (|| -> Result<(Vec<String>, Vec<String>)> {
        std::fs::create_dir_all(s.join("db"))?;
        for db in DATABASES {
            // One consistent snapshot per database, while writers go on (R2).
            compose.exec_to_file(
                "postgres",
                &["pg_dump", "-U", "sesh", "-Fc", db],
                &s.join("db").join(format!("{db}.dump")),
            )?;
        }
        std::fs::create_dir_all(s.join("volumes"))?;
        let mut volumes: Vec<String> = compose
            .project_volumes()?
            .into_iter()
            .filter(|v| is_data_volume(v))
            .collect();
        volumes.sort();
        for v in &volumes {
            // Its writer holds still while its files are copied (R3).
            let writer = writer_of(v).to_string();
            let paused = running.contains(&writer);
            if paused {
                compose.pause(&[&writer])?;
            }
            let copied =
                compose.volume_to_file(v, &image, &s.join("volumes").join(format!("{v}.tar")));
            if paused {
                compose.unpause(&[&writer])?;
            }
            copied?;
        }
        for f in FILES {
            copy_tree(&dir.join(f), &s.join("files").join(f))?;
        }
        Ok((DATABASES.iter().map(|d| d.to_string()).collect(), volumes))
    })();
    if started {
        let _ = compose.stop(&["postgres"]);
    }
    let (databases, volumes) = result?;
    let mut entries = BTreeMap::new();
    for f in walk(s)? {
        entries.insert(f.display().to_string(), sha256_file(&s.join(&f))?);
    }
    let now = secrets::now_secs();
    let manifest = Manifest {
        format: 1,
        sesh: sesh_core::VERSION.into(),
        schema: sesh_core::SCHEMA_VERSION,
        created_at: now,
        databases,
        volumes,
        entries,
    };
    std::fs::write(
        s.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)?,
    )?;
    // Packing needs about the staged size again.
    let need = dir_size(s)?;
    if let Some(free) = free_bytes(&dir.join(DIR))
        && free < need
    {
        return Err(refuse(format!(
            "not enough disk for the archive: it needs {} MB, {} MB are free; nothing was written",
            need.div_ceil(1 << 20),
            free / (1 << 20)
        )));
    }
    let path = dir
        .join(DIR)
        .join(format!("sesh-{}{label}.tar.gz", timestamp(now)));
    let partial = path.with_extension("partial");
    let packed = pack(s, &partial);
    if let Err(e) = packed {
        let _ = std::fs::remove_file(&partial);
        return Err(e);
    }
    std::fs::rename(&partial, &path)?;
    if label == PRE_UPGRADE {
        prune(dir)?;
    }
    Ok(Written {
        size: std::fs::metadata(&path)?.len(),
        path,
        databases: manifest.databases.len(),
        volumes: manifest.volumes.len(),
    })
}

/// The staged folder as a gzip-compressed tar, created 0600 (R4).
fn pack(stage: &Path, out: &Path) -> Result<()> {
    let f = secrets::create_private_file(out)?;
    let gz = flate2::write::GzEncoder::new(f, flate2::Compression::default());
    let mut t = tar::Builder::new(gz);
    t.mode(tar::HeaderMode::Complete);
    t.follow_symlinks(false);
    t.append_path_with_name(stage.join("manifest.json"), "manifest.json")?;
    for f in walk(stage)? {
        if f != Path::new("manifest.json") {
            t.append_path_with_name(stage.join(&f), &f)?;
        }
    }
    t.into_inner()?.finish()?.sync_all()?;
    Ok(())
}

/// Keeps the newest [`KEEP_PRE_UPGRADE`] automatic archives; never touches
/// one the operator made.
fn prune(dir: &Path) -> Result<()> {
    let mut auto: Vec<PathBuf> = std::fs::read_dir(dir.join(DIR))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                n.starts_with("sesh-") && n.ends_with(&format!("{PRE_UPGRADE}.tar.gz"))
            })
        })
        .collect();
    auto.sort();
    let excess = auto.len().saturating_sub(KEEP_PRE_UPGRADE);
    for p in &auto[..excess] {
        std::fs::remove_file(p)?;
    }
    Ok(())
}

/// Whether this machine already holds sesh data: its secrets, or any of
/// the stack's volumes (an edge case: volumes without a data directory).
pub fn has_data(dir: &Path, compose: &dyn Compose) -> Result<bool> {
    Ok(dir.join("secrets.env").exists() || !compose.project_volumes()?.is_empty())
}

/// An archive unpacked and checked, ready to restore.
pub struct Checked {
    stage: Staging,
    pub manifest: Manifest,
}

/// Unpacks `archive` into a private staging folder and checks every
/// checksum and both versions, changing nothing else (FR-004).
pub fn check(dir: &Path, archive: &Path) -> Result<Checked> {
    // On a clean machine the data folder is made here, private, as `sesh init` makes it.
    secrets::ensure_private_dir(dir)?;
    secrets::ensure_private_dir(&dir.join(DIR))?;
    let stage = Staging::new(dir, "restore")?;
    let damaged = |what: &str| {
        refuse(format!(
            "the archive is damaged ({what}); nothing was changed"
        ))
    };
    let f = std::fs::File::open(archive)
        .with_context(|| format!("can't read {}", archive.display()))?;
    let mut t = tar::Archive::new(flate2::read::GzDecoder::new(f));
    t.set_preserve_permissions(true);
    t.set_overwrite(false);
    for e in t.entries().map_err(|_| damaged("not a sesh archive"))? {
        let mut e = e.map_err(|_| damaged("truncated"))?;
        let kind = e.header().entry_type();
        if !(kind.is_file() || kind.is_dir()) {
            return Err(damaged("an entry that isn't a file"));
        }
        // `unpack_in` refuses paths that leave the folder.
        if !e.unpack_in(&stage.0).map_err(|_| damaged("truncated"))? {
            return Err(damaged("an entry outside the archive"));
        }
    }
    let text = std::fs::read_to_string(stage.0.join("manifest.json"))
        .map_err(|_| damaged("no manifest"))?;
    let manifest: Manifest = serde_json::from_str(&text).map_err(|_| damaged("the manifest"))?;
    if manifest.format != 1 {
        return Err(refuse(format!(
            "the archive's format {} isn't one this sesh reads",
            manifest.format
        )));
    }
    if version(&manifest.sesh) > version(sesh_core::VERSION)
        || manifest.schema > sesh_core::SCHEMA_VERSION
    {
        return Err(refuse(format!(
            "the archive is from sesh {} / schema {}; this is sesh {} / schema {}: install the newer sesh first",
            manifest.sesh,
            manifest.schema,
            sesh_core::VERSION,
            sesh_core::SCHEMA_VERSION
        )));
    }
    let found = walk(&stage.0)?;
    for f in &found {
        let key = f.display().to_string();
        if key == "manifest.json" {
            continue;
        }
        match manifest.entries.get(&key) {
            Some(want) if *want == sha256_file(&stage.0.join(f))? => {}
            _ => return Err(damaged(&key)),
        }
    }
    if manifest.entries.len() != found.len() - 1 {
        return Err(damaged("a missing entry"));
    }
    for db in &manifest.databases {
        if !manifest.entries.contains_key(&format!("db/{db}.dump")) {
            return Err(damaged(db));
        }
    }
    Ok(Checked { stage, manifest })
}

/// Puts sesh's files back into the data directory, with their modes.
pub fn restore_files(dir: &Path, c: &Checked) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    for f in FILES {
        let from = c.stage.0.join("files").join(f);
        let to = dir.join(f);
        if to.is_dir() {
            std::fs::remove_dir_all(&to)?;
        }
        copy_tree(&from, &to)?;
    }
    Ok(())
}

/// Fills the volumes and restores the databases (research.md R5). The
/// stack's Compose files must already be written from the restored config.
pub fn restore_data(dir: &Path, compose: &dyn Compose, c: &Checked) -> Result<()> {
    let image = crate::up::postgres_image();
    for v in &c.manifest.volumes {
        compose.volume_from_file(
            v,
            &image,
            &c.stage.0.join("volumes").join(format!("{v}.tar")),
        )?;
    }
    let secrets = Secrets::load(dir)?;
    let databases = crate::up::databases_for(&secrets)?;
    compose.up(&["postgres"])?;
    let result = (|| -> Result<()> {
        // The roles, with their passwords from secrets.env, and the databases.
        compose.exec_sql("sesh", &databases)?;
        for db in &c.manifest.databases {
            // An empty database, restored by the superuser (R5): extensions
            // and every object come back whatever the dump holds.
            let owner = crate::up::SERVICE_DATABASES
                .iter()
                .find(|(r, _)| r == db)
                .map(|(r, _)| format!(" OWNER {r}"))
                .unwrap_or_default();
            if !db.chars().all(|ch| ch.is_ascii_lowercase()) {
                bail!("the archive names a database sesh doesn't have: {db}");
            }
            compose.exec_sql(
                "sesh",
                &format!(
                    "DROP DATABASE IF EXISTS {db} WITH (FORCE);\nCREATE DATABASE {db}{owner};\n"
                ),
            )?;
            compose.exec_from_file(
                "postgres",
                &[
                    "pg_restore",
                    "-U",
                    "sesh",
                    "--no-owner",
                    "--exit-on-error",
                    "-d",
                    db,
                ],
                &c.stage.0.join("db").join(format!("{db}.dump")),
            )?;
        }
        // The hand-over gives each service its objects; grants come back.
        compose.exec_sql("sesh", &databases)?;
        Ok(())
    })();
    let _ = compose.stop(&["postgres"]);
    result
}

/// `sesh restore`'s report.
pub fn restored(archive: &Path, c: &Checked) -> Vec<String> {
    vec![
        format!(
            "restored from {} (sesh {}, schema {}): {} databases, {} volumes, sesh's files",
            archive.display(),
            c.manifest.sesh,
            c.manifest.schema,
            c.manifest.databases.len(),
            c.manifest.volumes.len()
        ),
        "run `sesh up` to start it".into(),
    ]
}

/// The refusal when this machine already holds data (FR-004).
pub fn existing_data() -> anyhow::Error {
    refuse(
        "sesh data already exists here; restore over it with --replace (it backs up first)"
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeCompose;

    fn home(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sesh-backup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        secrets::ensure_private_dir(&d).unwrap();
        let mut s = Secrets::default();
        s.set("GATEWAY_DB_PASSWORD", "gw-pw-1");
        for (_, k) in crate::up::SERVICE_DATABASES {
            s.set(k, "svc-pw-1");
        }
        s.set("SESH_GATEWAY_ADMIN_TOKEN", "tok-value-1");
        s.save(&d).unwrap();
        std::fs::write(d.join("sesh.toml"), "x = 1\n").unwrap();
        std::fs::create_dir_all(d.join("gateway")).unwrap();
        std::fs::write(d.join("gateway/users.toml"), "[[user]]\n").unwrap();
        std::fs::create_dir_all(d.join("agents")).unwrap();
        std::fs::write(d.join("agents/ana-bot.token"), "agent-token-1").unwrap();
        std::fs::create_dir_all(d.join("compose")).unwrap();
        std::fs::write(d.join("compose/compose.yaml"), "generated").unwrap();
        d
    }

    fn stack() -> FakeCompose {
        let f = FakeCompose::healthy(&[
            ("postgres", None),
            ("open-webui", None),
            ("paperless", None),
            ("miniflux", None),
        ]);
        *f.volumes.borrow_mut() = vec![
            "postgres-data".into(),
            "redis-paperless-data".into(),
            "open-webui-data".into(),
            "paperless-media".into(),
            "miniflux-data".into(),
            "browser-ana-bot-profile".into(),
        ];
        f
    }

    #[test]
    fn writers_and_data_volumes() {
        assert_eq!(writer_of("paperless-media"), "paperless");
        assert_eq!(writer_of("miniflux-data"), "miniflux");
        assert_eq!(writer_of("browser-ana-bot-profile"), "browser-ana-bot");
        assert!(is_data_volume("open-webui-data"));
        assert!(!is_data_volume("postgres-data") && !is_data_volume("redis-infisical-data"));
        assert_eq!(timestamp(0), "19700101T000000Z");
        assert_eq!(timestamp(1_795_996_800), "20261130T000000Z");
        assert!(crate::up::postgres_image().starts_with("pgvector/pgvector:"));
    }

    #[test]
    fn a_backup_dumps_copies_pauses_and_packs_privately() {
        let d = home("b");
        let c = stack();
        let w = backup(&d, &c, "").unwrap();
        let calls = c.calls.borrow().clone();
        for db in DATABASES {
            assert!(
                calls.contains(&format!("exec_to_file postgres pg_dump -U sesh -Fc {db}")),
                "{db}: {calls:?}"
            );
        }
        let at = |s: &str| {
            calls
                .iter()
                .position(|c| c == s)
                .unwrap_or_else(|| panic!("{s}: {calls:?}"))
        };
        assert!(at("pause open-webui") < at("volume_to_file open-webui-data"));
        assert!(at("volume_to_file open-webui-data") < at("unpause open-webui"));
        assert!(at("pause miniflux") < at("volume_to_file miniflux-data"));
        assert!(
            calls.contains(&"volume_to_file browser-ana-bot-profile".to_string()),
            "a stopped writer's volume is copied without a pause"
        );
        assert!(
            !calls
                .iter()
                .any(|c| c.contains("postgres-data") || c.contains("redis-"))
        );
        assert!(
            !calls
                .iter()
                .any(|c| c.starts_with("up ") || c.starts_with("stop ")),
            "postgres ran"
        );
        assert_eq!((w.databases, w.volumes), (6, 4));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&w.path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let report = w.report(&d).join("\n");
        assert!(
            report.starts_with("backed up to backups/sesh-") && !report.contains("tok-value-1")
        );
        // No staging or partial file is left behind.
        let left: Vec<_> = std::fs::read_dir(d.join(DIR))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left.len(), 1, "{left:?}");
        // The archive checks out, holds the files and not the generated ones.
        let checked = check(&d, &w.path).unwrap();
        assert_eq!(checked.manifest.schema, sesh_core::SCHEMA_VERSION);
        let keys: Vec<&String> = checked.manifest.entries.keys().collect();
        assert!(keys.contains(&&"files/secrets.env".to_string()));
        assert!(keys.contains(&&"files/agents/ana-bot.token".to_string()));
        assert!(keys.contains(&&"db/gateway.dump".to_string()));
        assert!(!keys.iter().any(|k| k.contains("compose")), "{keys:?}");
    }

    #[test]
    fn a_stopped_stack_is_left_stopped() {
        let d = home("stopped");
        let c = stack();
        c.services.borrow_mut().clear();
        backup(&d, &c, "").unwrap();
        let calls = c.calls.borrow().clone();
        assert_eq!(calls.first().map(String::as_str), Some("up postgres"));
        assert_eq!(calls.last().map(String::as_str), Some("stop postgres"));
        assert!(
            !calls.iter().any(|c| c.starts_with("pause")),
            "nothing ran to pause"
        );
    }

    #[test]
    fn restore_checks_everything_first() {
        let d = home("r");
        let c = stack();
        let w = backup(&d, &c, "").unwrap();
        // A damaged archive: one byte changed in the compressed stream.
        let mut bytes = std::fs::read(&w.path).unwrap();
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0xff;
        let bad = d.join("bad.tar.gz");
        std::fs::write(&bad, &bytes).unwrap();
        let e = check(&d, &bad).err().expect("refused");
        assert!(
            e.downcast_ref::<secrets::Refusal>().is_some(),
            "exit 2: {e}"
        );
        assert!(e.to_string().contains("damaged"), "{e}");
        // A truncated one.
        std::fs::write(&bad, &std::fs::read(&w.path).unwrap()[..200]).unwrap();
        assert!(check(&d, &bad).is_err());
        // Nothing staged is left behind.
        let left = std::fs::read_dir(d.join(DIR))
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with('.')
            })
            .count();
        assert_eq!(left, 0);
        assert!(has_data(&d, &c).unwrap());
    }

    #[test]
    fn a_newer_archive_is_refused() {
        let d = home("newer");
        let c = stack();
        let w = backup(&d, &c, "").unwrap();
        let checked = check(&d, &w.path).unwrap();
        let mut m = checked.manifest.clone();
        m.schema = sesh_core::SCHEMA_VERSION + 1;
        let stage = &checked.stage.0;
        std::fs::write(
            stage.join("manifest.json"),
            serde_json::to_string(&m).unwrap(),
        )
        .unwrap();
        let repacked = d.join("newer.tar.gz");
        pack(stage, &repacked).unwrap();
        let e = check(&d, &repacked).err().expect("refused").to_string();
        assert!(
            e.contains(&format!("schema {}", sesh_core::SCHEMA_VERSION + 1))
                && e.contains("install the newer sesh"),
            "{e}"
        );
    }

    #[test]
    fn restore_puts_back_files_volumes_and_databases_in_order() {
        let d = home("rd");
        let c = stack();
        let w = backup(&d, &c, "").unwrap();
        let checked = check(&d, &w.path).unwrap();
        // A clean machine.
        let fresh = std::env::temp_dir().join(format!("sesh-backup-fresh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&fresh);
        let empty = FakeCompose::default();
        assert!(!has_data(&fresh, &empty).unwrap());
        restore_files(&fresh, &checked).unwrap();
        assert_eq!(
            std::fs::read_to_string(fresh.join("agents/ana-bot.token")).unwrap(),
            "agent-token-1"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(fresh.join("secrets.env"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "secrets keep their mode");
        }
        restore_data(&fresh, &empty, &checked).unwrap();
        let calls = empty.calls.borrow().clone();
        let at = |s: &str| {
            calls
                .iter()
                .position(|c| c.starts_with(s))
                .unwrap_or_else(|| panic!("{s}: {calls:?}"))
        };
        assert!(
            at("volume_from_file open-webui-data <- files of open-webui-data") < at("up postgres")
        );
        assert!(
            at("up postgres")
                < at(
                    "exec_from_file postgres pg_restore -U sesh --no-owner --exit-on-error -d gateway"
                )
        );
        assert!(
            at("exec_from_file postgres pg_restore -U sesh --no-owner --exit-on-error -d miniflux")
                < at("stop postgres")
        );
        assert_eq!(
            calls
                .iter()
                .filter(|c| c.starts_with("exec_from_file"))
                .count(),
            6
        );
        assert!(
            calls
                .iter()
                .any(|c| c.contains("<- output of postgres pg_dump -U sesh -Fc paperless")),
            "each database from its own dump"
        );
        assert!(
            !format!("{calls:?}").contains("gw-pw-1"),
            "no password on a command line"
        );
    }

    #[test]
    fn only_the_newest_automatic_backups_are_kept() {
        let d = home("prune");
        secrets::ensure_private_dir(&d.join(DIR)).unwrap();
        for i in 0..7 {
            std::fs::write(
                d.join(DIR)
                    .join(format!("sesh-2026010{i}T000000Z{PRE_UPGRADE}.tar.gz")),
                "x",
            )
            .unwrap();
        }
        std::fs::write(d.join(DIR).join("sesh-20250101T000000Z.tar.gz"), "mine").unwrap();
        prune(&d).unwrap();
        let mut left: Vec<String> = std::fs::read_dir(d.join(DIR))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left.len(), 6, "{left:?}");
        assert!(
            left.contains(&"sesh-20250101T000000Z.tar.gz".to_string()),
            "never the operator's"
        );
        assert!(!left.contains(&format!("sesh-20260100T000000Z{PRE_UPGRADE}.tar.gz")));
    }
}
