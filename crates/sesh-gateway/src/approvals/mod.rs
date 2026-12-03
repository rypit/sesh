//! Approvals (specs/004 and specs/012, ADRs 0007 and 0018). A gated call
//! becomes a request that stores the exact call and what the person is
//! shown. Approving it runs the stored call once, in the gateway; an
//! identical call from the agent then collects the outcome, once, and the
//! request is closed. The gateway writes every label the person reads.
//! The approval secret reaches only the notification; only its hash is
//! stored. Credential forms (one-time links) share the same store.

pub mod cards;
pub mod fields;
pub mod render;
pub mod wait;

use crate::notify::{Note, Notifier};
use anyhow::Result;
use serde_json::Value;
use sesh_core::util::Locked;
use std::sync::Mutex;

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn sha256_hex(s: &str) -> String {
    sesh_core::util::sha256_hex(s.as_bytes())
}

/// 32 random bytes, URL-safe base64: an approval or form secret.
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

/// data-model.md `Approval request.fingerprint`.
pub fn fingerprint(agent: &str, connector: &str, method: &str, args: &Value) -> String {
    sha256_hex(&format!(
        "{agent}\0{connector}\0{method}\0{}",
        canonical(args)
    ))
}

/// The page's one-line heading for a request (FR-003): written by the
/// gateway from the method's own description, never from the agent's
/// values, which are shown field by field (`fields`, `render`).
pub fn shown_text(agent: &str, connector: &str, method: &str, description: &str) -> String {
    format!("Agent {agent} wants to run {connector}.{method}: {description}")
}

/// The display name of agent `id`, if it is still in the agents file
/// (specs/024 FR-003). Only for showing the person who asks, on an
/// approval's page, card and notification: nothing looks an agent up by
/// it, and the stored request and the audit name the id.
pub fn display_name(agents: &crate::Agents, id: &str) -> Option<String> {
    agents.get(id).map(|a| a.shown().to_string())
}

