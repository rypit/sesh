//! The audit log (specs/037 contract §4 steps 5 and 8; ADR 0016, ADR 0020,
//! ADR 0026): the only code that writes it.
//!
//! - The kernel writes every row, for every actor; a handler can't write
//!   one, skip one, or run without one. A change has an intent row
//!   (`attempted`) before it acts and an outcome row after, with one call
//!   id; a read is one row. A refusal is one row with a fixed reason.
//! - Rows are written on the audit's own connections, never in an
//!   action's transaction: an intent outlives an action rolled back.
//! - A row holds a summary of the arguments ([`summarize`]), never their
//!   content: a string is its length unless its field is on [`VERBATIM`],
//!   a URL is its host, a place's coordinates are hidden, and a name
//!   (a contact's, a file's, a list's) is a short hash of it, enough to
//!   tell two rows of the same name apart and no more (threat model
//!   F32). A new field is private until someone adds it to the list.
//! - The gateway's role may insert rows and run `audit_prune` (rows older
//!   than at least 30 days); it can't read, change or delete one.
//! - The core's own steps outside the kernel's action path write their
//!   rows through two calls (ADR 0107 d4). [`Audit::step`] is for a step
//!   that changes something: its attempt, then the step, then its
//!   outcome; without the attempt the step never runs. [`Audit::note`]
//!   is for a row nothing waits on: a refusal, a count, a record of what
//!   already happened. No write's failure is discarded: a row that can't
//!   be written is logged, without content, and counted
//!   ([`Audit::lost`]).

use super::data::{AgentRef, Error, Pool};
use serde_json::{Map, Value, json};

/// What a row says happened. Their words are a kept interface: the
/// eval and the operator's tools read them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// A read answered, or a change done.
    Allowed,
    /// A change about to act.
    Attempted,
    /// A change that acted and failed, or whose handler refused.
    Failed,
    /// Refused before anything acted.
    Refused,
    /// An agent's change is waiting for its owner.
    Asked,
    /// The person said yes to an ask.
    Approved,
    /// The person said no to an ask.
    Denied,
    /// An ask's outcome handed to the agent; nothing ran again.
    Delivered,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Allowed => "allowed",
            Outcome::Attempted => "attempted",
            Outcome::Failed => "failed",
            Outcome::Refused => "refused",
            Outcome::Asked => "asked",
            Outcome::Approved => "approved",
            Outcome::Denied => "denied",
            Outcome::Delivered => "delivered",
        }
    }
}

/// Who a row is about. The agent is always named by its id, never its
/// display name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    Agent(String),
    Person,
    Operator,
    Core,
}

impl Who {
    fn kind(&self) -> &'static str {
        match self {
            Who::Agent(_) => "agent",
            Who::Person => "person",
            Who::Operator => "operator",
            Who::Core => "core",
        }
    }
}

/// One row.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub who: Who,
    /// The agent the row concerns when it isn't the actor (an ask's).
    pub agent: Option<String>,
    pub owner: Option<String>,
    pub run: Option<i64>,
    pub feature: Option<String>,
    pub action: Option<String>,
    /// Already summarized: build it with [`summarize`].
    pub args: Value,
    pub outcome: Outcome,
    /// Fixed words, cut to [`MAX_REASON`].
    pub reason: Option<String>,
    pub call: Option<String>,
}

impl Entry {
    pub fn new(who: Who, outcome: Outcome) -> Entry {
        Entry {
            agent: match &who {
                Who::Agent(a) => Some(a.clone()),
                _ => None,
            },
            who,
            owner: None,
            run: None,
            feature: None,
            action: None,
            args: json!({}),
            outcome,
            reason: None,
            call: None,
        }
    }
}

/// The audit log was not written: whatever was to follow must not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unavailable;

