//! The seam to the agents' runtimes (contracts/runtime.md; ADR 0027): the
//! only module that knows how a runtime is asked for a turn. The relay
//! forwards a chat's request through it ([`Runtimes::chat`]); the
//! scheduler asks it for a background run ([`Runtime`]), with the
//! runtime's own API key, and keeps only the plain reply, reduced by the
//! same rules as a chat's ([`crate::core::relay::reply`]).

use super::keys::Keys;
use crate::core::cx::RunId;
use crate::core::relay::Events;
use crate::core::relay::reply;
use crate::core::runs::scheduler::{Reply, RunRequest, Runtime, RuntimeFailed};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

/// The header that names the run a turn belongs to (ADR 0078): the
/// runtime sends it back on each of the turn's tool calls, so a call is
/// counted in its own run, never in a later one.
pub const RUN_HEADER: &str = "x-sesh-run";

/// The most of a background run's reply kept.
pub const RUN_TEXT_MAX: usize = 64 * 1024;
/// The most of a background run's streamed reply read: its events.
pub const REPLY_MAX: usize = 4 << 20;

/// The agents' runtimes: `upstream` with `{agent}` replaced.
pub struct Runtimes {
    upstream: String,
    keys: Arc<Keys>,
    http: reqwest::Client,
}

impl Runtimes {
    pub fn new(upstream: &str, keys: Arc<Keys>) -> Runtimes {
        Runtimes {
            upstream: upstream.trim_end_matches('/').to_string(),
            keys,
            http: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .no_proxy()
                .build()
                .unwrap_or_default(),
        }
    }

    fn url(&self, agent: &str, path: &str) -> String {
        format!("{}{path}", self.upstream.replace("{agent}", agent))
    }

    /// Forwards a chat's request, as the relay made it, with only the
    /// headers it passes on (the runtime's key from Open WebUI, the body's
    /// type, what it accepts) and the chat's run.
    pub async fn chat(
        &self,
        agent: &str,
        run: RunId,
        headers: reqwest::header::HeaderMap,
        body: Vec<u8>,
    ) -> Result<reqwest::Response, RuntimeFailed> {
        self.http
            .post(self.url(agent, "/v1/chat/completions"))
            .headers(headers)
            .header(RUN_HEADER, run.0.to_string())
            .body(body)
            .send()
            .await
            .map_err(|_| RuntimeFailed)
    }

    /// The runtime's model list, for Open WebUI: its status and at most
    /// 64 KiB of its body.
    pub async fn models(
        &self,
        agent: &str,
        headers: reqwest::header::HeaderMap,
    ) -> Result<(u16, Vec<u8>), RuntimeFailed> {
        let r = self
            .http
            .get(self.url(agent, "/v1/models"))
            .headers(headers)
            .send()
            .await
            .map_err(|_| RuntimeFailed)?;
        let status = r.status().as_u16();
        let body = crate::core::outside::read(r, 64 << 10)
            .await
            .map_err(|_| RuntimeFailed)?;
        Ok((status, body))
    }
}

/// The messages a background run's request carries, in order: the
/// identity block, the features' context, the fixed words, what was done
/// so far, the notices, then the stored request as the person's message.
pub fn run_messages(req: &RunRequest) -> Value {
    let mut m = vec![json!({"role": "system", "content": req.identity})];
    if !req.context.is_empty() {
        m.push(json!({"role": "system", "content": req.context}));
    }
    m.push(json!({"role": "system", "content": req.words.text()}));
    if !req.so_far.is_empty() {
        m.push(json!({"role": "system", "content": req.so_far}));
    }
    if !req.notices.is_empty() {
        let lines: Vec<String> = req
            .notices
            .iter()
            .map(|w| format!("- {}", w.text()))
            .collect();
        m.push(json!({"role": "system", "content": format!("Notices from the gateway:\n{}", lines.join("\n"))}));
    }
    let asked = if req.request.is_empty() {
        "Carry on.".to_string()
    } else {
        req.request.clone()
    };
    m.push(json!({"role": "user", "content": asked}));
    Value::Array(m)
}