/// The agent as an approval names it to the person: its display name,
/// then its id in brackets; the id alone once the agent is gone. Text,
/// for the caller to escape.
pub fn asker(shown: Option<&str>, id: &str) -> String {
    match shown {
        Some(name) => format!("{name} ({id})"),
        None => id.to_string(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub id: String,
    pub agent: String,
    pub connector: String,
    pub method: String,
    pub fingerprint: String,
    pub shown_text: String,
    pub secret_sha256: String,
    pub created_at: u64,
    pub expires_at: u64,
    /// pending, approved, denied, expired or used.
    pub state: String,
    pub reason: Option<String>,
    pub decided_at: Option<u64>,
    pub used_at: Option<u64>,
    /// specs/012 data-model.md: the execution that asked, the stored call
    /// and what the person was shown; erased once no longer needed.
    pub execution: Option<String>,
    pub args: Option<Value>,
    pub fields: Option<Value>,
    pub target: Option<Value>,
    /// The choices only the person makes on this request (specs/022 R10),
    /// as `fields::choices_to_json` stores them.
    pub choices: Option<Value>,
    /// The run on approval and its outcome, delivered to the agent once.
    pub ran_at: Option<u64>,
    pub outcome: Option<String>,
    pub outcome_text: Option<String>,
    pub result: Option<Value>,
    pub hold_until: Option<u64>,
    pub delivered_at: Option<u64>,
}

impl Request {
    /// A request as the gate makes it: pending, with nothing run yet.
    pub fn pending(id: String, agent: &str, connector: &str, method: &str, at: u64) -> Self {
        Request {
            id,
            agent: agent.into(),
            connector: connector.into(),
            method: method.into(),
            fingerprint: String::new(),
            shown_text: String::new(),
            secret_sha256: String::new(),
            created_at: at,
            expires_at: at,
            state: "pending".into(),
            reason: None,
            decided_at: None,
            used_at: None,
            execution: None,
            args: None,
            fields: None,
            target: None,
            choices: None,
            ran_at: None,
            outcome: None,
            outcome_text: None,
            result: None,
            hold_until: None,
            delivered_at: None,
        }
    }

    /// Clears what the request stores of the call (FR-002).
    fn erase(&mut self) {
        self.args = None;
        self.fields = None;
        self.target = None;
        self.result = None;
        self.choices = None;
    }
}

/// A run's outcome (data-model.md `Approval request.outcome`).
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// `done`, `refused`, `failed` or `unknown`.
    pub kind: &'static str,
    pub text: String,
    pub result: Option<Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub id: String,
    pub connector: String,
    pub name: String,
    pub secret_sha256: String,
    pub created_at: u64,
    pub expires_at: u64,
    pub used_at: Option<u64>,
}

/// The allowed state moves (data-model.md `Approval request.state`).
pub fn can_move(from: &str, to: &str) -> bool {
    matches!(
        (from, to),
        ("pending", "running" | "approved" | "denied" | "expired")
            | ("approved", "used" | "expired")
            | ("running", "done")
    )
}

pub enum Store {
    Postgres {
        db: crate::db::Db,
    },
    Memory {
        requests: Mutex<Vec<Request>>,
        forms: Mutex<Vec<Form>>,
        broken: bool,
    },
}

const REQ_COLS: &str = "id, agent, connector, method, fingerprint, shown_text, secret_sha256, created_at, expires_at, state, reason, decided_at, used_at, \
execution, args::text, fields::text, target::text, ran_at, outcome, outcome_text, result::text, hold_until, delivered_at, choices::text";

/// The columns erased once a request no longer needs its call (FR-002).
const ERASE: &str = "args = NULL, fields = NULL, target = NULL, result = NULL, choices = NULL";

fn to_json(v: &Option<Value>) -> Option<String> {
    v.as_ref().map(Value::to_string)
}

fn row_req(r: &tokio_postgres::Row) -> Request {
    let u = |i: usize| r.get::<_, i64>(i) as u64;
    let o = |i: usize| r.get::<_, Option<i64>>(i).map(|v| v as u64);
    let j = |i: usize| {
        r.get::<_, Option<String>>(i)
            .and_then(|t| serde_json::from_str(&t).ok())
    };
    Request {
        id: r.get(0),
        agent: r.get(1),
        connector: r.get(2),
        method: r.get(3),
        fingerprint: r.get(4),
        shown_text: r.get(5),
        secret_sha256: r.get(6),
        created_at: u(7),
        expires_at: u(8),
        state: r.get(9),
        reason: r.get(10),
        decided_at: o(11),
        used_at: o(12),
        execution: r.get(13),
        args: j(14),
        fields: j(15),
        target: j(16),
        ran_at: o(17),
        outcome: r.get(18),
        outcome_text: r.get(19),
        result: j(20),
        hold_until: o(21),
        delivered_at: o(22),
        choices: j(23),
    }
}

fn row_form(r: &tokio_postgres::Row) -> Form {
    Form {
        id: r.get(0),
        connector: r.get(1),
        name: r.get(2),
        secret_sha256: r.get(3),
        created_at: r.get::<_, i64>(4) as u64,
        expires_at: r.get::<_, i64>(5) as u64,
        used_at: r.get::<_, Option<i64>>(6).map(|v| v as u64),
    }
}

impl Store {
    pub fn postgres(url: String) -> Self {
        Store::Postgres {
            db: crate::db::Db::new(url),
        }
    }

    pub fn memory() -> Self {
        Store::Memory {
            requests: Mutex::default(),
            forms: Mutex::default(),
            broken: false,
        }
    }

    pub async fn insert(&self, r: &Request) -> Result<()> {
        match self {
            Store::Memory {
                requests, broken, ..
            } => {
                anyhow::ensure!(!broken, "approvals store unavailable");
                requests.locked().push(r.clone());
                Ok(())
            }
            Store::Postgres { db } => {
                let r = r.clone();
                { let mut g = db.lock().await?; let res = { let c = g.as_ref().expect("connected");
                    c.execute(
                        "INSERT INTO approvals (id, agent, connector, method, fingerprint, shown_text, secret_sha256, created_at, expires_at, state, reason, decided_at, used_at, execution, args, fields, target, choices) \
                         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15::text::jsonb,$16::text::jsonb,$17::text::jsonb,$18::text::jsonb)",
                        &[&r.id, &r.agent, &r.connector, &r.method, &r.fingerprint, &r.shown_text, &r.secret_sha256,
                          &(r.created_at as i64), &(r.expires_at as i64), &r.state, &r.reason,
                          &r.decided_at.map(|v| v as i64), &r.used_at.map(|v| v as i64),
                          &r.execution, &to_json(&r.args), &to_json(&r.fields), &to_json(&r.target), &to_json(&r.choices)],
                    )
                    .await
                }; Ok(crate::db::Db::done(&mut g, res)?) }
                .map(|_| ())
            }
        }
    }

    pub async fn get(&self, id: &str) -> Result<Option<Request>> {
        match self {
            Store::Memory {
                requests, broken, ..
            } => {
                anyhow::ensure!(!broken, "approvals store unavailable");
                Ok(requests.locked().iter().find(|r| r.id == id).cloned())
            }
            Store::Postgres { db } => {
                let mut g = db.lock().await?;
                let res = {
                    let c = g.as_ref().expect("connected");
                    c.query_opt(
                        &format!("SELECT {REQ_COLS} FROM approvals WHERE id = $1"),
                        &[&id],
                    )
                    .await
                };
                Ok(crate::db::Db::done(&mut g, res)?)
            }
            .map(|r| r.as_ref().map(row_req)),
        }
    }

    /// The newest request for this agent and fingerprint.
    pub async fn latest(&self, agent: &str, fp: &str) -> Result<Option<Request>> {
        match self {
            Store::Memory { requests, broken, .. } => {
                anyhow::ensure!(!broken, "approvals store unavailable");
                Ok(requests
                    .locked()
                    .iter()
                    .rev()
                    .find(|r| r.agent == agent && r.fingerprint == fp)
                    .cloned())
            }
            Store::Postgres { db } => {
                { let mut g = db.lock().await?; let res = { let c = g.as_ref().expect("connected");
                    c.query_opt(
                        &format!("SELECT {REQ_COLS} FROM approvals WHERE agent = $1 AND fingerprint = $2 ORDER BY seq DESC LIMIT 1"),
                        &[&agent, &fp],
                    )
                    .await
                }; Ok(crate::db::Db::done(&mut g, res)?) }
                .map(|r| r.as_ref().map(row_req))
            }
        }
    }

    /// Moves `id` from `from` to `to` only if it is still in `from`; true if it moved.
    pub async fn transition(
        &self,
        id: &str,
        from: &str,
        to: &str,
        reason: Option<&str>,
        at: u64,
    ) -> Result<bool> {
        anyhow::ensure!(can_move(from, to), "no move from {from} to {to}");
        let used = to == "used";
        // A denied or expired request keeps nothing of its call (FR-002).
        let erase = matches!(to, "denied" | "expired");
        match self {
            Store::Memory {
                requests, broken, ..
            } => {
                anyhow::ensure!(!broken, "approvals store unavailable");
                let mut rs = requests.locked();
                match rs.iter_mut().find(|r| r.id == id && r.state == from) {
                    Some(r) => {
                        r.state = to.into();
                        if erase {
                            r.erase();
                        }
                        if let Some(why) = reason {
                            r.reason = Some(why.into());
                        }
                        if used {
                            r.used_at = Some(at);
                        } else {
                            r.decided_at = Some(at);
                        }
                        Ok(true)
                    }
                    None => Ok(false),
                }
            }
            Store::Postgres { db } => {
                let col = if used { "used_at" } else { "decided_at" };
                let erase = if erase {
                    format!(", {ERASE}")
                } else {
                    String::new()
                };
                let sql = format!(
                    "UPDATE approvals SET state = $3, reason = COALESCE($4, reason), {col} = $5{erase} WHERE id = $1 AND state = $2"
                );
                {
                    let mut g = db.lock().await?;
                    let res = {
                        let c = g.as_ref().expect("connected");
                        c.execute(&sql, &[&id, &from, &to, &reason, &(at as i64)])
                            .await
                    };
                    Ok(crate::db::Db::done(&mut g, res)?)
                }
                .map(|n| n == 1)
            }
        }
    }

    /// (pending and unexpired, created in the last hour) for `agent`.
    pub async fn counts(&self, agent: &str, at: u64) -> Result<(u32, u32)> {
        let hour_ago = at.saturating_sub(3600);
        match self {
            Store::Memory { requests, broken, .. } => {
                anyhow::ensure!(!broken, "approvals store unavailable");
                let rs = requests.locked();
                let mine = rs.iter().filter(|r| r.agent == agent);
                let pending = mine.clone().filter(|r| r.state == "pending" && r.expires_at > at).count();
                let hour = mine.filter(|r| r.created_at > hour_ago).count();
                Ok((pending as u32, hour as u32))
            }
            Store::Postgres { db } => {
                { let mut g = db.lock().await?; let res = { let c = g.as_ref().expect("connected");
                    c.query_one(
                        "SELECT count(*) FILTER (WHERE state = 'pending' AND expires_at > $2), count(*) FILTER (WHERE created_at > $3) FROM approvals WHERE agent = $1",
                        &[&agent, &(at as i64), &(hour_ago as i64)],
                    )
                    .await
                }; Ok(crate::db::Db::done(&mut g, res)?) }
                .map(|r| (r.get::<_, i64>(0) as u32, r.get::<_, i64>(1) as u32))
            }
        }
    }

    /// Runs one statement on the Postgres store; the rows it changed.
    async fn pg(
        db: &crate::db::Db,
        sql: &str,
        params: &[&(dyn tokio_postgres::types::ToSql + Sync)],
    ) -> Result<u64> {
        let mut g = db.lock().await?;
        let res = {
            let c = g.as_ref().expect("connected");
            c.execute(sql, params).await
        };
        Ok(crate::db::Db::done(&mut g, res)?)
    }

    /// Approving: `pending → running`, as a compare-and-set. True only for
    /// the one decision that wins, which then runs the call (FR-013).
    pub async fn start_run(&self, id: &str, at: u64) -> Result<bool> {
        match self {
            Store::Memory { requests, broken, .. } => {
                anyhow::ensure!(!broken, "approvals store unavailable");
                let mut rs = requests.locked();
                match rs.iter_mut().find(|r| r.id == id && r.state == "pending") {
                    Some(r) => {
                        r.state = "running".into();
                        r.decided_at = Some(at);
                        r.ran_at = Some(at);
                        Ok(true)
                    }
                    None => Ok(false),
                }
            }
            Store::Postgres { db } => Ok(Self::pg(
                db,
                "UPDATE approvals SET state = 'running', decided_at = $2, ran_at = $2 WHERE id = $1 AND state = 'pending'",
                &[&id, &(at as i64)],
            )
            .await?
                == 1),
        }
    }

    /// The run finished: `running → done`, with its outcome.
    pub async fn finish_run(&self, id: &str, o: &Outcome, hold_until: u64) -> Result<bool> {
        match self {
            Store::Memory { requests, broken, .. } => {
                anyhow::ensure!(!broken, "approvals store unavailable");
                let mut rs = requests.locked();
                match rs.iter_mut().find(|r| r.id == id && r.state == "running") {
                    Some(r) => {
                        r.state = "done".into();
                        r.outcome = Some(o.kind.into());
                        r.outcome_text = Some(o.text.clone());
                        r.result = o.result.clone();
                        r.hold_until = Some(hold_until);
                        Ok(true)
                    }
                    None => Ok(false),
                }
            }
            Store::Postgres { db } => Ok(Self::pg(
                db,
                "UPDATE approvals SET state = 'done', outcome = $2, outcome_text = $3, result = $4::text::jsonb, hold_until = $5 \
                 WHERE id = $1 AND state = 'running'",
                &[&id, &o.kind, &o.text, &to_json(&o.result), &(hold_until as i64)],
            )
            .await?
                == 1),
        }
    }

    /// Hands the outcome to the agent, once: a compare-and-set on
    /// `delivered_at` that also erases the stored call (FR-016, FR-002).
    pub async fn deliver(&self, id: &str, at: u64) -> Result<bool> {
        match self {
            Store::Memory { requests, broken, .. } => {
                anyhow::ensure!(!broken, "approvals store unavailable");
                let mut rs = requests.locked();
                match rs
                    .iter_mut()
                    .find(|r| r.id == id && r.state == "done" && r.delivered_at.is_none())
                {
                    Some(r) => {
                        r.delivered_at = Some(at);
                        r.erase();
                        Ok(true)
                    }
                    None => Ok(false),
                }
            }
            Store::Postgres { db } => Ok(Self::pg(
                db,
                &format!("UPDATE approvals SET delivered_at = $2, {ERASE} WHERE id = $1 AND state = 'done' AND delivered_at IS NULL"),
                &[&id, &(at as i64)],
            )
            .await?
                == 1),
        }
    }

    /// specs/021 R3: `agent`'s requests decided (done, denied or expired)
    /// and not yet delivered, created at or after `since`, oldest first.
    pub async fn undelivered(&self, agent: &str, since: u64) -> Result<Vec<Request>> {
        match self {
            Store::Memory {
                requests, broken, ..
            } => {
                anyhow::ensure!(!broken, "approvals store unavailable");
                Ok(requests
                    .locked()
                    .iter()
                    .filter(|r| {
                        r.agent == agent
                            && r.delivered_at.is_none()
                            && r.created_at >= since
                            && matches!(r.state.as_str(), "done" | "denied" | "expired")
                    })
                    .cloned()
                    .collect())
            }
            Store::Postgres { db } => {
                let mut g = db.lock().await?;
                let res = {
                    let c = g.as_ref().expect("connected");
                    c.query(
                        &format!("SELECT {REQ_COLS} FROM approvals WHERE agent = $1 AND delivered_at IS NULL AND created_at >= $2 AND state IN ('done', 'denied', 'expired') ORDER BY seq"),
                        &[&agent, &(since as i64)],
                    )
                    .await
                };
                Ok(crate::db::Db::done(&mut g, res)?
                    .iter()
                    .map(row_req)
                    .collect())
            }
        }
    }

    /// specs/021 R3: hands a decided request's outcome to its agent as a
    /// notice, once: a compare-and-set on `delivered_at` for done, denied
    /// and expired requests, erasing the stored call. True only for the
    /// one reply that wins.
    pub async fn deliver_notice(&self, id: &str, at: u64) -> Result<bool> {
        match self {
            Store::Memory { requests, broken, .. } => {
                anyhow::ensure!(!broken, "approvals store unavailable");
                let mut rs = requests.locked();
                match rs.iter_mut().find(|r| {
                    r.id == id
                        && r.delivered_at.is_none()
                        && matches!(r.state.as_str(), "done" | "denied" | "expired")
                }) {
                    Some(r) => {
                        r.delivered_at = Some(at);
                        r.erase();
                        Ok(true)
                    }
                    None => Ok(false),
                }
            }
            Store::Postgres { db } => Ok(Self::pg(
                db,
                &format!("UPDATE approvals SET delivered_at = $2, {ERASE} WHERE id = $1 AND delivered_at IS NULL AND state IN ('done', 'denied', 'expired')"),
                &[&id, &(at as i64)],
            )
            .await?
                == 1),
        }
    }

    /// At gateway start: a run cut off by a restart is never repeated; its
    /// outcome is unknown (FR-020). Returns how many there were.
    pub async fn recover_running(&self, at: u64) -> Result<u64> {
        const TEXT: &str =
            "Unknown: the gateway restarted while it ran; check before trying again.";
        match self {
            Store::Memory { requests, broken, .. } => {
                anyhow::ensure!(!broken, "approvals store unavailable");
                let mut n = 0;
                for r in requests.locked().iter_mut().filter(|r| r.state == "running") {
                    r.state = "done".into();
                    r.outcome = Some("unknown".into());
                    r.outcome_text = Some(TEXT.into());
                    r.hold_until = Some(at);
                    n += 1;
                }
                Ok(n)
            }
            Store::Postgres { db } => Self::pg(
                db,
                "UPDATE approvals SET state = 'done', outcome = 'unknown', outcome_text = $1, hold_until = $2 WHERE state = 'running'",
                &[&TEXT, &(at as i64)],
            )
            .await,
        }
    }

    /// Every few minutes (research.md R8): pending requests past their
    /// expiry become expired, and an outcome nobody collected is erased
    /// once its hold ends. Nothing is deleted.
    pub async fn sweep(&self, at: u64) -> Result<()> {
        match self {
            Store::Memory {
                requests, broken, ..
            } => {
                anyhow::ensure!(!broken, "approvals store unavailable");
                for r in requests.locked().iter_mut() {
                    if r.state == "pending" && r.expires_at <= at {
                        r.state = "expired".into();
                        r.erase();
                    } else if r.state == "done"
                        && r.delivered_at.is_none()
                        && r.hold_until.is_some_and(|h| h <= at)
                    {
                        r.erase();
                    }
                }
                Ok(())
            }
            Store::Postgres { db } => {
                let at = at as i64;
                Self::pg(
                    db,
                    &format!("UPDATE approvals SET state = 'expired', {ERASE} WHERE state = 'pending' AND expires_at <= $1"),
                    &[&at],
                )
                .await?;
                Self::pg(
                    db,
                    &format!("UPDATE approvals SET {ERASE} WHERE state = 'done' AND delivered_at IS NULL AND hold_until <= $1 AND (args IS NOT NULL OR result IS NOT NULL)"),
                    &[&at],
                )
                .await?;
                Ok(())
            }
        }
    }

    pub async fn insert_form(&self, f: &Form) -> Result<()> {
        match self {
            Store::Memory { forms, broken, .. } => {
                anyhow::ensure!(!broken, "approvals store unavailable");
                forms.locked().push(f.clone());
                Ok(())
            }
            Store::Postgres { db } => {
                let f = f.clone();
                { let mut g = db.lock().await?; let res = { let c = g.as_ref().expect("connected");
                    c.execute(
                        "INSERT INTO credential_forms (id, connector, name, secret_sha256, created_at, expires_at) VALUES ($1,$2,$3,$4,$5,$6)",
                        &[&f.id, &f.connector, &f.name, &f.secret_sha256, &(f.created_at as i64), &(f.expires_at as i64)],
                    )
                    .await
                }; Ok(crate::db::Db::done(&mut g, res)?) }
                .map(|_| ())
            }
        }
    }

    pub async fn get_form(&self, id: &str) -> Result<Option<Form>> {
        match self {
            Store::Memory { forms, broken, .. } => {
                anyhow::ensure!(!broken, "approvals store unavailable");
                Ok(forms.locked().iter().find(|f| f.id == id).cloned())
            }
            Store::Postgres { db } => {
                { let mut g = db.lock().await?; let res = { let c = g.as_ref().expect("connected");
                    c.query_opt(
                        "SELECT id, connector, name, secret_sha256, created_at, expires_at, used_at FROM credential_forms WHERE id = $1",
                        &[&id],
                    )
                    .await
                }; Ok(crate::db::Db::done(&mut g, res)?) }
                .map(|r| r.as_ref().map(row_form))
            }
        }
    }

    /// Marks a form used if it wasn't; true if this call used it.
    pub async fn use_form(&self, id: &str, at: u64) -> Result<bool> {
        match self {
            Store::Memory { forms, broken, .. } => {
                anyhow::ensure!(!broken, "approvals store unavailable");
                let mut fs = forms.locked();
                match fs.iter_mut().find(|f| f.id == id && f.used_at.is_none()) {
                    Some(f) => {
                        f.used_at = Some(at);
                        Ok(true)
                    }
                    None => Ok(false),
                }
            }
            Store::Postgres { db } => {
                let mut g = db.lock().await?;
                let res = {
                    let c = g.as_ref().expect("connected");
                    c.execute(
                    "UPDATE credential_forms SET used_at = $2 WHERE id = $1 AND used_at IS NULL",
                    &[&id, &(at as i64)],
                )
                .await
                };
                Ok(crate::db::Db::done(&mut g, res)?)
            }
            .map(|n| n == 1),
        }
    }
}

/// What the gateway does with a gated call (specs/012 research.md R7).
#[derive(Debug, Clone, PartialEq)]
pub enum Gate {
    /// A new request: the person has just been asked.
    Pending(Request),
    /// The identical request is still waiting for the person.
    Waiting(Request),
    /// The person approved it, and the gateway is running it now.
    Running(Request),
    /// The approved call ran; this call collects its outcome, once. The
    /// request is closed from here on.
    Outcome(Request),
    /// Refused, with the reason the agent sees.
    Refused(String),
}

pub struct Ask<'a> {
    pub agent: &'a str,
    /// The agent's display name (`display_name`), for the person's
    /// notification only; `None` once the agent is gone.
    pub shown: Option<&'a str>,
    /// The execution that asked; the run on approval is audited under it.
    pub execution: &'a str,
    /// Where the person is asked: the agent's owner's topic.
    pub topic: &'a str,
    pub connector: &'a str,
    pub method: &'a str,
    pub description: &'a str,
    pub args: &'a Value,
    /// What the person is shown (`fields::shown_fields`).
    pub fields: Value,
    /// For a browser click or upload, the page's target as shown. It is
    /// part of the call's identity: the same element number on another
    /// page is another call.
    pub target: Option<Value>,
    /// Choices only the person makes (`fields::choices_to_json`), if any.
    pub choices: Option<Value>,
    /// Set for a request a scheduled run asks during its owner's quiet
    /// hours (specs/022 FR-025a): when they end. No notification is sent
    /// now, and the request stays open its usual time from then.
    pub quiet_until: Option<u64>,
}

