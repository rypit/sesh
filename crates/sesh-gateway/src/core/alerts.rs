//! The operator's refusal alert (specs/020 research.md R5, ADR 0026;
//! L-AUD-034, L-CNT-008). The gateway can't read the audit log, so the
//! audit writer counts refusals as it writes them: each row refusing a
//! real agent (`Who::Agent`) counts for that agent. When one agent
//! reaches the threshold within its window, the operator's own topic gets
//! one push naming the agent, the count and the window, with no link and
//! nothing of a call; at most one an agent a window. The counts are in
//! memory and bounded; a restart resets them.

use super::seams::ntfy::{Message, Publish};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The most agents counted at once; the oldest window goes first.
const MAX_AGENTS: usize = 1024;

struct Window {
    start: Instant,
    count: u32,
    pushed: bool,
}

/// Each agent's current window of refusals.
struct Windows {
    threshold: u32,
    length: Duration,
    by_agent: HashMap<String, Window>,
}

impl Windows {
    fn new(threshold: u32, length: Duration) -> Self {
        Windows {
            threshold: threshold.max(1),
            length: length.max(Duration::from_secs(60)),
            by_agent: HashMap::new(),
        }
    }

    /// One more refusal of `agent`: the count, when it is the one that
    /// reaches the threshold in this window.
    fn note(&mut self, agent: &str, now: Instant) -> Option<u32> {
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
}

/// The alert: its windows, where it goes, and how it is sent.
pub struct Alerts {
    windows: Mutex<Windows>,
    minutes: u32,
    topic: String,
    publish: Arc<dyn Publish>,
}

impl Alerts {
    /// `threshold` refusals of one agent in `minutes` push one alert to
    /// `topic` (the operator's own); neither is ever zero.
    pub fn new(threshold: u32, minutes: u32, topic: &str, publish: Arc<dyn Publish>) -> Alerts {
        let minutes = minutes.max(1);
        Alerts {
            windows: Mutex::new(Windows::new(
                threshold,
                Duration::from_secs(u64::from(minutes) * 60),
            )),
            minutes,
            topic: topic.to_string(),
            publish,
        }
    }

    /// A refusal of `agent` was written: its alert, if this one reaches
    /// the threshold, is sent on its own (a slow ntfy holds no write).
    pub(in crate::core) fn refused(&self, agent: &str) {
        let n = self
            .windows
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .note(agent, Instant::now());
        if let Some(n) = n {
            let m = message(&self.topic, agent, n, self.minutes);
            let publish = self.publish.clone();
            tokio::spawn(async move {
                if publish.publish(&m).await.is_err() {
                    tracing::warn!("the refusal alert couldn't be sent");
                }
            });
        }
    }
}

/// The push: the agent's id, the count and the window; no link.
fn message(topic: &str, agent: &str, count: u32, minutes: u32) -> Message {
    Message {
        topic: topic.into(),
        title: "sesh: repeated refusals".into(),
        message: format!(
            "{agent} was refused {count} times in {minutes} minutes; run `sesh audit --agent {agent} --outcome refused`"
        ),
        link: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::audit::{Audit, Entry, Outcome, Who};
    use crate::core::effects::NotifyDown;
    use crate::core::testing::world::A1;
    use futures_util::future::BoxFuture;

    #[test]
    fn one_push_per_agent_per_window_at_the_threshold() {
        // L-AUD-034
        let t0 = Instant::now();
        let hour = Duration::from_secs(3600);
        let mut w = Windows::new(3, hour);
        assert_eq!(w.note("alice", t0), None);
        assert_eq!(w.note("alice", t0), None);
        assert_eq!(w.note("bob", t0), None, "each agent counts alone");
        assert_eq!(w.note("alice", t0), Some(3), "the third pushes");
        assert_eq!(w.note("alice", t0), None, "once a window");
        assert_eq!(w.note("alice", t0 + hour / 2), None);
        let later = t0 + hour;
        assert_eq!(w.note("alice", later), None);
        assert_eq!(w.note("alice", later), None);
        assert_eq!(
            w.note("alice", later),
            Some(3),
            "the next window counts afresh"
        );
        let mut w = Windows::new(1000, hour);
        for i in 0..MAX_AGENTS + 10 {
            w.note(&format!("a{i}"), t0 + Duration::from_secs(i as u64));
        }
        assert_eq!(w.by_agent.len(), MAX_AGENTS, "bounded: the oldest goes");
        let mut zero = Windows::new(0, Duration::ZERO);
        assert_eq!(zero.note("a", t0), Some(1), "never a zero threshold");
    }

    #[test]
    fn the_push_names_the_agent_and_the_count_only() {
        // L-CNT-008
        let m = message("sesh_operator", "alice", 10, 60);
        assert_eq!(m.topic, "sesh_operator");
        assert_eq!(
            m.message,
            "alice was refused 10 times in 60 minutes; run `sesh audit --agent alice --outcome refused`"
        );
        assert!(m.link.is_empty(), "no link");
    }

    #[derive(Default)]
    struct Kept(Mutex<Vec<Message>>);

    impl Publish for Kept {
        fn publish<'a>(&'a self, m: &'a Message) -> BoxFuture<'a, Result<(), NotifyDown>> {
            Box::pin(async move {
                self.0.lock().unwrap().push(m.clone());
                Ok(())
            })
        }
    }

    #[tokio::test]
    async fn only_a_real_agents_refusals_count_and_the_operator_alone_is_told() {
        // L-AUD-034 (the audit writer counts; the operator's topic only)
        let db = crate::core::testing::with_schemas(&[&crate::core::tables::SCHEMA]).await;
        let kept = Arc::new(Kept::default());
        let audit = Audit::new(db.audit.clone()).with_alerts(Arc::new(Alerts::new(
            2,
            60,
            "sesh_operator",
            kept.clone(),
        )));
        let refused = |who: Who| Entry::new(who, Outcome::Refused);
        for e in [
            refused(Who::Core),
            refused(Who::Operator),
            refused(Who::Person),
            Entry::new(Who::Agent(A1.into()), Outcome::Allowed),
            refused(Who::Agent(A1.into())),
        ] {
            audit.write(&e).await.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(kept.0.lock().unwrap().is_empty());
        audit.write(&refused(Who::Agent(A1.into()))).await.unwrap();
        audit.write(&refused(Who::Agent(A1.into()))).await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        let got = kept.0.lock().unwrap().clone();
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].topic, "sesh_operator");
        assert!(
            got[0]
                .message
                .starts_with(&format!("{A1} was refused 2 times"))
        );
    }
}
