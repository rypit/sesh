//! The core tier for the agent's surface (T008): the tools listed, the
//! executor's `/call` and its capability, `execute`'s reply, the status
//! page and the agent port's token check. Each test names the ledger
//! lines it checks.

use super::mcp::{Courtesy, Plain};
use super::*;
use crate::core::cx::{AgentId, Owner, RunId};
use crate::core::declare::Background;
use crate::core::declare::InStep;
use crate::core::declare::Keeps;
use crate::core::declare::Offers;
use crate::core::seams::executor::{Ran, Script};
use crate::core::testing::probe::{PROBE, PROBE_WORK};
use crate::core::testing::world::{A1, A2};
use crate::core::testing::world::{World, world};
use futures_util::future::BoxFuture;
use std::net::IpAddr;
use std::sync::{Mutex, OnceLock, Weak};

static REG: &[&Feature] = &[&PROBE, &PROBE_WORK];

/// An executor that runs a script given as a JSON list of calls, each
/// sent back through `/call` with the execution's capability from
/// 127.0.0.1, after `delay`.
struct Loopback {
    surface: OnceLock<Weak<Surface>>,
    delay: Duration,
}

impl Executor for Loopback {
    fn run<'a>(&'a self, _agent: &'a str, s: &'a Script<'a>) -> BoxFuture<'a, Ran> {
        Box::pin(async move {
            tokio::time::sleep(self.delay).await;
            let Some(surface) = self.surface.get().and_then(Weak::upgrade) else {
                return Ran::Timeout;
            };
            let calls: Vec<Value> = serde_json::from_str(s.code).unwrap_or_default();
            let mut out = vec![];
            for c in calls {
                let r = surface
                    .call(
                        Some(IpAddr::from([127, 0, 0, 1])),
                        Some(s.capability),
                        false,
                        &c,
                    )
                    .await;
                out.push(json!({"status": r.status, "body": r.body}));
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

fn surface(w: &World, delay: Duration) -> Arc<Surface> {
    let ex = Arc::new(Loopback {
        surface: OnceLock::new(),
        delay,
    });
    let s = Arc::new(Surface::new(
        w.kernel.clone(),
        ex.clone(),
        Settings {
            status_base: "http://people.test".into(),
            ..Settings::default()
        },
    ));
    let _ = ex.surface.set(Arc::downgrade(&s));
    s
}

/// Grants `agent` scripts, as the operator would.
fn grant(w: &World, agent: &str) {
    let agent = agent.to_string();
    w.dir.change(move |a, _| {
        for x in a.agents.iter_mut().filter(|x| x.id == agent) {
            x.scripts = true;
        }
    });
}

fn call(feature: &str, action: &str, args: Value) -> Value {
    json!({"feature": feature, "action": action, "args": args})
}

/// A reply's JSON, after its header line; the gateway's lines, if any,
/// stand before the header (specs/093 FR-003).
fn body(out: &str) -> Value {
    let at = out.find(UNTRUSTED_HEADER).expect("a header line");
    let rest = out[at..].split_once('\n').expect("JSON after the header").1;
    serde_json::from_str(rest).expect("JSON after the header")
}

/// The gateway's lines of a reply: what stands before the header, or
/// before a refusal's last line.
fn gate(out: &str) -> Vec<&str> {
    match out.find(UNTRUSTED_HEADER) {
        Some(at) => out[..at].lines().collect(),
        None => {
            let mut l: Vec<&str> = out.lines().collect();
            l.pop();
            l
        }
    }
}

#[tokio::test]
async fn only_granted_tools_offered_in_this_kind_of_run_are_listed() {
    // L-ISO-010 (search and describe), L-OTH-009, L-ISO-021 (the list is
    // the registry's)
    let w = world(REG, |_| {}).await;
    let mut a1 = w.dir_agent("a1");
    a1.features.push("ghost".into());
    let chat = offered(REG, &a1, true);
    assert_eq!(chat.len(), 1, "an unknown name is offered to nobody");
    assert!(chat[0].actions.contains_key("pin"));
    assert!(chat[0].actions["remove"].asks);
    let background = offered(REG, &a1, false);
    assert!(
        !background[0].actions.contains_key("pin"),
        "a chat-only change"
    );
    assert!(background[0].actions.contains_key("list"), "a read always");
    assert!(offered(REG, &w.dir_agent("a2"), true).is_empty());
    // As tools: `<feature>_<action>`, the action's words and input, and
    // nothing else unless the agent is granted scripts (specs/038 FR-001
    // to FR-003).
    let listed = tools(&chat);
    assert!(listed.iter().all(|t| t.name.starts_with("probe_")));
    let add = listed.iter().find(|t| t.name == "probe_add").unwrap();
    assert_eq!(add.input["properties"]["text"]["type"], "string");
    assert!(!add.description.contains("May ask"));
    let remove = listed.iter().find(|t| t.name == "probe_remove").unwrap();
    assert!(remove.description.ends_with(" May ask the person."));
    assert!(
        listed.iter().all(|t| t.input.is_object()),
        "every tool has an input schema"
    );
    assert_eq!(resolve(REG, "probe_login_at"), Some(("probe", "login_at")));
    assert_eq!(resolve(REG, "probe_nothing_such"), None);
    assert_eq!(resolve(REG, "execute"), None);
    assert_eq!(resolve(REG, "_x"), None);
    let s = surface(&w, Duration::ZERO);
    let names = |a: &sesh_core::Agent| -> Vec<String> {
        s.listed(a, None)
            .iter()
            .map(|t| t.name.to_string())
            .collect()
    };
    assert!(!names(&a1).iter().any(|n| n == EXECUTE));
    assert!(!names(&a1).iter().any(|n| n == "search" || n == "describe"));
    a1.scripts = true;
    assert_eq!(names(&a1).last().map(String::as_str), Some(EXECUTE));
    assert_eq!(names(&a1).len(), listed.len() + 1);
    assert!(cap_text("é".repeat(100), 51).contains("truncated"));
}

#[tokio::test]
async fn a_call_needs_its_executions_capability_from_its_agents_executor() {
    // L-ISO-009 (the capability's refusals), L-ISO-011, L-ISO-012,
    // L-ISO-013, L-AUD-009 (each refusal audited), L-SEC-006 (no
    // capability in the audit log)
    let w = world(REG, |_| {}).await;
    grant(&w, A1);
    let s = Arc::new(Surface::new(
        w.kernel.clone(),
        Arc::new(Loopback {
            surface: OnceLock::new(),
            delay: Duration::ZERO,
        }),
        Settings {
            max_calls: 3,
            ..Settings::default()
        },
    ));
    let a1 = AgentId(A1.into());
    let cap = s.caps.issue(
        &a1,
        "exec_t",
        RunId(1),
        Duration::from_secs(30),
        s.settings.max_calls,
    );
    let home = Some(IpAddr::from([127, 0, 0, 1]));
    let list = call("probe", "list", json!({}));
    assert_eq!(s.call(home, None, false, &list).await.status, 403);
    assert_eq!(s.call(home, Some("forged"), false, &list).await.status, 403);
    assert_eq!(
        s.call(home, Some(&cap), true, &list).await.status,
        403,
        "no agent token here"
    );
    let far = s
        .call(Some(IpAddr::from([10, 9, 9, 9])), Some(&cap), false, &list)
        .await;
    assert_eq!(far.status, 403);
    assert_eq!(s.call(None, Some(&cap), false, &list).await.status, 403);
    let ok = s.call(home, Some(&cap), false, &list).await;
    assert_eq!(ok.status, 200, "{:?}", ok.body);
    assert_eq!(ok.body["ok"], true);
    // A call is its run's: an entry in run 1's record.
    assert!(
        w.kernel
            .record(&Owner("ana".into()), RunId(1))
            .await
            .unwrap()
            .iter()
            .any(|e| e.action == "list")
    );
    // The capability's calls are counted, the two refused from elsewhere
    // too: three in all.
    assert_eq!(s.call(home, Some(&cap), false, &list).await.status, 429);
    s.caps.revoke(&cap);
    assert_eq!(s.call(home, Some(&cap), false, &list).await.status, 403);
    // An unknown action is 404, a bad argument 400, both audited.
    let cap = s.caps.issue(
        &a1,
        "exec_u",
        RunId(1),
        Duration::from_secs(30),
        s.settings.max_calls,
    );
    assert_eq!(
        s.call(home, Some(&cap), false, &call("probe", "nope", json!({})))
            .await
            .status,
        404
    );
    assert_eq!(
        s.call(
            home,
            Some(&cap),
            false,
            &call("probe", "add", json!({"txt": 1}))
        )
        .await
        .status,
        400
    );
    let rows = w.db.audit_rows().await;
    for reason in [
        "missing capability",
        "invalid capability",
        "an agent's token on the executor port",
        "call from outside the agent's executor",
        "too many calls in one execution",
        "no such action",
    ] {
        assert!(
            rows.iter()
                .any(|r| r["reason"] == reason && r["outcome"] == "refused"),
            "{reason}: {rows:#?}"
        );
    }
    let all = json!(rows).to_string();
    assert!(!all.contains("10.9.9.9"), "no address in the audit log");
    assert!(!all.contains(&cap), "no capability in the audit log");
}

#[tokio::test]
async fn a_flood_of_refused_calls_is_audited_once_a_window() {
    // L-AUD-009, L-AUD-032: the executor port collapses its refusals as
    // the agent port does, so an untrusted executor can't flood the log.
    let w = world(REG, |_| {}).await;
    let s = surface(&w, Duration::ZERO);
    let home = Some(IpAddr::from([127, 0, 0, 1]));
    let list = call("probe", "list", json!({}));
    for _ in 0..200 {
        assert_eq!(s.call(home, Some("forged"), false, &list).await.status, 403);
        assert_eq!(s.call(home, None, true, &list).await.status, 403);
    }
    let rows = w.db.audit_rows().await;
    let count = |reason: &str| rows.iter().filter(|r| r["reason"] == reason).count();
    assert_eq!(count("invalid capability"), 1, "{rows:#?}");
    assert_eq!(
        count("an agent's token on the executor port"),
        1,
        "{rows:#?}"
    );
}

#[derive(Default)]
struct Pointed(Mutex<Vec<String>>, Mutex<Vec<String>>);

impl Courtesy for Pointed {
    fn waiting(&self, ask: &str, _call: &str) {
        self.0.lock().unwrap().push(ask.to_string());
    }
    fn settled(&self, ask: &str) {
        self.1.lock().unwrap().push(ask.to_string());
    }
}

#[tokio::test]
async fn execute_runs_in_the_run_in_progress_and_says_what_the_core_did() {
    // L-UNT-021, L-UNT-045, L-SEC-043, L-APR-033 (an ask is no error),
    // L-APR-035 (pointed at the status page while it waits)
    let w = world(REG, |s| s.hold = Duration::from_millis(50)).await;
    grant(&w, A1);
    let s = surface(&w, Duration::ZERO);
    let a1 = AgentId(A1.into());
    let run = w.kernel.run_in_progress(&a1).await.unwrap();
    let script = json!([
        call("probe", "show", json!({"card": "items"})),
        call("probe", "remove", json!({"text": "milk"})),
    ])
    .to_string();
    let pointed = Pointed::default();
    let (err, out) = s
        .execute(
            &a1,
            newest(&s, &a1).await,
            &script,
            std::future::pending(),
            &pointed,
        )
        .await;
    let b = body(&out);
    assert!(!err, "{out}");
    assert_eq!(b["status"], "completed");
    assert_eq!(b["result"][0]["status"], 200);
    let asked = &b["result"][1]["body"]["result"];
    assert_eq!(asked["asked"], true);
    // The core's words, never a card's address or an ask's secret.
    assert!(
        b["told"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t.as_str().unwrap().contains("Shown to the person"))
    );
    let ask = w.channel.last();
    assert!(!out.contains("/c/"), "{out}");
    assert_eq!(*pointed.0.lock().unwrap(), vec![ask.clone()]);
    // The calls were the run's in progress: its record and deliveries.
    let record = w.kernel.record(&Owner("ana".into()), run.id).await.unwrap();
    assert!(
        record.iter().any(|e| e.action == "show") && record.iter().any(|e| e.outcome == "asked")
    );
    let kinds: Vec<_> = w
        .kernel
        .deliveries(&Owner("ana".into()), run.id)
        .await
        .iter()
        .map(|d| d.kind)
        .collect();
    assert!(kinds.contains(&crate::core::effects::DeliveryKind::Ask));
    // Its notice comes in the next reply, once, and the ask settled.
    w.kernel
        .answer(
            &ask,
            &w.channel.owner(&ask),
            crate::core::kernel::Answer::No,
        )
        .await
        .unwrap();
    let pointed = Pointed::default();
    let (_, out) = s
        .execute(
            &a1,
            newest(&s, &a1).await,
            "[]",
            std::future::pending(),
            &pointed,
        )
        .await;
    let b = body(&out);
    assert!(
        b["notices"][0]
            .as_str()
            .unwrap()
            .contains("declined probe.remove"),
        "{out}"
    );
    assert!(pointed.1.lock().unwrap().contains(&ask));
    let (_, out) = s
        .execute(
            &a1,
            newest(&s, &a1).await,
            "[]",
            std::future::pending(),
            &Plain,
        )
        .await;
    assert!(body(&out).get("notices").is_none());
}

#[tokio::test]
async fn an_ask_past_its_time_is_settled_to_the_chats_courtesy_notice() {
    // specs/112 FR-002 (ADR 0107 d1): the courtesy notice asks the ask
    // module whether the ask still waits, so a late ask no sweep has
    // marked is settled to it (it read the stored word before, and kept
    // saying "waiting").
    let w = world(REG, |s| s.hold = Duration::from_millis(50)).await;
    grant(&w, A1);
    let s = surface(&w, Duration::ZERO);
    let a1 = AgentId(A1.into());
    let script = json!([call("probe", "remove", json!({"text": "milk"}))]).to_string();
    let pointed = Pointed::default();
    s.execute(
        &a1,
        newest(&s, &a1).await,
        &script,
        std::future::pending(),
        &pointed,
    )
    .await;
    let ask = w.channel.last();
    assert_eq!(*pointed.0.lock().unwrap(), vec![ask.clone()]);
    assert!(pointed.1.lock().unwrap().is_empty(), "it still waits");
    w.clock.set(crate::core::testing::world::START + 901);
    let rows =
        w.db.admin_rows(&format!("SELECT state FROM asks WHERE id = '{ask}'"))
            .await;
    assert_eq!(rows[0].get::<_, String>("state"), "pending", "no sweep ran");
    let pointed = Pointed::default();
    s.execute(
        &a1,
        newest(&s, &a1).await,
        "[]",
        std::future::pending(),
        &pointed,
    )
    .await;
    assert_eq!(*pointed.1.lock().unwrap(), vec![ask]);
}

#[tokio::test]
async fn without_a_run_in_progress_nothing_runs() {
    // L-RUN-025 (an agent acts only in a run of its own in progress)
    let w = world(REG, |_| {}).await;
    grant(&w, A2);
    let s = surface(&w, Duration::ZERO);
    w.db.admin(
        "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 1 WHERE agent = '00000000-0000-4000-8000-0000000000a2'",
    )
    .await;
    let script = json!([call("probe", "list", json!({}))]).to_string();
    let (err, out) = s
        .execute(
            &AgentId(A2.into()),
            newest(&s, &AgentId(A2.into())).await,
            &script,
            std::future::pending(),
            &Plain,
        )
        .await;
    assert!(err);
    assert!(out.contains("no run in progress"));
}

#[tokio::test]
async fn a_cancelled_request_stops_waiting_at_once() {
    // L-APR-032 (cancelling the wait)
    let w = world(REG, |_| {}).await;
    grant(&w, A1);
    let s = surface(&w, Duration::from_secs(30));
    let started = std::time::Instant::now();
    let (err, out) = s
        .execute(
            &AgentId(A1.into()),
            newest(&s, &AgentId(A1.into())).await,
            "[]",
            tokio::time::sleep(Duration::from_millis(50)),
            &Plain,
        )
        .await;
    assert!(err && out.contains("cancelled"));
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[tokio::test]
async fn a_tool_call_is_one_kernel_call_in_the_run_in_progress() {
    // specs/038 US1 (contracts/tools.md): the reply, `told`, an ask that
    // holds and is pointed at, notices, the refusals and their audit.
    let w = world(REG, |s| s.hold = Duration::from_millis(50)).await;
    let s = surface(&w, Duration::ZERO);
    let a1 = AgentId(A1.into());
    let run = w.kernel.run_in_progress(&a1).await.unwrap();
    let never = std::future::pending::<()>;
    let (err, out) = s
        .direct(
            &a1,
            newest(&s, &a1).await,
            "probe_add",
            json!({"text": "milk"}),
            never(),
            &Plain,
        )
        .await;
    assert!(!err, "{out}");
    let (err, out) = s
        .direct(
            &a1,
            newest(&s, &a1).await,
            "probe_list",
            json!({}),
            never(),
            &Plain,
        )
        .await;
    assert!(!err, "{out}");
    let b = body(&out);
    assert!(b["result"].to_string().contains("milk"), "{out}");
    assert!(b.get("status").is_none(), "no script's envelope");
    // A read with effects: the core's words, never a card's address.
    let (_, out) = s
        .direct(
            &a1,
            newest(&s, &a1).await,
            "probe_show",
            json!({"card": "items"}),
            never(),
            &Plain,
        )
        .await;
    assert!(
        body(&out)["told"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t.as_str().unwrap().contains("Shown to the person")),
        "{out}"
    );
    assert!(!out.contains("/c/"), "{out}");
    // A gated change holds, is pointed at, and is no error.
    let pointed = Pointed::default();
    let (err, out) = s
        .direct(
            &a1,
            newest(&s, &a1).await,
            "probe_remove",
            json!({"text": "milk"}),
            never(),
            &pointed,
        )
        .await;
    assert!(!err, "{out}");
    assert_eq!(body(&out)["result"]["asked"], true);
    let ask = w.channel.last();
    let by = w.channel.owner(&ask);
    assert_eq!(*pointed.0.lock().unwrap(), vec![ask.clone()]);
    w.kernel
        .answer(&ask, &by, crate::core::kernel::Answer::No)
        .await
        .unwrap();
    let pointed = Pointed::default();
    let (_, out) = s
        .direct(
            &a1,
            newest(&s, &a1).await,
            "probe_list",
            json!({}),
            never(),
            &pointed,
        )
        .await;
    assert!(
        body(&out)["notices"][0]
            .as_str()
            .unwrap()
            .contains("declined probe.remove"),
        "{out}"
    );
    assert!(pointed.1.lock().unwrap().contains(&ask));
    // The calls were the run's.
    let record = w.kernel.record(&Owner("ana".into()), run.id).await.unwrap();
    assert!(record.iter().any(|e| e.action == "add"));
    // Refusals are tool errors in the kernel's words, each audited.
    for (name, args, says) in [
        ("probe_nope", json!({}), "no such action"),
        ("probe_add", json!({"txt": 1}), ""),
        ("ghost_list", json!({}), ""),
        ("nounderscore", json!({}), ""),
    ] {
        let (err, out) = s
            .direct(&a1, newest(&s, &a1).await, name, args, never(), &Plain)
            .await;
        assert!(err && out.contains(says), "{name}: {out}");
        assert!(!out.starts_with(UNTRUSTED_HEADER));
    }
    let refused =
        w.db.audit_rows()
            .await
            .iter()
            .filter(|r| r["outcome"] == "refused" && r["agent"] == A1)
            .count();
    assert!(refused >= 4, "each refusal audited: {refused}");
    // Another agent's features are not this one's.
    let (err, _) = s
        .direct(
            &AgentId(A2.into()),
            newest(&s, &AgentId(A2.into())).await,
            "probe_list",
            json!({}),
            never(),
            &Plain,
        )
        .await;
    assert!(err, "a2 is not granted probe");
    // A reply past the limit is cut and says so.
    let small = Arc::new(Surface::new(
        w.kernel.clone(),
        s.executor.clone(),
        Settings {
            max_result_bytes: 150,
            ..Settings::default()
        },
    ));
    let (_, out) = small
        .direct(
            &a1,
            newest(&small, &a1).await,
            "probe_list",
            json!({}),
            never(),
            &Plain,
        )
        .await;
    assert!(out.contains("truncated"), "{out}");
}

#[tokio::test]
async fn a_change_for_a_chat_only_is_refused_in_a_background_run() {
    // specs/038 US1 scenario 2, FR-004: whatever was listed earlier.
    let w = world(REG, |_| {}).await;
    let s = surface(&w, Duration::ZERO);
    w.db.admin(
        "UPDATE runs SET started_by = 'source', feature = 'probe' WHERE agent = '00000000-0000-4000-8000-0000000000a1'",
    )
    .await;
    let a1 = AgentId(A1.into());
    let run = w.kernel.run_in_progress(&a1).await.unwrap();
    assert!(!run.is_chat());
    let record = w.dir_agent("a1");
    assert!(
        !s.listed(&record, Some(&run))
            .iter()
            .any(|t| t.name == "probe_pin")
    );
    let (err, out) = s
        .direct(
            &a1,
            newest(&s, &a1).await,
            "probe_pin",
            json!({"text": "milk"}),
            std::future::pending(),
            &Plain,
        )
        .await;
    assert!(err && out.contains("only in a chat"), "{out}");
    assert!(
        w.db.audit_rows()
            .await
            .iter()
            .any(|r| r["reason"] == "only in a chat's run")
    );
}

#[tokio::test]
async fn a_tool_call_without_a_run_or_when_cancelled_does_not_wait() {
    // specs/038 US1 scenario 5, FR-006
    let w = world(REG, |s| s.hold = Duration::from_secs(30)).await;
    let s = surface(&w, Duration::ZERO);
    let started = std::time::Instant::now();
    let (err, out) = s
        .direct(
            &AgentId(A1.into()),
            newest(&s, &AgentId(A1.into())).await,
            "probe_remove",
            json!({"text": "milk"}),
            tokio::time::sleep(Duration::from_millis(100)),
            &Plain,
        )
        .await;
    assert!(err && out.contains("cancelled"), "{out}");
    assert!(started.elapsed() < Duration::from_secs(5));
    w.db.admin(
        "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 1 WHERE agent = '00000000-0000-4000-8000-0000000000a2'",
    )
    .await;
    let (err, out) = s
        .direct(
            &AgentId(A2.into()),
            newest(&s, &AgentId(A2.into())).await,
            "probe_list",
            json!({}),
            std::future::pending(),
            &Plain,
        )
        .await;
    assert!(err && out.contains("no run in progress"), "{out}");
}

#[tokio::test]
async fn scripts_are_a_grant() {
    // specs/038 US2, US3 (ADR 0044 d3, d4): no `execute` and no `/call`
    // without it, each refusal audited; with it, a script calls the same
    // tools.
    let w = world(REG, |_| {}).await;
    let s = surface(&w, Duration::ZERO);
    let a1 = AgentId(A1.into());
    let script = json!([call("probe", "list", json!({}))]).to_string();
    let (err, out) = s
        .execute(
            &a1,
            newest(&s, &a1).await,
            &script,
            std::future::pending(),
            &Plain,
        )
        .await;
    assert!(err && out == super::mcp::NO_SCRIPTS, "{out}");
    // A capability made before the grant was taken away opens nothing.
    let cap = s.caps.issue(
        &a1,
        "exec_g",
        RunId(1),
        Duration::from_secs(30),
        s.settings.max_calls,
    );
    let home = Some(IpAddr::from([127, 0, 0, 1]));
    let r = s
        .call(home, Some(&cap), false, &call("probe", "list", json!({})))
        .await;
    assert_eq!(r.status, 403, "{:?}", r.body);
    let rows = w.db.audit_rows().await;
    for reason in [
        "a script from an agent without scripts",
        "a script's call for an agent without scripts",
    ] {
        assert!(
            rows.iter()
                .any(|r| r["reason"] == reason && r["outcome"] == "refused"),
            "{reason}: {rows:#?}"
        );
    }
    grant(&w, A1);
    let two = json!([
        call("probe", "add", json!({"text": "tea"})),
        call("probe", "list", json!({})),
    ])
    .to_string();
    let (err, out) = s
        .execute(
            &a1,
            newest(&s, &a1).await,
            &two,
            std::future::pending(),
            &Plain,
        )
        .await;
    assert!(!err, "{out}");
    let b = body(&out);
    assert_eq!(b["result"][0]["status"], 200);
    assert!(b["result"][1]["body"]["result"].to_string().contains("tea"));
}

/// An agent granted every registered feature.
fn granted_everything() -> sesh_core::Agent {
    sesh_core::Agent {
        id: "all".into(),
        name: "sesh".into(),
        token_sha256: String::new(),
        features: crate::features::REGISTRY
            .iter()
            .map(|f| f.id.to_string())
            .collect(),
        owner: "ana".into(),
        runtime: None,
        scripts: false,
        persona: None,
    }
}

/// Every keyword of `schema`, at every depth, with where it is: an
/// argument's name is not one.
fn keywords(schema: &Value, at: &str, out: &mut Vec<(String, String)>) {
    let Some(o) = schema.as_object() else { return };
    for (k, v) in o {
        out.push((at.to_string(), k.clone()));
        match k.as_str() {
            "properties" => {
                for (name, p) in v.as_object().into_iter().flatten() {
                    keywords(p, &format!("{at}.{name}"), out);
                }
            }
            "items" => keywords(v, &format!("{at}[]"), out),
            _ => {}
        }
    }
}

#[test]
fn a_tool_is_listed_with_its_actions_schema_less_text_and_list_bounds() {
    // specs/047 FR-001, FR-005, FR-013; ADR 0048 d1, d3, d4, d8
    let registry = crate::features::REGISTRY;
    let features = offered(registry, &granted_everything(), true);
    let listed = tools(&features);
    let mut bounds = 0;
    for t in &listed {
        let (f, a) = resolve(registry, &t.name).expect("a feature and an action");
        let action = registry
            .iter()
            .find(|x| x.id == f)
            .and_then(|x| x.offers.actions.iter().find(|x| x.id == a))
            .unwrap();
        let full = action.run.input().unwrap();
        let full = match &full {
            Value::Object(_) => full,
            _ => json!({"type": "object"}),
        };
        // The executor's stubs are made from the full schema.
        let stub = &features.iter().find(|c| c.id == f).unwrap().actions[a].input;
        if stub.is_object() {
            assert_eq!(stub, &full, "{}'s stub", t.name);
        }
        let (mut was, mut is) = (vec![], vec![]);
        keywords(&full, "input", &mut was);
        keywords(&t.input, "input", &mut is);
        let unlisted = |k: &str| matches!(k, "minLength" | "maxLength" | "maxItems");
        bounds += was.iter().filter(|(_, k)| unlisted(k)).count();
        // Nothing listed is a text's or a list's bound,
        assert!(
            is.iter().all(|(_, k)| !unlisted(k)),
            "{} lists a text or list bound",
            t.name
        );
        // and nothing else is left out: the same keywords in the same
        // places, and the same schema once the full one's bounds go.
        was.retain(|(_, k)| !unlisted(k));
        assert_eq!(was, is, "{}", t.name);
        assert_eq!(crate::core::input::listed(&full), t.input, "{}", t.name);
    }
    assert!(bounds > 300, "the registry's types are bounded: {bounds}");
}

#[test]
fn that_a_tool_asks_the_person_is_said_once_by_the_core() {
    // specs/047 FR-006, FR-013; contracts/tool-words.md rule 6
    const ASKED_FIRST: &[&str] = &[
        "The person is asked first.",
        "Your owner is always asked first.",
        "Always asks your owner first.",
    ];
    let registry = crate::features::REGISTRY;
    let listed = tools(&offered(registry, &granted_everything(), true));
    let mut said = vec![];
    for t in &listed {
        let (f, a) = resolve(registry, &t.name).expect("a feature and an action");
        let action = registry
            .iter()
            .find(|x| x.id == f)
            .and_then(|x| x.offers.actions.iter().find(|x| x.id == a))
            .unwrap();
        let asks = matches!(&action.does, Does::Change(c) if !matches!(c.ask, crate::core::declare::Ask::Never));
        assert_eq!(
            asks,
            t.description.ends_with(" May ask the person."),
            "{}",
            t.name
        );
        if ASKED_FIRST.iter().any(|s| action.about.text().contains(s)) {
            said.push(t.name.clone());
        }
    }
    assert!(said.is_empty(), "these say it themselves too: {said:?}");
}

#[test]
fn the_whole_tool_list_fits_a_turn() {
    // specs/038 FR-007: every registered feature, in a chat's run.
    let registry = crate::features::REGISTRY;
    let agent = sesh_core::Agent {
        id: "all".into(),
        name: "sesh".into(),
        token_sha256: String::new(),
        features: registry.iter().map(|f| f.id.to_string()).collect(),
        owner: "ana".into(),
        runtime: None,
        scripts: false,
        persona: None,
    };
    let listed = tools(&offered(registry, &agent, true));
    let mut names = std::collections::BTreeSet::new();
    for t in &listed {
        assert!(names.insert(t.name.clone()), "{} twice", t.name);
        let (f, a) = resolve(registry, &t.name).expect("a feature and an action");
        assert_eq!(tool_name(f, a), t.name);
        assert!(
            t.name.len() <= 48
                && t.name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
            "{}",
            t.name
        );
    }
    let bytes: usize = listed
        .iter()
        .map(|t| {
            json!({"name": t.name, "description": t.description, "inputSchema": t.input})
                .to_string()
                .len()
        })
        .sum();
    eprintln!("{} tools, {bytes} bytes", listed.len());
    assert!(bytes <= MAX_TOOL_LIST_BYTES, "{bytes} bytes of tools");
}

#[tokio::test]
async fn the_status_page_says_who_waits_and_cannot_decide() {
    // L-APR-035 (the page an elicitation points at), L-APR-036; threat
    // model F32: it opens only with the token its elicitation carried,
    // and names no person.
    let w = world(REG, |_| {}).await;
    w.kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "remove",
            json!({"text": "milk"}),
        )
        .await
        .unwrap();
    let ask = w.channel.last();
    let path = w.kernel.status_path(&ask);
    assert!(path.starts_with(&format!("/status/{ask}/")), "{path}");
    let app = axum::Router::new()
        .route("/status/{id}/{token}", axum::routing::get(status::status))
        .with_state(w.kernel.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let r = http.get(format!("{base}{path}")).send().await.unwrap();
    assert_eq!(r.status(), 200);
    assert!(
        r.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("frame-ancestors 'none'")
    );
    let page = r.text().await.unwrap();
    assert!(
        page.contains("Robin is waiting for its owner&#39;s answer to probe.remove: still waiting"),
        "{page}"
    );
    for never in [
        "<script", "<form", "<button", "<input", "<a ", "milk", "ana",
    ] {
        assert!(!page.contains(never), "{never} in {page}");
    }
    let r = http.post(format!("{base}{path}")).send().await.unwrap();
    assert_eq!(r.status(), 405);
    let rows =
        w.db.admin_rows(&format!("SELECT state FROM asks WHERE id = '{ask}'"))
            .await;
    assert_eq!(rows[0].get::<_, String>("state"), "pending");
    // Past its time it reads as expired, marked or not (specs/112
    // FR-002).
    w.clock.set(crate::core::testing::world::START + 901);
    let page = http
        .get(format!("{base}{path}"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(page.contains("probe.remove: expired"), "{page}");
    let rows =
        w.db.admin_rows(&format!("SELECT state FROM asks WHERE id = '{ask}'"))
            .await;
    assert_eq!(rows[0].get::<_, String>("state"), "pending", "no sweep ran");
    w.clock.set(crate::core::testing::world::START);
    // Without its token, with another's, or for no such ask: one answer.
    let other = "0".repeat(64);
    for wrong in [
        format!("/status/{ask}/{other}"),
        format!("/status/{ask}/x"),
        format!("/status/nope/{other}"),
    ] {
        let r = http.get(format!("{base}{wrong}")).send().await.unwrap();
        assert_eq!(r.status(), 404, "{wrong}");
    }
}

#[tokio::test]
async fn the_agent_port_takes_a_known_token_and_limits_a_flood_of_bad_ones() {
    // L-ISO-014, L-ISO-016, L-AUD-032, L-AUD-033 (the port's half)
    let w = world(REG, |_| {}).await;
    let s = surface(&w, Duration::ZERO);
    let app = axum::Router::new()
        .route("/probe", axum::routing::get(|| async { "in" }))
        .layer(axum::middleware::from_fn_with_state(
            s.clone(),
            auth::require_agent,
        ));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/probe", l.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(
            l,
            app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
    });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let get = |t: &'static str| {
        let http = http.clone();
        let base = base.clone();
        async move {
            let mut r = http.get(&base);
            if !t.is_empty() {
                r = r.bearer_auth(t);
            }
            r.send().await.unwrap().status().as_u16()
        }
    };
    assert_eq!(get("").await, 401);
    // Twenty failures a window from one source, then 429.
    for _ in 0..19 {
        assert_eq!(get("bad").await, 401);
    }
    assert_eq!(get("bad").await, 429);
    assert_eq!(get("tok-a1").await, 200, "a valid token is always served");
    let rows = w.db.audit_rows().await;
    assert_eq!(
        rows.iter()
            .filter(|r| r["reason"] == "missing token")
            .count(),
        1
    );
    assert!(
        !json!(rows).to_string().contains("bad\""),
        "no token in the audit log"
    );
    // A removed agent's token is refused at its next request.
    w.dir.change(|a, _| a.agents.retain(|x| x.id != A1));
    assert_ne!(get("tok-a1").await, 200);
}

#[tokio::test]
async fn a_refusal_whose_audit_row_is_lost_still_refuses_and_the_loss_is_counted() {
    // specs/112 FR-018, FR-020 (ADR 0107 d5): a refusal's row is a record
    // of what already happened; losing it never lets the request in, and
    // is counted.
    let w = world(REG, |_| {}).await;
    let s = surface(&w, Duration::ZERO);
    let app = axum::Router::new()
        .route("/probe", axum::routing::get(|| async { "in" }))
        .layer(axum::middleware::from_fn_with_state(
            s.clone(),
            auth::require_agent,
        ));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/probe", l.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(
            l,
            app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
    });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    w.db.admin(&format!(
        "REVOKE INSERT ON audit FROM {}",
        crate::core::testing::ROLE
    ))
    .await;
    assert_eq!(w.kernel.audit.lost(), 0);
    let r = http.get(&base).bearer_auth("bad").send().await.unwrap();
    assert_eq!(r.status().as_u16(), 401);
    assert_eq!(w.kernel.audit.lost(), 1);
    // An answer in the chat with a lapsed code: still refused.
    let words = format!("yes [sesh answer {}]", "0".repeat(32));
    let e = w
        .kernel
        .answer_in_chat(&Owner("ana".into()), &words)
        .await
        .expect("it carries a code")
        .unwrap_err();
    assert_eq!(e.status, 410);
    assert_eq!(w.kernel.audit.lost(), 2);
}

// ---------------------------------------------------------------------------
// A feature's id may hold underscores (specs/039 FR-000a, FR-000b; ADR 0045 d4)

fn two_read<'a>(
    _: &'a mut crate::core::cx::Cx<'_>,
    _: crate::core::input::NoArgs,
) -> BoxFuture<'a, Result<crate::core::cx::Outcome, crate::core::cx::Refusal>> {
    Box::pin(async { Ok(crate::core::cx::Outcome::result(json!({"two": true}))) })
}

static TWO_WORDS: Feature = Feature {
    id: "two_words",
    about: &crate::core::declare::Words::new("A feature whose id is two words."),
    offers: Offers {
        actions: &[crate::core::declare::Action {
            id: "read_it",
            about: crate::core::declare::Words::new("Reads it."),
            does: crate::core::declare::Does::Read,
            surfaces: crate::core::declare::Surfaces {
                tool: Some(crate::core::declare::ToolIn::AnyRun),
                command: Some(crate::core::declare::Print::Json),
            },
            run: crate::typed!(two_read),
        }],
        ..Offers::NONE
    },
    keeps: Keeps {
        schema: crate::core::declare::Schema::NONE,
        searches: crate::core::declare::Searches::Own,
        ..Keeps::NONE
    },
    hooks: crate::core::declare::Hooks::NONE,
    test_only: true,
    ..Feature::NONE
};

static TWO: &[&Feature] = &[&PROBE, &TWO_WORDS];

#[test]
fn a_features_id_is_lowercase_words_joined_by_single_underscores() {
    for ok in ["memory", "google_calendar", "a1_b2_c3"] {
        assert!(feature_id(ok), "{ok}");
    }
    for bad in [
        "", "a__b", "_a", "a_", "A_b", "a-b", "a.b", "1a", "core", "execute", "a b",
    ] {
        assert!(!feature_id(bad), "{bad}");
    }
}

#[test]
fn a_tools_name_is_looked_up_never_split() {
    // The id holds an underscore and so does the action's: only a lookup
    // says where one ends.
    assert_eq!(
        resolve(TWO, "two_words_read_it"),
        Some(("two_words", "read_it"))
    );
    assert_eq!(resolve(TWO, "two_words"), None);
    assert_eq!(resolve(TWO, "two_read_it"), None);
    assert_eq!(resolve(TWO, "probe_login_at"), Some(("probe", "login_at")));
}

#[tokio::test]
async fn an_agent_calls_a_tool_of_a_feature_whose_id_has_an_underscore() {
    let w = world(TWO, |s| s.hold = Duration::ZERO).await;
    let s = surface(&w, Duration::ZERO);
    let a1 = AgentId(A1.into());
    let listed = tools(&offered(TWO, &w.dir_agent("a1"), true));
    assert!(listed.iter().any(|t| t.name == "two_words_read_it"));
    let (err, out) = s
        .direct(
            &a1,
            newest(&s, &a1).await,
            "two_words_read_it",
            json!({}),
            std::future::pending::<()>(),
            &Plain,
        )
        .await;
    assert!(!err, "{out}");
    assert_eq!(body(&out)["result"]["two"], true);
}

#[tokio::test]
async fn a_call_runs_only_in_the_run_it_names() {
    // specs/081 FR-005 (ADR 0078): a run's late call, after its run has
    // ended, is refused, never counted in the next run, a chat's
    // included; a call that names its run lands there.
    let w = world(REG, |s| s.hold = Duration::from_millis(50)).await;
    grant(&w, A1);
    let s = surface(&w, Duration::ZERO);
    let a1 = AgentId(A1.into());
    let ana = Owner("ana".into());
    let never = std::future::pending::<()>;
    let first = w.kernel.run_in_progress(&a1).await.unwrap().id;
    let (err, out) = s
        .direct(
            &a1,
            Some(first),
            "probe_add",
            json!({"text": "milk"}),
            never(),
            &Plain,
        )
        .await;
    assert!(!err, "{out}");
    // The first run ends (a background run timed out), a chat's begins.
    w.db.admin(&format!(
        "UPDATE runs SET state = 'ended', end_state = 'failed', ended_at = 1 WHERE id = {}",
        first.0
    ))
    .await;
    let chat = w.kernel.start_chat(&a1, Some("chat-1")).await.unwrap().run;
    assert_ne!(chat, first);
    // The first run's late calls: refused, and in no run.
    let (err, out) = s
        .direct(
            &a1,
            Some(first),
            "probe_add",
            json!({"text": "late"}),
            never(),
            &Plain,
        )
        .await;
    assert!(err && out.contains("that run has ended"), "{out}");
    let (err, out) = s
        .execute(&a1, Some(first), "[]", std::future::pending(), &Plain)
        .await;
    assert!(err && out.contains("that run has ended"), "{out}");
    let in_chat = w.kernel.record(&ana, chat).await.unwrap();
    assert!(in_chat.is_empty(), "{in_chat:?}");
    // Another agent's run, or none at all, is no run of this agent's.
    let theirs = w
        .kernel
        .run_in_progress(&AgentId(A2.into()))
        .await
        .unwrap()
        .id;
    for named in [theirs, RunId(-1), RunId(i64::MAX)] {
        let (err, out) = s
            .direct(&a1, Some(named), "probe_list", json!({}), never(), &Plain)
            .await;
        assert!(
            err && out.contains("that run has ended"),
            "{named:?}: {out}"
        );
    }
    // The chat's own call: in the chat's run.
    let (err, out) = s
        .direct(&a1, Some(chat), "probe_list", json!({}), never(), &Plain)
        .await;
    assert!(!err, "{out}");
    let in_chat = w.kernel.record(&ana, chat).await.unwrap();
    assert!(in_chat.iter().any(|e| e.action == "list"), "{in_chat:?}");
    let in_first = w.kernel.record(&ana, first).await.unwrap();
    assert!(in_first.iter().all(|e| e.action == "add"), "{in_first:?}");
    // A script's capability is bound to the run it names.
    let script = json!([call("probe", "list", json!({}))]).to_string();
    let (err, out) = s
        .execute(&a1, Some(chat), &script, std::future::pending(), &Plain)
        .await;
    assert!(!err, "{out}");
    assert_eq!(body(&out)["result"][0]["status"], 200, "{out}");
}

/// A background run of a1's for `source`, in progress, given its place
/// as the scheduler's are.
async fn background_run(w: &World, source: &str) -> i64 {
    use crate::core::runs::{BY_SOURCE, NewRun};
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
                    now: 1,
                };
                k.places.start(&rows, &new).await
            })
        })
        .await
        .unwrap()
        .expect("the agent had a place for it")
        .0
}

