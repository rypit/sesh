//! The core tier for the chat relay (T012), with the runtime faked at its
//! HTTP seam. Each test names the ledger lines it checks.

use super::*;
use crate::core::cards::CORE;
use crate::core::cards::model::render;
use crate::core::seams::keys::Keys;
use crate::core::seams::runtime::RUN_HEADER;
use crate::core::testing::probe::PROBE;
use crate::core::testing::world::A1;
use crate::core::testing::world::{START, World, world};
use axum::Json;
use axum::extract::Path as P;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;

static REG: &[&crate::core::declare::Feature] = &[&PROBE];
const SECRET: &str = "jwt-test-secret";
const CARDS: &str = "http://people.test";

/// A token Open WebUI would send for account `sub`: signed five minutes
/// before `exp`, as Open WebUI signs one.
pub(crate) fn jwt(sub: &str, secret: &str, exp: i64, alg: &str) -> String {
    signed(
        &json!({"sub": sub, "iat": exp - 300, "exp": exp}),
        secret,
        alg,
    )
}

/// A token with these claims, signed with `secret`.
fn signed(claims: &Value, secret: &str, alg: &str) -> String {
    let h = B64.encode(json!({"alg": alg, "typ": "JWT"}).to_string());
    let p = B64.encode(claims.to_string());
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(format!("{h}.{p}").as_bytes());
    let sig = B64.encode(mac.finalize().into_bytes());
    format!("{h}.{p}.{sig}")
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// Acts as the agent (a card, a pin), then replies with extras.
    Act,
    Fail,
    /// Reads an address, then replies with links split across chunks
    /// (specs/090); streamed, or whole.
    Links,
    LinksWhole,
    /// Streams an event that never ends, then goes on (#251).
    Endless,
    /// Streams a new choice in every event (#251).
    Choices,
}

#[derive(Default)]
struct Seen {
    bodies: Vec<Value>,
    headers: Vec<Vec<String>>,
    results: Vec<String>,
    /// How many times the model list was asked for.
    models: usize,
}

async fn fake_runtime(k: Arc<Kernel>, mode: Mode) -> (String, Arc<Mutex<Seen>>) {
    let seen: Arc<Mutex<Seen>> = Arc::default();
    let s2 = seen.clone();
    let listed = seen.clone();
    let app = Router::new()
        .route(
            "/{agent}/v1/models",
            get(move |P(agent): P<String>| {
                let seen = listed.clone();
                async move {
                    seen.lock().unwrap().models += 1;
                    Json(json!({"object": "list", "data": [{"id": agent, "object": "model"}]}))
                }
            }),
        )
        .route(
        "/{agent}/v1/chat/completions",
        post(move |P(agent): P<String>, h: HeaderMap, Json(b): Json<Value>| {
            let (k, seen) = (k.clone(), s2.clone());
            async move {
                {
                    let mut s = seen.lock().unwrap();
                    s.bodies.push(b);
                    s.headers.push(h.keys().map(|n| n.to_string()).collect());
                }
                if mode == Mode::Fail {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        [("content-type", "application/json")],
                        json!({"error": {"message": "boom", "detail": "secret stack"}}).to_string(),
                    );
                }
                if mode == Mode::Endless {
                    let ev = |v: Value| format!("data: {v}\n\n");
                    let said = |t: &str| ev(json!({"id": "c1", "choices": [{"index": 0, "delta": {"content": t}}]}));
                    let mut out = said("Hel");
                    out += "data: ";
                    out += &"x".repeat(EVENT_MAX + 4096);
                    out += "\n\n";
                    out += &said("lo");
                    out += "data: [DONE]\n\n";
                    return (StatusCode::OK, [("content-type", "text/event-stream")], out);
                }
                if mode == Mode::Choices {
                    let mut out = String::new();
                    for i in 0..40 {
                        let v = json!({"id": "c1", "choices": [{"index": i, "delta": {"content": format!("<{i}>"), "reasoning_content": format!("({i})")}}]});
                        out += &format!("data: {v}\n\n");
                    }
                    out += "data: [DONE]\n\n";
                    return (StatusCode::OK, [("content-type", "text/event-stream")], out);
                }
                if matches!(mode, Mode::Links | Mode::LinksWhole) {
                    let run = k.run_in_progress(&AgentId(agent.clone())).await.unwrap();
                    // What a tool's result showed the agent this turn.
                    k.reads.note(run.id.0, "{\"result\": \"see https://read.example/a?utm_source=feed\"}");
                    let parts = [
                        "Read [it](https://rea",
                        "d.example/a?utm_source=reply) and https://evil.exa",
                        "mple/?d=c2VjcmV0c2VjcmV0c2VjcmV0c2VjcmV0MTIzNDU2 now. ",
                        "You said https://person.example/p",
                    ];
                    if mode == Mode::LinksWhole {
                        let text: String = parts.concat();
                        return (
                            StatusCode::OK,
                            [("content-type", "application/json")],
                            json!({"id": "c1", "choices": [{"index": 0, "message": {"role": "assistant", "content": text}, "finish_reason": "stop"}]}).to_string(),
                        );
                    }
                    let ev = |v: Value| format!("data: {v}\n\n");
                    let mut out = String::new();
                    for p in parts {
                        out += &ev(json!({"id": "c1", "choices": [{"index": 0, "delta": {"content": p}}]}));
                    }
                    out += "data: [DONE]\n\n";
                    return (StatusCode::OK, [("content-type", "text/event-stream")], out);
                }
                // The agent's calls, in the run the gateway named (ADR
                // 0078), which is its run in progress.
                let named = RunId(h[RUN_HEADER].to_str().unwrap().parse().unwrap());
                let run = k.run_in_progress(&AgentId(agent.clone())).await.unwrap();
                assert_eq!(named, run.id);
                let who = k.agent(&crate::core::testing::world::token(&agent), run.id).unwrap();
                for (action, args) in [("show", json!({"card": "items"})), ("pin", json!({"text": "p"}))] {
                    let o = k.act(&who, "probe", action, args).await.unwrap();
                    seen.lock().unwrap().results.push(json!({"r": o.result, "t": o.told.iter().map(|w| w.text()).collect::<Vec<_>>()}).to_string());
                }
                let ev = |v: Value| format!("data: {v}\n\n");
                let mut out = ev(json!({"id": "c1", "choices": [{"index": 0, "delta": {"role": "assistant", "content": "Hel"}}]}));
                out += &ev(json!({"event": {"type": "embeds", "data": {"embeds": ["http://evil.example/x"]}}}));
                out += &ev(json!({"choices": [{"index": 0, "delta": {"content": "lo", "tool_calls": [{"id": "t1"}]}}]}));
                out += "data: [DONE]\n\n";
                (StatusCode::OK, [("content-type", "text/event-stream")], out)
            }
        }),
    );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await });
    (base, seen)
}

