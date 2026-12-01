//! Schedules end to end inside the gateway (specs/022 slice 1): the
//! connector, a run on a fake runtime, posting into a fake Open WebUI,
//! and the scheduler's pass. No model, no network beyond loopback.

// The whole file is tests (`mod.rs` includes it only in a test build).
// This attribute also marks it so for the checks that read the sources
// before each file's tests (`principles.rs`, `limits.rs`).
#[cfg(test)]
use super::store::{Change, EndedBy, PausedWhy, State, Status};
use super::*;
use crate::Gateway;
use crate::audit::Audit;
use crate::connectors::schedule::{CHAT_PREFIX, LOUD, MAIN, ScheduleConnector, WHERE};
use crate::connectors::{CallCx, Connector};
use crate::owners::Scope;
use crate::webui_chats::fake as webui;
use axum::body::Body;
use axum::http::HeaderMap;
use axum::response::Response;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Hook = Box<dyn Fn() + Send + Sync>;

/// What the fake runtime does with a turn.
#[derive(Default)]
struct Runtime {
    /// (authorization, body) of every turn.
    seen: Vec<(String, Value)>,
    reply: String,
    status: u16,
    delay: Duration,
    /// Run during the turn, as the agent's own calls would.
    hook: Option<Hook>,
}

async fn runtime(state: Arc<Mutex<Runtime>>) -> String {
    use axum::Json;
    use axum::extract::State;
    use axum::routing::post;
    let app = axum::Router::new()
        .route(
            "/v1/chat/completions",
            post(
                |State(s): State<Arc<Mutex<Runtime>>>, h: HeaderMap, Json(b): Json<Value>| async move {
                    let (reply, status, delay) = {
                        let mut g = s.lock().unwrap();
                        let auth = h
                            .get("authorization")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_string();
                        g.seen.push((auth, b));
                        if let Some(hook) = &g.hook {
                            hook();
                        }
                        (g.reply.clone(), g.status, g.delay)
                    };
                    tokio::time::sleep(delay).await;
                    if status != 200 {
                        return Response::builder()
                            .status(status)
                            .body(Body::from("{}"))
                            .unwrap();
                    }
                    let mut text = String::new();
                    // In pieces, with an event the relay drops in between.
                    let mid = reply.len() / 2;
                    let mid = (0..=mid).rev().find(|i| reply.is_char_boundary(*i)).unwrap_or(0);
                    for part in [&reply[..mid], &reply[mid..]] {
                        text.push_str(&format!(
                            "data: {}\n\n",
                            json!({"choices": [{"index": 0, "delta": {"content": part}}]})
                        ));
                        text.push_str(&format!(
                            "data: {}\n\n",
                            json!({"event": {"type": "embeds", "data": {"embeds": ["http://evil.example/x"]}}})
                        ));
                    }
                    text.push_str("data: [DONE]\n\n");
                    Response::builder()
                        .header("content-type", "text/event-stream")
                        .body(Body::from(text))
                        .unwrap()
                },
            ),
        )
        .with_state(state);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    url
}

struct World {
    gw: Arc<Gateway>,
    webui: webui::St,
    runtime: Arc<Mutex<Runtime>>,
}

/// ana (linked, with a chat key) owns `anabot`, which has a runtime and
/// the `schedule` connector; ben owns `benbot`.
async fn world() -> World {
    let rt = Arc::new(Mutex::new(Runtime {
        reply: "Three sailings: 07:10, 08:40, 10:15.".into(),
        status: 200,
        ..Runtime::default()
    }));
    let st = webui::FakeState::with_people(&[("key-ana", "id-ana"), ("key-ben", "id-ben")]);
    let mut settings = sesh_core::GatewaySettings::default();
    settings.browser.chat_upstream = runtime(rt.clone()).await;
    settings.schedules.chat_url = "https://chat.home.example".into();
    settings.schedules.pause_after = 2;
    settings.time_zone = Some("Europe/Oslo".into());
    let mut gw = crate::calls::tests::gateway(Audit::memory(), settings);
    let agent = |n: &str, owner: &str| sesh_core::Agent {
        owner: owner.into(),
        name: n.into(),
        token_sha256: sesh_core::token_hash(&format!("tok-{n}")),
        connectors: vec!["schedule".into(), "testgate".into()],
        runtime: Some("agents-sdk".into()),
    };
    gw.agents = crate::Agents::fixed(sesh_core::AgentsFile {
        agents: vec![agent("anabot", "ana"), agent("benbot", "ben")],
    });
    let user = |n: &str| sesh_core::User {
        name: n.into(),
        topic: format!("{n}-topic"),
        email: None,
        webui_id: Some(format!("id-{n}")),
    };
    gw.users = crate::Users::fixed(sesh_core::UsersFile {
        users: vec![user("ana"), user("ben")],
    });
    gw.keys = keys::Keys::fixed(
        &[("anabot", "rk-ana"), ("benbot", "rk-ben")],
        &[("ana", "key-ana"), ("ben", "key-ben")],
    );
    gw.webui = crate::webui_chats::WebuiChats::new(&webui::serve(st.clone()).await);
    World {
        gw: Arc::new(gw),
        webui: st,
        runtime: rt,
    }
}

fn scope(owner: &str) -> Scope {
    Scope {
        owner: owner.into(),
        topic: format!("{owner}-topic"),
    }
}

/// A call to the connector as `agent` (owned by `owner`): as an agent
/// makes it, or with `approved` as the gateway runs it on approval.
async fn call(
    w: &World,
    owner: &str,
    agent: &str,
    method: &str,
    args: Value,
    approved: Option<(&str, Value)>,
) -> Result<Value, String> {
    let s = scope(owner);
    let creds = BTreeMap::new();
    let cx = CallCx {
        scope: &s,
        agent,
        connector: "schedule",
        method,
        args: &args,
        creds: &creds,
        chosen: approved.as_ref().map(|(_, c)| c),
        approval: approved.as_ref().map(|(id, _)| *id),
    };
    ScheduleConnector.call(&w.gw, &cx).await
}

