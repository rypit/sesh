//! The agent's MCP tools (contracts/mcp.md; ADR 0043 d3): `execute`,
//! `search` and `describe`, on the agent port, for the agent its token
//! named. Nothing in a request can change which agent, owner or run.
//!
//! `execute` runs one script in the agent's run in progress: its
//! execution gets a capability bound to that run, the executor runs it
//! with stubs for the offered tools, and every call comes back through
//! `/call` and the kernel. A gated call holds there (`Settings::hold`);
//! answered meanwhile it returns the outcome, otherwise the call's result
//! says the person is being asked. The reply is the script's outcome,
//! under the untrusted header, with the core's words about what it did
//! with the calls' effects (`told`) and the agent's notices. A client
//! that takes URL elicitation is pointed at each new ask's status page
//! while the script runs; its answer is ignored, and form mode is never
//! sent. A cancelled request stops waiting at once.

use super::caps::new_execution_id;
use super::{Surface, UNTRUSTED_HEADER, cap_text, describe, search};
use crate::core::cx::AgentId;
use crate::core::effects::DeliveryKind;
use crate::core::seams::executor::{GRACE, Ran, Script};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

/// The MCP server: one per session, all sharing the surface.
#[derive(Clone)]
pub struct Tools {
    pub surface: Arc<Surface>,
}

fn schema_obj(v: Value) -> Arc<JsonObject> {
    Arc::new(serde_json::from_value(v).unwrap_or_default())
}

/// The three tools.
pub fn tool_list() -> Vec<Tool> {
    vec![
        Tool::new(
            "execute",
            "Run a JavaScript async arrow function that calls your tools (each feature is a global, e.g. `await weather.forecast({})`). Use `search` and `describe` first to learn them. Returns the function's result and console output.",
            schema_obj(
                json!({"type": "object", "required": ["code"], "properties": {
                "code": {"type": "string", "description": "e.g. async () => { return await weather.forecast({}); }"}}}),
            ),
        ),
        Tool::new(
            "search",
            "Find the tools available to you by keyword.",
            schema_obj(
                json!({"type": "object", "required": ["query"], "properties": {"query": {"type": "string"}}}),
            ),
        ),
        Tool::new(
            "describe",
            "Get TypeScript declarations for a feature (e.g. \"weather\") or one tool (e.g. \"weather.forecast\").",
            schema_obj(
                json!({"type": "object", "required": ["target"], "properties": {"target": {"type": "string"}}}),
            ),
        ),
    ]
}

fn text(s: String, is_error: bool) -> CallToolResponse {
    let content = vec![ContentBlock::text(s)];
    CallToolResponse::Complete(if is_error {
        CallToolResult::error(content)
    } else {
        CallToolResult::success(content)
    })
}

/// What a reply does for the client while the script runs: points it at
/// a new ask's status page, and says when one is decided.
pub trait Courtesy: Send + Sync {
    fn waiting(&self, _ask: &str, _call: &str) {}
    fn settled(&self, _ask: &str) {}
}

/// No courtesy.
pub struct Plain;
impl Courtesy for Plain {}

/// URL-mode elicitation, to a client that declared it.
pub struct Elicit {
    peer: rmcp::Peer<RoleServer>,
    base: String,
    open: std::sync::Mutex<Vec<tokio::task::AbortHandle>>,
}

impl Elicit {
    fn takes_url(&self) -> bool {
        self.peer
            .supported_elicitation_modes()
            .contains(&rmcp::service::ElicitationMode::Url)
    }
}

impl Courtesy for Elicit {
    fn waiting(&self, ask: &str, call: &str) {
        if !self.takes_url() || self.base.is_empty() {
            return;
        }
        let params = rmcp::model::ElicitRequestParams::UrlElicitationParams {
            meta: None,
            message: format!("{call} is waiting for your owner's answer, on their card or phone"),
            url: format!("{}/status/{ask}", self.base.trim_end_matches('/')),
            elicitation_id: ask.to_string(),
        };
        let peer = self.peer.clone();
        let task = tokio::spawn(async move {
            // Its answer decides nothing.
            let _ = peer
                .create_elicitation_with_timeout(params, Some(Duration::from_secs(300)))
                .await;
        });
        self.open
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(task.abort_handle());
    }

    fn settled(&self, ask: &str) {
        if !self.takes_url() {
            return;
        }
        let note = rmcp::model::ServerNotification::CustomNotification(
            rmcp::model::CustomNotification::new(
                "notifications/elicitation/complete",
                Some(json!({"elicitationId": ask})),
            ),
        );
        let peer = self.peer.clone();
        tokio::spawn(async move {
            let _ = peer.send_notification(note).await;
        });
    }
}

impl Drop for Elicit {
    fn drop(&mut self) {
        for t in self
            .open
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .drain(..)
        {
            t.abort();
        }
    }
}

