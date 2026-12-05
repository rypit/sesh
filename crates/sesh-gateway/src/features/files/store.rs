//! files' statements, through `cx.rows` only: the owner is the
//! transaction's, never named here.

use crate::core::cx::Refusal;
use crate::core::data::{self, Rows};
use crate::core::refs::Stored;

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Waiting,
    Read,
    /// It can't be read; `why` says so. It is still a file.
    Unread,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Waiting => "waiting",
            State::Read => "read",
            State::Unread => "unread",
        }
    }

    fn of(s: &str) -> State {
        match s {
            "read" => State::Read,
            "unread" => State::Unread,
            _ => State::Waiting,
        }
    }
}

/// What the gateway keeps about one file.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: String,
    pub stored: String,
    pub name: String,
    pub kind: String,
    pub size: i64,
    pub origin: String,
    pub state: State,
    pub why: String,
    pub description: String,
    pub subjects: String,
    pub body: String,
    pub created_at: i64,
}

const COLUMNS: &str =
    "id, stored, name, kind, size, origin, state, why, description, subjects, body, created_at";

fn entry(r: &data::Row) -> Result<Entry, data::Error> {
    Ok(Entry {
        id: data::col(r, "id")?,
        stored: data::col(r, "stored")?,
        name: data::col(r, "name")?,
        kind: data::col(r, "kind")?,
        size: data::col(r, "size")?,
        origin: data::col(r, "origin")?,
        state: State::of(&data::col::<String>(r, "state")?),
        why: data::col(r, "why")?,
        description: data::col(r, "description")?,
        subjects: data::col(r, "subjects")?,
        body: data::col(r, "body")?,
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

fn cut(s: &str, chars: usize) -> String {
    s.chars().take(chars).collect()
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

/// The owner's entry for the stored file `stored`, if there is one.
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

/// The owner's entries made before `cutoff`, oldest first, at most `n`.
pub async fn older_than(rows: &Rows<'_>, cutoff: i64, n: i64) -> Result<Vec<Entry>, Refusal> {
    let q = format!(
        "SELECT {COLUMNS} FROM files WHERE created_at < $1 ORDER BY created_at, seq LIMIT $2"
    );
    Ok(rows
        .query(&q, &[&cutoff, &n])
        .await?
        .iter()
        .map(entry)
        .collect::<Result<_, _>>()?)
}

/// The owner's entry for a stored file, made if there is none yet (waiting
/// to be read, unless its text is given). `None` when the owner holds
/// `max` entries already.
pub async fn ensure(
    rows: &Rows<'_>,
    f: &Stored,
    origin: Origin,
    text: Option<&str>,
    now: i64,
    max: i64,
) -> Result<Option<(Entry, bool)>, Refusal> {
    if let Some(e) = by_stored(rows, &f.id).await? {
        return Ok(Some((e, false)));
    }
    let n: i64 = data::col(
        &rows
            .query_one("SELECT count(*) AS n FROM files", &[])
            .await?,
        "n",
    )?;
    if n >= max {
        return Ok(None);
    }
    let id = new_id()?;
    let state = if text.is_some() {
        State::Read
    } else {
        State::Waiting
    };
    rows.execute(
        "INSERT INTO files (id, stored, name, kind, size, origin, state, body, created_at, read_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) ON CONFLICT (owner, stored) DO NOTHING",
        &[
            &id,
            &f.id,
            &cut(&f.name, 300),
            &cut(&f.mime, 200),
            &f.size.max(0),
            &origin.as_str(),
            &state.as_str(),
            &text.unwrap_or(""),
            &now,
            &text.map(|_| now),
        ],
    )
    .await?;
    Ok(by_stored(rows, &f.id).await?.map(|e| (e, true)))
}

/// Records what reading a file gave, or why it couldn't be read.
pub async fn finish(
    rows: &Rows<'_>,
    id: &str,
    state: State,
    why: &str,
    r: &super::read::Reading,
    now: i64,
) -> Result<(), Refusal> {
    rows.execute(
        "UPDATE files SET state = $2, why = $3, description = $4, subjects = $5, body = $6, \
         read_at = $7 WHERE id = $1",
        &[
            &id,
            &state.as_str(),
            &why,
            &cut(&r.description, 400),
            &cut(&r.subjects, 400),
            &r.body,
            &now,
        ],
    )
    .await?;
    Ok(())
}

/// Removes the owner's entry; whether there was one.
pub async fn remove(rows: &Rows<'_>, id: &str) -> Result<bool, Refusal> {
    Ok(rows
        .execute("DELETE FROM files WHERE id = $1", &[&id])
        .await?
        > 0)
}

/// How many writes, makes and hand-overs `run` has made.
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

/// Counts one write, make or hand-over of `run`'s.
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