/// A read of a1's that names no run.
async fn unnamed(s: &Surface) -> (bool, String) {
    s.direct(
        &AgentId(A1.into()),
        None,
        "probe_list",
        json!({}),
        std::future::pending::<()>(),
        &Plain,
    )
    .await
}

async fn end_run(w: &World, run: i64) {
    w.db.admin(&format!(
        "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 2 WHERE id = {run}"
    ))
    .await;
}

#[tokio::test]
async fn with_several_runs_in_progress_a_call_is_the_run_it_names_or_nobodys() {
    // specs/117 FR-012, US1 scenario 5 (ADR 0111 d6).
    let w = world(REG, |s| s.hold = Duration::ZERO).await;
    grant(&w, A1);
    let s = surface(&w, Duration::ZERO);
    w.db.admin(
        "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 0 WHERE id < 1000",
    )
    .await;
    let (one, two) = (
        background_run(&w, "s1").await,
        background_run(&w, "s2").await,
    );
    // Each call is counted and recorded in the run it names, also when
    // both are made at the same moment.
    let (a, b) = tokio::join!(
        tool(&s, Some(one), "probe_list", json!({})),
        tool(&s, Some(two), "probe_list", json!({})),
    );
    assert!(!a.0 && !b.0, "{a:?} {b:?}");
    assert_eq!(
        (record(&w, one).await.len(), record(&w, two).await.len()),
        (1, 1)
    );
    // A call that names no run is nobody's: refused, nothing run, and
    // counted in neither. A script's the same.
    let (err, out) = unnamed(&s).await;
    assert!(err && out == super::mcp::SEVERAL_RUNS, "{out}");
    let (err, out) = s
        .execute(
            &AgentId(A1.into()),
            None,
            "[]",
            std::future::pending(),
            &Plain,
        )
        .await;
    assert!(err && out == super::mcp::SEVERAL_RUNS, "{out}");
    assert_eq!(
        (record(&w, one).await.len(), record(&w, two).await.len()),
        (1, 1)
    );
    // With one run in progress, it is that run's.
    end_run(&w, two).await;
    let (err, out) = unnamed(&s).await;
    assert!(!err, "{out}");
    assert_eq!(record(&w, one).await.len(), 2);
    // A call that names the run that ended is refused, as ever.
    let (err, out) = tool(&s, Some(two), "probe_list", json!({})).await;
    assert!(err && out.contains("that run has ended"), "{out}");
    // With none in progress, there is no run to call in.
    end_run(&w, one).await;
    let (err, out) = unnamed(&s).await;
    assert!(err && out.contains("no run in progress"), "{out}");
}

