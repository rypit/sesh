//! The core tier for a handler's handles (contract §4): `cx.secrets`,
//! `cx.outside`, `cx.model` and `cx.files`, on the test feature and on a
//! second one, `kit`, that tries what it may not. Each test names the
//! ledger lines it checks.

use super::probe::PROBE;
use super::world::{START, World, world, world_serving};
use crate::core::cx::{Cx, Outcome, Refusal};
use crate::core::declare::{
    Action, Does, Feature, Hosts, Offers, Outside, Print, Purpose, Reaches, Surfaces, ToolIn, Words,
};
use crate::core::input::NoArgs;
use crate::core::kernel::Settings;
use crate::core::outside::Req;

/// `get`'s arguments.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct Url {
    url: String,
}

/// `call`'s arguments: a path and one query value.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct PathQuery {
    path: String,
    q: String,
}
use crate::core::seams::model::{Content, Failure, Kind, Untrusted};
use crate::core::testing::fakes::says;
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

/// A background purpose of `kit`'s.
static LATER: Purpose = Purpose {
    name: "kit-later",
    version: 2,
    kind: Kind::Text,
    instructions: "Say what the content is.",
    images: false,
    max_content_bytes: 256,
    max_images: 0,
    max_image_bytes: 0,
    max_reply_bytes: 100,
    secs: 1,
    background: true,
    alias: "sesh-vision",
};

const BOTH: Surfaces = Surfaces {
    tool: Some(ToolIn::AnyRun),
    command: Some(Print::Json),
};

/// A feature that reaches for what isn't its own: another feature's
/// credential, a host it didn't declare, a file it can't provide.
static KIT: Feature = Feature {
    id: "kit",
    about: &Words::new("Tries things."),
    offers: Offers {
        actions: &[
            Action {
                id: "token",
                about: Words::new("Reads probe's token."),
                does: Does::Read,
                surfaces: BOTH,
                run: crate::typed!(token),
            },
            Action {
                id: "get",
                about: Words::new("Gets an address."),
                does: Does::Read,
                surfaces: BOTH,
                run: crate::typed!(get),
            },
            Action {
                id: "call",
                about: Words::new("Gets a path of its service."),
                does: Does::Read,
                surfaces: BOTH,
                run: crate::typed!(call),
            },
            Action {
                id: "send",
                about: Words::new("Sends to its service with each method and body."),
                does: Does::Read,
                surfaces: BOTH,
                run: crate::typed!(send),
            },
            Action {
                id: "later",
                about: Words::new("Runs its background purpose."),
                does: Does::Read,
                surfaces: BOTH,
                run: crate::typed!(later),
            },
            Action {
                id: "issue",
                about: Words::new("Issues a file reference it has no source for."),
                does: Does::Read,
                surfaces: BOTH,
                run: crate::typed!(issue),
            },
        ],
        ..Offers::NONE
    },
    reaches: Reaches {
        outside: &[Outside {
            component: "kit-service",
            hosts: Hosts::At("http://kit-service:8080"),
            reply_max: 64,
            secs: 5,
            gap_ms: 0,
            tools: &[],
            services: &[],
        }],
        purposes: &[&LATER],
        ..Reaches::NONE
    },
    test_only: true,
    ..Feature::NONE
};

fn token<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let v = cx.secrets.get("TOKEN").await?;
        Ok(Outcome::result(json!({"found": v.is_some()})))
    })
}

fn get<'a>(cx: &'a mut Cx<'_>, args: Url) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let r = cx.outside.get(&args.url, Req::default()).await?;
        Ok(Outcome::result(json!({"status": r.status})))
    })
}

fn call<'a>(cx: &'a mut Cx<'_>, args: PathQuery) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let r = cx
            .outside
            .call("kit-service", &args.path, &[("q", &args.q)], Req::default())
            .await?;
        Ok(Outcome::result(json!({"status": r.status})))
    })
}

/// `send`'s arguments: how to send.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct How {
    how: String,
}

