//! Refusal alerts (specs/020 research.md R5, ADR 0026). The gateway can't
//! read the audit log, so it counts refusals as it writes them: the audit
//! module's tap sends each refused agent's name here. When one agent
//! reaches the threshold within its window, the operator's topic gets one
//! content-free push; at most one per agent per window. The counts live in
//! memory, bounded, and a restart resets them.

use crate::Gateway;
use crate::notify::Note;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The most agents counted at once; the oldest window goes first.
const MAX_AGENTS: usize = 1024;

struct Window {
    start: Instant,
    count: u32,
    pushed: bool,
}

/// Each agent's current window of refusals.
pub struct Windows {
    threshold: u32,
    length: Duration,
    by_agent: HashMap<String, Window>,
}

impl Windows {
    pub fn new(threshold: u32, length: Duration) -> Self {
        Windows {
            threshold,
            length,
            by_agent: HashMap::new(),
        }
    }

    /// Counts one refusal of `agent` at `now`; the count when a push is
    /// due, else `None`.
    pub fn note(&mut self, agent: &str, now: Instant) -> Option<u32> {
        if !self.by_agent.contains_key(agent) && self.by_agent.len() >= MAX_AGENTS {
            let oldest = self
                .by_agent
                .iter()
                .min_by_key(|(_, w)| w.start)
                .map(|(a, _)| a.clone());
            if let Some(a) = oldest {
                self.by_agent.remove(&a);
            }
        }
        let w = self.by_agent.entry(agent.to_string()).or_insert(Window {
            start: now,
            count: 0,
            pushed: false,
        });
        if now.duration_since(w.start) >= self.length {
            *w = Window {
                start: now,
                count: 0,
                pushed: false,
            };
        }
        w.count += 1;
        if w.count >= self.threshold && !w.pushed {
            w.pushed = true;
            return Some(w.count);
        }
        None
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.by_agent.len()
    }
}

/// The push: the agent and a count, nothing of the calls (constitution III,
/// VII), and no link.
pub fn note(topic: &str, agent: &str, count: u32, minutes: u32) -> Note {
    Note {
        topic: topic.into(),
        title: "sesh: repeated refusals".into(),
        message: format!(
            "{agent} was refused {count} times in {minutes} minutes; run `sesh audit --agent {agent} --outcome refused`"
        ),
        link: String::new(),
    }
}

/// Counts what the audit tap sends, and pushes when due. Runs until the
/// tap is gone.
pub async fn run(gw: Arc<Gateway>, mut refused: tokio::sync::mpsc::UnboundedReceiver<String>) {
    let a = &gw.settings.audit;
    let mut windows = Windows::new(
        a.alert_refusals,
        Duration::from_secs(u64::from(a.alert_window_minutes) * 60),
    );
    while let Some(agent) = refused.recv().await {
        if let Some(n) = windows.note(&agent, Instant::now()) {
            let n = note(&a.operator_topic, &agent, n, a.alert_window_minutes);
            if let Err(e) = gw.notifier.send(&n).await {
                // The refusals are audited all the same; the doctor still
                // counts them (spec edge case).
                tracing::warn!(agent, "couldn't send the refusal alert: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_push_per_agent_per_window_at_the_threshold() {
        let t0 = Instant::now();
        let hour = Duration::from_secs(3600);
        let mut w = Windows::new(3, hour);
        assert_eq!(w.note("alice", t0), None);
        assert_eq!(w.note("alice", t0), None);
        assert_eq!(w.note("bob", t0), None, "each agent counts alone");
        assert_eq!(w.note("alice", t0), Some(3), "the third pushes");
        assert_eq!(w.note("alice", t0), None, "once per window");
        assert_eq!(w.note("alice", t0 + hour / 2), None);
        // The next window counts afresh.
        let later = t0 + hour;
        assert_eq!(w.note("alice", later), None);
        assert_eq!(w.note("alice", later), None);
        assert_eq!(w.note("alice", later), Some(3));
        // Bounded: the oldest window goes first.
        let mut w = Windows::new(1000, hour);
        for i in 0..MAX_AGENTS + 10 {
            w.note(&format!("a{i}"), t0 + Duration::from_secs(i as u64));
        }
        assert_eq!(w.len(), MAX_AGENTS);
    }

    #[test]
    fn the_push_names_the_agent_and_count_only() {
        let n = note("sesh_operator", "alice", 10, 60);
        assert_eq!(n.topic, "sesh_operator");
        assert_eq!(
            n.message,
            "alice was refused 10 times in 60 minutes; run `sesh audit --agent alice --outcome refused`"
        );
        assert!(n.link.is_empty(), "no link");
    }
}
