use super::*;

// ---- Feature 026: the gateway's model channel (specs/026-model-channel) ----

const STACK: (&str, &str) = ("SESH_INFERENCE_STACK", "all");

fn router(key: &str, path: &str, body: Value) -> (u16, Value) {
    call("POST", &format!("{ROUTER}{path}"), Some(key), Some(body))
}

/// `sesh doctor`'s `model-channel` check, with `env`.
fn channel_check(stack: &Stack, env: &[(&str, &str)]) -> Value {
    let out = stack.sesh_env(env, &["doctor", "--json"]);
    let checks: Value = serde_json::from_slice(&out.stdout).expect("doctor --json");
    checks
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "model-channel")
        .unwrap_or_else(|| panic!("no model-channel check in {checks}"))
        .clone()
}

#[test]
#[ignore = "needs Docker and the dev images (with sesh-inference:dev); run with `make stack-test`"]
pub(crate) fn channel_stack() {
    let stack = Stack::new("channel-stack");
    stack.sesh_ok(&["init", "--stub"]);
    stack.sesh_ok(&["user", "add", "sam"]);
    stack.sesh_ok(&[
        "agent",
        "add",
        "alice",
        "--connectors",
        "search",
        "--owner",
        "sam",
    ]);
    let up = stack.sesh_env(&[STACK], &["up"]);
    let up_out = String::from_utf8_lossy(&up.stdout).into_owned();
    assert!(
        up.status.success(),
        "sesh up: {up_out}{}",
        String::from_utf8_lossy(&up.stderr)
    );
    assert!(
        up_out.contains("created the gateway's router key (limited to its own sesh- aliases)"),
        "{up_out}"
    );

    // US1, US4 (FR-014): the three self-checks answer, through the router,
    // against real (tiny) models: text with an image, vectors, scores.
    let check = channel_check(&stack, &[STACK]);
    assert_eq!(check["status"], "pass", "FR-014: {check}");
    let detail = check["detail"].as_str().unwrap();
    for alias in ["sesh-vision", "sesh-embed", "sesh-rerank"] {
        assert!(detail.contains(alias), "{alias} in {detail}");
    }

    // specs/029 FR-008: the gateway's settings hold each model's context
    // limit; in a test stack they are the stand-ins' own.
    let gw_toml = std::fs::read_to_string(stack.dir.join("gateway").join("gateway.toml")).unwrap();
    let gw: Value = toml::from_str::<toml::Value>(&gw_toml)
        .map(|v| serde_json::to_value(v).unwrap())
        .unwrap();
    for alias in ["agent-main", "sesh-vision", "sesh-embed", "sesh-rerank"] {
        assert!(
            gw["channel"]["context"][alias].as_u64().unwrap_or(0) >= 256,
            "FR-008: no context limit for {alias}: {gw_toml}"
        );
    }
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "inference-setup"), "pass", "{checks}");

    // US3 (FR-009, SC-003): the gateway's key reaches only its own
    // aliases, and no other key reaches them.
    let gateway_key = stack.secret("GATEWAY_ROUTER_KEY");
    let chat = |model: &str| {
        json!({"model": model, "max_tokens": 8,
            "messages": [{"role": "user", "content": "Say hello."}]})
    };
    let (s, v) = router(&gateway_key, "/v1/chat/completions", chat("sesh-vision"));
    assert_eq!(s, 200, "the gateway's key on its own alias: {v}");
    let (s, v) = router(&gateway_key, "/v1/chat/completions", chat("agent-main"));
    assert_ne!(
        s, 200,
        "SC-003: the gateway's key reached a chat alias: {v}"
    );
    let webui_key = stack.secret("WEBUI_ROUTER_KEY");
    let (s, v) = router(&webui_key, "/v1/chat/completions", chat("agent-main"));
    assert_eq!(s, 200, "a client key on a chat alias: {v}");
    for (path, body) in [
        ("/v1/chat/completions", chat("sesh-vision")),
        (
            "/v1/embeddings",
            json!({"model": "sesh-embed", "input": ["x"]}),
        ),
        (
            "/v1/rerank",
            json!({"model": "sesh-rerank", "query": "q", "documents": ["d"]}),
        ),
    ] {
        let (s, v) = router(&webui_key, path, body);
        assert_ne!(s, 200, "SC-003: a client key reached {path}: {v}");
    }

    // US4 (FR-015): each call is recorded without its content.
    let rows = "agent = 'sesh' AND connector = 'model'";
    assert!(
        stack.audit_count(&format!("{rows} AND outcome = 'allowed'")) >= 3,
        "FR-015: a row per call"
    );
    for purpose in ["check-text", "check-embed", "check-rerank"] {
        assert_ne!(
            stack.audit_count(&format!("{rows} AND method = '{purpose}'")),
            0,
            "{purpose}"
        );
    }
    let recorded = stack.sql(&format!(
        "SELECT string_agg(args_summary::text || coalesce(reason, ''), ' ') FROM audit WHERE {rows}"
    ));
    for content in ["dipstick", "ferry", "color", "embedding model answers"] {
        assert!(
            !recorded.contains(content),
            "FR-015: {content} in the audit log: {recorded}"
        );
    }
    assert!(recorded.contains("\"owner\": \"sesh\""), "{recorded}");

    // research R1: the gateway reaches the router on its own network, and
    // the router reaches no gateway listener there.
    let (ok, out) = stack.bash_in(
        "gateway",
        "timeout 5 bash -c 'exec 3<>/dev/tcp/litellm/4000'",
    );
    assert!(ok, "the gateway can't reach the router: {out}");
    let nets = stack.networks_of("gateway");
    assert!(nets.to_string().contains("gateway-model"), "{nets}");

    // specs/014: the gateway's router key rotates, and the channel works
    // with the new one.
    stack.rotate_each(&[STACK], &["GATEWAY_ROUTER_KEY"], |_| {
        let check = channel_check(&stack, &[STACK]);
        assert_eq!(check["status"], "pass", "after rotating the key: {check}");
    });
    assert_ne!(stack.secret("GATEWAY_ROUTER_KEY"), gateway_key);
    let (s, _) = router(&gateway_key, "/v1/chat/completions", chat("sesh-vision"));
    assert_ne!(s, 200, "the old key still works");

    // Without the inference stack: sesh-vision follows agent-main (the
    // stub here), and the stub answers search's two aliases as well
    // (specs/027), so all three answer.
    let up = stack.sesh(&["up"]);
    assert!(
        up.status.success(),
        "{}",
        String::from_utf8_lossy(&up.stderr)
    );
    let check = channel_check(&stack, &[]);
    assert_eq!(check["status"], "pass", "{check}");
    let detail = check["detail"].as_str().unwrap();
    for alias in ["sesh-vision", "sesh-embed", "sesh-rerank"] {
        assert!(detail.contains(alias), "{alias} in {detail}");
    }
}