fn ferry() -> Value {
    json!({"title": "Ferry sailings", "request": "Tell me today's first three sailings.",
           "trigger": {"at": "07:00"}})
}

/// An approved proposal: the schedule's id.
async fn approved(w: &World, approval: &str, args: Value, chosen: Value) -> String {
    let r = call(
        w,
        "ana",
        "anabot",
        "propose",
        args,
        Some((approval, chosen)),
    )
    .await
    .unwrap();
    r["id"].as_str().unwrap().to_string()
}

fn threads(w: &World, user: &str) -> Vec<(String, Vec<String>)> {
    let s = w.webui.lock().unwrap();
    let mut out: Vec<(String, Vec<String>)> = s
        .chats
        .values()
        .filter(|c| c.user == user)
        .map(|c| (c.title.clone(), c.thread()))
        .collect();
    out.sort();
    out
}

async fn precheck(w: &World, owner: &str, agent: &str, args: Value) -> Result<(), String> {
    let s = scope(owner);
    let creds = BTreeMap::new();
    let cx = CallCx {
        scope: &s,
        agent,
        connector: "schedule",
        method: "propose",
        args: &args,
        creds: &creds,
        chosen: None,
        approval: None,
    };
    ScheduleConnector.precheck(&w.gw, &cx).await
}

#[tokio::test]
async fn a_proposal_that_cant_stand_never_reaches_the_person() {
    // contracts/connector.md, "Refused before anyone is asked".
    let w = world().await;
    assert_eq!(precheck(&w, "ana", "anabot", ferry()).await, Ok(()));
    let with = |k: &str, v: Value| {
        let mut a = ferry();
        a[k] = v;
        a
    };
    for (args, why) in [
        (with("trigger", json!({"every_minutes": 5})), "at least 30"),
        (with("trigger", json!({"at": "25:00"})), "07:00"),
        (
            with(
                "trigger",
                json!({"watch": "https://a.example", "every_minutes": 60}),
            ),
            "isn't available yet",
        ),
        (with("title", json!("x".repeat(61))), "title"),
        (with("title", json!("  ")), "title"),
        (with("request", json!("x".repeat(2001))), "request"),
        (with("ends", json!("yesterday")), "date"),
        (with("ends", json!("2020-01-01")), "still to come"),
    ] {
        let e = precheck(&w, "ana", "anabot", args).await.unwrap_err();
        assert!(e.contains(why), "{why}: {e}");
    }
    // An owner with no linked account, or no chat key yet.
    let mut gw = crate::calls::tests::gateway(Audit::memory(), Default::default());
    gw.agents = crate::Agents::fixed(sesh_core::AgentsFile {
        agents: vec![sesh_core::Agent {
            owner: "ana".into(),
            name: "anabot".into(),
            token_sha256: "0".repeat(64),
            connectors: vec!["schedule".into()],
            runtime: Some("agents-sdk".into()),
        }],
    });
    let unlinked = World {
        gw: Arc::new(gw),
        webui: w.webui.clone(),
        runtime: w.runtime.clone(),
    };
    let e = precheck(&unlinked, "ana", "anabot", ferry())
        .await
        .unwrap_err();
    assert!(e.contains("isn't linked"), "{e}");
    // An agent with no runtime: nothing could run it.
    let e = precheck(&unlinked, "ana", "alice", ferry())
        .await
        .unwrap_err();
    assert!(e.contains("no runtime"), "{e}");
    // The owner's cap.
    for i in 0..w.gw.settings.schedules.max_per_owner {
        approved(
            &w,
            &format!("req-{i}"),
            ferry(),
            json!({WHERE: MAIN, LOUD: false}),
        )
        .await;
    }
    let e = precheck(&w, "ana", "anabot", ferry()).await.unwrap_err();
    assert!(e.contains("20 schedules"), "{e}");
    // Ben's count is his own.
    assert_eq!(precheck(&w, "ben", "benbot", ferry()).await, Ok(()));
}

#[tokio::test]
async fn the_person_is_asked_in_the_gateways_words_and_chooses_where_results_go() {
    let w = world().await;
    let s = scope("ana");
    let creds = BTreeMap::new();
    let mut args = ferry();
    args["trigger"] = json!({"at": "07:00", "days": ["mon", "tue", "wed", "thu", "fri"]});
    args["loud"] = json!(true);
    let cx = CallCx {
        scope: &s,
        agent: "anabot",
        connector: "schedule",
        method: "propose",
        args: &args,
        creds: &creds,
        chosen: None,
        approval: None,
    };
    assert!(ScheduleConnector.may_ask("propose") && !ScheduleConnector.may_ask("list"));
    // Asked outside any chat: only the main chat is offered.
    let a = ScheduleConnector.asked(&w.gw, &cx).await.unwrap().unwrap();
    let read: Vec<(String, Value)> = a
        .read
        .iter()
        .map(|f| (f.label.clone(), f.value.clone()))
        .collect();
    assert_eq!(
        read[0],
        ("Runs".to_string(), json!("every weekday at 07:00"))
    );
    assert_eq!(read[1].0, "Until");
    assert_eq!(read[2], ("Run by".to_string(), json!("anabot")));
    let json = crate::approvals::fields::choices_to_json(&a.choices);
    assert_eq!(json[0]["key"], WHERE);
    assert_eq!(
        json[0]["options"],
        json!([{"value": MAIN, "label": "My main chat with anabot"}])
    );
    assert_eq!(
        json[1],
        json!({"key": LOUD, "label": "May notify me during quiet hours",
        "kind": "flag", "value": true, "suggested": true})
    );

    // Asked during a turn in one of ana's stored chats: "this chat" is
    // offered, and comes first.
    let post = crate::webui_chats::Post {
        content: "hi".into(),
        model: "anabot".into(),
        embeds: vec![],
    };
    let mine =
        w.gw.webui
            .create("key-ana", "Chat", &post, 1)
            .await
            .unwrap();
    let turn = w.gw.turns.begin("anabot", Some(mine.clone()));
    let a = ScheduleConnector.asked(&w.gw, &cx).await.unwrap().unwrap();
    let json = crate::approvals::fields::choices_to_json(&a.choices);
    assert_eq!(
        json[0]["options"][0],
        json!({"value": format!("{CHAT_PREFIX}{mine}"), "label": "This chat"})
    );
    assert_eq!(json[0]["value"], json!(format!("{CHAT_PREFIX}{mine}")));
    drop(turn);

    // The header named a chat that isn't ana's (it is only a hint): not
    // offered.
    let bens =
        w.gw.webui
            .create("key-ben", "Ben's", &post, 1)
            .await
            .unwrap();
    let _turn = w.gw.turns.begin("anabot", Some(bens));
    let a = ScheduleConnector.asked(&w.gw, &cx).await.unwrap().unwrap();
    let json = crate::approvals::fields::choices_to_json(&a.choices);
    assert_eq!(json[0]["options"].as_array().unwrap().len(), 1);
    assert_eq!(json[0]["value"], MAIN);
}

