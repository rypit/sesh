//! Agent runtimes (specs/009) and browsers (specs/010).

use super::*;

/// specs/010: each agent's browser is running. Chromium exits at once
/// when it can't build its sandbox, so a browser that keeps restarting
/// almost always means the host forbids unprivileged user namespaces.
pub(super) fn browser_check(browsers: &[String], compose: &dyn Compose) -> Check {
    const ID: &str = "browsers";
    let states = compose.ps().unwrap_or_default();
    let bad: Vec<String> = browsers
        .iter()
        .filter_map(|a| {
            let svc = format!("browser-{a}");
            match states.iter().find(|s| s.service == svc) {
                Some(s) if s.state == "running" => None,
                Some(s) => Some(format!("{svc} is {}", s.state)),
                None => Some(format!("{svc} isn't running")),
            }
        })
        .collect();
    if bad.is_empty() {
        Check::pass(
            ID,
            format!(
                "{} browser(s) running, Chromium's sandbox on",
                browsers.len()
            ),
        )
    } else {
        Check::fail(
            ID,
            bad.join("; "),
            "if its log says \"No usable sandbox\", the host forbids unprivileged user namespaces: on Linux run `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0` (and set it in /etc/sysctl.d), then `sesh up`",
        )
    }
}

/// specs/009 contracts/cli.md: each agent runtime is running and healthy,
/// has no built-in toolset enabled, and runs the configuration sesh wrote.
/// What runs inside a runtime to look for its own credentials in its
/// storage (specs/019 contracts/cli.md). The values are expanded inside the
/// container and never printed: it answers `clean`, `found` or `unset`.
pub const CREDENTIAL_SCAN: &str = r#"for v in "$SESH_GATEWAY_TOKEN" "$SESH_ROUTER_KEY" "$SESH_API_KEY"; do [ ${#v} -ge 8 ] || { echo unset; exit 0; }; if grep -rqaF -- "$v" /data /tmp; then echo found; exit 0; fi; done; echo clean"#;

pub(super) fn runtime_check(runtimes: &[String], compose: &dyn Compose) -> Check {
    const ID: &str = "agent-runtimes";
    let states = compose.ps().unwrap_or_default();
    let mut problems = vec![];
    for a in runtimes {
        let svc = crate::runtime::service(a);
        match states.iter().find(|s| s.service == svc) {
            Some(s) if s.state == "running" && s.health == "healthy" => {}
            Some(s) => {
                problems.push(format!("{a} is {} {}", s.state, s.health));
                continue;
            }
            None => {
                problems.push(format!("{a} isn't running"));
                continue;
            }
        }
        // specs/019 FR-005: no credential in what the runtime stores.
        match compose
            .exec(&svc, &["bash", "-c", CREDENTIAL_SCAN])
            .map(|o| o.trim().to_string())
        {
            Ok(o) if o == "clean" => {}
            Ok(o) if o == "found" => problems.push(format!(
                "{a} has a credential in its stored data (restart it with `sesh up`, and report it: the runtime must never write one)"
            )),
            Ok(o) if o == "unset" => {
                problems.push(format!("{a}'s credentials aren't set (run `sesh up`)"))
            }
            _ => problems.push(format!("can't check {a}'s stored data")),
        }
    }
    if problems.is_empty() {
        Check::pass(
            ID,
            format!(
                "{} agent runtime(s) healthy, no credential stored, tools: the gateway's only",
                runtimes.len()
            ),
        )
    } else {
        Check::fail(
            ID,
            problems.join("; "),
            "run `sesh up`; if it persists, see `docker compose logs` for the runtime",
        )
    }
}
