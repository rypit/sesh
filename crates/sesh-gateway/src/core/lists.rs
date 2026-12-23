//! A job's list (specs/100, ADR 0098): the changes a job's `do` step
//! listed instead of making them, one row a change, under the owner
//! policy. The kernel is the only caller: no feature reaches this module.
//!
//! A row is listed by the gate in a job's run (`InStep::Listed`), and
//! closed into one ask when that run ends, with what its change was
//! about then (its "before", from the action's `Prompt::about`). On the
//! person's yes the kernel makes each ticked row and keeps where each
//! stands: made, skipped (its "before" changed), failed, refused or
//! unticked. A list declined or expired keeps nothing of its calls.
//! Rows are deleted 30 days after their list ended (`sweep`).
//!
//! A row's state has this one module (ADR 0107 d1): [`State`] is a
//! closed set, its words appear nowhere else, and every move from
//! `listed` is a function here.

use super::data::{self, Error, FromRow, Row, Rows};
use serde_json::Value;

/// Where a row stands, as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Listed, and not made yet.
    Listed,
    Made,
    /// Not made: what it changes was no longer what the person saw.
    Skipped,
    /// Not made: a check refused it, its handler failed, or a restart
    /// cut its list off.
    Failed,
    /// Kept by the table; nothing writes it (a row not run is `Failed`).
    Refused,
    /// The person left it unticked.
    Unticked,
    /// The person declined its list.
    Declined,
    /// Its list expired unanswered.
    Expired,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Listed => "listed",
            State::Made => "made",
            State::Skipped => "skipped",
            State::Failed => "failed",
            State::Refused => "refused",
            State::Unticked => "unticked",
            State::Declined => "declined",
            State::Expired => "expired",
        }
    }

    fn parse(word: &str) -> Option<State> {
        [
            State::Listed,
            State::Made,
            State::Skipped,
            State::Failed,
            State::Refused,
            State::Unticked,
            State::Declined,
            State::Expired,
        ]
        .into_iter()
        .find(|s| s.as_str() == word)
    }
}

/// How long a list's rows are kept once it ended.
pub const KEEP_SECS: i64 = 30 * 86_400;

/// The line a listed call is answered with: the gateway's own.
pub const LISTED: &str = "Listed, not made. When this sitting ends the person sees every listed change on one card, and only those they approve are made. Don't make the call again.";

/// What marks an ask as a list's: its identity.
const MARK: &str = "list:";

/// A list's ask's identity.
pub fn identity(ask: &str) -> String {
    format!("{MARK}{ask}")
}

/// Whether an ask is a list's.
pub fn is_list(identity: &str) -> bool {
    identity.starts_with(MARK)
}

/// One row, as stored.
#[derive(Debug, Clone)]
pub struct ListRow {
    pub id: i64,
    pub run: i64,
    pub place: i32,
    pub feature: String,
    pub action: String,
    pub args: Option<Value>,
    pub before: Option<Value>,
    pub state: State,
}

fn json(r: &Row, name: &str) -> Result<Option<Value>, Error> {
    let t: Option<String> = data::col(r, name)?;
    Ok(t.and_then(|t| serde_json::from_str(&t).ok()))
}

impl FromRow for ListRow {
    fn from_row(r: &Row) -> Result<Self, Error> {
        Ok(ListRow {
            id: data::col(r, "id")?,
            run: data::col(r, "run")?,
            place: data::col(r, "place")?,
            feature: data::col(r, "feature")?,
            action: data::col(r, "action")?,
            args: json(r, "args")?,
            before: json(r, "before")?,
            state: data::word(r, "state", State::parse)?,
        })
    }
}

const COLS: &str =
    "id, run, place, feature, action, args::text AS args, before::text AS before, state";

/// How many rows run `run` has listed, and the place of the one with
/// this digest, if it has one.
pub(in crate::core) async fn count(
    rows: &Rows<'_>,
    run: i64,
    digest: &str,
) -> Result<(i64, Option<i32>), Error> {
    let r = rows
        .query_one(
            "SELECT count(*) AS n, max(place) FILTER (WHERE digest = $2) AS same \
             FROM list_rows WHERE run = $1",
            &[&run, &digest],
        )
        .await?;
    Ok((data::col(&r, "n")?, data::col(&r, "same")?))
}

/// A new row.
pub(in crate::core) struct NewRow<'a> {
    pub owner: &'a str,
    pub run: i64,
    pub job: &'a str,
    pub feature: &'a str,
    pub action: &'a str,
    pub args: &'a Value,
    pub digest: &'a str,
    pub at: i64,
}