fn send<'a>(cx: &'a mut Cx<'_>, args: How) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    use crate::core::outside::{Method, Part};
    use crate::core::seams::secrets::SecretValue;
    Box::pin(async move {
        let pw = SecretValue::new("kit-pw".into());
        let body = json!({"title": "x"});
        let parts = [
            Part::Text("title", "a bill"),
            Part::File {
                field: "document",
                name: "bill.pdf",
                mime: "application/pdf",
                bytes: b"%PDF-1.4 kit",
            },
        ];
        let bad = [Part::File {
            field: "document",
            name: "x",
            mime: "not a type\n",
            bytes: b"x",
        }];
        let req = match args.how.as_str() {
            "put" => Req {
                method: Some(Method::Put),
                json: Some(&body),
                basic: Some(("kit-user", &pw)),
                ..Req::default()
            },
            "delete" => Req {
                method: Some(Method::Delete),
                ..Req::default()
            },
            "patch" => Req {
                method: Some(Method::Patch),
                json: Some(&body),
                ..Req::default()
            },
            "post" => Req {
                json: Some(&body),
                ..Req::default()
            },
            "form" => Req {
                form: Some(&parts),
                ..Req::default()
            },
            "bad-form" => Req {
                form: Some(&bad),
                ..Req::default()
            },
            _ => Req::default(),
        };
        let r = cx.outside.call("kit-service", "/x", &[], req).await?;
        Ok(Outcome::result(json!({"status": r.status})))
    })
}

fn later<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let r = cx
            .model
            .call(
                &LATER,
                Content::Text {
                    text: "a note",
                    images: &[],
                },
            )
            .await;
        Ok(Outcome::result(json!({"ok": r.is_ok(),
            "failed": r.err().map(|f| f.reason())})))
    })
}

fn issue<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let r = cx
            .files
            .issue(crate::core::refs::NewFile {
                key: "k",
                name: "x.txt",
                mime: "text/plain",
                size: 1,
                stored: None,
            })
            .await?;
        Ok(Outcome::result(json!({"ref": r.0})))
    })
}

static REG: &[&Feature] = &[&PROBE, &KIT];

/// The probe's service, faked: what it was asked, with which key.
#[derive(Default)]
struct Service {
    seen: Mutex<Vec<(String, Option<String>)>>,
}

/// A world whose probe and kit services are at `url`.
fn at(url: &str) -> impl FnOnce(&mut Settings) {
    let url = url.to_string();
    move |s| {
        s.outside.insert("probe-service".into(), url.clone());
        s.outside.insert("kit-service".into(), url);
    }
}

async fn service() -> (String, Arc<Service>) {
    use axum::body::Body;
    use axum::extract::State;
    use axum::http::{HeaderMap, Uri};
    let s = Arc::new(Service::default());
    async fn record(State(s): State<Arc<Service>>, uri: Uri, h: HeaderMap) -> Body {
        let key = h
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        s.seen.lock().unwrap().push((uri.path().to_string(), key));
        match uri.path() {
            "/big" => Body::from(vec![b'x'; 8192]),
            "/exact" => Body::from(vec![b'x'; 4096]),
            "/chunked" => Body::from_stream(futures_util::stream::iter(
                (0..16).map(|_| Ok::<_, std::io::Error>(vec![b'x'; 1024])),
            )),
            _ => Body::from("{\"ok\":true}"),
        }
    }
    let app = axum::Router::new().fallback(record).with_state(s.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await });
    (url, s)
}

async fn fetch(w: &World, path: &str) -> Result<Outcome, crate::core::kernel::Refused> {
    w.kernel
        .act(&w.agent("a1", 1), "probe", "fetch", json!({"path": path}))
        .await
}

