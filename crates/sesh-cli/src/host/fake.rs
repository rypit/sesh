//! Fakes for the seams, used by unit tests.

use super::compose::{Compose, Engine, NetworkRemoval, Published, ServiceState};
use super::http::{Http, Reply};
use super::tailscale::Tailscale;
use super::time_machine::TimeMachine;
use anyhow::Result;
use serde_json::Value;
use std::cell::RefCell;

/// What a fake gateway image's `features` prints.
pub const FAKE_FEATURES: &str = r#"{"features": ["memory", "library", "web", "weather", "places", "directions", "news", "files", "browser", "schedule", "job", "google_calendar", "google_docs", "google_mail", "google_contacts", "google_sheets", "google_slides"], "tests": ["testgate", "testcred"], "adversarial": ["memory", "library", "web", "weather", "places", "directions", "news", "files", "browser", "schedule", "job", "google_calendar", "google_docs", "google_mail", "google_contacts", "google_sheets", "google_slides"], "outside": ["google-calendar", "google-contacts", "google-docs", "google-drive", "google-mail", "google-oauth", "google-sheets", "google-slides", "kiwix", "miniflux", "nominatim", "open-meteo", "osrm", "searxng", "test-upstream"], "grants": ["google_calendar", "google_docs", "google_mail", "google_contacts", "google_sheets", "google_slides"]}"#;

/// What a fake gateway image's `schema` prints: the core's one step and
/// one feature's two.
pub const FAKE_SCHEMA: &str = r#"{"core": {"id": "core", "steps": [{"n": 1, "sql": "CREATE TABLE audit (id int);"}], "rights": "GRANT INSERT ON TABLE audit TO sesh_gateway;"}, "features": [{"id": "memory", "steps": [{"n": 1, "sql": "CREATE TABLE memories (id int);"}, {"n": 2, "sql": "ALTER TABLE memories ADD COLUMN at bigint;"}], "rights": "GRANT SELECT ON TABLE memories TO sesh_gateway;"}]}"#;

#[derive(Default)]
pub struct FakeCompose {
    pub services: RefCell<Vec<ServiceState>>,
    pub calls: RefCell<Vec<String>>,
    /// What `exec_sql` returns.
    pub sql_output: RefCell<String>,
    /// Each network's subnets; a network that's absent has none.
    pub subnets: RefCell<std::collections::BTreeMap<String, Vec<String>>>,
    /// Networks that exist, with the containers attached.
    pub networks: RefCell<std::collections::BTreeMap<String, Vec<String>>>,
    /// Each running service's networks.
    pub service_nets: RefCell<Vec<(String, Vec<String>)>>,
    /// `exec_sql` answers by query: the first (needle, output) whose needle
    /// the SQL contains wins; otherwise `sql_output`.
    pub sql_by_query: RefCell<Vec<(String, String)>>,
    /// `exec` answers: the first (needle, output) whose needle the call
    /// (`<service> <args…>`) contains; no match fails.
    pub exec_output: RefCell<Vec<(String, String)>>,
    /// The project volumes that exist.
    pub volumes: RefCell<Vec<String>>,
    /// What the gateway image's `--version` prints; this build's by default.
    pub image_version: RefCell<Option<String>>,
    /// What the gateway image's `schema` prints; [`FAKE_SCHEMA`] by default.
    pub image_schema: RefCell<Option<String>>,
    /// What Postgres says its `server_version` is; 16.11 by default,
    /// `Some("")` for an answer that names none.
    pub postgres_version: RefCell<Option<String>>,
    /// What Docker says of its engine; version 29.0.0 by default.
    pub engine: RefCell<Option<Engine>>,
    /// The gateway image isn't built: it answers nothing.
    pub no_image: std::cell::Cell<bool>,
    /// What the Compose files name, by service; by default each running
    /// service's own image.
    pub configured: RefCell<Option<Vec<(String, String)>>>,
    /// When each image was built; one not listed was built just now.
    pub created: RefCell<Vec<(String, String)>>,
    /// Images Docker doesn't have (specs/125): no `Created`, no label.
    pub absent: RefCell<Vec<String>>,
    /// Each image's build stamp label, `None` for none; one not listed
    /// carries this command's own (specs/125).
    pub labels: RefCell<Vec<(String, Option<String>)>>,
    /// The images a test stack names in place of sesh's own, by variable.
    pub named: RefCell<Vec<(String, String)>>,
}