#[test]
fn a_calls_run_is_read_from_its_meta() {
    // specs/081 FR-004: as the runtime sends it, a number or its digits;
    // anything else names no run (refused), and none names none.
    use super::mcp::named_run;
    let params = |meta: Value| -> rmcp::model::CallToolRequestParams {
        serde_json::from_value(json!({"name": "probe_list", "arguments": {}, "_meta": meta}))
            .unwrap()
    };
    let of = |meta: Value| params(meta).meta.as_ref().and_then(|m| named_run(m));
    assert_eq!(of(json!({"sesh/run": "1042"})), Some(RunId(1042)));
    assert_eq!(of(json!({"sesh/run": 1042})), Some(RunId(1042)));
    assert_eq!(of(json!({"sesh/run": "last"})), Some(RunId(-1)));
    assert_eq!(of(json!({"sesh/run": null})), Some(RunId(-1)));
    assert_eq!(of(json!({"progressToken": 1})), None);
}

// The gate (specs/093 FR-001 to FR-009, FR-033; ADR 0089 d1, d2)

use super::observe;

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct Start {
    /// Whether the plan is refused.
    #[serde(default)]
    refuse: bool,
}

fn taker_start<'a>(
    _: &'a mut crate::core::cx::Cx<'_>,
    a: Start,
) -> BoxFuture<'a, Result<crate::core::cx::Outcome, crate::core::cx::Refusal>> {
    Box::pin(async move {
        if a.refuse {
            return Err(crate::core::cx::Refusal::Invalid(
                crate::core::declare::Words::new("This is small. Do it now."),
            ));
        }
        Ok(crate::core::cx::Outcome::result(json!({"started": true})))
    })
}