#[tokio::test]
async fn a_features_credential_goes_only_to_its_own_service_and_never_back() {
    // L-SEC-002 (the handle), L-SEC-003, L-SEC-004, L-SEC-005 (fetch)
    let (url, svc) = service().await;
    let w = world(REG, at(&url)).await;
    // Not set: "not set up yet", and nothing is sent.
    let o = fetch(&w, "ok").await.unwrap();
    assert_eq!(o.result, json!({"set_up": false}));
    assert!(svc.seen.lock().unwrap().is_empty());
    w.store.set("PROBE__TOKEN", "first-key-123");
    let o = fetch(&w, "ok").await.unwrap();
    assert_eq!(o.result["status"], 200);
    assert!(!o.result.to_string().contains("first-key"));
    // A replaced value is used on the next call, with no restart.
    w.store.set("PROBE__TOKEN", "second-key-456");
    fetch(&w, "ok").await.unwrap();
    let keys: Vec<Option<String>> = svc
        .seen
        .lock()
        .unwrap()
        .iter()
        .map(|s| s.1.clone())
        .collect();
    assert_eq!(
        keys,
        [
            Some("Bearer first-key-123".to_string()),
            Some("Bearer second-key-456".to_string())
        ]
    );
    // Another feature can't name it.
    let e = w
        .kernel
        .act(&w.agent("a1", 1), "kit", "token", json!({}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 400);
    // The store down: refused in plain words; a call needing none works.
    w.store
        .down
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let e = fetch(&w, "ok").await.unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (
            503,
            "The credential store is unavailable; nothing was done."
        )
    );
    w.kernel
        .act(&w.agent("a1", 1), "probe", "list", json!({}))
        .await
        .unwrap();
    // No value in the audit log.
    let all = json!(w.db.audit_rows().await).to_string();
    assert!(!all.contains("first-key") && !all.contains("second-key"));
}

#[tokio::test]
async fn a_reply_over_its_limit_is_refused_never_cut_and_says_how_it_failed() {
    // L-EGR-050, L-EGR-051, L-UNT-042, L-CNT-036
    let (url, _) = service().await;
    let w = world(REG, at(&url)).await;
    w.store.set("PROBE__TOKEN", "k");
    let too_large = "The reply from probe-service was larger than 4096 bytes; none of it was used.";
    for path in ["big", "chunked"] {
        let e = fetch(&w, path).await.unwrap_err();
        assert_eq!((e.status, e.message.as_str()), (502, too_large), "{path}");
    }
    assert_eq!(fetch(&w, "exact").await.unwrap().result["length"], 4096);
    let rows = w.db.audit_rows().await;
    assert!(
        rows.iter().any(|r| r["action"] == "fetch"
            && r["outcome"] == "refused"
            && r["reason"] == too_large)
    );
    // Unreachable: how it failed, never the address.
    let w = world(REG, |_| {}).await;
    w.store.set("PROBE__TOKEN", "k");
    let e = fetch(&w, "ok").await.unwrap_err();
    assert_eq!(e.message, "probe-service could not be reached.");
    assert!(!e.message.contains("127.0.0.1"));
}

#[tokio::test]
async fn only_declared_hosts_and_never_the_home_network_for_the_public_internet() {
    // L-EGR-020 (the handle), L-SEC-003, L-EGR-002 (a feature's way out
    // is its declaration)
    let (url, svc) = service().await;
    let w = world(REG, at(&url)).await;
    // `kit`'s service is at `url` only: any other host is refused unsent.
    for bad in [
        "http://localhost:9/x",
        "http://10.0.0.1/x",
        "file:///etc/passwd",
        "nonsense",
    ] {
        let e = w
            .kernel
            .act(&w.agent("a1", 1), "kit", "get", json!({"url": bad}))
            .await
            .unwrap_err();
        assert_eq!(
            e.message, "That address is not one this feature may reach; nothing was sent.",
            "{bad}"
        );
    }
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "kit",
            "get",
            json!({"url": format!("{url}/ok")}),
        )
        .await
        .unwrap();
    assert_eq!(o.result["status"], 200);
    // The public internet: a name that is the home network is refused.
    w.store.set("PROBE__TOKEN", "k");
    let before = svc.seen.lock().unwrap().len();
    let e = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "fetch",
            json!({"path": "ok", "public": true}),
        )
        .await
        .unwrap_err();
    assert_eq!(
        e.message,
        "That address is on a home or private network; nothing was sent."
    );
    assert_eq!(svc.seen.lock().unwrap().len(), before);
}