impl Ask<'_> {
    /// The fingerprint an identical call shares: the agent, method and
    /// arguments, plus a browser call's page target.
    pub fn fingerprint(&self) -> String {
        match &self.target {
            None => fingerprint(self.agent, self.connector, self.method, self.args),
            Some(t) => fingerprint(
                self.agent,
                self.connector,
                self.method,
                &serde_json::json!({"args": self.args, "target": t}),
            ),
        }
    }
}

pub struct Limits {
    pub ttl_secs: u64,
    pub pending_max: u32,
    pub per_hour: u32,
    pub base_url: String,
}

const UNAVAILABLE: &str = "approvals unavailable; nothing was run";

/// The decision for one gated call: `lookup`, else `ask_person`.
pub async fn gate(
    store: &Store,
    notifier: &Notifier,
    limits: &Limits,
    ask: &Ask<'_>,
    at: u64,
) -> Gate {
    match lookup(store, limits, ask, at).await {
        Some(g) => g,
        None => ask_person(store, notifier, limits, ask, at).await,
    }
}

/// What an earlier identical request answers, if anything: still waiting,
/// running, its outcome (collected once), expired or denied. `None` means
/// this call is a new request.
pub async fn lookup(store: &Store, limits: &Limits, ask: &Ask<'_>, at: u64) -> Option<Gate> {
    let fp = ask.fingerprint();
    let call = format!("{}.{}", ask.connector, ask.method);
    let latest = match store.latest(ask.agent, &fp).await {
        Ok(l) => l,
        Err(_) => return Some(Gate::Refused(UNAVAILABLE.into())),
    };
    if let Some(r) = latest {
        let live = r.expires_at > at;
        match r.state.as_str() {
            "pending" if live => return Some(Gate::Waiting(r)),
            "running" => return Some(Gate::Running(r)),
            "done" if r.delivered_at.is_none() && r.hold_until.is_some_and(|h| h > at) => {
                match store.deliver(&r.id, at).await {
                    Ok(true) => return Some(Gate::Outcome(r)),
                    // Another call collected it: this one is a new request.
                    Ok(false) => {}
                    Err(_) => return Some(Gate::Refused(UNAVAILABLE.into())),
                }
            }
            // `approved` is a request from before specs/012, which the agent
            // had to re-run; it is no longer run, so it expires.
            "pending" | "approved" => {
                let _ = store.transition(&r.id, &r.state, "expired", None, at).await;
                return Some(Gate::Refused(format!(
                    "the approval for {call} expired; run it again to ask again"
                )));
            }
            "denied" if r.decided_at.unwrap_or(r.created_at) + limits.ttl_secs > at => {
                let why = r.reason.as_deref().unwrap_or("denied by the person");
                return Some(Gate::Refused(format!("{call} was denied ({why})")));
            }
            _ => {}
        }
    }
    None
}

