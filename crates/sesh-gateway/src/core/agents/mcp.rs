//! The agent's MCP tools (specs/038 contracts/tools.md; ADR 0044), on
//! the agent port, for the agent its token named. Nothing in a request
//! can change which agent, owner or run.
//!
//! **A tool** is one offered action, `<feature>_<action>`, and a call of
//! it is one `Kernel::act` as the agent in its run. The reply
//! is the action's result under the untrusted header, with the core's
//! words about what it did with the call's effects (`told`) and the
//! agent's notices. Every result passes the gate first (`observe.rs`,
//! specs/093): the gateway's own lines stand before the header, and a
//! call made once the sitting's calls are closed is answered, not made.
//!
//! **`execute`**, only for an agent granted scripts, runs one script in
//! the agent's run: its execution gets a capability bound to that run,
//! the executor runs it with stubs for the same tools, and every call
//! comes back through `/call` and the kernel.
//!
//! **Which run** (ADR 0078): the runtime names the run of its turn in the
//! call's `_meta` ([`RUN_META`]), as the gateway gave it the run's id
//! (`seams::runtime::RUN_HEADER`). A call that names a run runs in it only
//! while it is this agent's and running, so a timed-out run's late calls
//! are refused, never counted in the next run. A call that names none
//! runs in the agent's run in progress when it has one, and is refused
//! when it has several ([`SEVERAL_RUNS`], specs/117 FR-012).
//!
//! Either way a gated call holds in the kernel (`Settings::hold`);
//! answered meanwhile it returns the outcome, otherwise the call's result
//! says the person is being asked. A client that takes URL elicitation is
//! pointed at each new ask's status page while it waits; its answer is
//! ignored, and form mode is never sent. A cancelled request stops
//! waiting at once.

use super::caps::new_execution_id;
use super::observe::{self, Back, Before, Place};
use super::{EXECUTE, Surface, UNTRUSTED_HEADER, cap_text, resolve, tools};
use crate::core::audit::{Entry, Outcome as Logged, Who};
use crate::core::cx::{AgentId, RunId};
use crate::core::effects::DeliveryKind;
use crate::core::kernel::Kernel;
use crate::core::runs::Run;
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

/// The `_meta` key a tool call names its run by (ADR 0078).
pub const RUN_META: &str = "sesh/run";

/// The reply to a call for a run that is not this agent's and running.
pub const RUN_ENDED: &str = "that run has ended; nothing was run";

const NO_RUN: &str = "no run in progress for this agent; nothing was run";
/// The reply to a call that names no run while its agent has several in
/// progress: it is nobody's (specs/117 FR-012).
pub const SEVERAL_RUNS: &str =
    "this agent has more than one run in progress and the call names none; nothing was run";
/// The gate's record could not be written: nothing is run unrecorded.
pub(super) const NO_RECORD: &str = "the run's record is unavailable; nothing was run";

/// The run a request's `_meta` names: its id, as a number or digits; a
/// value that is neither names no run of anyone's (`RunId(-1)`), which
/// is refused.
pub fn named_run(meta: &JsonObject) -> Option<RunId> {
    let v = meta.get(RUN_META)?;
    Some(RunId(
        v.as_i64()
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
            .unwrap_or(-1),
    ))
}

/// The MCP server: one per session, all sharing the surface.
#[derive(Clone)]
pub struct Tools {
    pub surface: Arc<Surface>,
}

fn schema_obj(v: Value) -> Arc<JsonObject> {
    Arc::new(serde_json::from_value(v).unwrap_or_default())
}

/// The tool that runs a script, for an agent granted scripts.
pub fn execute_tool() -> Tool {
    Tool::new(
        EXECUTE,
        "Run a JavaScript async arrow function that calls several of your tools in one go. Each tool `feature_action` is `feature.action(input)` there, with the same input (e.g. `await web.search({ query: 'ferry' })`). Returns the function's result and console output.",
        schema_obj(
            json!({"type": "object", "required": ["code"], "properties": {
                "code": {"type": "string", "description": "e.g. async () => { const all = await files.list({}); return await files.read({ id: all[0].id }); }"}}}),
        ),
    )
}