impl FakeCompose {
    pub fn healthy(services: &[(&str, Option<(&str, u16)>)]) -> Self {
        let states = services
            .iter()
            .map(|(name, publish)| ServiceState {
                service: name.to_string(),
                state: "running".into(),
                health: "healthy".into(),
                published: publish
                    .map(|(addr, port)| {
                        vec![Published {
                            address: addr.to_string(),
                            host_port: port,
                            target_port: port,
                        }]
                    })
                    .unwrap_or_default(),
                // What deploy/compose.yaml pins (specs/037 d28).
                image: crate::minimum_versions::compose_images(crate::up::COMPOSE_YAML, name)
                    .pop()
                    .unwrap_or_default(),
            })
            .collect();
        FakeCompose {
            services: RefCell::new(states),
            ..Default::default()
        }
    }
}

impl Compose for FakeCompose {
    fn configured_images(&self) -> Result<Vec<(String, String)>> {
        Ok(self.configured.borrow().clone().unwrap_or_else(|| {
            self.services
                .borrow()
                .iter()
                .map(|s| (s.service.clone(), s.image.clone()))
                .collect()
        }))
    }
    fn image_label(&self, image: &str, key: &str) -> Result<Option<String>> {
        if key != crate::build::LABEL || self.absent.borrow().iter().any(|i| i == image) {
            return Ok(None);
        }
        Ok(self
            .labels
            .borrow()
            .iter()
            .find(|(i, _)| i == image)
            .map(|(_, l)| l.clone())
            .unwrap_or_else(|| Some(crate::build::this_command().to_string())))
    }
    fn image_named(&self, var: &str, default: &str) -> String {
        self.named
            .borrow()
            .iter()
            .find(|(v, _)| v == var)
            .map(|(_, i)| i.clone())
            .unwrap_or_else(|| default.to_string())
    }
    fn image_created(&self, image: &str) -> Result<Option<String>> {
        if self.absent.borrow().iter().any(|i| i == image) {
            return Ok(None);
        }
        Ok(Some(
            self.created
                .borrow()
                .iter()
                .find(|(i, _)| i == image)
                .map(|(_, c)| c.clone())
                .unwrap_or_else(|| crate::doctor::images::rfc3339(crate::secrets::now_secs())),
        ))
    }
    fn up(&self, services: &[&str]) -> Result<()> {
        self.calls
            .borrow_mut()
            .push(format!("up {}", services.join(" ")));
        Ok(())
    }
    fn start(&self, services: &[&str]) -> Result<()> {
        self.calls
            .borrow_mut()
            .push(format!("start {}", services.join(" ")));
        Ok(())
    }
    fn restart(&self, service: &str) -> Result<()> {
        self.calls.borrow_mut().push(format!("restart {service}"));
        Ok(())
    }
    fn down(&self, remove_volumes: bool) -> Result<()> {
        self.calls
            .borrow_mut()
            .push(format!("down {remove_volumes}"));
        Ok(())
    }
    fn ps(&self) -> Result<Vec<ServiceState>> {
        Ok(self.services.borrow().clone())
    }
    fn exec_sql(&self, database: &str, sql: &str) -> Result<String> {
        if sql.trim() == "SELECT pg_reload_conf();" {
            self.calls.borrow_mut().push("reload postgres".into());
            return Ok("t\n".into());
        }
        if sql.trim() == crate::minimum_versions::SERVER_VERSION_SQL {
            return Ok(self
                .postgres_version
                .borrow()
                .clone()
                .unwrap_or_else(|| "16.11 (Debian 16.11-1.pgdg120+1)\n".into()));
        }
        self.calls.borrow_mut().push(format!("sql {database}"));
        if let Some((_, out)) = self
            .sql_by_query
            .borrow()
            .iter()
            .find(|(n, _)| sql.contains(n.as_str()))
        {
            return Ok(out.clone());
        }
        Ok(self.sql_output.borrow().clone())
    }
    fn network_subnets(&self, network: &str) -> Result<Vec<String>> {
        Ok(self
            .subnets
            .borrow()
            .get(network)
            .cloned()
            .unwrap_or_default())
    }
    fn remove_network_if_unused(&self, network: &str) -> Result<NetworkRemoval> {
        let mut nets = self.networks.borrow_mut();
        match nets.get(network) {
            None => Ok(NetworkRemoval::Absent),
            Some(users) if !users.is_empty() => Ok(NetworkRemoval::InUse(users.clone())),
            Some(_) => {
                nets.remove(network);
                self.calls
                    .borrow_mut()
                    .push(format!("rm network {network}"));
                Ok(NetworkRemoval::Removed)
            }
        }
    }
    fn service_networks(&self) -> Result<Vec<(String, Vec<String>)>> {
        Ok(self.service_nets.borrow().clone())
    }
    fn project_networks(&self) -> Result<Vec<String>> {
        Ok(self.networks.borrow().keys().cloned().collect())
    }
    fn exec(&self, service: &str, args: &[&str]) -> Result<String> {
        let call = format!("{service} {}", args.join(" "));
        self.calls.borrow_mut().push(format!("exec {call}"));
        self.exec_output
            .borrow()
            .iter()
            .find(|(n, _)| call.contains(n.as_str()))
            .map(|(_, o)| o.clone())
            .ok_or_else(|| anyhow::anyhow!("{service} isn't running"))
    }

