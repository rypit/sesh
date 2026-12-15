//! The core tier for the agent's surface (T008): the tools listed, the
//! executor's `/call` and its capability, `execute`'s reply, the status
//! page and the agent port's token check. Each test names the ledger
//! lines it checks.

use super::mcp::{Courtesy, Plain};
use super::*;
use crate::core::cx::{AgentId, Owner, RunId};
use crate::core::seams::executor::{Ran, Script};
use crate::core::testing::probe::PROBE;
use crate::core::testing::world::{A1, A2};
use crate::core::testing::world::{World, world};
use futures_util::future::BoxFuture;
use std::net::IpAddr;
use std::sync::{Mutex, OnceLock, Weak};

static REG: &[&Feature] = &[&PROBE];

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

/// The `execute` reply's JSON, after its header line.
fn body(out: &str) -> Value {
    let (head, rest) = out.split_once('\n').expect("a header line");
    assert_eq!(head, UNTRUSTED_HEADER);
    serde_json::from_str(rest).expect("JSON after the header")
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
    let cap = s
        .caps
        .issue(&a1, "exec_t", RunId(1), Duration::from_secs(30));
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
    let cap = s
        .caps
        .issue(&a1, "exec_u", RunId(1), Duration::from_secs(30));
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
        .execute(&a1, None, &script, std::future::pending(), &pointed)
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
        .execute(&a1, None, "[]", std::future::pending(), &pointed)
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
        .execute(&a1, None, "[]", std::future::pending(), &Plain)
        .await;
    assert!(body(&out).get("notices").is_none());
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
            None,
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
            None,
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
            None,
            "probe_add",
            json!({"text": "milk"}),
            never(),
            &Plain,
        )
        .await;
    assert!(!err, "{out}");
    let (err, out) = s
        .direct(&a1, None, "probe_list", json!({}), never(), &Plain)
        .await;
    assert!(!err, "{out}");
    let b = body(&out);
    assert!(b["result"].to_string().contains("milk"), "{out}");
    assert!(b.get("status").is_none(), "no script's envelope");
    // A read with effects: the core's words, never a card's address.
    let (_, out) = s
        .direct(
            &a1,
            None,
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
            None,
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
        .direct(&a1, None, "probe_list", json!({}), never(), &pointed)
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
        let (err, out) = s.direct(&a1, None, name, args, never(), &Plain).await;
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
            None,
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
        .direct(&a1, None, "probe_list", json!({}), never(), &Plain)
        .await;
    assert!(out.contains("truncated"), "{out}");
}

#[tokio::test]
async fn a_change_for_a_chat_only_is_refused_in_a_background_run() {
    // specs/038 US1 scenario 2, FR-004: whatever was listed earlier.
    let w = world(REG, |_| {}).await;
    let s = surface(&w, Duration::ZERO);
    w.db.admin(
        "UPDATE runs SET started_by = 'schedule', source_kind = 'schedule' WHERE agent = '00000000-0000-4000-8000-0000000000a1'",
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
            None,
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
            None,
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
            None,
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
        .execute(&a1, None, &script, std::future::pending(), &Plain)
        .await;
    assert!(err && out == super::mcp::NO_SCRIPTS, "{out}");
    // A capability made before the grant was taken away opens nothing.
    let cap = s
        .caps
        .issue(&a1, "exec_g", RunId(1), Duration::from_secs(30));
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
        .execute(&a1, None, &two, std::future::pending(), &Plain)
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
            .and_then(|x| x.actions.iter().find(|x| x.id == a))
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
            .and_then(|x| x.actions.iter().find(|x| x.id == a))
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
    about: crate::core::declare::Words::new("A feature whose id is two words."),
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
    cards: &[],
    hooks: crate::core::declare::Hooks::NONE,
    knows: None,
    schema: crate::core::declare::Schema::NONE,
    outside: &[],
    credentials: &[],
    purposes: &[],
    searchable: &[],
    searches: crate::core::declare::Searches::Own,
    files: None,
    shelf: false,
    deferred: &[],
    runs: None,
    settings: &[],
    session: None,
    test_only: true,
    seed: None,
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
            None,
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