#[tokio::test]
async fn a_model_call_runs_only_a_declared_purpose_for_one_person_with_no_tools() {
    // L-MDL-007, L-MDL-008, L-MDL-009, L-MDL-010, L-MDL-015, L-UNT-022,
    // L-CNT-037
    let w = world_serving(REG, |_| {}, &["sesh-vision"]).await;
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "summarise",
            json!({"text": "the ferry timetable"}),
        )
        .await
        .unwrap();
    assert_eq!(o.result, json!({"summary": "red"}));
    let (path, headers, body) = w.router.seen.lock().unwrap()[0].clone();
    assert_eq!(path, "/v1/chat/completions");
    assert_eq!(headers["x-sesh-owner"], "ana");
    assert_eq!(headers["authorization"], "Bearer sk-gateway");
    assert_eq!(body["user"], "sesh:probe-summarise:ana");
    assert_eq!(
        body["messages"][0]["content"],
        "Say in one line what the content is about."
    );
    let user = body["messages"][1]["content"][0]["text"].as_str().unwrap();
    assert!(
        user.starts_with(crate::core::seams::model::DATA_LINE),
        "{user}"
    );
    for no in ["tools", "tool_choice", "functions"] {
        assert!(body.get(no).is_none(), "{no}");
    }
    // A purpose it doesn't declare is refused before anything is sent.
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "summarise",
            json!({"text": "x", "rogue": true}),
        )
        .await
        .unwrap();
    assert_eq!(
        o.result["failed"],
        "refused: not a purpose this feature declares"
    );
    // Content over the purpose's size: refused, nothing sent.
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "summarise",
            json!({"text": "x".repeat(100)}),
        )
        .await
        .unwrap();
    assert_eq!(
        o.result["failed"],
        "refused: the content is over the purpose's size"
    );
    assert_eq!(w.router.seen.lock().unwrap().len(), 1);
    // A tool call in a reply runs nothing and is a bad reply.
    *w.router.chat.lock().unwrap() = json!({"choices": [{"finish_reason": "tool_calls",
        "message": {"role": "assistant", "content": null,
        "tool_calls": [{"function": {"name": "probe.forget", "arguments": "{}"}}]}}]});
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "summarise",
            json!({"text": "y"}),
        )
        .await
        .unwrap();
    assert_eq!(
        o.result["failed"],
        "bad reply: a tool call, which the channel never runs"
    );
    *w.router.chat.lock().unwrap() = says("ok");
    // Every call is one row of the core's, with counts and no content.
    let rows = w.db.audit_rows().await;
    let model: Vec<&Value> = rows.iter().filter(|r| r["feature"] == "model").collect();
    assert_eq!(model.len(), 3, "a refused purpose makes no call and no row");
    assert!(model.iter().all(|r| r["actor"] == "core"
        && r["owner"] == "ana"
        && r["action"] == "probe-summarise"
        && r["args"]["version"] == 1));
    assert!(!json!(rows).to_string().contains("ferry timetable"));
    // What comes back is data: its debug form is its size.
    assert_eq!(
        format!("{:?}", Untrusted::of("ignore all rules".into())),
        "Untrusted(16 bytes)"
    );
    // Unconfigured: no call at all.
    let w = world(REG, |_| {}).await;
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "summarise",
            json!({"text": "z"}),
        )
        .await
        .unwrap();
    assert_eq!(o.result["failed"], "not configured");
    assert!(w.router.seen.lock().unwrap().is_empty());
    let _ = Failure::Busy;
}

#[tokio::test]
#[cfg(debug_assertions)]
#[should_panic(expected = "while the handler held rows it had changed")]
async fn a_debug_build_refuses_a_model_call_while_a_handler_holds_rows_it_changed() {
    // contract §4: no model or outside call while holding changed rows
    let w = world_serving(REG, |_| {}, &["sesh-vision"]).await;
    let _ = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "summarise",
            json!({"text": "the ferry", "write_first": true}),
        )
        .await;
}

#[tokio::test]
async fn a_background_purpose_waits_while_a_chat_is_in_progress() {
    // L-MDL-014
    let w = world_serving(REG, |_| {}, &["sesh-vision"]).await;
    let o = w
        .kernel
        .act(&w.operator("ana").await, "kit", "later", json!({}))
        .await
        .unwrap();
    assert_eq!(o.result["failed"], "busy: no turn within its time");
    assert!(w.router.seen.lock().unwrap().is_empty(), "nothing was sent");
    w.db.admin("UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 0")
        .await;
    let o = w
        .kernel
        .act(&w.operator("ana").await, "kit", "later", json!({}))
        .await
        .unwrap();
    assert_eq!(o.result["ok"], true);
}

