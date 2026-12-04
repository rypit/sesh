//! specs/021 R1: an `execute` reply waits, after its script has finished,
//! for the person to decide the requests the script made.
//!
//! It wakes when the gateway's `decided` is notified (a decision, a
//! finished run, a sweep), and re-reads the store every couple of seconds
//! anyway, so a decision made by another process is still seen. It ends
//! when every request is settled, the wait passes, or `cancelled` resolves
//! (the MCP request was cancelled, FR-005).

use std::future::Future;
use std::time::Duration;

use tokio::sync::Notify;

use super::{Request, Store};

/// How often the store is re-read without a wake-up.
pub const REREAD: Duration = Duration::from_secs(2);

/// Decided and, if approved, carried out: nothing more will happen to it.
pub fn settled(r: &Request) -> bool {
    matches!(r.state.as_str(), "done" | "denied" | "expired")
}

/// Waits up to `limit` for each of `requests` to settle. Returns each as
/// last read; one whose read fails stays as it was. `on_settled` is called
/// once for each request as it settles. A zero `limit` returns at once.
pub async fn wait(
    store: &Store,
    decided: &Notify,
    requests: Vec<Request>,
    limit: Duration,
    cancelled: impl Future<Output = ()>,
    on_settled: impl FnMut(&Request),
) -> Vec<Request> {
    wait_every(
        store, decided, requests, limit, REREAD, cancelled, on_settled,
    )
    .await
}

async fn wait_every(
    store: &Store,
    decided: &Notify,
    mut requests: Vec<Request>,
    limit: Duration,
    reread: Duration,
    cancelled: impl Future<Output = ()>,
    mut on_settled: impl FnMut(&Request),
) -> Vec<Request> {
    if limit.is_zero() || requests.is_empty() {
        return requests;
    }
    let deadline = tokio::time::Instant::now() + limit;
    tokio::pin!(cancelled);
    loop {
        // Registered before the read, so a decision between the read and
        // the select still wakes us.
        let woken = decided.notified();
        tokio::pin!(woken);
        woken.as_mut().enable();
        for r in requests.iter_mut().filter(|r| !settled(r)) {
            if let Ok(Some(now)) = store.get(&r.id).await {
                *r = now;
                if settled(r) {
                    on_settled(r);
                }
            }
        }
        if requests.iter().all(settled) {
            return requests;
        }
        tokio::select! {
            _ = &mut woken => {}
            _ = tokio::time::sleep(reread) => {}
            _ = tokio::time::sleep_until(deadline) => return requests,
            _ = &mut cancelled => return requests,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approvals::{Outcome, now};
    use std::sync::Arc;
    use std::time::Instant;

    async fn store_with(ids: &[&str]) -> Store {
        let s = Store::memory();
        for id in ids {
            let mut r = Request::pending(id.to_string(), "a1", "testgate", "act", now());
            r.expires_at = now() + 900;
            s.insert(&r).await.unwrap();
        }
        s
    }

    async fn pending(s: &Store, ids: &[&str]) -> Vec<Request> {
        let mut v = vec![];
        for id in ids {
            v.push(s.get(id).await.unwrap().unwrap());
        }
        v
    }

    async fn run_done(s: &Store, id: &str) {
        assert!(s.start_run(id, now()).await.unwrap());
        let o = Outcome {
            kind: "done",
            text: "Done.".into(),
            result: Some(serde_json::json!({"ok": true})),
        };
        assert!(s.finish_run(id, &o, now() + 60).await.unwrap());
    }

    fn never() -> std::future::Pending<()> {
        std::future::pending()
    }

    #[tokio::test]
    async fn a_decision_during_the_wait_ends_it_with_the_outcome() {
        let s = Arc::new(store_with(&["r1"]).await);
        let n = Arc::new(Notify::new());
        let (s2, n2) = (s.clone(), n.clone());
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            run_done(&s2, "r1").await;
            n2.notify_waiters();
        });
        let t = Instant::now();
        let mut seen = vec![];
        let out = wait_every(
            &s,
            &n,
            pending(&s, &["r1"]).await,
            Duration::from_secs(10),
            Duration::from_secs(10),
            never(),
            |r| seen.push(r.id.clone()),
        )
        .await;
        assert!(t.elapsed() < Duration::from_secs(2), "woken, not timed out");
        assert_eq!(out[0].state, "done");
        assert_eq!(out[0].result, Some(serde_json::json!({"ok": true})));
        assert_eq!(seen, vec!["r1"]);
        assert!(
            out[0].delivered_at.is_none(),
            "the wait delivers nothing itself"
        );
    }

    #[tokio::test]
    async fn a_denial_ends_it() {
        let s = store_with(&["r1"]).await;
        s.transition(
            "r1",
            "pending",
            "denied",
            Some("denied by the person"),
            now(),
        )
        .await
        .unwrap();
        let out = wait(
            &s,
            &Notify::new(),
            pending(&s, &["r1"]).await,
            Duration::from_secs(5),
            never(),
            |_| {},
        )
        .await;
        assert_eq!(out[0].state, "denied");
    }

    #[tokio::test]
    async fn a_decision_made_elsewhere_is_seen_on_the_reread() {
        let s = Arc::new(store_with(&["r1"]).await);
        let s2 = s.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            run_done(&s2, "r1").await; // no notify
        });
        let out = wait_every(
            &s,
            &Notify::new(),
            pending(&s, &["r1"]).await,
            Duration::from_secs(10),
            Duration::from_millis(20),
            never(),
            |_| {},
        )
        .await;
        assert_eq!(out[0].state, "done");
    }

    #[tokio::test]
    async fn the_wait_passes_and_undecided_stay_pending() {
        let s = store_with(&["r1", "r2"]).await;
        run_done(&s, "r1").await;
        let t = Instant::now();
        let out = wait(
            &s,
            &Notify::new(),
            pending(&s, &["r1", "r2"]).await,
            Duration::from_millis(150),
            never(),
            |_| {},
        )
        .await;
        assert!(t.elapsed() >= Duration::from_millis(150));
        assert_eq!(out[0].state, "done");
        assert_eq!(out[1].state, "pending");
    }

    #[tokio::test]
    async fn running_is_not_settled() {
        let s = store_with(&["r1"]).await;
        assert!(s.start_run("r1", now()).await.unwrap());
        let out = wait(
            &s,
            &Notify::new(),
            pending(&s, &["r1"]).await,
            Duration::from_millis(50),
            never(),
            |_| {},
        )
        .await;
        assert_eq!(out[0].state, "running");
    }

    #[tokio::test]
    async fn cancellation_ends_it() {
        let s = store_with(&["r1"]).await;
        let t = Instant::now();
        let out = wait(
            &s,
            &Notify::new(),
            pending(&s, &["r1"]).await,
            Duration::from_secs(30),
            tokio::time::sleep(Duration::from_millis(30)),
            |_| {},
        )
        .await;
        assert!(t.elapsed() < Duration::from_secs(2));
        assert_eq!(out[0].state, "pending");
    }

    #[tokio::test]
    async fn a_zero_wait_returns_at_once_unread() {
        let s = store_with(&["r1"]).await;
        let before = pending(&s, &["r1"]).await;
        run_done(&s, "r1").await;
        let out = wait(&s, &Notify::new(), before, Duration::ZERO, never(), |_| {}).await;
        assert_eq!(out[0].state, "pending", "wait off: as today");
    }
}
