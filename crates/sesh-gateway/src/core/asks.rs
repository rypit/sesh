//! The asks an agent's changes wait on (specs/037 contract §4 step 4, §7;
//! ADR 0007, ADR 0018, ADR 0043 d5, d19): the store, written once against
//! Postgres, under the owner policy.
//!
//! An ask stores the exact call (the agent, its run, the action and the
//! arguments). It has no secret: only the person, in their signed-in chat,
//! answers it (threat model F6; `Kernel::answer`). It moves only from
//! `pending` to `running` (the one yes that wins a compare-and-set),
//! `denied` or `expired`, and from `running` to `done`. A denied or
//! expired ask keeps nothing of its call; a done one keeps its outcome
//! until it is delivered, once, or its hold ends. The kernel is the only
//! caller: no feature reaches this module.
//!
//! An ask's entry in the run that asked (`run_entries`, outcome `asked`)
//! follows it: denied or expired here, and the stored call's outcome when
//! it ran.

use super::data::{self, AgentRef, Error, FromRow, Row, Rows};
use serde_json::Value;

/// One ask, as stored.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub id: String,
    pub owner: String,
    pub agent: String,
    pub run: i64,
    pub feature: String,
    pub action: String,
    pub identity: String,
    pub created_at: i64,
    pub expires_at: i64,
    /// pending, running, done, denied or expired.
    pub state: String,
    pub reason: Option<String>,
    pub decided_at: Option<i64>,
    pub args: Option<Value>,
    /// done, refused, failed or unknown, once it ran.
    pub outcome: Option<String>,
    pub result: Option<Value>,
    pub hold_until: Option<i64>,
    pub delivered_at: Option<i64>,
    /// What the person chose with their yes (`Prompt::choices`), for the
    /// stored call's handler: checked values, never the agent's.
    pub chosen: Option<Value>,
}

const COLS: &str = "id, owner, agent, run, feature, action, identity, created_at, \
     expires_at, state, reason, decided_at, args::text AS args, outcome, result::text AS result, \
     hold_until, delivered_at, chosen::text AS chosen";

/// What an ask keeps of its call, cleared once it is no longer needed.
const ERASE: &str = "args = NULL, result = NULL, chosen = NULL";

fn json(r: &Row, name: &str) -> Result<Option<Value>, Error> {
    let t: Option<String> = data::col(r, name)?;
    Ok(t.and_then(|t| serde_json::from_str(&t).ok()))
}

impl FromRow for Ask {
    fn from_row(r: &Row) -> Result<Self, Error> {
        Ok(Ask {
            id: data::col(r, "id")?,
            owner: data::col(r, "owner")?,
            agent: data::agent_col(r, "agent")?,
            run: data::col(r, "run")?,
            feature: data::col(r, "feature")?,
            action: data::col(r, "action")?,
            identity: data::col(r, "identity")?,
            created_at: data::col(r, "created_at")?,
            expires_at: data::col(r, "expires_at")?,
            state: data::col(r, "state")?,
            reason: data::col(r, "reason")?,
            decided_at: data::col(r, "decided_at")?,
            args: json(r, "args")?,
            outcome: data::col(r, "outcome")?,
            result: json(r, "result")?,
            hold_until: data::col(r, "hold_until")?,
            delivered_at: data::col(r, "delivered_at")?,
            chosen: json(r, "chosen")?,
        })
    }
}

/// JSON with object keys sorted and no whitespace.
pub fn canonical(v: &Value) -> String {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .iter()
                .map(|k| format!("{}:{}", Value::String((*k).clone()), canonical(&m[*k])))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        Value::Array(a) => format!(
            "[{}]",
            a.iter().map(canonical).collect::<Vec<_>>().join(",")
        ),
        other => other.to_string(),
    }
}

/// A call's identity: the agent, the action and the canonical arguments,
/// whatever their key order. Not the run: the same call from another run
/// is the same call.
pub fn identity(agent: &str, feature: &str, action: &str, args: &Value) -> String {
    sha256_hex(&format!(
        "{agent}\0{feature}\0{action}\0{}",
        canonical(args)
    ))
}

pub fn sha256_hex(s: &str) -> String {
    sesh_core::util::sha256_hex(s.as_bytes())
}

