//! files' statements, through `cx.rows` only: the owner is the
//! transaction's, never named here. sesh keeps every file's bytes on the
//! gateway's volume, through `cx.files`, which picks the owner's folder
//! (specs/106 FR-001, ADR 0102).

use crate::core::cx::Refusal;
use crate::core::data::{self, Rows};
use crate::core::refs::Files;
use crate::core::seams::converter::Facts;

/// Where a file came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The person sent it in a chat.
    Sent,
    /// An agent made it.
    Made,
    /// An agent passed it on from another source.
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
}

/// Whether a file has been read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Waiting,
    /// A PDF with pages left to read; what is read so far is readable.
    Reading,
    Read,
    /// It can't be read; `why` says so. It is still a file.
    Unread,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Waiting => "waiting",
            State::Reading => "reading",
            State::Read => "read",
            State::Unread => "unread",
        }
    }

    fn of(s: &str) -> State {
        match s {
            "reading" => State::Reading,
            "read" => State::Read,
            "unread" => State::Unread,
            _ => State::Waiting,
        }
    }
}

/// What the gateway keeps about one file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Entry {
    pub id: String,
    /// The chat app's id for its copy there, if it has one.
    pub stored: Option<String>,
    pub name: String,
    pub kind: String,
    pub size: i64,
    pub sha256: String,
    pub origin: String,
    pub state: State,
    pub why: String,
    pub description: String,
    pub subjects: String,
    pub body: String,
    pub pages: Option<i32>,
    pub pages_read: i32,
    pub kept: bool,
    pub title: String,
    pub tags: Vec<String>,
    pub facts: Facts,
    /// [`SECRET`], [`FINE`], [`MOVED`], or nothing found yet.
    pub withheld: String,
    /// How many values were moved into secrets from it.
    pub moved: i32,
    pub created_at: i64,
}

/// Something in the file looks like a secret: out of the index, and
/// out of what an agent reads.
pub const SECRET: &str = "secret";
/// The person's word that it is fine.
pub const FINE: &str = "fine";
/// The person confirmed it: the values are in secrets and out of its
/// text, still in its own bytes.
pub const MOVED: &str = "moved";

impl Entry {
    /// Whether its values are held back.
    pub fn withheld(&self) -> bool {
        self.withheld == SECRET
    }

    /// Whether its own bytes hold what looks like a secret: handing it to
    /// another tool asks.
    pub fn holds_secrets(&self) -> bool {
        self.withheld == SECRET || self.withheld == MOVED
    }

    /// The entry as an agent may see it: a withheld file's description,
    /// subjects, title and text with each value that looks like a secret
    /// replaced by its kind.
    pub fn shown(&self) -> std::borrow::Cow<'_, Entry> {
        if !self.withheld() {
            return std::borrow::Cow::Borrowed(self);
        }
        use crate::core::secret_scan::redact;
        let mut e = self.clone();
        e.description = redact(&e.description);
        e.subjects = redact(&e.subjects);
        e.title = redact(&e.title);
        e.body = redact(&e.body);
        std::borrow::Cow::Owned(e)
    }
}

const COLUMNS: &str = "id, stored, name, kind, size, sha256, origin, state, why, description, \
     subjects, body, pages, pages_read, kept, title, tags, taken, zone, camera, width, height, \
     lat, lon, author, withheld, moved, created_at";

