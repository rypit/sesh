//! specs/123 T011, T019, T020: the chat app's API over HTTP, on a real
//! Postgres with the runtime faked: every request's checks, signing in,
//! another person's things answering as nothing, and a reply's events.

use super::*;
use crate::chats::parts::{Message, Who as Said};
use crate::cx::{AgentId, Owner};
use crate::declare::Feature;
use crate::seams::runtime::reply::Event;
use crate::seams::runtime::{Cut, Heard};
use crate::testing::fakes::FakeRuntime;
use crate::testing::probe::{CHATS, PROBE};
use crate::testing::world::{A1, B1, World, world};
use std::sync::Arc;

const APP: &str = "https://chat.test";

static REG: &[&Feature] = &[&CHATS, &PROBE];

struct T {
    w: World,
    rt: Arc<FakeRuntime>,
    base: String,
}

async fn t() -> T {
    let w = world(REG, |s| {
        s.app_origins = vec![APP.into(), "http://127.0.0.1:31337".into()];
    })
    .await;
    // The world's chats in progress stand for no turn here: a chat has
    // its agent to itself.
    w.db.admin("DELETE FROM runs WHERE started_by = 'chat'")
        .await;
    let rt = Arc::new(FakeRuntime::default());
    let relay = Arc::new(Relay::with_runtime(w.kernel.clone(), rt.clone()));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, router(relay)).await });
    T { w, rt, base }
}

fn http() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap()
}

fn ana() -> Owner {
    Owner("ana".into())
}

impl T {
    /// A request from the page, signed in with `cookie` if given.
    fn req(&self, m: reqwest::Method, path: &str, cookie: Option<&str>) -> reqwest::RequestBuilder {
        let mut r = http()
            .request(m, format!("{}{path}", self.base))
            .header("origin", APP)
            .header(PAGE_HEADER, "1");
        if let Some(c) = cookie {
            r = r.header("cookie", format!("{COOKIE}={c}"));
        }
        r
    }

    async fn get(&self, path: &str, c: &str) -> (u16, Value) {
        let r = self
            .req(reqwest::Method::GET, path, Some(c))
            .send()
            .await
            .unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }

    async fn post(&self, path: &str, c: Option<&str>, body: Value) -> (u16, Value) {
        let r = self
            .req(reqwest::Method::POST, path, c)
            .json(&body)
            .send()
            .await
            .unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }

    /// `owner` signed in through their first link: the cookie's token.
    async fn signed_in(&self, owner: &str) -> String {
        let link = self
            .w
            .kernel
            .first_link(&Owner(owner.into()))
            .await
            .unwrap();
        let r = self
            .req(reqwest::Method::POST, "/api/first/password", None)
            .json(&json!({"token": link, "password": "a long enough passphrase", "device": "Firefox"}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 204);
        let set = r.headers()["set-cookie"].to_str().unwrap().to_string();
        set.split(';')
            .next()
            .unwrap()
            .split_once('=')
            .unwrap()
            .1
            .to_string()
    }

    /// A chat of `owner`'s with `agent`, as the core makes one.
    async fn chat(&self, owner: &str, agent: &str) -> String {
        let o = Owner(owner.into());
        self.w
            .kernel
            .new_chat(&o, &AgentId(agent.into()), false)
            .await
            .unwrap()
            .id
    }

    /// A message sent in chat `id`: the status and the events, in order.
    async fn send(&self, c: &str, id: &str, text: &str) -> (u16, Vec<(String, Value)>) {
        let r = self
            .req(
                reqwest::Method::POST,
                &format!("/api/chats/{id}/messages"),
                Some(c),
            )
            .json(&json!({"text": text}))
            .send()
            .await
            .unwrap();
        let s = r.status().as_u16();
        let body = r.text().await.unwrap();
        (s, events(&body))
    }
}

/// A body's server-sent events, keep-alives left out.
fn events(body: &str) -> Vec<(String, Value)> {
    body.split("\n\n")
        .filter_map(|e| {
            let name = e.lines().find_map(|l| l.strip_prefix("event: "))?;
            let data = e.lines().find_map(|l| l.strip_prefix("data: "))?;
            Some((name.to_string(), serde_json::from_str(data).ok()?))
        })
        .collect()
}

fn text(content: &str) -> Result<Event, Cut> {
    Ok(Event::Chunk(
        json!({"choices": [{"index": 0, "delta": {"content": content}}]}),
    ))
}

fn thought(content: &str) -> Result<Event, Cut> {
    Ok(Event::Chunk(
        json!({"choices": [{"index": 0, "delta": {"reasoning_content": content}}]}),
    ))
}

fn finish() -> Result<Event, Cut> {
    Ok(Event::Chunk(
        json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]}),
    ))
}