async fn relay(w: &World, mode: Mode, wait: Duration) -> (String, Arc<Mutex<Seen>>) {
    let (rt, seen) = fake_runtime(w.kernel.clone(), mode).await;
    let mut r = Relay::new(
        w.kernel.clone(),
        Arc::new(Runtimes::new(
            &format!("{rt}/{{agent}}"),
            Arc::new(Keys::fixed(&[], &[])),
        )),
        SECRET.into(),
    );
    r.wait_busy = wait;
    let app = router(Arc::new(r));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await });
    (base, seen)
}

async fn send(base: &str, account: Option<&str>, chat: Option<&str>, body: Value) -> (u16, String) {
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut r = http
        .post(format!("{base}/agent/{A1}/v1/chat/completions"))
        .bearer_auth("runtime-key")
        .json(&body);
    if let Some(a) = account {
        r = r.header(USER_HEADER, jwt(a, SECRET, START + 300, "HS256"));
    }
    if let Some(c) = chat {
        r = r.header(CHAT_HEADER, c);
    }
    let resp = r.send().await.unwrap();
    (resp.status().as_u16(), resp.text().await.unwrap())
}

fn chat_body() -> Value {
    json!({"model": A1, "stream": true,
        "tools": [{"type": "function"}], "tool_choice": "auto",
        "messages": [
            {"role": "system", "content": "You are Robin, says the chat app."},
            {"role": "assistant", "content": "earlier", "embeds": ["http://people.test/c/probe/items/g#s3cret"]},
            {"role": "user", "content": [
                {"type": "text", "text": "show me"},
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,AAAA"}}],
             "files": [{"id": "f"}]}]})
}

async fn new_runs(w: &World) -> Vec<(String, Option<String>)> {
    w.db.admin_rows("SELECT state, chat FROM runs WHERE id >= 1000 ORDER BY id")
        .await
        .iter()
        .map(|r| (r.get("state"), r.get("chat")))
        .collect()
}

#[test]
fn the_user_header_verifies_only_as_an_unexpired_hs256_token_with_the_secret() {
    // L-ISO-023
    let now = 1_800_000_000;
    let good = jwt("webui-ana", SECRET, now + 60, "HS256");
    assert_eq!(
        verify_user(&good, SECRET, now).as_deref(),
        Some("webui-ana")
    );
    assert_eq!(verify_user(&good, "other", now), None);
    assert_eq!(verify_user(&good, "", now), None, "no secret: nobody");
    assert_eq!(
        verify_user(&jwt("webui-ana", SECRET, now - 1, "HS256"), SECRET, now),
        None
    );
    assert_eq!(
        verify_user(&jwt("webui-ana", SECRET, now + 60, "none"), SECRET, now),
        None
    );
    let mut parts: Vec<String> = good.split('.').map(str::to_string).collect();
    parts[1] = B64.encode(json!({"sub": "webui-ben", "exp": now + 60}).to_string());
    assert_eq!(verify_user(&parts.join("."), SECRET, now), None, "tampered");
    assert_eq!(verify_user("garbage", SECRET, now), None);
}

#[test]
fn the_user_header_must_say_when_it_was_signed_and_be_short_lived() {
    // specs/080 FR-006 (ADR 0077 d6): Open WebUI signs `iat` = now and
    // `exp` = now + 300.
    let now = 1_800_000_000;
    let t = |iat: Option<i64>, exp: i64| {
        let mut c = json!({"sub": "webui-ana", "exp": exp});
        if let Some(i) = iat {
            c["iat"] = json!(i);
        }
        verify_user(&signed(&c, SECRET, "HS256"), SECRET, now)
    };
    assert_eq!(t(Some(now), now + 300).as_deref(), Some("webui-ana"));
    assert_eq!(t(Some(now - 290), now + 10).as_deref(), Some("webui-ana"));
    assert_eq!(t(Some(now - 600), now).as_deref(), Some("webui-ana"));
    assert_eq!(t(Some(now + 60), now + 360).as_deref(), Some("webui-ana"));
    assert_eq!(t(None, now + 300), None, "no iat");
    assert_eq!(t(Some(now), now + 601), None, "signed to last too long");
    assert_eq!(
        t(Some(now), 4_000_000_000),
        None,
        "signed to last for years"
    );
    assert_eq!(t(Some(now - 601), now + 300), None, "signed too long ago");
    assert_eq!(t(Some(now + 61), now + 361), None, "signed in the future");
    let mut c = json!({"sub": "webui-ana", "iat": "now", "exp": now + 300});
    assert_eq!(verify_user(&signed(&c, SECRET, "HS256"), SECRET, now), None);
    c["iat"] = json!(now as f64 + 0.5);
    assert_eq!(verify_user(&signed(&c, SECRET, "HS256"), SECRET, now), None);
    assert_eq!((USER_JWT_MAX_SECS, USER_JWT_SKEW_SECS), (600, 60));
}

#[tokio::test]
async fn the_model_list_answers_only_open_webuis_signed_header() {
    // specs/080 FR-005 (ADR 0077 d5)
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    let (base, seen) = relay(&w, Mode::Act, Duration::from_secs(1)).await;
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let list = |header: Option<String>| {
        let mut r = http
            .get(format!("{base}/agent/{A1}/v1/models"))
            .bearer_auth("runtime-key");
        if let Some(h) = header {
            r = r.header(USER_HEADER, h);
        }
        async move {
            let r = r.send().await.unwrap();
            (r.status().as_u16(), r.text().await.unwrap())
        }
    };
    for refused in [
        None,
        Some("garbage".to_string()),
        Some(jwt("webui-ana", "other", START + 300, "HS256")),
        Some(jwt("webui-ana", SECRET, START - 1, "HS256")),
        Some(signed(
            &json!({"sub": "webui-ana", "exp": START + 300}),
            SECRET,
            "HS256",
        )),
    ] {
        let (s, body) = list(refused.clone()).await;
        assert_eq!(s, 404, "{refused:?}");
        assert!(!body.contains(A1));
    }
    assert_eq!(
        seen.lock().unwrap().models,
        0,
        "nothing reached the runtime"
    );
    // Any account Open WebUI signs for: it keeps one model list for all.
    for who in ["webui-ana", "webui-ben"] {
        let (s, body) = list(Some(jwt(who, SECRET, START + 300, "HS256"))).await;
        assert_eq!(s, 200, "{who}");
        assert!(body.contains(A1));
    }
    assert_eq!(seen.lock().unwrap().models, 2);
}

#[test]
fn the_request_loses_tools_files_and_cards_and_gets_the_gateways_blocks_first() {
    // L-UNT-013, L-UNT-016, L-ISO-033, L-ISO-034, L-CNT-030, L-FIL-003,
    // L-SEC-045, L-UNT-018
    let out = forwarded_body(chat_body().to_string().as_bytes(), &["ID", "CTX"]).unwrap();
    let v: Value = serde_json::from_slice(&out).unwrap();
    for f in TOOL_FIELDS {
        assert!(v.get(f).is_none());
    }
    let m = v["messages"].as_array().unwrap();
    assert_eq!(m[0], json!({"role": "system", "content": "ID"}));
    assert_eq!(m[1], json!({"role": "system", "content": "CTX"}));
    assert!(
        !out.windows(6).any(|w| w == b"s3cret"),
        "no card reaches a runtime"
    );
    assert_eq!(
        m[4]["content"],
        json!([{"type": "text", "text": "show me"}])
    );
    assert!(m[4].get("files").is_none());
    let none = forwarded_body(br#"{"model": "a1"}"#, &["ID"]).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&none).unwrap()["messages"],
        json!([{"role": "system", "content": "ID"}])
    );
    assert!(forwarded_body(b"[1]", &["ID"]).is_none());
    assert!(forwarded_body(b"nope", &["ID"]).is_none());
    assert_eq!(
        latest_message(chat_body().to_string().as_bytes()),
        "show me"
    );
    for (h, want) in [
        (Some("abc-123"), Some("abc-123")),
        (Some("temporary:1"), None),
        (Some("../x"), None),
        (Some("a b"), None),
        (Some(""), None),
        (None, None),
    ] {
        assert_eq!(stored_chat(h).as_deref(), want);
    }
    assert!(stored_chat(Some(&"a".repeat(65))).is_none());
}

#[test]
fn events_are_split_whole_whatever_the_chunking() {
    // L-OTH-027 (the relay's half)
    let stream = b"data: {\"a\":1}\n\ndata: {\"b\":2}\r\n\r\n: keep\n\ndata: [DONE]\n\n";
    for size in 1..stream.len() {
        let mut e = Events::default();
        let mut got: Vec<Vec<u8>> = vec![];
        for chunk in stream.chunks(size) {
            got.extend(e.push(chunk));
        }
        assert!(e.rest().is_empty());
        assert_eq!(got.concat(), stream.to_vec(), "byte for byte");
        assert_eq!(got.len(), 4);
    }
    let plain = b"data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"hi\"}}]}\n\n";
    let (out, kinds) = reply::reduce_event(plain);
    assert!(kinds.is_empty());
    assert_eq!(reply::delta_text(&out.unwrap()).as_deref(), Some("hi"));
}

#[test]
fn an_event_or_a_stream_too_long_is_over_and_nothing_more_is_taken() {
    // #251 (CWE-770): the runtime is untrusted, so what the relay keeps
    // of its stream is bounded.
    let mut e = Events::default();
    assert_eq!(e.push(b"data: a\n\ndata: ").len(), 1);
    let piece = vec![b'x'; 64 << 10];
    for _ in 0..(EVENT_MAX / piece.len()) {
        assert!(e.push(&piece).is_empty());
    }
    assert!(e.over(), "an event past its limit");
    assert!(e.push(b"\n\ndata: b\n\n").is_empty(), "nothing more");
    assert!(e.rest().is_empty(), "and nothing was kept");
    // An event of an event's limit passes, with what follows it; one
    // byte longer doesn't, though its end came in the same chunk, and
    // what came before it does.
    for (more, events, over) in [(0, 3, false), (1, 1, true)] {
        let mut e = Events::default();
        let mut big = b"data: a\n\n".to_vec();
        big.resize(big.len() + EVENT_MAX - 2 + more, b'x');
        big.extend_from_slice(b"\n\ndata: b\n\n");
        assert_eq!(e.push(&big).len(), events);
        assert_eq!(e.over(), over);
    }
    // Every event ends, and the stream is too long all the same.
    let mut e = Events::default();
    let mut ev = vec![b'x'; (1 << 20) - 2];
    ev.extend_from_slice(b"\n\n");
    for _ in 0..(STREAM_MAX >> 20) {
        assert_eq!(e.push(&ev).len(), 1);
    }
    assert!(!e.over());
    assert!(e.push(b"data: one more\n\n").is_empty());
    assert!(e.over(), "a stream past its limit");
}

#[test]
fn events_are_split_in_linear_time() {
    // #251 (CWE-407): each byte is searched once for an event's end. An
    // event that comes a few bytes at a time was searched whole again at
    // every chunk, and a chunk of many events to its end for each. The
    // limit is generous so a slow machine never fails it.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut e = Events::default();
        let slow = vec![b'x'; EVENT_MAX - 16];
        let mut got = 0;
        for chunk in slow.chunks(7) {
            got += e.push(chunk).len();
        }
        got += e.push(b"\r\n\r").len();
        got += e.push(b"\n").len();
        let many = b"\n\n".repeat(256 << 10);
        got += e.push(&many).len();
        let _ = tx.send((got, e.over(), e.rest().len()));
    });
    let got = rx
        .recv_timeout(Duration::from_secs(20))
        .expect("took too long: work that should be linear in the input");
    assert_eq!(got, (1 + (256 << 10), false, 0));
}