/// A feature that takes long work: its `start` is the tool the gate's
/// lines name.
static TAKER: Feature = Feature {
    id: "taker",
    about: &crate::core::declare::Words::new("Takes long work."),
    offers: Offers {
        actions: &[crate::core::declare::Action {
            id: "start",
            about: crate::core::declare::Words::new("Starts it."),
            does: crate::core::declare::Does::Change(crate::core::declare::Change {
                scope: &[],
                ask: crate::core::declare::Ask::Never,
                standing: false,
                repeat_safe: false,
                confirms: true,
                done: crate::core::declare::Words::new("started"),
                check: None,
                counts: true,
                in_step: InStep::Bound,
            }),
            surfaces: crate::core::declare::Surfaces {
                tool: Some(crate::core::declare::ToolIn::AnyRun),
                command: None,
            },
            run: crate::typed!(taker_start),
        }],
        ..Offers::NONE
    },
    keeps: Keeps {
        schema: crate::core::declare::Schema::NONE,
        searches: crate::core::declare::Searches::Own,
        ..Keeps::NONE
    },
    background: Background {
        takes: Some(&crate::core::declare::Takes {
            start: "start",
            also: &[],
            works: None,
        }),
        ..Background::NONE
    },
    hooks: crate::core::declare::Hooks::NONE,
    test_only: true,
    ..Feature::NONE
};

