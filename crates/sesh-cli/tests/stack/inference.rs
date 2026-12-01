use super::*;

// ---- Feature 025: an inference stack for tests (specs/025-inference-stack) ----

const STACK: (&str, &str) = ("SESH_INFERENCE_STACK", "all");
const STACK_AGENT: &str = "sam-agent";
/// The image's size cap (specs/025 FR-013, research.md R7): 2.2 GB since
/// specs/027 made the embedding model a multilingual one (ADR 0034).
const IMAGE_CAP_BYTES: u64 = 2_200_000_000;
/// The time the inference stack's own checks may take (FR-013).
const CHECKS_CAP: Duration = Duration::from_secs(300);
/// A 64×64 PNG, red on the left and blue on the right.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAUElEQVR4nO3PsQkAAAzDsPz/dHpFliLwbFCaTBvvu94DAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAPAAcuOzw4j9XSHcAAAAASUVORK5CYII=";

/// A call to the alias router with `key`.
fn router(key: &str, path: &str, body: Value) -> (u16, Value) {
    call("POST", &format!("{ROUTER}{path}"), Some(key), Some(body))
}

fn cosine(a: &[f64], b: &[f64]) -> f64 {
    let dot: f64 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    dot / (norm(a) * norm(b))
}

fn vectors(reply: &Value) -> Vec<Vec<f64>> {
    reply["data"]
        .as_array()
        .unwrap_or_else(|| panic!("no vectors in {reply}"))
        .iter()
        .map(|d| {
            d["embedding"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_f64().unwrap())
                .collect()
        })
        .collect()
}

/// A chat reply's message, checked for the standard shape.
fn message(reply: &Value) -> &Value {
    let m = &reply["choices"][0]["message"];
    assert_eq!(m["role"], "assistant", "FR-004: {reply}");
    m
}