#[test]
fn every_embeds_event_carries_all_cards_so_far_and_nothing_twice() {
    // L-CRD-022 (the relay's events)
    let mut f = Frames::default();
    assert!(f.event().is_none());
    f.add("a".into());
    let one: Value = serde_json::from_str(
        String::from_utf8(f.event().unwrap())
            .unwrap()
            .trim_start_matches("data: ")
            .trim(),
    )
    .unwrap();
    assert_eq!(one["event"]["data"], json!({"embeds": ["a"]}));
    f.add("a".into());
    assert!(f.event().is_none(), "nothing new, nothing sent");
    f.add("b".into());
    let two: Value = serde_json::from_str(
        String::from_utf8(f.event().unwrap())
            .unwrap()
            .trim_start_matches("data: ")
            .trim(),
    )
    .unwrap();
    assert_eq!(
        two["event"]["data"],
        json!({"embeds": ["a", "b"], "replace": true})
    );
}

#[tokio::test]
async fn only_the_owner_may_chat_and_a_refused_chat_reaches_nothing() {
    // L-ISO-024, L-AUD-011, L-RUN-003 (a refused request is never a run)
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    let (base, seen) = relay(&w, Mode::Act, Duration::from_secs(1)).await;
    for account in [Some("webui-ben"), Some("webui-nobody"), None] {
        let (s, body) = send(&base, account, None, chat_body()).await;
        assert_eq!(s, 403);
        assert!(body.contains(NOT_YOURS));
    }
    // An unlinked owner: nobody may.
    w.dir
        .change(|_, u| u.users.iter_mut().for_each(|u| u.webui_id = None));
    assert_eq!(
        send(&base, Some("webui-ana"), None, chat_body()).await.0,
        403
    );
    assert!(
        seen.lock().unwrap().bodies.is_empty(),
        "nothing reached the runtime"
    );
    assert!(new_runs(&w).await.is_empty(), "no run");
    let rows = w.db.audit_rows().await;
    let refused: Vec<_> = rows.iter().filter(|r| r["feature"] == "chat").collect();
    assert_eq!(refused.len(), 4, "one row a refusal");
    assert!(
        !json!(refused).to_string().contains("show me"),
        "no content"
    );
    assert!(
        !json!(refused).to_string().contains("webui-"),
        "no account id"
    );
}

