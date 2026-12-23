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
//!
//! An ask's state has this one module (ADR 0107 d1): [`State`] and
//! [`Ending`] are closed sets, and the words they are stored under
//! appear nowhere else. A reader asks [`Ask::stands`] where an ask
//! stands at a time (one still marked pending past its time is
//! expired), and [`Stands::shown`] and [`Stands::said`] for what its
//! card shows and its agent is told. Every move is a function here that
//! runs one compare-and-set and says whether it moved.

use super::data::{self, AgentRef, Error, FromRow, Row, Rows};
use serde_json::Value;

/// An ask's state, as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Pending,
    Running,
    Done,
    Denied,
    Expired,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Pending => "pending",
            State::Running => "running",
            State::Done => "done",
            State::Denied => "denied",
            State::Expired => "expired",
        }
    }

    fn parse(word: &str) -> Option<State> {
        [
            State::Pending,
            State::Running,
            State::Done,
            State::Denied,
            State::Expired,
        ]
        .into_iter()
        .find(|s| s.as_str() == word)
    }
}

/// How a stored call ended, once it ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    Done,
    /// A check refused it, or its handler did.
    Refused,
    Failed,
    /// It may have been made: it acted and couldn't be recorded, or a
    /// restart cut it off.
    Unknown,
    /// Answered, not done: the person is asked for something more first.
    Waiting,
}

impl Ending {
    pub fn as_str(self) -> &'static str {
        match self {
            Ending::Done => "done",
            Ending::Refused => "refused",
            Ending::Failed => "failed",
            Ending::Unknown => "unknown",
            Ending::Waiting => "waiting",
        }
    }

    fn parse(word: &str) -> Option<Ending> {
        [
            Ending::Done,
            Ending::Refused,
            Ending::Failed,
            Ending::Unknown,
            Ending::Waiting,
        ]
        .into_iter()
        .find(|e| e.as_str() == word)
    }
}

/// Where an ask stands at a time: what every reader acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stands {
    /// The person can still answer.
    Waiting,
    /// Its time ran out unanswered, whether or not it is marked so yet.
    Expired,
    /// The person said yes and its stored call is running.
    Running,
    /// The person said no, or what it was for was withdrawn.
    Denied,
    /// The person said yes and its stored call ended.
    Ended(Ending),
}

/// What an ask's card shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    Waiting,
    /// Approved; not, or not known to be, done.
    Approved,
    Done,
    Declined,
    Expired,
}

/// What a settled ask's agent is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    Done,
    Unknown,
    /// Approved, and the person is asked for something more first.
    Waiting,
    NotDone,
    Denied,
    Expired,
}

impl Stands {
    /// The one mapping to the card (FR-003).
    pub fn shown(self) -> Shown {
        match self {
            Stands::Waiting => Shown::Waiting,
            Stands::Running => Shown::Approved,
            Stands::Ended(Ending::Done) => Shown::Done,
            Stands::Ended(Ending::Refused | Ending::Failed | Ending::Unknown | Ending::Waiting) => {
                Shown::Approved
            }
            Stands::Denied => Shown::Declined,
            Stands::Expired => Shown::Expired,
        }
    }

    /// The one mapping to the agent's notice; none while nothing is
    /// settled.
    pub fn said(self) -> Option<Said> {
        match self {
            Stands::Waiting | Stands::Running => None,
            Stands::Ended(Ending::Done) => Some(Said::Done),
            Stands::Ended(Ending::Unknown) => Some(Said::Unknown),
            Stands::Ended(Ending::Waiting) => Some(Said::Waiting),
            Stands::Ended(Ending::Refused | Ending::Failed) => Some(Said::NotDone),
            Stands::Denied => Some(Said::Denied),
            Stands::Expired => Some(Said::Expired),
        }
    }

    /// The person answered it: a yes whose call runs or ran.
    pub fn answered_yes(self) -> bool {
        matches!(self, Stands::Running | Stands::Ended(_))
    }
}

