//! The files a person sends in the chat app, and those a run hands them
//! (specs/123 §7; ADR 0117): kept by the core, one copy each, its bytes on
//! the gateway's volume in a folder apart from the features' (`sent/`, then
//! the owner's folder; `core/blobs.rs`), its name, type and size in
//! `sent_files` under the owner policy. A feature that declares `shelf`
//! reaches them through `cx.files` only (`core/refs.rs`): to copy a new
//! one in, to learn that one was deleted, and to show one it hands over.
//! Each id is a UUID the core makes; the name is the person's, untrusted.

use super::blobs::Blobs;
use super::cx::Owner;
use super::data;
use super::kernel::Kernel;
use super::refs::{ShelfError, Stored, is_stored_id};

/// The folder under the volume's root that holds the sent files.
pub const FOLDER: &str = "sent";

/// The largest file a person may send (contract §7).
pub const MAX_BYTES: usize = 25 * 1024 * 1024;

/// A new UUID (version 4), as text.
fn new_id() -> Result<String, ShelfError> {
    let h = sesh_core::util::random_hex(16).map_err(|_| ShelfError::Down)?;
    let mut b: Vec<char> = h.chars().collect();
    b[12] = '4';
    b[16] = ['8', '9', 'a', 'b'][(b[16].to_digit(16).unwrap_or(0) % 4) as usize];
    let s: String = b.into_iter().collect();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &s[0..8],
        &s[8..12],
        &s[12..16],
        &s[16..20],
        &s[20..32]
    ))
}

/// A name fit to keep: the last part of a path, without control
/// characters, at most 255 characters; "file" for none.
pub fn clean_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let n: String = last.chars().filter(|c| !c.is_control()).take(255).collect();
    let n = n.trim().to_string();
    if n.is_empty() || n == "." || n == ".." {
        "file".into()
    } else {
        n
    }
}

/// A type fit to keep: `type/subtype` of plain characters, else
/// `application/octet-stream`.
pub fn clean_mime(mime: &str) -> String {
    let m = mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let ok = m.len() <= 100
        && m.split_once('/').is_some_and(|(a, b)| {
            !a.is_empty()
                && !b.is_empty()
                && m.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"/.+-_".contains(&c))
        });
    if ok {
        m
    } else {
        "application/octet-stream".into()
    }
}

fn stored(r: &tokio_postgres::Row) -> Result<Stored, data::Error> {
    Ok(Stored {
        id: data::col(r, "id")?,
        name: data::col(r, "name")?,
        mime: data::col(r, "mime")?,
        size: data::col(r, "size")?,
    })
}

impl Kernel {
    /// The volume's folder for sent files.
    fn sent_blobs(&self) -> Blobs {
        self.seams.blobs.under(FOLDER)
    }

    /// All of `owner`'s sent files, oldest first.
    pub async fn sent_list(&self, owner: &Owner) -> Result<Vec<Stored>, ShelfError> {
        self.in_tx(owner, |rows| {
            Box::pin(async move {
                let found = rows
                    .query(
                        "SELECT id, name, mime, size FROM sent_files ORDER BY added_at, id",
                        &[],
                    )
                    .await?;
                found.iter().map(stored).collect()
            })
        })
        .await
        .map_err(|_| ShelfError::Down)
    }

    /// One of `owner`'s sent files; none if gone or not theirs.
    pub async fn sent_find(&self, owner: &Owner, id: &str) -> Result<Option<Stored>, ShelfError> {
        if !is_stored_id(id) {
            return Ok(None);
        }
        let id = id.to_string();
        self.in_tx(owner, |rows| {
            Box::pin(async move {
                rows.query_opt(
                    "SELECT id, name, mime, size FROM sent_files WHERE id = $1",
                    &[&id],
                )
                .await?
                .map(|r| stored(&r))
                .transpose()
            })
        })
        .await
        .map_err(|_| ShelfError::Down)
    }

    /// Keeps a file among `owner`'s: its bytes first, then its row.
    pub async fn sent_put(
        &self,
        owner: &Owner,
        name: &str,
        mime: &str,
        bytes: Vec<u8>,
    ) -> Result<Stored, ShelfError> {
        if bytes.len() > MAX_BYTES {
            return Err(ShelfError::TooLarge);
        }
        let s = Stored {
            id: new_id()?,
            name: clean_name(name),
            mime: clean_mime(mime),
            size: bytes.len() as i64,
        };
        let blobs = self.sent_blobs();
        blobs
            .save(owner.as_str(), &s.id, bytes)
            .await
            .map_err(|_| ShelfError::Down)?;
        let (row, now, o) = (s.clone(), self.now(), owner.0.clone());
        let added = self
            .in_tx(owner, |rows| {
                Box::pin(async move {
                    rows.execute(
                        "INSERT INTO sent_files (owner, id, name, mime, size, added_at) \
                         VALUES ($1, $2, $3, $4, $5, $6)",
                        &[&o, &row.id, &row.name, &row.mime, &row.size, &now],
                    )
                    .await
                })
            })
            .await;
        if added.is_err() {
            let _ = blobs.drop_one(owner.as_str(), &s.id).await;
            return Err(ShelfError::Down);
        }
        Ok(s)
    }

    /// Deletes one of `owner`'s sent files; one already gone is no error.
    pub async fn sent_delete(&self, owner: &Owner, id: &str) -> Result<(), ShelfError> {
        if !is_stored_id(id) {
            return Ok(());
        }
        let i = id.to_string();
        self.in_tx(owner, |rows| {
            Box::pin(async move {
                rows.execute("DELETE FROM sent_files WHERE id = $1", &[&i])
                    .await
            })
        })
        .await
        .map_err(|_| ShelfError::Down)?;
        self.sent_blobs()
            .drop_one(owner.as_str(), id)
            .await
            .map_err(|_| ShelfError::Down)
    }

    /// A sent file's bytes, at most `limit`; gone if it isn't `owner`'s.
    pub async fn sent_bytes(
        &self,
        owner: &Owner,
        id: &str,
        limit: usize,
    ) -> Result<Vec<u8>, ShelfError> {
        let Some(s) = self.sent_find(owner, id).await? else {
            return Err(ShelfError::Gone);
        };
        if s.size as usize > limit {
            return Err(ShelfError::TooLarge);
        }
        match self.sent_blobs().load(owner.as_str(), &s.id).await {
            Ok(Some(b)) if b.len() <= limit => Ok(b),
            Ok(Some(_)) => Err(ShelfError::TooLarge),
            Ok(None) => Err(ShelfError::Gone),
            Err(_) => Err(ShelfError::Down),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_uuids_and_names_and_types_are_kept_plain() {
        let a = new_id().unwrap();
        assert!(is_stored_id(&a), "{a}");
        assert_ne!(a, new_id().unwrap());
        assert_eq!(clean_name("../../etc/passwd"), "passwd");
        assert_eq!(clean_name("C:\\x\\a b.pdf"), "a b.pdf");
        assert_eq!(clean_name("a\u{0}\nb"), "ab");
        assert_eq!(clean_name(".."), "file");
        assert_eq!(clean_name(&"x".repeat(400)).chars().count(), 255);
        assert_eq!(clean_mime("Image/PNG; charset=x"), "image/png");
        assert_eq!(clean_mime("text/html\"><x"), "application/octet-stream");
        assert_eq!(clean_mime(""), "application/octet-stream");
    }
}
