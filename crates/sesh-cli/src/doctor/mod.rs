//! `sesh doctor`: health and safety checks with a fix for each failure
//! (contracts/cli.md, data-model.md "Doctor check").

use crate::config::Config;
use crate::host::compose::Compose;
use crate::host::http::Http;
use crate::host::tailscale::Tailscale;
use crate::init::is_stub;
use crate::secrets::{self, Secrets};
use crate::up::router_url;
use serde::Serialize;
use serde_json::{Value, json};

mod agents;
mod connectors;
mod identity;
mod isolation;
mod links;
mod minimum;
mod network;
mod webui;

use agents::*;
use connectors::*;
use identity::*;
use isolation::*;
use links::*;
use minimum::minimum_versions_check;
use network::*;
use webui::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pass,
    Fail,
    Warn,
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub id: &'static str,
    pub status: Status,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

impl Check {
    fn pass(id: &'static str, detail: impl Into<String>) -> Self {
        Check {
            id,
            status: Status::Pass,
            detail: detail.into(),
            fix: None,
        }
    }
    fn fail(id: &'static str, detail: impl Into<String>, fix: impl Into<String>) -> Self {
        Check {
            id,
            status: Status::Fail,
            detail: detail.into(),
            fix: Some(fix.into()),
        }
    }
    fn warn(id: &'static str, detail: impl Into<String>, fix: impl Into<String>) -> Self {
        Check {
            id,
            status: Status::Warn,
            detail: detail.into(),
            fix: Some(fix.into()),
        }
    }
}

const SERVICES: [&str; 12] = [
    "postgres",
    // Each service's own Redis (specs/007 research.md R3).
    "redis-openwebui",
    "redis-infisical",
    "redis-paperless",
    "litellm",
    "searxng",
    "infisical",
    "ntfy",
    "paperless",
    "miniflux",
    "gateway",
    "open-webui",
];

#[cfg(test)]
pub fn run(
    config: &Config,
    secrets: &Secrets,
    agents: &[String],
    compose: &dyn Compose,
    http: &dyn Http,
    tailscale: &dyn Tailscale,
) -> Vec<Check> {
    run_with(
        config,
        secrets,
        Agents {
            all: agents,
            ..Default::default()
        },
        compose,
        http,
        tailscale,
    )
}

/// The agents a doctor run checks: all of them, those with a runtime
/// (specs/009) and those with a browser (specs/010), by name; and, for
/// the Open WebUI links (specs/016), the users and the runtimes' owners.
#[derive(Clone, Copy, Default)]
pub struct Agents<'a> {
    pub all: &'a [String],
    pub runtimes: &'a [String],
    pub browsers: &'a [String],
    pub users: Option<&'a sesh_core::UsersFile>,
    pub runtime_owners: &'a [String],
    /// The agents' records, for `agent-identity` (specs/024).
    pub records: &'a [sesh_core::Agent],
}

/// [`run`] for a stack with agent runtimes and browsers.
pub fn run_with(
    config: &Config,
    secrets: &Secrets,
    agents: Agents<'_>,
    compose: &dyn Compose,
    http: &dyn Http,
    tailscale: &dyn Tailscale,
) -> Vec<Check> {
    let Agents {
        all: agents,
        runtimes,
        browsers,
        users,
        runtime_owners,
        records,
    } = agents;
    // The constitution's pinned minimum versions (specs/037 d28): first,
    // and below a minimum the doctor refuses to run anything else.
    let (minimum, below) = minimum_versions_check(compose);
    if below {
        return vec![minimum];
    }
    let mut checks = vec![minimum, inference_setup_check(config)];
    checks.extend(alias_checks(config, secrets, http));
    checks.extend(stack_checks(config, agents, compose));
    checks.push(gateway_check(http));
    checks.push(credentials_check(secrets, http));
    checks.push(paperless_check(secrets, http));
    checks.push(feeds_check(secrets, http));
    checks.push(memory_check(secrets, http));
    checks.push(model_channel_check(secrets, http));
    checks.push(search_check(secrets, http));
    checks.push(files_check(secrets, http));
    checks.extend(schedules_checks(secrets, http));
    checks.push(tasks_check(secrets, http));
    checks.push(secret_store_check(secrets, http));
    checks.push(versions_check(secrets, http));
    checks.push(audit_check(compose, &config.gateway.audit));
    checks.push(unfinished_check(compose));
    checks.push(isolation_check(compose));
    checks.push(network_check_with(config, compose, runtimes, browsers));
    // specs/018: Open WebUI's ways out, its model entries and its policy.
    let models: Vec<String> = std::iter::once(crate::webui::PLAIN_MODEL.to_string())
        .chain(runtimes.iter().cloned())
        .collect();
    checks.push(webui_check(config, secrets, http, &models));
    if !runtimes.is_empty() {
        checks.push(runtime_check(runtimes, compose));
        if let Some(users) = users {
            checks.push(links_check(config, secrets, http, users, runtime_owners));
        }
    }
    if !browsers.is_empty() {
        checks.push(browser_check(browsers, compose));
    }
    // specs/024: how each agent is shown is within its rules.
    checks.push(identity_check(&config.gateway.identity, records));
    checks.push(phone_check(config, tailscale));
    checks.push(match tailscale.serves_port(config.ports.webui) {
        Ok(Some(true)) => Check::pass("tailscale-serve", "Open WebUI is served on the tailnet"),
        Ok(Some(false)) => Check::warn(
            "tailscale-serve",
            "Tailscale is running but doesn't serve Open WebUI",
            format!("run `tailscale serve --bg {}`", config.ports.webui),
        ),
        _ => Check::warn(
            "tailscale-serve",
            "Tailscale isn't installed or isn't running",
            "install Tailscale on the server and sign in",
        ),
    });
    checks
}

