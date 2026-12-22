//! `sesh backup` and `sesh restore` (specs/017, ADR 0024): one archive of
//! everything the household's sesh holds, and a stack rebuilt from it.
//!
//! The archive (data-model.md) holds a `pg_dump` of each database, each
//! data volume, sesh's files, and a manifest with versions and a SHA-256 per
//! entry. It holds every secret but the secret store's key, so it is
//! written for the operator only, encrypted with a passphrase they keep
//! outside the data folder (specs/073 US2, ADR 0071), and nothing here
//! prints a value. It is staged first and packed last, so a failure never
//! leaves a partial archive.

use crate::host::compose::Compose;
use crate::secrets::{self, Secrets, refuse};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Where archives go, beside the secrets' own backups.
pub const DIR: &str = "backups";
/// Every database the stack holds (research.md R1).
pub const DATABASES: [&str; 5] = ["gateway", "openwebui", "litellm", "infisical", "miniflux"];
/// sesh's files in its data directory: everything else there is generated
/// by `sesh up`, downloaded, or a backup itself.
pub const FILES: [&str; 7] = [
    "sesh.toml",
    "secrets.env",
    "secrets-meta.toml",
    "gateway",
    "agents",
    // The operator's stylesheet (specs/035).
    sesh_core::THEME_FILE,
    // The operator's list of bad sites (specs/090).
    sesh_core::BAD_SITES_FILE,
];
/// An archive's name ends so: a gzip-compressed tar, encrypted with age.
pub const SUFFIX: &str = ".tar.gz.age";
/// The key that never goes into an archive (specs/073 US2): with it and
/// the archive, every credential in the secret store could be read.
pub const STORE_KEY: &str = "INFISICAL_ENCRYPTION_KEY";
/// The shortest passphrase sesh takes.
const MIN_PASSPHRASE: usize = 16;

/// Where the passphrase is kept: `$XDG_CONFIG_HOME/sesh/backup-passphrase`,
/// else `~/.config/sesh/backup-passphrase`, outside the data folder. In
/// unit tests, in a folder of their own beside their data folder, so the
/// folder made private is theirs and never the shared temp folder.
pub fn passphrase_file(dir: &Path) -> Result<PathBuf> {
    if cfg!(test) {
        let name = dir.file_name().unwrap_or_default().to_string_lossy();
        return Ok(dir
            .with_file_name(format!("{name}.config"))
            .join("backup-passphrase"));
    }
    let config = match std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        Some(c) => PathBuf::from(c),
        None => PathBuf::from(
            std::env::var_os("HOME").context("HOME isn't set, so there is no ~/.config")?,
        )
        .join(".config"),
    };
    Ok(config.join("sesh").join("backup-passphrase"))
}

/// The passphrase that encrypts and opens archives, and where it is.
pub struct Passphrase {
    secret: age::secrecy::SecretString,
    pub path: PathBuf,
    /// Made by this backup, so the operator must keep a copy.
    pub made: bool,
}

/// Whether `path` is inside `dir` (both as they resolve, where they can).
fn inside(path: &Path, dir: &Path) -> bool {
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let parent = path.parent().map(real).unwrap_or_default();
    parent.starts_with(real(dir))
}

impl Passphrase {
    /// Reads the passphrase at `path`: outside the data folder, the
    /// owner's alone, and long enough.
    pub fn read(dir: &Path, path: &Path) -> Result<Passphrase> {
        if inside(path, dir) {
            return Err(refuse(format!(
                "the backup passphrase {} is inside the data folder, which the archive copies; keep it elsewhere",
                path.display()
            )));
        }
        let meta = std::fs::metadata(path).with_context(|| {
            format!(
                "can't read the backup passphrase {}; give the file with --passphrase-file",
                path.display()
            )
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o077 != 0 {
                return Err(refuse(format!(
                    "the backup passphrase {} can be read by others: run `chmod 600 {}`",
                    path.display(),
                    path.display()
                )));
            }
        }
        let _ = meta;
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("can't read {}", path.display()))?;
        let text = text.trim_end_matches(['\n', '\r']);
        if text.chars().count() < MIN_PASSPHRASE {
            return Err(refuse(format!(
                "the backup passphrase in {} is shorter than {MIN_PASSPHRASE} characters",
                path.display()
            )));
        }
        Ok(Passphrase {
            secret: age::secrecy::SecretString::from(text.to_string()),
            path: path.to_path_buf(),
            made: false,
        })
    }