fn entry(r: &data::Row) -> Result<Entry, data::Error> {
    Ok(Entry {
        id: data::col(r, "id")?,
        stored: data::col(r, "stored")?,
        name: data::col(r, "name")?,
        kind: data::col(r, "kind")?,
        size: data::col(r, "size")?,
        sha256: data::col(r, "sha256")?,
        origin: data::col(r, "origin")?,
        state: State::of(&data::col::<String>(r, "state")?),
        why: data::col(r, "why")?,
        description: data::col(r, "description")?,
        subjects: data::col(r, "subjects")?,
        body: data::col(r, "body")?,
        pages: data::col(r, "pages")?,
        pages_read: data::col(r, "pages_read")?,
        kept: data::col(r, "kept")?,
        title: data::col(r, "title")?,
        tags: data::col(r, "tags")?,
        facts: Facts {
            taken: data::col(r, "taken")?,
            zone: data::col(r, "zone")?,
            camera: data::col(r, "camera")?,
            width: data::col(r, "width")?,
            height: data::col(r, "height")?,
            lat: data::col(r, "lat")?,
            lon: data::col(r, "lon")?,
            created: None,
            created_zone: None,
            author: data::col(r, "author")?,
        },
        withheld: data::col(r, "withheld")?,
        moved: data::col(r, "moved")?,
        created_at: data::col(r, "created_at")?,
    })
}

/// Whether `s` has the shape of a file's id.
pub fn is_id(s: &str) -> bool {
    s.len() == 34 && s.starts_with("f_") && s[2..].chars().all(|c| c.is_ascii_hexdigit())
}

fn new_id() -> Result<String, Refusal> {
    sesh_core::util::random_hex(16)
        .map(|h| format!("f_{h}"))
        .map_err(|_| {
            Refusal::Unavailable(crate::core::declare::Words::new(
                "The gateway couldn't make an id; nothing was done.",
            ))
        })
}

pub fn cut(s: &str, chars: usize) -> String {
    s.chars().take(chars).collect()
}

/// The SHA-256 of `b`, in hex.
pub fn sha256(b: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// The owner's entry with this id, if there is one.
pub async fn get(rows: &Rows<'_>, id: &str) -> Result<Option<Entry>, Refusal> {
    if !is_id(id) {
        return Ok(None);
    }
    let q = format!("SELECT {COLUMNS} FROM files WHERE id = $1");
    Ok(rows
        .query_opt(&q, &[&id])
        .await?
        .map(|r| entry(&r))
        .transpose()?)
}

/// The owner's entry for the chat app's file `stored`, if there is one.
pub async fn by_stored(rows: &Rows<'_>, stored: &str) -> Result<Option<Entry>, Refusal> {
    let q = format!("SELECT {COLUMNS} FROM files WHERE stored = $1");
    Ok(rows
        .query_opt(&q, &[&stored])
        .await?
        .map(|r| entry(&r))
        .transpose()?)
}

/// The owner's entries, in the order they came.
pub async fn all(rows: &Rows<'_>) -> Result<Vec<Entry>, Refusal> {
    let q = format!("SELECT {COLUMNS} FROM files ORDER BY created_at, seq");
    Ok(rows
        .query(&q, &[])
        .await?
        .iter()
        .map(entry)
        .collect::<Result<_, _>>()?)
}

/// How many entries the owner has.
pub async fn count(rows: &Rows<'_>) -> Result<i64, Refusal> {
    Ok(data::col(
        &rows
            .query_one("SELECT count(*) AS n FROM files", &[])
            .await?,
        "n",
    )?)
}

/// The owner's entries made before `cutoff` and not kept, oldest first,
/// at most `n`.
pub async fn older_than(rows: &Rows<'_>, cutoff: i64, n: i64) -> Result<Vec<Entry>, Refusal> {
    let q = format!(
        "SELECT {COLUMNS} FROM files WHERE created_at < $1 AND NOT kept \
         ORDER BY created_at, seq LIMIT $2"
    );
    Ok(rows
        .query(&q, &[&cutoff, &n])
        .await?
        .iter()
        .map(entry)
        .collect::<Result<_, _>>()?)
}

/// A new file to enter.
pub struct New<'b> {
    /// The chat app's copy, if it has one.
    pub stored: Option<&'b str>,
    pub name: &'b str,
    pub kind: &'b str,
    pub size: i64,
    pub origin: Origin,
    /// Its bytes, when the gateway has them already; a chat file's are
    /// copied in later (`copy`).
    pub bytes: Option<&'b [u8]>,
    /// Why it isn't read, decided before it is entered.
    pub unread: Option<&'b str>,
}

