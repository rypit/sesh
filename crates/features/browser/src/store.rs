//! The browser's statements: its two tables, through `cx.rows`, in the
//! action's one transaction. The owner is the transaction's: no statement
//! names one.

use super::downloads::PER_AGENT;
use sesh_gateway_core::data::{self, AgentRef, FromRow, Row, Rows};

/// Whether the person approved a first login to `host`.
pub async fn approved(rows: &Rows<'_>, host: &str) -> Result<bool, data::Error> {
    Ok(rows
        .query_opt(
            "SELECT 1 AS one FROM browser_sites WHERE host = $1",
            &[&host],
        )
        .await?
        .is_some())
}

/// The person approved a login to `host`: later ones ask nobody.
pub async fn approve(rows: &Rows<'_>, host: &str, at: i64) -> Result<(), data::Error> {
    rows.execute(
        "INSERT INTO browser_sites (host, at) VALUES ($1, $2) ON CONFLICT (owner, host) DO NOTHING",
        &[&host, &at],
    )
    .await
    .map(|_| ())
}

/// No first login to `host` is approved any more (its login was forgotten).
pub async fn unapprove(rows: &Rows<'_>, host: &str) -> Result<(), data::Error> {
    rows.execute("DELETE FROM browser_sites WHERE host = $1", &[&host])
        .await
        .map(|_| ())
}

/// One download an agent holds, as it is told of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub r#ref: String,
    pub name: String,
    pub mime: String,
    pub size: i64,
}

impl FromRow for Held {
    fn from_row(r: &Row) -> Result<Self, data::Error> {
        Ok(Held {
            r#ref: data::col(r, "ref")?,
            name: data::col(r, "name")?,
            mime: data::col(r, "mime")?,
            size: data::col(r, "size")?,
        })
    }
}

/// A new download of `agent`'s, kept under `key`; the agent's oldest go
/// past the limit.
#[allow(clippy::too_many_arguments)]
pub async fn keep(
    rows: &Rows<'_>,
    key: &str,
    agent: &str,
    r#ref: &str,
    name: &str,
    mime: &str,
    bytes: &[u8],
    at: i64,
) -> Result<(), data::Error> {
    let size = bytes.len() as i64;
    rows.execute(
        "INSERT INTO browser_downloads (key, agent, ref, name, mime, size, bytes, at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        &[
            &key,
            &AgentRef(agent),
            &r#ref,
            &name,
            &mime,
            &size,
            &bytes,
            &at,
        ],
    )
    .await?;
    rows.execute(
        "DELETE FROM browser_downloads WHERE agent = $1 AND key NOT IN \
         (SELECT key FROM browser_downloads WHERE agent = $1 ORDER BY at DESC, key LIMIT $2)",
        &[&AgentRef(agent), &PER_AGENT],
    )
    .await
    .map(|_| ())
}

/// The downloads `agent` holds, newest first.
pub async fn held(rows: &Rows<'_>, agent: &str) -> Result<Vec<Held>, data::Error> {
    rows.all(
        "SELECT ref, name, mime, size FROM browser_downloads WHERE agent = $1 \
         ORDER BY at DESC, key",
        &[&AgentRef(agent)],
    )
    .await
}

/// A download's bytes, by its key.
pub async fn bytes(rows: &Rows<'_>, key: &str) -> Result<Option<Vec<u8>>, data::Error> {
    match rows
        .query_opt(
            "SELECT bytes FROM browser_downloads WHERE key = $1",
            &[&key],
        )
        .await?
    {
        Some(r) => Ok(Some(data::col(&r, "bytes")?)),
        None => Ok(None),
    }
}

/// Downloads older than `before` go.
pub async fn prune(rows: &Rows<'_>, before: i64) -> Result<u64, data::Error> {
    rows.execute("DELETE FROM browser_downloads WHERE at < $1", &[&before])
        .await
}

/// The hosts opened in `chat` (`browser_chat_sites`).
pub async fn opened_in(rows: &Rows<'_>, chat: &str) -> Result<Vec<String>, data::Error> {
    rows.query(
        "SELECT host FROM browser_chat_sites WHERE chat = $1",
        &[&chat],
    )
    .await?
    .iter()
    .map(|r| data::col::<String>(r, "host"))
    .collect()
}

/// The host last opened in `chat`, if any (specs/091): the newest `at`,
/// a tie going by name.
pub async fn last_opened(rows: &Rows<'_>, chat: &str) -> Result<Option<String>, data::Error> {
    rows.query_opt(
        "SELECT host FROM browser_chat_sites WHERE chat = $1 ORDER BY at DESC, host LIMIT 1",
        &[&chat],
    )
    .await?
    .map(|r| data::col::<String>(&r, "host"))
    .transpose()
}

/// `host` was opened in `chat` at `at`: another page there asks nobody,
/// and it is the chat's last site opened until another is.
pub async fn opened(rows: &Rows<'_>, chat: &str, host: &str, at: i64) -> Result<(), data::Error> {
    rows.execute(
        "INSERT INTO browser_chat_sites (chat, host, at) VALUES ($1, $2, $3) \
         ON CONFLICT (owner, chat, host) DO UPDATE SET at = GREATEST(browser_chat_sites.at, EXCLUDED.at)",
        &[&chat, &host, &at],
    )
    .await
    .map(|_| ())
}

/// Sites opened in chats before `before` are forgotten.
pub async fn prune_opened(rows: &Rows<'_>, before: i64) -> Result<u64, data::Error> {
    rows.execute("DELETE FROM browser_chat_sites WHERE at < $1", &[&before])
        .await
}

/// The hosts `agent`'s browser was on while the person drove it
/// (`browser_person_sites`, F10).
pub async fn person_sites(rows: &Rows<'_>, agent: &str) -> Result<Vec<String>, data::Error> {
    rows.query(
        "SELECT host FROM browser_person_sites WHERE agent = $1",
        &[&AgentRef(agent)],
    )
    .await?
    .iter()
    .map(|r| data::col::<String>(r, "host"))
    .collect()
}

/// `agent`'s browser was on `host` while the person drove it.
pub async fn person_site(
    rows: &Rows<'_>,
    agent: &str,
    host: &str,
    at: i64,
) -> Result<(), data::Error> {
    rows.execute(
        "INSERT INTO browser_person_sites (agent, host, at) VALUES ($1, $2, $3) \
         ON CONFLICT (owner, agent, host) DO NOTHING",
        &[&AgentRef(agent), &host, &at],
    )
    .await
    .map(|_| ())
}

/// The person let `agent` use these hosts: they are no longer held.
pub async fn person_sites_cleared(
    rows: &Rows<'_>,
    agent: &str,
    hosts: &[String],
) -> Result<(), data::Error> {
    rows.execute(
        "DELETE FROM browser_person_sites WHERE agent = $1 AND host = ANY($2)",
        &[&AgentRef(agent), &hosts],
    )
    .await
    .map(|_| ())
}
