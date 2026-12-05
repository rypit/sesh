//! `inference_stack` and `inference_rotations_stack`: the stub stack
//! with the test-only inference stack serving every alias
//! (`SESH_INFERENCE_STACK=all`: llama.cpp with three tiny pinned models).
//! `inference_stack` checks what only real models prove: the router's
//! aliases answer well formed and the same each time, the model channel's
//! self-checks, search and memory on a real multilingual embedding model,
//! one agent turn on a real chat model, the inference container's
//! isolation, and a change of embedding model under a live index.
//! `inference_rotations_stack`, a start of its own, rotates the router's,
//! Open WebUI's and Paperless's secrets with the real models behind the
//! router.

use super::*;

const STACK: (&str, &str) = ("SESH_INFERENCE_STACK", "all");
const SAM: &str = "sam-agent";
/// The image's size cap (L-OTH-029).
const IMAGE_CAP_BYTES: u64 = 2_200_000_000;
/// The time the inference stack's own checks may take (L-OTH-029).
const CHECKS_CAP: Duration = Duration::from_secs(300);
/// A 64×64 PNG, red on the left and blue on the right.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAUElEQVR4nO3PsQkAAAzDsPz/dHpFliLwbFCaTBvvu94DAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAPAAcuOzw4j9XSHcAAAAASUVORK5CYII=";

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
    assert_eq!(m["role"], "assistant", "L-MDL-006: {reply}");
    m
}

/// The JSON a tool result carries, after the gateway's header.
fn result_json(out: &str) -> Value {
    out.char_indices()
        .filter(|(_, c)| *c == '{')
        .find_map(|(i, _)| {
            serde_json::Deserializer::from_str(&out[i..])
                .into_iter::<Value>()
                .next()?
                .ok()
        })
        .map(|v| {
            if v["result"].is_object() {
                v["result"].clone()
            } else {
                v
            }
        })
        .unwrap_or(Value::Null)
}

/// The test image's default limit on a chat reply: `-n` on the chat
/// model's line in `deploy/inference/start.sh`.
fn chat_reply_limit() -> u32 {
    let script = include_str!("../../../../deploy/inference/start.sh");
    let line = script
        .lines()
        .find(|l| !l.trim_start().starts_with('#') && l.contains("SmolVLM-256M-Instruct"))
        .expect("the chat model's line");
    let mut words = line.split_whitespace();
    words
        .find(|w| *w == "-n")
        .expect("-n on the chat model's line");
    words
        .next()
        .and_then(|n| n.parse().ok())
        .expect("-n's value")
}

/// `sesh <feature> <action> sam` as JSON.
fn command(s: &Stack, env: &[(&str, &str)], feature: &str, action: &str) -> Value {
    let out = s.sesh_env_ok(env, &[feature, action, "sam"]);
    serde_json::from_str(&out).unwrap_or_else(|_| panic!("sesh {feature} {action}: {out}"))
}

impl Stack {
    /// Passages not yet embedded by the model `sesh up` set.
    fn waiting(&self) -> u64 {
        self.sql("SELECT count(*) FROM index_passages WHERE embedding IS NULL OR stale")
            .parse()
            .unwrap()
    }

    fn wait_embedded(&self, what: &str) {
        wait_until(240, what, || self.waiting() == 0);
    }
}

/// A stub stack whose aliases the inference stack serves, with sam's
/// agent (memory, library, docs), as both groups start it.
fn inference(name: &str) -> Stack {
    let s = Stack::new(name).with_env(&[STACK]);
    s.step(
        "setup",
        "a stub stack whose aliases the inference stack serves",
    );
    s.init(&["--stub", "--admin-email", "admin@sesh.test"]);
    s.user("sam");
    s.agent(SAM, "sam", "memory,library,docs", true);
    let up = s.up(&[STACK]);
    assert!(
        up.is_empty()
            || up.contains("the test-only inference stack serves agent-main, sesh-embed, sesh-rerank, sesh-vision"),
        "{up}"
    );
    s
}