/// Enters a file, waiting to be read (or unread, with `why`); `None`
/// when the owner holds `max` entries already. A chat file already
/// entered is that entry.
pub async fn add(
    rows: &Rows<'_>,
    files: &Files<'_>,
    f: New<'_>,
    now: i64,
    max: i64,
) -> Result<Option<(Entry, bool)>, Refusal> {
    if let Some(stored) = f.stored
        && let Some(e) = by_stored(rows, stored).await?
    {
        return Ok(Some((e, false)));
    }
    if count(rows).await? >= max {
        return Ok(None);
    }
    let id = new_id()?;
    let (state, why) = match f.unread {
        Some(why) => (State::Unread, why),
        None => (State::Waiting, ""),
    };
    let size = f.bytes.map(|b| b.len() as i64).unwrap_or(f.size).max(0);
    let sha = f.bytes.map(sha256).unwrap_or_default();
    rows.execute(
        "INSERT INTO files (id, stored, name, kind, size, sha256, origin, state, why, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) ON CONFLICT (owner, stored) DO NOTHING",
        &[
            &id,
            &f.stored,
            &cut(f.name, 300),
            &cut(f.kind, 200),
            &size,
            &sha,
            &f.origin.as_str(),
            &state.as_str(),
            &why,
            &now,
        ],
    )
    .await?;
    if let Some(b) = f.bytes {
        put_bytes(rows, files, &id, b).await?;
    }
    Ok(get(rows, &id).await?.map(|e| (e, true)))
}

/// Keeps `bytes` as the file's own, on the volume; the entry keeps their
/// size and hash.
pub async fn put_bytes(
    rows: &Rows<'_>,
    files: &Files<'_>,
    id: &str,
    bytes: &[u8],
) -> Result<(), Refusal> {
    files.save_bytes(id, bytes).await?;
    rows.execute(
        "UPDATE files SET size = $2, sha256 = $3 WHERE id = $1",
        &[&id, &(bytes.len() as i64), &sha256(bytes)],
    )
    .await?;
    Ok(())
}

/// The bytes of a file the owner has, if sesh has them yet: the entry
/// must be there first, under the owner policy.
pub async fn bytes(
    rows: &Rows<'_>,
    files: &Files<'_>,
    id: &str,
) -> Result<Option<Vec<u8>>, Refusal> {
    if get(rows, id).await?.is_none() {
        return Ok(None);
    }
    files.load_bytes(id).await
}

/// Removes the owner's bytes that have no entry and are at least
/// `older` seconds old: a transaction that wrote them didn't commit.
pub async fn prune_bytes(rows: &Rows<'_>, files: &Files<'_>, older: u64) -> Result<(), Refusal> {
    for (id, age) in files.saved_ids().await? {
        if age >= older && get(rows, &id).await?.is_none() {
            files.drop_bytes(&id).await?;
        }
    }
    Ok(())
}

/// Marks whether a file's values are held back ([`SECRET`], [`FINE`]).
pub async fn set_withheld(rows: &Rows<'_>, id: &str, w: &str) -> Result<(), Refusal> {
    rows.execute("UPDATE files SET withheld = $2 WHERE id = $1", &[&id, &w])
        .await?;
    Ok(())
}

/// Records values moved into secrets: the file's text without them, how
/// many in all, and where it stands now; its bytes and their size and
/// SHA-256 if they changed (never yet: no cleaning, owner 2026-12-22).
pub async fn record_moved(
    rows: &Rows<'_>,
    id: &str,
    body: &str,
    moved: i32,
    withheld: &str,
    bytes: Option<&[u8]>,
) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE files SET body = $2, moved = $3, withheld = $4 WHERE id = $1",
        &[&id, &body, &moved, &withheld],
    )
    .await?;
    if let Some(b) = bytes {
        rows.execute(
            "UPDATE files SET size = $2, sha256 = $3 WHERE id = $1",
            &[&id, &(b.len() as i64), &sha256(b)],
        )
        .await?;
    }
    Ok(())
}

