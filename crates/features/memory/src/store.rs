//! Memory's statements: its two tables, through `cx.rows`, in the
//! action's one transaction. The owner is the transaction's: no statement
//! names one (a new row takes it from the transaction, `schema.sql`), and
//! row-level security shows each statement that owner's rows only.

use sesh_gateway_core::cx::{Actor, Cx, Refusal};
use sesh_gateway_core::data::{self, AgentRef, FromRow, Row, Rows};

/// The changes kept for one memory: the newest.
pub const HISTORY_MAX: i64 = 50;

/// One fact.
#[derive(Debug, Clone, PartialEq)]
pub struct Fact {
    pub id: i64,
    pub text: String,
    pub profile: bool,
    pub updated_at: i64,
    /// `updated_at` as the agent is given it: `YYYY-MM-DD`.
    pub updated: String,
}

const FACT: &str = "id, text, profile, updated_at, \
    to_char(to_timestamp(updated_at) AT TIME ZONE 'UTC', 'YYYY-MM-DD') AS updated";

impl FromRow for Fact {
    fn from_row(r: &Row) -> Result<Self, data::Error> {
        Ok(Fact {
            id: data::col(r, "id")?,
            text: data::col(r, "text")?,
            profile: data::col(r, "profile")?,
            updated_at: data::col(r, "updated_at")?,
            updated: data::col(r, "updated")?,
        })
    }
}

/// One change to a memory: who, where, when; never its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub memory: i64,
    /// `added`, `updated`, `edited`, `profile_on` or `profile_off`.
    pub kind: String,
    /// The agent's id; none for the person or the operator.
    pub agent: Option<String>,
    /// `chat`, `schedule`, `job`, `card` or `operator`.
    pub place: String,
    pub at: i64,
}

impl FromRow for Change {
    fn from_row(r: &Row) -> Result<Self, data::Error> {
        Ok(Change {
            memory: data::col(r, "memory")?,
            kind: data::col(r, "kind")?,
            agent: data::agent_col_opt(r, "agent")?,
            place: data::col(r, "place")?,
            at: data::col(r, "at")?,
        })
    }
}

/// A fact's id as an argument gives it; anything else is no fact.
pub fn id_of(s: &str) -> Result<i64, Refusal> {
    s.trim().parse().map_err(|_| Refusal::NotFound)
}

/// Letter case, spacing and a final full stop aside: the same text.
pub fn normalised(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .trim_end_matches(['.', '!'])
        .to_string()
}

pub async fn get(rows: &Rows<'_>, id: i64) -> Result<Option<Fact>, Refusal> {
    Ok(rows
        .opt(
            &format!("SELECT {FACT} FROM memories WHERE id = $1"),
            &[&id],
        )
        .await?)
}

/// The facts with these ids, in the order given; one that isn't there is
/// left out.
pub async fn by_ids(rows: &Rows<'_>, ids: &[i64]) -> Result<Vec<Fact>, Refusal> {
    let all: Vec<Fact> = rows
        .all(
            &format!("SELECT {FACT} FROM memories WHERE id = ANY($1)"),
            &[&ids],
        )
        .await?;
    Ok(ids
        .iter()
        .filter_map(|id| all.iter().find(|f| f.id == *id).cloned())
        .collect())
}

/// Every fact, newest first.
pub async fn newest(rows: &Rows<'_>, limit: i64) -> Result<Vec<Fact>, Refusal> {
    Ok(rows
        .all(
            &format!("SELECT {FACT} FROM memories ORDER BY updated_at DESC, id DESC LIMIT $1"),
            &[&limit],
        )
        .await?)
}

/// The profile, oldest first.
pub async fn profile(rows: &Rows<'_>) -> Result<Vec<Fact>, Refusal> {
    Ok(rows
        .all(
            &format!("SELECT {FACT} FROM memories WHERE profile ORDER BY created_at, id"),
            &[],
        )
        .await?)
}

/// The profile's size: facts and characters.
pub async fn profile_size(rows: &Rows<'_>) -> Result<(i64, i64), Refusal> {
    let r = rows
        .query_one(
            "SELECT count(*) AS n, coalesce(sum(char_length(text)), 0)::bigint AS chars \
             FROM memories WHERE profile",
            &[],
        )
        .await?;
    Ok((r.get("n"), r.get("chars")))
}

pub async fn count(rows: &Rows<'_>) -> Result<i64, Refusal> {
    Ok(rows
        .query_one("SELECT count(*) AS n FROM memories", &[])
        .await?
        .get("n"))
}

/// The fact that says the same as `text`, the newest if several do.
pub async fn same_text(rows: &Rows<'_>, text: &str) -> Result<Option<i64>, Refusal> {
    let r = rows
        .query_opt(
            "SELECT id FROM memories \
             WHERE lower(regexp_replace(rtrim(text, '.!'), '\\s+', ' ', 'g')) = $1 \
             ORDER BY updated_at DESC, id DESC LIMIT 1",
            &[&normalised(text)],
        )
        .await?;
    Ok(r.map(|r| r.get("id")))
}