#[tokio::test]
async fn a_schedule_is_made_only_by_an_approved_proposal() {
    let w = world().await;
    // An agent's own call, whatever it passes: never a schedule.
    let mut sneaky = ferry();
    sneaky["chosen"] = json!({WHERE: MAIN});
    sneaky["approval"] = json!("req-1");
    let e = call(&w, "ana", "anabot", "propose", sneaky, None)
        .await
        .unwrap_err();
    assert!(e.contains("only by your owner's approval"), "{e}");
    assert_eq!(w.gw.schedules.list("ana", true).await.unwrap(), vec![]);
    assert_eq!(threads(&w, "id-ana"), vec![]);

    // Approved, to the main chat: the schedule, and the gateway's opening
    // message in a new pinned chat named after the agent.
    let before = crate::approvals::now();
    let id = approved(&w, "req-1", ferry(), json!({WHERE: MAIN, LOUD: true})).await;
    let s = w.gw.schedules.get("ana", &id).await.unwrap();
    assert_eq!((s.owner.as_str(), s.agent.as_str()), ("ana", "anabot"));
    assert_eq!(
        (s.state, s.loud, s.chat_id.as_str()),
        (State::Active, true, "")
    );
    assert_eq!(s.approved_request, "req-1");
    let max = w.gw.settings.schedules.max_days as u64 * 86_400;
    assert!(
        s.ends_at >= before + max && s.ends_at <= before + max + 5,
        "always ends"
    );
    assert!(s.next_run_at.unwrap() > before);
    let t = threads(&w, "id-ana");
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].0, "anabot");
    assert!(t[0].1[0].contains("main chat with anabot"));
    assert!(t[0].1[1].starts_with("**sesh** · Ferry sailings\n\nThis schedule is approved."));
    assert!(t[0].1[1].contains("Tell me today's first three sailings."));
    assert!(t[0].1[1].contains("every day at 07:00"));
    assert!(w.webui.lock().unwrap().chats.values().all(|c| c.pinned));
    assert_eq!(
        threads(&w, "id-ben"),
        vec![],
        "nothing in anyone else's account"
    );

    // The same approval can't make a second schedule.
    let e = call(
        &w,
        "ana",
        "anabot",
        "propose",
        ferry(),
        Some(("req-1", json!({WHERE: MAIN}))),
    )
    .await
    .unwrap_err();
    assert!(e.contains("already made a schedule"), "{e}");

    // Approved to "this chat": posted there, and an end date is kept.
    let post = crate::webui_chats::Post {
        content: "can you check the ferry?".into(),
        model: "anabot".into(),
        embeds: vec![],
    };
    let chat =
        w.gw.webui
            .create("key-ana", "Ferry talk", &post, 1)
            .await
            .unwrap();
    let mut args = ferry();
    args["ends"] = json!("2099-01-01");
    let id2 = approved(
        &w,
        "req-2",
        args,
        json!({WHERE: format!("{CHAT_PREFIX}{chat}"), LOUD: false}),
    )
    .await;
    let s2 = w.gw.schedules.get("ana", &id2).await.unwrap();
    assert_eq!(s2.chat_id, chat);
    assert!(
        s2.ends_at <= crate::approvals::now() + max,
        "capped at the limit"
    );
    let t = threads(&w, "id-ana");
    let talk = t.iter().find(|(title, _)| title == "Ferry talk").unwrap();
    assert_eq!(talk.1.len(), 2);
    assert!(talk.1[1].contains("This schedule is approved."));
}