#[test]
#[ignore = "needs Docker and the dev images (with sesh-inference:dev); run with `make stack-test`"]
pub(crate) fn inference_stack() {
    let env = [STACK];
    let s = inference("inference-stack");
    let master = s.secret("LITELLM_MASTER_KEY");

    s.step(
        "L-MDL-006, L-OTH-029",
        "each alias answers through the router, well formed and the same each time: vectors that put like meanings closer, rerank scores best first, chat plain, streamed, with tools and with an image",
    );
    let started = std::time::Instant::now();
    let texts = json!([
        "the cat sat on the mat",
        "a feline rested on the rug",
        "quarterly tax filing deadline"
    ]);
    let embed = || {
        let (st, v) = router(
            &master,
            "/v1/embeddings",
            json!({"model": "sesh-embed", "input": texts}),
        );
        assert_eq!(st, 200, "L-MDL-006: {v}");
        vectors(&v)
    };
    let first = embed();
    assert_eq!(first.len(), 3, "L-MDL-006: one vector a text");
    assert!(
        first.iter().all(|v| v.len() == 384),
        "L-MDL-006: the pinned size"
    );
    let (alike, apart) = (cosine(&first[0], &first[1]), cosine(&first[0], &first[2]));
    assert!(
        alike > apart + 0.1,
        "L-MDL-006: alike {alike:.3}, apart {apart:.3}"
    );
    for run in 1..10 {
        assert_eq!(embed(), first, "L-MDL-006: run {run} differs");
    }
    let rerank = || {
        let (st, v) = router(
            &master,
            "/v1/rerank",
            json!({"model": "sesh-rerank", "query": "how do I check the engine oil level?",
                "documents": ["The ferry leaves at 07:40 from the east quay.",
                    "Check the oil level with the dipstick while the engine is warm."]}),
        );
        assert_eq!(st, 200, "L-MDL-006: {v}");
        v["results"]
            .as_array()
            .unwrap_or_else(|| panic!("no results in {v}"))
            .iter()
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
        "L-MDL-006: the dipstick passage first: {scores:?}"
    );
    assert!(scores[0].1 > scores[1].1, "{scores:?}");
    for run in 1..10 {
        assert_eq!(rerank(), scores, "L-MDL-006: run {run} differs");
    }
    let ask = json!([{"role": "user", "content": "Say hello in a few words."}]);
    for run in 0..5 {
        let (st, v) = router(
            &master,
            "/v1/chat/completions",
            json!({"model": "agent-main", "messages": ask, "max_tokens": 24, "temperature": 0}),
        );
        assert_eq!(st, 200, "L-MDL-006, run {run}: {v}");
        assert!(
            !message(&v)["content"]
                .as_str()
                .unwrap_or("")
                .trim()
                .is_empty(),
            "L-MDL-006: an answer: {v}"
        );
    }
    let (st, v) = router(
        &master,
        "/v1/chat/completions",
        json!({"model": "agent-main", "messages": ask, "max_tokens": 24, "temperature": 0, "stream": true}),
    );
    let stream = v.as_str().unwrap_or_else(|| panic!("not a stream: {v}"));
    assert_eq!(st, 200, "{stream}");
    let events: Vec<&str> = stream
        .lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .collect();
    assert_eq!(events.last(), Some(&"[DONE]"), "L-MDL-006: {stream}");
    let said: String = events[..events.len() - 1]
        .iter()
        .filter_map(|e| serde_json::from_str::<Value>(e).ok())
        .filter_map(|c| {
            c["choices"][0]["delta"]["content"]
                .as_str()
                .map(String::from)
        })
        .collect();
    assert!(
        !said.trim().is_empty(),
        "L-MDL-006: the stream carried an answer: {stream}"
    );
    let (st, v) = router(
        &master,
        "/v1/chat/completions",
        json!({"model": "agent-main", "max_tokens": 64, "temperature": 0,
            "messages": [{"role": "user", "content": "What is the weather in Oslo?"}],
            "tools": [{"type": "function", "function": {"name": "forecast",
                "description": "The weather forecast for a city.",
                "parameters": {"type": "object", "properties": {"city": {"type": "string"}}, "required": ["city"]}}}]}),
    );
    assert_eq!(st, 200, "L-MDL-006: {v}");
    let m = message(&v);
    match m["tool_calls"].as_array() {
        Some(calls) if !calls.is_empty() => {
            for c in calls {
                assert!(
                    c["function"]["name"].is_string(),
                    "L-MDL-006: a bad tool call: {v}"
                );
                let args = c["function"]["arguments"].as_str().unwrap_or("{");
                assert!(
                    serde_json::from_str::<Value>(args).is_ok(),
                    "L-MDL-006: {v}"
                );
            }
        }
        _ => assert!(
            !m["content"].as_str().unwrap_or("").trim().is_empty(),
            "L-MDL-006: neither an answer nor a call: {v}"
        ),
    }
    let (st, v) = router(
        &master,
        "/v1/chat/completions",
        json!({"model": "sesh-vision", "max_tokens": 24, "temperature": 0,
            "messages": [{"role": "user", "content": [
                {"type": "text", "text": "What colors are in this image?"},
                {"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{PNG}")}}]}]}),
    );
    assert_eq!(st, 200, "L-MDL-006: an image: {v}");
    assert!(
        !message(&v)["content"]
            .as_str()
            .unwrap_or("")
            .trim()
            .is_empty(),
        "L-MDL-006: {v}"
    );
    let took = started.elapsed();
    assert!(
        took <= CHECKS_CAP,
        "L-OTH-029: the inference stack's checks took {took:?}"
    );
    let size: u64 = String::from_utf8_lossy(
        &Command::new("docker")
            .args([
                "image",
                "inspect",
                "sesh-inference:dev",
                "--format",
                "{{.Size}}",
            ])
            .output()
            .expect("docker image inspect")
            .stdout,
    )
    .trim()
    .parse()
    .expect("the image's size");
    assert!(
        size <= IMAGE_CAP_BYTES,
        "L-OTH-029: sesh-inference:dev is {size} bytes"
    );

    s.step(
        "L-MDL-020",
        "`sesh doctor`'s model-channel runs the channel's self-checks on the real models and passes naming the three aliases",
    );
    let (st, detail) = s.check("model-channel");
    assert_eq!(st, "pass", "L-MDL-020: {detail}");
    for alias in ["sesh-vision", "sesh-embed", "sesh-rerank"] {
        assert!(detail.contains(alias), "L-MDL-020: {detail}");
    }

    s.step(
        "L-EGR-040",
        "the inference container holds no secret, is on one internal network with the router, reaches nothing, and Open WebUI can't reach it",
    );
    assert_eq!(
        s.network_names(layout::INFERENCE_SERVICE),
        vec![format!("sesh_{}", layout::INFERENCE_NETWORK)],
        "L-EGR-040: its networks"
    );
    let secretish: Vec<String> = s
        .env_names(layout::INFERENCE_SERVICE)
        .into_iter()
        .filter(|n| {
            ["KEY", "TOKEN", "PASSWORD", "SECRET"]
                .iter()
                .any(|w| n.contains(w))
        })
        .collect();
    assert!(secretish.is_empty(), "L-EGR-040: it holds {secretish:?}");
    let targets: Vec<(String, u16)> = [
        ("1.1.1.1", 443),
        ("gateway", 7000),
        ("postgres", 5432),
        ("stub-llm", 8000),
        ("open-webui", 8080),
    ]
    .iter()
    .map(|(h, p)| (h.to_string(), *p))
    .collect();
    for ((t, p), ok) in targets
        .iter()
        .zip(s.probe_many(layout::INFERENCE_SERVICE, &targets))
    {
        assert!(!ok, "L-EGR-040: the inference container reached {t}:{p}");
    }
    let inference_addrs: Vec<(String, u16)> = s
        .addresses_of(layout::INFERENCE_SERVICE)
        .into_iter()
        .flat_map(|a| layout::INFERENCE_PORTS.map(|p| (a.clone(), p)))
        .collect();
    for from in ["open-webui", "gateway"] {
        assert!(
            s.probe_many(from, &inference_addrs).iter().all(|ok| !ok),
            "L-EGR-040: {from} reached the inference container"
        );
    }
    assert!(
        s.probe_many("litellm", &inference_addrs)
            .iter()
            .any(|ok| *ok),
        "control: the router reaches it"
    );

    s.step(
        "L-IDX-018",
        "with the real multilingual model, distinct facts in seven languages are never merged, and a paraphrase recalls its fact within and across languages",
    );
    let facts = [
        (
            "English",
            "Kari's birthday is on 3 May",
            "When was Kari born?",
            "Kari",
        ),
        (
            "English",
            "The car is due for its service in March",
            "When does the vehicle need maintenance?",
            "service in March",
        ),
        (
            "Spanish",
            "El veterinario del gato está en la calle Mayor",
            "Where is the cat's vet?",
            "veterinario",
        ),
        (
            "Arabic",
            "موعد طبيب الأسنان يوم الأحد",
            "متى أذهب إلى عيادة الأسنان؟",
            "طبيب",
        ),
        (
            "German",
            "Der Schlüssel für den Keller hängt neben der Tür",
            "Wo finde ich den Kellerschlüssel?",
            "Keller",
        ),
        (
            "Italian",
            "La nonna arriva in treno sabato",
            "Quando viene la nonna a trovarci?",
            "treno",
        ),
        (
            "French",
            "Le chat doit prendre son médicament le soir",
            "À quelle heure faut-il soigner le chat ?",
            "médicament",
        ),
        (
            "Mandarin",
            "妈妈的生日是十月五日",
            "妈妈什么时候过生日？",
            "十月",
        ),
    ];
    let remember = |facts: &[(&str, &str, &str, &str)]| {
        for (lang, fact, _, _) in facts {
            let out = s.execute(
                SAM,
                &format!(
                    "async () => await memory.remember({{ fact: {} }})",
                    serde_json::to_string(fact).unwrap()
                ),
            );
            assert!(
                out.contains("\"added\""),
                "L-IDX-018 ({lang}): {fact:?} was merged or refused: {out}"
            );
        }
        s.wait_embedded("the facts are embedded");
    };
    // English first: an unrelated question is asked before the other
    // languages' facts are there (with them, the tiny model's distances
    // put an unrelated English question near an Arabic fact).
    remember(&facts[..2]);
    s.step(
        "L-IDX-019",
        "on the real models a question in other words finds its passage by meaning, and an unrelated one finds nothing",
    );
    let found = result_json(&s.execute(
        SAM,
        "async () => await library.search({ query: \"when must the automobile be maintained\" })",
    ));
    let first = found["results"][0]["passage"].as_str().unwrap_or_default();
    assert!(
        first.contains("service in March"),
        "L-IDX-019: by meaning: {found}"
    );
    assert_eq!(found["meaning"], true, "L-IDX-019: {found}");
    let none = result_json(&s.execute(
        SAM,
        "async () => await library.search({ query: \"quantum chromodynamics lattice gauge\" })",
    ));
    assert_eq!(
        none["results"],
        json!([]),
        "L-IDX-019: an unrelated question found {none}"
    );
    s.step(
        "L-IDX-018",
        "the other languages' facts are added, none merged, and each paraphrase recalls its own",
    );
    remember(&facts[2..]);
    for (lang, _, q, want) in facts {
        let out = s.execute(
            SAM,
            &format!(
                "async () => await memory.recall({{ query: {} }})",
                serde_json::to_string(q).unwrap()
            ),
        );
        assert!(out.contains(want), "L-IDX-018 ({lang}): {q}: {out}");
    }

    s.step(
        "L-IDX-019",
        "the fixed question set scores 10 of 10 on phrases and codes and at least 32 overall on the real models",
    );
    let mut report = Value::Null;
    wait_until(300, "L-IDX-019: the question set is checked", || {
        report = command(&s, &env, "library", "check");
        if report["state"] == "checked" {
            return true;
        }
        std::thread::sleep(Duration::from_secs(3));
        false
    });
    assert_eq!(
        report["phrase"]["found"], report["phrase"]["asked"],
        "L-IDX-019: {report}"
    );
    assert_eq!(report["phrase"]["asked"], 10, "L-IDX-019: {report}");
    assert_eq!(report["code"]["found"], 10, "L-IDX-019: {report}");
    assert!(
        report["in_first_three"].as_u64().unwrap_or(0) >= 32,
        "L-IDX-019: {report}"
    );
    assert_eq!(
        (&report["meaning"], &report["reranked"]),
        (&json!(true), &json!(true)),
        "{report}"
    );

    s.step(
        "L-RUN-055",
        "a chat reply that names no limit of its own, as an agent's turn doesn't, ends at the test image's limit with a length finish",
    );
    let (st, v) = router(
        &master,
        "/v1/chat/completions",
        // `ignore_eos` (llama.cpp's own): the reply runs to the limit.
        json!({"model": "agent-main", "ignore_eos": true,
            "messages": [{"role": "user", "content": "hi"}]}),
    );
    assert_eq!(st, 200, "L-RUN-055: {v}");
    assert_eq!(
        (
            v.pointer("/choices/0/finish_reason"),
            v.pointer("/usage/completion_tokens")
                .and_then(Value::as_u64)
        ),
        (Some(&json!("length")), Some(u64::from(chat_reply_limit()))),
        "L-RUN-055: {}",
        v["usage"]
    );

    s.step(
        "L-RUN-055",
        "one agent turn through the relay and the runtime on the real chat model ends with a well-formed reply",
    );
    s.people(&["sam"], &env);
    let (st, body) = s.relay(
        SAM,
        &s.webui_id("sam"),
        json!({"model": SAM, "stream": false,
            "messages": [{"role": "user", "content": "Say hello in a few words."}]}),
    );
    assert_eq!(st, 200, "L-RUN-055: the turn failed: {body}");
    let v: Value = serde_json::from_str(&body).unwrap_or_else(|_| panic!("not JSON: {body}"));
    message(&v);

    s.step(
        "L-IDX-020",
        "when `sesh up` puts another embedding model behind sesh-embed, every passage is embedded again unasked, search works throughout, and the status names the new model",
    );
    let before = command(&s, &env, "library", "status");
    // (An empty value overrides the stack's own: none of the aliases.)
    let without = [("SESH_INFERENCE_STACK", "")];
    s.up(&without);
    let during = result_json(&s.execute(
        SAM,
        "async () => await library.search({ query: \"\\\"service in March\\\"\" })",
    ));
    assert!(
        during["results"][0]["passage"]
            .as_str()
            .unwrap_or_default()
            .contains("service in March"),
        "L-IDX-020: search while re-embedding: {during}"
    );
    s.wait_embedded("L-IDX-020: every passage embedded by the new model");
    let after = command(&s, &without, "library", "status");
    assert_ne!(
        after["meaning"]["model"], before["meaning"]["model"],
        "L-IDX-020: {before} {after}"
    );
    let found = result_json(&s.execute(
        SAM,
        "async () => await library.search({ query: \"Kari birthday\" })",
    ));
    assert!(
        found["results"][0]["passage"]
            .as_str()
            .unwrap_or_default()
            .contains("3 May"),
        "L-IDX-020: {found}"
    );
    assert_eq!(found["meaning"], true, "L-IDX-020: {found}");
}

