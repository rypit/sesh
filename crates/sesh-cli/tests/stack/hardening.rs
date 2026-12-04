use super::*;

// ---- Feature 020: hardening (specs/020-hardening/tasks.md) ----

const BOT: &str = "sam-bot";

fn audit_json(stack: &Stack, args: &[&str]) -> Vec<Value> {
    let mut all = vec!["audit", "--json"];
    all.extend_from_slice(args);
    let out = stack.sesh_ok(&all);
    serde_json::from_str::<Value>(&out)
        .unwrap_or_else(|e| panic!("sesh audit --json: {e}: {out}"))
        .as_array()
        .unwrap()
        .clone()
}

fn operator_alerts(stack: &Stack) -> Vec<Value> {
    stack.notifications_as(
        "sesh_operator",
        "NTFY_OPERATOR_PASSWORD",
        sesh_core::OPERATOR_TOPIC,
    )
}

/// The status of the operator's poll of their topic, signed in with `pw`.
fn operator_status(pw: &str) -> u16 {
    use base64::Engine;
    let basic = base64::engine::general_purpose::STANDARD.encode(format!("sesh_operator:{pw}"));
    let r = agent()
        .get(&format!(
            "http://127.0.0.1:8090/{}/json?poll=1",
            sesh_core::OPERATOR_TOPIC
        ))
        .header("Authorization", &format!("Basic {basic}"))
        .call()
        .unwrap();
    r.status().as_u16()
}