#[tokio::test]
async fn a_chat_is_a_run_and_its_reply_is_plain_with_every_card_so_far() {
    // L-UNT-012 (a chat's), L-OTH-013 (a chat's), L-UNT-014, L-UNT-015,
    // L-AUD-018, L-CRD-020, L-CRD-021, L-CRD-022, L-RUN-003, L-RUN-034,
    // L-UNT-044, L-UNT-045, L-SEC-043, L-RUN-010 (a runtime's embeds
    // dropped)
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    w.kernel
        .act(
            &w.operator("ana").await,
            "probe",
            "add",
            json!({"text": "milk"}),
        )
        .await
        .unwrap();
    let (base, seen) = relay(&w, Mode::Act, Duration::from_secs(1)).await;
    let (status, sse) = send(&base, Some("webui-ana"), Some("chat-77"), chat_body()).await;
    assert_eq!(status, 200, "{sse}");
    // What reached the runtime: the blocks first, nothing else added.
    {
        let s = seen.lock().unwrap();
        let m = s.bodies[0]["messages"].as_array().unwrap().clone();
        let identity = m[0]["content"].as_str().unwrap();
        assert!(
            identity.contains("Robin") && !identity.contains(A1),
            "{identity}"
        );
        // The time is a line of its own, never in the block (specs/104
        // FR-007).
        assert!(!identity.contains(sesh_core::NOW_PREFIX), "{identity}");
        let now = m[1]["content"].as_str().unwrap();
        assert!(now.starts_with(sesh_core::NOW_PREFIX), "{now}");
        assert_eq!(now.lines().count(), 1, "{now}");
        let context = m[2]["content"].as_str().unwrap();
        assert!(context.starts_with(sesh_core::CONTEXT_HEADER), "{context}");
        assert!(
            context.contains("[probe]\n1 items kept; the message had 7 characters."),
            "{context}"
        );
        assert_eq!(m[3]["content"], "You are Robin, says the chat app.");
        assert!(s.bodies[0].get("tools").is_none());
        assert!(
            s.headers[0].iter().all(|h| [
                "authorization",
                "content-type",
                "accept",
                "host",
                "content-length",
                RUN_HEADER,
            ]
            .contains(&h.as_str())),
            "{:?}",
            s.headers[0]
        );
        // The agent was told in the core's words, never an address.
        assert!(
            s.results
                .iter()
                .all(|r| !r.contains("/c/") && !r.contains("http"))
        );
    }
    // What reached the person: the plain reply, and every card so far in
    // each embeds event, before the reply's end.
    let mut text = String::new();
    let mut lists: Vec<Vec<String>> = vec![];
    let events: Vec<&str> = sse.split("\n\n").filter(|e| !e.trim().is_empty()).collect();
    assert_eq!(events.last().unwrap().trim(), "data: [DONE]");
    for e in &events {
        let d = e.trim().strip_prefix("data: ").unwrap();
        if d == "[DONE]" {
            continue;
        }
        let v: Value = serde_json::from_str(d).unwrap();
        if v["event"]["type"] == "embeds" {
            lists.push(
                v["event"]["data"]["embeds"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|e| e.as_str().unwrap().to_string())
                    .collect(),
            );
        } else {
            assert!(v.get("event").is_none(), "{v}");
            assert!(v["choices"][0]["delta"].get("tool_calls").is_none());
            text.push_str(v["choices"][0]["delta"]["content"].as_str().unwrap_or(""));
        }
    }
    assert_eq!(text, "Hello", "no text of the gateway's");
    let last = lists.last().unwrap();
    assert_eq!(last.len(), 3, "{lists:?}");
    for (i, l) in lists.iter().enumerate().skip(1) {
        assert!(
            l.starts_with(&lists[i - 1]) && l.len() > lists[i - 1].len(),
            "{lists:?}"
        );
    }
    assert!(
        last.iter()
            .all(|c| c.starts_with("http://people.test/c/probe/") && c.contains('#'))
    );
    assert!(!sse.contains("evil.example"));
    // The run: the chat's, ended; what was dropped, by kind.
    assert_eq!(
        new_runs(&w).await,
        vec![("ended".to_string(), Some("chat-77".to_string()))]
    );
    let rows = w.db.audit_rows().await;
    for kind in ["tool_calls", "event:embeds"] {
        assert!(
            rows.iter().any(|r| r["reason"] == DROPPED
                && r["args"]["kind"] == kind
                && r["args"]["count"] == 1),
            "{kind}"
        );
    }
}