    /// The passphrase at `path`, made there (32 random bytes, hex, the
    /// owner's alone) when there is none.
    pub fn read_or_make(dir: &Path, path: &Path) -> Result<Passphrase> {
        if !path.exists() && !inside(path, dir) {
            if let Some(parent) = path.parent() {
                secrets::ensure_private_dir(parent)?;
            }
            let value = sesh_core::util::random_hex(32)?;
            let mut o = std::fs::OpenOptions::new();
            o.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                o.mode(0o600);
            }
            match o.open(path) {
                Ok(mut f) => {
                    use std::io::Write;
                    f.write_all(format!("{value}\n").as_bytes())?;
                    f.sync_all()?;
                    let mut p = Passphrase::read(dir, path)?;
                    p.made = true;
                    return Ok(p);
                }
                // Another sesh made it meanwhile.
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => {
                    return Err(e).with_context(|| format!("can't create {}", path.display()));
                }
            }
        }
        Passphrase::read(dir, path)
    }

    fn recipient(&self) -> age::scrypt::Recipient {
        #[allow(unused_mut)]
        let mut r = age::scrypt::Recipient::new(self.secret.clone());
        // A unit test's archives needn't resist guessing.
        #[cfg(test)]
        r.set_work_factor(4);
        r
    }

    fn identity(&self) -> age::scrypt::Identity {
        age::scrypt::Identity::new(self.secret.clone())
    }
}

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
/// (`miniflux-data` → `miniflux`, `browser-ana-bot-profile` → `browser-ana-bot`).
pub fn writer_of(volume: &str) -> &str {
    // A person's folder is the gateway's (specs/108).
    if volume.starts_with("folder-") {
        return "gateway";
    }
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
    /// The passphrase file, and whether this backup made it.
    pub passphrase: PathBuf,
    pub made_passphrase: bool,
}

impl Written {
    pub fn report(&self, dir: &Path) -> Vec<String> {
        let shown = self.path.strip_prefix(dir).unwrap_or(&self.path);
        let mut lines = vec![format!(
            "backed up to {} ({} MB): {} databases, {} volumes, sesh's files",
            shown.display(),
            self.size.div_ceil(1 << 20),
            self.databases,
            self.volumes
        )];
        if self.made_passphrase {
            lines.push(format!(
                "made a backup passphrase in {}: keep a copy away from this machine, or no archive can be opened without it",
                self.passphrase.display()
            ));
        }
        lines.extend([
            format!(
                "encrypted with the passphrase in {}; it holds every secret but the secret store's key ({STORE_KEY}), which you keep yourself",
                self.passphrase.display()
            ),
            "the data folder itself isn't encrypted: keep the server as safe as the archive, and leave the folder out of any machine backup (Time Machine's too) or encrypt that backup".into(),
        ]);
        lines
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
    // Before anything is dumped: a backup with no passphrase stops here.
    let passphrase = Passphrase::read_or_make(dir, &passphrase_file(dir)?)?;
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
        // The secret store's key stays on this machine (specs/073 US2).
        let files = s.join("files");
        if files.join(secrets::FILE_NAME).exists() {
            let mut staged = Secrets::load(&files)?;
            staged.remove(STORE_KEY);
            staged.save(&files)?;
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
        .join(format!("sesh-{}{label}{SUFFIX}", timestamp(now)));
    let partial = path.with_extension("partial");
    let packed = pack(s, &partial, &passphrase);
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
        passphrase: passphrase.path,
        made_passphrase: passphrase.made,
    })
}