#[tokio::test]
async fn every_request_comes_from_the_page_at_an_app_address_signed_in() {
    let t = t().await;
    let c = t.signed_in("ana").await;
    let me = |origin: Option<&str>, page: bool, cookie: Option<&str>| {
        let mut r = http().get(format!("{}/api/me", t.base));
        if let Some(o) = origin {
            r = r.header("origin", o);
        }
        if page {
            r = r.header(PAGE_HEADER, "1");
        }
        if let Some(c) = cookie {
            r = r.header("cookie", format!("{COOKIE}={c}"));
        }
        async move {
            let r = r.send().await.unwrap();
            (
                r.status().as_u16(),
                r.json::<Value>().await.unwrap_or(Value::Null),
            )
        }
    };
    let before = t.w.db.audit_rows().await.len();
    assert_eq!(me(Some(APP), true, Some(&c)).await.0, 200);
    let refused = [
        (None, true, Some(c.as_str())),
        (Some("https://evil.test"), true, Some(c.as_str())),
        (Some(APP), false, Some(c.as_str())),
        (Some(APP), true, None),
        (Some(APP), true, Some("0000")),
    ];
    for (o, page, cookie) in refused {
        let (s, v) = me(o, page, cookie).await;
        assert_eq!(s, 403, "{o:?} {page} {cookie:?}");
        assert!(v["error"].is_string());
        assert!(!v.to_string().contains("ana"), "{v}");
    }
    // Plain http off the host's own address says to use https.
    let (s, v) = me(Some("http://chat.test"), true, Some(&c)).await;
    assert_eq!((s, v["error"].as_str()), (403, Some("https")));
    // The host's own address may be plain http, when it is one of the app's.
    let r = http()
        .get(format!("{}/api/me", t.base))
        .header("origin", "http://127.0.0.1:31337")
        .header(PAGE_HEADER, "1")
        .header("cookie", format!("{COOKIE}={c}"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    // Each refusal is audited once, with no content.
    let rows = t.w.db.audit_rows().await;
    let new = &rows[before..];
    assert_eq!(
        new.iter().filter(|r| r["outcome"] == "refused").count(),
        6,
        "{new:?}"
    );
    assert!(!json!(new).to_string().contains(&c));
}

#[tokio::test]
async fn a_sign_in_sets_a_host_cookie_and_signing_out_ends_it() {
    let t = t().await;
    let c = t.signed_in("ana").await;
    let (s, me) = t.get("/api/me", &c).await;
    assert_eq!(s, 200);
    assert_eq!(me["user"], "ana");
    let agents: Vec<&str> = me["agents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap())
        .collect();
    assert!(agents.contains(&A1) && !agents.contains(&B1), "{agents:?}");
    // The password sign-in: the cookie's attributes.
    let r = t
        .req(reqwest::Method::POST, "/api/signin/password", None)
        .json(&json!({"user": "ana", "password": "a long enough passphrase", "device": "Safari"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 204);
    let set = r.headers()["set-cookie"].to_str().unwrap().to_string();
    for part in [
        "__Host-sesh=",
        "HttpOnly",
        "Secure",
        "SameSite=Strict",
        "Path=/",
        "Max-Age=2592000",
    ] {
        assert!(set.contains(part), "{set}");
    }
    // A wrong user and a wrong password answer alike.
    for (u, p) in [
        ("ana", "not the passphrase"),
        ("nobody", "a long enough passphrase"),
    ] {
        let (s, v) = t
            .post(
                "/api/signin/password",
                None,
                json!({"user": u, "password": p}),
            )
            .await;
        assert_eq!((s, v), (401, json!({"error": "signin"})));
    }
    // A link once used is spent.
    assert_eq!(t.post("/api/signout", Some(&c), json!({})).await.0, 204);
    assert_eq!(t.get("/api/me", &c).await.0, 403);
}

#[tokio::test]
async fn a_first_link_is_checked_used_once_and_then_gone() {
    let t = t().await;
    let link = t.w.kernel.first_link(&ana()).await.unwrap();
    let (s, v) = t
        .post("/api/first/check", None, json!({"token": link}))
        .await;
    assert_eq!((s, v), (200, json!({"user": "ana"})));
    let r = t
        .req(reqwest::Method::POST, "/api/first/password", None)
        .json(&json!({"token": link, "password": "short", "device": ""}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 400, "a weak password spends nothing");
    let (s, _) = t
        .post(
            "/api/first/password",
            None,
            json!({"token": link, "password": "a long enough passphrase"}),
        )
        .await;
    assert_eq!(s, 204);
    for _ in 0..2 {
        let (s, v) = t
            .post("/api/first/check", None, json!({"token": link}))
            .await;
        assert_eq!((s, v), (410, json!({"error": "link"})));
    }
}

#[tokio::test]
async fn another_persons_chat_agent_file_or_code_is_not_found() {
    // The negative isolation tests (constitution III): ana, signed in,
    // names ben's things; each answers as one that never was.
    let t = t().await;
    let c = t.signed_in("ana").await;
    let bens = t.chat("ben", B1).await;
    let missing = crate::chats::new_id();
    for id in [bens.as_str(), missing.as_str()] {
        assert_eq!(
            t.get(&format!("/api/chats/{id}"), &c).await,
            (404, json!({"error": "not_found"}))
        );
        for (m, path, body) in [
            (
                reqwest::Method::PATCH,
                format!("/api/chats/{id}"),
                json!({"name": "mine"}),
            ),
            (
                reqwest::Method::DELETE,
                format!("/api/chats/{id}"),
                json!({}),
            ),
            (
                reqwest::Method::POST,
                format!("/api/chats/{id}/messages"),
                json!({"text": "hi"}),
            ),
            (
                reqwest::Method::POST,
                format!("/api/chats/{id}/stop"),
                json!({}),
            ),
        ] {
            let r = t
                .req(m.clone(), &path, Some(&c))
                .json(&body)
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 404, "{m} {path}");
        }
    }
    let (s, _) = t.post("/api/chats", Some(&c), json!({"agent": B1})).await;
    assert_eq!(s, 404, "ben's agent");
    // Ben's file, sent as his.
    let f =
        t.w.kernel
            .sent_put(
                &Owner("ben".into()),
                "lease.pdf",
                "application/pdf",
                b"%PDF".to_vec(),
            )
            .await
            .unwrap();
    let mine = t.chat("ana", A1).await;
    let r = t
        .req(
            reqwest::Method::POST,
            &format!("/api/chats/{mine}/messages"),
            Some(&c),
        )
        .json(&json!({"text": "read this", "files": [f.id]}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 404);
    // A code that is someone else's is spent and decides nothing.
    let (s, v) = t
        .post(
            "/api/answers",
            Some(&c),
            json!({"code": "0123456789abcdef"}),
        )
        .await;
    assert_eq!((s, v), (410, json!({"error": "lapsed"})));
    // Ben's chat is untouched, and none of his is listed for ana.
    let (_, list) = t.get("/api/chats", &c).await;
    assert!(
        list.as_array()
            .unwrap()
            .iter()
            .all(|x| x["id"] != bens.as_str())
    );
    assert!(
        t.w.kernel
            .open_chat(&Owner("ben".into()), &bens)
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn a_message_is_written_its_reply_streams_as_events_and_is_written_after() {
    let t = t().await;
    let c = t.signed_in("ana").await;
    let (s, made) = t.post("/api/chats", Some(&c), json!({"agent": A1})).await;
    assert_eq!(s, 201);
    let id = made["id"].as_str().unwrap().to_string();
    t.rt.hears(A1, |_| {
        Box::pin(async {
            Ok(Heard::of(
                true,
                vec![
                    thought("Thursday is free."),
                    text("On "),
                    text("Thursday."),
                    finish(),
                    Ok(Event::Done),
                ],
            ))
        })
    });
    let (s, ev) = t.send(&c, &id, "when can the plumber come?").await;
    assert_eq!(s, 200);
    let names: Vec<&str> = ev.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names.first(), Some(&"started"));
    assert_eq!(names.last(), Some(&"ended"));
    assert!(names.contains(&"thinking"));
    let said: String = ev
        .iter()
        .filter(|(n, _)| n == "text")
        .map(|(_, v)| v["text"].as_str().unwrap())
        .collect();
    assert_eq!(said, "On Thursday.");
    assert_eq!(ev.last().unwrap().1, json!({"how": "done", "n": 2}));
    // Nothing else is sent: no tool, no other event.
    assert!(
        names
            .iter()
            .all(|n| ["started", "thinking", "text", "card", "file", "ended"].contains(n))
    );
    let (s, chat) = t.get(&format!("/api/chats/{id}"), &c).await;
    assert_eq!(s, 200);
    let msgs = chat["messages"].as_array().unwrap();
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[0]["text"], "when can the plumber come?");
    assert_eq!(msgs[1]["text"], "On Thursday.");
    // The chat took its name from the person's first message.
    assert_eq!(chat["name"], "when can the plumber come?");
    // The runtime was asked with the chat's messages alone.
    let seen = t.rt.seen();
    let body = &seen.last().unwrap().chat.as_ref().unwrap().body;
    assert_eq!(
        body["messages"],
        json!([{"role": "user", "content": "when can the plumber come?"}])
    );
}

#[tokio::test]
async fn a_second_message_while_a_turn_runs_is_busy_and_stop_ends_the_turn() {
    let t = t().await;
    let c = t.signed_in("ana").await;
    let id = t.chat("ana", A1).await;
    // A reply that says a word and then nothing more, until stopped.
    t.rt.hears(A1, |_| {
        Box::pin(async {
            let first = futures_util::stream::iter(vec![text("Let me look")]);
            Ok(Heard::new(
                true,
                futures_util::StreamExt::chain(first, futures_util::stream::pending()),
            ))
        })
    });
    let r = t
        .req(
            reqwest::Method::POST,
            &format!("/api/chats/{id}/messages"),
            Some(&c),
        )
        .json(&json!({"text": "find a plumber"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let reading = tokio::spawn(async move { r.text().await.unwrap() });
    // Wait until the turn has started.
    for _ in 0..100 {
        if t.w.kernel.chat_going(&ana(), &AgentId(A1.into())).await {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let other = t.chat("ana", A1).await;
    let (s, v) = t
        .post(
            &format!("/api/chats/{other}/messages"),
            Some(&c),
            json!({"text": "hi"}),
        )
        .await;
    assert_eq!((s, v), (409, json!({"error": "busy"})));
    assert_eq!(
        t.post(&format!("/api/chats/{id}/stop"), Some(&c), json!({}))
            .await
            .0,
        204
    );
    let body = tokio::time::timeout(std::time::Duration::from_secs(10), reading)
        .await
        .expect("the stream ends on a stop")
        .unwrap();
    let ev = events(&body);
    assert_eq!(ev.last().unwrap().0, "ended");
    assert_eq!(ev.last().unwrap().1["how"], "stopped");
    // What was said before the stop stays.
    let (_, msgs) = t.w.kernel.open_chat(&ana(), &id).await.unwrap().unwrap();
    assert_eq!(msgs.last().map(|m| m.text.as_str()), Some("Let me look"));
    assert!(!t.w.kernel.chat_going(&ana(), &AgentId(A1.into())).await);
}

#[tokio::test]
async fn the_persons_events_say_what_changed_in_their_chats_only() {
    let t = t().await;
    let c = t.signed_in("ana").await;
    let r = t
        .req(reqwest::Method::GET, "/api/events", Some(&c))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let mut stream = r.bytes_stream();
    let id = t.chat("ana", A1).await;
    t.chat("ben", B1).await;
    let m = Message {
        who: Said::Person,
        at: String::new(),
        text: "hello".into(),
        marks: vec![],
    };
    t.w.kernel
        .chat_add(&ana(), &id, vec![m], None)
        .await
        .unwrap();
    let mut got = String::new();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while !got.contains("event: message") {
        let next = tokio::time::timeout_at(deadline, futures_util::StreamExt::next(&mut stream))
            .await
            .expect("an event comes");
        got.push_str(&String::from_utf8_lossy(&next.unwrap().unwrap()));
    }
    let ev = events(&got);
    assert!(
        ev.iter()
            .any(|(n, v)| n == "message" && v == &json!({"chat": id, "n": 1})),
        "{ev:?}"
    );
    assert!(ev.iter().all(|(_, v)| !v.to_string().contains("hello")));
    assert_eq!(
        ev.iter().filter(|(n, _)| n == "chat").count(),
        1,
        "ben's chat isn't ana's news"
    );
}

#[tokio::test]
async fn a_main_chat_cant_be_deleted_and_a_name_is_kept_short() {
    let t = t().await;
    let c = t.signed_in("ana").await;
    let main =
        t.w.kernel
            .main_chat(&ana(), &AgentId(A1.into()))
            .await
            .unwrap();
    let r = t
        .req(
            reqwest::Method::DELETE,
            &format!("/api/chats/{}", main.id),
            Some(&c),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 409);
    let id = t.chat("ana", A1).await;
    let r = t
        .req(
            reqwest::Method::PATCH,
            &format!("/api/chats/{id}"),
            Some(&c),
        )
        .json(&json!({"name": "x".repeat(200)}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 204);
    let (_, chat) = t.get(&format!("/api/chats/{id}"), &c).await;
    assert_eq!(chat["name"].as_str().unwrap().chars().count(), 60);
    let r = t
        .req(
            reqwest::Method::DELETE,
            &format!("/api/chats/{id}"),
            Some(&c),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 204);
    assert_eq!(t.get(&format!("/api/chats/{id}"), &c).await.0, 404);
}

#[tokio::test]
async fn a_file_is_kept_once_as_the_owners_and_fetched_by_them_alone() {
    // T047: §7.
    let t = t().await;
    let c = t.signed_in("ana").await;
    let ben = t.signed_in("ben").await;
    let send = |cookie: &str, name: &str, mime: &str, bytes: Vec<u8>| {
        let part = reqwest::multipart::Part::bytes(bytes)
            .file_name(name.to_string())
            .mime_str(mime)
            .unwrap();
        t.req(reqwest::Method::POST, "/api/files", Some(cookie))
            .multipart(reqwest::multipart::Form::new().part("file", part))
            .send()
    };
    let r = send(
        &c,
        "../lease.pdf",
        "application/pdf",
        b"%PDF-1.4 lease".to_vec(),
    )
    .await
    .unwrap();
    assert_eq!(r.status(), 201);
    let f: Value = r.json().await.unwrap();
    assert_eq!(
        (f["name"].as_str(), f["type"].as_str(), f["size"].as_i64()),
        (Some("lease.pdf"), Some("application/pdf"), Some(14))
    );
    let id = f["id"].as_str().unwrap().to_string();
    let got = t
        .req(reqwest::Method::GET, &format!("/api/files/{id}"), Some(&c))
        .send()
        .await
        .unwrap();
    assert_eq!(got.status(), 200);
    assert!(
        got.headers()["content-disposition"]
            .to_str()
            .unwrap()
            .starts_with("inline")
    );
    assert_eq!(got.headers()["x-content-type-options"], "nosniff");
    assert_eq!(&got.bytes().await.unwrap()[..], b"%PDF-1.4 lease");
    // Another person's id is not found.
    assert_eq!(t.get(&format!("/api/files/{id}"), &ben).await.0, 404);
    // A kind sesh doesn't take, and one too large, are refused.
    let r = send(&c, "run.exe", "application/x-msdownload", b"MZ".to_vec())
        .await
        .unwrap();
    assert_eq!(r.status(), 415);
    let r = send(
        &c,
        "big.txt",
        "text/plain",
        vec![b'a'; crate::sent::MAX_BYTES + 1],
    )
    .await
    .unwrap();
    assert_eq!(r.status(), 413);
    assert_eq!(t.w.kernel.sent_list(&ana()).await.unwrap().len(), 1);
    // Text is never shown in the page: a download.
    let r = send(&c, "note.txt", "text/plain", b"hello".to_vec())
        .await
        .unwrap();
    let id: String = r.json::<Value>().await.unwrap()["id"]
        .as_str()
        .unwrap()
        .into();
    let got = t
        .req(reqwest::Method::GET, &format!("/api/files/{id}"), Some(&c))
        .send()
        .await
        .unwrap();
    assert!(
        got.headers()["content-disposition"]
            .to_str()
            .unwrap()
            .starts_with("attachment")
    );
    assert_eq!(got.headers()["content-type"], "application/octet-stream");
    // Sent with a message, it is that message's.
    let chat = t.chat("ana", A1).await;
    t.rt.hears(A1, |_| {
        Box::pin(async {
            Ok(Heard::of(
                true,
                vec![text("Got it."), finish(), Ok(Event::Done)],
            ))
        })
    });
    let r = t
        .req(
            reqwest::Method::POST,
            &format!("/api/chats/{chat}/messages"),
            Some(&c),
        )
        .json(&json!({"text": "read this", "files": [id]}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let _ = r.text().await;
    let (_, v) = t.get(&format!("/api/chats/{chat}"), &c).await;
    assert_eq!(v["messages"][0]["files"][0]["name"], "note.txt");
}

/// The sign-in's token a response's cookie carries.
fn cookie_of(r: &reqwest::Response) -> String {
    let set = r.headers()["set-cookie"].to_str().unwrap();
    assert!(set.starts_with(&format!("{COOKIE}=")), "{set}");
    assert!(set.contains("HttpOnly") && set.contains("Secure") && set.contains("SameSite=Strict"));
    set.split(';')
        .next()
        .unwrap()
        .split_once('=')
        .unwrap()
        .1
        .to_string()
}

#[tokio::test]
async fn a_passkey_is_made_from_a_first_link_signs_in_and_is_added_in_account() {
    use crate::signin::authenticator::Passkey;
    let t = t().await;
    let post = reqwest::Method::POST;
    // The first link's passkey spends the link and signs in.
    let link = t.w.kernel.first_link(&ana()).await.unwrap();
    let (s, o) = t
        .post("/api/first/passkey/begin", None, json!({"token": link}))
        .await;
    assert_eq!(s, 200, "{o}");
    assert_eq!(o["rp"]["id"], "chat.test");
    let mut p = Passkey::new(APP);
    let r = t
        .req(post.clone(), "/api/first/passkey/finish", None)
        .json(&json!({"token": link, "attestation": p.create(&o), "device": "iPhone"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 204);
    let first = cookie_of(&r);
    let (s, me) = t.get("/api/me", &first).await;
    assert_eq!((s, me["user"].as_str()), (200, Some("ana")));
    assert_eq!(me["methods"][0]["kind"], "passkey");
    let (s, v) = t
        .post("/api/first/passkey/begin", None, json!({"token": link}))
        .await;
    assert_eq!((s, v), (410, json!({"error": "link"})), "spent");
    // Signing in with it names no one.
    let (s, o) = t.post("/api/signin/passkey/begin", None, json!({})).await;
    assert_eq!(s, 200, "{o}");
    assert_eq!(o["userVerification"], "required");
    let r = t
        .req(post.clone(), "/api/signin/passkey/finish", None)
        .json(&json!({"assertion": p.get(&o), "device": "Mac"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 204);
    let c = cookie_of(&r);
    let (_, me) = t.get("/api/me", &c).await;
    assert_eq!(me["user"], "ana");
    // An unknown passkey answers as a wrong password; no answer is 400.
    let (_, o) = t.post("/api/signin/passkey/begin", None, json!({})).await;
    let mut stranger = Passkey::new(APP);
    stranger.user = vec![3; 64];
    let (s, v) = t
        .post(
            "/api/signin/passkey/finish",
            None,
            json!({"assertion": stranger.get(&o), "device": "x"}),
        )
        .await;
    assert_eq!((s, v), (401, json!({"error": "signin"})));
    let (s, _) = t
        .post("/api/signin/passkey/finish", None, json!({"device": "x"}))
        .await;
    assert_eq!(s, 400);
    // From another site: refused before anything.
    let r = http()
        .post(format!("{}/api/signin/passkey/begin", t.base))
        .header("origin", "https://evil.test")
        .header(PAGE_HEADER, "1")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
    // Account: a second passkey, with a fresh check.
    let (s, _) = t.post("/api/methods/passkey/begin", None, json!({})).await;
    assert_eq!(s, 403, "signed in only");
    let (s, o) = t
        .post("/api/methods/passkey/begin", Some(&c), json!({}))
        .await;
    assert_eq!(s, 200, "{o}");
    assert_eq!(o["excludeCredentials"].as_array().unwrap().len(), 1);
    let mut laptop = Passkey::new(APP);
    let (s, v) = t
        .post(
            "/api/methods/passkey/finish",
            Some(&c),
            json!({"attestation": laptop.create(&o), "device": "MacBook"}),
        )
        .await;
    assert_eq!(s, 204, "{v}");
    let (_, me) = t.get("/api/me", &c).await;
    assert_eq!(me["methods"].as_array().unwrap().len(), 2);
    // Past ten minutes: 401 fresh, at begin and at finish.
    let (_, begun) = t
        .post("/api/methods/passkey/begin", Some(&c), json!({}))
        .await;
    t.w.clock
        .set(crate::testing::world::START + crate::signin::FRESH_SECS + 1);
    let (s, v) = t
        .post("/api/methods/passkey/begin", Some(&c), json!({}))
        .await;
    assert_eq!((s, v), (401, json!({"error": "fresh"})));
    let (s, v) = t
        .post(
            "/api/methods/passkey/finish",
            Some(&c),
            json!({"attestation": Passkey::new(APP).create(&begun), "device": "x"}),
        )
        .await;
    assert_eq!((s, v), (401, json!({"error": "fresh"})));
    // The laptop's passkey signs in, and that sign-in is fresh.
    let (_, o) = t.post("/api/signin/passkey/begin", None, json!({})).await;
    let r = t
        .req(post, "/api/signin/passkey/finish", None)
        .json(&json!({"assertion": laptop.get(&o), "device": "MacBook"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 204);
    let fresh = cookie_of(&r);
    let (s, _) = t
        .post("/api/methods/passkey/begin", Some(&fresh), json!({}))
        .await;
    assert_eq!(s, 200);
}

#[tokio::test]
async fn a_rename_shows_at_another_sign_in_and_a_search_finds_the_owners_chats_only() {
    // T034: §4's PATCH and `GET /api/chats?q=`.
    let t = t().await;
    let c = t.signed_in("ana").await;
    let r = t
        .req(reqwest::Method::POST, "/api/signin/password", None)
        .json(&json!({"user": "ana", "password": "a long enough passphrase", "device": "iPad"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 204);
    let other = cookie_of(&r);
    let id = t.chat("ana", A1).await;
    let said = |text: &str| Message {
        who: Said::Person,
        at: String::new(),
        text: text.into(),
        marks: vec![],
    };
    t.w.kernel
        .chat_add(
            &ana(),
            &id,
            vec![said("the boiler makes a knocking noise")],
            None,
        )
        .await
        .unwrap();
    let r = t
        .req(
            reqwest::Method::PATCH,
            &format!("/api/chats/{id}"),
            Some(&c),
        )
        .json(&json!({"name": "Boiler"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 204);
    let (s, chat) = t.get(&format!("/api/chats/{id}"), &other).await;
    assert_eq!((s, chat["name"].as_str()), (200, Some("Boiler")));
    // Ben's chat holds the same word.
    let bc = t.chat("ben", B1).await;
    t.w.kernel
        .chat_add(
            &Owner("ben".into()),
            &bc,
            vec![said("knocking again")],
            None,
        )
        .await
        .unwrap();
    let ids = |v: &Value| -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap().to_string())
            .collect()
    };
    for q in ["boil", "KNOCKING"] {
        let (s, found) = t.get(&format!("/api/chats?q={q}"), &c).await;
        assert_eq!((s, ids(&found)), (200, vec![id.clone()]), "{q}");
    }
    let (_, none) = t.get("/api/chats?q=nowhere", &c).await;
    assert_eq!(ids(&none), Vec::<String>::new());
}

#[tokio::test]
async fn no_route_edits_a_sent_message_or_asks_for_a_new_reply() {
    // T036 (FR-020a): a sent message stays as sent.
    let t = t().await;
    let c = t.signed_in("ana").await;
    let id = t.chat("ana", A1).await;
    for (m, path) in [
        (
            reqwest::Method::PATCH,
            format!("/api/chats/{id}/messages/1"),
        ),
        (reqwest::Method::PUT, format!("/api/chats/{id}/messages/1")),
        (
            reqwest::Method::DELETE,
            format!("/api/chats/{id}/messages/1"),
        ),
        (reqwest::Method::POST, format!("/api/chats/{id}/regenerate")),
        (
            reqwest::Method::POST,
            format!("/api/chats/{id}/messages/1/regenerate"),
        ),
        (reqwest::Method::PUT, format!("/api/chats/{id}/messages")),
        (reqwest::Method::PATCH, format!("/api/chats/{id}/messages")),
    ] {
        let s = t
            .req(m.clone(), &path, Some(&c))
            .send()
            .await
            .unwrap()
            .status();
        assert!(s == 404 || s == 405, "{m} {path}: {s}");
    }
}

#[tokio::test]
async fn a_reply_with_no_thinking_sends_none_and_a_page_gone_away_leaves_it_whole() {
    // T049: no thinking, no `thinking` event. T020: the page closing
    // mid-reply doesn't cut what is written.
    let t = t().await;
    let c = t.signed_in("ana").await;
    let id = t.chat("ana", A1).await;
    t.rt.hears(A1, |_| {
        Box::pin(async {
            Ok(Heard::of(
                true,
                vec![text("Plain."), finish(), Ok(Event::Done)],
            ))
        })
    });
    let (s, ev) = t.send(&c, &id, "hello").await;
    assert_eq!(s, 200);
    assert!(ev.iter().all(|(n, _)| n != "thinking"), "{ev:?}");
    // The next reply takes its time; the page reads its first event and
    // goes away.
    t.rt.hears(A1, |_| {
        Box::pin(async {
            let first = futures_util::stream::iter(vec![text("Slowly, ")]);
            let rest = futures_util::stream::once(async {
                tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                text("but whole.")
            });
            let rest = futures_util::StreamExt::chain(
                rest,
                futures_util::stream::iter(vec![finish(), Ok(Event::Done)]),
            );
            Ok(Heard::new(
                true,
                futures_util::StreamExt::chain(first, rest),
            ))
        })
    });
    let r = t
        .req(
            reqwest::Method::POST,
            &format!("/api/chats/{id}/messages"),
            Some(&c),
        )
        .json(&json!({"text": "and then?"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let mut body = r.bytes_stream();
    futures_util::StreamExt::next(&mut body)
        .await
        .unwrap()
        .unwrap();
    drop(body);
    let mut whole = false;
    for _ in 0..50 {
        let (_, chat) = t.get(&format!("/api/chats/{id}"), &c).await;
        if chat["messages"].as_array().map(Vec::len) == Some(4) {
            assert_eq!(chat["messages"][3]["text"], "Slowly, but whole.");
            whole = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(whole, "the reply was written whole");
}

#[tokio::test]
async fn a_same_origin_read_with_no_origin_header_is_the_pages() {
    // T058 (review): a browser sends no `Origin` on a same-origin GET;
    // its own `Sec-Fetch-Site` says where it came from instead.
    let t = t().await;
    let c = t.signed_in("ana").await;
    let get = |site: Option<&'static str>, page: bool| {
        let mut r = http()
            .get(format!("{}/api/me", t.base))
            .header("cookie", format!("{COOKIE}={c}"));
        if let Some(s) = site {
            r = r.header("sec-fetch-site", s);
        }
        if page {
            r = r.header(PAGE_HEADER, "1");
        }
        r
    };
    let status =
        |r: reqwest::RequestBuilder| async move { r.send().await.unwrap().status().as_u16() };
    assert_eq!(status(get(Some("same-origin"), true)).await, 200);
    for (site, page) in [
        (None, true),
        (Some("cross-site"), true),
        (Some("same-site"), true),
        (Some("none"), true),
        (Some("same-origin"), false),
    ] {
        assert_eq!(status(get(site, page)).await, 403, "{site:?} {page}");
    }
    // A write still needs its Origin.
    let r = http()
        .post(format!("{}/api/signout", t.base))
        .header("sec-fetch-site", "same-origin")
        .header(PAGE_HEADER, "1")
        .header("cookie", format!("{COOKIE}={c}"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
}

/// specs/124 T023, T024: the page's zone becomes its owner's, unknown
/// ones change nothing, the audit names no zone, another person keeps
/// theirs; `/api/me` says the zone and whether one was given.
#[tokio::test]
async fn the_pages_zone_becomes_the_persons_and_nobody_elses() {
    let t = t().await;
    let c = t.signed_in("ana").await;
    let ben = t.signed_in("ben").await;
    let (s, me) = t.get("/api/me", &c).await;
    assert_eq!(s, 200);
    assert_eq!(me["zone"], "UTC");
    assert_eq!(me["zone_given"], false);

    let with = |cookie: &str, zone: &str| {
        t.req(reqwest::Method::GET, "/api/me", Some(cookie))
            .header(ZONE_HEADER, zone)
            .send()
    };
    let r = with(&c, "America/New_York").await.unwrap();
    assert_eq!(r.status(), 200);
    let me: Value = r.json().await.unwrap();
    assert_eq!(me["zone"], "America/New_York");
    assert_eq!(me["zone_given"], true);
    assert_eq!(me["zone_from"], "browser");
    // The same zone again writes nothing more.
    with(&c, "America/New_York").await.unwrap();
    // An unknown one changes nothing.
    with(&c, "Mars/Olympus_Mons").await.unwrap();
    let (_, me) = t.get("/api/me", &c).await;
    assert_eq!(me["zone"], "America/New_York");
    // Ben's is still his own.
    let (_, me) = t.get("/api/me", &ben).await;
    assert_eq!(me["zone"], "UTC");
    assert_eq!(me["zone_given"], false);

    let rows: Vec<Value> =
        t.w.db
            .audit_rows()
            .await
            .into_iter()
            .filter(|r| r["feature"] == "whereabouts")
            .collect();
    assert!(!rows.is_empty());
    assert!(
        rows.iter()
            .all(|r| r["owner"] == "ana" && r["action"] == "zone_set")
    );
    let allowed = rows.iter().filter(|r| r["outcome"] == "allowed").count();
    assert_eq!(allowed, 1, "one change, so one allowed step: {rows:?}");
    for r in &rows {
        assert!(
            !r.to_string().contains("New_York"),
            "the audit names no zone"
        );
    }
}

/// specs/124 T055 (§2): a location is kept, cleared and switched by its
/// owner alone; a bad point and a point while off are refused and keep
/// nothing.
#[tokio::test]
async fn a_location_is_kept_cleared_and_switched_by_its_owner() {
    let t = t().await;
    let c = t.signed_in("ana").await;
    let ben = t.signed_in("ben").await;
    let (s, w) = t.get("/api/whereabouts", &c).await;
    assert_eq!(s, 200);
    assert_eq!(w["location_on"], true);
    assert!(w["location"].is_null());

    let (s, _) = t
        .post(
            "/api/whereabouts",
            Some(&c),
            json!({"lat": 38.8462, "lon": -77.3064, "accuracy": 30.0}),
        )
        .await;
    assert_eq!(s, 204);
    let (_, w) = t.get("/api/whereabouts", &c).await;
    assert_eq!(w["location"]["lat"], 38.8462);
    assert!(w["location"]["taken"].as_str().unwrap().contains('['));
    let (_, w) = t.get("/api/whereabouts", &ben).await;
    assert!(w["location"].is_null(), "ben sees no one's location");

    let (s, _) = t
        .post(
            "/api/whereabouts",
            Some(&c),
            json!({"lat": 91.0, "lon": 0.0, "accuracy": 10.0}),
        )
        .await;
    assert_eq!(s, 400);

    let r = t
        .req(
            reqwest::Method::PUT,
            "/api/whereabouts/location_on",
            Some(&c),
        )
        .json(&json!({"on": false}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 204);
    let (_, w) = t.get("/api/whereabouts", &c).await;
    assert_eq!(w["location_on"], false);
    assert!(w["location"].is_null(), "off clears in the same step");
    let (s, _) = t
        .post(
            "/api/whereabouts",
            Some(&c),
            json!({"lat": 38.8, "lon": -77.3, "accuracy": 30.0}),
        )
        .await;
    assert_eq!(s, 409);

    let r = t
        .req(
            reqwest::Method::PUT,
            "/api/whereabouts/location_on",
            Some(&c),
        )
        .json(&json!({"on": true}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 204);
    t.post(
        "/api/whereabouts",
        Some(&c),
        json!({"lat": 38.8, "lon": -77.3, "accuracy": 30.0}),
    )
    .await;
    let r = t
        .req(
            reqwest::Method::DELETE,
            "/api/whereabouts/location",
            Some(&c),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 204);
    let (_, w) = t.get("/api/whereabouts", &c).await;
    assert!(w["location"].is_null());
    assert_eq!(w["location_on"], true, "Clear leaves the switch on");

    // Not signed in: refused.
    let r = t
        .req(reqwest::Method::GET, "/api/whereabouts", None)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
}