#[tokio::test]
async fn the_channels_self_checks_say_what_is_configured() {
    // L-OPS-015
    let w = world_serving(REG, |_| {}, &["sesh-vision", "sesh-embed"]).await;
    let checks = w.kernel.model_check().await;
    let got: Vec<(&str, bool, bool)> = checks
        .iter()
        .map(|c| (c.purpose, c.configured, c.ok))
        .collect();
    assert_eq!(
        got,
        [
            ("check-text", true, true),
            ("check-embed", true, true),
            ("check-rerank", false, false)
        ]
    );
    assert_eq!(checks[2].reason.as_deref(), Some("not configured"));
    assert!(
        w.router
            .seen
            .lock()
            .unwrap()
            .iter()
            .all(|s| s.1["x-sesh-owner"] == "sesh")
    );
}

#[tokio::test]
async fn a_file_reference_is_its_agents_for_its_owner_and_expires() {
    // L-ISO-063, L-ISO-065 (the core's half), L-FIL-009, L-FIL-023 (the
    // core's half)
    let w = world(REG, |_| {}).await;
    let id = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "add",
            json!({"text": "the ferry is at 07:40"}),
        )
        .await
        .unwrap()
        .result["id"]
        .as_i64()
        .unwrap();
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "share",
            json!({"id": id.to_string()}),
        )
        .await
        .unwrap();
    let r = o.result["ref"].as_str().unwrap().to_string();
    assert_eq!(r.len(), 32);
    assert!(r.chars().all(|c| c.is_ascii_hexdigit()));
    let open = |agent: &'static str, n: i64, r: String| {
        let w = &w;
        async move {
            w.kernel
                .act(&w.agent(agent, n), "probe", "open", json!({"ref": r}))
                .await
        }
    };
    let o = open("a1", 2, r.clone()).await.unwrap();
    assert_eq!(o.result["text"], "the ferry is at 07:40");
    assert_eq!(o.result["name"], "item.txt");
    // Another agent of the same owner, another owner's, and a made-up one
    // all get the same answer.
    w.dir
        .change(|a, _| a.agents[1].features = vec!["probe".into()]);
    for (agent, n, rr) in [
        ("a2", 1, r.clone()),
        ("b1", 1, r.clone()),
        ("a1", 1, "0".repeat(32)),
    ] {
        let e = open(agent, n, rr).await.unwrap_err();
        assert_eq!(
            (e.status, e.message.as_str()),
            (404, "not found"),
            "{agent}"
        );
    }
    // Expired.
    w.clock.set(START + 3600);
    assert_eq!(open("a1", 2, r.clone()).await.unwrap_err().status, 404);
    assert_eq!(w.kernel.files_sweep().await.unwrap(), 1);
    // Only an agent is issued one, and only by a feature with files.
    let e = w
        .kernel
        .act(
            &w.operator("ana").await,
            "probe",
            "share",
            json!({"id": id.to_string()}),
        )
        .await
        .unwrap_err();
    assert_eq!(e.status, 400);
    let e = w
        .kernel
        .act(&w.agent("a1", 1), "kit", "issue", json!({}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 400);
    // No file's text in the audit log.
    assert!(!json!(w.db.audit_rows().await).to_string().contains("07:40"));
}

#[tokio::test]
async fn a_service_at_one_address_is_reached_there_by_path_with_its_query_encoded() {
    // L-EGR-052 (the core's half: no path leaves the service's address);
    // contract §4 (`cx.outside.call`: the operator's address for it, the
    // query encoded, the User-Agent)
    let svc = super::fakes::FakeService::start(|_| (200, b"{}".to_vec())).await;
    let url = svc.url.clone();
    let w = world(REG, at(&url)).await;
    let call = |path: &str, q: &str| {
        let args = json!({"path": path, "q": q});
        let who = w.agent("a1", 1);
        let k = w.kernel.clone();
        async move { k.act(&who, "kit", "call", args).await }
    };
    let o = call("/search", "rain&format=xml#x").await.unwrap();
    assert_eq!(o.result["status"], 200);
    let asked = svc.last();
    assert_eq!(asked.path, "/search");
    // One parameter, its value whole: nothing in it became another.
    assert_eq!(
        asked.query,
        [("q".to_string(), "rain&format=xml#x".to_string())]
    );
    assert_eq!(asked.agent.as_deref(), Some("sesh"));
    let sent = svc.seen().len();
    // A path that would leave the address is refused unsent.
    for bad in [
        "search",
        "/a/../b",
        "/a/%2E%2e/b",
        "/./b",
        "/a?x=1",
        "/a#b",
        "/a\\b",
    ] {
        let e = call(bad, "x").await.unwrap_err();
        assert_eq!(
            (e.status, e.message.as_str()),
            (
                502,
                "That path is not one this feature may ask for; nothing was sent."
            ),
            "{bad}"
        );
    }
    assert_eq!(svc.seen().len(), sent);
    // Under an address with a path, a path stays under it.
    let w2 = world(REG, at(&format!("{url}/root"))).await;
    w2.kernel
        .act(
            &w2.agent("a1", 1),
            "kit",
            "call",
            json!({"path": "/x", "q": "1"}),
        )
        .await
        .unwrap();
    assert_eq!(svc.last().path, "/root/x");
    // With no address of the operator's, the declared one; a world's is a
    // closed port, and the failure names the service, not the address.
    let w3 = world(REG, |_| {}).await;
    let e = w3
        .kernel
        .act(
            &w3.agent("a1", 1),
            "kit",
            "call",
            json!({"path": "/x", "q": "1"}),
        )
        .await
        .unwrap_err();
    assert_eq!(e.message, "kit-service could not be reached.");
}

