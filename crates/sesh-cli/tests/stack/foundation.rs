use super::*;

#[test]
#[ignore = "needs Docker and the sesh images; run with `make stack-test`"]
pub(crate) fn foundation_stack() {
    let stack = Stack::new("stack");
    stack.sesh_ok(&["init", "--stub", "--admin-email", "admin@sesh.test"]);
    stack.sesh_ok(&["up"]);

    // US1 / T012: the admin signs in and chats with agent-main.
    let admin = signin("admin@sesh.test", &stack.secret("WEBUI_ADMIN_PASSWORD"));
    let (s, body) = call(
        "POST",
        &format!("{WEBUI}/api/chat/completions"),
        Some(&admin),
        Some(json!({"model": "agent-main", "stream": false,
            "messages": [{"role": "user", "content": "hello"}]})),
    );
    assert_eq!(s, 200, "US1 chat failed: {body}");
    assert!(body.to_string().contains("stub reply"), "US1 reply: {body}");

    // US1 / T013 (FR-002, SC-002): every published port is on loopback,
    // and the host's LAN address refuses them.
    let (ok, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "ports-loopback"), "pass", "{checks}");
    if let Some(ip) = non_loopback_ip() {
        for port in [3000, 4000] {
            let addr = format!("{ip}:{port}").parse().unwrap();
            assert!(
                std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(2)).is_err(),
                "FR-002: {ip}:{port} accepted a connection"
            );
        }
    }

    // US4 / T023: a healthy stack passes doctor (Tailscale may only warn).
    assert!(ok, "US4: doctor failed on a healthy stack: {checks}");

    // US2 / T016 (FR-005, SC-003): a non-admin sees only agent-main, the
    // admin can't read their chats, built-in memory is off.
    let (s, body) = call(
        "POST",
        &format!("{WEBUI}/api/v1/auths/add"),
        Some(&admin),
        Some(json!({"name": "Test User", "email": "user@sesh.test",
            "password": "user-password-1", "role": "user"})),
    );
    assert_eq!(s, 200, "creating a user failed: {body}");
    let user = signin("user@sesh.test", "user-password-1");
    assert_eq!(model_ids(&user), vec!["agent-main".to_string()], "SC-003");
    let (s, body) = call(
        "POST",
        &format!("{WEBUI}/api/v1/chats/new"),
        Some(&user),
        Some(json!({"chat": {"title": "private", "messages": []}})),
    );
    assert_eq!(s, 200, "creating a chat failed: {body}");
    let chat_id = body["id"].as_str().unwrap().to_string();
    let (s, _) = call(
        "GET",
        &format!("{WEBUI}/api/v1/chats/{chat_id}"),
        Some(&admin),
        None,
    );
    assert_ne!(s, 200, "FR-005: the admin could read a user's chat");
    let (s, _) = call(
        "GET",
        &format!("{WEBUI}/api/v1/memories/"),
        Some(&user),
        None,
    );
    assert_ne!(s, 200, "FR-005: built-in memory is enabled");

    // US3 / T018 (FR-003): raw names are refused with the client key; no key is 401.
    let key = stack.secret("WEBUI_ROUTER_KEY");
    assert_eq!(chat("agent-main", &key).0, 200);
    assert_ne!(
        chat("stub-raw-2", &key).0,
        200,
        "FR-003: raw model accepted"
    );
    let (s, body) = chat("openai/stub-model", &key);
    assert_ne!(s, 200, "FR-003: deployment model string accepted: {body}");
    assert_eq!(
        call("GET", &format!("{ROUTER}/v1/models"), None, None).0,
        401
    );

    // US3 / T018 (SC-004): switching the model changes only the router.
    let webui_id = || {
        let out = stack.compose(&[], &[], &["ps", "-q", "open-webui"]);
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let before = webui_id();
    stack.sesh_ok(&[
        "init",
        "--inference-url",
        "http://stub-llm:8000/v1",
        "--model",
        "stub-raw-2",
    ]);
    let up = stack.sesh_ok(&["up"]);
    assert!(up.contains("restarted litellm"), "SC-004: {up}");
    assert_eq!(webui_id(), before, "SC-004: open-webui was recreated");
    stack.sesh_ok(&["init", "--stub"]);
    stack.sesh_ok(&["up"]);

    let key = stack.secret("WEBUI_ROUTER_KEY");

    // US1 / T015 and US4 / T023: with the stub stopped, chat fails promptly
    // and doctor fails alias-answers; restarting the stub recovers.
    assert!(
        stack
            .compose(&[], &[], &["stop", "stub-llm"])
            .status
            .success()
    );
    let (s, _) = chat("agent-main", &key);
    assert_ne!(s, 200, "US1: chat succeeded with no inference server");
    let (ok, checks) = stack.doctor();
    assert!(!ok);
    assert_eq!(status_of(&checks, "alias-answers"), "fail", "{checks}");
    assert!(
        stack
            .compose(&[], &[], &["start", "stub-llm"])
            .status
            .success()
    );
    wait_until(30, "the model is back", || {
        chat("agent-main", &key).0 == 200
    });
    assert_eq!(
        chat("agent-main", &key).0,
        200,
        "US1: no recovery after restart"
    );

    // US4 / T023: a model without tool calling fails alias-tools.
    let off = stack.compose(
        &[],
        &[("STUB_TOOLS", "off")],
        &["up", "-d", "--wait", "stub-llm"],
    );
    assert!(
        off.status.success(),
        "{}",
        String::from_utf8_lossy(&off.stderr)
    );
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "alias-tools"), "fail", "{checks}");
    stack.compose(&[], &[], &["up", "-d", "--wait", "stub-llm"]);

    // US4 / T023: a port published beyond loopback fails ports-loopback.
    let override_file = stack.dir.join("open-port.yaml");
    std::fs::write(
        &override_file,
        "services:\n  open-webui:\n    ports:\n      - \"0.0.0.0:3001:8080\"\n",
    )
    .unwrap();
    let out = stack.compose(
        &[&override_file],
        &[],
        &["up", "-d", "--wait", "open-webui"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let started = std::time::Instant::now();
    let (ok, checks) = stack.doctor();
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "SC-005: doctor took too long"
    );
    assert!(!ok);
    assert_eq!(status_of(&checks, "ports-loopback"), "fail", "{checks}");
}