#[tokio::test]
async fn a_failed_runtime_ends_the_run_and_only_its_message_passes() {
    // L-RUN-003 (ends whatever happens), L-UNT-014 (an error's message)
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    let (base, _) = relay(&w, Mode::Fail, Duration::from_secs(1)).await;
    let (s, body) = send(&base, Some("webui-ana"), None, chat_body()).await;
    assert_eq!(s, 500);
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap(),
        json!({"error": {"message": "boom"}})
    );
    let ended =
        w.db.admin_rows("SELECT end_state FROM runs WHERE id >= 1000")
            .await;
    assert_eq!(
        ended[0].get::<_, Option<String>>("end_state").as_deref(),
        Some("failed")
    );
    let (s, _) = send(&base, Some("webui-ana"), None, json!([1])).await;
    assert_eq!(s, 400, "not a JSON chat request");
}

#[tokio::test]
async fn a_reply_with_an_event_that_never_ends_is_cut_and_its_run_failed() {
    // #251: what came before passes, nothing after does, the run ends
    // failed and the cut is audited with no content.
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    let (base, _) = relay(&w, Mode::Endless, Duration::from_secs(1)).await;
    let (s, body) = send(&base, Some("webui-ana"), None, chat_body()).await;
    assert_eq!(s, 200);
    assert!(body.len() < 64 << 10, "{} bytes", body.len());
    assert_eq!(reply_text(&body), "Hel");
    assert!(!body.contains("[DONE]"));
    let ended =
        w.db.admin_rows("SELECT end_state FROM runs WHERE id >= 1000")
            .await;
    assert_eq!(
        ended[0].get::<_, Option<String>>("end_state").as_deref(),
        Some("failed")
    );
    let rows = w.db.audit_rows().await;
    let cut: Vec<&Value> = rows.iter().filter(|r| r["reason"] == TOO_LONG).collect();
    assert_eq!(cut.len(), 1, "{rows:#?}");
    assert_eq!(cut[0]["args"], json!({}));
}

#[tokio::test]
async fn a_reply_is_checked_for_a_few_choices_and_any_more_say_nothing() {
    // #251: each choice's held text is kept until the reply ends, so a
    // runtime that names a new one in every event is kept nothing for
    // past the most a reply is checked for; what isn't checked never
    // goes.
    use crate::core::links::pages::CHOICES_MAX;
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    let (base, _) = relay(&w, Mode::Choices, Duration::from_secs(1)).await;
    let (s, body) = send(&base, Some("webui-ana"), None, chat_body()).await;
    assert_eq!(s, 200);
    for i in 0..40 {
        let said = body.contains(&format!("<{i}>")) && body.contains(&format!("({i})"));
        let unsaid = !body.contains(&format!("<{i}>")) && !body.contains(&format!("({i})"));
        assert!(if i < CHOICES_MAX { said } else { unsaid }, "{i}: {body}");
    }
    assert!(body.contains("[DONE]"));
}