pub async fn insert(rows: &Rows<'_>, text: &str, now: i64) -> Result<i64, Refusal> {
    Ok(rows
        .query_one(
            "INSERT INTO memories (text, created_at, updated_at) VALUES ($1, $2, $2) RETURNING id",
            &[&text, &now],
        )
        .await?
        .get("id"))
}

/// A fact's new text; whether there was the fact.
pub async fn set_text(rows: &Rows<'_>, id: i64, text: &str, now: i64) -> Result<bool, Refusal> {
    Ok(rows
        .execute(
            "UPDATE memories SET text = $2, updated_at = $3 WHERE id = $1",
            &[&id, &text, &now],
        )
        .await?
        == 1)
}

/// What became of a request to put a fact in the profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marked {
    /// It has the mark asked for (`changed`: it didn't before).
    Done {
        changed: bool,
    },
    /// The profile has no room for it; nothing changed.
    Full,
    NoSuchFact,
}

/// Puts fact `id` in the profile, or takes it out. The bound is checked
/// in the statement that sets the mark; a fact already in stays in.
pub async fn set_profile(
    rows: &Rows<'_>,
    id: i64,
    on: bool,
    max_facts: i64,
    max_chars: i64,
) -> Result<Marked, Refusal> {
    let Some(was) = rows
        .query_opt(
            "SELECT profile FROM memories WHERE id = $1 FOR UPDATE",
            &[&id],
        )
        .await?
        .map(|r| r.get::<_, bool>("profile"))
    else {
        return Ok(Marked::NoSuchFact);
    };
    if was == on {
        return Ok(Marked::Done { changed: false });
    }
    let n = if on {
        rows.execute(
            "UPDATE memories m SET profile = true WHERE m.id = $1 \
             AND (SELECT count(*) FROM memories WHERE profile) < $2 \
             AND (SELECT coalesce(sum(char_length(text)), 0) FROM memories WHERE profile) \
                 + char_length(m.text) <= $3",
            &[&id, &max_facts, &max_chars],
        )
        .await?
    } else {
        rows.execute("UPDATE memories SET profile = false WHERE id = $1", &[&id])
            .await?
    };
    Ok(if n == 1 {
        Marked::Done { changed: true }
    } else {
        Marked::Full
    })
}

/// Removes fact `id` (its history goes with it); whether there was one.
pub async fn delete(rows: &Rows<'_>, id: i64) -> Result<bool, Refusal> {
    Ok(rows
        .execute("DELETE FROM memories WHERE id = $1", &[&id])
        .await?
        == 1)
}

pub async fn delete_all(rows: &Rows<'_>) -> Result<u64, Refusal> {
    Ok(rows.execute("DELETE FROM memories", &[]).await?)
}

/// Who and where, from the actor and its run: never from arguments.
fn source(cx: &Cx<'_>) -> (Option<String>, &'static str) {
    match cx.actor {
        Actor::Agent { agent, .. } => (
            Some(agent.0.clone()),
            // The places a memory's card has words for; any other
            // run's is told as a chat's.
            match cx.run.as_ref().and_then(|r| r.started_by.as_deref()) {
                Some("schedule") => "schedule",
                Some("job") => "job",
                _ => "chat",
            },
        ),
        Actor::Person { .. } => (None, "card"),
        Actor::Operator { .. } | Actor::Core { .. } => (None, "operator"),
    }
}

/// Records one change to fact `id`, keeping its newest [`HISTORY_MAX`].
pub async fn record(cx: &Cx<'_>, id: i64, kind: &str) -> Result<(), Refusal> {
    let (agent, place) = source(cx);
    let run = cx.run.as_ref().map(|r| r.id.0);
    cx.rows
        .execute(
            "INSERT INTO memory_changes (memory, kind, agent, place, run, at) \
             VALUES ($1, $2, $3, $4, $5, $6)",
            &[
                &id,
                &kind,
                &agent.as_deref().map(AgentRef),
                &place,
                &run,
                &cx.now,
            ],
        )
        .await?;
    cx.rows
        .execute(
            "DELETE FROM memory_changes WHERE memory = $1 AND id NOT IN \
             (SELECT id FROM memory_changes WHERE memory = $1 ORDER BY id DESC LIMIT $2)",
            &[&id, &HISTORY_MAX],
        )
        .await?;
    Ok(())
}

/// Every change kept for the owner's facts, oldest first.
pub async fn history(rows: &Rows<'_>) -> Result<Vec<Change>, Refusal> {
    Ok(rows
        .all(
            "SELECT memory, kind, agent, place, at FROM memory_changes ORDER BY id",
            &[],
        )
        .await?)
}

/// The facts added, and the others updated, in run `run`.
pub async fn made_in(rows: &Rows<'_>, run: i64) -> Result<(i64, i64), Refusal> {
    let r = rows
        .query_one(
            "SELECT count(*) FILTER (WHERE added) AS added, \
             count(*) FILTER (WHERE NOT added) AS updated FROM \
             (SELECT memory, bool_or(kind = 'added') AS added FROM memory_changes \
              WHERE run = $1 AND kind IN ('added', 'updated') GROUP BY memory) m",
            &[&run],
        )
        .await?;
    Ok((r.get("added"), r.get("updated")))
}