    fn volume_exists(&self, volume: &str) -> Result<bool> {
        Ok(self.volumes.borrow().iter().any(|v| v == volume))
    }

    fn stop(&self, services: &[&str]) -> Result<()> {
        self.calls
            .borrow_mut()
            .push(format!("stop {}", services.join(" ")));
        Ok(())
    }

    fn remove_volume(&self, service: &str, volume: &str) -> Result<()> {
        self.calls
            .borrow_mut()
            .push(format!("remove_volume {service} {volume}"));
        self.volumes.borrow_mut().retain(|v| v != volume);
        Ok(())
    }

    fn exec_to_file(&self, service: &str, args: &[&str], path: &std::path::Path) -> Result<()> {
        let call = format!("{service} {}", args.join(" "));
        self.calls.borrow_mut().push(format!("exec_to_file {call}"));
        std::fs::write(path, format!("output of {call}"))?;
        Ok(())
    }

    fn exec_from_file(&self, service: &str, args: &[&str], path: &std::path::Path) -> Result<()> {
        let call = format!("{service} {}", args.join(" "));
        let input = std::fs::read_to_string(path).unwrap_or_default();
        self.calls
            .borrow_mut()
            .push(format!("exec_from_file {call} <- {input}"));
        Ok(())
    }

    fn pause(&self, services: &[&str]) -> Result<()> {
        self.calls
            .borrow_mut()
            .push(format!("pause {}", services.join(" ")));
        Ok(())
    }

    fn unpause(&self, services: &[&str]) -> Result<()> {
        self.calls
            .borrow_mut()
            .push(format!("unpause {}", services.join(" ")));
        Ok(())
    }

    fn project_volumes(&self) -> Result<Vec<String>> {
        Ok(self.volumes.borrow().clone())
    }

    fn engine(&self) -> Engine {
        self.engine
            .borrow()
            .clone()
            .unwrap_or_else(|| Engine::Version("29.0.0".into()))
    }

    fn image_output(&self, image: &str, args: &[&str]) -> Result<String> {
        self.calls
            .borrow_mut()
            .push(format!("image_output {image} {}", args.join(" ")));
        if self.no_image.get() {
            anyhow::bail!("can't run {image}");
        }
        match args.first().copied() {
            Some("features") => return Ok(FAKE_FEATURES.into()),
            Some("schema") => {
                return Ok(self
                    .image_schema
                    .borrow()
                    .clone()
                    .unwrap_or_else(|| FAKE_SCHEMA.into()));
            }
            _ => {}
        }
        Ok(self.image_version.borrow().clone().unwrap_or_else(|| {
            format!(
                "sesh-gateway {} schema {}\n",
                sesh_core::VERSION,
                sesh_core::SCHEMA_VERSION
            )
        }))
    }