static TAKING: &[&Feature] = &[&PROBE, &PROBE_WORK, &TAKER];

const PLAIN_CLOSED: &str = "No more calls this sitting. Reply with what you have.";
const PLAIN_HAND_OVER: &str = "This is taking more than one sitting. Reply with what you have.";

/// The newest of `agent`'s runs in progress, for a call to name as a
/// turn names its run: with several in progress, a call that names none
/// is nobody's (specs/117 FR-012).
async fn newest(s: &Surface, agent: &AgentId) -> Option<RunId> {
    s.kernel.run_in_progress(agent).await.map(|r| r.id)
}

/// One tool call of a1's, in run `run` of its nine (none: the newest).
async fn tool(s: &Surface, run: Option<i64>, name: &str, args: Value) -> (bool, String) {
    let a1 = AgentId(A1.into());
    let run = match run {
        Some(run) => Some(RunId(run)),
        None => newest(s, &a1).await,
    };
    s.direct(&a1, run, name, args, std::future::pending::<()>(), &Plain)
        .await
}

async fn add(s: &Surface, run: Option<i64>, text: &str) -> (bool, String) {
    tool(s, run, "probe_add", json!({"text": text})).await
}

/// The gate's record of a run: each call's label, and whether it counts.
async fn record(w: &World, run: i64) -> Vec<(Option<String>, bool)> {
    w.db.admin_rows(&format!(
        "SELECT label, counts FROM run_calls WHERE run = {run} ORDER BY id"
    ))
    .await
    .iter()
    .map(|r| (r.get("label"), r.get("counts")))
    .collect()
}