/// The chat's, the router's and Postgres's secrets, rotated one at a
/// time. Split from `foundation_stack`: each rotation restarts part of
/// the stack, and the eight took most of that test's time.
#[test]
#[ignore = "needs Docker and the dev images; run with `make stack-test`"]
pub(crate) fn foundation_rotation_stack() {
    let stack = Stack::new("rotation-stack");
    stack.sesh_ok(&["init", "--stub", "--admin-email", "admin@sesh.test"]);
    stack.sesh_ok(&["up"]);
    // specs/014 SC-003: the chat's, the router's and Postgres's secrets
    // rotate; after each, the admin signs in and chats, and Open WebUI's
    // router key works.
    stack.rotate_each(
        &[],
        &[
            "WEBUI_SECRET_KEY",
            "WEBUI_ADMIN_PASSWORD",
            "OPENWEBUI_DB_PASSWORD",
            "REDIS_OPENWEBUI_PASSWORD",
            "LITELLM_MASTER_KEY",
            "LITELLM_DB_PASSWORD",
            "WEBUI_ROUTER_KEY",
            "POSTGRES_PASSWORD",
        ],
        |name| {
            let admin = signin("admin@sesh.test", &stack.secret("WEBUI_ADMIN_PASSWORD"));
            let (s, body) = call(
                "POST",
                &format!("{WEBUI}/api/chat/completions"),
                Some(&admin),
                Some(json!({"model": "agent-main", "stream": false,
                    "messages": [{"role": "user", "content": "hello"}]})),
            );
            assert_eq!(s, 200, "chat after rotating {name}: {body}");
            assert_eq!(
                chat("agent-main", &stack.secret("WEBUI_ROUTER_KEY")).0,
                200,
                "the router key after rotating {name}"
            );
        },
    );
}