/// The audit log's writer, with connections of its own.
#[derive(Clone)]
pub struct Audit {
    pool: Pool,
    /// The operator's refusal alert, which counts as rows are written.
    alerts: Option<std::sync::Arc<super::alerts::Alerts>>,
    /// Rows that could not be written and that nothing waited on, since
    /// the gateway started.
    lost: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

const INSERT: &str = "INSERT INTO audit (actor, agent, owner, run, feature, action, args_summary, outcome, reason, call_id) \
     VALUES ($1, $2, $3, $4, $5, $6, $7::text::jsonb, $8, $9, $10)";

impl Audit {
    /// A writer on `pool`, which no action's transaction uses.
    pub fn new(pool: Pool) -> Audit {
        Audit {
            pool,
            alerts: None,
            lost: std::sync::Arc::default(),
        }
    }

    /// This writer, counting each refusal of a real agent toward the
    /// operator's alert (`core/alerts.rs`).
    pub fn with_alerts(mut self, a: std::sync::Arc<super::alerts::Alerts>) -> Audit {
        self.alerts = Some(a);
        self
    }

    /// Writes one row; a closed connection is tried once more.
    pub async fn write(&self, e: &Entry) -> Result<(), Unavailable> {
        let summary = e.args.to_string();
        let reason = e.reason.as_deref().map(reason);
        for attempt in 0..2 {
            let r = async {
                let mut c = self.pool.conn().await?;
                c.execute_core(
                    INSERT,
                    &[
                        &e.who.kind(),
                        &e.agent.as_deref().map(AgentRef),
                        &e.owner,
                        &e.run,
                        &e.feature,
                        &e.action,
                        &summary,
                        &e.outcome.as_str(),
                        &reason,
                        &e.call,
                    ],
                )
                .await
            }
            .await;
            match r {
                Ok(_) => {
                    if let (Some(a), Outcome::Refused, Who::Agent(name)) =
                        (&self.alerts, e.outcome, &e.who)
                    {
                        a.refused(name);
                    }
                    return Ok(());
                }
                Err(err) if attempt == 0 && err.kind() == super::data::ErrorKind::Connect => {
                    continue;
                }
                Err(_) => return Err(Unavailable),
            }
        }
        Err(Unavailable)
    }

    /// A step of the core's own that changes something: `entry` is
    /// written as attempted, then `step` runs, then its outcome is
    /// written, as `ended` says it (the outcome, and a reason if it is
    /// not the attempt's). If the attempt can't be written `step` never
    /// runs and the caller must say the audit log is unavailable. If the
    /// outcome can't be, the step's result stands: the log keeps an
    /// attempt with no outcome, and the row is lost ([`Audit::lost`]).
    pub async fn step<T, E>(
        &self,
        mut entry: Entry,
        step: impl Future<Output = Result<T, E>>,
        ended: impl FnOnce(&Result<T, E>) -> (Outcome, Option<String>),
    ) -> Result<Result<T, E>, Unavailable> {
        entry.outcome = Outcome::Attempted;
        self.write(&entry).await?;
        let result = step.await;
        let (outcome, reason) = ended(&result);
        entry.outcome = outcome;
        if reason.is_some() {
            entry.reason = reason;
        }
        self.note(&entry).await;
        Ok(result)
    }

    /// A row nothing waits on: a refusal, a count, a record of what
    /// already happened. It never stops the work; one that can't be
    /// written is lost, and said so.
    pub async fn note(&self, e: &Entry) {
        if self.write(e).await.is_err() {
            self.lost.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            // Who, what and how it ended: never an owner, an agent, the
            // arguments or a reason.
            tracing::warn!(
                actor = e.who.kind(),
                feature = e.feature.as_deref().unwrap_or(""),
                action = e.action.as_deref().unwrap_or(""),
                outcome = e.outcome.as_str(),
                "an audit row was lost: the audit log could not be written"
            );
        }
    }

