//! The whole gateway on loopback ports (T008, T012): one chat from Open
//! WebUI's request to the follow-up run's post, every port with only its
//! routes. Open WebUI, the runtime and the executor are small fakes at
//! their seams; the gateway is the real one, served by `serve`.

use super::*;
use crate::core::agents::Settings as AgentSettings;
use crate::core::relay::USER_HEADER;
use crate::core::seams::executor::{Executor, Ran, Script};
use crate::core::seams::keys::Keys;
use crate::core::seams::runtime::Runtimes;
use crate::core::seams::webui::{Webui, fake};
use crate::core::testing::probe::PROBE;
use crate::core::testing::world::{A1, B1};
use crate::core::testing::world::{ADMIN, world};
use axum::Json;
use axum::extract::Path as P;
use axum::http::HeaderMap;
use base64::Engine;
use futures_util::future::BoxFuture;
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use std::sync::Mutex;

static REG: &[&crate::core::declare::Feature] = &[&PROBE];
const SECRET: &str = "jwt-test-secret";

fn jwt(sub: &str) -> String {
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let h = b64.encode(json!({"alg": "HS256"}).to_string());
    let at = crate::core::testing::world::START;
    let p = b64.encode(json!({"sub": sub, "iat": at, "exp": at + 300}).to_string());
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(SECRET.as_bytes()).unwrap();
    mac.update(format!("{h}.{p}").as_bytes());
    format!("{h}.{p}.{}", b64.encode(mac.finalize().into_bytes()))
}

async fn loopback() -> TcpListener {
    TcpListener::bind("127.0.0.1:0").await.unwrap()
}

fn http() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap()
}

/// An executor that sends each call of a JSON list to the executor port.
struct Forwarder {
    call: String,
}

impl Executor for Forwarder {
    fn run<'a>(&'a self, _agent: &'a str, s: &'a Script<'a>) -> BoxFuture<'a, Ran> {
        Box::pin(async move {
            let calls: Vec<Value> = serde_json::from_str(s.code).unwrap_or_default();
            let mut out = vec![];
            for c in calls {
                let r = http()
                    .post(&self.call)
                    .header("x-sesh-capability", s.capability)
                    .json(&c)
                    .send()
                    .await
                    .unwrap();
                out.push(r.json::<Value>().await.unwrap());
            }
            Ran::Completed {
                result: Value::Array(out),
                logs: json!([]),
            }
        })
    }

    fn host(&self, _agent: &str) -> Option<String> {
        Some("127.0.0.1".into())
    }
}

/// One MCP tool call over the streamable HTTP transport, as a runtime
/// makes it: the text of its result.
async fn mcp_call(base: &str, token: &str, tool: &str, args: Value) -> String {
    let c = http();
    let post = |body: Value, session: Option<String>| {
        let mut r = c
            .post(format!("{base}/mcp"))
            .bearer_auth(token)
            .header("accept", "application/json, text/event-stream")
            .json(&body);
        if let Some(s) = session {
            r = r.header("mcp-session-id", s);
        }
        r.send()
    };
    let init = post(
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "fake-runtime", "version": "1"}}}),
        None,
    )
    .await
    .unwrap();
    let session = init
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let _ = init.text().await;
    let _ = post(
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        session.clone(),
    )
    .await
    .unwrap()
    .text()
    .await;
    let r = post(
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {"name": tool, "arguments": args}}),
        session,
    )
    .await
    .unwrap()
    .text()
    .await
    .unwrap();
    for line in r.lines() {
        let Some(d) = line.strip_prefix("data:") else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(d.trim()) else {
            continue;
        };
        if v["id"] == 2 {
            return v["result"]["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .to_string();
        }
    }
    panic!("no result in {r}")
}

#[derive(Default)]
struct RuntimeSeen {
    /// (authorization, messages) of each request.
    asked: Vec<(String, Value)>,
    tool_text: Vec<String>,
}