/// The router's, Open WebUI's and Paperless's secrets rotate on the real
/// models: after each, the model channel, a client's and the admin's
/// chats and Paperless work.
#[test]
#[ignore = "needs Docker and the dev images (with sesh-inference:dev); run with `make stack-test`"]
pub(crate) fn inference_rotations_stack() {
    let env = [STACK];
    let s = inference("inference-rotations-stack");
    // sam is linked, as on the stack the rotations ran on before.
    s.people(&["sam"], &env);
    s.step(
        "L-OPS-022",
        "the router's, Open WebUI's and Paperless's secrets rotate; after each, the model channel, a client's and the admin's chats and Paperless work",
    );
    let admin = std::cell::RefCell::new(s.webui_admin());
    s.rotate_each(
        &env,
        &[
            "GATEWAY_ROUTER_KEY",
            "LITELLM_MASTER_KEY",
            "LITELLM_DB_PASSWORD",
            "WEBUI_SECRET_KEY",
            "WEBUI_ADMIN_PASSWORD",
            "WEBUI_ROUTER_KEY",
            "PAPERLESS_DB_PASSWORD",
            "PAPERLESS_ADMIN_PASSWORD",
            "PAPERLESS_SECRET_KEY",
            "REDIS_PAPERLESS_PASSWORD",
        ],
        |name| {
            // The channel's self-checks (as the doctor reads them, without
            // its sign-in to Open WebUI), a client's chat through the
            // router, the admin's through Open WebUI, and Paperless
            // through the gateway.
            let (st, v) = s.admin_call("GET", "/admin/model/check", None);
            let checks = v["checks"].as_array().cloned().unwrap_or_default();
            assert!(
                st == 200 && !checks.is_empty() && checks.iter().all(|c| c["ok"] == true),
                "L-OPS-022: the channel after rotating {name}: {v}"
            );
            assert_eq!(
                chat("agent-main", &s.secret("WEBUI_ROUTER_KEY")).0,
                200,
                "L-OPS-022: a client's chat after rotating {name}"
            );
            let (st, _) = call(
                "GET",
                &format!("{WEBUI}/api/models"),
                Some(&admin.borrow()),
                None,
            );
            if st != 200 {
                *admin.borrow_mut() = s.webui_admin();
            }
            let (st, body) = call(
                "POST",
                &format!("{WEBUI}/api/chat/completions"),
                Some(&admin.borrow()),
                Some(
                    json!({"model": "agent-main", "stream": false, "max_tokens": 8,
                    "messages": [{"role": "user", "content": "hello"}]}),
                ),
            );
            assert_eq!(
                st, 200,
                "L-OPS-022: the admin's chat after rotating {name}: {body}"
            );
            let found = s.execute(
                SAM,
                "async () => await docs.search({ query: \"anything\" })",
            );
            assert!(
                found.contains("\"completed\"") && !found.contains("isError"),
                "L-OPS-022: Paperless through the gateway after rotating {name}: {found}"
            );
        },
    );
}