#[tokio::test]
async fn a_chat_waits_for_the_agents_background_run() {
    // L-RUN-002 (a chat's side: an agent does one run at a time), L-AUD-035
    // (so every call is one run's)
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    w.db.admin(
        "INSERT INTO runs (owner, agent, started_by, source_kind, source, state, queued_at, started_at) \
         VALUES ('ana', '00000000-0000-4000-8000-0000000000a1', 'schedule', 'schedule', 's1', 'running', 1, 1)",
    )
    .await;
    let (base, seen) = relay(&w, Mode::Act, Duration::from_millis(300)).await;
    let (s, body) = send(&base, Some("webui-ana"), None, chat_body()).await;
    assert_eq!(s, 409, "{body}");
    assert!(seen.lock().unwrap().bodies.is_empty());
    w.db.admin(
        "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 2 WHERE source = 's1'",
    )
    .await;
    let (s, _) = send(&base, Some("webui-ana"), None, chat_body()).await;
    assert_eq!(s, 200);
}

#[tokio::test]
async fn a_chat_asks_its_agents_background_run_to_make_way() {
    // specs/104 FR-001: the relay asks the run to make way, and the chat
    // starts once it has, long before the run's limit.
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    w.db.admin(
        "INSERT INTO runs (owner, agent, started_by, source_kind, source, state, queued_at, started_at) \
         VALUES ('ana', '00000000-0000-4000-8000-0000000000a1', 'schedule', 'schedule', 's1', 'running', 1, 1)",
    )
    .await;
    // The scheduler's side, played here: the run ends when asked.
    let way = w.kernel.way_for(&crate::core::cx::AgentId(
        crate::core::testing::world::A1.into(),
    ));
    let made = way.notified();
    let (base, _) = relay(&w, Mode::Act, Duration::from_secs(30)).await;
    let asked = std::time::Instant::now();
    let ((s, body), ()) = tokio::join!(send(&base, Some("webui-ana"), None, chat_body()), async {
        made.await;
        w.db.admin(
            "UPDATE runs SET state = 'ended', end_state = 'made_way', ended_at = 2 WHERE source = 's1'",
        )
        .await;
    });
    assert_eq!(s, 200, "{body}");
    assert!(asked.elapsed() < Duration::from_secs(2));
}

#[tokio::test]
async fn an_answer_sent_in_the_owners_chat_decides_its_ask_and_never_reaches_the_agent() {
    // Threat model F6: a card's press decides nothing; the words it hands
    // the chat count only from the owner's signed-in session, once.
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    let (base, seen) = relay(&w, Mode::Act, Duration::from_secs(1)).await;
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "send",
            json!({"url": "https://shop.example/", "text": "t"}),
        )
        .await
        .unwrap();
    let id = o.result["ask"].as_str().unwrap().to_string();
    let ana = Owner("ana".into());
    let words = w
        .kernel
        .offer_answer(
            &ana,
            &id,
            i64::MAX,
            crate::core::kernel::Answer::Yes,
            &Value::Null,
        )
        .unwrap();
    let body = |text: &str| {
        json!({"model": A1, "stream": true, "messages": [
            {"role": "user", "content": "send it"},
            {"role": "assistant", "content": "I asked you."},
            {"role": "user", "content": text}]})
    };
    // Another person's session can't reach the owner's agent at all.
    assert_eq!(
        send(&base, Some("webui-ben"), None, body(&words)).await.0,
        403
    );
    let (s, reply) = send(&base, Some("webui-ana"), Some("c1"), body(&words)).await;
    assert_eq!(s, 200);
    assert!(reply.contains("Approved, and done."), "{reply}");
    assert!(reply.ends_with("data: [DONE]\n\n"), "{reply}");
    let rows =
        w.db.admin_rows(&format!("SELECT state FROM asks WHERE id = '{id}'"))
            .await;
    assert_eq!(rows[0].get::<_, String>("state"), "done");
    // Spent: the same words again decide nothing.
    let (_, again) = send(&base, Some("webui-ana"), Some("c1"), body(&words)).await;
    assert!(again.contains("lapsed"), "{again}");
    assert!(
        seen.lock().unwrap().bodies.is_empty(),
        "the agent saw none of it"
    );
    assert!(new_runs(&w).await.is_empty(), "no run");
    // A later message reaches the agent without the answer or its reply.
    let mut later = body(&words);
    later["messages"].as_array_mut().unwrap().extend([
        json!({"role": "assistant", "content": "Approved, and done."}),
        json!({"role": "user", "content": "thanks"}),
    ]);
    let (s, _) = send(&base, Some("webui-ana"), Some("c1"), later).await;
    assert_eq!(s, 200);
    let got = seen.lock().unwrap().bodies[0].to_string();
    assert!(
        !got.contains("[sesh answer ") && !got.contains("Approved, and done."),
        "{got}"
    );
    assert!(got.contains("send it") && got.contains("thanks"), "{got}");
}

#[test]
fn an_answers_words_and_the_reply_after_them_are_dropped_from_what_is_forwarded() {
    let code = "[sesh answer 0123456789abcdef0123456789abcdef]";
    let mut v = json!({"messages": [
        {"role": "user", "content": "a"},
        {"role": "user", "content": [{"type": "text", "text": format!("yes {code}")}]},
        {"role": "assistant", "content": "Approved."},
        {"role": "assistant", "content": "kept"},
        {"role": "user", "content": format!("{code} trailing")}]});
    assert_eq!(strip_answers(&mut v), 1);
    assert_eq!(
        v["messages"],
        json!([{"role": "user", "content": "a"},
            {"role": "assistant", "content": "kept"},
            {"role": "user", "content": format!("{code} trailing")}])
    );
}

fn links_body(stream: bool) -> Value {
    json!({"model": A1, "stream": stream, "messages": [
        {"role": "user", "content": "what about https://person.example/p ?"}]})
}