/// The agent's runtime: a chat's turn runs one script through the
/// gateway's tools; a background run only replies.
async fn fake_runtime(agent_base: String) -> (String, Arc<Mutex<RuntimeSeen>>) {
    let seen: Arc<Mutex<RuntimeSeen>> = Arc::default();
    let s2 = seen.clone();
    let app = Router::new().route(
        "/{agent}/v1/chat/completions",
        post(
            move |P(agent): P<String>, h: HeaderMap, Json(b): Json<Value>| {
                let (seen, agent_base) = (s2.clone(), agent_base.clone());
                async move {
                    let auth = h
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_string();
                    seen.lock()
                        .unwrap()
                        .asked
                        .push((auth, b["messages"].clone()));
                    let chat = b["messages"]
                        .as_array()
                        .is_some_and(|m| m.iter().any(|m| m["content"] == "tidy up"));
                    let reply = if chat {
                        // A tool called directly, then a script (the
                        // agent is granted them), whose call comes
                        // back through the executor port.
                        let tok = crate::core::testing::world::token(&agent);
                        let shown =
                            mcp_call(&agent_base, &tok, "probe_show", json!({"card": "items"}))
                                .await;
                        let code = json!([
                            {"feature": "probe", "action": "remove", "args": {"text": "milk"}},
                        ])
                        .to_string();
                        let asked =
                            mcp_call(&agent_base, &tok, "execute", json!({"code": code})).await;
                        let t = format!("{shown}\n{asked}");
                        seen.lock().unwrap().tool_text.push(t);
                        "I asked you."
                    } else {
                        "Done after the yes."
                    };
                    let ev = |v: Value| format!("data: {v}\n\n");
                    let out = ev(json!({"choices": [{"index": 0, "delta": {"content": reply}}]}))
                        + "data: [DONE]\n\n";
                    ([("content-type", "text/event-stream")], out)
                }
            },
        ),
    );
    let l = loopback().await;
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await });
    (base, seen)
}