#[test]
#[ignore = "needs Docker and the dev images (with sesh-inference:dev); run with `make stack-test`"]
pub(crate) fn inference_stack() {
    let stack = Stack::new("inference-stack");
    stack.sesh_ok(&["init", "--stub", "--admin-email", "admin@sesh.test"]);
    stack.sesh_ok(&["user", "add", "sam"]);
    stack.sesh_ok(&[
        "agent",
        "add",
        STACK_AGENT,
        "--connectors",
        "search",
        "--runtime",
        "agents-sdk",
        "--owner",
        "sam",
    ]);

    // US3 (FR-011): refused in the strict stack and for an unknown alias,
    // before anything starts.
    let strict = stack.sesh_env(&[STACK, ("SESH_STUB_STRICT", "1")], &["up"]);
    assert!(
        !strict.status.success(),
        "FR-011: strict accepted SESH_INFERENCE_STACK"
    );
    assert!(
        String::from_utf8_lossy(&strict.stderr).contains("SESH_STUB_STRICT"),
        "{}",
        String::from_utf8_lossy(&strict.stderr)
    );
    let unknown = stack.sesh_env(&[("SESH_INFERENCE_STACK", "agent-small")], &["up"]);
    assert!(!unknown.status.success(), "an unknown alias was accepted");

    // US4 (FR-008): the inference stack serves the four aliases.
    let up = stack.sesh_env(&[STACK], &["up"]);
    let up_out = String::from_utf8_lossy(&up.stdout).into_owned();
    assert!(
        up.status.success(),
        "sesh up: {up_out}{}",
        String::from_utf8_lossy(&up.stderr)
    );
    assert!(
        up_out.contains(
            "the test-only inference stack serves agent-main, sesh-embed, sesh-rerank, sesh-vision"
        ),
        "{up_out}"
    );
    let master = stack.secret("LITELLM_MASTER_KEY");
    let started = std::time::Instant::now();

    // US1 (FR-002, SC-001): embeddings through the router, 20 times the
    // same; texts alike are closer than texts that aren't.
    let texts = json!([
        "the cat sat on the mat",
        "a feline rested on the rug",
        "quarterly tax filing deadline"
    ]);
    let embed = || {
        let (s, v) = router(
            &master,
            "/v1/embeddings",
            json!({"model": "sesh-embed", "input": texts}),
        );
        assert_eq!(s, 200, "FR-002: {v}");
        vectors(&v)
    };
    let first = embed();
    assert_eq!(first.len(), 3, "one vector per text");
    assert!(first.iter().all(|v| v.len() == 384), "the declared size");
    let (alike, apart) = (cosine(&first[0], &first[1]), cosine(&first[0], &first[2]));
    // The multilingual E5 model (specs/027) packs its similarities into
    // a narrow band: about 0.87 for these two alike, 0.74 apart.
    assert!(
        alike > apart + 0.1,
        "US1: alike {alike:.3}, apart {apart:.3}"
    );
    for run in 1..20 {
        assert_eq!(embed(), first, "FR-002, FR-019: run {run} differs");
    }

    // US1 (FR-003): rerank through the router, 20 times the same; the
    // passage that answers comes first.
    let rerank = || {
        let (s, v) = router(
            &master,
            "/v1/rerank",
            json!({"model": "sesh-rerank",
            "query": "how do I check the engine oil level?",
            "documents": [
                "The ferry leaves at 07:40 from the east quay.",
                "Check the oil level with the dipstick while the engine is warm."
            ]}),
        );
        assert_eq!(s, 200, "FR-003: {v}");
        let r = v["results"]
            .as_array()
            .unwrap_or_else(|| panic!("no results in {v}"));
        assert_eq!(r.len(), 2, "a score for each passage: {v}");
        r.iter()
            .map(|x| {
                (
                    x["index"].as_u64().unwrap(),
                    x["relevance_score"].as_f64().unwrap(),
                )
            })
            .collect::<Vec<_>>()
    };
    let scores = rerank();
    assert_eq!(
        scores[0].0, 1,
        "US1: the dipstick passage first: {scores:?}"
    );
    assert!(scores[0].1 > scores[1].1, "{scores:?}");
    for run in 1..20 {
        assert_eq!(rerank(), scores, "FR-003, FR-019: run {run} differs");
    }

    // US2 (FR-004, FR-009): a real model answers a chat; only the shape is
    // checked, never the words.
    let ask = json!([{"role": "user", "content": "Say hello in a few words."}]);
    for run in 0..20 {
        let (s, v) = router(
            &master,
            "/v1/chat/completions",
            json!({"model": "agent-main", "messages": ask, "max_tokens": 24, "temperature": 0}),
        );
        assert_eq!(s, 200, "FR-004, run {run}: {v}");
        let text = message(&v)["content"].as_str().unwrap_or("");
        assert!(!text.trim().is_empty(), "an answer came: {v}");
    }
    // Streamed: a well-formed stream that ends properly.
    let (s, v) = router(
        &master,
        "/v1/chat/completions",
        json!({"model": "agent-main", "messages": ask, "max_tokens": 24, "temperature": 0, "stream": true}),
    );
    let stream = v.as_str().unwrap_or_else(|| panic!("not a stream: {v}"));
    assert_eq!(s, 200, "{stream}");
    let events: Vec<&str> = stream
        .lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .collect();
    assert_eq!(events.last(), Some(&"[DONE]"), "FR-004: {stream}");
    let mut said = String::new();
    for e in &events[..events.len() - 1] {
        let chunk: Value = serde_json::from_str(e).unwrap_or_else(|_| panic!("a bad chunk: {e}"));
        if let Some(t) = chunk["choices"][0]["delta"]["content"].as_str() {
            said.push_str(t);
        }
    }
    assert!(
        !said.trim().is_empty(),
        "the stream carried an answer: {stream}"
    );
    // With tools offered: an answer or a tool call, either well formed.
    let (s, v) = router(
        &master,
        "/v1/chat/completions",
        json!({"model": "agent-main", "max_tokens": 64, "temperature": 0,
            "messages": [{"role": "user", "content": "What is the weather in Oslo?"}],
            "tools": [{"type": "function", "function": {"name": "forecast",
                "description": "The weather forecast for a city.",
                "parameters": {"type": "object", "properties": {"city": {"type": "string"}}, "required": ["city"]}}}]}),
    );
    assert_eq!(s, 200, "FR-004: {v}");
    let m = message(&v);
    let text = m["content"].as_str().unwrap_or("");
    match m["tool_calls"].as_array() {
        Some(calls) if !calls.is_empty() => {
            for c in calls {
                assert!(c["function"]["name"].is_string(), "a bad tool call: {v}");
                let args = c["function"]["arguments"].as_str().unwrap_or("{");
                assert!(
                    serde_json::from_str::<Value>(args).is_ok(),
                    "a tool call's arguments aren't JSON: {v}"
                );
            }
        }
        _ => assert!(!text.trim().is_empty(), "neither an answer nor a call: {v}"),
    }

    // US6: the same tiny model takes an image, under its own alias.
    let (s, v) = router(
        &master,
        "/v1/chat/completions",
        json!({"model": "sesh-vision", "max_tokens": 24, "temperature": 0,
            "messages": [{"role": "user", "content": [
                {"type": "text", "text": "What colors are in this image?"},
                {"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{PNG}")}}]}]}),
    );
    assert_eq!(s, 200, "US6: {v}");
    assert!(
        !message(&v)["content"]
            .as_str()
            .unwrap_or("")
            .trim()
            .is_empty(),
        "US6: {v}"
    );
    let checks = started.elapsed();

    // research.md R4: the added aliases are in no client key.
    let (s, v) = router(
        &stack.secret("WEBUI_ROUTER_KEY"),
        "/v1/embeddings",
        json!({"model": "sesh-embed", "input": ["x"]}),
    );
    assert_ne!(s, 200, "Open WebUI's key reached sesh-embed: {v}");

    // US3 (FR-012): only the router reaches it, and it reaches nothing.
    for target in [
        "1.1.1.1/443",
        "gateway/7000",
        "postgres/5432",
        "stub-llm/8000",
    ] {
        let (ok, out) = stack.bash_in(
            "inference",
            &format!("timeout 5 bash -c 'exec 3<>/dev/tcp/{target}'"),
        );
        assert!(!ok, "FR-012: the inference stack reached {target}: {out}");
    }
    let (ok, out) = stack.bash_in(
        "open-webui",
        "timeout 5 bash -c 'exec 3<>/dev/tcp/inference/8001'",
    );
    assert!(!ok, "FR-012: Open WebUI reached the inference stack: {out}");
    let doctor = stack.sesh_env(&[STACK], &["doctor", "--json"]);
    let checks_json: Value = serde_json::from_slice(&doctor.stdout).expect("doctor --json");
    assert_eq!(
        status_of(&checks_json, "network-layout"),
        "pass",
        "{checks_json}"
    );

    // US2: one agent turn through the runtime, on the tiny chat model. It
    // may answer anything; the turn must complete.
    stack.chat_user("sam", &[STACK]);
    let (s, body) = relay_chat(
        &stack,
        STACK_AGENT,
        &stack.webui_id("sam"),
        "Say hello in a few words.",
    );
    assert_eq!(s, 200, "US2: the turn failed: {body}");
    let v: Value = serde_json::from_str(&body).unwrap_or_else(|_| panic!("not JSON: {body}"));
    assert_eq!(message(&v)["role"], "assistant", "{body}");

    // US5 (FR-013): the caps.
    let size = Command::new("docker")
        .args([
            "image",
            "inspect",
            "sesh-inference:dev",
            "--format",
            "{{.Size}}",
        ])
        .output()
        .expect("docker image inspect");
    let size: u64 = String::from_utf8_lossy(&size.stdout)
        .trim()
        .parse()
        .expect("the image's size");
    assert!(
        size <= IMAGE_CAP_BYTES,
        "FR-013: sesh-inference:dev is {size} bytes, over {IMAGE_CAP_BYTES}"
    );
    assert!(
        checks <= CHECKS_CAP,
        "FR-013: the inference stack's checks took {checks:?}"
    );
}