/// Where a row with this state, outcome and expiry stands at `now`.
fn stands(state: State, outcome: Option<Ending>, expires_at: i64, now: i64) -> Stands {
    match state {
        State::Pending if expires_at > now => Stands::Waiting,
        State::Pending | State::Expired => Stands::Expired,
        State::Running => Stands::Running,
        State::Denied => Stands::Denied,
        // Done always has an outcome; one without says nothing was
        // established.
        State::Done => Stands::Ended(outcome.unwrap_or(Ending::Unknown)),
    }
}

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
    pub state: State,
    pub reason: Option<String>,
    pub decided_at: Option<i64>,
    pub args: Option<Value>,
    /// How its stored call ended, once it ran.
    pub outcome: Option<Ending>,
    pub result: Option<Value>,
    pub hold_until: Option<i64>,
    pub delivered_at: Option<i64>,
    /// What the person chose with their yes (`Prompt::choices`), for the
    /// stored call's handler: checked values, never the agent's.
    pub chosen: Option<Value>,
}

/// A new ask's own facts: everything else starts empty.
pub(in crate::core) struct New {
    pub id: String,
    pub owner: String,
    pub agent: String,
    pub run: i64,
    pub feature: String,
    pub action: String,
    pub identity: String,
    pub created_at: i64,
    pub expires_at: i64,
    pub args: Value,
}

impl Ask {
    /// A new ask, pending.
    pub(in crate::core) fn new(n: New) -> Ask {
        Ask {
            id: n.id,
            owner: n.owner,
            agent: n.agent,
            run: n.run,
            feature: n.feature,
            action: n.action,
            identity: n.identity,
            created_at: n.created_at,
            expires_at: n.expires_at,
            state: State::Pending,
            reason: None,
            decided_at: None,
            args: Some(n.args),
            outcome: None,
            result: None,
            hold_until: None,
            delivered_at: None,
            chosen: None,
        }
    }

    /// Where this ask stands at `now`.
    pub fn stands(&self, now: i64) -> Stands {
        stands(self.state, self.outcome, self.expires_at, now)
    }