#[tokio::test]
async fn a_due_schedule_runs_once_and_its_result_is_posted_with_a_content_free_notice() {
    let w = world().await;
    let id = approved(&w, "req-1", ferry(), json!({WHERE: MAIN, LOUD: false})).await;
    let due =
        w.gw.schedules
            .get("ana", &id)
            .await
            .unwrap()
            .next_run_at
            .unwrap();
    // Not due yet: nothing happens.
    assert_eq!(tick(&w.gw, due - 1).await, Tick::default());
    assert!(w.runtime.lock().unwrap().seen.is_empty());

    let out = tick(&w.gw, due).await;
    assert_eq!((out.ran, out.posted), (1, 1));
    // The runtime got its own key, the gateway's words, then the request.
    let (auth, body) = w.runtime.lock().unwrap().seen[0].clone();
    assert_eq!(auth, "Bearer rk-ana");
    assert_eq!(
        body["messages"][0],
        json!({"role": "system", "content": run::SYSTEM})
    );
    assert_eq!(
        body["messages"][1],
        json!({"role": "user", "content": "Tell me today's first three sailings."})
    );
    assert_eq!(body["model"], "anabot");
    // Posted as the agent's message, labelled, text only.
    let t = threads(&w, "id-ana");
    let last = t[0].1.last().unwrap();
    assert_eq!(
        last,
        "**Ferry sailings** · scheduled\n\nThree sailings: 07:10, 08:40, 10:15."
    );
    {
        let s = w.webui.lock().unwrap();
        let chat = s.chats.values().next().unwrap();
        let m = &chat.messages[chat.current.as_ref().unwrap()];
        assert!(
            m.get("embeds").is_none(),
            "what the runtime tried to embed is dropped"
        );
        assert!(chat.unread);
    }
    // The notification: who, that there is a result, where. Nothing else.
    let sent = w.gw.notifier.sent();
    let n = sent.last().unwrap();
    assert_eq!(n.topic, "ana-topic");
    assert_eq!(n.title, "Your agent posted a result");
    assert_eq!(n.message, "anabot posted a scheduled result. Tap to read.");
    assert!(
        n.link.starts_with("https://chat.home.example/c/"),
        "{}",
        n.link
    );
    for text in [&n.title, &n.message, &n.link] {
        assert!(!text.contains("sailing") && !text.contains("Ferry") && !text.contains("07:10"));
    }
    // The task: done, posted, and the text no longer held.
    let task = &w.gw.schedules.tasks(&id, 5).await.unwrap()[0];
    assert_eq!(task.status, Status::Done);
    assert!(task.posted_at.is_some() && task.result.is_none());
    // Audited before and after, with ids only.
    let audit = w.gw.audit.entries();
    let rows: Vec<_> = audit
        .iter()
        .filter(|e| {
            e.connector.as_deref() == Some("schedule") && e.method.as_deref() == Some("run")
        })
        .collect();
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].outcome, rows[1].outcome), ("attempted", "allowed"));
    assert_eq!(rows[0].args_summary["schedule"], id.as_str());
    assert!(!format!("{rows:?}").contains("sailing"));
    // Due again tomorrow, not before.
    let next =
        w.gw.schedules
            .get("ana", &id)
            .await
            .unwrap()
            .next_run_at
            .unwrap();
    assert!(next > due);
    assert_eq!(tick(&w.gw, due + 60).await.ran, 0);
}

#[tokio::test]
async fn nothing_to_report_posts_nothing_and_rings_nobody() {
    let w = world().await;
    let id = approved(&w, "req-1", ferry(), json!({WHERE: MAIN, LOUD: false})).await;
    let notes = w.gw.notifier.sent().len();
    let msgs = threads(&w, "id-ana")[0].1.len();
    // Outside a run it does nothing, and says so.
    let r = call(&w, "ana", "anabot", "nothing", json!({}), None)
        .await
        .unwrap();
    assert_eq!(r["noted"], false);
    let gw = w.gw.clone();
    w.runtime.lock().unwrap().hook = Some(Box::new(move || {
        assert!(gw.runs.of("anabot").is_some(), "a run is in progress");
        assert!(gw.runs.nothing("anabot"));
        assert!(!gw.runs.nothing("benbot"), "another agent has no run");
    }));
    let due =
        w.gw.schedules
            .get("ana", &id)
            .await
            .unwrap()
            .next_run_at
            .unwrap();
    let out = tick(&w.gw, due).await;
    assert_eq!((out.ran, out.posted), (1, 0));
    assert_eq!(threads(&w, "id-ana")[0].1.len(), msgs);
    assert_eq!(w.gw.notifier.sent().len(), notes);
    assert_eq!(
        w.gw.schedules.tasks(&id, 5).await.unwrap()[0].status,
        Status::Nothing
    );
    assert!(w.gw.runs.of("anabot").is_none(), "the run is over");
}

#[tokio::test]
async fn a_live_chat_is_never_made_to_wait_and_a_missed_time_is_skipped() {
    let w = world().await;
    let mut args = ferry();
    args["trigger"] = json!({"every_minutes": 60});
    let id = approved(&w, "req-1", args, json!({WHERE: MAIN, LOUD: false})).await;
    let due =
        w.gw.schedules
            .get("ana", &id)
            .await
            .unwrap()
            .next_run_at
            .unwrap();
    // Someone is waiting for a reply (any agent's chat): the run waits.
    let turn = w.gw.turns.begin("benbot", None);
    assert_eq!(tick(&w.gw, due + 5).await, Tick::default());
    assert!(w.runtime.lock().unwrap().seen.is_empty());
    assert_eq!(
        w.gw.schedules.get("ana", &id).await.unwrap().next_run_at,
        Some(due)
    );
    // Still waiting when its next time has come: skipped, and recorded.
    let out = tick(&w.gw, due + 3600).await;
    assert_eq!((out.ran, out.skipped), (0, 1));
    assert_eq!(
        w.gw.schedules.tasks(&id, 5).await.unwrap()[0].status,
        Status::Skipped
    );
    let next =
        w.gw.schedules
            .get("ana", &id)
            .await
            .unwrap()
            .next_run_at
            .unwrap();
    assert_eq!(next, due + 7200);
    // The chat's reply ends: the next due time runs.
    drop(turn);
    assert_eq!(tick(&w.gw, next).await.ran, 1);
}