    fn volume_to_file(&self, volume: &str, _image: &str, path: &std::path::Path) -> Result<()> {
        self.calls
            .borrow_mut()
            .push(format!("volume_to_file {volume}"));
        std::fs::write(path, format!("files of {volume}"))?;
        Ok(())
    }

    fn volume_from_file(&self, volume: &str, _image: &str, path: &std::path::Path) -> Result<()> {
        let input = std::fs::read_to_string(path).unwrap_or_default();
        self.calls
            .borrow_mut()
            .push(format!("volume_from_file {volume} <- {input}"));
        if !self.volumes.borrow().iter().any(|v| v == volume) {
            self.volumes.borrow_mut().push(volume.to_string());
        }
        Ok(())
    }
}

type Responder = Box<dyn Fn(&str, &str, Option<&Value>) -> (u16, Value)>;

/// Answers each request with a closure of (method, url, body).
pub struct FakeHttp {
    pub respond: Responder,
    pub calls: RefCell<Vec<String>>,
    /// Headers on every reply.
    pub headers: Vec<(String, String)>,
}

impl FakeHttp {
    pub fn new(f: impl Fn(&str, &str, Option<&Value>) -> (u16, Value) + 'static) -> Self {
        FakeHttp {
            respond: Box::new(f),
            calls: RefCell::default(),
            headers: vec![],
        }
    }

    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }
}

impl Http for FakeHttp {
    fn get(&self, url: &str, _bearer: Option<&str>) -> Result<Reply> {
        self.calls.borrow_mut().push(format!("GET {url}"));
        let (status, body) = (self.respond)("GET", url, None);
        Ok(Reply {
            status,
            body,
            headers: self.headers.clone(),
        })
    }
    fn post(&self, url: &str, _bearer: Option<&str>, body: &Value) -> Result<Reply> {
        self.calls.borrow_mut().push(format!("POST {url}"));
        let (status, body) = (self.respond)("POST", url, Some(body));
        Ok(Reply {
            status,
            body,
            headers: self.headers.clone(),
        })
    }
}

/// Nothing listening: every call fails, as with a stack that is down.
pub struct DownHttp;

impl Http for DownHttp {
    fn get(&self, url: &str, _bearer: Option<&str>) -> Result<Reply> {
        anyhow::bail!("connection refused: {url}")
    }
    fn post(&self, url: &str, _bearer: Option<&str>, _body: &Value) -> Result<Reply> {
        anyhow::bail!("connection refused: {url}")
    }
}

pub struct FakeTailscale(pub Option<bool>);

impl Tailscale for FakeTailscale {
    fn serves_port(&self, _port: u16) -> Result<Option<bool>> {
        Ok(self.0)
    }
}

/// Time Machine's answer for any path: `None` as off macOS.
pub struct FakeTimeMachine(pub Option<bool>);

impl TimeMachine for FakeTimeMachine {
    fn excluded(&self, _path: &std::path::Path) -> Option<bool> {
        self.0
    }
}

type ToolAnswer = Box<dyn Fn(&str, &Value) -> super::mcp::ToolResult>;

/// A gateway that answers `tools/call` with a closure of (tool, args).
pub struct FakeMcp {
    pub tools: Vec<Value>,
    pub calls: RefCell<Vec<(String, Value)>>,
    pub answer: ToolAnswer,
}

impl FakeMcp {
    /// The gateway's three tools, answering every call with `text`.
    pub fn answering(text: &'static str) -> Self {
        let tool = |n: &str| serde_json::json!({"name": n, "description": n, "inputSchema": {"type": "object"}});
        FakeMcp {
            tools: vec![
                tool("execute"),
                tool("web_search"),
                tool("weather_forecast"),
            ],
            calls: RefCell::default(),
            answer: Box::new(move |_, _| super::mcp::ToolResult {
                is_error: false,
                text: text.to_string(),
            }),
        }
    }
}

impl super::mcp::Mcp for FakeMcp {
    fn list_tools(&self) -> Result<(Vec<Value>, String)> {
        Ok((self.tools.clone(), "use the tools".into()))
    }

    fn call_tool(&self, name: &str, args: &Value) -> Result<super::mcp::ToolResult> {
        self.calls
            .borrow_mut()
            .push((name.to_string(), args.clone()));
        Ok((self.answer)(name, args))
    }
}