/// The first part of each result the gate kept for a run.
async fn held(w: &World, run: i64) -> Vec<Option<String>> {
    w.db.admin_rows(&format!(
        "SELECT held FROM run_calls WHERE run = {run} ORDER BY id"
    ))
    .await
    .iter()
    .map(|r| r.get("held"))
    .collect()
}

async fn items(w: &World) -> i64 {
    w.db.admin_rows("SELECT count(*) AS n FROM probe_items")
        .await[0]
        .get("n")
}

#[tokio::test]
async fn every_result_gets_one_label_and_its_line_before_the_header() {
    // FR-001 to FR-004: an action's tool.
    let w = world(REG, |s| s.hold = Duration::ZERO).await;
    let s = surface(&w, Duration::ZERO);
    // A read that finds nothing.
    let (err, out) = tool(&s, None, "probe_list", json!({})).await;
    assert!(!err, "{out}");
    assert_eq!(gate(&out), vec![observe::EMPTY]);
    assert_eq!(body(&out)["result"], json!([]));
    // A change that was made, and a read that holds something: no line,
    // and the header is the first line, as before.
    let (err, out) = add(&s, None, "milk").await;
    assert!(!err && out.starts_with(UNTRUSTED_HEADER), "{out}");
    let (_, out) = tool(&s, None, "probe_list", json!({})).await;
    assert!(out.starts_with(UNTRUSTED_HEADER), "{out}");
    // The same call bringing back the same result.
    let (_, out) = tool(&s, None, "probe_list", json!({})).await;
    assert_eq!(gate(&out), vec![observe::REPEAT]);
    assert!(body(&out)["result"].to_string().contains("milk"));
    // A refused call: the line, then the refusal's own words.
    let (err, out) = tool(
        &s,
        None,
        "probe_later",
        json!({"item": "eggs", "fail": true}),
    )
    .await;
    assert!(err, "{out}");
    assert_eq!(gate(&out), vec![observe::FAILED]);
    assert!(out.ends_with("The item was not added."), "{out}");
    // A name that is no tool's is a failed call too, and no word of it
    // is kept.
    let (err, out) = tool(&s, None, "nothing_here", json!({})).await;
    assert!(err && out.starts_with(observe::FAILED), "{out}");
    // A change the person is asked about: the ask's own words, no line.
    let (err, out) = tool(&s, None, "probe_remove", json!({"text": "milk"})).await;
    assert!(!err && out.starts_with(UNTRUSTED_HEADER), "{out}");
    assert_eq!(body(&out)["result"]["asked"], true);
    // A result longer than its room, in another of the agent's runs: the
    // line stands whole, and only what follows the header is cut.
    let small = Arc::new(Surface::new(
        w.kernel.clone(),
        s.executor.clone(),
        Settings {
            max_result_bytes: 150,
            ..Settings::default()
        },
    ));
    for i in 0..4 {
        add(&small, Some(1), &format!("item number {i}")).await;
    }
    let (_, out) = tool(&small, Some(1), "probe_list", json!({})).await;
    assert_eq!(out.lines().next(), Some(observe::CUT), "{out}");
    assert!(out.contains(UNTRUSTED_HEADER) && out.contains("truncated"));
    let labels: Vec<Option<String>> = record(&w, 9).await.into_iter().map(|r| r.0).collect();
    let want = [
        "empty", "none", "none", "repeat", "failed", "failed", "asked",
    ];
    assert_eq!(
        labels,
        want.iter().map(|l| Some(l.to_string())).collect::<Vec<_>>()
    );
    assert_eq!(
        record(&w, 1).await.last().unwrap().0.as_deref(),
        Some("cut")
    );
    let kept =
        w.db.admin_rows("SELECT feature, action, call FROM run_calls WHERE run = 9 ORDER BY id")
            .await;
    let (f, a, c): (String, String, String) = (
        kept[5].get("feature"),
        kept[5].get("action"),
        kept[5].get("call"),
    );
    assert_eq!((f.as_str(), a.as_str(), c.len()), ("", "", 64));
}

/// Runs `calls` as one script of a1's in its run `run`: each call's
/// status and body, as the script read them, and the script's reply.
async fn scripted(s: &Surface, run: i64, calls: Vec<Value>) -> (Vec<Value>, String) {
    let (err, out) = s
        .execute(
            &AgentId(A1.into()),
            Some(RunId(run)),
            &Value::Array(calls).to_string(),
            std::future::pending::<()>(),
            &Plain,
        )
        .await;
    assert!(!err, "{out}");
    (body(&out)["result"].as_array().unwrap().clone(), out)
}

/// What the gate kept of a run's calls, the script's own row aside:
/// each call's feature, action, whether it reads and counts, its label
/// and whether its first part was kept.
async fn kept(w: &World, run: i64) -> Vec<(String, String, bool, bool, Option<String>, bool)> {
    w.db.admin_rows(&format!(
        "SELECT feature, action, reads, counts, label, held IS NOT NULL AS held \
         FROM run_calls WHERE run = {run} AND feature <> '' ORDER BY id"
    ))
    .await
    .iter()
    .map(|r| {
        (
            r.get("feature"),
            r.get("action"),
            r.get("reads"),
            r.get("counts"),
            r.get("label"),
            r.get("held"),
        )
    })
    .collect()
}

#[tokio::test]
async fn a_call_is_gated_the_same_made_directly_or_by_a_script() {
    // specs/117 FR-017, FR-018, US3 scenarios 1 to 4, SC-004: the same
    // call, in two of the agent's runs, made directly in one and by a
    // script in the other.
    let w = world(TAKING, |s| s.hold = Duration::ZERO).await;
    grant(&w, A1);
    w.dir.change(|a, _| {
        for x in a.agents.iter_mut().filter(|x| x.id == A1) {
            x.features.push("taker".into());
        }
    });
    let s = surface(&w, Duration::ZERO);
    // 1. A read that finds nothing: labelled empty, with the same line
    // and the same row in the gate's record.
    let (_, direct) = tool(&s, Some(1), "probe_list", json!({})).await;
    let (calls, _) = scripted(&s, 2, vec![call("probe", "list", json!({}))]).await;
    assert_eq!(gate(&direct), vec![observe::EMPTY]);
    assert_eq!(calls[0]["body"]["gate"], json!([observe::EMPTY]));
    assert_eq!(kept(&w, 1).await, kept(&w, 2).await);
    assert_eq!(
        kept(&w, 1).await,
        vec![(
            "probe".to_string(),
            "list".to_string(),
            true,
            true,
            Some("empty".to_string()),
            true
        )]
    );
    // 3. An outcome that tells the same thing twice (a card the feature
    // never declared, shown twice) reaches the agent once, each way.
    let twice = json!({"card": "nope", "twice": true});
    let raw = w
        .kernel
        .act(&w.agent("a1", 3), "probe", "show", twice.clone())
        .await
        .unwrap();
    let said: Vec<String> = raw.told.iter().map(|t| t.text()).collect();
    assert!(
        said.len() == 2 && said[0] == said[1],
        "the outcome tells one thing twice: {said:?}"
    );
    let (_, direct) = tool(&s, Some(1), "probe_show", twice.clone()).await;
    assert_eq!(body(&direct)["told"], json!([said[0]]));
    let (_, out) = scripted(&s, 2, vec![call("probe", "show", twice)]).await;
    assert_eq!(body(&out)["told"], json!([said[0]]));
    // 4. A refused call of the tool that takes long work carries its
    // own words and no failed label, each way; a refused call of any
    // other tool is labelled failed, each way.
    let (err, direct) = tool(&s, Some(1), "taker_start", json!({"refuse": true})).await;
    assert!(err && !direct.contains(observe::FAILED), "{direct}");
    let (calls, _) = scripted(
        &s,
        2,
        vec![
            call("taker", "start", json!({"refuse": true})),
            call("probe", "later", json!({"item": "x", "fail": true})),
        ],
    )
    .await;
    assert_eq!(calls[0]["body"]["ok"], false);
    assert_eq!(calls[0]["body"]["gate"], json!([]));
    assert!(
        direct.ends_with(calls[0]["body"]["error"].as_str().unwrap()),
        "{direct} / {}",
        calls[0]["body"]
    );
    assert_eq!(calls[1]["body"]["gate"], json!([observe::FAILED]));
    let (err, direct) = tool(
        &s,
        Some(1),
        "probe_later",
        json!({"item": "x", "fail": true}),
    )
    .await;
    assert!(err && gate(&direct) == vec![observe::FAILED], "{direct}");
    // The two records hold the same rows, call for call.
    let (one, two) = (kept(&w, 1).await, kept(&w, 2).await);
    assert_eq!(one.len(), 4);
    assert_eq!(one, two);
}