/// What the gateway says when an agent without the grant sends a script.
pub const NO_SCRIPTS: &str = "scripts are not enabled for this agent";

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
    kernel: Arc<Kernel>,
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
            message: format!("{call} is waiting for your owner's answer, in their chat"),
            url: format!(
                "{}{}",
                self.base.trim_end_matches('/'),
                self.kernel.status_path(ask)
            ),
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
    /// The tools `agent` is listed in `run`: its offered actions, and
    /// `execute` when it is granted scripts.
    pub fn listed(
        &self,
        agent: &sesh_core::Agent,
        run: Option<&crate::core::runs::Run>,
    ) -> Vec<Tool> {
        let mut out: Vec<Tool> = tools(&self.offered(agent, run))
            .into_iter()
            .map(|t| Tool::new(t.name, t.description, schema_obj(t.input)))
            .collect();
        if agent.scripts {
            out.push(execute_tool());
        }
        out
    }

    /// Waits for `go` while pointing `courtesy` at each new ask of
    /// `run`'s; `None` when `cancelled` came first.
    async fn watching<T>(
        &self,
        run: &crate::core::runs::Run,
        go: impl std::future::Future<Output = T>,
        cancelled: impl std::future::Future<Output = ()>,
        courtesy: &dyn Courtesy,
    ) -> Option<T> {
        let k = &self.kernel;
        tokio::pin!(go);
        tokio::pin!(cancelled);
        let mut asked: Vec<String> = vec![];
        let out = loop {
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
        };
        out.as_ref()?;
        for d in k.deliveries(&run.owner, run.id).await {
            if d.kind == DeliveryKind::Ask && k.ask_waits(&run.owner, &d.key).await == Some(false) {
                courtesy.settled(&d.key);
            }
        }
        out
    }

    /// The run a call of `agent`'s runs in: the one it names, while that
    /// is the agent's and running; with none named, its run in progress
    /// when it has just one. A call that names none while several are in
    /// progress is nobody's (specs/117 FR-012).
    async fn run_for(&self, agent: &AgentId, named: Option<RunId>) -> Result<Run, &'static str> {
        let Some(id) = named else {
            let mut runs = self.kernel.runs_in_progress(agent).await;
            return match runs.len() {
                0 => Err(NO_RUN),
                1 => Ok(runs.remove(0)),
                _ => Err(SEVERAL_RUNS),
            };
        };
        self.kernel.running_run(agent, id).await.ok_or(RUN_ENDED)
    }

    /// Calls the tool `name` for `agent` in the run it names, or its run
    /// in progress: whether the reply is an error, and the reply. The
    /// kernel refuses and audits whatever the agent may not do; a call
    /// already under way when the request is cancelled is finished,
    /// unwatched.
    pub async fn direct(
        &self,
        agent: &AgentId,
        named: Option<RunId>,
        name: &str,
        args: Value,
        cancelled: impl std::future::Future<Output = ()>,
        courtesy: &dyn Courtesy,
    ) -> (bool, String) {
        let k = &self.kernel;
        let Some(record) = k.directory.agent(&agent.0) else {
            return (true, "this agent no longer exists".into());
        };
        let run = match self.run_for(agent, named).await {
            Ok(r) => r,
            Err(why) => return (true, why.into()),
        };
        // A name that is no action's tool is still the kernel's to
        // refuse and audit: under the feature whose id it starts with,
        // if any (the longest), so the refusal names what was missing.
        let (feature, action) = resolve(k.registry, name).unwrap_or_else(|| {
            k.registry
                .iter()
                .filter_map(|f| Some((f.id, name.strip_prefix(f.id)?.strip_prefix('_')?)))
                .max_by_key(|(id, _)| id.len())
                .unwrap_or((name, ""))
        });
        let (feature, action) = (feature.to_string(), action.to_string());
        // The gate (specs/093): the call takes its place in the sitting
        // before it is made, or finds calls closed and is not made.
        let tool = observe::Tool::of(k.registry, &feature, &action, &args);
        let place = match k.gate_before(&run, &tool).await {
            Ok(Before::Go(place)) => place,
            Ok(Before::Closed(why)) => return (true, k.shut_line(&record, &run, why)),
            Err(_) => return (true, NO_RECORD.into()),
        };
        let hold = k.holds(&record, &run);
        let who = Kernel::agent_in(agent.clone(), run.id);
        let kernel = k.clone();
        let written = args.to_string();
        let act = tokio::spawn(async move { kernel.act(&who, &feature, &action, args).await });
        let Some(done) = self.watching(&run, act, cancelled, courtesy).await else {
            return (true, "the request was cancelled".into());
        };
        let outcome = match done {
            Ok(Ok(o)) => o,
            Ok(Err(refused)) => {
                return self
                    .failed(&record, &run, &tool, place, refused.message)
                    .await;
            }
            Err(_) => {
                return self
                    .failed(&record, &run, &tool, place, "the call failed".into())
                    .await;
            }
        };
        let mut body = json!({"result": outcome.result});
        if !outcome.told.is_empty() {
            let mut told: Vec<String> = vec![];
            for t in outcome.told.iter().map(|w| w.text()) {
                if !told.contains(&t) {
                    told.push(t);
                }
            }
            body["told"] = json!(told);
        }
        if !outcome.notices.is_empty() {
            body["notices"] = json!(outcome.notices.iter().map(|w| w.text()).collect::<Vec<_>>());
        }
        let rest = format!("{UNTRUSTED_HEADER}\n{body}");
        let back = Back {
            failed: false,
            asked: observe::asked(&outcome.result),
            line: false,
            cut: rest.len() > self.settings.max_result_bytes,
            hold,
            result: outcome.result,
        };
        let (_, lines) = k.gate_after(&record, &run, &tool, place, back).await;
        // The gateway's lines come first, whole: only what follows the
        // header is cut to the room.
        let text = observe::with_lines(&lines, &cap_text(rest, self.settings.max_result_bytes));
        // The addresses the agent read this turn, but none it wrote in the
        // call: a link to one opens (specs/090 FR-003).
        k.reads.note_except(run.id.0, &text, &written);
        (false, text)
    }

    /// A call that was refused or broke, as its agent reads it: the
    /// gate's lines, then why. A refusal of the tool that takes long
    /// work is already the gateway's line and gets no label (FR-009).
    async fn failed(
        &self,
        agent: &sesh_core::Agent,
        run: &Run,
        tool: &observe::Tool,
        place: Place,
        why: String,
    ) -> (bool, String) {
        let back = Back {
            failed: true,
            asked: false,
            line: tool.takes,
            cut: false,
            hold: false,
            result: Value::String(why.clone()),
        };
        let (_, lines) = self.kernel.gate_after(agent, run, tool, place, back).await;
        (true, observe::with_lines(&lines, &why))
    }

    /// Runs `code` for `agent` in the run it names, or its run in
    /// progress: whether the reply is an error, and the reply.
    pub async fn execute(
        &self,
        agent: &AgentId,
        named: Option<RunId>,
        code: &str,
        cancelled: impl std::future::Future<Output = ()>,
        courtesy: &dyn Courtesy,
    ) -> (bool, String) {
        let k = &self.kernel;
        let Some(record) = k.directory.agent(&agent.0) else {
            return (true, "this agent no longer exists".into());
        };
        if !record.scripts {
            // Scripts are a grant (ADR 0044 d3): refused, and audited.
            let mut e = Entry::new(Who::Agent(agent.0.clone()), Logged::Refused);
            e.reason = Some("a script from an agent without scripts".into());
            return match k.audit.write(&e).await {
                Ok(()) => (true, NO_SCRIPTS.into()),
                Err(_) => (true, "audit log unavailable; nothing was run".into()),
            };
        }
        let run = match self.run_for(agent, named).await {
            Ok(r) => r,
            Err(why) => return (true, why.into()),
        };
        // A script is not a call of its own, but none starts once calls
        // are closed; each call it makes takes its own place.
        let tool = observe::Tool::script(code);
        let place = match k.gate_before(&run, &tool).await {
            Ok(Before::Go(place)) => place,
            Ok(Before::Closed(why)) => return (true, k.shut_line(&record, &run, why)),
            Err(_) => return (true, NO_RECORD.into()),
        };
        let features = self.offered(&record, Some(&run));
        let execution = new_execution_id();
        // A sitting whose feature declares a script budget of its own
        // may do its whole step in one script (specs/100 FR-008).
        let (own, max_calls) = k
            .script_budget(&run)
            .unwrap_or((self.settings.deadline, self.settings.max_calls));
        let deadline = own + k.settings.hold;
        let cap = self
            .caps
            .issue(agent, &execution, run.id, deadline + GRACE, max_calls);
        let script = Script {
            execution: &execution,
            capability: &cap,
            code,
            features: &features,
            deadline,
        };
        // While the script runs: each ask it makes is pointed at.
        let ran = self
            .watching(
                &run,
                self.executor.run(&agent.0, &script),
                cancelled,
                courtesy,
            )
            .await;
        let said = self.caps.revoke(&cap);
        let Some(ran) = ran else {
            return (
                true,
                "the request was cancelled; the script was stopped".into(),
            );
        };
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
        let rest = format!("{UNTRUSTED_HEADER}\n{body}");
        // Labelled from how the script ended (FR-003); the lines its
        // calls brought about the sitting follow its own.
        let back = Back {
            failed: is_error,
            asked: false,
            line: false,
            cut: rest.len() > self.settings.max_result_bytes,
            hold: false,
            result: body,
        };
        let (_, mut lines) = k.gate_after(&record, &run, &tool, place, back).await;
        for l in said.gate {
            if !lines.contains(&l) {
                lines.push(l);
            }
        }
        let text = observe::with_lines(&lines, &cap_text(rest, self.settings.max_result_bytes));
        // A script's output is the agent's own: what it read is noted as
        // each call returns (`agents/call.rs`).
        (is_error, text)
    }
}