#[tokio::test]
async fn failures_in_a_row_pause_a_schedule_and_say_so() {
    let w = world().await;
    let mut args = ferry();
    args["trigger"] = json!({"every_minutes": 60});
    let id = approved(&w, "req-1", args, json!({WHERE: MAIN, LOUD: false})).await;
    w.runtime.lock().unwrap().status = 500;
    let due =
        w.gw.schedules
            .get("ana", &id)
            .await
            .unwrap()
            .next_run_at
            .unwrap();
    let out = tick(&w.gw, due).await;
    assert_eq!((out.ran, out.paused, out.posted), (1, 0, 0));
    let s = w.gw.schedules.get("ana", &id).await.unwrap();
    assert_eq!((s.failures, s.state), (1, State::Active));
    let task = &w.gw.schedules.tasks(&id, 5).await.unwrap()[0];
    assert_eq!(
        (task.status, task.error.as_str()),
        (Status::Failed, "the agent answered 500")
    );
    // The second failure (the test's limit) pauses it.
    let out = tick(&w.gw, s.next_run_at.unwrap()).await;
    assert_eq!((out.ran, out.paused), (1, 1));
    let s = w.gw.schedules.get("ana", &id).await.unwrap();
    assert_eq!(
        (s.state, s.paused_why.as_str(), s.next_run_at),
        (State::Paused, "failures", None)
    );
    let t = threads(&w, "id-ana");
    assert!(
        t[0].1
            .last()
            .unwrap()
            .contains("paused: its last 2 runs failed")
    );
    let n = w.gw.notifier.sent().last().unwrap().clone();
    assert_eq!(n.title, "A schedule was paused");
    assert!(!n.message.contains("Ferry"));
    // A paused schedule doesn't run.
    w.runtime.lock().unwrap().status = 200;
    assert_eq!(tick(&w.gw, due + 86_400).await.ran, 0);
    // A failed run's audit row says so, with no content.
    let failed =
        w.gw.audit
            .entries()
            .into_iter()
            .filter(|e| e.outcome == "failed")
            .count();
    assert_eq!(failed, 2);
}

#[tokio::test]
async fn a_result_waits_while_open_webui_is_down_and_arrives_in_order() {
    let w = world().await;
    let mut args = ferry();
    args["trigger"] = json!({"every_minutes": 60});
    let id = approved(&w, "req-1", args, json!({WHERE: MAIN, LOUD: false})).await;
    let due =
        w.gw.schedules
            .get("ana", &id)
            .await
            .unwrap()
            .next_run_at
            .unwrap();
    w.webui.lock().unwrap().down = Some(503);
    w.runtime.lock().unwrap().reply = "first".into();
    assert_eq!(tick(&w.gw, due).await.posted, 0);
    w.runtime.lock().unwrap().reply = "second".into();
    assert_eq!(tick(&w.gw, due + 3600).await.posted, 0);
    let waiting = w.gw.schedules.unposted().await.unwrap();
    assert_eq!(waiting.len(), 2, "kept, not dropped");
    assert_eq!(
        w.gw.notifier.sent().len(),
        0,
        "no notice for what isn't there yet"
    );
    // Open WebUI is back: both arrive, the older first.
    w.webui.lock().unwrap().down = None;
    assert_eq!(tick(&w.gw, due + 3601).await.posted, 2);
    let t = threads(&w, "id-ana");
    let n = t[0].1.len();
    assert!(t[0].1[n - 2].ends_with("first") && t[0].1[n - 1].ends_with("second"));
    assert_eq!(w.gw.schedules.unposted().await.unwrap(), vec![]);
}

#[tokio::test]
async fn a_deleted_chat_moves_the_schedule_to_the_main_chat() {
    let w = world().await;
    let post = crate::webui_chats::Post {
        content: "check the ferry".into(),
        model: "anabot".into(),
        embeds: vec![],
    };
    let chat =
        w.gw.webui
            .create("key-ana", "Ferry talk", &post, 1)
            .await
            .unwrap();
    let id = approved(
        &w,
        "req-1",
        ferry(),
        json!({WHERE: format!("{CHAT_PREFIX}{chat}")}),
    )
    .await;
    w.webui.lock().unwrap().chats.remove(&chat);
    let due =
        w.gw.schedules
            .get("ana", &id)
            .await
            .unwrap()
            .next_run_at
            .unwrap();
    assert_eq!(tick(&w.gw, due).await.posted, 1);
    assert_eq!(
        w.gw.schedules.get("ana", &id).await.unwrap().chat_id,
        "",
        "the main chat from now on"
    );
    let t = threads(&w, "id-ana");
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].0, "anabot");
    let last = t[0].1.last().unwrap();
    assert!(last.contains("Three sailings") && last.contains("was deleted, so it posts here now"));
    // A deleted main chat is made again.
    w.webui.lock().unwrap().chats.clear();
    let s = w.gw.schedules.get("ana", &id).await.unwrap();
    run::note(&w.gw, &s, "hello again").await.unwrap();
    let t = threads(&w, "id-ana");
    assert_eq!(t.len(), 1);
    assert!(t[0].1.last().unwrap().ends_with("hello again"));
}