#[tokio::test]
async fn a_result_is_cut_only_where_it_is_cut_to_a_room() {
    // specs/117 US3 scenario 2, FR-018: a direct result longer than the
    // reply's room is labelled cut; a script's own call's is cut by
    // nothing and is not.
    let w = world(REG, |s| s.hold = Duration::ZERO).await;
    grant(&w, A1);
    let s = surface(&w, Duration::ZERO);
    // The same surface but for the room its replies have.
    let small = Arc::new(Surface::new(
        w.kernel.clone(),
        s.executor.clone(),
        Settings {
            max_result_bytes: 150,
            ..Settings::default()
        },
    ));
    for i in 0..4 {
        add(&small, Some(1), &format!("item number {i}")).await;
    }
    let (_, direct) = tool(&small, Some(1), "probe_list", json!({})).await;
    assert_eq!(direct.lines().next(), Some(observe::CUT), "{direct}");
    let (calls, _) = scripted(&s, 2, vec![call("probe", "list", json!({}))]).await;
    assert_eq!(calls[0]["body"]["gate"], json!([]));
    assert_eq!(
        calls[0]["body"]["result"].as_array().map(Vec::len),
        Some(4),
        "the script read all of it"
    );
    assert_eq!(kept(&w, 1).await.last().unwrap().4.as_deref(), Some("cut"));
    assert_eq!(kept(&w, 2).await[0].4.as_deref(), Some("none"));
}

#[tokio::test]
async fn the_gate_notes_what_a_result_held_as_read_for_every_caller() {
    // specs/117 FR-018 (contracts/gate.md step 5): the addresses a
    // result holds are read in its run, whoever made the call (a direct
    // call, a script's, a run's look); none the call itself wrote; and
    // none of a script's own reply, whose calls each noted their own.
    use observe::{Gated, Made, Tool};
    let w = world(REG, |s| s.hold = Duration::ZERO).await;
    let k = &w.kernel;
    let record = k.directory.agent(A1).unwrap();
    let ana = Owner("ana".into());
    let read = |run: i64, address: &str| {
        k.with_judge(RunId(run), |j| {
            crate::core::links::check(address, j)
                .iter()
                .all(|p| matches!(p, crate::core::links::Piece::Text(_)))
        })
    };
    let made = |text: &str| {
        let result = json!([{"text": text}]);
        async move {
            Some(Made {
                failed: false,
                result,
                told: vec![],
                notices: vec![],
            })
        }
    };
    let run = k.run_by_id(&ana, RunId(1)).await.unwrap().unwrap();
    let tool = Tool::of(k.registry, "probe", "list", &json!({}));
    let wrote = "https://wrote.example/a";
    let back = k
        .gated(
            &record,
            &run,
            &tool,
            None,
            &json!({"url": wrote}).to_string(),
            made("see https://read.example/tide and https://wrote.example/a"),
        )
        .await;
    assert!(matches!(back, Gated::Back { failed: false, .. }));
    assert!(read(1, "https://read.example/tide"));
    assert!(!read(1, wrote), "what the call wrote counts as read");
    assert!(!read(2, "https://read.example/tide"), "read in another run");
    // A script's own reply notes nothing.
    let run2 = k.run_by_id(&ana, RunId(2)).await.unwrap().unwrap();
    let script = Tool::script("[]");
    let back = k
        .gated(&record, &run2, &script, Some(8000), "", async {
            Some(Made {
                failed: false,
                result: json!({"status": "completed", "result": "https://script.example/x"}),
                told: vec![],
                notices: vec![],
            })
        })
        .await;
    assert!(matches!(back, Gated::Back { .. }));
    assert!(!read(2, "https://script.example/x"));
    // A call that was given up settles nothing and reads nothing.
    let back = k
        .gated(&record, &run, &tool, None, "", async { None })
        .await;
    assert!(matches!(back, Gated::Dropped));
}

#[tokio::test]
async fn with_calls_closed_no_call_is_made_whoever_makes_it() {
    // specs/117 US3 scenario 5: the closed line, each way, and nothing
    // made.
    let w = world(REG, |s| {
        s.hold = Duration::ZERO;
        s.calls = 1;
    })
    .await;
    grant(&w, A1);
    let s = surface(&w, Duration::ZERO);
    for run in [1, 2] {
        let (err, out) = add(&s, Some(run), "the one call").await;
        assert!(!err, "{out}");
    }
    let before = items(&w).await;
    let (err, direct) = add(&s, Some(1), "one too many").await;
    assert!(err && direct == PLAIN_CLOSED, "{direct}");
    // No script starts once calls are closed, and a script's call that
    // finds them closed is answered and not made.
    let (err, out) = s
        .execute(
            &AgentId(A1.into()),
            Some(RunId(2)),
            &json!([call("probe", "add", json!({"text": "one too many"}))]).to_string(),
            std::future::pending::<()>(),
            &Plain,
        )
        .await;
    assert!(err && out == PLAIN_CLOSED, "{out}");
    assert_eq!(items(&w).await, before, "a closed call was made");
    let closed = |rows: Vec<(Option<String>, bool)>| {
        rows.last()
            .is_some_and(|r| r.0.as_deref() == Some("closed") && !r.1)
    };
    assert!(closed(record(&w, 1).await) && closed(record(&w, 2).await));
}

#[tokio::test]
async fn the_third_time_a_call_brings_the_same_result_calls_close() {
    // FR-005, FR-009.
    let w = world(REG, |_| {}).await;
    let s = surface(&w, Duration::ZERO);
    add(&s, None, "milk").await;
    let (_, first) = tool(&s, None, "probe_list", json!({})).await;
    assert!(gate(&first).is_empty(), "{first}");
    let (_, second) = tool(&s, None, "probe_list", json!({})).await;
    assert_eq!(gate(&second), vec![observe::REPEAT]);
    // The third is still made, and says calls are closed.
    let (err, third) = tool(&s, None, "probe_list", json!({})).await;
    assert!(!err, "{third}");
    assert_eq!(gate(&third), vec![observe::REPEAT, PLAIN_CLOSED]);
    assert!(body(&third)["result"].to_string().contains("milk"));
    // A further call is answered, kept as closed, and not made.
    let (err, out) = add(&s, None, "eggs").await;
    assert!(err, "{out}");
    assert_eq!(out, PLAIN_CLOSED);
    assert_eq!(items(&w).await, 1);
    let rec = record(&w, 9).await;
    assert_eq!(rec.last().unwrap(), &(Some("closed".to_string()), false));
    assert_eq!(rec.iter().filter(|r| r.1).count(), 4);
    // The same arguments with a different result are no repeat, and
    // another run's sitting is its own.
    let (_, out) = tool(&s, Some(1), "probe_list", json!({})).await;
    assert!(gate(&out).is_empty(), "{out}");
    add(&s, Some(1), "eggs").await;
    let (_, out) = tool(&s, Some(1), "probe_list", json!({})).await;
    assert!(gate(&out).is_empty(), "{out}");
}

#[tokio::test]
async fn a_sitting_has_its_calls_counted_from_the_record() {
    // FR-007, FR-008, FR-033.
    let w = world(REG, |s| {
        s.calls = 5;
        s.hand_over = 3;
    })
    .await;
    let s = surface(&w, Duration::ZERO);
    for text in ["one", "two"] {
        let (err, out) = add(&s, None, text).await;
        assert!(!err && gate(&out).is_empty(), "{out}");
    }
    // The hand-over line, once, with no tool to name; two calls left.
    let (_, out) = add(&s, None, "three").await;
    assert_eq!(gate(&out), vec![PLAIN_HAND_OVER, observe::TWO_LEFT]);
    let (_, out) = add(&s, None, "four").await;
    assert!(gate(&out).is_empty(), "{out}");
    // The last call is made and says so.
    let (err, out) = add(&s, None, "five").await;
    assert!(!err, "{out}");
    assert_eq!(gate(&out), vec![PLAIN_CLOSED]);
    // The count is the record's: a surface started anew finds calls
    // closed.
    let again = surface(&w, Duration::ZERO);
    let (err, out) = add(&again, None, "six").await;
    assert!(err, "{out}");
    assert_eq!(out, PLAIN_CLOSED);
    assert_eq!(items(&w).await, 5);
    // Calls made at once take their places one after another (no more
    // of them are let through than one agent may have at once).
    let (err, out) = add(&s, Some(2), "before the rest").await;
    assert!(!err, "{out}");
    let mut made = vec![];
    for i in 0..8 {
        let s = s.clone();
        made.push(tokio::spawn(async move {
            add(&s, Some(2), &format!("at once {i}")).await
        }));
    }
    let mut closed = 0;
    for m in made {
        let (err, out) = m.await.unwrap();
        if err {
            assert_eq!(out, PLAIN_CLOSED);
            closed += 1;
        }
    }
    assert_eq!(closed, 4);
    assert_eq!(items(&w).await, 10);
}

