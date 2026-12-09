//! An agent's token on the agent port (L-ISO-014, L-ISO-016, L-AUD-032,
//! L-AUD-033): `Authorization: Bearer <token>`, compared by hash through
//! the directory, which rereads the agents file, so a removed agent is
//! refused at its next request. An unknown or missing token is 401, or
//! 429 once its source has failed too often in the window; a valid token
//! is always served. A window's first failure is audited on its own, the
//! rest as one count; no token is ever written.

use super::Surface;
use crate::core::audit::{Entry, Outcome as Logged, Who};
use crate::core::cx::AgentId;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::Response;
use serde_json::json;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The bearer token of a request, if any.
pub fn bearer(h: &axum::http::HeaderMap) -> Option<&str> {
    h.get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
}

/// A source's key: an IPv4 address, or an IPv6 /64.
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

/// The most sources tracked; the oldest window goes first.
const MAX_SOURCES: usize = 4096;

struct Source {
    start: Instant,
    failures: u32,
    unaudited: u32,
}

/// Failed agent logins per source, in windows.
pub struct LoginLimiter {
    per_window: u32,
    window: Duration,
    sources: Mutex<HashMap<String, Source>>,
}

/// What a failed login means.
#[derive(Debug, PartialEq, Eq)]
pub struct Failure {
    pub too_many: bool,
    /// The window's first: audited on its own.
    pub audit_this: bool,
    /// Windows' counts now due for the audit log.
    pub counts: Vec<(String, u32)>,
}

impl LoginLimiter {
    pub fn new(per_window: u32, window: Duration) -> LoginLimiter {
        LoginLimiter {
            per_window,
            window,
            sources: Mutex::default(),
        }
    }

    /// Counts one failed login from `source` at `now`.
    pub fn failed(&self, source: &str, now: Instant) -> Failure {
        let mut map = self.sources.lock().unwrap_or_else(|p| p.into_inner());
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

    /// Windows past their time: their counts, and they're dropped.
    pub fn sweep(&self, now: Instant) -> Vec<(String, u32)> {
        let mut map = self.sources.lock().unwrap_or_else(|p| p.into_inner());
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
        self.sources.lock().unwrap_or_else(|p| p.into_inner()).len()
    }
}

/// The row for failed logins from `source`.
pub fn failed_row(source: &str, count: Option<u32>, why: &str) -> Entry {
    let mut e = Entry::new(Who::Core, Logged::Refused);
    match count {
        Some(n) => {
            e.args = json!({"source": source, "count": n});
            e.reason = Some(format!("{n} more failed logins from {source}"));
        }
        None => {
            e.args = json!({"source": source});
            e.reason = Some(why.to_string());
        }
    }
    e
}

/// The agent port's check: a known token, or 401 (429 for a flood).
pub async fn require_agent(
    State(s): State<Arc<Surface>>,
    mut req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let token = bearer(req.headers());
    if let Some(agent) = token.and_then(|t| s.kernel.directory.agent_by_token(t)) {
        req.extensions_mut().insert(AgentId(agent.name));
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
    let f = s.logins.failed(&source, Instant::now());
    for (src, n) in f.counts {
        let _ = s.kernel.audit.write(&failed_row(&src, Some(n), why)).await;
    }
    if f.audit_this {
        let _ = s.kernel.audit.write(&failed_row(&source, None, why)).await;
    }
    Err(if f.too_many {
        StatusCode::TOO_MANY_REQUESTS
    } else {
        StatusCode::UNAUTHORIZED
    })
}

/// Writes each finished window's count: the supervisor runs it.
pub async fn sweep(s: &Surface) {
    for (source, n) in s.logins.sweep(Instant::now()) {
        let _ = s
            .kernel
            .audit
            .write(&failed_row(&source, Some(n), ""))
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_are_addresses_or_v6_slash_64s() {
        // L-ISO-016, L-AUD-032 (what a source is)
        assert_eq!(source_of("10.1.2.3".parse().unwrap()), "10.1.2.3");
        assert_eq!(source_of("::ffff:10.1.2.3".parse().unwrap()), "10.1.2.3");
        assert_eq!(
            source_of("2001:db8:1:2:aaaa::1".parse().unwrap()),
            source_of("2001:db8:1:2:bbbb::9".parse().unwrap()),
        );
    }

    #[test]
    fn a_flood_is_limited_and_logged_twice_a_window_at_most() {
        // L-AUD-032, L-AUD-033
        let t0 = Instant::now();
        let minute = Duration::from_secs(60);
        let l = LoginLimiter::new(20, minute);
        let (mut rows, mut limited) = (0, 0);
        for i in 0..1000 {
            let f = l.failed("10.0.0.9", t0 + Duration::from_millis(i));
            rows += usize::from(f.audit_this) + f.counts.len();
            limited += usize::from(f.too_many);
        }
        assert_eq!(rows, 1);
        assert_eq!(limited, 980);
        assert!(!l.failed("10.0.0.10", t0).too_many, "each source alone");
        let f = l.failed("10.0.0.9", t0 + minute);
        assert_eq!(f.counts, vec![("10.0.0.9".to_string(), 999)]);
        l.failed("10.0.0.9", t0 + minute);
        assert_eq!(l.sweep(t0 + minute * 2), vec![("10.0.0.9".to_string(), 1)]);
        // Bounded, and an evicted source's count is kept.
        let l = LoginLimiter::new(20, minute);
        l.failed("first", t0);
        l.failed("first", t0);
        let mut flushed = vec![];
        for i in 0..MAX_SOURCES + 5 {
            flushed.extend(
                l.failed(&format!("s{i}"), t0 + Duration::from_millis(i as u64 + 1))
                    .counts,
            );
        }
        assert_eq!(l.len(), MAX_SOURCES);
        assert!(flushed.contains(&("first".to_string(), 1)));
    }
}
