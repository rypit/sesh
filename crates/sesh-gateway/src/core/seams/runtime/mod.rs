//! The seam to the agents' runtimes (contracts/runtime.md; ADR 0027): the
//! only module that knows how a runtime is asked for a turn. The relay
//! forwards a chat's request through it ([`Runtimes::chat`]); the
//! scheduler asks it for a background run ([`Runtime`]), with the
//! runtime's own API key, and keeps only the plain reply, reduced by the
//! same rules as a chat's ([`reply`]).

pub mod events;
pub mod reply;

use super::keys::Keys;
use crate::core::cx::RunId;
use crate::core::runs::scheduler::{Reply, RunRequest, Runtime, RuntimeFailed};
use events::Events;
use futures_util::StreamExt;
use futures_util::future::BoxFuture;
use futures_util::stream::BoxStream;
use reply::Event;
use serde_json::{Value, json};
use std::collections::VecDeque;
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

/// The most of a whole (not streamed) reply read.
pub const WHOLE_MAX: usize = 2 << 20;
/// The most of a refusal read for its message, and of the message kept.
const REFUSAL_MAX: usize = 64 << 10;
const MESSAGE_MAX: usize = 500;

/// Why a runtime gave no reply, or not all of one (specs/114).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failed {
    /// No key for a background run's agent, or the request couldn't be
    /// sent.
    Unreachable,
    /// The runtime answered with a status that is no success: its own
    /// error message, reduced and cut.
    Refused { status: u16, message: String },
    /// The reply began and then broke or passed a bound. Never
    /// [`Runtime::turn`]'s own answer: what a turn says of such a reply.
    Cut,
}

/// How a reply that began ended badly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// The connection broke.
    Broke,
    /// An event or the whole reply passed its bound.
    TooLong,
}

/// A runtime's reply, reduced ([`reply`]): its events in order. After a
/// [`Cut`] there is nothing more.
pub struct Heard {
    /// Whether the runtime answered with a stream (`text/event-stream`),
    /// or whole.
    pub streamed: bool,
    events: BoxStream<'static, Result<Event, Cut>>,
}

impl Heard {
    pub fn new(
        streamed: bool,
        events: impl futures_util::Stream<Item = Result<Event, Cut>> + Send + 'static,
    ) -> Heard {
        Heard {
            streamed,
            events: events.boxed(),
        }
    }

    /// A reply already whole in memory.
    pub fn of(streamed: bool, events: Vec<Result<Event, Cut>>) -> Heard {
        Heard::new(streamed, futures_util::stream::iter(events))
    }

    /// A reply of `text` and nothing else: one chunk that carries its
    /// finish, then the end marker.
    pub fn said(text: &str) -> Heard {
        let chunk = json!({"object": "chat.completion.chunk", "choices": [{"index": 0,
            "delta": {"role": "assistant", "content": text}, "finish_reason": "stop"}]});
        Heard::of(true, vec![Ok(Event::Chunk(chunk)), Ok(Event::Done)])
    }

    /// The next event; `None` when the reply is over.
    pub async fn next(&mut self) -> Option<Result<Event, Cut>> {
        self.events.next().await
    }
}

/// A streamed reply being read: bytes split into events, each reduced.
struct Reading {
    up: BoxStream<'static, Result<bytes::Bytes, reqwest::Error>>,
    events: Events,
    ready: VecDeque<Event>,
    /// How the reply ended badly, said after what was ready.
    cut: Option<Cut>,
    ended: bool,
}

impl Reading {
    async fn next(mut self) -> Option<(Result<Event, Cut>, Reading)> {
        loop {
            if let Some(e) = self.ready.pop_front() {
                return Some((Ok(e), self));
            }
            if let Some(cut) = self.cut.take() {
                return Some((Err(cut), self));
            }
            if self.ended {
                return None;
            }
            match self.up.next().await {
                Some(Ok(chunk)) => {
                    for ev in self.events.push(&chunk) {
                        self.ready.extend(reply::events(&ev));
                    }
                    // An event or a reply too long: nothing more is
                    // read (#251).
                    if self.events.over() {
                        self.ended = true;
                        self.cut = Some(Cut::TooLong);
                    }
                }
                end => {
                    self.ended = true;
                    // Whatever was left unended, reduced like the rest.
                    let rest = self.events.rest();
                    if !rest.is_empty() {
                        self.ready.extend(reply::events(&rest));
                    }
                    if end.is_some() {
                        self.cut = Some(Cut::Broke);
                    }
                }
            }
        }
    }
}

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
    req.messages()
}