/// 32 random bytes, URL-safe base64: a card grant's secret.
pub fn new_secret() -> String {
    use base64::Engine;
    let b = sesh_core::util::random_bytes(32).expect("OS random source");
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

pub fn new_id() -> String {
    sesh_core::util::random_hex(16).expect("OS random source")
}

/// Compares in time independent of where the strings differ.
pub fn ct_eq(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

pub(in crate::core) async fn insert(rows: &Rows<'_>, a: &Ask) -> Result<(), Error> {
    let args = a.args.as_ref().map(Value::to_string);
    rows.execute(
        "INSERT INTO asks (id, owner, agent, run, feature, action, identity, \
         created_at, expires_at, state, args) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'pending', $10::text::jsonb)",
        &[
            &a.id,
            &a.owner,
            &AgentRef(&a.agent),
            &a.run,
            &a.feature,
            &a.action,
            &a.identity,
            &a.created_at,
            &a.expires_at,
            &args,
        ],
    )
    .await?;
    Ok(())
}

pub(in crate::core) async fn get(rows: &Rows<'_>, id: &str) -> Result<Option<Ask>, Error> {
    rows.opt(&format!("SELECT {COLS} FROM asks WHERE id = $1"), &[&id])
        .await
}

/// The newest ask with this identity.
pub(in crate::core) async fn latest(
    rows: &Rows<'_>,
    agent: &str,
    identity: &str,
) -> Result<Option<Ask>, Error> {
    rows.opt(
        &format!(
            "SELECT {COLS} FROM asks WHERE agent = $1 AND identity = $2 ORDER BY seq DESC LIMIT 1"
        ),
        &[&AgentRef(agent), &identity],
    )
    .await
}

/// The owner's asks pending and unexpired, and those made in the last
/// hour, whichever of their agents made them: a person is asked only so
/// often (threat model F29).
pub(in crate::core) async fn counts(
    rows: &Rows<'_>,
    owner: &str,
    now: i64,
) -> Result<(i64, i64), Error> {
    let r = rows
        .query_one(
            "SELECT count(*) FILTER (WHERE state = 'pending' AND expires_at > $2) AS pending, \
                    count(*) FILTER (WHERE created_at > $3) AS hour \
             FROM asks WHERE owner = $1",
            &[&owner, &now, &(now - 3600)],
        )
        .await?;
    Ok((data::col(&r, "pending")?, data::col(&r, "hour")?))
}

/// Inserts `a` only if its owner is still under both limits, counting
/// and inserting under a lock on the owner's asks for this transaction:
/// calls made at once can't all pass the count (threat model F29).
/// False, and nothing inserted, when a limit is reached.
pub(in crate::core) async fn insert_within(
    rows: &Rows<'_>,
    a: &Ask,
    pending_max: i64,
    per_hour: i64,
) -> Result<bool, Error> {
    rows.execute(
        "SELECT pg_advisory_xact_lock(hashtext('asks:' || $1::text)::bigint)",
        &[&a.owner],
    )
    .await?;
    let (pending, hour) = counts(rows, &a.owner, a.created_at).await?;
    if pending >= pending_max || hour >= per_hour {
        return Ok(false);
    }
    insert(rows, a).await?;
    Ok(true)
}

/// The one yes: `pending → running`, as a compare-and-set, keeping what
/// the person chose. True only for the decision that wins.
pub(in crate::core) async fn start(
    rows: &Rows<'_>,
    id: &str,
    now: i64,
    chosen: &Value,
) -> Result<bool, Error> {
    let chosen = chosen.to_string();
    Ok(rows
        .execute(
            "UPDATE asks SET state = 'running', decided_at = $2, chosen = $3::text::jsonb \
             WHERE id = $1 AND state = 'pending'",
            &[&id, &now, &chosen],
        )
        .await?
        == 1)
}

/// `pending → denied` or `pending → expired`, erasing the call.
pub(in crate::core) async fn close(
    rows: &Rows<'_>,
    id: &str,
    to: &str,
    reason: Option<&str>,
    now: i64,
) -> Result<bool, Error> {
    debug_assert!(matches!(to, "denied" | "expired"));
    let moved = rows
        .execute(
            &format!(
                "UPDATE asks SET state = $2, reason = COALESCE($3, reason), decided_at = $4, {ERASE} \
                 WHERE id = $1 AND state = 'pending'"
            ),
            &[&id, &to, &reason, &now],
        )
        .await?
        == 1;
    if moved {
        rows.execute(
            "UPDATE run_entries SET outcome = $2 WHERE ask = $1 AND outcome = 'asked'",
            &[&id, &to],
        )
        .await?;
        // A list's rows keep nothing of their calls either (specs/100).
        let rows_to = if to == "denied" {
            "declined"
        } else {
            "expired"
        };
        super::lists::close_all(rows, id, rows_to, now).await?;
    }
    Ok(moved)
}

/// The run finished: `running → done`, with its outcome, held for the
/// agent until `hold_until`.
pub(in crate::core) async fn finish(
    rows: &Rows<'_>,
    id: &str,
    outcome: &str,
    result: Option<&Value>,
    hold_until: i64,
) -> Result<bool, Error> {
    let result = result.map(Value::to_string);
    Ok(rows
        .execute(
            "UPDATE asks SET state = 'done', outcome = $2, result = $3::text::jsonb, hold_until = $4 \
             WHERE id = $1 AND state = 'running'",
            &[&id, &outcome, &result, &hold_until],
        )
        .await?
        == 1)
}

/// Hands a settled ask's outcome to its agent, once: a compare-and-set on
/// `delivered_at` that erases what is left of the call.
pub(in crate::core) async fn deliver(rows: &Rows<'_>, id: &str, now: i64) -> Result<bool, Error> {
    Ok(rows
        .execute(
            &format!(
                "UPDATE asks SET delivered_at = $2, {ERASE} \
                 WHERE id = $1 AND delivered_at IS NULL AND state IN ('done', 'denied', 'expired')"
            ),
            &[&id, &now],
        )
        .await?
        == 1)
}

/// Housekeeping, across owners: a pending ask past its expiry expires, and
/// an outcome nobody collected is erased once its hold ends.
pub(in crate::core) async fn sweep(all: &Rows<'_>, now: i64) -> Result<(), Error> {
    debug_assert!(all.owner().is_none());
    all.execute(
        &format!(
            "UPDATE asks SET state = 'expired', decided_at = $1, {ERASE} \
             WHERE state = 'pending' AND expires_at <= $1"
        ),
        &[&now],
    )
    .await?;
    all.execute(
        "UPDATE run_entries SET outcome = 'expired' WHERE outcome = 'asked' \
         AND ask IN (SELECT id FROM asks WHERE state = 'expired')",
        &[],
    )
    .await?;
    all.execute(
        "UPDATE list_rows SET state = 'expired', args = NULL, ended_at = $1 \
         WHERE state = 'listed' AND ask IN (SELECT id FROM asks WHERE state = 'expired')",
        &[&now],
    )
    .await?;
    super::lists::sweep(all, now - super::lists::KEEP_SECS).await?;
    all.execute(
        &format!(
            "UPDATE asks SET {ERASE} WHERE state = 'done' AND delivered_at IS NULL \
             AND hold_until <= $1 AND (args IS NOT NULL OR result IS NOT NULL)"
        ),
        &[&now],
    )
    .await?;
    Ok(())
}

/// At start, across owners: a run cut off by a restart is never started
/// again; its outcome is unknown. How many there were.
pub(in crate::core) async fn recover(all: &Rows<'_>, now: i64) -> Result<u64, Error> {
    debug_assert!(all.owner().is_none());
    let n = all
        .execute(
            "UPDATE asks SET state = 'done', outcome = 'unknown', hold_until = $1 WHERE state = 'running'",
            &[&now],
        )
        .await?;
    all.execute(
        "UPDATE run_entries SET outcome = 'unknown' WHERE outcome = 'asked' \
         AND ask IN (SELECT id FROM asks WHERE state = 'done' AND outcome = 'unknown')",
        &[],
    )
    .await?;
    // A list cut off while it was being made: its rows not yet made are
    // never made now (specs/100).
    all.execute(
        "UPDATE list_rows SET state = 'failed', ended_at = $1 WHERE state = 'listed' \
         AND ask IN (SELECT id FROM asks WHERE state = 'done' AND outcome = 'unknown')",
        &[&now],
    )
    .await?;
    Ok(n)
}

/// A settled ask, as its notice says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::core) struct Settled {
    pub feature: String,
    pub action: String,
    /// done, denied or expired.
    pub state: String,
    /// What the stored call came to, once it ran.
    pub outcome: Option<String>,
}

/// An agent's settled asks nobody has heard of yet, now delivered as
/// notices, oldest first, erasing what is left of each call. Each is
/// delivered once, as an identical call's collection would be.
pub(in crate::core) async fn take_settled(
    rows: &Rows<'_>,
    agent: &str,
    now: i64,
) -> Result<Vec<Settled>, Error> {
    let found = rows
        .query(
            &format!(
                "UPDATE asks SET delivered_at = $2, {ERASE} WHERE agent = $1 AND delivered_at IS NULL \
                 AND state IN ('done', 'denied', 'expired') \
                 RETURNING seq, feature, action, state, outcome"
            ),
            &[&AgentRef(agent), &now],
        )
        .await?;
    let mut out: Vec<(i64, Settled)> = found
        .iter()
        .map(|r| {
            Ok((
                data::col(r, "seq")?,
                Settled {
                    feature: data::col(r, "feature")?,
                    action: data::col(r, "action")?,
                    state: data::col(r, "state")?,
                    outcome: data::col(r, "outcome")?,
                },
            ))
        })
        .collect::<Result<_, Error>>()?;
    out.sort_by_key(|(seq, _)| *seq);
    Ok(out.into_iter().map(|(_, v)| v).collect())
}
