//! The core tier for the chat relay (T012), with the runtime faked at its
//! HTTP seam. Each test names the ledger lines it checks.

use super::*;
use crate::cards::CORE;
use crate::cards::model::render;
use crate::runs::turn::DROPPED;
use crate::seams::keys::Keys;
use crate::seams::runtime::RUN_HEADER;
use crate::testing::probe::PROBE;
use crate::testing::world::A1;
use crate::testing::world::{START, World, world};
use axum::Json;
use axum::extract::Path as P;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use std::sync::Mutex;

static REG: &[&crate::declare::Feature] = &[&PROBE];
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
    /// Replies after a moment, having noted how many runs its agent
    /// had in progress.
    Slow,
}

#[derive(Default)]
struct Seen {
    bodies: Vec<Value>,
    headers: Vec<Vec<String>>,
    results: Vec<String>,
    /// How many times the model list was asked for.
    models: usize,
    /// How many runs the agent had in progress, each time it was asked
    /// (`Mode::Slow`).
    at_once: Vec<usize>,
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
                if mode == Mode::Slow {
                    let id = AgentId(agent.clone());
                    let n = k.places.in_progress(&k, &Owner("ana".into()), &id).await.len();
                    seen.lock().unwrap().at_once.push(n);
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    let ev = |v: Value| format!("data: {v}\n\n");
                    let mut out = ev(json!({"id": "c1", "choices": [{"index": 0, "delta": {"role": "assistant", "content": "Hello"}}]}));
                    out += "data: [DONE]\n\n";
                    return (StatusCode::OK, [("content-type", "text/event-stream")], out);
                }
                if mode == Mode::Fail {
                    // What the agent reached before it failed.
                    k.contacts.note(&agent, Some("reached.example"));
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        [("content-type", "application/json")],
                        json!({"error": {"message": "boom", "detail": "secret stack"}}).to_string(),
                    );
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
                let who = k.agent(&crate::testing::world::token(&agent), run.id).unwrap();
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

/// A person's chat has its agent to itself (`runs::slot`): the runs the
/// world keeps in progress for a test's own calls are over.
async fn quiet(w: &World) {
    w.db.admin(
        "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 0 WHERE id < 1000",
    )
    .await;
}

/// A relay over a fake runtime, its agents with no run in progress.
async fn relay(w: &World, mode: Mode, wait: Duration) -> (String, Arc<Mutex<Seen>>) {
    quiet(w).await;
    relay_beside(w, mode, wait).await
}

/// The same, with the world's own runs still in progress.
async fn relay_beside(w: &World, mode: Mode, wait: Duration) -> (String, Arc<Mutex<Seen>>) {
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
fn the_request_loses_tools_files_cards_and_answers() {
    // L-UNT-013, L-UNT-016, L-ISO-033, L-ISO-034, L-CNT-030, L-FIL-003,
    // L-SEC-045, L-UNT-018. What the gateway says first is the turn's
    // to add (`runs::turn::request`).
    let (v, attached) = cleaned(chat_body().to_string().as_bytes()).unwrap();
    assert!(attached, "an image and a file were taken out");
    for f in TOOL_FIELDS {
        assert!(v.get(f).is_none());
    }
    let m = v["messages"].as_array().unwrap();
    assert_eq!(m.len(), 3);
    assert!(
        !v.to_string().contains("s3cret"),
        "no card reaches a runtime"
    );
    assert_eq!(
        m[2]["content"],
        json!([{"type": "text", "text": "show me"}])
    );
    assert!(m[2].get("files").is_none());
    // The chat app's other fields are untouched.
    assert_eq!((&v["model"], &v["stream"]), (&json!(A1), &json!(true)));
    let (none, attached) = cleaned(br#"{"model": "a1"}"#).unwrap();
    assert_eq!(none, json!({"model": "a1"}));
    assert!(!attached);
    assert!(cleaned(b"[1]").is_none());
    assert!(cleaned(b"nope").is_none());
    assert_eq!(
        latest_message(chat_body().to_string().as_bytes()),
        "show me"
    );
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
async fn a_chat_whose_runtime_fails_still_has_its_after_steps_run() {
    // specs/114 FR-008, User Story 2 scenario 4: the steps after a turn
    // run when the runtime refuses and when it can't be reached, as a
    // background run's do. What marks them here: the row of the hosts
    // the agent reached in the turn.
    async fn egress(w: &World) -> usize {
        w.db.audit_rows()
            .await
            .into_iter()
            .filter(|r| r["action"] == "egress" && r["run"].as_i64() >= Some(1000))
            .count()
    }
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    let (base, _) = relay(&w, Mode::Fail, Duration::from_secs(1)).await;
    let (s, _) = send(&base, Some("webui-ana"), None, chat_body()).await;
    assert_eq!(s, 500);
    assert_eq!(egress(&w).await, 1);
    // No runtime answers at all.
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    quiet(&w).await;
    let r = Relay::new(
        w.kernel.clone(),
        Arc::new(Runtimes::new(
            &format!("{}/{{agent}}", crate::testing::world::CLOSED),
            Arc::new(Keys::fixed(&[], &[])),
        )),
        SECRET.into(),
    );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let app = router(Arc::new(r));
    tokio::spawn(async move { axum::serve(l, app).await });
    w.kernel.contacts.note(A1, Some("reached.example"));
    let (s, body) = send(&base, Some("webui-ana"), None, chat_body()).await;
    assert_eq!(s, 502, "{body}");
    assert_eq!(egress(&w).await, 1);
    let ended =
        w.db.admin_rows("SELECT end_state FROM runs WHERE id >= 1000")
            .await;
    assert_eq!(
        ended[0].get::<_, Option<String>>("end_state").as_deref(),
        Some("failed")
    );
}

#[tokio::test]
async fn a_person_who_leaves_mid_reply_leaves_no_run_in_progress() {
    // specs/114 User Story 5 scenario 4, FR-010: the run is ended, with
    // the steps every turn ends with, though nobody reads the reply.
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    quiet(&w).await;
    // A runtime that never stops talking.
    let app = Router::new().route(
        "/{agent}/v1/chat/completions",
        post(|| async {
            let words = futures_util::stream::unfold(0u32, |n| async move {
                tokio::time::sleep(Duration::from_millis(40)).await;
                let v = json!({"choices": [{"index": 0, "delta": {"content": format!("w{n} ")}}]});
                Some((
                    Ok::<_, std::io::Error>(Bytes::from(format!("data: {v}\n\n"))),
                    n + 1,
                ))
            });
            (
                [("content-type", "text/event-stream")],
                Body::from_stream(words),
            )
        }),
    );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rt = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await });
    let r = Relay::new(
        w.kernel.clone(),
        Arc::new(Runtimes::new(
            &format!("{rt}/{{agent}}"),
            Arc::new(Keys::fixed(&[], &[])),
        )),
        SECRET.into(),
    );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let app = router(Arc::new(r));
    tokio::spawn(async move { axum::serve(l, app).await });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut resp = http
        .post(format!("{base}/agent/{A1}/v1/chat/completions"))
        .bearer_auth("runtime-key")
        .header(USER_HEADER, jwt("webui-ana", SECRET, START + 300, "HS256"))
        .json(&chat_body())
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status().as_u16(), 200);
    let first = resp.chunk().await.unwrap().unwrap();
    assert!(String::from_utf8_lossy(&first).contains("w0"));
    assert_eq!(new_runs(&w).await[0].0, "running");
    // The person closes the chat.
    drop(resp);
    drop(http);
    let mut state = new_runs(&w).await[0].0.clone();
    for _ in 0..150 {
        if state == "ended" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        state = new_runs(&w).await[0].0.clone();
    }
    assert_eq!(state, "ended", "the run is still in progress");
}

/// A relay over a runtime that says one word, then nothing until `go`
/// is told, then ends its reply: its address.
async fn idle_relay(w: &World, go: Arc<tokio::sync::Notify>) -> String {
    let app = Router::new().route(
        "/{agent}/v1/chat/completions",
        post(move || {
            let go = go.clone();
            async move {
                let words = futures_util::stream::unfold(0u8, move |n| {
                    let go = go.clone();
                    async move {
                        let said = match n {
                            0 => {
                                let v = json!({"choices": [{"index": 0,
                                    "delta": {"role": "assistant", "content": "Hello there. Wait "}}]});
                                format!("data: {v}\n\n")
                            }
                            1 => {
                                go.notified().await;
                                "data: [DONE]\n\n".to_string()
                            }
                            _ => return None,
                        };
                        Some((Ok::<_, std::io::Error>(Bytes::from(said)), n + 1))
                    }
                });
                (
                    [("content-type", "text/event-stream")],
                    Body::from_stream(words),
                )
            }
        }),
    );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rt = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await });
    let r = Relay::new(
        w.kernel.clone(),
        Arc::new(Runtimes::new(
            &format!("{rt}/{{agent}}"),
            Arc::new(Keys::fixed(&[], &[])),
        )),
        SECRET.into(),
    );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let app = router(Arc::new(r));
    tokio::spawn(async move { axum::serve(l, app).await });
    base
}