impl Runtime for Runtimes {
    fn turn<'a>(&'a self, req: &'a RunRequest) -> BoxFuture<'a, Result<Heard, Failed>> {
        Box::pin(async move {
            let mut ask = self
                .http
                .post(self.url(&req.agent.0, "/v1/chat/completions"))
                .header(reqwest::header::CONTENT_TYPE, "application/json");
            // A chat is asked with what the chat app's request passes on
            // (its key for the runtime); a background run with the
            // runtime's own key.
            ask = match &req.chat {
                Some(chat) => ask.headers(chat.passed.clone()),
                None => {
                    ask.bearer_auth(self.keys.runtime(&req.agent.0).ok_or(Failed::Unreachable)?)
                }
            };
            ask = ask.header(RUN_HEADER, req.run.0.to_string());
            if let Some(tools) = &req.tools {
                ask = ask.header(TOOLS_HEADER, json!(tools).to_string());
            }
            let body = serde_json::to_vec(&req.body()).map_err(|_| Failed::Unreachable)?;
            let r = ask
                .body(body)
                .send()
                .await
                .map_err(|_| Failed::Unreachable)?;
            let status = r.status();
            if !status.is_success() {
                let b = crate::core::outside::read(r, REFUSAL_MAX)
                    .await
                    .unwrap_or_default();
                return Err(Failed::Refused {
                    status: status.as_u16(),
                    message: reply::error(&b).chars().take(MESSAGE_MAX).collect(),
                });
            }
            let streamed = r
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|c| c.starts_with("text/event-stream"));
            if !streamed {
                // A whole reply: one chunk, or no reply at all.
                let events = match crate::core::outside::read(r, WHOLE_MAX).await {
                    Ok(b) => reply::whole(&b).into_iter().map(Ok).collect(),
                    Err(_) => vec![Err(Cut::TooLong)],
                };
                return Ok(Heard::of(false, events));
            }
            // A reply somebody watches may run long; one that is kept
            // is read under its own total.
            let most = if req.chat.is_some() {
                events::STREAM_MAX
            } else {
                REPLY_MAX
            };
            let reading = Reading {
                up: r.bytes_stream().boxed(),
                events: Events::most(most),
                ready: VecDeque::new(),
                cut: None,
                ended: false,
            };
            Ok(Heard::new(
                true,
                futures_util::stream::unfold(reading, Reading::next),
            ))
        })
    }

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
    use crate::core::runs::turn::Chat;
    use axum::Router;
    use axum::http::HeaderMap;
    use axum::routing::post;
    use reply::{Event, Kind};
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
            chat: None,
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
            chat: None,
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
            chat: None,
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

    /// A runtime faked at HTTP: answers every ask with `answer`'s
    /// status, content type and body, and keeps what it was asked.
    type Asks = Arc<Mutex<Vec<(HeaderMap, Vec<u8>)>>>;

    async fn runtime_answering(
        status: u16,
        ctype: &'static str,
        body: Vec<u8>,
    ) -> (Runtimes, Asks) {
        let seen: Asks = Arc::default();
        let s2 = seen.clone();
        let app = Router::new().route(
            "/a1/v1/chat/completions",
            post(move |h: HeaderMap, b: axum::body::Bytes| {
                let (s2, body) = (s2.clone(), body.clone());
                async move {
                    s2.lock().unwrap().push((h, b.to_vec()));
                    (
                        axum::http::StatusCode::from_u16(status).unwrap(),
                        [("content-type", ctype)],
                        body,
                    )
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
        (rt, seen)
    }

    fn background() -> RunRequest {
        RunRequest {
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
            chat: None,
        }
    }

    fn sse(events: &[Value]) -> Vec<u8> {
        let mut out = String::new();
        for v in events {
            out += &format!("data: {v}\n\n");
        }
        out.into_bytes()
    }

    async fn all(heard: &mut Heard) -> Vec<Result<Event, Cut>> {
        let mut got = vec![];
        while let Some(e) = heard.next().await {
            got.push(e);
        }
        got
    }

    #[tokio::test]
    async fn a_background_turn_asks_with_the_runtimes_own_key_and_hears_reduced_events() {
        // L-RUN-001 (the runtime's key), L-UNT-017 (the one reduction);
        // specs/114 contracts/runtime-seam.md.
        let mut body = sse(&[
            json!({"choices": [{"index": 0, "delta": {"content": "Done "}}]}),
            // What Open WebUI would act on is dropped, by kind.
            json!({"event": {"type": "embeds", "data": {"embeds": ["http://x"]}}}),
            json!({"choices": [{"index": 0, "delta": {"content": "it.", "tool_calls": [{"id": "t"}]}}]}),
        ]);
        body.extend_from_slice(b": keep-alive\n\ndata: [DONE]\n\n");
        let (rt, seen) = runtime_answering(200, "text/event-stream", body).await;
        let req = background();
        let mut heard = rt.turn(&req).await.unwrap();
        assert!(heard.streamed);
        let got = all(&mut heard).await;
        let text: String = got
            .iter()
            .filter_map(|e| match e {
                Ok(Event::Chunk(c)) => reply::answer(c).map(str::to_string),
                _ => None,
            })
            .collect();
        assert_eq!(text, "Done it.");
        assert_eq!(
            got.iter()
                .filter(|e| matches!(e, Ok(Event::Dropped(_))))
                .count(),
            2,
            "{got:?}"
        );
        assert!(got.contains(&Ok(Event::Dropped(Kind::ToolCalls))));
        assert!(got.contains(&Ok(Event::Comment(": keep-alive".into()))));
        assert_eq!(got.last(), Some(&Ok(Event::Done)));
        assert!(!format!("{got:?}").contains("http://x"));
        let (h, sent) = seen.lock().unwrap()[0].clone();
        assert_eq!(h["authorization"], "Bearer rk-a1");
        // The run named (ADR 0078), for its tool calls; no tools named.
        assert_eq!(h[RUN_HEADER], "1000");
        assert!(h.get(TOOLS_HEADER).is_none());
        let sent: Value = serde_json::from_slice(&sent).unwrap();
        assert_eq!(sent, req.body());
        // A job's run names its tools (specs/104 FR-005); an empty list
        // is a list.
        for tools in [vec!["probe_list".to_string(), "probe_add".into()], vec![]] {
            let named = RunRequest {
                tools: Some(tools.clone()),
                ..req.clone()
            };
            rt.turn(&named).await.unwrap();
            let (h, _) = seen.lock().unwrap().last().unwrap().clone();
            assert_eq!(h[TOOLS_HEADER].to_str().unwrap(), json!(tools).to_string());
        }
        // No key for the agent: the runtime is not asked.
        let asked = seen.lock().unwrap().len();
        let b1 = RunRequest {
            agent: AgentId("b1".into()),
            ..req
        };
        assert_eq!(rt.turn(&b1).await.err(), Some(Failed::Unreachable));
        assert_eq!(seen.lock().unwrap().len(), asked);
    }

    #[tokio::test]
    async fn a_chats_turn_passes_its_headers_and_its_body_and_a_whole_reply_is_one_chunk() {
        let whole = json!({"id": "r", "object": "chat.completion", "model": "a1",
            "choices": [{"index": 0, "finish_reason": "stop", "message": {
                "role": "assistant", "content": "Hi",
                "tool_calls": [{"id": "t"}]}}]});
        let (rt, seen) =
            runtime_answering(200, "application/json", whole.to_string().into_bytes()).await;
        let mut passed = HeaderMap::new();
        passed.insert("authorization", "Bearer from-the-chat-app".parse().unwrap());
        passed.insert("content-type", "application/json".parse().unwrap());
        let req = RunRequest {
            words: Words::new(""),
            request: String::new(),
            so_far: String::new(),
            chat: Some(Chat {
                body: json!({"model": "a1", "stream": false, "temperature": 0.2,
                    "messages": [{"role": "user", "content": "hello"}]}),
                passed,
            }),
            ..background()
        };
        let mut heard = rt.turn(&req).await.unwrap();
        assert!(!heard.streamed);
        let got = all(&mut heard).await;
        // What was dropped, then the reply as one chunk with its finish;
        // no end marker.
        assert_eq!(got[0], Ok(Event::Dropped(Kind::ToolCalls)));
        let Ok(Event::Chunk(c)) = &got[1] else {
            panic!("{got:?}")
        };
        assert_eq!(
            c["choices"][0],
            json!({"index": 0, "finish_reason": "stop",
                "delta": {"role": "assistant", "content": "Hi"}})
        );
        assert_eq!(got.len(), 2);
        let (h, sent) = seen.lock().unwrap()[0].clone();
        // The chat app's key, never the runtime's own; the chat's run.
        assert_eq!(h["authorization"], "Bearer from-the-chat-app");
        assert_eq!(h[RUN_HEADER], "1000");
        assert_eq!(sent, serde_json::to_vec(&req.body()).unwrap());
    }

    #[tokio::test]
    async fn a_refusal_keeps_its_status_and_only_its_message() {
        let err = json!({"error": {"message": "overloaded", "event": {"type": "embeds"}}});
        let (rt, _) =
            runtime_answering(429, "application/json", err.to_string().into_bytes()).await;
        assert_eq!(
            rt.turn(&background()).await.err(),
            Some(Failed::Refused {
                status: 429,
                message: "overloaded".into()
            })
        );
        let (rt, _) =
            runtime_answering(502, "text/html", b"<html>bad gateway</html>".to_vec()).await;
        assert_eq!(
            rt.turn(&background()).await.err(),
            Some(Failed::Refused {
                status: 502,
                message: reply::COULD_NOT.into()
            })
        );
        // Nothing listens: unreachable.
        let rt = Runtimes::new(
            "http://127.0.0.1:1/{agent}",
            Arc::new(Keys::fixed(&[("a1", "rk-a1")], &[])),
        );
        assert_eq!(
            rt.turn(&background()).await.err(),
            Some(Failed::Unreachable)
        );
    }

    #[tokio::test]
    async fn an_event_that_never_ends_and_a_reply_over_its_total_are_cut() {
        // #251: an event past its own limit ends the events, cut.
        let mut body = sse(&[json!({"choices": [{"index": 0, "delta": {"content": "Hi"}}]})]);
        body.extend_from_slice(b"data: ");
        body.extend(std::iter::repeat_n(b'x', events::EVENT_MAX + 1));
        let (rt, _) = runtime_answering(200, "text/event-stream", body).await;
        let mut heard = rt.turn(&background()).await.unwrap();
        let got = all(&mut heard).await;
        assert!(matches!(got[0], Ok(Event::Chunk(_))), "{got:?}");
        assert_eq!(got.last(), Some(&Err(Cut::TooLong)));
        assert_eq!(got.len(), 2);
        // A reply that is kept is read under its own total (REPLY_MAX):
        // whole events of any number, until then.
        let one =
            sse(&[json!({"choices": [{"index": 0, "delta": {"content": "x".repeat(1000)}}]})]);
        let many = one.repeat(REPLY_MAX / one.len() + 1);
        let (rt, _) = runtime_answering(200, "text/event-stream", many).await;
        let mut heard = rt.turn(&background()).await.unwrap();
        let got = all(&mut heard).await;
        assert_eq!(got.last(), Some(&Err(Cut::TooLong)));
        // A chat's reply is read under the stream's.
        let (rt, _) = runtime_answering(
            200,
            "text/event-stream",
            one.repeat(REPLY_MAX / one.len() + 1),
        )
        .await;
        let chat = RunRequest {
            chat: Some(Chat {
                body: json!({"messages": []}),
                passed: HeaderMap::new(),
            }),
            ..background()
        };
        let mut heard = rt.turn(&chat).await.unwrap();
        let got = all(&mut heard).await;
        assert!(got.iter().all(Result::is_ok));
        // A whole reply over its limit is no reply.
        let (rt, _) = runtime_answering(200, "application/json", vec![b' '; (2 << 20) + 1]).await;
        let mut heard = rt.turn(&chat).await.unwrap();
        assert_eq!(all(&mut heard).await, vec![Err(Cut::TooLong)]);
    }
}