#[tokio::test]
async fn one_whole_chat_through_the_ports_with_a_card_an_ask_and_the_follow_up_posted() {
    // L-ISO-017, L-ISO-018, L-EGR-009, L-EGR-011, L-ISO-055 (an agent's
    // token on the people's port), L-RUN-001 (the runtime's own key),
    // L-RUN-032, L-CRD-024 (an approval card on the chat's reply),
    // L-APR-038 (the card answers), L-CNT-017, L-OTH-013
    let l = Listeners {
        agent: vec![loopback().await],
        executor: vec![loopback().await],
        people: vec![loopback().await],
        chat: vec![loopback().await],
        admin: vec![loopback().await],
        egress: vec![],
    };
    let addr = |v: &Vec<TcpListener>| format!("http://{}", v[0].local_addr().unwrap());
    let (agent_base, exec_base, people_base, chat_base, admin_base) = (
        addr(&l.agent),
        addr(&l.executor),
        addr(&l.people),
        addr(&l.chat),
        addr(&l.admin),
    );
    let cards = people_base.clone();
    let w = world(REG, move |s| {
        s.cards_base = cards;
        s.hold = Duration::from_millis(100);
    })
    .await;
    // a1 may send scripts (ADR 0044 d3): the executor port is its.
    w.dir.change(|a, _| {
        for x in a.agents.iter_mut().filter(|x| x.id == A1) {
            x.scripts = true;
        }
    });
    w.kernel
        .act(
            &w.operator("ana").await,
            "probe",
            "add",
            json!({"text": "milk"}),
        )
        .await
        .unwrap();
    let st = fake::St::default();
    {
        let mut s = st.lock().unwrap();
        s.keys.insert("ck-ana".into(), "ana".into());
        s.new_chat("ana", "ana-chat");
    }
    let webui_base = fake::serve(st.clone()).await;
    let keys = Arc::new(Keys::fixed(&[(A1, "rk-a1")], &[("ana", "ck-ana")]));
    let (rt, seen) = fake_runtime(agent_base.clone()).await;
    let runtimes = Arc::new(Runtimes::new(&format!("{rt}/{{agent}}"), keys.clone()));
    let k = w.kernel.clone();
    let g = Gateway {
        kernel: k.clone(),
        surface: Arc::new(Surface::new(
            k.clone(),
            Arc::new(Forwarder {
                call: format!("{exec_base}/call"),
            }),
            AgentSettings {
                status_base: people_base.clone(),
                ..AgentSettings::default()
            },
        )),
        relay: Arc::new(Relay::new(k.clone(), runtimes.clone(), SECRET.into())),
        scheduler: Arc::new(Scheduler::new(
            k.clone(),
            runtimes,
            Arc::new(Webui::new(&webui_base, keys)),
        )),
        handed: None,
        notifier: None,
        origins: vec!["http://chat.test".into()],
        theme: None,
        mcp_hosts: vec![],
    };
    let served = serve(
        g,
        l,
        Periods {
            scheduler: Duration::from_millis(100),
            ..Periods::default()
        },
    )
    .await;
    let c = http();

    // A message in: the owner's chat, through the chat port.
    let sse = c
        .post(format!("{chat_base}/agent/{A1}/v1/chat/completions"))
        .bearer_auth("runtime-key")
        .header(USER_HEADER, jwt("webui-ana"))
        .header("x-openwebui-chat-id", "ana-chat")
        .json(&json!({"model": A1, "stream": true, "messages": [{"role": "user", "content": "tidy up"}]}))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    // The direct call and the script's (through the executor port) ran
    // in the chat's run; the agent was told in the core's words.
    let told = seen.lock().unwrap().tool_text[0].clone();
    assert!(
        told.contains("\"asked\":true") && told.contains("Shown to the person"),
        "{told}"
    );
    assert!(!told.contains("/c/"), "no card address for the agent");
    // The reply carries both cards, the ask's last, and the reply's text.
    let lists: Vec<Vec<String>> = sse
        .split("\n\n")
        .filter_map(|e| e.trim().strip_prefix("data: "))
        .filter_map(|d| serde_json::from_str::<Value>(d).ok())
        .filter(|v| v["event"]["type"] == "embeds")
        .map(|v| {
            v["event"]["data"]["embeds"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e.as_str().unwrap().to_string())
                .collect()
        })
        .collect();
    let all = lists.last().expect("cards on the reply").clone();
    assert!(all.iter().any(|c| c.contains("/c/probe/items/")), "{all:?}");
    let ask_card = all
        .iter()
        .find(|c| c.contains("/c/core/ask/"))
        .expect("the ask's card")
        .clone();
    // The reply's text, joined: the relay may hold a word back to the
    // next event while it checks for links (specs/090 FR-007).
    let text: String = sse
        .split("\n\n")
        .filter_map(|e| e.trim().strip_prefix("data: "))
        .filter_map(|d| serde_json::from_str::<Value>(d).ok())
        .filter_map(|v| {
            v["choices"][0]["delta"]["content"]
                .as_str()
                .map(String::from)
        })
        .collect();
    assert!(text.contains("I asked you."), "{text}");
    assert!(
        st.lock().unwrap().thread("ana-chat").len() == 1,
        "nothing posted yet"
    );

    // The ask answered on its card, on the people's port.
    let (path, secret) = ask_card.split_once('#').unwrap();
    let state = c
        .post(format!("{path}/state"))
        .json(&json!({"secret": secret}))
        .send()
        .await
        .unwrap();
    assert_eq!(state.status(), 200);
    let r: Value = c
        .post(format!("{path}/act"))
        .json(&json!({"secret": secret, "action": "yes"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    // The press decides nothing: the card gets the words to send in the
    // chat, where only the owner's signed-in session answers (F6).
    assert_eq!(r["message"], crate::core::cards::routes::CONFIRM_IN_CHAT);
    let words = r["chat"].as_str().unwrap().to_string();
    let milk = || async {
        w.db.admin_rows("SELECT 1 FROM probe_items WHERE text = 'milk'")
            .await
            .len()
    };
    assert_eq!(milk().await, 1);
    let send = |as_who: &'static str| {
        c.post(format!("{chat_base}/agent/{A1}/v1/chat/completions"))
            .bearer_auth("runtime-key")
            .header(USER_HEADER, jwt(as_who))
            .header("x-openwebui-chat-id", "ana-chat")
            .json(&json!({"model": A1, "stream": true, "messages": [
                {"role": "user", "content": "tidy up"},
                {"role": "assistant", "content": "I asked you."},
                {"role": "user", "content": words},
            ]}))
            .send()
    };
    let said = send("webui-ana").await.unwrap().text().await.unwrap();
    assert!(said.contains("Approved, and done."), "{said}");
    assert_eq!(milk().await, 0);
    assert!(
        !format!("{:?}", seen.lock().unwrap().asked).contains("[sesh answer "),
        "an answer never reaches the agent"
    );

    // The follow-up run: started by the scheduler, with the runtime's own
    // key and the notice, and its reply posted into that chat.
    let mut posted = false;
    for _ in 0..100 {
        if st.lock().unwrap().thread("ana-chat").len() == 2 {
            posted = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(posted, "the follow-up run's result was posted");
    let last = st.lock().unwrap().last("ana-chat");
    assert!(
        last["content"]
            .as_str()
            .unwrap()
            .ends_with("Done after the yes."),
        "{last}"
    );
    let (auth, messages) = seen.lock().unwrap().asked.last().cloned().unwrap();
    assert_eq!(auth, "Bearer rk-a1");
    assert!(
        messages
            .to_string()
            .contains("Your owner approved probe.remove, and it was done."),
        "{messages}"
    );
    // The person is notified once the result is posted and its row marked:
    // after the post lands, so it is waited for as the post was.
    let notified = || {
        w.channel.sent().iter().any(|n| matches!(n, crate::core::effects::Notification::Posted { chat, .. } if chat == "ana-chat"))
    };
    for _ in 0..100 {
        if notified() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(notified(), "the person was notified of the post");

    // Each port with its own routes only.
    let status =
        |r: reqwest::RequestBuilder| async move { r.send().await.unwrap().status().as_u16() };
    assert_eq!(
        status(
            c.get(format!("{people_base}/admin/commands"))
                .bearer_auth(ADMIN)
        )
        .await,
        404
    );
    assert_eq!(
        status(c.get(format!("{people_base}/health")).bearer_auth("tok-a1")).await,
        403
    );
    assert_eq!(status(c.get(format!("{people_base}/health"))).await, 200);
    assert_eq!(
        status(
            c.get(format!("{admin_base}/admin/commands"))
                .bearer_auth(ADMIN)
        )
        .await,
        200
    );
    assert_eq!(
        status(
            c.get(format!("{admin_base}/admin/commands"))
                .bearer_auth("tok-a1")
        )
        .await,
        403
    );
    assert_eq!(
        status(
            c.post(format!("{exec_base}/call"))
                .bearer_auth("tok-a1")
                .json(&json!({}))
        )
        .await,
        403
    );
    assert_eq!(status(c.get(format!("{agent_base}/health"))).await, 200);
    assert_eq!(
        status(
            c.get(format!("{agent_base}/admin/commands"))
                .bearer_auth(ADMIN)
        )
        .await,
        401
    );
    let report: Value = c
        .get(format!("{admin_base}/admin/supervisor"))
        .bearer_auth(ADMIN)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let jobs: Vec<&str> = report["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| j["name"].as_str().unwrap())
        .collect();
    for job in ["scheduler", "deferred", "asks", "logins"] {
        assert!(jobs.contains(&job), "{jobs:?}");
    }
    served.stop();
}

#[test]
fn ports_bind_loopback_the_default_route_and_each_networks_exact_address() {
    // L-ISO-019, L-EGR-008 (the gateway's half)
    let route = Some(IpAddr::from([172, 20, 0, 5]));
    let nets = vec![("gw-agent-a1".to_string(), vec![IpAddr::from([10, 1, 0, 2])])];
    let exec = vec![("gw-exec-a1".to_string(), vec![IpAddr::from([10, 2, 0, 2])])];
    let p = plan(&Where {
        route_ip: route,
        agent_nets: &nets,
        executor_nets: &exec,
        ..Where::default()
    })
    .unwrap();
    let s = |a: &str| a.parse::<SocketAddr>().unwrap();
    assert_eq!(
        p.agent,
        vec![
            s("127.0.0.1:7000"),
            s("172.20.0.5:7000"),
            s("10.1.0.2:7000")
        ]
    );
    assert_eq!(p.executor, vec![s("10.2.0.2:7001")]);
    assert_eq!(p.people, vec![s("127.0.0.1:7002"), s("172.20.0.5:7002")]);
    assert_eq!(p.admin, vec![s("127.0.0.1:7005"), s("172.20.0.5:7005")]);
    assert!(p.chat.is_empty());
    for a in [&p.agent, &p.executor, &p.people, &p.admin]
        .into_iter()
        .flatten()
    {
        assert!(!a.ip().is_unspecified(), "never a wildcard");
    }
    // A configured address wins; a malformed one is an error.
    let p = plan(&Where {
        people: Some("100.64.0.1:7002"),
        route_ip: route,
        ..Where::default()
    })
    .unwrap();
    assert_eq!(p.people, vec![s("100.64.0.1:7002")]);
    assert!(
        plan(&Where {
            admin: Some("nope"),
            ..Where::default()
        })
        .is_err()
    );
    // An alias with no usable address stops the gateway, naming it.
    for bad in [
        vec![],
        vec![IpAddr::from([0, 0, 0, 0])],
        vec![IpAddr::from([127, 0, 0, 1])],
    ] {
        let nets = vec![("gw-agent-b1".to_string(), bad)];
        let e = plan(&Where {
            agent_nets: &nets,
            ..Where::default()
        })
        .unwrap_err();
        assert!(e.contains("gw-agent-b1"), "{e}");
    }
}

#[test]
fn the_egress_port_binds_on_each_agents_container_network_only() {
    // L-ISO-040 (the gateway's half): the egress port is on each agent's
    // container network alone, one listener an agent, never loopback, the
    // default route or a wildcard; none without a session container.
    let route = Some(IpAddr::from([172, 20, 0, 5]));
    let egress = vec![
        (A1.to_string(), vec![IpAddr::from([10, 3, 0, 2])]),
        (B1.to_string(), vec![IpAddr::from([10, 3, 1, 2])]),
    ];
    let p = plan(&Where {
        route_ip: route,
        egress_nets: &egress,
        ..Where::default()
    })
    .unwrap();
    let s = |a: &str| a.parse::<SocketAddr>().unwrap();
    assert_eq!(
        p.egress,
        vec![
            (A1.to_string(), s("10.3.0.2:7004")),
            (B1.to_string(), s("10.3.1.2:7004"))
        ]
    );
    let none = plan(&Where {
        route_ip: route,
        ..Where::default()
    })
    .unwrap();
    assert!(none.egress.is_empty());
    let bad = vec![(A1.to_string(), vec![IpAddr::from([0, 0, 0, 0])])];
    assert!(
        plan(&Where {
            egress_nets: &bad,
            ..Where::default()
        })
        .is_err()
    );
}
