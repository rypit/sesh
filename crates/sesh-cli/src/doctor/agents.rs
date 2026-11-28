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
pub(super) fn runtime_check(runtimes: &[String], compose: &dyn Compose) -> Check {
    const ID: &str = "agent-runtimes";
    let states = compose.ps().unwrap_or_default();
    let mut problems = vec![];
    for a in runtimes {
        let svc = crate::hermes::service(a);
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
        // The key stays inside the container: it's expanded there.
        let toolsets = compose.exec(
            &svc,
            &[
                "sh",
                "-c",
                "curl -fsS -H \"Authorization: Bearer $API_SERVER_KEY\" http://127.0.0.1:8642/v1/toolsets",
            ],
        );
        match toolsets
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        {
            Some(v) => {
                let on: Vec<String> = v["data"]
                    .as_array()
                    .map(|d| {
                        d.iter()
                            .filter(|t| t["enabled"] == true)
                            .filter_map(|t| t["name"].as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                if !on.is_empty() {
                    problems.push(format!(
                        "{a} has built-in toolsets enabled: {}",
                        on.join(", ")
                    ));
                }
            }
            None => problems.push(format!("can't read {a}'s toolsets")),
        }
        match compose.exec(&svc, &["cat", "/opt/data/config.yaml"]) {
            Ok(c) if c == crate::hermes::config_text(a) => {}
            Ok(_) => problems.push(format!("{a}'s config.yaml isn't the one sesh writes")),
            Err(_) => problems.push(format!("can't read {a}'s config.yaml")),
        }
    }
    if problems.is_empty() {
        Check::pass(
            ID,
            format!(
                "{} agent runtime(s) healthy, tools: the gateway's only",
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
