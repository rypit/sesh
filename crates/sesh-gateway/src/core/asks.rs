//! The asks an agent's changes wait on (specs/037 contract §4 step 4, §7;
//! ADR 0007, ADR 0018, ADR 0043 d5, d19): the store, written once against
//! Postgres, under the owner policy.
//!
//! An ask stores the exact call (the agent, its run, the action and the
//! arguments) and only the hash of its secret. It moves only from
//! `pending` to `running` (the one yes that wins a compare-and-set),
//! `denied` or `expired`, and from `running` to `done`. A denied or
//! expired ask keeps nothing of its call; a done one keeps its outcome
//! until it is delivered, once, or its hold ends. The kernel is the only
//! caller: no feature reaches this module.

use super::data::{self, Error, FromRow, Row, Rows};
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
    pub secret_sha256: String,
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
}

const COLS: &str = "id, owner, agent, run, feature, action, identity, secret_sha256, created_at, \
     expires_at, state, reason, decided_at, args::text AS args, outcome, result::text AS result, \
     hold_until, delivered_at";

/// What an ask keeps of its call, cleared once it is no longer needed.
const ERASE: &str = "args = NULL, result = NULL";

fn json(r: &Row, name: &str) -> Result<Option<Value>, Error> {
    let t: Option<String> = data::col(r, name)?;
    Ok(t.and_then(|t| serde_json::from_str(&t).ok()))
}

impl FromRow for Ask {
    fn from_row(r: &Row) -> Result<Self, Error> {
        Ok(Ask {
            id: data::col(r, "id")?,
            owner: data::col(r, "owner")?,
            agent: data::col(r, "agent")?,
            run: data::col(r, "run")?,
            feature: data::col(r, "feature")?,
            action: data::col(r, "action")?,
            identity: data::col(r, "identity")?,
            secret_sha256: data::col(r, "secret_sha256")?,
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

/// 32 random bytes, URL-safe base64: an ask's secret.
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
        "INSERT INTO asks (id, owner, agent, run, feature, action, identity, secret_sha256, \
         created_at, expires_at, state, args) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'pending', $11::text::jsonb)",
        &[
            &a.id,
            &a.owner,
            &a.agent,
            &a.run,
            &a.feature,
            &a.action,
            &a.identity,
            &a.secret_sha256,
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
        &[&agent, &identity],
    )
    .await
}

/// The agent's asks pending and unexpired, and those made in the last hour.
pub(in crate::core) async fn counts(
    rows: &Rows<'_>,
    agent: &str,
    now: i64,
) -> Result<(i64, i64), Error> {
    let r = rows
        .query_one(
            "SELECT count(*) FILTER (WHERE state = 'pending' AND expires_at > $2) AS pending, \
                    count(*) FILTER (WHERE created_at > $3) AS hour \
             FROM asks WHERE agent = $1",
            &[&agent, &now, &(now - 3600)],
        )
        .await?;
    Ok((data::col(&r, "pending")?, data::col(&r, "hour")?))
}

/// The one yes: `pending → running`, as a compare-and-set. True only for
/// the decision that wins.
pub(in crate::core) async fn start(rows: &Rows<'_>, id: &str, now: i64) -> Result<bool, Error> {
    Ok(rows
        .execute(
            "UPDATE asks SET state = 'running', decided_at = $2 WHERE id = $1 AND state = 'pending'",
            &[&id, &now],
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
    Ok(rows
        .execute(
            &format!(
                "UPDATE asks SET state = $2, reason = COALESCE($3, reason), decided_at = $4, {ERASE} \
                 WHERE id = $1 AND state = 'pending'"
            ),
            &[&id, &to, &reason, &now],
        )
        .await?
        == 1)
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
    all.execute(
        "UPDATE asks SET state = 'done', outcome = 'unknown', hold_until = $1 WHERE state = 'running'",
        &[&now],
    )
    .await
}