/// Records the chat app's copy of a file.
pub async fn set_stored(rows: &Rows<'_>, id: &str, stored: &str) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE files SET stored = $2 WHERE id = $1",
        &[&id, &stored],
    )
    .await?;
    Ok(())
}

/// What one reading (or one batch of a PDF) gave.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Progress {
    pub state: Option<State>,
    pub why: String,
    pub description: Option<String>,
    pub subjects: Option<String>,
    pub body: String,
    pub pages: Option<i32>,
    pub pages_read: i32,
    pub facts: Option<Facts>,
}

/// Records a reading: its state, words and, on the first batch, its
/// facts.
pub async fn record(rows: &Rows<'_>, id: &str, p: &Progress, now: i64) -> Result<(), Refusal> {
    let state = p.state.unwrap_or(State::Read);
    rows.execute(
        "UPDATE files SET state = $2, why = $3, \
           description = COALESCE($4, description), subjects = COALESCE($5, subjects), \
           body = $6, pages = $7, pages_read = $8, read_at = $9 WHERE id = $1",
        &[
            &id,
            &state.as_str(),
            &p.why,
            &p.description.as_deref().map(|d| cut(d, 400)),
            &p.subjects.as_deref().map(|s| cut(s, 400)),
            &p.body,
            &p.pages,
            &p.pages_read,
            &now,
        ],
    )
    .await?;
    if let Some(f) = &p.facts {
        let taken = f.taken.as_ref().or(f.created.as_ref());
        let zone = if f.taken.is_some() {
            f.zone.as_ref()
        } else {
            f.created_zone.as_ref()
        };
        rows.execute(
            "UPDATE files SET taken = $2, zone = $3, camera = $4, width = $5, height = $6, \
               lat = $7, lon = $8, author = $9 WHERE id = $1",
            &[
                &id, &taken, &zone, &f.camera, &f.width, &f.height, &f.lat, &f.lon, &f.author,
            ],
        )
        .await?;
    }
    Ok(())
}

/// Marks a file kept, with its title and tags.
pub async fn keep(rows: &Rows<'_>, id: &str, title: &str, tags: &[String]) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE files SET kept = true, title = $2, tags = $3 WHERE id = $1",
        &[&id, &cut(title, 120), &tags],
    )
    .await?;
    Ok(())
}

/// Removes the owner's entry and its bytes; whether there was one.
pub async fn remove(rows: &Rows<'_>, files: &Files<'_>, id: &str) -> Result<bool, Refusal> {
    let gone = rows
        .execute("DELETE FROM files WHERE id = $1", &[&id])
        .await?
        > 0;
    if gone {
        files.drop_bytes(id).await?;
    }
    Ok(gone)
}

/// How many writes, makes, hand-overs and keeps `run` has made.
pub async fn uses(rows: &Rows<'_>, run: i64) -> Result<i64, Refusal> {
    Ok(data::col(
        &rows
            .query_one(
                "SELECT count(*) AS n FROM files_uses WHERE run = $1",
                &[&run],
            )
            .await?,
        "n",
    )?)
}

/// Counts one write, make, hand-over or keep of `run`'s.
pub async fn used(rows: &Rows<'_>, run: i64, now: i64) -> Result<(), Refusal> {
    rows.execute(
        "INSERT INTO files_uses (run, at) VALUES ($1, $2)",
        &[&run, &now],
    )
    .await?;
    Ok(())
}

/// Forgets uses older than `before`: housekeeping.
pub async fn prune_uses(rows: &Rows<'_>, before: i64) -> Result<(), Refusal> {
    rows.execute("DELETE FROM files_uses WHERE at < $1", &[&before])
        .await?;
    Ok(())
}
