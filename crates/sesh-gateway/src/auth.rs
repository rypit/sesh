//! Agent-facing auth: `Authorization: Bearer <token>`, compared by hash.
//! Unknown or missing tokens get 401 before any MCP processing, or 429
//! once their source has failed too often (specs/020 R6); failures are
//! audited: a window's first on its own, the rest as one count.

use crate::Gateway;
use crate::audit::Entry;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::Response;
use serde_json::json;
use sesh_core::util::Locked;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The authenticated agent, placed in request extensions for the MCP handler.
#[derive(Clone, Debug)]
pub struct AgentName(pub String);

/// The token in an `Authorization: Bearer …` header, if any: the one parse
/// for the agent listener and the admin API.
pub fn bearer(h: &axum::http::HeaderMap) -> Option<&str> {
    h.get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
}

/// What the agent listener's auth needs: the gateway, and the failed-login
/// limiter (specs/020 R6).
#[derive(Clone)]
pub struct AgentAuth {
    pub gw: Arc<Gateway>,
    pub logins: Arc<LoginLimiter>,
}

pub async fn require_agent(
    State(a): State<AgentAuth>,
    mut req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let token = bearer(req.headers());
    // The token first, always: a valid one is never refused for its
    // source's failures (specs/020 FR-018).
    if let Some(agent) = token.and_then(|t| a.gw.agents.by_token(t)) {
        req.extensions_mut().insert(AgentName(agent.name));
        return Ok(next.run(req).await);
    }
    let peer = req
        .extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map(|c| c.0.ip());
    let source = peer.map_or_else(|| "unknown".to_string(), source_of);
    let why = if token.is_some() {
        "unknown token"
    } else {
        "missing token"
    };
    let f = a.logins.failed(&source, Instant::now());
    for (src, n) in f.counts {
        let _ = a.gw.audit.write(&aggregate(&src, n)).await;
    }
    if f.audit_this {
        let _ =
            a.gw.audit
                .write(&Entry {
                    agent: "unknown".into(),
                    execution: None,
                    connector: None,
                    method: None,
                    args_summary: json!({"source": source}),
                    outcome: "refused",
                    reason: Some(why.into()),
                    call_id: None,
                })
                .await;
    }
    Err(if f.too_many {
        StatusCode::TOO_MANY_REQUESTS
    } else {
        StatusCode::UNAUTHORIZED
    })
}

/// A source's key: an IPv4 address, or an IPv6 /64 (so one host can't
/// rotate through its range).
pub fn source_of(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => v4.to_string(),
            None => {
                let s = v6.segments();
                let net = std::net::Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0);
                format!("{net}/64")
            }
        },
    }
}

/// The row for `n` failed logins from `source` after the window's first.
pub fn aggregate(source: &str, n: u32) -> Entry {
    Entry {
        agent: "unknown".into(),
        execution: None,
        connector: None,
        method: None,
        args_summary: json!({"source": source, "count": n}),
        outcome: "refused",
        reason: Some(format!("{n} more failed logins from {source}")),
        call_id: None,
    }
}

/// The most sources the limiter tracks; the oldest window goes first.
const MAX_SOURCES: usize = 4096;

struct Source {
    start: Instant,
    failures: u32,
    /// Failures after the first, not yet in the log.
    unaudited: u32,
}

/// Failed agent logins per source, in one-minute windows (specs/020 R6).
pub struct LoginLimiter {
    per_window: u32,
    window: Duration,
    sources: Mutex<HashMap<String, Source>>,
}

/// What a failed login means: whether it's over the limit, whether to log
/// it on its own (a window's first), and windows' counts now due.
#[derive(Debug, PartialEq)]
pub struct Failure {
    pub too_many: bool,
    pub audit_this: bool,
    pub counts: Vec<(String, u32)>,
}

impl LoginLimiter {
    pub fn new(per_window: u32, window: Duration) -> Self {
        LoginLimiter {
            per_window,
            window,
            sources: Mutex::default(),
        }
    }

