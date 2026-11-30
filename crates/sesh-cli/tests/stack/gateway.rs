use super::*;

// ---- Feature 002: the gateway core ----

pub(crate) const GATEWAY: &str = "http://127.0.0.1:7000/mcp";

/// A minimal MCP client over Streamable HTTP, standing in for an agent.
pub(crate) struct Mcp {
    pub(crate) token: String,
    pub(crate) session: Option<String>,
    pub(crate) next_id: u64,
    /// Every tool result this agent received, scanned for secrets (SC-006).
    pub(crate) seen: Vec<String>,
}

impl Mcp {
    /// POSTs one JSON-RPC message; returns the HTTP status and the reply
    /// (the last `data:` event of an SSE stream, or a JSON body).
    pub(crate) fn post(&mut self, body: Value) -> (u16, Option<Value>) {
        // An MCP client allows for a gated call's wait (specs/021 R6):
        // a strict stack waits the household's full 60 s.
        let client: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(300)))
            .http_status_as_error(false)
            .build()
            .into();
        let mut r = client
            .post(GATEWAY)
            .header("Authorization", &format!("Bearer {}", self.token))
            .header("Accept", "application/json, text/event-stream");
        if let Some(sid) = &self.session {
            r = r.header("Mcp-Session-Id", sid);
        }
        match r.send_json(body) {
            Ok(mut resp) => {
                let status = resp.status().as_u16();
                if let Some(sid) = resp.headers().get("mcp-session-id") {
                    self.session = Some(sid.to_str().unwrap().to_string());
                }
                let text = resp.body_mut().read_to_string().unwrap_or_default();
                let data: Vec<&str> = text
                    .lines()
                    .filter_map(|l| l.strip_prefix("data:"))
                    .map(str::trim)
                    .filter(|d| !d.is_empty())
                    .collect();
                let msg = data
                    .last()
                    .and_then(|d| serde_json::from_str(d).ok())
                    .or_else(|| serde_json::from_str(&text).ok());
                (status, msg)
            }
            Err(e) => panic!("MCP request failed: {e}"),
        }
    }

    pub(crate) fn connect(token: &str) -> Result<Mcp, u16> {
        let mut m = Mcp {
            seen: Vec::new(),
            token: token.to_string(),
            session: None,
            next_id: 1,
        };
        let (s, _) = m.post(json!({"jsonrpc": "2.0", "id": 0, "method": "initialize",
            "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": {"name": "sesh-stack-test", "version": "1"}}}));
        if s != 200 {
            return Err(s);
        }
        m.post(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        Ok(m)
    }

    /// Calls a tool and returns its text content.
    pub(crate) fn tool(&mut self, name: &str, args: Value) -> String {
        self.next_id += 1;
        let (s, msg) = self.post(json!({"jsonrpc": "2.0", "id": self.next_id,
            "method": "tools/call", "params": {"name": name, "arguments": args}}));
        assert_eq!(s, 200, "tools/call {name}: {msg:?}");
        let msg = msg.expect("a reply");
        let text = msg["result"]["content"]
            .as_array()
            .unwrap_or_else(|| panic!("no content in {msg}"))
            .iter()
            .filter_map(|c| c["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        self.seen.push(text.clone());
        text
    }

    pub(crate) fn execute(&mut self, code: &str) -> String {
        self.tool("execute", json!({"code": code}))
    }
}

impl Stack {
    pub(crate) fn token(&self, agent: &str) -> String {
        std::fs::read_to_string(self.dir.join("agents").join(format!("{agent}.token")))
            .unwrap()
            .trim()
            .to_string()
    }

    pub(crate) fn sql(&self, sql: &str) -> String {
        let out = self.compose(
            &[],
            &[],
            &[
                "exec", "-T", "postgres", "psql", "-U", "sesh", "-d", "gateway", "-At", "-c", sql,
            ],
        );
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// Runs bash in a service container; returns whether it succeeded and its output.
    pub(crate) fn bash_in(&self, service: &str, script: &str) -> (bool, String) {
        let out = self.compose(&[], &[], &["exec", "-T", service, "bash", "-c", script]);
        (
            out.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
        )
    }
}

/// A raw HTTP request to the executor port from inside a container, as a
/// compromised executor would send it. Prints the status line.
pub(crate) fn raw_call(capability: &str, extra_header: &str) -> String {
    let body = r#"{"connector":"search","method":"web","args":{"query":"x"}}"#;
    format!(
        "exec 3<>/dev/tcp/gateway/7001 && printf 'POST /call HTTP/1.1\\r\\nHost: gateway\\r\\nX-Sesh-Capability: {capability}\\r\\n{extra_header}Content-Type: application/json\\r\\nContent-Length: {}\\r\\nConnection: close\\r\\n\\r\\n{body}' >&3 && head -1 <&3",
        body.len()
    )
}

/// True if `text` holds a run of exactly 43 base64url characters: the
/// shape of a capability (32 random bytes, unpadded base64url).
pub(crate) fn has_capability_shape(text: &str) -> bool {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .any(|w| w.len() == 43)
}

impl Stack {
    pub(crate) fn audit_count(&self, filter: &str) -> u64 {
        self.sql(&format!("SELECT count(*) FROM audit WHERE {filter}"))
            .parse()
            .unwrap()
    }
}

#[test]
#[ignore = "needs Docker and the sesh images; run with `make stack-test`"]
pub(crate) fn gateway_stack() {
    let stack = Stack::new("gw-stack");
    stack.sesh_ok(&["init", "--stub", "--home", "59.91,10.75"]);
    stack.sesh_ok(&["user", "add", "sam"]);
    stack.sesh_ok(&[
        "agent",
        "add",
        "alice",
        "--connectors",
        "search,geo",
        "--owner",
        "sam",
    ]);
    stack.sesh_ok(&[
        "agent",
        "add",
        "bob",
        "--connectors",
        "search",
        "--owner",
        "sam",
    ]);
    // specs/016: every agent is a user's.
    let none = stack.sesh(&["agent", "add", "carl", "--connectors", "search"]);
    assert!(
        !none.status.success()
            && String::from_utf8_lossy(&none.stderr).contains("agents are personal"),
        "an agent with no owner was accepted"
    );
    let listed = stack.sesh_ok(&["agent", "list"]);
    assert!(
        listed.contains("alice") && listed.contains("bob"),
        "{listed}"
    );
    // The test-only approval-gated connector (contracts/connectors.md),
    // which `sesh agent add` doesn't offer; the gateway reloads agents.toml
    // when it changes.
    let gateway_dir = stack.dir.join("gateway");
    let mut agents = sesh_core::AgentsFile::load(&gateway_dir).unwrap();
    agents
        .agents
        .iter_mut()
        .find(|a| a.name == "alice")
        .expect("alice in agents.toml")
        .connectors
        .push("testgate".into());
    agents.save(&gateway_dir).unwrap();
    assert!(
        std::fs::read_to_string(gateway_dir.join("agents.toml"))
            .unwrap()
            .contains("testgate"),
        "testgate wasn't granted to alice"
    );
    stack.sesh_ok(&["up"]);
    let (alice_t, bob_t) = (stack.token("alice"), stack.token("bob"));

    // SC-005: CI blocks containers' internet access (SESH_TEST_NO_INTERNET=1,
    // see .github/workflows/ci.yml), so the suite passing shows no test
    // needs it. Check the block holds from searxng, the one service with
    // an egress network.
    if std::env::var("SESH_TEST_NO_INTERNET").as_deref() == Ok("1") {
        let out = stack.compose(
            &[],
            &[],
            &[
                "exec",
                "-T",
                "searxng",
                "wget",
                "-q",
                "-T",
                "5",
                "-O",
                "/dev/null",
                "http://example.org/",
            ],
        );
        assert!(
            !out.status.success(),
            "SC-005: a container reached the internet"
        );
    }

    // US1 / T015 (FR-001, SC-001): one script calls two connectors.
    let mut alice = Mcp::connect(&alice_t).expect("alice connects");
    let found = alice.tool("search", json!({"query": "weather forecast"}));
    assert!(found.contains("geo.forecast"), "search: {found}");
    let described = alice.tool("describe", json!({"target": "search.web"}));
    assert!(described.contains("query"), "describe: {described}");
    let before = stack.audit_count("agent = 'alice'");
    let started = std::time::Instant::now();
    let out = alice.execute(
        "async () => { const w = await search.web({ query: \"oslo\" }); const f = await geo.forecast({}); return { w, f }; }",
    );
    let took = started.elapsed();
    assert!(out.contains("\"completed\""), "US1: {out}");
    assert!(
        took < Duration::from_secs(2),
        "SC-001: two calls took {took:?}"
    );
    // SC-003: exactly one audit entry per call.
    assert_eq!(
        stack.audit_count("agent = 'alice'"),
        before + 2,
        "SC-003: two calls"
    );
    assert_eq!(
        stack.audit_count("agent = 'alice' AND outcome = 'allowed' AND ((connector = 'search' AND method = 'web') OR (connector = 'geo' AND method = 'forecast'))"),
        2,
        "SC-003: one allowed entry for each call"
    );
    assert!(
        out.contains("fake result for oslo"),
        "US1 search result: {out}"
    );
    assert!(out.contains("2026-11-27"), "US1 forecast result: {out}");
    assert!(
        out.lines()
            .next()
            .unwrap()
            .to_lowercase()
            .contains("untrusted"),
        "FR-013: {out}"
    );

    // US2 / T016 (FR-002): an unknown or missing token is refused.
    assert_eq!(Mcp::connect("not-a-token").err(), Some(401), "FR-002");
    let (s, _) = call("POST", GATEWAY, None, Some(json!({})));
    assert_eq!(s, 401, "FR-002: no token");

    // US2 / T016 (FR-003): bob sees and reaches only his connectors.
    let mut bob = Mcp::connect(&bob_t).expect("bob connects");
    let found = bob.tool("search", json!({"query": "forecast"}));
    assert!(!found.contains("geo."), "FR-003: bob saw geo: {found}");
    let out = bob.execute("async () => await geo.forecast({})");
    assert!(
        !out.contains("\"completed\""),
        "FR-003: bob reached geo: {out}"
    );

    // US2 / T016 (FR-004): the sandbox has no env, files or network.
    let out = alice.execute(
        "async () => ({ env: JSON.stringify(globalThis.process?.env ?? {}), \
         fs: await import(\"node:fs\").then(() => \"fs-loaded\", () => \"no-fs\"), \
         net: await fetch(\"http://gateway:7001/call\").then(r => \"net-\" + r.status, () => \"net-blocked\"), \
         internet: await fetch(\"https://example.org\").then(r => \"net-\" + r.status, () => \"net-blocked\") })",
    );
    assert!(out.contains("\"completed\""), "{out}");
    assert!(
        !out.contains("SESH_") && !out.contains("PASSWORD"),
        "FR-004 env: {out}"
    );
    assert!(!out.contains("fs-loaded"), "FR-004 files: {out}");
    assert!(
        !out.contains("net-2") && !out.contains("net-4"),
        "FR-004 network: {out}"
    );

    // US2 / T016 (FR-004): the executor container reaches only the gateway's
    // executor port, and nothing else on the stack or the internet.
    let (ok, _) = stack.bash_in("executor-alice", "exec 3<>/dev/tcp/gateway/7001");
    assert!(ok, "the executor can't reach the gateway");
    for target in [
        "searxng/8080",
        "postgres/5432",
        "litellm/4000",
        "gateway/7000",
        "1.1.1.1/443",
    ] {
        let (ok, out) = stack.bash_in(
            "executor-alice",
            &format!("timeout 5 bash -c 'exec 3<>/dev/tcp/{target}'"),
        );
        assert!(!ok, "FR-004: executor reached {target}: {out}");
    }
    assert!(
        !stack
            .bash_in("executor-alice", "env")
            .1
            .contains("PASSWORD"),
        "FR-004: the executor holds a secret"
    );

    // US2 / T016 (FR-005, ADR 0004): a forged capability, or an agent token
    // in place of one, is refused on the executor port.
    let (_, status) = stack.bash_in("executor-alice", &raw_call("forged", ""));
    assert!(
        status.contains(" 403") || status.contains(" 401"),
        "forged capability: {status}"
    );
    let (_, status) = stack.bash_in(
        "executor-alice",
        &raw_call("forged", &format!("Authorization: Bearer {alice_t}\\r\\n")),
    );
    assert!(!status.contains(" 200"), "agent token on /call: {status}");

    // US2 / T016 (FR-008): an approval-gated method waits for the person
    // (feature 004: it asks on the approval channel), whatever the script claims.
    let before = stack.audit_count("agent = 'alice'");
    let out = alice.execute("async () => await testgate.act({})");
    assert!(out.contains("approval_pending"), "FR-008: {out}");
    assert_eq!(
        stack.audit_count("agent = 'alice'"),
        before + 1,
        "SC-003: one entry for the gated call"
    );

    // specs/013 US1 / T008 (FR-001, ADR 0020): approved through the page,
    // the change runs with an attempt row before it and an outcome row
    // after, linked by one call_id.
    stack.approve_newest();
    let linked = "SELECT count(*) FROM audit a JOIN audit o ON o.call_id = a.call_id \
                  AND o.id <> a.id WHERE a.agent = 'alice' AND a.connector = 'testgate' \
                  AND a.outcome = 'attempted' AND o.outcome = 'allowed'";
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while stack.sql(linked) == "0" && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(250));
    }
    assert_eq!(stack.sql(linked), "1", "FR-001: attempt and outcome rows");
    // A read writes one row, with no call_id.
    assert_eq!(
        stack.sql(
            "SELECT count(*) FROM audit WHERE connector = 'search' AND \
             (call_id IS NOT NULL OR outcome = 'attempted')"
        ),
        "0",
        "FR-002: a read wrote an attempt row"
    );
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "audit-unfinished"), "pass", "{checks}");

    // specs/015 US1 (T008, SC-001): Always allow from the page runs the
    // call; the next identical one runs without asking; another note asks.
    let water = "async () => await testgate.act({ note: \"water the plants\" })";
    let out = alice.execute(water);
    assert!(out.contains("approval_pending"), "{out}");
    let (page, secret) = stack.newest_link();
    let (s, v) = call(
        "POST",
        &page,
        None,
        Some(json!({"secret": secret, "decision": "always_allow",
            "scope": {"note": ["water the plants"]}, "agents": "this"})),
    );
    assert_eq!((s, v["state"].as_str()), (200, Some("done")), "{v}");
    let rule = v["rule"]["id"].as_str().unwrap().to_string();
    alice.execute(water); // collects the approved run's outcome
    let asked = stack.notifications().len();
    let out = alice.execute(water);
    assert!(
        out.contains("\"completed\""),
        "SC-001: allowed by the rule: {out}"
    );
    assert_eq!(
        stack.notifications().len(),
        asked,
        "SC-001: nobody was asked"
    );
    assert_ne!(
        stack.audit_count(&format!("reason LIKE 'allowed by rule {rule} (v%'")),
        0,
        "FR-018: audited with the rule"
    );
    let out = alice.execute("async () => await testgate.act({ note: \"buy a boat\" })");
    assert!(out.contains("approval_pending"), "another note asks: {out}");

    // specs/015 US3 (T011, SC-006): the operator sees the rule, revokes it,
    // and the next call asks; a rule for another owner's agent is refused.
    let listed = stack.sesh_ok(&["policy", "list", "sam"]);
    assert!(
        listed.contains(&rule) && listed.contains("testgate.act"),
        "{listed}"
    );
    stack.sesh_ok(&["policy", "revoke", &rule]);
    let out = alice.execute(water);
    assert!(out.contains("approval_pending"), "SC-006: revoked: {out}");
    stack.sesh_ok(&["user", "add", "ben"]);
    let other = stack.sesh(&[
        "policy",
        "allow",
        "testgate.act",
        "--owner",
        "ben",
        "--agent",
        "alice",
        "--note",
        "x",
    ]);
    assert!(!other.status.success(), "another owner's agent");
    assert_eq!(other.status.code(), Some(2), "a refusal");

    // specs/021 US1 (SC-001): approved while the reply waits (5 s in
    // stub mode), the same reply carries the outcome; the call ran once
    // and nobody repeats it.
    let runs = "agent = 'alice' AND connector = 'testgate' AND outcome = 'allowed' AND reason LIKE 'approved%'";
    let ran_before = stack.audit_count(runs);
    let asked = stack.notifications().len();
    let out = std::thread::scope(|s| {
        s.spawn(|| {
            wait_until(5, "the approval request", || {
                stack.notifications().len() > asked
            });
            stack.approve_newest();
        });
        alice.execute("async () => await testgate.act({ note: \"approved while waiting\" })")
    });
    assert!(
        out.contains("\"approvals\"")
            && out.contains("\"outcome\":\"done\"")
            && !out.contains("approval_pending"),
        "specs/021 FR-002: {out}"
    );
    assert_eq!(stack.audit_count(runs), ran_before + 1, "SC-001: ran once");
    let out = alice.execute("async () => 1");
    assert!(
        !out.contains("\"notices\""),
        "delivered in its reply: {out}"
    );

    // specs/021 US2 (SC-002) and US3 (SC-003): decided after the wait, the
    // outcome comes with the next call, once; its status page can't decide.
    let out = alice.execute("async () => await testgate.act({ note: \"approved later\" })");
    assert!(out.contains("approval_pending"), "{out}");
    let id = approval_id(&out);
    let (page, _) = stack.newest_link();
    let status = page.replace("/approve/", "/status/");
    assert!(status.ends_with(&format!("/status/{id}")), "{status}");
    let html = page_text(&status);
    assert!(
        html.contains("testgate.act") && html.contains("Waiting for sam"),
        "{html}"
    );
    for no in ["<script", "<form", "<button"] {
        assert!(!html.contains(no), "FR-009: {no} on the status page");
    }
    let (s, _) = call("POST", &status, None, Some(json!({"decision": "approve"})));
    assert_eq!(s, 405, "FR-009: the status page takes no decision");
    let state = format!("SELECT state FROM approvals WHERE id = '{id}'");
    assert_eq!(stack.sql(&state), "pending");
    stack.approve_newest();
    wait_until(10, "the approved run", || stack.sql(&state) == "done");
    let out = alice.execute("async () => 2");
    assert!(
        out.contains("\"completed\"") && out.contains("\"notices\"") && out.contains(&id),
        "specs/021 FR-006: {out}"
    );
    let out = alice.execute("async () => 3");
    assert!(!out.contains(&id), "SC-002: once: {out}");

    // US2 / T016 (FR-009): an argument outside the schema is refused.
    let before = stack.audit_count("agent = 'alice'");
    let out = alice.execute("async () => await search.web({ query: \"x\", user: \"bob\" })");
    assert!(!out.contains("\"completed\""), "FR-009: {out}");
    assert_eq!(
        stack.audit_count("agent = 'alice'"),
        before + 1,
        "SC-003: one entry for the refused call"
    );

    // US4 / T020 (FR-006, FR-007, SC-004): a runaway script is stopped at the
    // deadline and doesn't stall another agent; the executor recovers.
    let runaway = std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let out = alice.execute("async () => { while (true) {} }");
        (alice, out, started.elapsed())
    });
    // A real head start (not a wait on a condition): the runaway script
    // must be running when bob's call starts.
    std::thread::sleep(Duration::from_secs(2));
    let started = std::time::Instant::now();
    let out = bob.execute("async () => await search.web({ query: \"meanwhile\" })");
    assert!(out.contains("\"completed\""), "SC-004: {out}");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "FR-007: bob was stalled"
    );
    let (mut alice, out, took) = runaway.join().unwrap();
    assert!(out.contains("\"timeout\""), "FR-006: {out}");
    // SC-004: stopped within 5 s of the 30 s deadline.
    assert!(took < Duration::from_secs(35), "SC-004: took {took:?}");
    let out = alice.execute("async () => 1 + 1");
    assert!(out.contains("\"completed\""), "FR-006: no recovery: {out}");

    // US3 / T018 (FR-010, SC-003, SC-006): every call is audited, refusals
    // included, and the gateway's role can't read the audit log.
    assert_ne!(stack.sql("SELECT count(*) FROM audit WHERE agent = 'alice' AND connector = 'geo' AND outcome = 'allowed'"), "0");
    assert_ne!(stack.sql("SELECT count(*) FROM audit WHERE agent = 'alice' AND outcome = 'refused' AND reason LIKE 'approval%'"), "0");
    assert_ne!(stack.sql("SELECT count(*) FROM audit WHERE agent = 'alice' AND outcome = 'refused' AND method = 'web'"), "0");
    assert_ne!(
        stack.sql("SELECT count(*) FROM audit WHERE outcome = 'refused' AND reason LIKE '%token%'"),
        "0"
    );
    let log = stack.sql("SELECT string_agg(args_summary::text, ' ') FROM audit");
    assert!(
        !log.contains(leak_probe(&alice_t)) && !log.contains(leak_probe(&bob_t)),
        "SC-006: a token reached the audit log"
    );
    let pw = stack.secret("GATEWAY_DB_PASSWORD");
    let out = stack.compose(
        &[],
        &[],
        &[
            "exec",
            "-T",
            "-e",
            &format!("PGPASSWORD={pw}"),
            "postgres",
            "psql",
            "-h",
            "127.0.0.1",
            "-U",
            "sesh_gateway",
            "-d",
            "gateway",
            "-c",
            "SELECT count(*) FROM audit",
        ],
    );
    assert!(
        !out.status.success(),
        "FR-010: the gateway role can read the audit log"
    );
    let out = stack.compose(
        &[],
        &[],
        &[
            "exec",
            "-T",
            "-e",
            &format!("PGPASSWORD={pw}"),
            "postgres",
            "psql",
            "-h",
            "127.0.0.1",
            "-U",
            "sesh_gateway",
            "-d",
            "gateway",
            "-c",
            "DELETE FROM audit",
        ],
    );
    assert!(
        !out.status.success(),
        "FR-010: the gateway role can delete audit rows"
    );

    // SC-006: no token, database password or capability reaches the
    // gateway's or executors' logs, or any result an agent received.
    let logs = stack.compose(
        &[],
        &[],
        &[
            "logs",
            "--no-color",
            "gateway",
            "executor-alice",
            "executor-bob",
        ],
    );
    let logs = String::from_utf8_lossy(&logs.stdout).into_owned();
    assert!(!logs.trim().is_empty(), "no gateway logs to check");
    for (what, text) in [("logs", &logs)].into_iter().chain(
        alice
            .seen
            .iter()
            .chain(bob.seen.iter())
            .map(|t| ("a result", t)),
    ) {
        for secret in [&alice_t, &bob_t, &pw] {
            assert!(
                !text.contains(secret.as_str()),
                "SC-006: a secret reached {what}"
            );
        }
        assert!(
            !has_capability_shape(text),
            "SC-006: a capability-shaped value reached {what}: {text}"
        );
    }

    // US5 / T022 (FR-016): removing an agent revokes its token.
    stack.sesh_ok(&["agent", "remove", "bob"]);
    wait_until(30, "bob's token is refused", || {
        Mcp::connect(&bob_t).err() == Some(401)
    });
    assert_eq!(
        Mcp::connect(&bob_t).err(),
        Some(401),
        "FR-016: removed agent still accepted"
    );

    // T019 / T022: doctor sees the gateway and executors healthy.
    stack.sesh_ok(&["up"]);
    let (ok, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "executors-healthy"), "pass", "{checks}");
    assert!(ok, "doctor failed: {checks}");

    // specs/014 SC-003: the gateway's own secrets rotate; after each, a
    // call runs and is audited (its database login works), and the
    // doctor (its admin token) passes.
    stack.rotate_each(
        &[],
        &[
            "GATEWAY_DB_PASSWORD",
            "SESH_GATEWAY_ADMIN_TOKEN",
            "SEARXNG_SECRET",
        ],
        |name| {
            let mut alice = Mcp::connect(&alice_t).expect(name);
            let before = stack.audit_count("agent = 'alice'");
            let out = alice.execute("async () => await search.web({ query: \"oslo\" })");
            assert!(
                out.contains("\"completed\""),
                "after rotating {name}: {out}"
            );
            assert_eq!(stack.audit_count("agent = 'alice'"), before + 1, "{name}");
            let (ok, checks) = stack.doctor();
            assert!(ok, "doctor after rotating {name}: {checks}");
        },
    );
}