impl Surface {
    /// Runs `code` for `agent` in its run in progress: whether the reply
    /// is an error, and the reply.
    pub async fn execute(
        &self,
        agent: &AgentId,
        code: &str,
        cancelled: impl std::future::Future<Output = ()>,
        courtesy: &dyn Courtesy,
    ) -> (bool, String) {
        let k = &self.kernel;
        let Some(record) = k.directory.agent(&agent.0) else {
            return (true, "this agent no longer exists".into());
        };
        let Some(run) = k.run_in_progress(agent).await else {
            return (
                true,
                "no run in progress for this agent; nothing was run".into(),
            );
        };
        let features = self.offered(&record, Some(&run));
        let execution = new_execution_id();
        let deadline = self.settings.deadline + k.settings.hold;
        let cap = self.caps.issue(agent, &execution, run.id, deadline + GRACE);
        let script = Script {
            execution: &execution,
            capability: &cap,
            code,
            features: &features,
            deadline,
        };
        // While the script runs: each ask it makes is pointed at.
        let ran = {
            let go = self.executor.run(&agent.0, &script);
            tokio::pin!(go);
            tokio::pin!(cancelled);
            let mut asked: Vec<String> = vec![];
            loop {
                let woken = k.delivered.notified();
                tokio::select! {
                    r = &mut go => break Some(r),
                    () = &mut cancelled => break None,
                    () = woken => {}
                    () = tokio::time::sleep(Duration::from_millis(500)) => {}
                }
                for d in k.deliveries(&run.owner, run.id).await {
                    if d.kind == DeliveryKind::Ask && !asked.contains(&d.key) {
                        asked.push(d.key.clone());
                        courtesy.waiting(&d.key, &d.feature);
                    }
                }
            }
        };
        let said = self.caps.revoke(&cap);
        let Some(ran) = ran else {
            return (
                true,
                "the request was cancelled; the script was stopped".into(),
            );
        };
        for d in k.deliveries(&run.owner, run.id).await {
            if d.kind == DeliveryKind::Ask
                && k.ask_state(&run.owner, &d.key)
                    .await
                    .is_some_and(|s| s != "pending")
            {
                courtesy.settled(&d.key);
            }
        }
        let (is_error, mut body) = match ran {
            Ran::Completed { result, logs } => (
                false,
                json!({"status": "completed", "result": result, "logs": logs}),
            ),
            Ran::Error { error, logs } => (
                true,
                json!({"status": "error", "error": error, "logs": logs}),
            ),
            Ran::Timeout => (
                true,
                json!({"status": "timeout", "error": format!(
                    "the script ran past its {} s deadline and was stopped", deadline.as_secs())}),
            ),
        };
        if !said.told.is_empty() {
            body["told"] = json!(said.told);
        }
        let mut notices = said.notices;
        notices.extend(k.notices(&run.owner, agent).await.iter().map(|w| w.text()));
        if !notices.is_empty() {
            body["notices"] = json!(notices);
        }
        (
            is_error,
            cap_text(
                format!("{UNTRUSTED_HEADER}\n{body}"),
                self.settings.max_result_bytes,
            ),
        )
    }
}

impl crate::core::kernel::Kernel {
    /// An ask's state, for its owner.
    pub(in crate::core) async fn ask_state(
        &self,
        owner: &crate::core::cx::Owner,
        id: &str,
    ) -> Option<String> {
        let id = id.to_string();
        self.in_tx(owner, |rows| {
            Box::pin(async move { crate::core::asks::get(&rows, &id).await })
        })
        .await
        .ok()
        .flatten()
        .map(|a| a.state)
    }
}

impl ServerHandler for Tools {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("sesh-gateway", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "Use search and describe to learn your tools, then execute one script that does the whole task.",
            )
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult::with_all_items(tool_list()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        let agent = context
            .extensions
            .get::<axum::http::request::Parts>()
            .and_then(|p| p.extensions.get::<AgentId>())
            .cloned()
            .ok_or_else(|| McpError::invalid_request("not authenticated", None))?;
        let args = request.arguments.unwrap_or_default();
        let arg = |k: &str| {
            args.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let s = &self.surface;
        let Some(record) = s.kernel.directory.agent(&agent.0) else {
            return Ok(text("this agent no longer exists".into(), true));
        };
        let run = s.kernel.run_in_progress(&agent).await;
        let mine = s.offered(&record, run.as_ref());
        Ok(match request.name.as_ref() {
            "execute" => {
                let courtesy = Elicit {
                    peer: context.peer.clone(),
                    base: s.settings.status_base.clone(),
                    open: Default::default(),
                };
                let (is_error, out) = s
                    .execute(&agent, &arg("code"), context.ct.cancelled(), &courtesy)
                    .await;
                text(out, is_error)
            }
            "search" => text(
                format!("{UNTRUSTED_HEADER}\n{}", search(&mine, &arg("query"))),
                false,
            ),
            "describe" => match describe(&mine, &arg("target")) {
                Some(d) => text(d, false),
                None => text(
                    format!(
                        "no feature or tool named {:?} is available to you",
                        arg("target")
                    ),
                    true,
                ),
            },
            other => text(format!("unknown tool {other}"), true),
        })
    }
}