/// Reads a streamed reply until it holds `mark`, within `limit`: all of
/// it so far.
async fn read_until(
    resp: &mut reqwest::Response,
    so_far: &mut String,
    mark: &str,
    limit: Duration,
) -> bool {
    tokio::time::timeout(limit, async {
        while !so_far.contains(mark) {
            match resp.chunk().await {
                Ok(Some(c)) => so_far.push_str(&String::from_utf8_lossy(&c)),
                _ => return false,
            }
        }
        true
    })
    .await
    .unwrap_or(false)
}

#[tokio::test]
async fn a_card_delivered_while_a_reply_is_idle_reaches_the_chat_woken_or_at_the_next_look() {
    // specs/117 US4 scenarios 2 and 3, FR-022, FR-023: the relay is woken
    // when its run gains a card, and looks again on its own only as a
    // guard.
    let a1 = AgentId(A1.into());
    let chat = |base: String| async move {
        reqwest::Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .post(format!("{base}/agent/{A1}/v1/chat/completions"))
            .bearer_auth("runtime-key")
            .header(USER_HEADER, jwt("webui-ana", SECRET, START + 300, "HS256"))
            .json(&chat_body())
            .send()
            .await
            .unwrap()
    };
    // Woken: the relay would not look again for ten minutes.
    let w = world(REG, |s| {
        s.cards_base = CARDS.into();
        s.look_again = Duration::from_secs(600);
    })
    .await;
    quiet(&w).await;
    let go = Arc::new(tokio::sync::Notify::new());
    let mut resp = chat(idle_relay(&w, go.clone()).await).await;
    let mut said = String::new();
    let five = Duration::from_secs(5);
    assert!(
        read_until(&mut resp, &mut said, "Hello", five).await,
        "{said}"
    );
    assert!(!said.contains("embeds"), "{said}");
    // The reply is idle; the agent shows a card in the chat's run.
    let run = w.kernel.run_in_progress(&a1).await.unwrap();
    w.kernel
        .act(
            &w.agent_in("a1", run.id),
            "probe",
            "show",
            json!({"card": "items"}),
        )
        .await
        .unwrap();
    assert!(
        read_until(&mut resp, &mut said, "\"embeds\"", five).await,
        "the card did not reach the idle reply: {said}"
    );
    assert!(!said.contains("[DONE]"), "{said}");
    let kept: String =
        w.db.admin_rows(&format!(
            "SELECT effects::text AS e FROM runs WHERE id = {}",
            run.id.0
        ))
        .await[0]
            .get("e");
    go.notify_one();
    assert!(
        read_until(&mut resp, &mut said, "[DONE]", five).await,
        "{said}"
    );

    // No wake-up at all (the delivery is written straight into the row):
    // the relay finds it at its next look.
    let w = world(REG, |s| {
        s.cards_base = CARDS.into();
        s.look_again = Duration::from_millis(300);
    })
    .await;
    quiet(&w).await;
    let go = Arc::new(tokio::sync::Notify::new());
    let mut resp = chat(idle_relay(&w, go.clone()).await).await;
    let mut said = String::new();
    assert!(
        read_until(&mut resp, &mut said, "Hello", five).await,
        "{said}"
    );
    let run = w.kernel.run_in_progress(&a1).await.unwrap();
    w.db.admin(&format!(
        "UPDATE runs SET effects = '{kept}'::jsonb WHERE id = {}",
        run.id.0
    ))
    .await;
    assert!(
        read_until(&mut resp, &mut said, "\"embeds\"", five).await,
        "the relay never looked again: {said}"
    );
    go.notify_one();
    assert!(
        read_until(&mut resp, &mut said, "[DONE]", five).await,
        "{said}"
    );
}