impl crate::core::kernel::Kernel {
    /// Whether `owner`'s ask `id` still waits on the person; `None` if it
    /// can't be read or is gone.
    pub(in crate::core) async fn ask_waits(
        &self,
        owner: &crate::core::cx::Owner,
        id: &str,
    ) -> Option<bool> {
        let id = id.to_string();
        let now = self.now();
        self.in_tx(owner, |rows| {
            Box::pin(async move { crate::core::asks::get(&rows, &id).await })
        })
        .await
        .ok()
        .flatten()
        .map(|a| a.stands(now) == crate::core::asks::Stands::Waiting)
    }
}

/// The agent the request's token named.
fn agent_of(context: &RequestContext<RoleServer>) -> Result<AgentId, McpError> {
    context
        .extensions
        .get::<axum::http::request::Parts>()
        .and_then(|p| p.extensions.get::<AgentId>())
        .cloned()
        .ok_or_else(|| McpError::invalid_request("not authenticated", None))
}

impl ServerHandler for Tools {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("sesh-gateway", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "Call your tools to act. Each one is something you can do for your owner; you have no others.",
            )
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        let agent = agent_of(&context)?;
        let s = &self.surface;
        let Some(record) = s.kernel.directory.agent(&agent.0) else {
            return Ok(ListToolsResult::with_all_items(vec![]));
        };
        // A chat's tools when a chat is in progress or no run is; else
        // a background run's (a turn is sent the names of its own).
        let runs = s.kernel.runs_in_progress(&agent).await;
        let run = runs.iter().find(|r| r.is_chat()).or(runs.first());
        Ok(ListToolsResult::with_all_items(s.listed(&record, run)))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        let agent = agent_of(&context)?;
        let s = &self.surface;
        let courtesy = Elicit {
            peer: context.peer.clone(),
            base: s.settings.status_base.clone(),
            kernel: s.kernel.clone(),
            open: Default::default(),
        };
        let cancelled = context.ct.cancelled();
        // The run the runtime's turn named (ADR 0078), wherever the
        // request's `_meta` was kept.
        let named =
            named_run(&context.meta).or_else(|| request.meta.as_ref().and_then(|m| named_run(m)));
        let (is_error, out) = if request.name == EXECUTE {
            let code = request
                .arguments
                .as_ref()
                .and_then(|a| a.get("code"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            s.execute(&agent, named, &code, cancelled, &courtesy).await
        } else {
            let args = Value::Object(request.arguments.unwrap_or_default());
            s.direct(
                &agent,
                named,
                request.name.as_ref(),
                args,
                cancelled,
                &courtesy,
            )
            .await
        };
        Ok(text(out, is_error))
    }
}