    /// Counts one failed login from `source` at `now`.
    pub fn failed(&self, source: &str, now: Instant) -> Failure {
        let mut map = self.sources.locked();
        let mut counts = vec![];
        if !map.contains_key(source)
            && map.len() >= MAX_SOURCES
            && let Some(oldest) = map
                .iter()
                .min_by_key(|(_, s)| s.start)
                .map(|(k, _)| k.clone())
            && let Some(s) = map.remove(&oldest)
            && s.unaudited > 0
        {
            counts.push((oldest, s.unaudited));
        }
        let s = map.entry(source.to_string()).or_insert(Source {
            start: now,
            failures: 0,
            unaudited: 0,
        });
        if now.duration_since(s.start) >= self.window {
            if s.unaudited > 0 {
                counts.push((source.to_string(), s.unaudited));
            }
            *s = Source {
                start: now,
                failures: 0,
                unaudited: 0,
            };
        }
        s.failures += 1;
        let audit_this = s.failures == 1;
        if !audit_this {
            s.unaudited += 1;
        }
        Failure {
            too_many: s.failures > self.per_window,
            audit_this,
            counts,
        }
    }

    /// Windows past their minute: their counts, and they're dropped.
    pub fn sweep(&self, now: Instant) -> Vec<(String, u32)> {
        let mut map = self.sources.locked();
        let mut counts = vec![];
        map.retain(|k, s| {
            let done = now.duration_since(s.start) >= self.window;
            if done && s.unaudited > 0 {
                counts.push((k.clone(), s.unaudited));
            }
            !done
        });
        counts
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.sources.locked().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_are_addresses_or_v6_slash_64s() {
        assert_eq!(source_of("10.1.2.3".parse().unwrap()), "10.1.2.3");
        assert_eq!(source_of("::ffff:10.1.2.3".parse().unwrap()), "10.1.2.3");
        assert_eq!(
            source_of("2001:db8:1:2:aaaa::1".parse().unwrap()),
            "2001:db8:1:2::/64"
        );
        assert_eq!(
            source_of("2001:db8:1:2:bbbb::9".parse().unwrap()),
            source_of("2001:db8:1:2:aaaa::1".parse().unwrap()),
            "one host's range is one source"
        );
    }

    #[test]
    fn a_flood_is_limited_and_logged_twice_a_minute_at_most() {
        let t0 = Instant::now();
        let minute = Duration::from_secs(60);
        let l = LoginLimiter::new(20, minute);
        let mut rows = 0;
        let mut limited = 0;
        for i in 0..1000 {
            let f = l.failed("10.0.0.9", t0 + Duration::from_millis(i));
            rows += usize::from(f.audit_this) + f.counts.len();
            limited += usize::from(f.too_many);
        }
        assert_eq!(rows, 1, "only the first, so far");
        assert_eq!(limited, 980, "over 20: 429");
        // Another source is its own.
        assert!(!l.failed("10.0.0.10", t0).too_many);
        // The window ends: its count, then afresh.
        let f = l.failed("10.0.0.9", t0 + minute);
        assert_eq!(f.counts, vec![("10.0.0.9".to_string(), 999)]);
        assert!(f.audit_this && !f.too_many);
        // A sweep collects a finished window's count.
        l.failed("10.0.0.9", t0 + minute);
        assert_eq!(l.sweep(t0 + minute * 2), vec![("10.0.0.9".to_string(), 1)]);
        assert!(l.sweep(t0 + minute * 2).is_empty(), "once");
        let e = aggregate("10.0.0.9", 999);
        assert_eq!(
            e.reason.as_deref(),
            Some("999 more failed logins from 10.0.0.9")
        );
        assert_eq!(e.args_summary["count"], 999);
    }

    #[test]
    fn the_limiter_is_bounded_and_eviction_keeps_counts() {
        let t0 = Instant::now();
        let l = LoginLimiter::new(20, Duration::from_secs(60));
        l.failed("first", t0);
        l.failed("first", t0);
        let mut flushed = vec![];
        for i in 0..MAX_SOURCES + 5 {
            let f = l.failed(&format!("s{i}"), t0 + Duration::from_millis(i as u64 + 1));
            flushed.extend(f.counts);
        }
        assert_eq!(l.len(), MAX_SOURCES);
        assert!(flushed.contains(&("first".to_string(), 1)), "{flushed:?}");
    }
}