#[tokio::test]
async fn a_chat_waits_for_the_agents_background_run() {
    // L-RUN-002 (a chat's side: an agent does one run at a time), L-AUD-035
    // (so every call is one run's)
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    w.db.admin(
        "INSERT INTO runs (owner, agent, started_by, feature, source, state, queued_at, started_at) \
         VALUES ('ana', '00000000-0000-4000-8000-0000000000a1', 'source', 'probe', 's1', 'running', 1, 1)",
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

/// A background run of ana's agent in progress, given its place as the
/// scheduler's are.
async fn background_run(w: &World, source: &str) -> RunId {
    use crate::runs::{BY_SOURCE, NewRun};
    let (k, source) = (w.kernel.clone(), source.to_string());
    w.kernel
        .in_tx(&Owner("ana".into()), |rows| {
            Box::pin(async move {
                let new = NewRun {
                    owner: "ana",
                    agent: A1,
                    started_by: BY_SOURCE,
                    source: &source,
                    feature: Some("probe"),
                    chat: None,
                    ask: None,
                    follows: None,
                    state: "queued",
                    now: START,
                };
                k.places.start(&rows, &new).await
            })
        })
        .await
        .unwrap()
        .expect("the agent had a place for it")
}

#[tokio::test]
async fn a_chat_starts_when_its_agents_background_run_has_made_way() {
    // specs/117 US2 scenario 1, FR-004 (specs/104 FR-001): while the
    // chat waits the agent's run gives way, and the chat is woken when
    // that run's end is stored, long before it would look again.
    let w = world(REG, |s| {
        s.cards_base = CARDS.into();
        s.look_again = Duration::from_secs(600);
    })
    .await;
    let (base, seen) = relay(&w, Mode::Act, Duration::from_secs(30)).await;
    let run = background_run(&w, "s1").await;
    let k = w.kernel.clone();
    let a1 = AgentId(A1.into());
    let asked = std::time::Instant::now();
    let ((s, body), ()) = tokio::join!(send(&base, Some("webui-ana"), None, chat_body()), async {
        // The scheduler's side, played here: the run ends when a chat
        // has come to wait for its agent.
        k.places.gives_way(&a1).await;
        assert!(
            seen.lock().unwrap().bodies.is_empty(),
            "the chat started beside the run"
        );
        let k2 = k.clone();
        let moved = k
            .in_tx(&Owner("ana".into()), |rows| {
                Box::pin(async move {
                    crate::runs::ending::end(
                        &k2.reads,
                        &k2.places,
                        &rows,
                        run,
                        &crate::runs::End::MadeWay,
                        None,
                        k2.now(),
                    )
                    .await
                })
            })
            .await
            .unwrap();
        assert!(moved);
    });
    assert_eq!(s, 200, "{body}");
    assert!(
        asked.elapsed() < Duration::from_secs(5),
        "the chat was not woken"
    );
    // Nobody waits any more: the agent's work may start again.
    assert_eq!(k.places.free(&k, &Owner("ana".into()), &a1).await, 3);
}

#[tokio::test]
async fn two_chats_of_one_agent_sent_together_are_answered_one_after_the_other() {
    // specs/117 US2 scenario 4, FR-003: the relay keeps no lock of its
    // own; the first chat's run in progress keeps the second out, which
    // starts once that run has ended.
    let w = world(REG, |s| {
        s.cards_base = CARDS.into();
        s.look_again = Duration::from_secs(600);
    })
    .await;
    let (base, seen) = relay(&w, Mode::Slow, Duration::from_secs(30)).await;
    let asked = std::time::Instant::now();
    let ((s1, b1), (s2, b2)) = tokio::join!(
        send(&base, Some("webui-ana"), Some("c1"), chat_body()),
        send(&base, Some("webui-ana"), Some("c2"), chat_body()),
    );
    assert_eq!((s1, s2), (200, 200), "{b1} {b2}");
    assert!(b1.contains("Hello") && b2.contains("Hello"));
    assert!(
        asked.elapsed() < Duration::from_secs(5),
        "the second chat was not woken"
    );
    // Each time the runtime was asked, its agent had that one run.
    assert_eq!(seen.lock().unwrap().at_once, vec![1, 1]);
    let runs = new_runs(&w).await;
    assert_eq!(runs.len(), 2);
    assert!(runs.iter().all(|(state, _)| state == "ended"), "{runs:?}");
}

#[tokio::test]
async fn an_answer_sent_in_the_owners_chat_decides_its_ask_and_never_reaches_the_agent() {
    // Threat model F6: a card's press decides nothing; the words it hands
    // the chat count only from the owner's signed-in session, once.
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    let (base, seen) = relay_beside(&w, Mode::Act, Duration::from_secs(1)).await;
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
            crate::kernel::Answer::Yes,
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
    quiet(&w).await;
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
                .open_card(CORE, crate::cards::LINK, id, "not-it")
                .await
                .is_err()
        );
        let o = w
            .kernel
            .open_card(CORE, crate::cards::LINK, id, secret)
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
            crate::cards::Acted::Out(a) => assert_eq!(Some(a.as_str()), o.link.as_deref()),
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

#[tokio::test]
async fn the_runtime_is_sent_the_gateways_lines_then_the_cleaned_request() {
    // specs/111 User Story 3 (FR-005, SC-003), specs/114 FR-002: with
    // nothing to tell, the request is the chat app's, cleaned, with who
    // is talking, the time and the context first, and nothing else.
    use crate::directory::Directory;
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
    let (mut want, _) = cleaned(chat_body().to_string().as_bytes()).unwrap();
    let first = [identity, now, context].map(|b| json!({"role": "system", "content": b}));
    want["messages"].as_array_mut().unwrap().splice(0..0, first);
    assert_eq!(got, want);
}

/// specs/122 T025, T026: what the relay hands the turn for a past chat
/// holds the person's and the agent's words, each card's kind and each
/// file's name, and none of a tool result's, an answer's or a file's
/// own words; the marks stay in step with the messages after an answer
/// and its reply are taken out.
#[test]
fn what_is_said_holds_the_words_and_the_marks_and_nothing_else() {
    use crate::declare::{Mark, SaidWho};
    let answer = format!("yes [sesh answer {}]", "a".repeat(32));
    let body = serde_json::json!({
        "model": "a1",
        "tools": [{"type": "function"}],
        "messages": [
            {"role": "system", "content": "the gateway's lines"},
            {"role": "user", "content": [
                {"type": "text", "text": "what does the lease say?"},
                {"type": "file", "file": {"filename": "lease.pdf", "file_data": "SECRET PAGE"}}]},
            {"role": "assistant", "content": "", "tool_calls": [{"id": "t1"}]},
            {"role": "tool", "content": "TOOL RESULT WORDS"},
            {"role": "assistant", "content": "It runs to May.",
             "embeds": ["https://gw.example/c/files/file/1#k"]},
            {"role": "user", "content": answer},
            {"role": "assistant", "content": "Done."},
            {"role": "user", "content": "thanks"},
        ],
    });
    let (cleaned, attached, marks) = cleaned_marked(body.to_string().as_bytes()).unwrap();
    assert!(attached);
    let said = crate::runs::turn::said::messages(&cleaned, &marks, "You're welcome.");
    let got: Vec<(SaidWho, &str, &[Mark])> = said
        .iter()
        .map(|m| (m.who.clone(), m.text.as_str(), m.marks.as_slice()))
        .collect();
    assert_eq!(
        got,
        vec![
            (
                SaidWho::Person,
                "what does the lease say?",
                &[Mark::File(Some("lease.pdf".into()))][..]
            ),
            (
                SaidWho::Agent,
                "It runs to May.",
                &[Mark::Card(Some("files".into()))][..]
            ),
            (SaidWho::Person, "thanks", &[][..]),
            (SaidWho::Agent, "You're welcome.", &[][..]),
        ]
    );
    let all = format!("{said:?}");
    for word in ["SECRET PAGE", "TOOL RESULT", "sesh answer", "Done."] {
        assert!(!all.contains(word), "{word} in {all}");
    }
}