    /// Whether its outcome can still be collected by an identical call:
    /// its call ended, nobody has heard, and its hold is not over.
    pub fn collectable(&self, now: i64) -> bool {
        self.state == State::Done
            && self.delivered_at.is_none()
            && self.hold_until.is_some_and(|h| h > now)
    }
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
            state: data::word(r, "state", State::parse)?,
            reason: data::col(r, "reason")?,
            decided_at: data::col(r, "decided_at")?,
            args: json(r, "args")?,
            outcome: data::word_opt(r, "outcome", Ending::parse)?,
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

/// `pending → denied`, erasing the call: the person's no, or what it was
/// for was withdrawn. Whether it moved.
pub(in crate::core) async fn deny(
    rows: &Rows<'_>,
    id: &str,
    reason: &str,
    now: i64,
) -> Result<bool, Error> {
    close(rows, id, State::Denied, Some(reason), now).await
}

/// `pending → expired`, erasing the call. Whether it moved: false for one
/// already marked, or answered meanwhile.
pub(in crate::core) async fn expire(rows: &Rows<'_>, id: &str, now: i64) -> Result<bool, Error> {
    close(rows, id, State::Expired, None, now).await
}

async fn close(
    rows: &Rows<'_>,
    id: &str,
    to: State,
    reason: Option<&str>,
    now: i64,
) -> Result<bool, Error> {
    let moved = rows
        .execute(
            &format!(
                "UPDATE asks SET state = $2, reason = COALESCE($3, reason), decided_at = $4, {ERASE} \
                 WHERE id = $1 AND state = 'pending'"
            ),
            &[&id, &to.as_str(), &reason, &now],
        )
        .await?
        == 1;
    if moved {
        rows.execute(
            "UPDATE run_entries SET outcome = $2 WHERE ask = $1 AND outcome = 'asked'",
            &[&id, &to.as_str()],
        )
        .await?;
        // A list's rows keep nothing of their calls either (specs/100).
        let rows_to = if to == State::Denied {
            super::lists::State::Declined
        } else {
            super::lists::State::Expired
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
    outcome: Ending,
    result: Option<&Value>,
    hold_until: i64,
) -> Result<bool, Error> {
    let result = result.map(Value::to_string);
    Ok(rows
        .execute(
            "UPDATE asks SET state = 'done', outcome = $2, result = $3::text::jsonb, hold_until = $4 \
             WHERE id = $1 AND state = 'running'",
            &[&id, &outcome.as_str(), &result, &hold_until],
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
    super::lists::expire_with_asks(all, now).await?;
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
    super::lists::fail_cut_off(all, now).await?;
    Ok(n)
}

/// A settled ask, as its notice says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::core) struct Settled {
    pub feature: String,
    pub action: String,
    /// What its agent is told.
    pub said: Said,
}

/// The asks of run `run` the person can still be shown: pending, whatever
/// the time (a cancel withdraws them all).
pub(in crate::core) async fn waiting_of_run(
    rows: &Rows<'_>,
    run: i64,
) -> Result<Vec<String>, Error> {
    rows.query(
        "SELECT id FROM asks WHERE run = $1 AND state = 'pending'",
        &[&run],
    )
    .await?
    .iter()
    .map(|r| data::col(r, "id"))
    .collect()
}

/// The pending asks of every run that `feature`'s source `source` of
/// kind `kind` started.
pub(in crate::core) async fn waiting_of_source(
    rows: &Rows<'_>,
    kind: &str,
    source: &str,
    feature: &str,
) -> Result<Vec<String>, Error> {
    rows.query(
        "SELECT a.id FROM asks a JOIN runs r ON r.id = a.run \
         WHERE r.source_kind = $1 AND r.source = $2 AND r.feature = $3 \
         AND a.state = 'pending'",
        &[&kind, &source, &feature],
    )
    .await?
    .iter()
    .map(|r| data::col(r, "id"))
    .collect()
}

/// Whether run `run` holds a pending ask for one of `tools`
/// (`<feature>_<action>`), whatever the time.
pub(in crate::core) async fn pending_in_run_for(
    rows: &Rows<'_>,
    run: i64,
    tools: &[String],
) -> Result<bool, Error> {
    Ok(rows
        .query_opt(
            "SELECT 1 FROM asks WHERE run = $1 AND state = 'pending' \
             AND feature || '_' || action = ANY($2)",
            &[&run, &tools],
        )
        .await?
        .is_some())
}

/// The owner's asks that still wait at `now`, oldest first.
pub(in crate::core) async fn waiting_now(rows: &Rows<'_>, now: i64) -> Result<Vec<String>, Error> {
    rows.query(
        "SELECT id FROM asks WHERE state = 'pending' AND expires_at > $1 ORDER BY seq",
        &[&now],
    )
    .await?
    .iter()
    .map(|r| data::col(r, "id"))
    .collect()
}

/// The ids of the asks marked expired, as a subquery: for what expires
/// with its ask (a list's rows).
pub(in crate::core) const EXPIRED_IDS: &str = "SELECT id FROM asks WHERE state = 'expired'";

/// The ids of the asks whose stored call a restart cut off, as a
/// subquery: for what was being made under them.
pub(in crate::core) const CUT_OFF_IDS: &str =
    "SELECT id FROM asks WHERE state = 'done' AND outcome = 'unknown'";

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
    let mut out: Vec<(i64, Settled)> = vec![];
    for r in &found {
        let state = data::word(r, "state", State::parse)?;
        let outcome = data::word_opt(r, "outcome", Ending::parse)?;
        // Settled already: its time no longer matters.
        let Some(said) = stands(state, outcome, 0, now).said() else {
            continue;
        };
        out.push((
            data::col(r, "seq")?,
            Settled {
                feature: data::col(r, "feature")?,
                action: data::col(r, "action")?,
                said,
            },
        ));
    }
    out.sort_by_key(|(seq, _)| *seq);
    Ok(out.into_iter().map(|(_, v)| v).collect())
}

#[cfg(test)]
mod tests;