#[test]
pub(crate) fn capability_shape_matches_43_base64url_characters() {
    let cap = "A".repeat(42) + "_";
    assert!(has_capability_shape(&format!("x {cap} y")));
    assert!(has_capability_shape(&format!("\"{cap}\"")));
    assert!(!has_capability_shape(&"a".repeat(44)));
    assert!(!has_capability_shape(
        "https://example.org/fake exec-0123456789abcdef"
    ));
}

/// What a secret scan looks for: the secret's first 20 characters (all of
/// a shorter one), which survive the audit log's cut and still can't
/// appear by chance.
pub(crate) fn leak_probe(secret: &str) -> &str {
    secret
        .char_indices()
        .nth(20)
        .map_or(secret, |(i, _)| &secret[..i])
}

/// The audit log cuts every string to 40 characters
/// (`crates/sesh-gateway/src/redact.rs`, `MAX_STRING`), so a scan of it
/// for a whole 43-character secret could never fail.
#[test]
pub(crate) fn leak_probe_fits_in_an_audited_string() {
    let token = "A".repeat(43);
    let audited: String = format!("\"{token}\"").chars().take(40).collect();
    assert!(
        !audited.contains(&token),
        "why whole-token scans can't fail"
    );
    assert!(audited.contains(leak_probe(&token)));
    assert_eq!(leak_probe("short"), "short");
    assert_eq!(leak_probe(&"\u{e9}".repeat(30)), "\u{e9}".repeat(20));
}