impl Runtime for Runtimes {
    fn run<'a>(&'a self, req: &'a RunRequest) -> BoxFuture<'a, Result<Reply, RuntimeFailed>> {
        Box::pin(async move {
            let key = self.keys.runtime(&req.agent.0).ok_or(RuntimeFailed)?;
            let body = json!({"model": req.agent.0, "stream": true, "messages": run_messages(req)});
            let r = self
                .http
                .post(self.url(&req.agent.0, "/v1/chat/completions"))
                .bearer_auth(key)
                .header(RUN_HEADER, req.run.0.to_string())
                .json(&body)
                .send()
                .await
                .map_err(|_| RuntimeFailed)?;
            if !r.status().is_success() {
                return Err(RuntimeFailed);
            }
            // The whole reply, read under a limit: a background run's
            // reply is kept, not streamed to anyone.
            let raw = crate::core::outside::read(r, REPLY_MAX)
                .await
                .map_err(|_| RuntimeFailed)?;
            let mut events = Events::default();
            let mut text = String::new();
            let mut all = events.push(&raw);
            all.push(events.rest());
            for ev in all {
                if let (Some(ev), _) = reply::reduce_event(&ev)
                    && let Some(t) = reply::delta_text(&ev)
                {
                    text.push_str(&t);
                    if text.len() > RUN_TEXT_MAX {
                        return Err(RuntimeFailed);
                    }
                }
            }
            Ok(Reply { text })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cx::{AgentId, Owner, RunId};
    use crate::core::declare::Words;
    use axum::Router;
    use axum::http::HeaderMap;
    use axum::routing::post;
    use std::sync::Mutex;

    #[tokio::test]
    async fn a_background_run_asks_with_the_runtimes_own_key_and_keeps_the_plain_reply() {
        // L-RUN-001 (the runtime's key), L-UNT-017 (the same reduction)
        let seen: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
        let s2 = seen.clone();
        let app = Router::new().route(
            "/a1/v1/chat/completions",
            post(move |h: HeaderMap, axum::Json(b): axum::Json<Value>| {
                let s2 = s2.clone();
                async move {
                    let auth = h["authorization"].to_str().unwrap().to_string();
                    // The run named (ADR 0078), for its tool calls.
                    let run = h[RUN_HEADER].to_str().unwrap().to_string();
                    s2.lock().unwrap().push((format!("{auth} {run}"), b));
                    let ev = |v: Value| format!("data: {v}\n\n");
                    let mut out = ev(json!({"choices": [{"index": 0, "delta": {"content": "Done "}}]}));
                    // What Open WebUI would act on is dropped.
                    out += &ev(json!({"event": {"type": "embeds", "data": {"embeds": ["http://x"]}}}));
                    out += &ev(json!({"choices": [{"index": 0, "delta": {"content": "it.", "tool_calls": [{"id": "t"}]}}]}));
                    out += "data: [DONE]\n\n";
                    ([("content-type", "text/event-stream")], out)
                }
            }),
        );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await });
        let rt = Runtimes::new(
            &format!("{base}/{{agent}}"),
            Arc::new(Keys::fixed(&[("a1", "rk-a1")], &[])),
        );
        let req = RunRequest {
            run: RunId(1000),
            owner: Owner("ana".into()),
            agent: AgentId("a1".into()),
            identity: "IDENTITY".into(),
            words: Words::new("Do the schedule's work."),
            request: "check the ferry".into(),
            so_far: String::new(),
            notices: vec![],
            context: "CONTEXT".into(),
        };
        let reply = rt.run(&req).await.unwrap();
        assert_eq!(reply.text, "Done it.");
        let (auth, body) = seen.lock().unwrap()[0].clone();
        assert_eq!(auth, "Bearer rk-a1 1000");
        let m = body["messages"].as_array().unwrap();
        assert_eq!(m[0]["content"], "IDENTITY");
        assert_eq!(m[1]["content"], "CONTEXT");
        assert_eq!(m[2]["content"], "Do the schedule's work.");
        assert_eq!(
            m.last().unwrap(),
            &json!({"role": "user", "content": "check the ferry"})
        );
        // No key for the agent: the runtime is not asked.
        let req_b1 = RunRequest {
            agent: AgentId("b1".into()),
            ..req
        };
        assert!(rt.run(&req_b1).await.is_err());
        assert_eq!(seen.lock().unwrap().len(), 1);
    }
}