    /// How many rows were lost since the gateway started.
    pub fn lost(&self) -> u64 {
        self.lost.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Deletes rows older than `keep_days` through `audit_prune()`, batch
    /// by batch, until none are left; the total. The function refuses
    /// under 30 days.
    pub async fn prune(&self, keep_days: i32) -> Result<i64, Error> {
        let mut total = 0;
        loop {
            let mut c = self.pool.conn().await?;
            let n: i64 = c
                .query_one_core("SELECT audit_prune($1) AS n", &[&keep_days])
                .await?
                .get("n");
            if n <= 0 {
                return Ok(total);
            }
            total += n;
            tokio::task::yield_now().await;
        }
    }
}

// ---------------------------------------------------------------------------
// The summary of the arguments

const MAX_STRING: usize = 40;
const MAX_DEPTH: usize = 3;
const MAX_ITEMS: usize = 5;
/// The cap on a row's reason.
pub const MAX_REASON: usize = 120;

/// Fields whose strings are ids, choices, site names or dates, never a
/// person's content: kept as they are (cut to 40 characters). Every other
/// string is kept as its length, so a new field is private until it is
/// added here. No declaration can add to it.
pub const VERBATIM: &[&str] = &["id", "ref", "kind", "site", "since", "start", "end"];

/// Fields whose strings may name a person or a thing of theirs: kept as
/// `#` and the first 12 hexadecimal characters of their SHA-256.
const HASHED: &[&str] = &["name"];

/// Number fields that locate a person or a place.
const HIDDEN_NUMBERS: &[&str] = &["latitude", "longitude"];

/// The arguments as the audit log keeps them.
pub fn summarize(args: &Value) -> Value {
    summary("", args, 0)
}

/// A reason as the audit log keeps it: cut, since even fixed words can
/// be long.
pub fn reason(text: &str) -> String {
    sesh_core::util::truncate(text, MAX_REASON, "…")
}

fn summary(field: &str, v: &Value, depth: usize) -> Value {
    if depth >= MAX_DEPTH {
        return json!("…");
    }
    match v {
        Value::String(s) if field == "url" => json!(host(s)),
        Value::String(s) if HASHED.contains(&field) => {
            let h = super::asks::sha256_hex(s);
            json!(format!("#{}", &h[..12]))
        }
        Value::String(s) if VERBATIM.contains(&field) => {
            let cut: String = s.chars().take(MAX_STRING).collect();
            if cut.len() < s.len() {
                Value::String(format!("{cut}… ({} chars)", s.chars().count()))
            } else {
                Value::String(cut)
            }
        }
        Value::String(s) => json!(format!("({} chars)", s.chars().count())),
        Value::Number(_) if HIDDEN_NUMBERS.contains(&field) => json!("(hidden)"),
        Value::Array(items) => {
            let mut out: Vec<Value> = items
                .iter()
                .take(MAX_ITEMS)
                .map(|x| summary(field, x, depth + 1))
                .collect();
            if items.len() > MAX_ITEMS {
                out.push(json!(format!("… {} more", items.len() - MAX_ITEMS)));
            }
            Value::Array(out)
        }
        Value::Object(o) => {
            let mut out = Map::new();
            for (k, x) in o {
                // A key is the caller's too: one that isn't a plain name
                // is kept as its length.
                let key = if k.len() <= MAX_STRING
                    && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    k.clone()
                } else {
                    format!("({} chars)", k.chars().count())
                };
                out.insert(key, summary(k, x, depth + 1));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// A URL's host and length, or its length if it doesn't parse.
fn host(s: &str) -> String {
    match url::Url::parse(s) {
        Ok(u) => match u.host_str() {
            Some(h) => format!("{h} ({} chars)", s.chars().count()),
            None => format!("{} ({} chars)", u.scheme(), s.chars().count()),
        },
        Err(_) => format!("({} chars)", s.chars().count()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_is_kept_as_its_length() {
        let s = summarize(&json!({
            "query": "dentist bill",
            "fact": "Ana's dentist is Dr Okafor",
            "text": "hunter2-typed-in-a-form",
            "title": "Insurance policy 77-4410",
            "tags": ["health"],
        }));
        assert_eq!(s["query"], "(12 chars)");
        assert_eq!(s["fact"], "(26 chars)");
        assert_eq!(s["text"], "(23 chars)");
        assert_eq!(s["title"], "(24 chars)");
        assert_eq!(s["tags"], json!(["(6 chars)"]));
        let all = s.to_string();
        for secret in ["dentist", "Okafor", "hunter2", "77-4410", "health"] {
            assert!(
                !all.contains(secret),
                "{secret} reached the audit log: {all}"
            );
        }
    }

    #[test]
    fn a_field_nobody_listed_is_private() {
        // A field added later, with a name nobody has seen: its length only.
        let s = summarize(
            &json!({"brand_new_field": "Ana's diagnosis", "nested": {"also_new": "x y z"}}),
        );
        assert_eq!(s["brand_new_field"], "(15 chars)");
        assert_eq!(s["nested"]["also_new"], "(5 chars)");
        // A key that isn't a plain name is the caller's text too.
        let s = summarize(&json!({"Ana's secret key": 1}));
        assert!(!s.to_string().contains("secret"), "{s}");
    }

    #[test]
    fn ids_choices_sites_and_numbers_stay_and_a_name_is_hashed() {
        let s = summarize(&json!({
            "id": "m-ana-1", "ref": "r-123", "kind": "button", "site": "bank.example",
            "name": "ferry", "since": "2026-11-01", "limit": 5, "flag": true,
        }));
        assert_eq!(s["id"], "m-ana-1");
        assert_eq!(s["ref"], "r-123");
        assert_eq!(s["kind"], "button");
        assert_eq!(s["site"], "bank.example");
        assert_eq!(s["since"], "2026-11-01");
        // A name is a short hash: the same name, the same hash.
        let n = s["name"].as_str().unwrap();
        assert!(
            n.starts_with('#') && n.len() == 13 && !n.contains("ferry"),
            "{n}"
        );
        assert_eq!(summarize(&json!({"name": "ferry"}))["name"], n);
        assert_ne!(summarize(&json!({"name": "ferries"}))["name"], n);
        assert_eq!(
            (s["limit"].as_u64(), s["flag"].as_bool()),
            (Some(5), Some(true))
        );
    }

    #[test]
    fn a_url_is_its_host_and_a_place_is_hidden() {
        let s = summarize(&json!({
            "url": "https://bank.example/statements?account=12345678",
            "latitude": 59.91, "longitude": 10.75,
        }));
        assert_eq!(s["url"], "bank.example (48 chars)");
        assert!(!s.to_string().contains("12345678"));
        assert_eq!(s["latitude"], "(hidden)");
        assert_eq!(s["longitude"], "(hidden)");
        assert_eq!(summarize(&json!({"url": "not a url"}))["url"], "(9 chars)");
    }

    #[test]
    fn long_ids_lists_and_depth_are_cut() {
        let s = summarize(&json!({"id": "x".repeat(100), "list": [1, 2, 3, 4, 5, 6, 7]}));
        assert!(s["id"].as_str().unwrap().ends_with("(100 chars)"));
        assert_eq!(s["list"].as_array().unwrap().len(), 6);
        let s = summarize(&json!({"a": {"b": {"c": {"d": 1}}}}));
        assert_eq!(s["a"]["b"]["c"], "…");
    }

    use crate::core::testing::probe::PROBE;
    use crate::core::testing::world::{World, world};
    use std::sync::atomic::{AtomicBool, Ordering};

    static REG: &[&crate::core::declare::Feature] = &[&PROBE];

    fn a_step() -> Entry {
        let mut e = Entry::new(Who::Core, Outcome::Attempted);
        e.feature = Some("core".into());
        e.action = Some("a_step".into());
        e.reason = Some("try it".into());
        e
    }

    /// The step's rows: (outcome, reason), in order.
    async fn told(w: &World) -> Vec<(String, String)> {
        w.db.audit_rows()
            .await
            .iter()
            .filter(|r| r["action"] == "a_step")
            .map(|r| {
                (
                    r["outcome"].as_str().unwrap_or("").to_string(),
                    r["reason"].as_str().unwrap_or("").to_string(),
                )
            })
            .collect()
    }

    fn pair(a: &str, b: &str) -> (String, String) {
        (a.into(), b.into())
    }

    async fn audit_down(w: &World) {
        w.db.admin(&format!(
            "REVOKE INSERT ON audit FROM {}",
            crate::core::testing::ROLE
        ))
        .await;
    }

    #[tokio::test]
    async fn a_step_is_audited_before_it_runs_and_after_as_it_ended() {
        // specs/112 FR-016 (ADR 0107 d4)
        let w = world(REG, |_| {}).await;
        let audit = &w.kernel.audit;
        let r: Result<Result<u8, ()>, Unavailable> = audit
            .step(
                a_step(),
                async {
                    // Its attempt is in the log before it runs.
                    assert_eq!(told(&w).await, [pair("attempted", "try it")]);
                    Ok(7)
                },
                |r| {
                    assert_eq!(r, &Ok(7));
                    (Outcome::Allowed, Some("did it".into()))
                },
            )
            .await;
        assert_eq!(r.ok(), Some(Ok(7)));
        // A step that fails, with no reason of its own: the attempt's.
        let r: Result<Result<u8, ()>, Unavailable> = audit
            .step(a_step(), async { Err(()) }, |_| (Outcome::Failed, None))
            .await;
        assert_eq!(r.ok(), Some(Err(())));
        assert_eq!(
            told(&w).await,
            [
                pair("attempted", "try it"),
                pair("allowed", "did it"),
                pair("attempted", "try it"),
                pair("failed", "try it"),
            ]
        );
        assert_eq!(audit.lost(), 0);
    }

    #[tokio::test]
    async fn a_step_never_runs_without_its_attempt_row() {
        // specs/112 FR-016, FR-019
        let w = world(REG, |_| {}).await;
        audit_down(&w).await;
        let ran = AtomicBool::new(false);
        let r: Result<Result<(), ()>, Unavailable> = w
            .kernel
            .audit
            .step(
                a_step(),
                async {
                    ran.store(true, Ordering::SeqCst);
                    Ok(())
                },
                |_| (Outcome::Allowed, None),
            )
            .await;
        assert!(r.is_err(), "the caller is told the log is unavailable");
        assert!(!ran.load(Ordering::SeqCst), "the step was never polled");
        assert_eq!(
            w.kernel.audit.lost(),
            0,
            "nothing was done to lose a row of"
        );
    }

    #[tokio::test]
    async fn a_step_whose_outcome_row_is_lost_keeps_its_result_and_the_loss_is_counted() {
        // specs/112 FR-017, FR-018
        let w = world(REG, |_| {}).await;
        let audit = &w.kernel.audit;
        let r: Result<Result<u8, ()>, Unavailable> = audit
            .step(
                a_step(),
                async {
                    // The log goes down while the step runs.
                    audit_down(&w).await;
                    Ok(7)
                },
                |_| (Outcome::Allowed, Some("did it".into())),
            )
            .await;
        assert_eq!(r.ok(), Some(Ok(7)), "what was done is not unsaid");
        assert_eq!(told(&w).await, [pair("attempted", "try it")]);
        assert_eq!(audit.lost(), 1);
        // A row nothing waits on never stops the work.
        let mut e = a_step();
        e.outcome = Outcome::Refused;
        audit.note(&e).await;
        assert_eq!(audit.lost(), 2);
        assert_eq!(told(&w).await.len(), 1);
    }

    #[test]
    fn a_reason_is_cut_to_120_characters() {
        assert_eq!(reason("short"), "short");
        assert!(reason(&"x".repeat(500)).chars().count() <= MAX_REASON + 1);
    }
}
