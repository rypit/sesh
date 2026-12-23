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

/// The header that names the only tools the runtime offers in a run, as
/// a JSON list (specs/104 FR-005); with no header it offers every tool.
pub const TOOLS_HEADER: &str = "x-sesh-tools";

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
/// identity block, the time, the features' context, the fixed words, the
/// notices (`effects::notices_block`, as a chat's request has them), then
/// the stored request as the person's message with what was
/// done so far after it, under the record's untrusted header. The time
/// and the record are no instructions: the runtime moves the time into
/// that message, and the system text stays the same from one sitting to
/// the next (specs/104 FR-007, FR-008).
pub fn run_messages(req: &RunRequest) -> Value {
    let mut m = vec![json!({"role": "system", "content": req.identity})];
    if !req.now.is_empty() {
        m.push(json!({"role": "system", "content": req.now}));
    }
    if !req.context.is_empty() {
        m.push(json!({"role": "system", "content": req.context}));
    }
    m.push(json!({"role": "system", "content": req.words.text()}));
    if let Some(told) = crate::core::effects::notices_block(&req.notices) {
        m.push(json!({"role": "system", "content": told}));
    }
    let mut asked = if req.request.is_empty() {
        "Carry on.".to_string()
    } else {
        req.request.clone()
    };
    if !req.so_far.is_empty() {
        asked = format!("{asked}\n\n{}", req.so_far);
    }
    m.push(json!({"role": "user", "content": asked}));
    Value::Array(m)
}

impl Runtime for Runtimes {
    fn run<'a>(&'a self, req: &'a RunRequest) -> BoxFuture<'a, Result<Reply, RuntimeFailed>> {
        Box::pin(async move {
            let key = self.keys.runtime(&req.agent.0).ok_or(RuntimeFailed)?;
            let body = json!({"model": req.agent.0, "stream": true, "messages": run_messages(req)});
            let mut ask = self
                .http
                .post(self.url(&req.agent.0, "/v1/chat/completions"))
                .bearer_auth(key)
                .header(RUN_HEADER, req.run.0.to_string());
            if let Some(tools) = &req.tools {
                ask = ask.header(TOOLS_HEADER, json!(tools).to_string());
            }
            let r = ask.json(&body).send().await.map_err(|_| RuntimeFailed)?;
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
            // Whole events of any length under the reply's limit; an
            // unended one past an event's own limit fails the run.
            if events.over() {
                return Err(RuntimeFailed);
            }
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
            so_far: "SO FAR".into(),
            notices: vec![],
            context: "CONTEXT".into(),
            tools: None,
            now: "Now: Tuesday.".into(),
        };
        let reply = rt.run(&req).await.unwrap();
        assert_eq!(reply.text, "Done it.");
        let (auth, body) = seen.lock().unwrap()[0].clone();
        assert_eq!(auth, "Bearer rk-a1 1000");
        let m = body["messages"].as_array().unwrap();
        assert_eq!(m[0]["content"], "IDENTITY");
        // The time apart from the block, for the runtime to move into the
        // user turn (specs/104 FR-007).
        assert_eq!(m[1]["content"], "Now: Tuesday.");
        assert_eq!(m[2]["content"], "CONTEXT");
        assert_eq!(m[3]["content"], "Do the schedule's work.");
        // What was done so far is the request's data, not instructions
        // (FR-008): no system message carries it.
        assert!(
            m.iter().all(
                |x| x["role"] != "system" || !x["content"].as_str().unwrap().contains("SO FAR")
            ),
            "{m:?}"
        );
        assert_eq!(
            m.last().unwrap(),
            &json!({"role": "user", "content": "check the ferry\n\nSO FAR"})
        );
        // No key for the agent: the runtime is not asked.
        let req_b1 = RunRequest {
            agent: AgentId("b1".into()),
            ..req
        };
        assert!(rt.run(&req_b1).await.is_err());
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_background_runs_request_carries_its_notices_under_the_gateways_heading() {
        // specs/111 FR-003, FR-009: the block a chat's request carries
        // too, from the one definition (`effects::notices_block`); with
        // no notice, no such message.
        let req = RunRequest {
            run: RunId(1000),
            owner: Owner("ana".into()),
            agent: AgentId("a1".into()),
            identity: "IDENTITY".into(),
            words: Words::new("Do the schedule's work."),
            request: "check the ferry".into(),
            so_far: String::new(),
            notices: vec![Words::new("First."), Words::new("Second.")],
            context: "CONTEXT".into(),
            tools: None,
            now: "Now: Tuesday.".into(),
        };
        let told = crate::core::effects::notices_block(&req.notices).unwrap();
        assert_eq!(told, "Notices from the gateway:\n- First.\n- Second.");
        assert_eq!(
            run_messages(&req),
            json!([
                {"role": "system", "content": "IDENTITY"},
                {"role": "system", "content": "Now: Tuesday."},
                {"role": "system", "content": "CONTEXT"},
                {"role": "system", "content": "Do the schedule's work."},
                {"role": "system", "content": told},
                {"role": "user", "content": "check the ferry"},
            ])
        );
        let none = RunRequest {
            notices: vec![],
            ..req
        };
        let m = run_messages(&none);
        assert_eq!(m.as_array().unwrap().len(), 5);
        assert!(!m.to_string().contains("Notices from the gateway"), "{m}");
    }

    #[tokio::test]
    async fn the_tools_header_goes_with_a_named_list() {
        // specs/104 FR-005: a job's run names its tools; any other run
        // names none, and the runtime offers every tool.
        let seen: Arc<Mutex<Vec<Option<String>>>> = Arc::default();
        let s2 = seen.clone();
        let app = Router::new().route(
            "/a1/v1/chat/completions",
            post(move |h: HeaderMap| {
                let s2 = s2.clone();
                async move {
                    let named = h.get(TOOLS_HEADER).map(|v| v.to_str().unwrap().to_string());
                    s2.lock().unwrap().push(named);
                    ([("content-type", "text/event-stream")], "data: [DONE]\n\n")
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
            identity: String::new(),
            words: Words::new("Do the step."),
            request: String::new(),
            so_far: String::new(),
            notices: vec![],
            context: String::new(),
            tools: Some(vec!["probe_list".into(), "probe_add".into()]),
            now: String::new(),
        };
        rt.run(&req).await.unwrap();
        let none = RunRequest {
            tools: Some(vec![]),
            ..req.clone()
        };
        rt.run(&none).await.unwrap();
        let all = RunRequest { tools: None, ..req };
        rt.run(&all).await.unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            vec![
                Some(r#"["probe_list","probe_add"]"#.to_string()),
                Some("[]".to_string()),
                None
            ]
        );
    }
}