/// A new request: within the limits, stored with its call, and the person
/// notified on their own channel.
pub async fn ask_person(
    store: &Store,
    notifier: &Notifier,
    limits: &Limits,
    ask: &Ask<'_>,
    at: u64,
) -> Gate {
    let fp = ask.fingerprint();
    let call = format!("{}.{}", ask.connector, ask.method);
    match store.counts(ask.agent, at).await {
        Ok((pending, hour)) if pending >= limits.pending_max || hour >= limits.per_hour => {
            return Gate::Refused("too many approval requests".into());
        }
        Ok(_) => {}
        Err(_) => return Gate::Refused(UNAVAILABLE.into()),
    }
    let secret = new_secret();
    let mut r = Request::pending(new_id(), ask.agent, ask.connector, ask.method, at);
    r.fingerprint = fp;
    r.shown_text = shown_text(ask.agent, ask.connector, ask.method, ask.description);
    r.secret_sha256 = sha256_hex(&secret);
    r.expires_at = ask.quiet_until.unwrap_or(at).max(at) + limits.ttl_secs;
    r.execution = Some(ask.execution.into());
    r.args = Some(ask.args.clone());
    r.fields = Some(ask.fields.clone());
    r.target = ask.target.clone();
    r.choices = ask.choices.clone();
    if store.insert(&r).await.is_err() {
        return Gate::Refused(UNAVAILABLE.into());
    }
    let note = Note {
        topic: ask.topic.to_string(),
        // Content-free (ADR 0016): the values stay on the approval page.
        // Named as the person knows the agent (specs/024 FR-003).
        title: format!(
            "Approve: {} wants to run {call}",
            ask.shown.unwrap_or(ask.agent)
        ),
        message: match ask.shown {
            Some(_) => format!(
                "{} wants to run {call}. Tap to review.",
                asker(ask.shown, ask.agent)
            ),
            None => format!("Agent {} wants to run {call}. Tap to review.", ask.agent),
        },
        link: format!(
            "{}/approve/{}#{secret}",
            limits.base_url.trim_end_matches('/'),
            r.id
        ),
    };
    // Held by quiet hours: the person hears when they end, and decides
    // on the card in the chat.
    if ask.quiet_until.is_some() {
        return Gate::Pending(r);
    }
    if notifier.send(&note).await.is_err() {
        let _ = store
            .transition(
                &r.id,
                "pending",
                "denied",
                Some("approval channel unavailable"),
                at,
            )
            .await;
        return Gate::Refused("approval channel unavailable; nothing was run".into());
    }
    Gate::Pending(r)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Decided {
    /// The person approves this pending request. Nothing has moved yet:
    /// the caller audits the decision, then wins `start_run` to run it.
    Approved(Box<Request>),
    /// Denied.
    Denied,
    Forbidden,
    NotFound,
    Conflict(String),
    Gone,
}

/// The person's decision on the approval page.
pub async fn decide(
    store: &Store,
    id: &str,
    secret: &str,
    approve: bool,
    at: u64,
) -> Result<Decided> {
    let Some(r) = store.get(id).await? else {
        return Ok(Decided::NotFound);
    };
    if !ct_eq(&sha256_hex(secret), &r.secret_sha256) {
        return Ok(Decided::Forbidden);
    }
    settle(store, r, approve, at).await
}

/// The decision on a request whose person was already verified another
/// way: through an approval card bound to its owner (specs/015).
pub async fn decide_verified(store: &Store, id: &str, approve: bool, at: u64) -> Result<Decided> {
    let Some(r) = store.get(id).await? else {
        return Ok(Decided::NotFound);
    };
    settle(store, r, approve, at).await
}

async fn settle(store: &Store, r: Request, approve: bool, at: u64) -> Result<Decided> {
    let id = r.id.clone();
    let id = id.as_str();
    if r.state == "pending" && r.expires_at <= at {
        store.transition(id, "pending", "expired", None, at).await?;
        return Ok(Decided::Gone);
    }
    if r.state != "pending" {
        return Ok(Decided::Conflict(r.state));
    }
    if approve {
        return Ok(Decided::Approved(Box::new(r)));
    }
    if store
        .transition(id, "pending", "denied", Some("denied by the person"), at)
        .await?
    {
        Ok(Decided::Denied)
    } else {
        Ok(Decided::Conflict("decided meanwhile".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn limits() -> Limits {
        Limits {
            ttl_secs: 900,
            pending_max: 10,
            per_hour: 30,
            base_url: "http://127.0.0.1:7002".into(),
        }
    }

    fn ask<'a>(agent: &'a str, args: &'a Value) -> Ask<'a> {
        Ask {
            choices: None,
            quiet_until: None,
            agent,
            shown: None,
            execution: "exec_1",
            topic: "sesh-approvals-test",
            connector: "testgate",
            method: "act",
            description: "A side effect that needs approval.",
            args,
            fields: json!([["Note", args["note"], "text"]]),
            target: None,
        }
    }

    /// The secret from the last notification's link.
    fn secret_of(n: &Notifier) -> String {
        n.sent()
            .last()
            .unwrap()
            .link
            .rsplit('#')
            .next()
            .unwrap()
            .to_string()
    }

    #[test]
    fn fingerprints_are_canonical_and_bind_everything() {
        let a = fingerprint(
            "alice",
            "c",
            "m",
            &json!({"b": 1, "a": [1, {"y": 2, "x": 1}]}),
        );
        let b = fingerprint(
            "alice",
            "c",
            "m",
            &json!({"a": [1, {"x": 1, "y": 2}], "b": 1}),
        );
        assert_eq!(a, b, "key order doesn't matter");
        assert_ne!(
            a,
            fingerprint(
                "bob",
                "c",
                "m",
                &json!({"b": 1, "a": [1, {"y": 2, "x": 1}]})
            )
        );
        assert_ne!(
            a,
            fingerprint(
                "alice",
                "c",
                "m",
                &json!({"b": 2, "a": [1, {"y": 2, "x": 1}]})
            )
        );
        assert_eq!(a.len(), 64);
    }

    #[tokio::test]
    async fn the_notification_names_the_agent_as_its_person_knows_it() {
        // specs/034 follow-up (specs/024 FR-003): the push says the
        // display name, then the id; the stored request keeps the id.
        let (s, n, l) = (Store::memory(), Notifier::memory(), limits());
        let args = json!({"note": "hi"});
        let mut a = ask("house", &args);
        a.shown = Some("max");
        let Gate::Pending(r) = gate(&s, &n, &l, &a, 1000).await else {
            panic!()
        };
        let sent = n.sent()[0].clone();
        assert_eq!(sent.title, "Approve: max wants to run testgate.act");
        assert_eq!(
            sent.message,
            "max (house) wants to run testgate.act. Tap to review."
        );
        assert_eq!(r.agent, "house");
        assert!(r.shown_text.starts_with("Agent house ") && !r.shown_text.contains("max"));
        // An agent no longer in the agents file is named by its id.
        let (s, n) = (Store::memory(), Notifier::memory());
        gate(&s, &n, &l, &ask("house", &args), 1000).await;
        assert_eq!(
            n.sent()[0].message,
            "Agent house wants to run testgate.act. Tap to review."
        );
    }

    #[test]
    fn the_display_name_is_read_from_the_agents_file() {
        let agent = |name: &str, shown: Option<&str>| sesh_core::Agent {
            owner: "ana".into(),
            name: name.into(),
            token_sha256: String::new(),
            connectors: vec![],
            runtime: None,
            display_name: shown.map(str::to_string),
            persona: None,
        };
        let agents = crate::Agents::fixed(sesh_core::AgentsFile {
            agents: vec![agent("house", Some("max")), agent("plain", None)],
        });
        assert_eq!(display_name(&agents, "house").as_deref(), Some("max"));
        assert_eq!(display_name(&agents, "plain").as_deref(), Some("sesh"));
        assert_eq!(display_name(&agents, "gone"), None);
        assert_eq!(asker(Some("max"), "house"), "max (house)");
        assert_eq!(asker(None, "house"), "house");
    }

    #[test]
    fn shown_text_holds_no_values() {
        let t = shown_text("alice", "mail", "send", "Send an email.");
        assert_eq!(t, "Agent alice wants to run mail.send: Send an email.");
    }

    #[test]
    fn state_moves() {
        assert!(can_move("pending", "running") && can_move("running", "done"));
        assert!(can_move("pending", "denied") && can_move("pending", "expired"));
        // Requests from before specs/012.
        assert!(can_move("approved", "used") && can_move("approved", "expired"));
        assert!(
            !can_move("denied", "running")
                && !can_move("done", "running")
                && !can_move("running", "pending")
                && !can_move("expired", "pending")
        );
    }

    #[test]
    fn constant_time_compare() {
        assert!(ct_eq("abc", "abc"));
        assert!(!ct_eq("abc", "abd") && !ct_eq("abc", "abcd"));
    }

    fn done(text: &str) -> Outcome {
        Outcome {
            kind: "done",
            text: text.into(),
            result: Some(json!({"done": true})),
        }
    }

    #[tokio::test]
    async fn approving_runs_once_and_the_outcome_is_collected_once() {
        let (s, n, l) = (Store::memory(), Notifier::memory(), limits());
        let args = json!({"note": "hi"});
        let Gate::Pending(r) = gate(&s, &n, &l, &ask("alice", &args), 1000).await else {
            panic!()
        };
        assert_eq!(n.sent().len(), 1);
        assert!(
            n.sent()[0]
                .link
                .starts_with(&format!("http://127.0.0.1:7002/approve/{}#", r.id))
        );
        // ADR 0016: the push is content-free; the values are on the page.
        let m = &n.sent()[0].message;
        assert!(
            m.ends_with("wants to run testgate.act. Tap to review."),
            "{m}"
        );
        assert!(!m.contains("hi") && !r.shown_text.contains("hi"), "{m}");
        // FR-001: the request stores the exact call and what is shown.
        assert_eq!(r.args, Some(args.clone()));
        assert_eq!(r.execution.as_deref(), Some("exec_1"));
        assert!(r.fields.is_some());
        // Re-running while pending: still waiting, no second notification.
        assert_eq!(
            gate(&s, &n, &l, &ask("alice", &args), 1001).await,
            Gate::Waiting(r.clone())
        );
        assert_eq!(n.sent().len(), 1);
        let secret = secret_of(&n);
        assert_eq!(
            decide(&s, &r.id, "wrong", true, 1002).await.unwrap(),
            Decided::Forbidden
        );
        // Approving hands back the request; only the winner runs it.
        assert!(matches!(
            decide(&s, &r.id, &secret, true, 1002).await.unwrap(),
            Decided::Approved(_)
        ));
        assert!(s.start_run(&r.id, 1002).await.unwrap());
        assert!(!s.start_run(&r.id, 1002).await.unwrap(), "FR-013: one run");
        assert_eq!(
            decide(&s, &r.id, &secret, true, 1003).await.unwrap(),
            Decided::Conflict("running".into())
        );
        assert!(matches!(
            gate(&s, &n, &l, &ask("alice", &args), 1003).await,
            Gate::Running(_)
        ));
        assert!(
            s.finish_run(&r.id, &done("Done: done."), 1002 + 86_400)
                .await
                .unwrap()
        );
        // FR-015: the next identical call collects the outcome, once.
        let Gate::Outcome(o) = gate(&s, &n, &l, &ask("alice", &args), 1004).await else {
            panic!()
        };
        assert_eq!(o.result, Some(json!({"done": true})));
        let stored = s.get(&r.id).await.unwrap().unwrap();
        assert_eq!(stored.delivered_at, Some(1004));
        assert!(
            stored.args.is_none() && stored.fields.is_none() && stored.result.is_none(),
            "FR-002: delivery erases the stored call"
        );
        // FR-016: after that, the same call is a new request.
        let Gate::Pending(again) = gate(&s, &n, &l, &ask("alice", &args), 1005).await else {
            panic!()
        };
        assert_ne!(again.id, r.id);
        assert_eq!(n.sent().len(), 2, "the person is asked again");
        // Another agent, or changed arguments, are other requests.
        assert!(matches!(
            gate(&s, &n, &l, &ask("bob", &args), 1006).await,
            Gate::Pending(_)
        ));
        let other = json!({"note": "changed"});
        assert!(matches!(
            gate(&s, &n, &l, &ask("alice", &other), 1006).await,
            Gate::Pending(_)
        ));
        // The secret is never stored.
        assert!(!stored.secret_sha256.contains(&secret));
    }

    #[tokio::test]
    async fn a_browser_call_is_identified_by_its_page_target() {
        // The same element number on another page is another call: a
        // denial for one page never refuses a click on the next.
        let (s, n, l) = (Store::memory(), Notifier::memory(), limits());
        let args = json!({"n": 5});
        let on = |host: &str| Ask {
            choices: None,
            quiet_until: None,
            agent: "alice",
            shown: None,
            execution: "exec_1",
            topic: "t",
            connector: "browser",
            method: "click",
            description: "Submit a form.",
            args: &args,
            fields: json!([]),
            target: Some(json!({"host": host, "label": "Pay", "kind": "button", "n": 5})),
        };
        let Gate::Pending(r) = gate(&s, &n, &l, &on("shop.test"), 1000).await else {
            panic!()
        };
        decide(&s, &r.id, &secret_of(&n), false, 1001)
            .await
            .unwrap();
        assert!(matches!(
            gate(&s, &n, &l, &on("shop.test"), 1002).await,
            Gate::Refused(_)
        ));
        assert!(
            matches!(
                gate(&s, &n, &l, &on("bank.test"), 1002).await,
                Gate::Pending(_)
            ),
            "another page's element 5 is a new request"
        );
    }

    #[tokio::test]
    async fn notices_are_an_agents_own_decided_requests_delivered_once() {
        // specs/021 R3.
        let s = Store::memory();
        let mk = |id: &str, agent: &str, state: &str, at: u64| {
            let mut r = Request::pending(id.into(), agent, "testgate", "act", at);
            r.state = state.into();
            r
        };
        for r in [
            mk("done1", "alice", "done", 1000),
            mk("den1", "alice", "denied", 1001),
            mk("exp1", "alice", "expired", 1002),
            mk("pend1", "alice", "pending", 1003),
            mk("run1", "alice", "running", 1004),
            mk("old1", "alice", "done", 10),
            mk("bob1", "bob", "done", 1005),
        ] {
            s.insert(&r).await.unwrap();
        }
        let ids = |v: Vec<Request>| v.into_iter().map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(
            ids(s.undelivered("alice", 500).await.unwrap()),
            vec!["done1", "den1", "exp1"],
            "decided, the agent's own, not too old"
        );
        assert_eq!(ids(s.undelivered("bob", 500).await.unwrap()), vec!["bob1"]);
        let (a, b) = tokio::join!(
            s.deliver_notice("den1", 2000),
            s.deliver_notice("den1", 2000)
        );
        assert!(a.unwrap() ^ b.unwrap(), "exactly one reply carries it");
        assert!(!s.deliver_notice("pend1", 2000).await.unwrap(), "undecided");
        assert!(s.deliver_notice("done1", 2000).await.unwrap());
        assert_eq!(
            ids(s.undelivered("alice", 500).await.unwrap()),
            vec!["exp1"]
        );
        assert!(
            !s.deliver("done1", 2001).await.unwrap(),
            "a noticed outcome isn't collected again by an identical call"
        );
    }

    #[tokio::test]
    async fn an_outcome_is_delivered_to_one_caller_only() {
        let s = Store::memory();
        let mut r = Request::pending("r1".into(), "alice", "testgate", "act", 1000);
        r.state = "done".into();
        r.hold_until = Some(5000);
        s.insert(&r).await.unwrap();
        let (a, b) = tokio::join!(s.deliver("r1", 1001), s.deliver("r1", 1001));
        assert!(a.unwrap() ^ b.unwrap(), "exactly one wins");
    }

    #[tokio::test]
    async fn an_uncollected_outcome_expires() {
        let (s, n, l) = (Store::memory(), Notifier::memory(), limits());
        let args = json!({});
        let Gate::Pending(r) = gate(&s, &n, &l, &ask("alice", &args), 1000).await else {
            panic!()
        };
        s.start_run(&r.id, 1001).await.unwrap();
        s.finish_run(&r.id, &done("Done."), 2000).await.unwrap();
        s.sweep(2000).await.unwrap();
        let got = s.get(&r.id).await.unwrap().unwrap();
        assert!(got.args.is_none() && got.result.is_none(), "erased");
        assert_eq!(
            got.outcome_text.as_deref(),
            Some("Done."),
            "the page still says"
        );
        // Past its hold, the identical call is a new request.
        assert!(matches!(
            gate(&s, &n, &l, &ask("alice", &args), 2001).await,
            Gate::Pending(_)
        ));
    }

    #[tokio::test]
    async fn a_run_cut_off_by_a_restart_is_unknown_and_never_repeats() {
        let (s, n, l) = (Store::memory(), Notifier::memory(), limits());
        let args = json!({});
        let Gate::Pending(r) = gate(&s, &n, &l, &ask("alice", &args), 1000).await else {
            panic!()
        };
        s.start_run(&r.id, 1001).await.unwrap();
        assert_eq!(s.recover_running(1100).await.unwrap(), 1);
        let got = s.get(&r.id).await.unwrap().unwrap();
        assert_eq!(
            (got.state.as_str(), got.outcome.as_deref()),
            ("done", Some("unknown"))
        );
        assert!(!s.start_run(&r.id, 1101).await.unwrap());
    }

    #[tokio::test]
    async fn denied_and_expired_never_run_and_keep_nothing() {
        let (s, n, l) = (Store::memory(), Notifier::memory(), limits());
        let args = json!({"note": "secret plans"});
        let Gate::Pending(r) = gate(&s, &n, &l, &ask("alice", &args), 1000).await else {
            panic!()
        };
        assert_eq!(
            decide(&s, &r.id, &secret_of(&n), false, 1001)
                .await
                .unwrap(),
            Decided::Denied
        );
        let got = s.get(&r.id).await.unwrap().unwrap();
        assert!(
            got.args.is_none() && got.fields.is_none(),
            "FR-002: erased on denial"
        );
        assert!(!s.start_run(&r.id, 1001).await.unwrap());
        let Gate::Refused(why) = gate(&s, &n, &l, &ask("alice", &args), 1002).await else {
            panic!()
        };
        assert!(why.contains("denied"), "{why}");
        // Expired while pending.
        let s = Store::memory();
        let Gate::Pending(r) = gate(&s, &n, &l, &ask("alice", &args), 1000).await else {
            panic!()
        };
        let Gate::Refused(why) = gate(&s, &n, &l, &ask("alice", &args), 1000 + 900).await else {
            panic!()
        };
        assert!(why.contains("expired"), "{why}");
        assert!(
            s.get(&r.id).await.unwrap().unwrap().args.is_none(),
            "erased on expiry"
        );
        assert_eq!(
            decide(&s, &r.id, &secret_of(&n), true, 1901).await.unwrap(),
            Decided::Conflict("expired".into())
        );
        // The sweep expires one nobody touched.
        let s = Store::memory();
        let Gate::Pending(r) = gate(&s, &n, &l, &ask("alice", &args), 1000).await else {
            panic!()
        };
        s.sweep(1900).await.unwrap();
        let got = s.get(&r.id).await.unwrap().unwrap();
        assert!(got.state == "expired" && got.args.is_none());
        // Deciding after expiry: gone.
        let s = Store::memory();
        let Gate::Pending(r) = gate(&s, &n, &l, &ask("alice", &args), 1000).await else {
            panic!()
        };
        assert_eq!(
            decide(&s, &r.id, &secret_of(&n), true, 1900).await.unwrap(),
            Decided::Gone
        );
        assert_eq!(
            decide(&s, "nope", "x", true, 1).await.unwrap(),
            Decided::NotFound
        );
        // A request approved before specs/012 is never run; it expires.
        let s = Store::memory();
        let mut old = Request::pending("old".into(), "alice", "testgate", "act", 1000);
        old.fingerprint = fingerprint("alice", "testgate", "act", &args);
        old.state = "approved".into();
        old.expires_at = 5000;
        s.insert(&old).await.unwrap();
        let Gate::Refused(why) = gate(&s, &n, &l, &ask("alice", &args), 1001).await else {
            panic!()
        };
        assert!(why.contains("expired"), "{why}");
    }

    #[tokio::test]
    async fn rate_limited_without_notifying() {
        let (s, n) = (Store::memory(), Notifier::memory());
        let l = Limits {
            pending_max: 2,
            ..limits()
        };
        for i in 0..2 {
            let a = json!({"i": i});
            assert!(matches!(
                gate(&s, &n, &l, &ask("alice", &a), 1000).await,
                Gate::Pending(_)
            ));
        }
        let a = json!({"i": 9});
        assert_eq!(
            gate(&s, &n, &l, &ask("alice", &a), 1000).await,
            Gate::Refused("too many approval requests".into())
        );
        assert_eq!(n.sent().len(), 2);
        assert!(
            matches!(
                gate(&s, &n, &l, &ask("bob", &a), 1000).await,
                Gate::Pending(_)
            ),
            "per agent"
        );
    }

    #[tokio::test]
    async fn a_down_channel_refuses() {
        let (s, n, l) = (Store::memory(), Notifier::broken(), limits());
        let Gate::Refused(why) = gate(&s, &n, &l, &ask("alice", &json!({})), 1000).await else {
            panic!()
        };
        assert!(why.contains("approval channel unavailable"));
    }
}