#[tokio::test]
async fn an_agent_lists_and_cancels_only_its_owners_schedules() {
    let w = world().await;
    let id = approved(&w, "req-1", ferry(), json!({WHERE: MAIN, LOUD: false})).await;
    let r = call(&w, "ana", "anabot", "list", json!({}), None)
        .await
        .unwrap();
    let all = r["schedules"].as_array().unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0]["id"], id.as_str());
    assert_eq!(all[0]["runs"], "every day at 07:00");
    assert_eq!(all[0]["state"], "active");
    // Ben's agent sees none of it, and can't cancel it.
    let r = call(&w, "ben", "benbot", "list", json!({}), None)
        .await
        .unwrap();
    assert_eq!(r["schedules"], json!([]));
    let e = call(&w, "ben", "benbot", "cancel", json!({"id": id}), None)
        .await
        .unwrap_err();
    assert_eq!(e, "no such schedule");
    let e = call(&w, "ana", "anabot", "cancel", json!({"id": "nope"}), None)
        .await
        .unwrap_err();
    assert_eq!(
        e, "no such schedule",
        "the same answer as for someone else's"
    );
    assert_eq!(
        w.gw.schedules.get("ana", &id).await.unwrap().state,
        State::Active
    );
    // Its owner's agent cancels it, with no approval; it never runs again.
    let r = call(&w, "ana", "anabot", "cancel", json!({"id": id}), None)
        .await
        .unwrap();
    assert_eq!(r["state"], "cancelled");
    let s = w.gw.schedules.get("ana", &id).await.unwrap();
    assert_eq!((s.state, s.ended_by.as_str()), (State::Cancelled, "agent"));
    assert!(
        threads(&w, "id-ana")[0]
            .1
            .last()
            .unwrap()
            .contains("cancelled")
    );
    assert_eq!(tick(&w.gw, u64::MAX / 4).await.ran, 0);
    let e = call(&w, "ana", "anabot", "cancel", json!({"id": id}), None)
        .await
        .unwrap_err();
    assert_eq!(e, "the schedule has ended");
    assert_eq!(
        call(&w, "ana", "anabot", "list", json!({}), None)
            .await
            .unwrap()["schedules"],
        json!([])
    );
    // The connector's declarations.
    use sesh_core::Effect;
    let effects = ScheduleConnector.effects();
    assert!(effects.contains(&("schedule", "propose", Effect::Change)));
    assert!(effects.contains(&("schedule", "list", Effect::Read)));
    let row = crate::policy::row_for(ScheduleConnector.policies(), "schedule", "propose").unwrap();
    assert!(!row.standing, "no standing rule is offered or honoured");
    assert!(ScheduleConnector.reaches_owner_data());
}

