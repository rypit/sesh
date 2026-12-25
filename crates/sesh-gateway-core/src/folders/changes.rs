//! A change to a person's folder, written down before the disk
//! (specs/119 research R3, ADR 0113): like the operation record (ADR
//! 0101), but for sesh's own disk. A started row is committed on its
//! own before a file is touched; the action's transaction settles it. A
//! row holds the path's digest and the versions, never a path or text.
//! A file's history is its settled rows, newest first.

use crate::data::{self, Error, Rows};
use std::collections::HashMap;

/// One file's change, before it is made.
#[derive(Debug, Clone)]
pub(crate) struct Planned {
    /// Whose place the file is in.
    pub feature: &'static str,
    pub digest: String,
    pub from: Option<String>,
    pub to: Option<String>,
    pub kind: &'static str,
}

/// Where a change comes from, as the gateway knows it: never from an
/// argument (FR-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    /// `person`, `chat`, `run`, `operator`, `core`, `outside` or
    /// `chat_app`.
    pub word: &'static str,
    /// The words the run's source declares, when it is a run's.
    pub source: Option<String>,
    pub agent: Option<String>,
    pub run: Option<i64>,
}

impl Origin {
    /// A file changed outside sesh, taken in by the check.
    pub(crate) const OUTSIDE: Origin = Origin {
        word: "outside",
        source: None,
        agent: None,
        run: None,
    };

    /// A chat the person deleted in the chat app, removed by the feature
    /// that keeps past chats (specs/122 FR-016).
    pub(crate) const CHAT_APP: Origin = Origin {
        word: "chat_app",
        source: None,
        agent: None,
        run: None,
    };

    /// The words an entry's stamp and a commit's message say it in.
    pub fn words(&self) -> String {
        words(self.word, self.source.as_deref())
    }
}

/// An origin's words: `you`, `chat`, a source's own words in lower case
/// (`your schedule`), `operator`, `sesh`, `outside sesh`.
pub fn words(origin: &str, source: Option<&str>) -> String {
    match origin {
        "person" => "you".into(),
        "chat" => "chat".into(),
        "run" => source
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "a background run".into()),
        "operator" => "operator".into(),
        "outside" => "outside sesh".into(),
        "chat_app" => "the chat app".into(),
        _ => "sesh".into(),
    }
}

/// Starts a row for each planned change; their ids.
pub(crate) async fn start(
    rows: &Rows<'_>,
    planned: &[Planned],
    origin: &Origin,
    now: i64,
) -> Result<Vec<i64>, Error> {
    let owner = rows.owner().unwrap_or_default().to_string();
    let mut ids = vec![];
    for p in planned {
        let r = rows
            .query_one(
                "INSERT INTO folder_changes (owner, feature, path_digest, from_version, \
                 to_version, kind, origin, source, agent, run, state, started_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::text::uuid, $10, 'started', $11) \
                 RETURNING id",
                &[
                    &owner,
                    &p.feature,
                    &p.digest,
                    &p.from,
                    &p.to,
                    &p.kind,
                    &origin.word,
                    &origin.source,
                    &origin.agent,
                    &origin.run,
                    &now,
                ],
            )
            .await?;
        ids.push(data::col(&r, "id")?);
    }
    Ok(ids)
}

/// Settles rows `ids`, in the commit that holds them if it is known.
pub(crate) async fn settle(
    rows: &Rows<'_>,
    ids: &[i64],
    commit: Option<&str>,
    now: i64,
) -> Result<(), Error> {
    if ids.is_empty() {
        return Ok(());
    }
    rows.execute(
        "UPDATE folder_changes SET state = 'settled', commit = $2, settled_at = $3 \
         WHERE id = ANY($1) AND state = 'started'",
        &[&ids, &commit, &now],
    )
    .await?;
    Ok(())
}

/// Settles rows `ids` failed: the file is as it was.
pub(crate) async fn fail(rows: &Rows<'_>, ids: &[i64], now: i64) -> Result<(), Error> {
    if ids.is_empty() {
        return Ok(());
    }
    rows.execute(
        "UPDATE folder_changes SET state = 'failed', settled_at = $2 \
         WHERE id = ANY($1) AND state = 'started'",
        &[&ids, &now],
    )
    .await?;
    Ok(())
}

/// A started row nobody is finishing.
#[derive(Debug, Clone)]
pub(crate) struct Orphan {
    pub id: i64,
    pub digest: String,
    pub to: Option<String>,
    pub kind: String,
    pub origin: String,
    pub source: Option<String>,
}

/// Whether this owner has a started row at all: a look that claims
/// nothing, for before the folder is held.
pub(crate) async fn any_started(rows: &Rows<'_>) -> Result<bool, Error> {
    Ok(rows
        .query_opt(
            "SELECT 1 AS one FROM folder_changes WHERE state = 'started' LIMIT 1",
            &[],
        )
        .await?
        .is_some())
}