/// Lists a row after the run's others; the same digest twice in one run
/// is one row. How many rows the run has after it.
pub(in crate::core) async fn insert(rows: &Rows<'_>, n: &NewRow<'_>) -> Result<i64, Error> {
    rows.execute(
        "SELECT pg_advisory_xact_lock(hashtext('list:' || $1::text)::bigint)",
        &[&n.run.to_string()],
    )
    .await?;
    let args = n.args.to_string();
    rows.execute(
        "INSERT INTO list_rows (owner, run, job, place, feature, action, args, digest, state, at) \
         SELECT $1, $2, $3, coalesce(max(place), 0) + 1, $4, $5, $6::text::jsonb, $7, 'listed', $8 \
         FROM list_rows WHERE run = $2 \
         ON CONFLICT (run, digest) DO NOTHING",
        &[
            &n.owner, &n.run, &n.job, &n.feature, &n.action, &args, &n.digest, &n.at,
        ],
    )
    .await?;
    let r = rows
        .query_one(
            "SELECT count(*) AS n FROM list_rows WHERE run = $1",
            &[&n.run],
        )
        .await?;
    data::col(&r, "n")
}

/// The rows run `run` listed that no ask holds yet, in order.
pub(in crate::core) async fn open(rows: &Rows<'_>, run: i64) -> Result<Vec<ListRow>, Error> {
    rows.all(
        &format!("SELECT {COLS} FROM list_rows WHERE run = $1 AND ask IS NULL ORDER BY place"),
        &[&run],
    )
    .await
}

/// A list's rows, in order.
pub(in crate::core) async fn of_ask(rows: &Rows<'_>, ask: &str) -> Result<Vec<ListRow>, Error> {
    rows.all(
        &format!("SELECT {COLS} FROM list_rows WHERE ask = $1 ORDER BY place"),
        &[&ask],
    )
    .await
}

/// Puts row `id` under ask `ask`, with what it was about then.
pub(in crate::core) async fn close(
    rows: &Rows<'_>,
    id: i64,
    ask: &str,
    before: Option<&Value>,
) -> Result<(), Error> {
    let before = before.map(Value::to_string);
    rows.execute(
        "UPDATE list_rows SET ask = $2, before = $3::text::jsonb WHERE id = $1",
        &[&id, &ask, &before],
    )
    .await?;
    Ok(())
}

/// Where row `id` ended: `listed` to `state`. Whether it moved.
pub(in crate::core) async fn end(
    rows: &Rows<'_>,
    id: i64,
    state: State,
    now: i64,
) -> Result<bool, Error> {
    Ok(rows
        .execute(
            "UPDATE list_rows SET state = $2, ended_at = $3 WHERE id = $1 AND state = 'listed'",
            &[&id, &state.as_str(), &now],
        )
        .await?
        == 1)
}

/// A list declined or expired: its rows still listed keep nothing of
/// their calls.
pub(in crate::core) async fn close_all(
    rows: &Rows<'_>,
    ask: &str,
    state: State,
    now: i64,
) -> Result<(), Error> {
    rows.execute(
        "UPDATE list_rows SET state = $2, args = NULL, ended_at = $3 \
         WHERE ask = $1 AND state = 'listed'",
        &[&ask, &state.as_str(), &now],
    )
    .await?;
    Ok(())
}

/// Housekeeping, across owners: the rows still listed of every list
/// whose ask has expired expire with it.
pub(in crate::core) async fn expire_with_asks(all: &Rows<'_>, now: i64) -> Result<(), Error> {
    all.execute(
        &format!(
            "UPDATE list_rows SET state = 'expired', args = NULL, ended_at = $1 \
             WHERE state = 'listed' AND ask IN ({})",
            super::asks::EXPIRED_IDS
        ),
        &[&now],
    )
    .await?;
    Ok(())
}

/// At start, across owners: a list cut off while it was being made: its
/// rows not yet made are never made now (specs/100).
pub(in crate::core) async fn fail_cut_off(all: &Rows<'_>, now: i64) -> Result<(), Error> {
    all.execute(
        &format!(
            "UPDATE list_rows SET state = 'failed', ended_at = $1 WHERE state = 'listed' \
             AND ask IN ({})",
            super::asks::CUT_OFF_IDS
        ),
        &[&now],
    )
    .await?;
    Ok(())
}

/// Whether job `job` made a change with this digest from one of its
/// lists (the guard against a change made twice, specs/093 FR-038).
pub(in crate::core) async fn made(rows: &Rows<'_>, job: &str, digest: &str) -> Result<bool, Error> {
    Ok(rows
        .query_opt(
            "SELECT 1 FROM list_rows WHERE job = $1 AND digest = $2 AND state = 'made' LIMIT 1",
            &[&job, &digest],
        )
        .await?
        .is_some())
}

/// Deletes the rows of lists that ended before `before`, and rows never
/// put to the person whose run ended before then.
pub(in crate::core) async fn sweep(rows: &Rows<'_>, before: i64) -> Result<u64, Error> {
    rows.execute(
        "DELETE FROM list_rows WHERE (ended_at IS NOT NULL AND ended_at < $1) \
            OR (ask IS NULL AND at < $1)",
        &[&before],
    )
    .await
}