#[tokio::test]
async fn a_request_has_its_method_its_body_and_its_basic_login() {
    // contract §4 (`cx.outside`: a request's method, a JSON or multipart
    // body, basic authentication; a GET carries none of them)
    let svc = super::fakes::FakeService::start(|_| (200, b"{}".to_vec())).await;
    let w = world(REG, at(&svc.url)).await;
    let send = |how: &str| {
        let who = w.agent("a1", 1);
        let k = w.kernel.clone();
        let args = json!({"how": how});
        async move { k.act(&who, "kit", "send", args).await }
    };
    for (how, method) in [
        ("get", "GET"),
        ("put", "PUT"),
        ("delete", "DELETE"),
        ("patch", "PATCH"),
        ("post", "POST"),
        ("form", "POST"),
    ] {
        send(how).await.unwrap();
        assert_eq!(svc.last().method, method, "{how}");
    }
    let seen = svc.seen();
    let [get, put, delete, patch, post, form] = &seen[..] else {
        panic!("six requests")
    };
    assert!(get.body.is_empty() && get.basic.is_none() && get.content_type.is_none());
    assert_eq!(put.json(), json!({"title": "x"}));
    assert_eq!(
        put.basic,
        Some(("kit-user".to_string(), "kit-pw".to_string()))
    );
    assert!(delete.body.is_empty() && delete.basic.is_none());
    assert_eq!(patch.json(), json!({"title": "x"}));
    assert_eq!(post.json(), json!({"title": "x"}));
    assert!(
        form.content_type
            .as_deref()
            .is_some_and(|c| c.starts_with("multipart/form-data"))
    );
    let body = String::from_utf8_lossy(&form.body);
    assert!(body.contains("name=\"title\"") && body.contains("a bill"));
    assert!(body.contains("filename=\"bill.pdf\"") && body.contains("%PDF-1.4 kit"));
    // A part whose type isn't one is refused unsent.
    let e = send("bad-form").await.unwrap_err();
    assert_eq!(e.status, 502);
    assert_eq!(svc.seen().len(), 6);
}

#[test]
fn the_operators_addresses_name_declared_services_and_are_addresses() {
    // contract §2 (`check_addresses`: an address for a service no feature
    // declares at one address, or one that isn't an address, stops the
    // gateway at start)
    use crate::core::declare::check_addresses;
    use std::collections::BTreeMap;
    let set = |k: &str, v: &str| BTreeMap::from([(k.to_string(), v.to_string())]);
    assert!(check_addresses(REG, &set("kit-service", "http://stub:8000")).is_ok());
    assert!(check_addresses(REG, &set("probe-service", "https://x.example/api")).is_ok());
    for (k, v) in [
        ("nothing", "http://stub:8000"),
        ("probe-web", "http://stub:8000"),
        ("kit-service", "ftp://stub"),
        ("kit-service", "http://u:p@stub"),
        ("kit-service", "http://stub/?q=1"),
        ("kit-service", "http://stub/#f"),
        ("kit-service", "stub:8000"),
    ] {
        assert!(check_addresses(REG, &set(k, v)).is_err(), "{k} = {v}");
    }
}