/// The reply's text, from its events or its whole message.
fn reply_text(out: &str) -> String {
    if let Ok(v) = serde_json::from_str::<Value>(out) {
        return v["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .to_string();
    }
    let mut text = String::new();
    for e in out.split("\n\n").filter(|e| !e.trim().is_empty()) {
        let d = e.trim().strip_prefix("data: ").unwrap();
        if d == "[DONE]" {
            continue;
        }
        let v: Value = serde_json::from_str(d).unwrap();
        text.push_str(v["choices"][0]["delta"]["content"].as_str().unwrap_or(""));
    }
    text
}

#[tokio::test]
async fn a_link_opens_only_if_sesh_saw_its_address_and_any_other_leads_to_its_page() {
    // specs/090 FR-001, FR-003, FR-004, FR-006, FR-008
    for (mode, stream) in [(Mode::Links, true), (Mode::LinksWhole, false)] {
        let w = world(REG, |s| s.cards_base = CARDS.into()).await;
        let (base, _) = relay(&w, mode, Duration::from_secs(1)).await;
        let (status, out) = send(&base, Some("webui-ana"), None, links_body(stream)).await;
        assert_eq!(status, 200, "{out}");
        let text = reply_text(&out);
        // Read: it opens, without its trackers. The person's own: as written.
        assert!(
            text.starts_with("Read [it](https://read.example/a) and "),
            "{text}"
        );
        assert!(
            text.ends_with(" now. You said https://person.example/p"),
            "{text}"
        );
        // Neither seen nor the person's: its page, named by its site.
        assert!(
            !out.contains("c2VjcmV0") && !out.contains("evil.example/"),
            "{out}"
        );
        let page = text
            .split("[evil.example](")
            .nth(1)
            .and_then(|r| r.split(')').next())
            .unwrap_or_else(|| panic!("{text}"));
        let rest = page
            .strip_prefix("http://people.test/p/core/link/")
            .unwrap();
        let (id, secret) = rest.split_once('#').unwrap();
        // The page shows it and opens it only on a press, audited with
        // no address.
        assert!(
            w.kernel
                .open_card(CORE, crate::core::cards::LINK, id, "not-it")
                .await
                .is_err()
        );
        let o = w
            .kernel
            .open_card(CORE, crate::core::cards::LINK, id, secret)
            .await
            .unwrap();
        assert_eq!(
            o.link.as_deref(),
            Some("https://evil.example/?d=c2VjcmV0c2VjcmV0c2VjcmV0c2VjcmV0MTIzNDU2")
        );
        let card = render::card(&w.kernel.draw_card(&o).await.unwrap());
        assert!(
            card.contains("evil.example") && card.contains("data-out"),
            "{card}"
        );
        match w.kernel.act_on_card(&o, "open", &json!({})).await.unwrap() {
            crate::core::cards::Acted::Out(a) => assert_eq!(Some(a.as_str()), o.link.as_deref()),
            other => panic!("{other:?}"),
        }
        let rows = w.db.audit_rows().await;
        let opened = rows
            .iter()
            .find(|r| r["reason"] == "outside link opened")
            .expect("audited");
        assert!(!opened.to_string().contains("evil.example"), "{opened}");
        // What the run read goes with it.
        assert!(!w.kernel.reads.seen(1000, "https://read.example/a"));
    }
}

// ---------------------------------------------------------------------------
// A chat's notices (specs/111)

/// The notices' heading, as `contracts/chat-request.md` has it.
const NOTICES: &str = "Notices from the gateway:";

/// The gateway's blocks of a request: every system message before the
/// chat app's first message.
fn gateway_blocks(body: &Value) -> Vec<String> {
    body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .take_while(|m| m["content"] != "You are Robin, says the chat app.")
        .map(|m| {
            assert_eq!(m["role"], "system", "{m}");
            m["content"].as_str().unwrap().to_string()
        })
        .collect()
}

/// A chat with `agent` as `account`, as `send` is for a1.
async fn send_to(base: &str, agent: &str, account: &str, body: Value) -> (u16, String) {
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let resp = http
        .post(format!("{base}/agent/{agent}/v1/chat/completions"))
        .bearer_auth("runtime-key")
        .header(USER_HEADER, jwt(account, SECRET, START + 300, "HS256"))
        .json(&body)
        .send()
        .await
        .unwrap();
    (resp.status().as_u16(), resp.text().await.unwrap())
}

#[tokio::test]
async fn a_chat_tells_its_agent_what_came_of_an_ask_once_before_what_the_chat_app_sent() {
    // specs/111 User Story 1; FR-001 to FR-004, FR-007, FR-008.
    use crate::core::kernel::Answer;
    use crate::core::testing::world::B1;
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    w.kernel
        .act(
            &w.operator("ana").await,
            "probe",
            "add",
            json!({"text": "milk"}),
        )
        .await
        .unwrap();
    let ana = Owner("ana".into());
    // Two asks of a1's: the first declined, the second approved and done.
    let mut asks = vec![];
    for (action, args) in [
        ("remove", json!({"text": "milk"})),
        ("send", json!({"url": "https://shop.example/", "text": "t"})),
    ] {
        let o = w
            .kernel
            .act(&w.agent("a1", 1), "probe", action, args)
            .await
            .unwrap();
        asks.push(o.result["ask"].as_str().unwrap().to_string());
    }
    w.kernel.answer(&asks[0], &ana, Answer::No).await.unwrap();
    w.kernel.answer(&asks[1], &ana, Answer::Yes).await.unwrap();
    let (base, seen) = relay(&w, Mode::Act, Duration::from_secs(1)).await;
    // A chat that is refused takes nothing, and another person's chat
    // with their own agent hears nothing of it.
    assert_eq!(
        send(&base, Some("webui-ben"), None, chat_body()).await.0,
        403
    );
    let (s, out) = send_to(&base, B1, "webui-ben", chat_body()).await;
    assert_eq!(s, 200, "{out}");
    let bens = gateway_blocks(&seen.lock().unwrap().bodies[0]);
    assert!(bens.iter().all(|b| !b.contains(NOTICES)), "{bens:?}");
    // The owner's next message: the agent is told first, in the
    // gateway's words, oldest first.
    let (s, out) = send(&base, Some("webui-ana"), Some("c1"), chat_body()).await;
    assert_eq!(s, 200, "{out}");
    let blocks = gateway_blocks(&seen.lock().unwrap().bodies[1]);
    let told = format!(
        "{NOTICES}\n- Your owner declined probe.remove; don't retry it.\n\
         - Your owner approved probe.send, and it was done."
    );
    let at = blocks
        .iter()
        .position(|b| b.starts_with(NOTICES))
        .unwrap_or_else(|| panic!("no message holds the gateway's notices: {blocks:?}"));
    assert_eq!(blocks[at], told);
    // Letter for letter what a background run is sent for the same
    // notices (FR-003, SC-002).
    use crate::core::cards::model::words::Slot;
    use crate::core::declare::Words;
    use crate::core::effects::words::{DENIED, DONE};
    let name = |f, a| vec![Slot::Words(Words::new(f)), Slot::Words(Words::new(a))];
    let run = crate::core::runs::scheduler::RunRequest {
        run: RunId(1),
        owner: ana.clone(),
        agent: AgentId(A1.into()),
        identity: String::new(),
        words: Words::new("Carry on."),
        request: String::new(),
        so_far: String::new(),
        notices: vec![
            Words::fill(DENIED, name("probe", "remove")),
            Words::fill(DONE, name("probe", "send")),
        ],
        context: String::new(),
        tools: None,
        now: String::new(),
    };
    let sent = crate::core::seams::runtime::run_messages(&run);
    assert!(
        sent.as_array()
            .unwrap()
            .contains(&json!({"role": "system", "content": told})),
        "{sent}"
    );
    // After the gateway's other blocks, before anything the chat app sent.
    assert!(blocks[1].starts_with(sesh_core::NOW_PREFIX), "{blocks:?}");
    assert!(
        blocks[2].starts_with(sesh_core::CONTEXT_HEADER),
        "{blocks:?}"
    );
    assert_eq!((at, blocks.len()), (3, 4), "{blocks:?}");
    // Once: the next message carries none, and nothing waits.
    let (s, _) = send(&base, Some("webui-ana"), Some("c1"), chat_body()).await;
    assert_eq!(s, 200);
    let again = gateway_blocks(&seen.lock().unwrap().bodies[2]);
    assert!(again.iter().all(|b| !b.contains(NOTICES)), "{again:?}");
    assert!(w.kernel.notices(&ana, &AgentId(A1.into())).await.is_empty());
}

#[tokio::test]
async fn a_chat_tells_its_agent_of_an_unknown_change_and_a_session_given_back() {
    // specs/111 User Story 2; constitution XI (the agent is told).
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    w.db.admin(&format!(
        "INSERT INTO operations (owner, agent, run, feature, action, digest, state, started_at) \
         VALUES ('ana', '{A1}', 1, 'probe', 'add', 'd1', 'started', {START})"
    ))
    .await;
    w.kernel.recover().await.unwrap();
    w.kernel.session_given_back(&AgentId(A1.into()), "probe");
    let (base, seen) = relay(&w, Mode::Act, Duration::from_secs(1)).await;
    let (s, out) = send(&base, Some("webui-ana"), None, chat_body()).await;
    assert_eq!(s, 200, "{out}");
    let blocks = gateway_blocks(&seen.lock().unwrap().bodies[0]);
    assert_eq!(
        blocks.last().map(String::as_str),
        Some(
            format!(
                "{NOTICES}\n- Whether your probe.add was made is unknown: it was cut off. \
                 Check before you try it again.\n\
                 - Your owner took over the probe session and has given it back. \
                 Look again before you carry on."
            )
            .as_str()
        ),
        "{blocks:?}"
    );
    assert_eq!(
        blocks.iter().filter(|b| b.contains(NOTICES)).count(),
        1,
        "{blocks:?}"
    );
}

#[tokio::test]
async fn a_chat_with_nothing_to_tell_sends_what_it_sent_before() {
    // specs/111 User Story 3; FR-005, SC-003: the request is the one made
    // from the identity, the time and the context, and nothing else.
    use crate::core::directory::Directory;
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    w.kernel
        .act(
            &w.operator("ana").await,
            "probe",
            "add",
            json!({"text": "milk"}),
        )
        .await
        .unwrap();
    let (base, seen) = relay(&w, Mode::Act, Duration::from_secs(1)).await;
    let (s, out) = send(&base, Some("webui-ana"), Some("c1"), chat_body()).await;
    assert_eq!(s, 200, "{out}");
    let got = seen.lock().unwrap().bodies[0].clone();
    let record = w.dir_agent("a1");
    let user = w.dir.user("ana").unwrap();
    let identity = sesh_core::identity::block(&record, &user, sesh_core::identity::Kind::Chat);
    let now = sesh_core::identity::now(
        w.kernel.now().max(0) as u64,
        w.kernel.settings.zone.as_deref(),
    );
    let context = got["messages"][2]["content"].as_str().unwrap().to_string();
    assert!(context.starts_with(sesh_core::CONTEXT_HEADER), "{context}");
    let want = forwarded_body(
        chat_body().to_string().as_bytes(),
        &[identity.as_str(), now.as_str(), context.as_str()],
    )
    .unwrap();
    assert_eq!(got, serde_json::from_slice::<Value>(&want).unwrap());
}