/// This owner's started rows whose own transaction is over, claimed for
/// this one: a row another transaction is settling right now is locked
/// and left to it. Called only with the owner's folder held: a change
/// holds it from before its row is started until the row is settled in
/// its own transaction, so a row claimed here is no change in progress.
pub(crate) async fn orphans(rows: &Rows<'_>) -> Result<Vec<Orphan>, Error> {
    let found = rows
        .query(
            "SELECT id, path_digest, to_version, kind, origin, source \
             FROM folder_changes WHERE state = 'started' ORDER BY id \
             FOR UPDATE SKIP LOCKED",
            &[],
        )
        .await?;
    let mut out = vec![];
    for r in &found {
        out.push(Orphan {
            id: data::col(r, "id")?,
            digest: data::col(r, "path_digest")?,
            to: data::col(r, "to_version")?,
            kind: data::col(r, "kind")?,
            origin: data::col(r, "origin")?,
            source: data::col(r, "source")?,
        });
    }
    Ok(out)
}

/// One settled change to a file, as its history shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Was {
    pub id: i64,
    /// When it was settled.
    pub at: i64,
    /// `made`, `changed`, `put_back`, `forgot`, `moved`, `removed` or
    /// `logged`.
    pub kind: String,
    /// Where it came from, in the gateway's words (`you`, `chat`, `your
    /// schedule`, `operator`, `sesh`, `outside sesh`).
    pub from_where: String,
    /// The version before it; none for a file it made.
    pub before: Option<String>,
    /// The version after it; none for a file it removed.
    pub after: Option<String>,
}

/// The settled changes to the path with `digest` in `feature`'s place,
/// newest first.
pub(crate) async fn history(
    rows: &Rows<'_>,
    feature: &str,
    digest: &str,
    limit: i64,
) -> Result<Vec<Was>, Error> {
    let found = rows
        .query(
            "SELECT id, settled_at, kind, origin, source, from_version, to_version \
             FROM folder_changes WHERE feature = $1 AND path_digest = $2 \
             AND state = 'settled' ORDER BY id DESC LIMIT $3",
            &[&feature, &digest, &limit],
        )
        .await?;
    let mut out = vec![];
    for r in &found {
        let origin: String = data::col(r, "origin")?;
        let source: Option<String> = data::col(r, "source")?;
        out.push(Was {
            id: data::col(r, "id")?,
            at: data::col::<Option<i64>>(r, "settled_at")?.unwrap_or(0),
            kind: data::col(r, "kind")?,
            from_where: words(&origin, source.as_deref()),
            before: data::col(r, "from_version")?,
            after: data::col(r, "to_version")?,
        });
    }
    Ok(out)
}

/// When each of `digests` last changed, by its settled rows.
pub(crate) async fn last_changed(
    rows: &Rows<'_>,
    digests: &[String],
) -> Result<HashMap<String, i64>, Error> {
    let mut out = HashMap::new();
    if digests.is_empty() {
        return Ok(out);
    }
    let found = rows
        .query(
            "SELECT path_digest, max(settled_at) AS at FROM folder_changes \
             WHERE path_digest = ANY($1) AND state = 'settled' GROUP BY path_digest",
            &[&digests],
        )
        .await?;
    for r in &found {
        out.insert(
            data::col(r, "path_digest")?,
            data::col::<Option<i64>>(r, "at")?.unwrap_or(0),
        );
    }
    Ok(out)
}

/// Whether a settled change in `feature`'s place went from or to
/// `version`: what makes a version one of that feature's to read back.
pub(crate) async fn knows(rows: &Rows<'_>, feature: &str, version: &str) -> Result<bool, Error> {
    Ok(rows
        .query_opt(
            "SELECT 1 FROM folder_changes WHERE feature = $1 AND state = 'settled' \
             AND (to_version = $2 OR from_version = $2) LIMIT 1",
            &[&feature, &version],
        )
        .await?
        .is_some())
}

/// Every row of this owner's, gone: the folder was removed whole.
pub(crate) async fn forget_all(rows: &Rows<'_>) -> Result<u64, Error> {
    rows.execute("DELETE FROM folder_changes", &[]).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_a_change_came_from_is_said_in_fixed_words() {
        for (origin, source, want) in [
            ("person", None, "you"),
            ("chat", None, "chat"),
            ("run", Some("Your schedule"), "your schedule"),
            ("run", Some("Your job"), "your job"),
            ("run", None, "a background run"),
            ("operator", None, "operator"),
            ("core", None, "sesh"),
            ("outside", None, "outside sesh"),
            ("chat_app", None, "the chat app"),
        ] {
            assert_eq!(words(origin, source), want);
        }
        assert_eq!(Origin::OUTSIDE.words(), "outside sesh");
        assert_eq!(Origin::CHAT_APP.words(), "the chat app");
    }
}