/// Whether approvals can reach a phone (specs/017 research.md R9): links a
/// phone can open, Tailscale serving the approvals and ntfy ports, and an
/// iOS upstream. Warnings only: a server without phones is valid.
pub fn phone_check(config: &Config, tailscale: &dyn Tailscale) -> Check {
    let port = |var: &str, default: u16| {
        std::env::var(var)
            .ok()
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(default)
    };
    let (approvals, ntfy) = (
        port("SESH_APPROVALS_PORT", 7002),
        port("SESH_NTFY_PORT", 8090),
    );
    let mut problems = vec![];
    let mut fixes = vec![];
    if crate::config::is_loopback_url(&config.gateway.approvals_base_url) {
        problems.push(
            "approval links point at this server's loopback, which a phone can't open".to_string(),
        );
        fixes.push(format!(
            "set gateway.approvals_base_url in sesh.toml to this server's tailnet address (https://<name>.<tailnet>.ts.net:{approvals})"
        ));
    }
    if crate::config::is_loopback_url(&config.ntfy.base_url) {
        problems.push("ntfy's address is this server's loopback".to_string());
        fixes.push(format!(
            "set ntfy.base_url in sesh.toml to https://<name>.<tailnet>.ts.net:{ntfy}"
        ));
    }
    if config.ntfy.upstream_base_url.is_empty() {
        problems.push("ntfy has no upstream, so iOS push arrives late or not at all".to_string());
        fixes.push("set ntfy.upstream_base_url = \"https://ntfy.sh\" in sesh.toml".to_string());
    }
    for (p, what) in [(approvals, "the approval pages"), (ntfy, "ntfy")] {
        if let Ok(Some(false)) = tailscale.serves_port(p) {
            problems.push(format!("Tailscale doesn't serve {what} (port {p})"));
            fixes.push(format!(
                "tailscale serve --bg --https={p} http://127.0.0.1:{p}"
            ));
        }
    }
    if problems.is_empty() {
        Check::pass("phone", "approvals can reach a phone")
    } else {
        Check::warn("phone", problems.join("; "), fixes.join("; "))
    }
}

pub fn failed(checks: &[Check]) -> bool {
    checks.iter().any(|c| c.status == Status::Fail)
}

pub fn render_text(checks: &[Check]) -> String {
    let mut out = String::new();
    for c in checks {
        let tag = match c.status {
            Status::Pass => "PASS",
            Status::Fail => "FAIL",
            Status::Warn => "WARN",
        };
        out.push_str(&format!("{tag}  {:<17} {}\n", c.id, c.detail));
        if let Some(fix) = &c.fix {
            out.push_str(&format!("      fix: {fix}\n"));
        }
    }
    out
}

/// Warns when an agent had many refusals in the alert's window: the same
/// threshold the gateway pushes at (specs/020 FR-016).
fn audit_check(compose: &dyn Compose, a: &sesh_core::AuditSettings) -> Check {
    let (n, m) = (a.alert_refusals, a.alert_window_minutes);
    let sql = format!(
        "SELECT agent || ' ' || count(*) FROM audit WHERE outcome = 'refused' AND agent NOT IN ('unknown', 'operator', 'gateway') AND at > now() - interval '{m} minutes' GROUP BY agent HAVING count(*) >= {n};"
    );
    match compose.exec_sql("gateway", &sql) {
        Ok(out) if out.trim().is_empty() => Check::pass(
            "audit-refusals",
            format!("no agent had {n} refusals in the last {m} minutes"),
        ),
        Ok(out) => Check::warn(
            "audit-refusals",
            format!(
                "repeated refusals in the last {m} minutes: {}",
                out.trim().replace('\n', "; ")
            ),
            "review them: sesh audit --outcome refused --since 1d",
        ),
        Err(e) => Check::warn(
            "audit-refusals",
            format!("can't read the audit log: {e}"),
            "run `sesh up`",
        ),
    }
}

/// An attempt this old with no outcome row is reported (specs/013 R3).
pub const UNFINISHED_MINUTES: u32 = 10;

/// Warns about a change recorded as attempted with no outcome after
/// `UNFINISHED_MINUTES`: the gateway stopped between its two rows, or
/// couldn't write the second (ADR 0020). Its outcome is unknown.
fn unfinished_check(compose: &dyn Compose) -> Check {
    const ID: &str = "audit-unfinished";
    let sql = format!(
        "SELECT a.agent || ' ' || coalesce(a.connector, '?') || '.' || coalesce(a.method, '?') || ' at ' || to_char(a.at, 'YYYY-MM-DD HH24:MI') \
         FROM audit a WHERE a.outcome = 'attempted' AND a.at < now() - interval '{UNFINISHED_MINUTES} minutes' \
         AND NOT EXISTS (SELECT 1 FROM audit o WHERE o.call_id = a.call_id AND o.outcome <> 'attempted') \
         ORDER BY a.at DESC LIMIT 20;"
    );
    match compose.exec_sql("gateway", &sql) {
        Ok(out) if out.trim().is_empty() => {
            Check::pass(ID, "every recorded change has its outcome")
        }
        Ok(out) => Check::warn(
            ID,
            format!(
                "changes with no recorded outcome (unknown whether they finished): {}",
                out.trim().replace('\n', "; ")
            ),
            "check each one by hand; the gateway stopped or couldn't write the outcome",
        ),
        Err(e) => Check::warn(
            ID,
            format!("can't read the audit log: {e}"),
            "run `sesh up`",
        ),
    }
}

