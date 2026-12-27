//! Files' bytes on the gateway's own volume (specs/106, ADR 0102). Only
//! the core names a path: one folder for each owner, the first 32 hex
//! digits of the SHA-256 of the owner's id, and one file for each id a
//! feature gives, which must be its own short name (letters, digits,
//! `_`, `-`). A feature reaches these through `cx.files`, which passes
//! the transaction's owner, never an argument's, so another owner's id
//! finds nothing. A file is written beside its name and renamed into
//! place, so a read never sees half of one.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Why the volume couldn't be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlobError {
    /// No volume is configured.
    None,
    /// An id that isn't one short name.
    BadId,
    /// The disk refused (full, not writable, gone).
    Disk,
}

/// The volume: where files' bytes are kept, if anywhere.
#[derive(Debug, Clone, Default)]
pub struct Blobs {
    root: Option<PathBuf>,
}

/// Whether `id` may name a file: one short name, nothing that could
/// reach another folder.
pub fn is_blob_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// An owner's folder name: never the owner's id itself.
pub fn owner_folder(owner: &str) -> String {
    Sha256::digest(owner.as_bytes())
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Blobs {
    /// Files kept under `root`.
    pub fn at(root: impl Into<PathBuf>) -> Blobs {
        Blobs {
            root: Some(root.into()),
        }
    }

    /// No volume: every call is refused.
    pub fn none() -> Blobs {
        Blobs { root: None }
    }

    /// The files kept in folder `name` under this root (a name that is no
    /// owner's folder, which is 32 hex digits): the core's own, apart from
    /// the features'.
    pub fn under(&self, name: &str) -> Blobs {
        debug_assert!(is_blob_id(name) && name.len() != 32);
        Blobs {
            root: self.root.as_ref().map(|r| r.join(name)),
        }
    }

    fn folder(&self, owner: &str) -> Result<PathBuf, BlobError> {
        let root = self.root.as_ref().ok_or(BlobError::None)?;
        if owner.is_empty() {
            return Err(BlobError::BadId);
        }
        Ok(root.join(owner_folder(owner)))
    }

    fn path(&self, owner: &str, id: &str) -> Result<PathBuf, BlobError> {
        if !is_blob_id(id) {
            return Err(BlobError::BadId);
        }
        Ok(self.folder(owner)?.join(id))
    }

    /// Keeps `bytes` as `owner`'s file `id`, replacing any before it.
    pub async fn save(&self, owner: &str, id: &str, bytes: Vec<u8>) -> Result<(), BlobError> {
        let path = self.path(owner, id)?;
        blocking(move || write(&path, &bytes)).await
    }

    /// `owner`'s file `id`, if it is there.
    pub async fn load(&self, owner: &str, id: &str) -> Result<Option<Vec<u8>>, BlobError> {
        let path = self.path(owner, id)?;
        blocking(move || match std::fs::read(&path) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(BlobError::Disk),
        })
        .await
    }

    /// Removes `owner`'s file `id`; none there is no error.
    pub async fn drop_one(&self, owner: &str, id: &str) -> Result<(), BlobError> {
        let path = self.path(owner, id)?;
        blocking(move || match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(BlobError::Disk),
        })
        .await
    }

    /// `owner`'s files' ids, with each one's age in seconds by its last
    /// change. A file half written isn't one.
    pub async fn ids(&self, owner: &str) -> Result<Vec<(String, u64)>, BlobError> {
        let folder = self.folder(owner)?;
        blocking(move || {
            let read = match std::fs::read_dir(&folder) {
                Ok(r) => r,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
                Err(_) => return Err(BlobError::Disk),
            };
            let now = std::time::SystemTime::now();
            let mut out = vec![];
            for e in read.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if !is_blob_id(&name) {
                    continue;
                }
                let age = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| now.duration_since(t).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                out.push((name, age));
            }
            out.sort();
            Ok(out)
        })
        .await
    }
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, BlobError> + Send + 'static,
) -> Result<T, BlobError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| BlobError::Disk)?
}

/// Writes beside `path` and renames into place, syncing both.
fn write(path: &Path, bytes: &[u8]) -> Result<(), BlobError> {
    use std::io::Write;
    let folder = path.parent().ok_or(BlobError::Disk)?;
    std::fs::create_dir_all(folder).map_err(|_| BlobError::Disk)?;
    let name = path.file_name().ok_or(BlobError::Disk)?.to_string_lossy();
    let suffix = sesh_core::util::random_hex(8).map_err(|_| BlobError::Disk)?;
    // A dot first: never an id, so never listed or loaded.
    let tmp = folder.join(format!(".{name}.{suffix}"));
    let done = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)?;
        std::fs::File::open(folder)?.sync_all()
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err(BlobError::Disk);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> (Blobs, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "sesh-blobs-{}",
            sesh_core::util::random_hex(8).unwrap()
        ));
        (Blobs::at(&dir), dir)
    }

    #[tokio::test]
    async fn bytes_are_saved_loaded_and_dropped_by_owner_and_id() {
        // specs/106 FR-001 (T025)
        let (b, dir) = temp();
        b.save("ana", "f_1", b"tide".to_vec()).await.unwrap();
        assert_eq!(b.load("ana", "f_1").await.unwrap(), Some(b"tide".to_vec()));
        b.save("ana", "f_1", b"tide log".to_vec()).await.unwrap();
        assert_eq!(
            b.load("ana", "f_1").await.unwrap(),
            Some(b"tide log".to_vec())
        );
        assert_eq!(
            b.ids("ana")
                .await
                .unwrap()
                .iter()
                .map(|(i, _)| i.as_str())
                .collect::<Vec<_>>(),
            ["f_1"]
        );
        b.drop_one("ana", "f_1").await.unwrap();
        b.drop_one("ana", "f_1").await.unwrap();
        assert_eq!(b.load("ana", "f_1").await.unwrap(), None);
        // The folder is never the owner's id, and nothing half-written is
        // left beside a file.
        let folder = dir.join(owner_folder("ana"));
        assert!(folder.exists() && !dir.join("ana").exists());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn another_owner_finds_nothing_and_no_id_reaches_another_path() {
        // specs/106 FR-001, constitution IV (T025)
        let (b, dir) = temp();
        b.save("ana", "f_1", b"ana's".to_vec()).await.unwrap();
        assert_eq!(b.load("ben", "f_1").await.unwrap(), None);
        assert!(b.ids("ben").await.unwrap().is_empty());
        for bad in ["", "../f_1", "a/b", ".f_1", "f_1\0", &"a".repeat(65)] {
            assert_eq!(b.load("ben", bad).await, Err(BlobError::BadId), "{bad:?}");
            assert_eq!(
                b.save("ben", bad, vec![]).await,
                Err(BlobError::BadId),
                "{bad:?}"
            );
        }
        assert_eq!(b.load("", "f_1").await, Err(BlobError::BadId));
        assert_eq!(Blobs::none().load("ana", "f_1").await, Err(BlobError::None));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