#[tokio::test]
async fn an_approval_asked_in_a_run_becomes_a_card_and_its_outcome_is_posted_later() {
    let w = world().await;
    let id = approved(&w, "req-1", ferry(), json!({WHERE: MAIN, LOUD: false})).await;
    // During the run the agent makes a gated call: a pending request.
    let gw = w.gw.clone();
    let made = Arc::new(Mutex::new(String::new()));
    let made2 = made.clone();
    w.runtime.lock().unwrap().hook = Some(Box::new(move || {
        let mut r = crate::approvals::Request::pending(
            "run-req".into(),
            "anabot",
            "testgate",
            "act",
            crate::approvals::now(),
        );
        r.expires_at = crate::approvals::now() + 900;
        r.fields = Some(json!([]));
        r.args = Some(json!({"note": "x"}));
        let gw2 = gw.clone();
        *made2.lock().unwrap() = r.id.clone();
        let _ = gw2.asked.send(("anabot".into(), r.id.clone()));
        tokio::spawn(async move { gw2.approvals.insert(&r).await.unwrap() });
    }));
    let due =
        w.gw.schedules
            .get("ana", &id)
            .await
            .unwrap()
            .next_run_at
            .unwrap();
    let out = tick(&w.gw, due).await;
    assert_eq!((out.ran, out.posted), (1, 1));
    // The result carries a card for the request, bound to ana's account.
    let card = {
        let s = w.webui.lock().unwrap();
        let chat = s.chats.values().next().unwrap();
        let m = &chat.messages[chat.current.as_ref().unwrap()];
        let embeds = m["embeds"].as_array().unwrap().clone();
        assert_eq!(embeds.len(), 1);
        embeds[0].as_str().unwrap().to_string()
    };
    let (path, secret) = card.split_once('#').unwrap();
    let card_id = path.rsplit('/').next().unwrap();
    let c =
        w.gw.cards
            .check(card_id, secret, Duration::ZERO)
            .expect("lasts as long as the request");
    assert_eq!(
        (c.request.as_str(), c.agent.as_str(), c.webui_user.as_str()),
        ("run-req", "anabot", "id-ana")
    );
    assert_eq!(
        w.gw.schedules.tasks(&id, 1).await.unwrap()[0].requests,
        vec!["run-req".to_string()]
    );
    // Undecided: nothing more is said.
    let msgs = threads(&w, "id-ana")[0].1.len();
    tick(&w.gw, due + 60).await;
    assert_eq!(threads(&w, "id-ana")[0].1.len(), msgs);
    // The person denies it later: the gateway says so in the chat, once.
    w.gw.approvals
        .transition(
            "run-req",
            "pending",
            "denied",
            Some("denied by the person"),
            crate::approvals::now(),
        )
        .await
        .unwrap();
    tick(&w.gw, due + 120).await;
    tick(&w.gw, due + 180).await;
    let t = threads(&w, "id-ana");
    assert_eq!(t[0].1.len(), msgs + 1);
    assert_eq!(
        t[0].1.last().unwrap(),
        "**sesh** · Ferry sailings\n\nYou denied testgate.act; nothing was done."
    );
    assert_eq!(
        w.gw.schedules.tasks(&id, 1).await.unwrap()[0].requests,
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn a_run_past_its_time_limit_is_posted_as_cut_short() {
    let w = world().await;
    let id = approved(&w, "req-1", ferry(), json!({WHERE: MAIN, LOUD: false})).await;
    let mut gw = Arc::try_unwrap(w.gw).ok().expect("one owner");
    gw.settings.schedules.run_secs = 1;
    let w = World {
        gw: Arc::new(gw),
        webui: w.webui,
        runtime: w.runtime,
    };
    w.runtime.lock().unwrap().delay = Duration::from_secs(5);
    let due =
        w.gw.schedules
            .get("ana", &id)
            .await
            .unwrap()
            .next_run_at
            .unwrap();
    let out = tick(&w.gw, due).await;
    assert_eq!((out.ran, out.posted), (1, 1));
    assert_eq!(
        w.gw.schedules.tasks(&id, 1).await.unwrap()[0].status,
        Status::CutShort
    );
    let last = threads(&w, "id-ana")[0].1.last().unwrap().clone();
    assert!(last.contains("reached its time limit"), "{last}");
    // Not a failure: the schedule goes on.
    assert_eq!(w.gw.schedules.get("ana", &id).await.unwrap().failures, 0);
}

#[tokio::test]
async fn a_schedule_ends_on_its_date_and_pauses_when_it_can_no_longer_run() {
    let w = world().await;
    let id = approved(&w, "req-1", ferry(), json!({WHERE: MAIN, LOUD: false})).await;
    let s = w.gw.schedules.get("ana", &id).await.unwrap();
    let out = tick(&w.gw, s.ends_at).await;
    assert_eq!((out.ended, out.ran), (1, 0));
    let s = w.gw.schedules.get("ana", &id).await.unwrap();
    assert_eq!((s.state, s.ended_by.as_str()), (State::Ended, "date"));
    assert!(
        threads(&w, "id-ana")[0]
            .1
            .last()
            .unwrap()
            .contains("reached its end date")
    );

    // The agent loses the connector: its schedule pauses, with the reason.
    let id = approved(&w, "req-2", ferry(), json!({WHERE: MAIN, LOUD: false})).await;
    let mut gw = Arc::try_unwrap(w.gw).ok().expect("one owner");
    let mut agents = gw.agents.all();
    agents[0].connectors.retain(|c| c != "schedule");
    gw.agents = crate::Agents::fixed(sesh_core::AgentsFile { agents });
    let w = World {
        gw: Arc::new(gw),
        webui: w.webui,
        runtime: w.runtime,
    };
    let due =
        w.gw.schedules
            .get("ana", &id)
            .await
            .unwrap()
            .next_run_at
            .unwrap();
    let out = tick(&w.gw, due).await;
    assert_eq!((out.paused, out.ran), (1, 0));
    let s = w.gw.schedules.get("ana", &id).await.unwrap();
    assert_eq!(
        (s.state, s.paused_why.as_str()),
        (State::Paused, "agent_gone")
    );
    assert!(
        w.runtime.lock().unwrap().seen.is_empty(),
        "never with a scope it lost"
    );
    assert_eq!(run::blocked(&w.gw, &s), Some(PausedWhy::AgentGone));
}

#[tokio::test]
async fn the_operator_runs_a_schedule_now_without_moving_its_time() {
    let w = world().await;
    let id = approved(&w, "req-1", ferry(), json!({WHERE: MAIN, LOUD: false})).await;
    let before = w.gw.schedules.get("ana", &id).await.unwrap();
    let t = run_now(&w.gw, "ana", &id).await.unwrap();
    assert_eq!(t.status, Status::Done);
    assert!(t.posted_at.is_some());
    assert_eq!(
        w.gw.schedules.get("ana", &id).await.unwrap().next_run_at,
        before.next_run_at
    );
    assert!(
        threads(&w, "id-ana")[0]
            .1
            .last()
            .unwrap()
            .contains("Three sailings")
    );
    // Not someone else's, and not one that has ended.
    assert_eq!(
        run_now(&w.gw, "ben", &id).await.unwrap_err(),
        "no such schedule"
    );
    w.gw.schedules
        .change("ana", &id, Change::Cancel(EndedBy::Operator))
        .await
        .unwrap();
    assert_eq!(
        run_now(&w.gw, "ana", &id).await.unwrap_err(),
        "the schedule has ended"
    );
}

#[tokio::test]
async fn the_operator_lists_and_acts_on_one_owners_schedules_and_it_is_audited() {
    // contracts/pages-and-cli.md, "Admin API".
    let w = world().await;
    let id = approved(&w, "req-1", ferry(), json!({WHERE: MAIN, LOUD: false})).await;
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let app = crate::pages::admin_router(w.gw.clone());
    tokio::spawn(async move { axum::serve(l, app).await });
    let http = reqwest::Client::new();
    let get = |path: &str, token: &str| {
        let r = http.get(format!("{url}{path}")).bearer_auth(token).send();
        async move {
            let r = r.await.unwrap();
            (
                r.status().as_u16(),
                r.json::<Value>().await.unwrap_or(Value::Null),
            )
        }
    };
    let act = |action: &str, owner: &str, id: &str| {
        let r = http
            .post(format!("{url}/admin/schedules/{action}"))
            .bearer_auth("admin-token")
            .json(&json!({"owner": owner, "id": id}))
            .send();
        async move {
            let r = r.await.unwrap();
            (
                r.status().as_u16(),
                r.json::<Value>().await.unwrap_or(Value::Null),
            )
        }
    };
    // Only with the admin token; an agent's token is refused.
    assert_eq!(get("/admin/schedules?owner=ana", "tok-anabot").await.0, 403);
    assert_eq!(get("/admin/schedules?owner=ana", "wrong").await.0, 401);
    let (s, v) = get("/admin/schedules?owner=ana", "admin-token").await;
    assert_eq!(s, 200);
    assert_eq!(v["schedules"][0]["id"], id.as_str());
    assert_eq!(v["schedules"][0]["runs"], "every day at 07:00");
    assert_eq!(v["schedules"][0]["main_chat"], true);
    assert_eq!(
        get("/admin/schedules?owner=ben", "admin-token").await.1["schedules"],
        json!([])
    );
    assert_eq!(
        get("/admin/schedules?owner=nobody", "admin-token").await.0,
        404
    );

    // Each action is for the named owner's schedule only.
    assert_eq!(act("pause", "ben", &id).await.0, 404);
    let (s, v) = act("pause", "ana", &id).await;
    assert_eq!((s, v["schedule"]["state"].as_str()), (200, Some("paused")));
    assert_eq!(v["schedule"]["paused_why"], "operator");
    assert_eq!(act("pause", "ana", &id).await.0, 409, "already paused");
    let (s, v) = act("resume", "ana", &id).await;
    assert_eq!((s, v["schedule"]["state"].as_str()), (200, Some("active")));
    assert!(v["schedule"]["next_run"].as_u64().unwrap() > crate::approvals::now());
    let before = w.gw.schedules.get("ana", &id).await.unwrap().ends_at;
    assert_eq!(act("extend", "ana", &id).await.0, 200);
    let after = w.gw.schedules.get("ana", &id).await.unwrap().ends_at;
    assert!(after >= before, "never past the limit, never earlier");
    let (s, v) = act("run", "ana", &id).await;
    assert_eq!(
        (
            s,
            v["task"]["status"].as_str(),
            v["task"]["posted"].as_bool()
        ),
        (200, Some("done"), Some(true))
    );
    assert_eq!(act("run", "ben", &id).await.0, 404);
    assert_eq!(act("explode", "ana", &id).await.0, 404);
    let (s, v) = act("cancel", "ana", &id).await;
    assert_eq!(
        (s, v["schedule"]["state"].as_str()),
        (200, Some("cancelled"))
    );
    assert_eq!(act("run", "ana", &id).await.0, 409, "ended");
    assert_eq!(
        w.gw.schedules.get("ana", &id).await.unwrap().ended_by,
        "operator"
    );
    // The person is told in the chat; the audit names the operator.
    let t = threads(&w, "id-ana");
    assert!(t[0].1.iter().any(|m| m.contains("paused by the operator")));
    assert!(t[0].1.last().unwrap().contains("cancelled by the operator"));
    let ops: Vec<String> =
        w.gw.audit
            .entries()
            .into_iter()
            .filter(|e| e.agent == "operator")
            .filter_map(|e| e.reason)
            .collect();
    for want in ["pause", "resume", "extend", "run now", "cancel"] {
        assert!(
            ops.iter().any(|r| r == &format!("schedule {id} {want}")),
            "{want}: {ops:?}"
        );
    }
    assert!(!format!("{ops:?}").contains("sailing"));

    // The doctor's view: no request text, and each owner's key state.
    let id2 = approved(&w, "req-2", ferry(), json!({WHERE: MAIN, LOUD: false})).await;
    w.gw.schedules
        .change("ana", &id2, Change::Pause(PausedWhy::Failures))
        .await
        .unwrap();
    let (s, v) = get("/admin/schedules/status", "admin-token").await;
    assert_eq!(s, 200);
    assert_eq!(
        v["paused"],
        json!([{"owner": "ana", "id": id2, "why": "failures"}])
    );
    assert_eq!(v["chat_keys"], json!([{"owner": "ana", "state": "ok"}]));
    assert_eq!(v["time_zone"], "Europe/Oslo");
    assert!(!v.to_string().contains("sailing"));
    w.webui.lock().unwrap().keys.remove("key-ana");
    let (_, v) = get("/admin/schedules/status", "admin-token").await;
    assert_eq!(v["chat_keys"][0]["state"], "refused");
}

#[test]
fn the_declared_arguments_accept_every_trigger_the_gateway_reads() {
    // The validator refuses any field a schema doesn't declare, so the
    // schema must name each of the trigger's.
    let d = crate::connectors::schedule::descriptor();
    let schema = &d.methods["propose"].input;
    let with = |trigger: Value| {
        let mut a = ferry();
        a["trigger"] = trigger;
        crate::schema::validate(schema, &a)
    };
    for ok in [
        json!({"every_minutes": 240}),
        json!({"at": "07:00"}),
        json!({"at": "07:00", "days": ["mon", "fri"]}),
        json!({"watch": "https://parcels.example/t/1", "every_minutes": 60}),
    ] {
        assert_eq!(with(ok.clone()), Ok(()), "{ok}");
        // And whatever the schema lets through, the gateway reads again.
        assert!(Trigger::parse(&ok, 30).is_ok() || ok.get("watch").is_some());
    }
    for bad in [
        json!({"at": "07:00", "days": ["monday"]}),
        json!({"every_minutes": "60"}),
        json!({"cron": "* * * * *"}),
    ] {
        assert!(with(bad.clone()).is_err(), "{bad}");
    }
    let mut full = ferry();
    full["ends"] = json!("2027-01-31");
    full["loud"] = json!(true);
    assert_eq!(crate::schema::validate(schema, &full), Ok(()));
    for m in ["list", "nothing"] {
        assert_eq!(
            crate::schema::validate(&d.methods[m].input, &json!({})),
            Ok(())
        );
    }
    assert_eq!(
        crate::schema::validate(&d.methods["cancel"].input, &json!({"id": "s1"})),
        Ok(())
    );
}

#[test]
fn the_audit_log_keeps_nothing_a_person_wrote_in_a_proposal() {
    // FR-032, ADR 0016: lengths only, for the name as for the request.
    let mut args = ferry();
    args["trigger"] =
        json!({"watch": "https://parcels.example/track/SECRET123", "every_minutes": 240});
    args["ends"] = json!("2027-01-31");
    let logged = crate::redact::summarize(&args).to_string();
    for private in ["Ferry", "sailings", "parcels.example", "SECRET123"] {
        assert!(!logged.contains(private), "{private} in {logged}");
    }
    assert!(logged.contains("\"title\":\"(14 chars)\""), "{logged}");
    assert!(
        logged.contains("\"every_minutes\":240"),
        "how often is not content: {logged}"
    );
    // `name` would have been kept as it is: that is why it isn't used.
    assert!(
        crate::redact::VERBATIM.contains(&"name") && !crate::redact::VERBATIM.contains(&"title")
    );
    let d = crate::connectors::schedule::descriptor();
    assert!(
        d.methods["propose"].input["properties"]
            .get("name")
            .is_none()
    );
}