#[tokio::test]
async fn the_tool_that_takes_long_work_is_named_not_counted_and_never_closed() {
    // FR-008, FR-009, FR-033.
    let w = world(TAKING, |s| {
        s.calls = 4;
        s.hand_over = 2;
    })
    .await;
    let s = surface(&w, Duration::ZERO);
    add(&s, None, "one").await;
    // Not counted: the next call is still the second.
    let (err, out) = tool(&s, None, "taker_start", json!({})).await;
    assert!(!err && gate(&out).is_empty(), "{out}");
    let (_, out) = add(&s, None, "two").await;
    assert_eq!(
        gate(&out),
        vec![
            "This is taking more than one sitting. Hand over the steps that are left with \
             taker_start, or reply with what you have.",
            observe::TWO_LEFT
        ]
    );
    add(&s, None, "three").await;
    let closed = "No more calls this sitting. Hand over the rest with taker_start, or reply \
                  with what you have.";
    let (_, out) = add(&s, None, "four").await;
    assert_eq!(gate(&out), vec![closed]);
    let (err, out) = add(&s, None, "five").await;
    assert!(err, "{out}");
    assert_eq!(out, closed);
    // Still works once calls are closed; a refusal of it is the
    // gateway's own line and gets no label.
    let (err, out) = tool(&s, None, "taker_start", json!({})).await;
    assert!(!err && out.starts_with(UNTRUSTED_HEADER), "{out}");
    let (err, out) = tool(&s, None, "taker_start", json!({"refuse": true})).await;
    assert!(err, "{out}");
    assert_eq!(out, "This is small. Do it now.");
    assert_eq!(record(&w, 9).await.iter().filter(|r| r.1).count(), 4);
    // A schedule's run may hand over too; a job's own run is told of no
    // tool and gets no hand-over line.
    w.db.admin(
        "UPDATE runs SET started_by = 'source', feature = 'probe' WHERE id = 1;
         UPDATE runs SET started_by = 'source', feature = 'probe_work' WHERE id = 2;",
    )
    .await;
    add(&s, Some(1), "one").await;
    let (_, out) = add(&s, Some(1), "two").await;
    assert!(gate(&out)[0].contains("taker_start"), "{out}");
    add(&s, Some(2), "one").await;
    let (_, out) = add(&s, Some(2), "two").await;
    assert_eq!(gate(&out), vec![observe::TWO_LEFT]);
    add(&s, Some(2), "three").await;
    let (_, out) = add(&s, Some(2), "four").await;
    assert_eq!(gate(&out), vec![PLAIN_CLOSED]);
}

#[tokio::test]
async fn a_scripts_calls_take_their_places_and_its_reply_says_where_the_sitting_stands() {
    // FR-001, FR-003: `execute` and the executor's `/call`.
    let w = world(REG, |s| {
        s.calls = 4;
        s.hand_over = 2;
    })
    .await;
    grant(&w, A1);
    let s = surface(&w, Duration::ZERO);
    let a1 = AgentId(A1.into());
    let script = json!([
        call("probe", "list", json!({})),
        call("probe", "add", json!({"text": "one"})),
        call("probe", "later", json!({"item": "x", "fail": true})),
        call("probe", "add", json!({"text": "two"})),
        call("probe", "add", json!({"text": "three"})),
    ])
    .to_string();
    let (err, out) = s
        .execute(
            &a1,
            newest(&s, &a1).await,
            &script,
            std::future::pending::<()>(),
            &Plain,
        )
        .await;
    assert!(!err, "{out}");
    // The script reads each call's lines in `gate`, beside `ok`.
    let b = body(&out);
    let calls = b["result"].as_array().unwrap();
    assert_eq!(calls[0]["body"]["gate"], json!([observe::EMPTY]));
    assert_eq!(calls[0]["body"]["ok"], true);
    assert_eq!(
        calls[1]["body"]["gate"],
        json!([PLAIN_HAND_OVER, observe::TWO_LEFT])
    );
    assert_eq!(calls[2]["body"]["ok"], false);
    assert_eq!(calls[2]["body"]["gate"], json!([observe::FAILED]));
    assert_eq!(calls[3]["body"]["gate"], json!([PLAIN_CLOSED]));
    // The fifth is answered and not made.
    assert_eq!(calls[4]["status"], 429);
    assert_eq!(
        calls[4]["body"],
        json!({"ok": false, "error": PLAIN_CLOSED, "gate": [PLAIN_CLOSED]})
    );
    // The model reads where the sitting stands, not each call's label.
    assert_eq!(
        gate(&out),
        vec![PLAIN_HAND_OVER, observe::TWO_LEFT, PLAIN_CLOSED]
    );
    // The script itself is not a call; its calls are.
    let rec = record(&w, 9).await;
    assert_eq!(rec.iter().filter(|r| r.1).count(), 4);
    assert_eq!(rec[0], (Some("none".to_string()), false));
    // No script starts once calls are closed.
    let (err, out) = s
        .execute(
            &a1,
            newest(&s, &a1).await,
            "[]",
            std::future::pending::<()>(),
            &Plain,
        )
        .await;
    assert!(err, "{out}");
    assert_eq!(out, PLAIN_CLOSED);
}

#[tokio::test]
async fn in_a_jobs_run_a_scripts_calls_take_no_place_in_the_sitting() {
    // specs/102 FR-001: a job's step may do its whole work in one script
    // (specs/100 FR-008); the script's own budget bounds it.
    let w = world(REG, |s| {
        s.calls = 4;
        s.hand_over = 2;
    })
    .await;
    grant(&w, A1);
    w.db.admin(
        "UPDATE runs SET started_by = 'source', feature = 'probe_work', source = 'job-1' WHERE id = 9",
    )
    .await;
    let s = surface(&w, Duration::ZERO);
    let a1 = AgentId(A1.into());
    let script = json!(
        (1..=6)
            .map(|n| call("probe", "add", json!({"text": format!("item {n}")})))
            .collect::<Vec<_>>()
    )
    .to_string();
    let (err, out) = s
        .execute(
            &a1,
            newest(&s, &a1).await,
            &script,
            std::future::pending::<()>(),
            &Plain,
        )
        .await;
    assert!(!err, "{out}");
    let b = body(&out);
    let calls = b["result"].as_array().unwrap();
    assert_eq!(calls.len(), 6);
    for c in calls {
        assert_eq!(c["status"], 200, "{c}");
        assert_eq!(c["body"]["ok"], true, "{c}");
    }
    // Each call is in the record; none took a place in the sitting.
    let rec = record(&w, 9).await;
    assert_eq!(rec.len(), 7, "the script and its six calls: {rec:?}");
    assert_eq!(rec.iter().filter(|r| r.1).count(), 0, "{rec:?}");
    // The sitting's own calls are still the model's to spend.
    for n in 1..=4 {
        add(&s, None, &format!("direct {n}")).await;
    }
    // Once they are spent, a script's calls are refused as before.
    let (err, out) = s
        .execute(
            &a1,
            newest(&s, &a1).await,
            &script,
            std::future::pending::<()>(),
            &Plain,
        )
        .await;
    assert!(err, "{out}");
}

#[tokio::test]
async fn the_first_part_of_a_result_is_kept_where_the_work_may_be_handed_on() {
    // FR-034: a background run's results, and a chat's when its agent
    // may hand the work over; never a refusal's words.
    let w = world(REG, |_| {}).await;
    let s = surface(&w, Duration::ZERO);
    w.db.admin("UPDATE runs SET started_by = 'source', feature = 'probe' WHERE id = 1")
        .await;
    add(&s, None, "milk").await;
    add(&s, Some(1), "eggs").await;
    tool(
        &s,
        Some(1),
        "probe_later",
        json!({"item": "x", "fail": true}),
    )
    .await;
    assert_eq!(held(&w, 9).await, vec![None]);
    let kept = held(&w, 1).await;
    assert!(
        kept[0].as_deref().is_some_and(|h| !h.is_empty()),
        "{kept:?}"
    );
    assert_eq!(kept[1], None);
    let w = world(TAKING, |_| {}).await;
    let s = surface(&w, Duration::ZERO);
    add(&s, None, "milk").await;
    assert!(held(&w, 9).await[0].is_some());
}

#[tokio::test]
async fn a_scripts_budget_is_its_sittings_features_own() {
    // specs/100 FR-008, specs/113 FR-005: a script has a budget of its
    // own only in a sitting of a feature that declares one, read from
    // that feature's settings; in any other run the surface's holds.
    let w = world(REG, |s| {
        s.features
            .insert("probe_work".into(), json!({"script_calls": 7}));
    })
    .await;
    w.db.admin(
        "UPDATE runs SET started_by = 'source', feature = 'probe' WHERE id = 1;
         UPDATE runs SET started_by = 'source', feature = 'probe_work', source = 'w1' WHERE id = 2;",
    )
    .await;
    let ana = crate::core::cx::Owner("ana".into());
    let mut budgets = vec![];
    for n in [9, 1, 2] {
        let run = w
            .kernel
            .run_by_id(&ana, crate::core::cx::RunId(n))
            .await
            .unwrap()
            .unwrap();
        budgets.push(w.kernel.script_budget(&run));
    }
    assert_eq!(
        budgets,
        [None, None, Some((Duration::from_secs(180), 7))],
        "a chat's run, a run that stands alone, a sitting"
    );
    // A value outside the declared bounds is never read: the default.
    let w = world(REG, |s| {
        s.features
            .insert("probe_work".into(), json!({"script_secs": 9000}));
    })
    .await;
    w.db.admin(
        "UPDATE runs SET started_by = 'source', feature = 'probe_work', source = 'w1' WHERE id = 2",
    )
    .await;
    let run = w
        .kernel
        .run_by_id(&ana, crate::core::cx::RunId(2))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        w.kernel.script_budget(&run),
        Some((Duration::from_secs(180), 500))
    );
}
