//! Per-execution capabilities (ADR 0004): 32 random bytes, valid for one
//! agent's one execution, in one run, until they expire or are revoked,
//! and for at most so many calls. Only the executor's `/call` accepts one;
//! the gateway is the only party that checks it.
//!
//! An execution belongs to the run its agent had in progress when its
//! script was sent: every call it forwards is that run's. What the core
//! says about a call's effects and the agent's notices are kept on the
//! execution, for the `execute` reply: the script gets its results only.

use crate::core::cx::{AgentId, RunId};
use base64::Engine;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// One live capability.
#[derive(Clone, Debug)]
pub struct Grant {
    pub agent: AgentId,
    pub execution: String,
    pub run: RunId,
    pub expires_at: Instant,
    pub calls: u32,
    /// The most calls this execution may make: a job's run's script has
    /// more than a chat's (specs/100 FR-008).
    pub max_calls: u32,
}

/// Why a capability was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    Missing,
    Unknown,
    Expired,
    TooManyCalls,
}

impl Bad {
    pub fn status(self) -> u16 {
        match self {
            Bad::TooManyCalls => 429,
            _ => 403,
        }
    }

    pub fn reason(self) -> &'static str {
        match self {
            Bad::Missing => "missing capability",
            Bad::Unknown => "invalid capability",
            Bad::Expired => "expired capability",
            Bad::TooManyCalls => "too many calls in one execution",
        }
    }
}

/// What the core said during an execution, for its `execute` reply.
#[derive(Clone, Debug, Default)]
pub struct Said {
    pub told: Vec<String>,
    pub notices: Vec<String>,
    /// The gate's lines about the sitting that its calls brought
    /// (specs/093 FR-003): each once, in the order they came.
    pub gate: Vec<String>,
}

#[derive(Default)]
pub struct Capabilities {
    live: Mutex<HashMap<String, Grant>>,
    said: Mutex<HashMap<String, Said>>,
}

/// A new execution's id.
pub fn new_execution_id() -> String {
    format!(
        "exec_{}",
        sesh_core::util::random_hex(16).unwrap_or_default()
    )
}

impl Capabilities {
    /// Issues a capability for `agent`'s `execution` in `run`, for `ttl`
    /// and at most `max_calls` calls.
    pub fn issue(
        &self,
        agent: &AgentId,
        execution: &str,
        run: RunId,
        ttl: Duration,
        max_calls: u32,
    ) -> String {
        let bytes = sesh_core::util::random_bytes(32).unwrap_or_default();
        let cap = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
        let now = Instant::now();
        let mut live = self.live.lock().unwrap_or_else(|p| p.into_inner());
        live.retain(|_, g| g.expires_at > now);
        live.insert(
            cap.clone(),
            Grant {
                agent: agent.clone(),
                execution: execution.to_string(),
                run,
                expires_at: now + ttl,
                calls: 0,
                max_calls,
            },
        );
        cap
    }

    /// Checks a capability and counts one call against its own limit.
    pub fn use_for_call(&self, cap: Option<&str>) -> Result<Grant, Bad> {
        let cap = cap.filter(|c| !c.is_empty()).ok_or(Bad::Missing)?;
        let mut live = self.live.lock().unwrap_or_else(|p| p.into_inner());
        let g = live.get_mut(cap).ok_or(Bad::Unknown)?;
        if g.expires_at <= Instant::now() {
            live.remove(cap);
            return Err(Bad::Expired);
        }
        if g.calls >= g.max_calls {
            return Err(Bad::TooManyCalls);
        }
        g.calls += 1;
        Ok(g.clone())
    }

    /// Ends a capability; what was said for its execution is handed back.
    pub fn revoke(&self, cap: &str) -> Said {
        let g = self
            .live
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(cap);
        g.and_then(|g| {
            self.said
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&g.execution)
        })
        .unwrap_or_default()
    }

    /// Keeps what the core said of a call in `execution`.
    pub fn say(&self, execution: &str, told: Vec<String>, notices: Vec<String>) {
        let mut m = self.said.lock().unwrap_or_else(|p| p.into_inner());
        let s = m.entry(execution.to_string()).or_default();
        for t in told {
            if !s.told.contains(&t) {
                s.told.push(t);
            }
        }
        s.notices.extend(notices);
    }

    /// Keeps the gate's lines about the sitting for `execution`'s reply.
    pub fn gate(&self, execution: &str, lines: &[String]) {
        if lines.is_empty() {
            return;
        }
        let mut m = self.said.lock().unwrap_or_else(|p| p.into_inner());
        let s = m.entry(execution.to_string()).or_default();
        for l in lines {
            if !s.gate.contains(l) {
                s.gate.push(l.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capability_is_one_executions_until_revoked_expired_or_used_up() {
        // L-ISO-011, L-ISO-012 (the capability's half), L-OTH-006 (its shape)
        let c = Capabilities::default();
        let a = AgentId("a1".into());
        let cap = c.issue(&a, "exec_1", RunId(1), Duration::from_secs(30), 2);
        assert_eq!(cap.len(), 43);
        assert!(
            cap.chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
        );
        assert_ne!(
            cap,
            c.issue(&a, "exec_1", RunId(1), Duration::from_secs(30), 2)
        );
        let g = c.use_for_call(Some(&cap)).unwrap();
        assert_eq!(
            (g.agent.0.as_str(), g.execution.as_str(), g.run),
            ("a1", "exec_1", RunId(1))
        );
        c.use_for_call(Some(&cap)).unwrap();
        assert_eq!(c.use_for_call(Some(&cap)).unwrap_err(), Bad::TooManyCalls);
        c.say(
            "exec_1",
            vec!["told".into(), "told".into()],
            vec!["notice".into()],
        );
        c.gate("exec_1", &["two".into()]);
        c.gate("exec_1", &["two".into(), "closed".into()]);
        let said = c.revoke(&cap);
        assert_eq!(said.gate, vec!["two".to_string(), "closed".to_string()]);
        assert_eq!(said.told, vec!["told".to_string()]);
        assert_eq!(said.notices, vec!["notice".to_string()]);
        assert_eq!(c.use_for_call(Some(&cap)).unwrap_err(), Bad::Unknown);
        assert_eq!(c.use_for_call(None).unwrap_err(), Bad::Missing);
        assert_eq!(c.use_for_call(Some("forged")).unwrap_err(), Bad::Unknown);
        let short = c.issue(&a, "exec_2", RunId(1), Duration::from_millis(1), 2);
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(c.use_for_call(Some(&short)).unwrap_err(), Bad::Expired);
        assert!(new_execution_id().starts_with("exec_"));
    }

    #[test]
    fn each_capability_keeps_its_own_limit() {
        // specs/100 FR-008: a job's script may make more calls than a chat's.
        let c = Capabilities::default();
        let a = AgentId("a1".into());
        let chat = c.issue(&a, "exec_c", RunId(1), Duration::from_secs(30), 1);
        let job = c.issue(&a, "exec_j", RunId(2), Duration::from_secs(30), 3);
        c.use_for_call(Some(&chat)).unwrap();
        assert_eq!(c.use_for_call(Some(&chat)).unwrap_err(), Bad::TooManyCalls);
        for _ in 0..3 {
            c.use_for_call(Some(&job)).unwrap();
        }
        assert_eq!(c.use_for_call(Some(&job)).unwrap_err(), Bad::TooManyCalls);
    }
}