/// The staged folder as a gzip-compressed tar, encrypted with the
/// passphrase (specs/073 US2), created 0600 (R4).
fn pack(stage: &Path, out: &Path, passphrase: &Passphrase) -> Result<()> {
    let f = secrets::create_private_file(out)?;
    let recipient = passphrase.recipient();
    let sealed = age::Encryptor::with_recipients(std::iter::once(&recipient as _))
        .context("can't encrypt the archive")?
        .wrap_output(std::io::BufWriter::new(f))?;
    let gz = flate2::write::GzEncoder::new(sealed, flate2::Compression::default());
    let mut t = tar::Builder::new(gz);
    t.mode(tar::HeaderMode::Complete);
    t.follow_symlinks(false);
    t.append_path_with_name(stage.join("manifest.json"), "manifest.json")?;
    for f in walk(stage)? {
        if f != Path::new("manifest.json") {
            t.append_path_with_name(stage.join(&f), &f)?;
        }
    }
    let f = t
        .into_inner()?
        .finish()?
        .finish()?
        .into_inner()
        .map_err(|e| e.into_error())?;
    f.sync_all()?;
    Ok(())
}

/// Keeps the newest [`KEEP_PRE_UPGRADE`] automatic archives; never touches
/// one the operator made.
fn prune(dir: &Path) -> Result<()> {
    let mut auto: Vec<PathBuf> = std::fs::read_dir(dir.join(DIR))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                n.starts_with("sesh-") && n.ends_with(&format!("{PRE_UPGRADE}{SUFFIX}"))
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

/// Unpacks `archive`, opened with the passphrase at `passphrase` (by
/// default [`passphrase_file`]), into a private staging folder and checks
/// every checksum and both versions, changing nothing else (FR-004).
pub fn check(dir: &Path, archive: &Path, passphrase: Option<&Path>) -> Result<Checked> {
    let passphrase = match passphrase {
        Some(p) => Passphrase::read(dir, p)?,
        None => Passphrase::read(dir, &passphrase_file(dir)?)?,
    };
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
    let opened = age::Decryptor::new(std::io::BufReader::new(f))
        .map_err(|_| damaged("not a sesh archive"))?
        .decrypt(std::iter::once(&passphrase.identity() as _))
        .map_err(|e| match e {
            age::DecryptError::DecryptionFailed
            | age::DecryptError::KeyDecryptionFailed
            | age::DecryptError::NoMatchingKeys => refuse(format!(
                "the passphrase in {} doesn't open this archive; nothing was changed",
                passphrase.path.display()
            )),
            _ => damaged("its header"),
        })?;
    let mut t = tar::Archive::new(flate2::read::GzDecoder::new(opened));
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
/// The secret store's key stays this machine's own, when it has one
/// (specs/073 US2): the archive holds none.
pub fn restore_files(dir: &Path, c: &Checked) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let key = Secrets::load(dir)
        .ok()
        .and_then(|s| s.get(STORE_KEY).map(str::to_string));
    for f in FILES {
        let from = c.stage.0.join("files").join(f);
        let to = dir.join(f);
        if to.is_dir() {
            std::fs::remove_dir_all(&to)?;
        }
        copy_tree(&from, &to)?;
    }
    if let Some(key) = key {
        let mut s = Secrets::load(dir)?;
        s.set(STORE_KEY, &key);
        s.save(dir)?;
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
pub fn restored(dir: &Path, archive: &Path, c: &Checked) -> Vec<String> {
    let mut lines = vec![format!(
        "restored from {} (sesh {}, schema {}): {} databases, {} volumes, sesh's files",
        archive.display(),
        c.manifest.sesh,
        c.manifest.schema,
        c.manifest.databases.len(),
        c.manifest.volumes.len()
    )];
    let has_key = Secrets::load(dir).is_ok_and(|s| s.get(STORE_KEY).is_some());
    if !has_key {
        lines.push(format!(
            "the archive holds no {STORE_KEY}: add the line from your own copy of secrets.env, or start the secret store again with `sesh secret reset-store --yes` (deletes every stored credential)"
        ));
    }
    lines.push("run `sesh up` to start it".into());
    lines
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
        let _ = std::fs::remove_dir_all(passphrase_file(&d).unwrap().parent().unwrap());
        secrets::ensure_private_dir(&d).unwrap();
        let mut s = Secrets::default();
        s.set("GATEWAY_DB_PASSWORD", "gw-pw-1");
        s.set("SWEEPER_DB_PASSWORD", "sw-pw-1");
        for (_, k) in crate::up::SERVICE_DATABASES {
            s.set(k, "svc-pw-1");
        }
        s.set("SESH_GATEWAY_ADMIN_TOKEN", "tok-value-1");
        s.set(STORE_KEY, "store-key-value-1");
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
        let f =
            FakeCompose::healthy(&[("postgres", None), ("open-webui", None), ("miniflux", None)]);
        *f.volumes.borrow_mut() = vec![
            "postgres-data".into(),
            "redis-infisical-data".into(),
            "open-webui-data".into(),
            "miniflux-data".into(),
            "browser-ana-bot-profile".into(),
        ];
        f
    }

    #[test]
    fn writers_and_data_volumes() {
        assert_eq!(writer_of("ntfy-media"), "ntfy");
        assert_eq!(writer_of("miniflux-data"), "miniflux");
        // Files' bytes (specs/106, ADR 0102): copied with the gateway paused.
        assert_eq!(writer_of("gateway-data"), "gateway");
        assert!(is_data_volume("gateway-data"));
        assert_eq!(writer_of("browser-ana-bot-profile"), "browser-ana-bot");
        // specs/108 T016: each person's folder, history and all, is a
        // data volume the gateway writes.
        let folder = format!("folder-{}", sesh_core::owner_folder("ana"));
        assert!(is_data_volume(&folder));
        assert_eq!(writer_of(&folder), "gateway");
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
        assert_eq!((w.databases, w.volumes), (5, 3));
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
        let checked = check(&d, &w.path, None).unwrap();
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
        let bad = d.join("bad.tar.gz.age");
        std::fs::write(&bad, &bytes).unwrap();
        let e = check(&d, &bad, None).err().expect("refused");
        assert!(
            e.downcast_ref::<secrets::Refusal>().is_some(),
            "exit 2: {e}"
        );
        assert!(e.to_string().contains("damaged"), "{e}");
        // A truncated one.
        std::fs::write(&bad, &std::fs::read(&w.path).unwrap()[..200]).unwrap();
        assert!(check(&d, &bad, None).is_err());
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
        let checked = check(&d, &w.path, None).unwrap();
        let mut m = checked.manifest.clone();
        m.schema = sesh_core::SCHEMA_VERSION + 1;
        let stage = &checked.stage.0;
        std::fs::write(
            stage.join("manifest.json"),
            serde_json::to_string(&m).unwrap(),
        )
        .unwrap();
        let repacked = d.join("newer.tar.gz.age");
        let p = Passphrase::read(&d, &passphrase_file(&d).unwrap()).unwrap();
        pack(stage, &repacked, &p).unwrap();
        let e = check(&d, &repacked, None)
            .err()
            .expect("refused")
            .to_string();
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
        let checked = check(&d, &w.path, None).unwrap();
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
        // A clean machine has no store key: the report says where it comes from.
        assert!(
            Secrets::load(&fresh).unwrap().get(STORE_KEY).is_none(),
            "the archive holds no store key"
        );
        let report = restored(&fresh, &w.path, &checked).join("\n");
        assert!(
            report.contains(&format!("holds no {STORE_KEY}")) && report.contains("reset-store"),
            "{report}"
        );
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
            5
        );
        assert!(
            calls
                .iter()
                .any(|c| c.contains("<- output of postgres pg_dump -U sesh -Fc miniflux")),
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
                    .join(format!("sesh-2026010{i}T000000Z{PRE_UPGRADE}{SUFFIX}")),
                "x",
            )
            .unwrap();
        }
        std::fs::write(
            d.join(DIR).join(format!("sesh-20250101T000000Z{SUFFIX}")),
            "mine",
        )
        .unwrap();
        prune(&d).unwrap();
        let mut left: Vec<String> = std::fs::read_dir(d.join(DIR))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left.len(), 6, "{left:?}");
        assert!(
            left.contains(&format!("sesh-20250101T000000Z{SUFFIX}")),
            "never the operator's"
        );
        assert!(!left.contains(&format!("sesh-20260100T000000Z{PRE_UPGRADE}{SUFFIX}")));
    }
    #[test]
    fn an_archive_is_encrypted_and_holds_no_store_key() {
        // specs/073 US2 (F14).
        let d = home("sealed");
        let c = stack();
        let w = backup(&d, &c, "").unwrap();
        assert!(w.path.to_string_lossy().ends_with(SUFFIX));
        let bytes = std::fs::read(&w.path).unwrap();
        assert!(bytes.starts_with(b"age-encryption.org/v1\n"), "an age file");
        for plain in ["tok-value-1", "agent-token-1", "store-key-value-1"] {
            assert!(
                !bytes.windows(plain.len()).any(|x| x == plain.as_bytes()),
                "{plain} in the clear"
            );
        }
        // The first backup made the passphrase, outside the data folder,
        // the owner's alone, and said so.
        assert!(w.made_passphrase && !w.passphrase.starts_with(&d));
        let report = w.report(&d).join("\n");
        assert!(
            report.contains("made a backup passphrase")
                && report.contains("keep a copy away from this machine")
                && report.contains("isn't encrypted"),
            "{report}"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&w.passphrase)
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // A second backup uses it.
        let again = backup(&d, &c, "").unwrap();
        assert!(!again.made_passphrase && again.passphrase == w.passphrase);
        // Opened, it holds every secret but the store's key.
        let checked = check(&d, &w.path, None).unwrap();
        let staged = Secrets::load(&checked.stage.0.join("files")).unwrap();
        assert_eq!(staged.get("SESH_GATEWAY_ADMIN_TOKEN"), Some("tok-value-1"));
        assert_eq!(staged.get(STORE_KEY), None);
        // This machine keeps its own on a restore over it.
        restore_files(&d, &checked).unwrap();
        assert_eq!(
            Secrets::load(&d).unwrap().get(STORE_KEY),
            Some("store-key-value-1")
        );
        assert!(
            !restored(&d, &w.path, &checked)
                .join(" ")
                .contains("holds no")
        );
    }

    #[test]
    fn another_passphrase_doesnt_open_an_archive() {
        let d = home("other");
        let w = backup(&d, &stack(), "").unwrap();
        let other = d.with_file_name(format!("sesh-backup-other-pass-{}", std::process::id()));
        std::fs::write(&other, "a different passphrase entirely\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&other, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let e = check(&d, &w.path, Some(&other)).err().expect("refused");
        assert!(
            e.downcast_ref::<secrets::Refusal>().is_some(),
            "exit 2: {e}"
        );
        assert!(e.to_string().contains("doesn't open this archive"), "{e}");
        let _ = std::fs::remove_file(&other);
    }

    #[test]
    fn a_passphrase_must_be_private_long_and_outside_the_data_folder() {
        let d = home("rules");
        let file = d.with_file_name(format!("sesh-backup-rules-pass-{}", std::process::id()));
        let write = |text: &str, mode: u32| {
            std::fs::write(&file, text).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
            }
            #[cfg(not(unix))]
            let _ = mode;
        };
        write("short\n", 0o600);
        let e = Passphrase::read(&d, &file).err().unwrap().to_string();
        assert!(e.contains("shorter than 16"), "{e}");
        #[cfg(unix)]
        {
            write("long enough to be a passphrase\n", 0o644);
            let e = Passphrase::read(&d, &file).err().unwrap().to_string();
            assert!(e.contains("chmod 600"), "{e}");
        }
        write("long enough to be a passphrase\n", 0o600);
        assert!(Passphrase::read(&d, &file).is_ok());
        // Inside the data folder, which the archive copies: refused, and
        // never made there.
        let within = d.join("gateway").join("backup-passphrase");
        let e = Passphrase::read_or_make(&d, &within)
            .err()
            .unwrap()
            .to_string();
        assert!(e.contains("inside the data folder"), "{e}");
        assert!(!within.exists());
        // None at all, on restore: refused, naming --passphrase-file.
        let missing = d.with_file_name("sesh-backup-no-such-passphrase");
        let e = Passphrase::read(&d, &missing).err().unwrap().to_string();
        assert!(e.contains("--passphrase-file"), "{e}");
        let _ = std::fs::remove_file(&file);
    }
}
