//! The seam to an agent's executor (contracts/executor.md; ADR 0004): the
//! only module that knows how a script is sent and its result read. The
//! executor is untrusted: the gateway keeps its own deadline, reads the
//! reply under a limit, and trusts nothing it says about the calls, which
//! reach the gateway's `/call` with the execution's capability.

use crate::core::outside;
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use sesh_core::ConnectorDescriptor;
use std::time::Duration;

/// The most of an executor's reply read: a result and its logs.
pub const REPLY_MAX: usize = 2 << 20;
/// Allowed beyond the deadline before the gateway gives up itself.
pub const GRACE: Duration = Duration::from_secs(5);

/// One script to run.
pub struct Script<'a> {
    pub execution: &'a str,
    pub capability: &'a str,
    pub code: &'a str,
    /// The features the script may call, as the executor's stubs.
    pub features: &'a [ConnectorDescriptor],
    pub deadline: Duration,
}

/// How a script ended, as the agent is told.
#[derive(Clone, Debug, PartialEq)]
pub enum Ran {
    Completed { result: Value, logs: Value },
    Error { error: String, logs: Value },
    Timeout,
}

/// An agent's executor.
pub trait Executor: Send + Sync {
    fn run<'a>(&'a self, agent: &'a str, s: &'a Script<'a>) -> BoxFuture<'a, Ran>;
    /// The executor's address for `agent`: the only peer `/call` accepts.
    fn host(&self, agent: &str) -> Option<String>;
}

/// The executors over HTTP: `url` with `{agent}` replaced.
pub struct Executors {
    url: String,
    http: reqwest::Client,
}

impl Executors {
    pub fn new(url: &str) -> Executors {
        Executors {
            url: url.trim_end_matches('/').to_string(),
            http: reqwest::Client::builder()
                .no_proxy()
                .build()
                .unwrap_or_default(),
        }
    }

    fn url_for(&self, agent: &str) -> String {
        self.url.replace("{agent}", agent)
    }
}

/// What an executor's reply says.
pub fn interpret(v: &Value) -> Ran {
    let logs = v.get("logs").cloned().unwrap_or(json!([]));
    match v["status"].as_str() {
        Some("completed") => Ran::Completed {
            result: v.get("result").cloned().unwrap_or(Value::Null),
            logs,
        },
        Some("error") => Ran::Error {
            error: v["error"]
                .as_str()
                .unwrap_or("script failed")
                .chars()
                .take(2000)
                .collect(),
            logs,
        },
        _ => Ran::Error {
            error: "the executor sent an unreadable reply".into(),
            logs: json!([]),
        },
    }
}

impl Executor for Executors {
    fn run<'a>(&'a self, agent: &'a str, s: &'a Script<'a>) -> BoxFuture<'a, Ran> {
        Box::pin(async move {
            let body = json!({
                "execution": s.execution,
                "capability": s.capability,
                "deadline_ms": s.deadline.as_millis() as u64,
                "code": s.code,
                "connectors": s.features,
            });
            let resp = self
                .http
                .post(format!("{}/execute", self.url_for(agent)))
                .timeout(s.deadline + GRACE)
                .json(&body)
                .send()
                .await;
            let resp = match resp {
                Ok(r) => r,
                Err(e) if e.is_timeout() => return Ran::Timeout,
                Err(_) => {
                    return Ran::Error {
                        error: "the executor is unavailable; try again".into(),
                        logs: json!([]),
                    };
                }
            };
            if resp.status().as_u16() == 504 {
                return Ran::Timeout;
            }
            match outside::read_json(resp, REPLY_MAX).await {
                Ok(v) => interpret(&v),
                Err(_) => Ran::Error {
                    error: "the executor's reply was unreadable or over its limit".into(),
                    logs: json!([]),
                },
            }
        })
    }

    fn host(&self, agent: &str) -> Option<String> {
        let u = url::Url::parse(&self.url_for(agent)).ok()?;
        Some(
            u.host_str()?
                .trim_start_matches('[')
                .trim_end_matches(']')
                .to_string(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_status_is_read_and_anything_else_is_an_error() {
        assert!(matches!(
            interpret(&json!({"status": "completed", "result": 1})),
            Ran::Completed { .. }
        ));
        assert!(matches!(
            interpret(&json!({"status": "error", "error": "x"})),
            Ran::Error { .. }
        ));
        // A paused script is no approval: the gateway decides those.
        assert!(matches!(
            interpret(&json!({"status": "paused"})),
            Ran::Error { .. }
        ));
        assert!(matches!(interpret(&json!("nonsense")), Ran::Error { .. }));
        let e = Executors::new("http://executor-{agent}:8000");
        assert_eq!(e.host("a1").as_deref(), Some("executor-a1"));
    }

    #[tokio::test]
    async fn a_script_goes_to_its_agents_executor_and_a_big_reply_is_refused() {
        use axum::Router;
        use axum::routing::post;
        let app = Router::new()
            .route(
                "/a1/execute",
                post(|axum::Json(b): axum::Json<Value>| async move {
                    axum::Json(json!({"status": "completed", "result": b["code"], "logs": []}))
                }),
            )
            .route(
                "/big/execute",
                post(|| async { "x".repeat(REPLY_MAX + 10) }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await });
        let ex = Executors::new(&format!("{base}/{{agent}}"));
        let s = Script {
            execution: "exec_1",
            capability: "cap",
            code: "async () => 1",
            features: &[],
            deadline: Duration::from_secs(5),
        };
        assert_eq!(
            ex.run("a1", &s).await,
            Ran::Completed {
                result: json!("async () => 1"),
                logs: json!([])
            }
        );
        assert!(matches!(ex.run("big", &s).await, Ran::Error { .. }));
    }
}