#[test]
#[ignore = "needs Docker and the dev images; run with `make stack-test`"]
pub(crate) fn hardening_stack() {
    let stack = Stack::new("hardening-stack");
    let init = stack.sesh_ok(&["init", "--stub", "--admin-email", "admin@sesh.test"]);
    assert!(
        init.contains("subscribe as sesh_operator") && init.contains("(not shown)"),
        "T015: how the operator subscribes: {init}"
    );
    stack.sesh_ok(&["user", "add", "sam"]);
    stack.sesh_ok(&[
        "agent",
        "add",
        BOT,
        "--connectors",
        "search,testgate",
        "--owner",
        "sam",
    ]);
    let up = stack.sesh(&["up"]);
    assert!(
        up.status.success(),
        "sesh up: {}",
        String::from_utf8_lossy(&up.stderr)
    );
    let mut outputs = vec![init];

    // specs/035 T029 (FR-011, FR-012): the operator's stylesheet, written
    // once by `sesh init`, is what Open WebUI serves and what the gateway
    // serves to the cards, byte for byte.
    let theme = stack.dir.join(sesh_core::THEME_FILE);
    let css = std::fs::read_to_string(&theme).expect("sesh init wrote custom.css");
    let rule = "html.dark iframe{color-scheme:dark} html.light iframe{color-scheme:light}";
    assert!(css.contains(rule), "{css}");
    let fetch = |url: &str| {
        let mut r = agent().get(url).call().unwrap();
        let status = r.status().as_u16();
        let header = |n: &str| {
            r.headers()
                .get(n)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string()
        };
        let (kind, cache) = (header("content-type"), header("cache-control"));
        (status, kind, cache, r.body_mut().read_to_string().unwrap())
    };
    let (s, _, _, served) = fetch(&format!("{WEBUI}/static/custom.css"));
    assert_eq!((s, served.as_str()), (200, css.as_str()), "Open WebUI's");
    let theme_url = "http://127.0.0.1:7002/theme.css";
    let (s, kind, cache, served) = fetch(theme_url);
    assert_eq!((s, served.as_str()), (200, css.as_str()), "the gateway's");
    assert!(kind.starts_with("text/css"), "{kind}");
    assert_eq!(cache, "no-cache");
    // An operator's edit reaches the cards at once (Open WebUI copies it
    // at start-up); the mounts are read-only, so neither container
    // changes it.
    let edited = format!("{css}:root{{--app-bg:#0b1020}}\n");
    std::fs::write(&theme, &edited).unwrap();
    assert_eq!(fetch(theme_url).3, edited);
    std::fs::write(&theme, &css).unwrap();
    for service in ["gateway", "open-webui"] {
        let path = if service == "gateway" {
            sesh_core::THEME_MOUNT
        } else {
            "/app/build/static/custom.css"
        };
        let (ok, out) = stack.bash_in(service, &format!("echo x >> {path}"));
        assert!(!ok, "{service} could write {path}: {out}");
    }
    assert_eq!(std::fs::read_to_string(&theme).unwrap(), css);

    let mut bot = Mcp::connect(&stack.token(BOT)).expect("the agent connects");

    // US1 (T007, SC-001): a reply over its limit is refused, never cut,
    // and audited; the next call works.
    let out = bot.execute("async () => await search.web({ query: \"huge reply\" })");
    assert!(
        out.contains("the reply from the search service was larger than 2 MB"),
        "US1: {out}"
    );
    assert!(
        !out.contains("xxxxxxxxxxxxxxxx"),
        "nothing of it reached the agent"
    );
    let out = bot.execute("async () => await search.web({ query: \"rain\" })");
    assert!(
        out.contains("fake result for rain"),
        "the next call works: {out}"
    );
    let rows = audit_json(
        &stack,
        &[
            "--agent",
            BOT,
            "--connector",
            "search",
            "--outcome",
            "refused",
        ],
    );
    assert!(
        rows.iter().any(|r| r["reason"] == "reply too large"),
        "US1 audited: {rows:?}"
    );

    // US3 (T017, SC-005): ten refusals in the window push the operator
    // once, naming the agent and the count, and more push nothing.
    let refuse = |n: u32| {
        format!(
            "async () => {{ let r = 0; for (let i = 0; i < {n}; i++) {{ try {{ await search.web({{}}); }} catch (e) {{ r++; }} }} return r; }}"
        )
    };
    let out = bot.execute(&refuse(9));
    assert!(!out.contains("\"completed\":false"), "{out}");
    let alerts = || {
        operator_alerts(&stack)
            .into_iter()
            .filter(|m| m["message"].as_str().unwrap_or("").contains(BOT))
            .collect::<Vec<_>>()
    };
    assert!(
        retry(|| alerts().len() == 1),
        "one push at the tenth refusal: {:?}",
        operator_alerts(&stack)
    );
    let a = &alerts()[0];
    assert_eq!(a["title"], "sesh: repeated refusals");
    assert!(
        a["message"]
            .as_str()
            .unwrap()
            .starts_with(&format!("{BOT} was refused 10 times in 60 minutes")),
        "{a}"
    );
    assert!(a.get("actions").is_none(), "no link: {a}");
    bot.execute(&refuse(5));
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(alerts().len(), 1, "once per window");

    // US3 (T017, SC-003): the reader, each filter.
    let refused = audit_json(
        &stack,
        &["--agent", BOT, "--outcome", "refused", "--since", "1h"],
    );
    assert!(refused.len() >= 15, "{}", refused.len());
    assert!(
        refused
            .iter()
            .all(|r| r["agent"] == BOT && r["outcome"] == "refused")
    );
    assert!(
        refused
            .windows(2)
            .all(|w| w[0]["at"].as_str() >= w[1]["at"].as_str()),
        "newest first"
    );
    assert_eq!(
        audit_json(&stack, &["--owner", "sam", "--limit", "3"]).len(),
        3
    );
    let lines = stack.sesh_ok(&["audit", "--agent", BOT, "--limit", "5"]);
    assert_eq!(lines.lines().count(), 5, "{lines}");
    outputs.push(lines);
    let bad = stack.sesh(&["audit", "--agent", "x'; DROP TABLE audit; --"]);
    assert_eq!(bad.status.code(), Some(2), "a bad filter is refused");
    assert!(
        !audit_json(&stack, &["--limit", "1"]).is_empty(),
        "the table is still there"
    );

    // US4 (T019, SC-004): a flood of bad tokens from one source.
    let mut statuses = std::collections::BTreeMap::new();
    for i in 0..200 {
        let (s, _) = call(
            "POST",
            GATEWAY,
            Some(&format!("flood-token-{i}")),
            Some(json!({})),
        );
        *statuses.entry(s).or_insert(0) += 1;
    }
    assert_eq!(statuses.get(&401), Some(&20), "{statuses:?}");
    assert_eq!(statuses.get(&429), Some(&180), "{statuses:?}");
    // A valid token from the same source is still served (FR-018).
    let mut bot = Mcp::connect(&stack.token(BOT)).expect("served during the flood");
    assert!(
        bot.execute("async () => await search.web({ query: \"rain\" })")
            .contains("fake result")
    );
    let flood = audit_json(&stack, &["--agent", "unknown", "--since", "10m"]);
    assert!(
        (1..=2).contains(&flood.len()),
        "at most two rows a minute: {flood:?}"
    );
    // The window's count, once it ends (a minute, then the sweep's minute).
    wait_until(150, "the flood's count is logged", || {
        audit_json(&stack, &["--agent", "unknown", "--since", "10m"])
            .iter()
            .any(|r| r["args_summary"]["count"] == 199)
    });
    assert_eq!(
        audit_json(&stack, &["--agent", "unknown", "--since", "10m"]).len(),
        2,
        "the first failure, then one count"
    );

    // US3 (T017): retention deletes only what's past the age, through the
    // one function, which refuses under 30 days.
    stack.sql(
        "INSERT INTO audit (at, agent, outcome, reason) SELECT now() - interval '400 days', 'sam-bot', 'allowed', 'old row' FROM generate_series(1, 3)",
    );
    let pruned = stack.sesh_ok(&["audit", "prune"]);
    assert_eq!(pruned.trim(), "deleted 3 audit rows older than 365 days");
    outputs.push(pruned);
    assert_eq!(
        stack.sql("SELECT count(*) FROM audit WHERE reason = 'old row'"),
        "0"
    );
    assert!(
        audit_json(&stack, &["--agent", "operator"])
            .iter()
            .any(|r| r["reason"] == "retention: deleted 3 rows older than 365 days"),
        "the prune is recorded"
    );
    let too_soon = stack.compose(
        &[],
        &[],
        &[
            "exec",
            "-T",
            "postgres",
            "psql",
            "-U",
            "sesh",
            "-d",
            "gateway",
            "-c",
            "SELECT audit_prune(10)",
        ],
    );
    assert!(
        String::from_utf8_lossy(&too_soon.stderr).contains("kept at least 30 days"),
        "the function's floor"
    );
    assert!(
        stack
            .sql("SELECT count(*) FROM audit")
            .parse::<u64>()
            .unwrap()
            > 15
    );

    // The operator's password rotates like any other (specs/014).
    // Rotating recreates ntfy, whose cache then starts empty: what counts is
    // that the operator's account signs in with the new value, not the old.
    let old = stack.secret("NTFY_OPERATOR_PASSWORD");
    stack.rotate_each(&[], &["NTFY_OPERATOR_PASSWORD"], |name| {
        let new = stack.secret(name);
        assert_ne!(new, old);
        assert_eq!(operator_status(&new), 200, "{name}: the new value signs in");
        assert_ne!(operator_status(&old), 200, "{name}: the old one doesn't");
    });

    // SC-007: no secret value in anything this feature prints.
    let secrets_env = std::fs::read_to_string(stack.dir.join("secrets.env")).unwrap();
    let all = outputs.join("\n");
    for (k, v) in secrets_env.lines().filter_map(|l| l.split_once('=')) {
        if v.len() >= 12 {
            assert!(!all.contains(v), "SC-007: {k}'s value printed");
            for a in operator_alerts(&stack) {
                assert!(!a.to_string().contains(v), "SC-007: {k} in an alert");
            }
        }
    }
    stack.assert_no_secret_in_logs();
}