fn stack_checks(config: &Config, agents: &[String], compose: &dyn Compose) -> Vec<Check> {
    let states = match compose.ps() {
        Ok(s) => s,
        Err(e) => {
            let d = format!("can't list the stack: {e}");
            return vec![
                Check::fail("ports-loopback", d.clone(), "start Docker"),
                Check::fail("services-healthy", d, "start Docker"),
            ];
        }
    };
    let open: Vec<String> = states
        .iter()
        .flat_map(|s| {
            s.published
                .iter()
                .filter(|p| p.address != "127.0.0.1" && p.address != "::1")
                .map(move |p| format!("{} port {} on {}", s.service, p.host_port, p.address))
        })
        .collect();
    let ports = if open.is_empty() {
        let n: usize = states.iter().map(|s| s.published.len()).sum();
        Check::pass(
            "ports-loopback",
            format!("{n} published ports, all on loopback"),
        )
    } else {
        Check::fail(
            "ports-loopback",
            format!("reachable beyond this machine: {}", open.join("; ")),
            "publish only on 127.0.0.1 (see deploy/compose.yaml) and run `sesh up`",
        )
    };

    let mut expected: Vec<String> = SERVICES.iter().map(|s| s.to_string()).collect();
    if is_stub(config) {
        expected.push("stub-llm".into());
    }
    let executors: Vec<String> = agents.iter().map(|a| format!("executor-{a}")).collect();
    let mut bad_exec = Vec::new();
    for name in &executors {
        match states.iter().find(|s| &s.service == name) {
            Some(s) if s.state == "running" && (s.health.is_empty() || s.health == "healthy") => {}
            Some(s) => bad_exec.push(format!("{name} {} {}", s.state, s.health)),
            None => bad_exec.push(format!("{name} not running")),
        }
    }
    let mut bad = Vec::new();
    for name in expected.iter().map(String::as_str) {
        match states.iter().find(|s| s.service == name) {
            None => bad.push(format!("{name} not running")),
            Some(s) if s.state != "running" => bad.push(format!("{name} {}", s.state)),
            Some(s) if !(s.health.is_empty() || s.health == "healthy") => {
                bad.push(format!("{name} {}", s.health))
            }
            Some(_) => {}
        }
    }
    let health = if bad.is_empty() {
        Check::pass("services-healthy", "all services running and healthy")
    } else {
        Check::fail(
            "services-healthy",
            bad.join("; "),
            "run `sesh up`; see `docker compose -p sesh logs <service>`",
        )
    };
    let exec = if bad_exec.is_empty() {
        Check::pass(
            "executors-healthy",
            format!("{} executors running", executors.len()),
        )
    } else {
        Check::fail("executors-healthy", bad_exec.join("; "), "run `sesh up`")
    };
    vec![ports, health, exec]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_details_never_split_a_character() {
        let long = Value::String("é".repeat(100));
        let s = short(&long);
        assert!(s.ends_with('…') && s.len() <= 120 + '…'.len_utf8(), "{s}");
        assert_eq!(short(&Value::String("ok".into())), "\"ok\"");
    }
    use crate::host::fake::{FakeCompose, FakeHttp, FakeTailscale};

    fn setup(stub: bool) -> (Config, Secrets) {
        let config = if stub {
            Config::new(crate::init::STUB_URL, "stub-model")
        } else {
            Config::new("http://srv/v1", "m").complete()
        };
        let mut s = Secrets::default();
        s.set("WEBUI_ROUTER_KEY", "sk-client");
        s.set(secrets::WEBUI_ADMIN_EMAIL, "admin@sesh.test");
        s.set("WEBUI_ADMIN_PASSWORD", "pw");
        (config, s)
    }

    fn healthy_stack() -> FakeCompose {
        let f = FakeCompose::healthy(&[
            ("postgres", None),
            ("redis-openwebui", None),
            ("litellm", Some(("127.0.0.1", 4000))),
            ("searxng", None),
            ("infisical", Some(("127.0.0.1", 8222))),
            ("ntfy", Some(("127.0.0.1", 8090))),
            ("paperless", None),
            ("miniflux", None),
            ("gateway", Some(("127.0.0.1", 7000))),
            ("open-webui", Some(("127.0.0.1", 3000))),
            ("redis-infisical", None),
            ("redis-paperless", None),
        ]);
        with_layout(&f);
        f
    }

    /// The intended layout (specs/008): networks per the table, a range per
    /// database network, and matching login rules.
    fn with_layout(f: &FakeCompose) {
        *f.service_nets.borrow_mut() = crate::layout::services(false)
            .into_iter()
            .map(|s| {
                (
                    s.to_string(),
                    crate::layout::networks_of(s, false)
                        .iter()
                        .map(|n| n.to_string())
                        .collect(),
                )
            })
            .collect();
        let mut rules = String::from("local|all|||trust\n");
        for (i, (role, _, net)) in crate::layout::DB_LOGINS.iter().enumerate() {
            f.subnets
                .borrow_mut()
                .insert(net.to_string(), vec![format!("172.{}.0.0/16", 40 + i)]);
            rules.push_str(&format!(
                "host|{role}|172.{}.0.0|255.255.0.0|scram-sha-256\n",
                40 + i
            ));
        }
        rules.push_str("host|all|all|0.0.0.0|reject\n");
        f.sql_by_query
            .borrow_mut()
            .push(("pg_hba_file_rules".into(), rules));
    }

    #[test]
    fn network_layout_names_each_drift() {
        let (c, _) = setup(false);
        let f = healthy_stack();
        assert_eq!(
            network_check(&c, &f).status,
            Status::Pass,
            "{}",
            network_check(&c, &f).detail
        );
        // A service on another service's link.
        f.service_nets
            .borrow_mut()
            .iter_mut()
            .find(|(s, _)| s == "open-webui")
            .unwrap()
            .1
            .push("secrets".into());
        let r = network_check(&c, &f);
        assert_eq!(r.status, Status::Fail);
        assert!(
            r.detail.contains("open-webui is on secrets"),
            "{}",
            r.detail
        );
        // The old shared network, and a login rule wider than its network.
        let f = healthy_stack();
        f.subnets
            .borrow_mut()
            .insert("default".into(), vec!["172.18.0.0/16".into()]);
        f.sql_by_query.borrow_mut()[0].1 =
            "local|all|||trust\nhost|litellm|0.0.0.0|0.0.0.0|scram-sha-256\n".into();
        let r = network_check(&c, &f).detail;
        assert!(r.contains("sesh_default still exists"), "{r}");
        assert!(r.contains("lets litellm in from 0.0.0.0/0"), "{r}");
        assert!(r.contains("no database login rule for paperless"), "{r}");
        assert!(r.contains("don't end by rejecting"), "{r}");
    }

    #[test]
    fn netmasks_become_prefix_lengths() {
        assert_eq!(prefix_len("255.255.0.0"), Some(16));
        assert_eq!(prefix_len("255.255.255.240"), Some(28));
        assert_eq!(prefix_len("ffff:ffff:ffff:ffff::"), Some(64));
        assert_eq!(prefix_len("nope"), None);
    }

    fn good_router(tools: bool) -> FakeHttp {
        FakeHttp::new(move |method, url, body| {
            // specs/018: a pinned Open WebUI on its own port.
            if url.starts_with("http://127.0.0.1:3000/")
                && let Some(r) = webui::tests::pinned_webui(method, url)
            {
                return r;
            }
            if url.ends_with("/admin/credentials") {
                return (
                    200,
                    json!([{"connector": "testcred", "name": "TOKEN", "state": "set"}]),
                );
            }
            if method == "GET" {
                return (200, json!({"data": [{"id": "agent-main"}]}));
            }
            if url.ends_with("/mcp") {
                return (401, json!(null));
            }
            if body.unwrap().get("tools").is_some() && tools {
                (
                    200,
                    json!({"choices": [{"message": {"tool_calls": [{"function": {"name": "ping"}}]}}]}),
                )
            } else {
                (200, json!({"choices": [{"message": {"content": "ok"}}]}))
            }
        })
        .with_header(
            "content-security-policy",
            &crate::webui::content_security_policy(
                &sesh_core::GatewaySettings::default().approvals_base_url,
            ),
        )
    }

    fn status(checks: &[Check], id: &str) -> Status {
        checks.iter().find(|c| c.id == id).unwrap().status
    }

    #[test]
    fn healthy_stack_passes_with_tailscale_warning_only() {
        let (c, s) = setup(false);
        let checks = run(
            &c,
            &s,
            &[],
            &healthy_stack(),
            &good_router(true),
            &FakeTailscale(None),
        );
        assert!(!failed(&checks), "{}", render_text(&checks));
        assert_eq!(status(&checks, "tailscale-serve"), Status::Warn);
        let served = run(
            &c,
            &s,
            &[],
            &healthy_stack(),
            &good_router(true),
            &FakeTailscale(Some(true)),
        );
        assert_eq!(status(&served, "tailscale-serve"), Status::Pass);
    }

    #[test]
    fn below_a_minimum_version_the_doctor_runs_nothing_else() {
        // The constitution: `sesh doctor` refuses to run below the
        // pinned minimums (specs/037 d28).
        let (c, s) = setup(false);
        let ok = run(
            &c,
            &s,
            &[],
            &healthy_stack(),
            &good_router(true),
            &FakeTailscale(None),
        );
        assert_eq!(ok[0].id, "minimum-versions");
        assert_eq!(ok[0].status, Status::Pass, "{}", ok[0].detail);
        let stack = healthy_stack();
        *stack.postgres_version.borrow_mut() = Some("15.2\n".into());
        let checks = run(
            &c,
            &s,
            &[],
            &stack,
            &good_router(true),
            &FakeTailscale(None),
        );
        assert_eq!(checks.len(), 1, "{}", render_text(&checks));
        assert!(failed(&checks));
        assert!(
            render_text(&checks).starts_with("FAIL  minimum-versions  Postgres 15.2 is below"),
            "{}",
            render_text(&checks)
        );
        // A version that can't be read fails, and the rest still run.
        *stack.postgres_version.borrow_mut() = Some(String::new());
        let checks = run(
            &c,
            &s,
            &[],
            &stack,
            &good_router(true),
            &FakeTailscale(None),
        );
        assert_eq!(status(&checks, "minimum-versions"), Status::Fail);
        assert_eq!(status(&checks, "services-healthy"), Status::Pass);
    }

    #[test]
    fn missing_executor_fails_and_refusals_warn() {
        let (c, s) = setup(false);
        let stack = healthy_stack();
        let checks = run(
            &c,
            &s,
            &["alice".into()],
            &stack,
            &good_router(true),
            &FakeTailscale(None),
        );
        let e = checks.iter().find(|c| c.id == "executors-healthy").unwrap();
        assert_eq!(e.status, Status::Fail);
        assert!(e.detail.contains("executor-alice not running"));
        assert_eq!(status(&checks, "audit-refusals"), Status::Pass);
        *stack.sql_output.borrow_mut() = "mallory 12\n".into();
        let checks = run(
            &c,
            &s,
            &[],
            &stack,
            &good_router(true),
            &FakeTailscale(None),
        );
        let a = checks.iter().find(|c| c.id == "audit-refusals").unwrap();
        assert_eq!(a.status, Status::Warn);
        assert!(a.detail.contains("mallory 12"));
        assert!(
            a.detail.contains("60 minutes")
                && a.fix.as_deref().is_some_and(|f| f.contains("sesh audit"))
        );
        assert!(
            stack.calls.borrow().iter().any(|x| x == "sql gateway"),
            "read as the admin"
        );
        assert_eq!(status(&checks, "executors-healthy"), Status::Pass);
    }

    #[test]
    fn a_change_with_no_outcome_is_reported() {
        // specs/013 FR-005.
        let (c, s) = setup(false);
        let stack = healthy_stack();
        let checks = run(
            &c,
            &s,
            &[],
            &stack,
            &good_router(true),
            &FakeTailscale(None),
        );
        assert_eq!(status(&checks, "audit-unfinished"), Status::Pass);
        stack.sql_by_query.borrow_mut().push((
            "outcome = 'attempted'".into(),
            "alice feeds.add at 2026-11-29 10:00\n".into(),
        ));
        let checks = run(
            &c,
            &s,
            &[],
            &stack,
            &good_router(true),
            &FakeTailscale(None),
        );
        let u = checks.iter().find(|c| c.id == "audit-unfinished").unwrap();
        assert_eq!(u.status, Status::Warn);
        assert!(u.detail.contains("alice feeds.add"), "{}", u.detail);
    }

    #[test]
    fn open_port_fails_and_names_the_service() {
        let (c, s) = setup(false);
        let stack = healthy_stack();
        stack.services.borrow_mut()[9].published[0].address = "0.0.0.0".into();
        let checks = run(
            &c,
            &s,
            &[],
            &stack,
            &good_router(true),
            &FakeTailscale(None),
        );
        let p = checks.iter().find(|c| c.id == "ports-loopback").unwrap();
        assert_eq!(p.status, Status::Fail);
        assert!(p.detail.contains("open-webui port 3000 on 0.0.0.0"));
    }

    #[test]
    fn no_tool_calling_fails_alias_tools_only() {
        let (c, s) = setup(false);
        let checks = run(
            &c,
            &s,
            &[],
            &healthy_stack(),
            &good_router(false),
            &FakeTailscale(None),
        );
        assert_eq!(status(&checks, "alias-answers"), Status::Pass);
        assert_eq!(status(&checks, "alias-tools"), Status::Fail);
    }

    #[test]
    fn unreachable_or_missing_alias_fails_alias_answers() {
        let (c, s) = setup(false);
        let none = FakeHttp::new(|_, _, _| (200, json!({"data": []})));
        let checks = run(&c, &s, &[], &healthy_stack(), &none, &FakeTailscale(None));
        assert_eq!(status(&checks, "alias-answers"), Status::Fail);
        let down = FakeHttp::new(|_, _, _| (502, json!({"error": "upstream"})));
        let checks = run(&c, &s, &[], &healthy_stack(), &down, &FakeTailscale(None));
        assert_eq!(status(&checks, "alias-answers"), Status::Fail);
    }

    #[test]
    fn stopped_or_unhealthy_service_fails() {
        let (c, s) = setup(true);
        let checks = run(
            &c,
            &s,
            &[],
            &healthy_stack(),
            &good_router(true),
            &FakeTailscale(None),
        );
        let h = checks.iter().find(|c| c.id == "services-healthy").unwrap();
        assert_eq!(h.status, Status::Fail);
        assert!(h.detail.contains("stub-llm not running"));
        let (c, s) = setup(false);
        let stack = healthy_stack();
        stack.services.borrow_mut()[2].health = "unhealthy".into();
        let checks = run(
            &c,
            &s,
            &[],
            &stack,
            &good_router(true),
            &FakeTailscale(None),
        );
        assert_eq!(status(&checks, "services-healthy"), Status::Fail);
    }

    #[test]
    fn missing_key_fails_with_a_fix() {
        let (c, _) = setup(false);
        let checks = run(
            &c,
            &Secrets::default(),
            &[],
            &healthy_stack(),
            &good_router(true),
            &FakeTailscale(None),
        );
        let a = checks.iter().find(|c| c.id == "alias-answers").unwrap();
        assert_eq!(a.status, Status::Fail);
        assert_eq!(a.fix.as_deref(), Some("run `sesh up`"));
    }

    struct Serves(Vec<u16>);
    impl Tailscale for Serves {
        fn serves_port(&self, port: u16) -> anyhow::Result<Option<bool>> {
            Ok(Some(self.0.contains(&port)))
        }
    }

    #[test]
    fn the_phone_check_names_every_gap_and_its_fix() {
        // specs/017 US4, SC-006.
        let mut c = Config::new("http://m", "m");
        let ch = phone_check(&c, &Serves(vec![]));
        assert_eq!(ch.status, Status::Warn);
        assert!(
            ch.detail
                .contains("approval links point at this server's loopback"),
            "{}",
            ch.detail
        );
        assert!(
            ch.detail
                .contains("ntfy's address is this server's loopback")
        );
        assert!(ch.detail.contains("port 7002") && ch.detail.contains("port 8090"));
        let fix = ch.fix.clone().unwrap();
        assert!(
            fix.contains("tailscale serve --bg --https=7002")
                && fix.contains("gateway.approvals_base_url"),
            "{fix}"
        );
        c.gateway.approvals_base_url = "https://box.tail1.ts.net:7002".into();
        c.ntfy.base_url = "https://box.tail1.ts.net:8090".into();
        let ok = phone_check(&c, &Serves(vec![7002, 8090]));
        assert_eq!(ok.status, Status::Pass, "{}", ok.detail);
        c.ntfy.upstream_base_url.clear();
        let ch = phone_check(&c, &Serves(vec![7002, 8090]));
        assert!(ch.detail.contains("iOS push"), "{}", ch.detail);
        assert!(crate::config::is_loopback_url("http://localhost:7002/x"));
        assert!(crate::config::is_loopback_url("http://[::1]:7002"));
        assert!(!crate::config::is_loopback_url("https://box.ts.net"));
    }

    #[test]
    fn versions_must_match_and_the_schema_be_read() {
        let mut s = Secrets::default();
        s.set("SESH_GATEWAY_ADMIN_TOKEN", "admin");
        let reply = |body: Value| {
            FakeHttp::new(move |_, url, _| {
                assert!(url.ends_with("/admin/version"));
                (200, body.clone())
            })
        };
        let v = sesh_core::VERSION;
        let n = sesh_core::SCHEMA_VERSION;
        let same = reply(json!({"version": v, "schema": n}));
        assert_eq!(versions_check(&s, &same).status, Status::Pass);
        let other = reply(json!({"version": "0.0.9", "schema": n}));
        let c = versions_check(&s, &other);
        assert_eq!(c.status, Status::Warn);
        assert!(
            c.detail.contains("0.0.9") && c.detail.contains(v),
            "{}",
            c.detail
        );
        let old = reply(json!({"version": v, "schema": n - 1}));
        assert_eq!(versions_check(&s, &old).status, Status::Fail);
    }

    #[test]
    fn the_secret_store_check_fails_on_a_refused_login() {
        // specs/014 FR-005, SC-006.
        let mut s = Secrets::default();
        s.set("SESH_GATEWAY_ADMIN_TOKEN", "admin");
        let reply = |body: Value| {
            FakeHttp::new(move |_, url, _| {
                assert!(url.ends_with("/admin/secret-store"));
                (200, body.clone())
            })
        };
        assert_eq!(
            secret_store_check(&s, &reply(json!({"ok": true}))).status,
            Status::Pass
        );
        let c = secret_store_check(
            &s,
            &reply(
                json!({"ok": false, "reason": "credential store refused the gateway's login (401 Unauthorized)"}),
            ),
        );
        assert_eq!(c.status, Status::Fail);
        assert!(c.detail.contains("401"), "{}", c.detail);
        assert!(
            c.fix
                .unwrap()
                .contains("sesh secret rotate INFISICAL_GATEWAY_CLIENT_SECRET")
        );
    }

    #[test]
    fn stuck_tasks_are_reported_by_what_the_gateway_says() {
        // specs/023 contracts/pages-and-cli.md, `sesh doctor`.
        let mut s = Secrets::default();
        s.set("SESH_GATEWAY_ADMIN_TOKEN", "admin");
        let reply = |body: Value| {
            FakeHttp::new(move |_, url, _| {
                assert!(url.ends_with("/admin/tasks/status"));
                (200, body.clone())
            })
        };
        let ok =
            json!({"live": 2, "overdue": [], "waiting_to_post": 0, "oldest_waiting_secs": null});
        let c = tasks_check(&s, &reply(ok.clone()));
        assert_eq!((c.id, c.status), ("tasks", Status::Pass));
        assert_eq!(tasks_check(&s, &reply(json!({}))).status, Status::Pass);
        let mut stuck = ok.clone();
        stuck["overdue"] = json!([{"owner": "ana", "id": "t1", "state": "running"}]);
        stuck["waiting_to_post"] = json!(2);
        stuck["oldest_waiting_secs"] = json!(7200);
        let c = tasks_check(&s, &reply(stuck));
        assert_eq!(c.status, Status::Warn);
        for want in ["t1 of ana (running)", "2 results have waited over an hour"] {
            assert!(c.detail.contains(want), "{}", c.detail);
        }
        let mut fresh = ok;
        fresh["waiting_to_post"] = json!(1);
        fresh["oldest_waiting_secs"] = json!(30);
        assert_eq!(tasks_check(&s, &reply(fresh)).status, Status::Pass);
    }

    #[test]
    fn schedules_and_chat_keys_are_reported_by_what_the_gateway_says() {
        // specs/022 contracts/pages-and-cli.md, `sesh doctor`.
        let mut s = Secrets::default();
        s.set("SESH_GATEWAY_ADMIN_TOKEN", "admin");
        let reply = |body: Value| {
            FakeHttp::new(move |_, url, _| {
                assert!(url.ends_with("/admin/schedules/status"));
                (200, body.clone())
            })
        };
        let ok = json!({"live": 2, "paused": [], "waiting_to_post": 0, "oldest_waiting_secs": null,
            "chat_keys": [{"owner": "ana", "state": "ok"}], "time_zone": "Europe/Oslo"});
        let c = schedules_checks(&s, &reply(ok.clone()));
        assert_eq!((c[0].id, c[0].status), ("schedules", Status::Pass));
        assert_eq!((c[1].id, c[1].status), ("webui-chat-keys", Status::Pass));
        // Nothing set up yet: both pass.
        let c = schedules_checks(&s, &reply(json!({})));
        assert!(c.iter().all(|c| c.status == Status::Pass), "{c:?}");
        // Paused because it can't run, results stuck, no time zone.
        let mut stuck = ok.clone();
        stuck["paused"] = json!([{"owner": "ana", "id": "s1", "why": "failures"}]);
        stuck["waiting_to_post"] = json!(3);
        stuck["oldest_waiting_secs"] = json!(7200);
        stuck["time_zone"] = Value::Null;
        let c = schedules_checks(&s, &reply(stuck));
        assert_eq!(c[0].status, Status::Warn);
        for want in [
            "s1 of ana (failures)",
            "3 results have waited over an hour",
            "times of day are in UTC",
        ] {
            assert!(c[0].detail.contains(want), "{}", c[0].detail);
        }
        // A result that only just arrived isn't stuck.
        let mut fresh = ok.clone();
        fresh["waiting_to_post"] = json!(1);
        fresh["oldest_waiting_secs"] = json!(30);
        assert_eq!(schedules_checks(&s, &reply(fresh))[0].status, Status::Pass);
        // A refused key fails: that person's results can't be posted.
        let mut refused = ok.clone();
        refused["chat_keys"] =
            json!([{"owner": "ana", "state": "refused"}, {"owner": "ben", "state": "ok"}]);
        let c = schedules_checks(&s, &reply(refused));
        assert_eq!(c[1].status, Status::Fail);
        assert!(c[1].detail.contains("ana (refused)") && !c[1].detail.contains("ben"));
        assert!(c[1].fix.as_deref().unwrap().contains("sesh up"));
        let mut down = ok;
        down["chat_keys"] = json!([{"owner": "ana", "state": "unavailable"}]);
        assert_eq!(schedules_checks(&s, &reply(down))[1].status, Status::Warn);
        // No admin token yet: one warning, as for the other gateway checks.
        let c = schedules_checks(&Secrets::default(), &reply(json!({})));
        assert_eq!((c.len(), c[0].status), (1, Status::Warn));
    }

    #[test]
    fn the_model_channel_check_follows_the_gateways_self_checks() {
        // specs/026 FR-014.
        let mut s = Secrets::default();
        s.set("SESH_GATEWAY_ADMIN_TOKEN", "admin");
        let reply = |body: Value| {
            FakeHttp::new(move |_, url, _| {
                assert!(url.ends_with("/admin/model/check"));
                (200, body.clone())
            })
        };
        let row = |alias: &str, configured: bool, ok: bool| {
            json!({"purpose": "p", "alias": alias, "configured": configured, "ok": ok,
                "ms": 3, "reason": if ok { Value::Null } else { json!("unavailable: the router answered 500") }})
        };
        let all = json!({"checks": [row("sesh-vision", true, true), row("sesh-embed", true, true), row("sesh-rerank", true, true)]});
        let c = model_channel_check(&s, &reply(all));
        assert_eq!(c.status, Status::Pass, "{}", c.detail);
        let some = json!({"checks": [row("sesh-vision", true, true), row("sesh-embed", false, false), row("sesh-rerank", false, false)]});
        let c = model_channel_check(&s, &reply(some));
        assert_eq!(c.status, Status::Warn);
        assert!(
            c.detail.contains("not set: sesh-embed, sesh-rerank"),
            "{}",
            c.detail
        );
        let bad =
            json!({"checks": [row("sesh-vision", true, false), row("sesh-embed", false, false)]});
        let c = model_channel_check(&s, &reply(bad));
        assert_eq!(c.status, Status::Fail);
        assert!(
            c.detail.contains("sesh-vision: unavailable"),
            "{}",
            c.detail
        );
        let none = json!({"checks": [row("sesh-vision", false, false)]});
        assert_eq!(model_channel_check(&s, &reply(none)).status, Status::Fail);
        assert_eq!(
            model_channel_check(&Secrets::default(), &reply(json!({}))).status,
            Status::Warn
        );
    }

    #[test]
    fn memory_warns_when_embeddings_are_down_or_missing() {
        let mut s = Secrets::default();
        s.set("SESH_GATEWAY_ADMIN_TOKEN", "admin");
        let reply = |body: Value| {
            FakeHttp::new(move |_, url, _| {
                assert!(url.ends_with("/admin/memory/status"));
                (200, body.clone())
            })
        };
        let c = memory_check(
            &s,
            &reply(json!({"state": "ok", "embed": true, "missing": 0})),
        );
        assert_eq!(c.status, Status::Pass);
        let c = memory_check(
            &s,
            &reply(json!({"state": "ok", "embed": false, "missing": 2})),
        );
        assert_eq!(c.status, Status::Warn);
        assert!(
            c.detail.contains("recall matches words only"),
            "{}",
            c.detail
        );
        assert!(c.fix.as_deref().unwrap_or("").contains("sesh-embed"));
        let c = memory_check(
            &s,
            &reply(json!({"state": "ok", "embed": true, "missing": 3})),
        );
        assert!(c.detail.contains("3 facts wait"));
        let c = memory_check(&s, &reply(json!({"state": "unavailable", "embed": true})));
        assert_eq!(c.status, Status::Warn);
    }

    #[test]
    fn inference_setup_fails_with_what_to_add() {
        // specs/029 FR-006.
        let c = inference_setup_check(&Config::new("http://srv/v1", "m"));
        assert_eq!(c.status, Status::Fail);
        assert!(
            c.detail
                .contains("the embedding model, the reranking model"),
            "{}",
            c.detail
        );
        let fix = c.fix.unwrap();
        assert!(
            fix.contains("sesh-embed = ") && fix.contains("dimensions = "),
            "{fix}"
        );
        let whole = Config::new("http://srv/v1", "m").complete();
        assert_eq!(inference_setup_check(&whole).status, Status::Pass);
        let stub = Config::new(crate::init::STUB_URL, "stub-model");
        assert_eq!(inference_setup_check(&stub).status, Status::Pass);
    }

    #[test]
    fn files_says_what_waits_and_what_the_age_limit_is() {
        // specs/028 FR-015.
        let mut s = Secrets::default();
        s.set("SESH_GATEWAY_ADMIN_TOKEN", "admin");
        let reply = |body: Value| {
            FakeHttp::new(move |_, url, _| {
                assert!(url.ends_with("/admin/files/status"));
                (200, body.clone())
            })
        };
        let status = |waited: Value, days: u64| {
            json!({"state": "ok", "max_age_days": days, "removed_by_age": 4, "people": [
                {"owner": "ana", "files": 12, "waiting": 2, "oldest_waiting_secs": waited},
                {"owner": "ben", "files": 1, "waiting": 0, "oldest_waiting_secs": null}]})
        };
        let c = files_check(&s, &reply(status(json!(40), 0)));
        assert_eq!(c.status, Status::Pass, "{c:?}");
        assert_eq!(
            c.detail,
            "13 files of 2 people; none is removed for its age"
        );
        let c = files_check(&s, &reply(status(json!(40), 90)));
        assert!(
            c.detail
                .ends_with("removed after 90 days (4 since the gateway started)"),
            "{c:?}"
        );
        let c = files_check(&s, &reply(status(json!(7200), 0)));
        assert_eq!(c.status, Status::Warn);
        assert!(c.detail.contains("2 of ana's"), "{c:?}");
        let c = files_check(&s, &reply(json!({"state": "unavailable"})));
        assert_eq!(c.status, Status::Fail);
    }

    #[test]
    fn search_says_what_is_missing_and_what_that_costs() {
        // specs/027 contracts/index-and-cli.md.
        let mut s = Secrets::default();
        s.set("SESH_GATEWAY_ADMIN_TOKEN", "admin");
        let reply = |body: Value| {
            FakeHttp::new(move |_, url, _| {
                assert!(url.ends_with("/admin/search/status"));
                (200, body.clone())
            })
        };
        let status = |embed: Value, rerank: bool, column: Value, waiting: u64| {
            json!({"state": "ok", "column": column, "embed": embed, "rerank": {"configured": rerank},
                "counts": [{"owner": "ana", "kind": "memory", "items": 5, "passages": 5, "waiting": waiting, "expiring": 0}]})
        };
        let on = json!({"configured": true, "dimensions": 1024, "model": "bge-m3"});
        let c = search_check(&s, &reply(status(on.clone(), true, json!(1024), 0)));
        assert_eq!(c.status, Status::Pass, "{}", c.detail);
        assert!(c.detail.starts_with("5 passages indexed"));
        // Passages still waiting for a vector.
        let c = search_check(&s, &reply(status(on.clone(), true, json!(1024), 3)));
        assert_eq!(c.status, Status::Warn);
        assert!(c.detail.contains("3 of 5 passages wait"));
        // The column is another size than the setting, or isn't there.
        for column in [json!(384), Value::Null] {
            let c = search_check(&s, &reply(status(on.clone(), true, column, 0)));
            assert_eq!(c.status, Status::Fail);
            assert!(c.fix.as_deref().unwrap_or("").contains("sesh up"));
        }
        // Either model missing: a warning that says what it costs.
        let off = json!({"configured": false, "dimensions": null, "model": ""});
        let c = search_check(&s, &reply(status(off, false, Value::Null, 0)));
        assert_eq!(c.status, Status::Warn);
        assert!(c.detail.contains("not meaning") && c.detail.contains("combined order"));
        let c = search_check(&s, &reply(status(on, false, json!(1024), 0)));
        assert!(c.status == Status::Warn && !c.detail.contains("not meaning"));
        let c = search_check(&s, &reply(json!({"state": "unavailable"})));
        assert_eq!(c.status, Status::Fail);
    }

    #[test]
    fn feeds_counts_per_owner_and_warns_on_failures() {
        let mut s = Secrets::default();
        s.set("SESH_GATEWAY_ADMIN_TOKEN", "admin");
        let reply = |body: Value| {
            FakeHttp::new(move |_, url, _| {
                assert!(url.ends_with("/admin/feeds"));
                (200, body.clone())
            })
        };
        let ok = json!({"state": "ok", "feeds": [
            {"owner": "ana", "name": "a", "error": null},
            {"owner": "ana", "name": "b", "error": null},
            {"owner": "sam", "name": "h", "error": null}
        ]});
        let c = feeds_check(&s, &reply(ok));
        assert_eq!(c.status, Status::Pass);
        assert_eq!(c.detail, "feeds: ana 2, sam 1");
        let bad = json!({"state": "ok", "feeds": [{"owner": "ana", "name": "big", "error": "the feed answered 500"}]});
        let c = feeds_check(&s, &reply(bad));
        assert_eq!(c.status, Status::Warn);
        assert!(
            c.detail.contains("ana/big (the feed answered 500)"),
            "{}",
            c.detail
        );
        let down = json!({"state": "unavailable", "message": "the feed service is unavailable"});
        let c = feeds_check(&s, &reply(down));
        assert_eq!(c.status, Status::Warn);
        let none = json!({"state": "ok", "feeds": []});
        assert_eq!(feeds_check(&s, &reply(none)).detail, "no feeds yet");
    }

    #[test]
    fn db_isolation_passes_with_no_problems_and_names_each_one() {
        let ok = FakeCompose::healthy(&[]);
        let c = isolation_check(&ok);
        assert_eq!(c.status, Status::Pass, "{}", c.detail);
        assert_eq!(
            *ok.calls.borrow(),
            vec!["sql sesh"],
            "asked as the superuser"
        );
        let bad = FakeCompose::healthy(&[]);
        *bad.sql_output.borrow_mut() =
            "superuser session from 172.18.0.5 (no application name)\ndatabase litellm is owned by sesh\n"
                .into();
        let c = isolation_check(&bad);
        assert_eq!(c.status, Status::Fail, "specs/007 FR-010");
        assert_eq!(
            c.detail,
            "superuser session from 172.18.0.5 (no application name); database litellm is owned by sesh"
        );
        assert_eq!(c.fix.as_deref(), Some("run `sesh up`"));
        // It is part of every doctor run.
        let (cfg, s) = setup(false);
        let checks = run(
            &cfg,
            &s,
            &[],
            &bad,
            &good_router(true),
            &FakeTailscale(None),
        );
        assert_eq!(status(&checks, "db-isolation"), Status::Fail);
    }

    #[test]
    fn db_isolation_asks_about_every_service_database() {
        let q = isolation_sql();
        for (role, _) in crate::up::SERVICE_DATABASES {
            assert!(q.contains(&format!("('{role}')")), "{role}");
        }
        for needle in [
            "rolsuper",
            "client_addr IS NOT NULL",
            "rolcreatedb",
            "rolcreaterole",
            "datdba",
        ] {
            assert!(q.contains(needle), "{needle}");
        }
    }

    #[test]
    fn doctor_expects_each_service_redis() {
        for r in ["redis-openwebui", "redis-infisical", "redis-paperless"] {
            assert!(SERVICES.contains(&r), "{r}");
        }
        assert!(!SERVICES.contains(&"redis"));
    }

    fn runtime_stack(scan: &str) -> FakeCompose {
        let f = FakeCompose::healthy(&[("runtime-house", None)]);
        *f.exec_output.borrow_mut() = vec![("runtime-house bash -c".into(), scan.into())];
        f
    }

    #[test]
    fn runtime_check_wants_a_healthy_runtime_with_no_stored_credential() {
        let r = runtime_check(&["house".into()], &runtime_stack("clean\n"));
        assert_eq!(r.status, Status::Pass, "{}", r.detail);
        assert!(r.detail.contains("no credential stored"), "{}", r.detail);
        let f = runtime_stack("found\n");
        let r = runtime_check(&["house".into()], &f);
        assert_eq!(r.status, Status::Fail);
        assert!(
            r.detail
                .contains("house has a credential in its stored data"),
            "{}",
            r.detail
        );
        // The values are expanded inside the container, never on the
        // host's command line, and the scan covers the runtime's tmpfs.
        let calls = f.calls.borrow().join("\n");
        for v in [
            "$SESH_GATEWAY_TOKEN",
            "$SESH_ROUTER_KEY",
            "$SESH_API_KEY",
            "/data",
        ] {
            assert!(calls.contains(v), "{v}: {calls}");
        }
        let r = runtime_check(&["house".into()], &runtime_stack("unset"));
        assert!(
            r.detail.contains("house's credentials aren't set"),
            "{}",
            r.detail
        );
        let r = runtime_check(&["house".into()], &runtime_stack("??"));
        assert!(
            r.detail.contains("can't check house's stored data"),
            "{}",
            r.detail
        );
        let r = runtime_check(&["gone".into()], &runtime_stack("clean"));
        assert!(r.detail.contains("gone isn't running"), "{}", r.detail);
    }

    #[test]
    fn a_browser_that_keeps_restarting_points_at_user_namespaces() {
        let mut f = FakeCompose::healthy(&[("browser-house", None)]);
        assert_eq!(browser_check(&["house".into()], &f).status, Status::Pass);
        f.services.get_mut()[0].state = "restarting".into();
        let c = browser_check(&["house".into()], &f);
        assert_eq!(c.status, Status::Fail);
        assert!(
            c.detail.contains("browser-house is restarting"),
            "{}",
            c.detail
        );
        assert!(
            c.fix
                .unwrap()
                .contains("apparmor_restrict_unprivileged_userns")
        );
        assert!(
            browser_check(&["gone".into()], &f)
                .detail
                .contains("isn't running")
        );
    }
}
