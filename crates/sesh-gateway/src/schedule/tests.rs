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

pub(crate) type Hook = Box<dyn Fn() + Send + Sync>;

/// What the fake runtime does with a turn.
#[derive(Default)]
pub(crate) struct Runtime {
    /// (authorization, body) of every turn.
    pub(crate) seen: Vec<(String, Value)>,
    pub(crate) reply: String,
    pub(crate) status: u16,
    pub(crate) delay: Duration,
    /// Run during the turn, as the agent's own calls would.
    pub(crate) hook: Option<Hook>,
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

pub(crate) struct World {
    pub(crate) gw: Arc<Gateway>,
    pub(crate) webui: webui::St,
    pub(crate) runtime: Arc<Mutex<Runtime>>,
}

/// ana (linked, with a chat key) owns `anabot`, which has a runtime and
/// the `schedule` and `task` connectors; ben owns `benbot`.
pub(crate) async fn world() -> World {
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
        connectors: vec!["schedule".into(), "testgate".into(), "task".into()],
        runtime: Some("agents-sdk".into()),
        display_name: None,
        persona: None,
    };
    // anabot also has a browser, so it can watch a page.
    let mut ana = agent("anabot", "ana");
    ana.connectors.push("browser".into());
    gw.agents = crate::Agents::fixed(sesh_core::AgentsFile {
        agents: vec![ana, agent("benbot", "ben")],
    });
    let user = |n: &str| sesh_core::User {
        name: n.into(),
        topic: format!("{n}-topic"),
        email: None,
        webui_id: Some(format!("id-{n}")),
        home: None,
        language: None,
        units: None,
        dates: None,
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

pub(crate) fn scope(owner: &str) -> Scope {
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

pub(crate) fn threads(w: &World, user: &str) -> Vec<(String, Vec<String>)> {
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
                json!({"watch": "http://192.168.1.10/status", "every_minutes": 60}),
            ),
            "isn't on the public internet",
        ),
        (
            with(
                "trigger",
                json!({"watch": "ftp://203.0.113.9/status", "every_minutes": 60}),
            ),
            "plain http or https",
        ),
        (
            with(
                "trigger",
                json!({"watch": "https://u:p@203.0.113.9/", "every_minutes": 60}),
            ),
            "plain http or https",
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
            display_name: None,
            persona: None,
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
    // Named as ana knows it: the display name, then the id (specs/034
    // follow-up, specs/024 FR-003).
    assert_eq!(read[2], ("Run by".to_string(), json!("sesh (anabot)")));
    // specs/032: "Runs", "Until" and the quiet-hours choice say these
    // in the gateway's words, so the summary doesn't point at them.
    assert_eq!(a.restated, ["trigger", "ends", "loud"]);
    let json = crate::approvals::fields::choices_to_json(&a.choices);
    assert_eq!(json[0]["key"], WHERE);
    assert_eq!(
        json[0]["options"],
        json!([{"value": MAIN, "label": "My main chat with sesh"}])
    );
    assert_eq!(
        json[1],
        json!({"key": LOUD, "label": "It may notify me during quiet hours",
        "kind": "flag", "value": true, "suggested": true})
    );

    // Asked during a turn in one of ana's stored chats: "this chat" is
    // offered, and comes first.
    let post = crate::webui_chats::Post {
        content: "hi".into(),
        model: "anabot".into(),
        embeds: vec![],
        files: vec![],
        moves: None,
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
    // Named by the agent's display name, sesh by default (specs/024).
    assert_eq!(t[0].0, "sesh");
    assert!(t[0].1[0].contains("main chat with sesh"));
    assert!(t[0].1[1].starts_with("**sesh** · Ferry sailings\n\nThis schedule is approved."));
    assert!(t[0].1[1].contains("Tell me today's first three sailings."));
    assert!(t[0].1[1].contains("every day at 07:00"));
    // Who is asked: as the approval named it (specs/034 FR-015).
    assert!(
        t[0].1[1].contains("**Each time, sesh (anabot) is asked:**"),
        "{}",
        t[0].1[1]
    );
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
        files: vec![],
        moves: None,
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

/// Each message of ana's one chat with the agent, in order: its text and
/// its schedules cards.
fn cards_by_message(w: &World) -> Vec<(String, Vec<String>)> {
    let s = w.webui.lock().unwrap();
    let chat = s.chats.values().next().unwrap();
    chat.thread()
        .into_iter()
        .map(|text| {
            let m = chat
                .messages
                .values()
                .find(|m| m["content"] == text.as_str())
                .unwrap();
            let cards = m["embeds"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| e.as_str())
                .filter(|e| e.contains("/schedules-card/"))
                .map(String::from)
                .collect();
            (text, cards)
        })
        .collect()
}

#[tokio::test]
async fn consecutive_posts_about_a_schedule_carry_its_card_once() {
    // specs/034 FR-017: the card moves to the newest of the gateway's
    // posts about the schedule while nothing else is between them.
    let w = world().await;
    let id = approved(&w, "req-1", ferry(), json!({WHERE: MAIN, LOUD: false})).await;
    let mark = format!("?s={id}#");
    let first = cards_by_message(&w);
    let opening = first.last().unwrap();
    assert!(opening.0.contains("This schedule is approved."));
    assert_eq!(opening.1.len(), 1, "{first:?}");
    let due = |w: &World| {
        let id = id.clone();
        let gw = w.gw.clone();
        async move {
            gw.schedules
                .get("ana", &id)
                .await
                .unwrap()
                .next_run_at
                .unwrap()
        }
    };
    let at = due(&w).await;
    assert_eq!(tick(&w.gw, at).await.posted, 1);
    let after = cards_by_message(&w);
    let n = after.len();
    assert!(
        after[n - 2].1.is_empty(),
        "moved off the opening: {after:?}"
    );
    assert_eq!(after[n - 1].1.len(), 1, "{after:?}");
    assert!(after[n - 1].1[0].contains(&mark));
    // A note right under the result takes it from there.
    let s = w.gw.schedules.get("ana", &id).await.unwrap();
    run::note(&w.gw, &s, "a note").await.unwrap();
    let after = cards_by_message(&w);
    let n = after.len();
    assert!(after[n - 2].1.is_empty(), "{after:?}");
    assert_eq!(after[n - 1].1.len(), 1, "{after:?}");
    // Once the person has written, the next post brings its own and the
    // one above stays.
    {
        let mut st = w.webui.lock().unwrap();
        let chat = st.chats.keys().next().unwrap().clone();
        st.person_says(&chat, "thanks");
    }
    run::note(&w.gw, &s, "another note").await.unwrap();
    let after = cards_by_message(&w);
    let n = after.len();
    assert_eq!(
        after[n - 3].1.len(),
        1,
        "kept above the person's: {after:?}"
    );
    assert_eq!(after[n - 1].1.len(), 1, "{after:?}");
    // Every message has at most one schedules card.
    assert!(after.iter().all(|(_, c)| c.len() <= 1), "{after:?}");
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
    // The identity block comes first, saying nobody is there (specs/024).
    let block = body["messages"][0]["content"].as_str().unwrap();
    assert_eq!(body["messages"][0]["role"], "system");
    assert!(block.starts_with("You are sesh, ") && block.contains("This is a scheduled run."));
    assert_eq!(
        body["messages"][1],
        json!({"role": "system", "content": run::SYSTEM})
    );
    assert_eq!(
        body["messages"][2],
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
        // What the runtime tried to embed is dropped; the gateway's
        // card for this schedule is all there is (specs/034 FR-011).
        let embeds = m["embeds"].as_array().expect("the schedules card");
        assert_eq!(embeds.len(), 1, "{embeds:?}");
        let card = embeds[0].as_str().unwrap();
        assert!(
            card.starts_with("http://")
                && card.contains("/schedules-card/")
                && card.contains(&format!("?s={id}#")),
            "{card}"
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
        files: vec![],
        moves: None,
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
    assert_eq!(t[0].0, "sesh");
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
async fn show_adds_the_schedules_card_only_in_a_chat_with_the_person() {
    // specs/034 US2, FR-013: a read that says nothing about any schedule.
    let w = world().await;
    let id = approved(&w, "req-1", ferry(), json!({WHERE: MAIN, LOUD: false})).await;
    let show = || call(&w, "ana", "anabot", "show", json!({}), None);
    // Nobody is in the chat.
    let why = show().await.unwrap_err();
    assert!(why.contains("only in a chat with the person"), "{why}");
    assert!(w.gw.turns.take_cards("anabot").is_empty());
    let turn = w.gw.turns.begin("anabot", None);
    // A scheduled run or a task's piece can't open a card.
    w.gw.runs.begin("anabot", &id, "t");
    assert!(show().await.is_err());
    w.gw.runs.end("anabot");
    assert!(w.gw.turns.take_cards("anabot").is_empty());
    // A task of ana's, and one of another person's.
    let task = crate::task::store::tests::sample("ana", "task-1");
    w.gw.tasks.insert(&task, 10).await.unwrap();
    let other = crate::task::store::tests::sample("ben", "task-2");
    w.gw.tasks.insert(&other, 10).await.unwrap();
    let out = show().await.unwrap();
    // specs/035 FR-001: the agent is given what the card shows: each
    // schedule's id, name, state and next run, each task's id, title and
    // state, the owner's alone, as data.
    assert_eq!(out["shown"], true);
    assert_eq!(out["note"], crate::relay::lines::SHOWN);
    assert_eq!(out["left_out"], 0);
    let rows = crate::connectors::summary_rows(&out);
    let s = &rows["schedules"][0];
    assert_eq!(rows["schedules"].as_array().unwrap().len(), 1, "{rows}");
    assert_eq!(
        (&s["id"], &s["name"], &s["state"]),
        (&json!(id), &json!("Ferry sailings"), &json!("active"))
    );
    assert!(s["next_run"].as_str().is_some_and(|t| !t.is_empty()), "{s}");
    assert_eq!(
        rows["tasks"],
        json!([{"id": "task-1", "title": "Crossings", "state": task.state.as_str()}])
    );
    let text = out["summary"].as_str().unwrap();
    assert!(text.starts_with(crate::mcp::UNTRUSTED_HEADER));
    assert!(
        !text.contains("first three sailings") && !text.contains("Compare them"),
        "the card's rows show no request: {text}"
    );
    assert_eq!(show().await.unwrap(), out);
    let cards = w.gw.turns.take_cards("anabot");
    assert_eq!(cards.len(), 1, "once a turn: {cards:?}");
    let (path, secret) = cards[0].split_once('#').unwrap();
    assert!(
        path.contains("/schedules-card/") && !path.contains('?') && !secret.is_empty(),
        "{path}"
    );
    // The card opens ana's own schedules.
    let grant = path.rsplit('/').next().unwrap();
    assert_eq!(
        w.gw.schedules
            .grant_owner(grant, secret, crate::approvals::now())
            .await
            .unwrap()
            .as_deref(),
        Some("ana")
    );
    drop(turn);
    use crate::connectors::Connector;
    assert!(
        ScheduleConnector
            .effects()
            .contains(&("schedule", "show", sesh_core::Effect::Read))
    );
    assert!(!ScheduleConnector.may_ask("show"));
    let d = crate::connectors::schedule::descriptor();
    assert!(d.methods.contains_key("show"), "offered to agents");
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
        // The approval's card, then the schedules card (specs/034).
        assert_eq!(embeds.len(), 2, "{embeds:?}");
        assert!(embeds[1].as_str().unwrap().contains(&format!("?s={id}#")));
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

/// A page ana's agent may watch: a public address, by number, so no name
/// is looked up in a test.
const PAGE: &str = "https://93.184.216.34/track/1";

fn watch() -> Value {
    json!({"title": "Parcel", "request": "Tell me when the parcel's status changes.",
           "trigger": {"watch": PAGE, "every_minutes": 60}})
}

#[tokio::test]
async fn a_page_watch_needs_a_browser_and_shows_its_address_in_the_gateways_words() {
    let w = world().await;
    assert_eq!(precheck(&w, "ana", "anabot", watch()).await, Ok(()));
    // benbot has no browser: the gateway couldn't read the page as it does.
    let e = precheck(&w, "ben", "benbot", watch()).await.unwrap_err();
    assert!(e.contains("needs the browser connector"), "{e}");
    let s = scope("ana");
    let creds = BTreeMap::new();
    let args = watch();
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
    let a = ScheduleConnector.asked(&w.gw, &cx).await.unwrap().unwrap();
    assert_eq!(a.read[0].label, "Watches this page");
    assert_eq!(a.read[0].value, json!(PAGE));
    assert_eq!(a.read[0].kind, sesh_core::FieldKind::Address);
    assert_eq!(
        a.read[1].value,
        json!("checks the page every hour, and runs when it changes")
    );
}

#[tokio::test]
async fn an_unchanged_page_costs_no_run_and_a_changed_one_runs_once() {
    // research R7, SC-005.
    let w = world().await;
    let id = approved(&w, "req-1", watch(), json!({WHERE: MAIN, LOUD: false})).await;
    let due = |w: &World| {
        let (gw, id) = (w.gw.clone(), id.clone());
        async move {
            gw.schedules
                .get("ana", &id)
                .await
                .unwrap()
                .next_run_at
                .unwrap()
        }
    };
    let msgs = threads(&w, "id-ana")[0].1.len();
    w.gw.pages.set(PAGE, Ok("Status: In transit"));
    // The first check records the page and runs nothing.
    let out = tick(&w.gw, due(&w).await).await;
    assert_eq!((out.checked, out.ran, out.posted), (1, 0, 0));
    let s = w.gw.schedules.get("ana", &id).await.unwrap();
    assert_eq!(s.page_digest, watch::digest("Status: In transit"));
    assert_eq!(s.page_digest.len(), 64, "a digest, never the text");
    // The same text, even reflowed: checks only.
    w.gw.pages.set(PAGE, Ok("Status:   In transit\n"));
    for _ in 0..100 {
        let out = tick(&w.gw, due(&w).await).await;
        assert_eq!((out.checked, out.ran), (1, 0));
    }
    assert!(
        w.runtime.lock().unwrap().seen.is_empty(),
        "100 checks, no model call"
    );
    assert_eq!(threads(&w, "id-ana")[0].1.len(), msgs, "and nothing posted");
    assert_eq!(w.gw.notifier.sent().len(), 0);
    let tasks = w.gw.schedules.tasks(&id, 3).await.unwrap();
    assert!(
        tasks
            .iter()
            .all(|t| t.kind == store::Kind::Check && t.status == Status::Done)
    );
    // The text changes: one run, posted, and the new page is remembered.
    w.gw.pages.set(PAGE, Ok("Status: Out for delivery"));
    w.runtime.lock().unwrap().reply = "It is out for delivery.".into();
    let out = tick(&w.gw, due(&w).await).await;
    assert_eq!((out.checked, out.ran, out.posted), (0, 1, 1));
    assert_eq!(w.runtime.lock().unwrap().seen.len(), 1);
    assert!(
        threads(&w, "id-ana")[0]
            .1
            .last()
            .unwrap()
            .ends_with("It is out for delivery.")
    );
    assert_eq!(
        w.gw.schedules.get("ana", &id).await.unwrap().page_digest,
        watch::digest("Status: Out for delivery")
    );
    let out = tick(&w.gw, due(&w).await).await;
    assert_eq!(
        (out.checked, out.ran),
        (1, 0),
        "the new text is now the known one"
    );
}

#[tokio::test]
async fn a_page_that_cant_be_read_pauses_the_watch_and_a_failed_run_is_tried_again() {
    let w = world().await;
    let id = approved(&w, "req-1", watch(), json!({WHERE: MAIN, LOUD: false})).await;
    let due = |w: &World| {
        let (gw, id) = (w.gw.clone(), id.clone());
        async move {
            gw.schedules
                .get("ana", &id)
                .await
                .unwrap()
                .next_run_at
                .unwrap()
        }
    };
    w.gw.pages.set(PAGE, Ok("one"));
    tick(&w.gw, due(&w).await).await;
    // The page changed, but the run failed: the old page stays the known
    // one, so the next check finds the change again.
    w.gw.pages.set(PAGE, Ok("two"));
    w.runtime.lock().unwrap().status = 500;
    let out = tick(&w.gw, due(&w).await).await;
    assert_eq!((out.ran, out.posted), (1, 0));
    let s = w.gw.schedules.get("ana", &id).await.unwrap();
    assert_eq!(
        (s.page_digest.clone(), s.failures),
        (watch::digest("one"), 1)
    );
    w.runtime.lock().unwrap().status = 200;
    let out = tick(&w.gw, due(&w).await).await;
    assert_eq!((out.ran, out.posted), (1, 1));
    let s = w.gw.schedules.get("ana", &id).await.unwrap();
    assert_eq!(
        (s.page_digest.clone(), s.failures),
        (watch::digest("two"), 0)
    );
    // The page stops loading (or now resolves to the home network, which
    // the browser's proxy refuses): failures, then a pause that says why.
    w.gw.pages.set(PAGE, Err("the page didn't load"));
    let out = tick(&w.gw, due(&w).await).await;
    assert_eq!((out.checked, out.paused), (1, 0));
    let t = &w.gw.schedules.tasks(&id, 1).await.unwrap()[0];
    assert_eq!(
        (t.status, t.error.as_str()),
        (Status::Failed, "the page didn't load")
    );
    let out = tick(&w.gw, due(&w).await).await;
    assert_eq!((out.checked, out.paused), (1, 1));
    let s = w.gw.schedules.get("ana", &id).await.unwrap();
    assert_eq!(
        (s.state, s.paused_why.as_str()),
        (State::Paused, "failures")
    );
    assert!(
        threads(&w, "id-ana")[0]
            .1
            .last()
            .unwrap()
            .contains("couldn't be read 2 times")
    );
}

/// The frame under the gateway's newest post in ana's account: the grant
/// that opens her schedules page, as (id, secret).
pub(crate) fn newest_grant(w: &World, user: &str) -> (String, String) {
    let s = w.webui.lock().unwrap();
    let chat = s.chats.values().find(|c| c.user == user).unwrap();
    let m = &chat.messages[chat.current.as_ref().unwrap()];
    let frame = m["embeds"][0]
        .as_str()
        .expect("a frame under the post")
        .to_string();
    let (path, secret) = frame.split_once('#').unwrap();
    // specs/034: the schedules card, showing that schedule first.
    let (path, focus) = path.split_once('?').expect("a focus");
    assert!(
        path.contains("/schedules-card/") && focus.starts_with("s="),
        "{frame}"
    );
    (
        path.rsplit('/').next().unwrap().to_string(),
        secret.to_string(),
    )
}

pub(crate) async fn serve_pages(w: &World) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let app = crate::pages::router(w.gw.clone());
    tokio::spawn(async move { axum::serve(l, app).await });
    url
}

#[tokio::test]
async fn a_person_sees_and_stops_their_own_schedules_from_their_chat() {
    // contracts/pages-and-cli.md, research R6.
    let w = world().await;
    let mut args = ferry();
    args["request"] = json!("Tell me <b>today's</b> sailings & nothing else.");
    let id = approved(&w, "req-1", args, json!({WHERE: MAIN, LOUD: false})).await;
    let (grant, secret) = newest_grant(&w, "id-ana");
    // The way in is under the message, never in its text.
    for (_, thread) in threads(&w, "id-ana") {
        assert!(
            thread
                .iter()
                .all(|m| !m.contains(&secret) && !m.contains("/schedules-card/"))
        );
    }
    // The card under it shows this schedule first (specs/034 FR-011).
    {
        let s = w.webui.lock().unwrap();
        let chat = s.chats.values().find(|c| c.user == "id-ana").unwrap();
        let m = &chat.messages[chat.current.as_ref().unwrap()];
        let frame = m["embeds"][0].as_str().unwrap();
        assert!(
            frame.contains(&format!("/schedules-card/{grant}?s={id}#")),
            "{frame}"
        );
    }
    let url = serve_pages(&w).await;
    let http = reqwest::Client::new();
    let post = |path: String, body: Value| {
        let r = http.post(format!("{url}{path}")).json(&body).send();
        async move {
            let r = r.await.unwrap();
            (
                r.status().as_u16(),
                r.json::<Value>().await.unwrap_or(Value::Null),
            )
        }
    };
    // The page and the frame hold no schedule themselves; the page can't
    // be framed, the frame can.
    let page = http
        .get(format!("{url}/schedules/{grant}"))
        .send()
        .await
        .unwrap();
    let csp = page.headers()["content-security-policy"]
        .to_str()
        .unwrap()
        .to_string();
    assert!(
        csp.contains("frame-ancestors 'none'") && csp.contains("default-src 'none'"),
        "{csp}"
    );
    let html = page.text().await.unwrap();
    assert!(!html.contains("Ferry") && !html.contains("sailings"));
    let frame = http
        .get(format!("{url}/frame/{grant}"))
        .send()
        .await
        .unwrap();
    let csp = frame.headers()["content-security-policy"]
        .to_str()
        .unwrap()
        .to_string();
    // The frame sits in the chat; with no Open WebUI address known
    // here, nobody may frame it (specs/031).
    assert!(csp.ends_with("frame-ancestors 'none'"), "{csp}");
    // specs/034: an old message's frame shows the schedules card.
    let old = frame.text().await.unwrap();
    assert!(
        old.contains("<title>Schedules and tasks</title>") && !old.contains("Ferry"),
        "{old}"
    );

    // With the grant's secret: the list, every value escaped.
    let (s, v) = post(
        format!("/schedules/{grant}/state"),
        json!({"secret": secret}),
    )
    .await;
    assert_eq!((s, v["count"].as_u64()), (200, Some(1)));
    // specs/035: outside text sits in its own <bdi>; read past it.
    let html = &v["html"]
        .as_str()
        .unwrap()
        .replace("<bdi dir=auto>", "")
        .replace("</bdi>", "");
    assert!(html.contains("<b>Ferry sailings</b>"), "{html}");
    assert!(
        html.contains("Tell me &lt;b&gt;today&#39;s&lt;/b&gt; sailings &amp; nothing else."),
        "{html}"
    );
    assert!(!html.contains("<b>today"));
    assert!(html.contains("every day at 07:00") && html.contains("Next run:"));
    assert!(html.contains(&format!(
        "<div class=group data-id={id}><div class=row><button type=button data-act=pause"
    )));
    assert!(
        html.contains("data-act=cancel") && !html.contains("data-act=extend"),
        "{html}"
    );
    // Any bad grant gets one answer, on every route.
    for (g, sec) in [
        (grant.as_str(), "wrong"),
        ("nope", secret.as_str()),
        (grant.as_str(), ""),
    ] {
        for path in ["state", "act"] {
            let (s, v) = post(
                format!("/schedules/{g}/{path}"),
                json!({"secret": sec, "schedule": id, "action": "cancel"}),
            )
            .await;
            assert_eq!(s, 403, "{g} {path}");
            assert!(
                v["message"]
                    .as_str()
                    .unwrap()
                    .starts_with("This link has expired.")
            );
        }
    }
    assert_eq!(
        w.gw.schedules.get("ana", &id).await.unwrap().state,
        State::Active
    );

    // Pause and resume are the person's own.
    let act = |action: &str| {
        post(
            format!("/schedules/{grant}/act"),
            json!({"secret": secret, "schedule": id, "action": action}),
        )
    };
    assert_eq!(act("pause").await.0, 200);
    let s = w.gw.schedules.get("ana", &id).await.unwrap();
    assert_eq!((s.state, s.paused_why.as_str()), (State::Paused, "person"));
    assert_eq!(act("pause").await.0, 409);
    assert_eq!(act("resume").await.0, 200);
    assert!(
        w.gw.schedules
            .get("ana", &id)
            .await
            .unwrap()
            .next_run_at
            .unwrap()
            > crate::approvals::now()
    );
    assert_eq!(act("explode").await.0, 400);

    // Ben's grant opens ben's page only: ana's schedule isn't there.
    let bens = approved_as(&w, "ben", "benbot", "req-b").await;
    let (bgrant, bsecret) = {
        let s = w.webui.lock().unwrap();
        let chat = s.chats.values().find(|c| c.user == "id-ben").unwrap();
        let m = &chat.messages[chat.current.as_ref().unwrap()];
        let f = m["embeds"][0].as_str().unwrap().to_string();
        let (p, sec) = f.split_once('#').unwrap();
        let p = p.split('?').next().unwrap();
        (p.rsplit('/').next().unwrap().to_string(), sec.to_string())
    };
    let (s, v) = post(
        format!("/schedules/{bgrant}/state"),
        json!({"secret": bsecret}),
    )
    .await;
    assert_eq!((s, v["count"].as_u64()), (200, Some(1)));
    assert!(!v["html"].as_str().unwrap().contains(&id));
    let (s, _) = post(
        format!("/schedules/{bgrant}/act"),
        json!({"secret": bsecret, "schedule": id, "action": "cancel"}),
    )
    .await;
    assert_eq!(s, 404, "the owner comes from the grant alone");
    // And ana's secret doesn't open ben's grant.
    assert_eq!(
        post(
            format!("/schedules/{bgrant}/state"),
            json!({"secret": secret})
        )
        .await
        .0,
        403
    );
    let _ = bens;

    // Cancel: by the person, said in the chat, and audited as theirs.
    assert_eq!(act("cancel").await.0, 200);
    let s = w.gw.schedules.get("ana", &id).await.unwrap();
    assert_eq!((s.state, s.ended_by.as_str()), (State::Cancelled, "person"));
    let t = threads(&w, "id-ana");
    assert!(
        t[0].1
            .last()
            .unwrap()
            .contains("You cancelled this schedule.")
    );
    assert_eq!(act("resume").await.0, 409, "nothing leaves cancelled");
    let reasons: Vec<String> =
        w.gw.audit
            .entries()
            .into_iter()
            .filter_map(|e| e.reason)
            .collect();
    assert!(
        reasons
            .iter()
            .any(|r| r == &format!("schedule {id} cancel by its owner")),
        "{reasons:?}"
    );
    assert!(!format!("{reasons:?}").contains("sailings"));
}

/// A schedule approved for another person's agent; its id.
async fn approved_as(w: &World, owner: &str, agent: &str, approval: &str) -> String {
    let r = call(
        w,
        owner,
        agent,
        "propose",
        ferry(),
        Some((approval, json!({WHERE: MAIN, LOUD: false}))),
    )
    .await
    .unwrap();
    r["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_grant_opens_only_with_its_secret_and_only_until_it_expires() {
    let st = store::Store::memory();
    let (id, secret) = st.grant("ana", 1000).await.unwrap();
    assert_eq!(
        st.grant_owner(&id, &secret, 1001).await.unwrap().as_deref(),
        Some("ana")
    );
    assert_eq!(st.grant_owner(&id, "wrong", 1001).await.unwrap(), None);
    assert_eq!(st.grant_owner("nope", &secret, 1001).await.unwrap(), None);
    let last = 1000 + store::GRANT_SECS;
    assert!(
        st.grant_owner(&id, &secret, last - 1)
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(
        st.grant_owner(&id, &secret, last).await.unwrap(),
        None,
        "30 days"
    );
    // Each post carries its own; an older one still works until it expires.
    let (id2, secret2) = st.grant("ana", 2000).await.unwrap();
    assert_ne!(
        (id.as_str(), secret.as_str()),
        (id2.as_str(), secret2.as_str())
    );
    assert!(st.grant_owner(&id, &secret, 2001).await.unwrap().is_some());
    assert_eq!(st.grant_owner(&id2, &secret, 2001).await.unwrap(), None);
    assert!(store::Store::broken().grant("ana", 1).await.is_err());

    // specs/024 R6: a grant opens its own page and no other.
    use store::Page;
    let (mem, mem_secret) = st
        .grant_for("ana", Page::Memories, store::LINK_SECS, 3000)
        .await
        .unwrap();
    let owner = async |id: &str, secret: &str, page: Page, at: u64| {
        st.grant_owner_for(id, secret, page, at).await.unwrap()
    };
    assert_eq!(
        owner(&mem, &mem_secret, Page::Memories, 3001)
            .await
            .as_deref(),
        Some("ana")
    );
    assert_eq!(owner(&mem, &mem_secret, Page::Schedules, 3001).await, None);
    assert_eq!(st.grant_owner(&mem, &mem_secret, 3001).await.unwrap(), None);
    assert_eq!(
        owner(&id2, &secret2, Page::Memories, 3001).await,
        None,
        "a schedules grant"
    );
    assert_eq!(
        owner(&id2, &secret2, Page::Schedules, 3001)
            .await
            .as_deref(),
        Some("ana")
    );
    // The operator's link lasts a day; the chat's grants 30.
    assert!(
        owner(
            &mem,
            &mem_secret,
            Page::Memories,
            3000 + store::LINK_SECS - 1
        )
        .await
        .is_some()
    );
    assert_eq!(
        owner(&mem, &mem_secret, Page::Memories, 3000 + store::LINK_SECS).await,
        None
    );
    assert_eq!((store::LINK_SECS, store::GRANT_SECS), (86_400, 30 * 86_400));
}

#[tokio::test]
async fn an_extension_is_offered_once_in_the_last_week_and_only_the_person_takes_it() {
    // FR-007, FR-007a.
    let w = world().await;
    let id = approved(&w, "req-1", ferry(), json!({WHERE: MAIN, LOUD: false})).await;
    let s = w.gw.schedules.get("ana", &id).await.unwrap();
    // Early on: no offer.
    assert_eq!(tick(&w.gw, s.ends_at - 8 * 86_400).await.offered, 0);
    let notes = w.gw.notifier.sent().len();
    let msgs = threads(&w, "id-ana")[0].1.len();
    // In its last week: one message and one content-free notification.
    let out = tick(&w.gw, s.ends_at - 6 * 86_400).await;
    assert_eq!(out.offered, 1);
    let t = threads(&w, "id-ana");
    assert!(
        t[0].1
            .iter()
            .any(|m| m.contains("To keep it, choose Extend on the card in this message"))
    );
    let offer =
        w.gw.notifier
            .sent()
            .into_iter()
            .skip(notes)
            .find(|n| n.title == "A schedule is about to end")
            .expect("the offer rings");
    assert!(!offer.message.contains("Ferry"));
    assert_eq!(tick(&w.gw, s.ends_at - 5 * 86_400).await.offered, 0, "once");
    assert!(threads(&w, "id-ana")[0].1.len() > msgs);
    // An agent has no way to extend: the connector has no such method.
    let e = call(&w, "ana", "anabot", "extend", json!({"id": id}), None)
        .await
        .unwrap_err();
    assert_eq!(e, "unknown method");
    assert!(
        !ScheduleConnector
            .effects()
            .iter()
            .any(|(_, m, _)| *m == "extend" || *m == "resume")
    );
    // Not extended: it ends on its date.
    let out = tick(&w.gw, s.ends_at).await;
    assert_eq!(out.ended, 1);
    assert_eq!(
        w.gw.schedules.get("ana", &id).await.unwrap().state,
        State::Ended
    );

    // A schedule in its last week shows Extend on the person's page, and
    // extending adds its own period again.
    let mut soon = ferry();
    let day = jiff::Timestamp::from_second((crate::approvals::now() + 3 * 86_400) as i64)
        .unwrap()
        .to_zoned_datetime(time_zone(Some("Europe/Oslo")))
        .strftime("%Y-%m-%d")
        .to_string();
    soon["ends"] = json!(day);
    let id2 = approved(&w, "req-2", soon, json!({WHERE: MAIN, LOUD: false})).await;
    let before = w.gw.schedules.get("ana", &id2).await.unwrap();
    assert!(before.period_secs <= 4 * 86_400, "its own, shorter period");
    // Made for under a week: no offer, its end was just chosen.
    assert_eq!(tick(&w.gw, crate::approvals::now()).await.offered, 0);
    let (grant, secret) = newest_grant(&w, "id-ana");
    let url = serve_pages(&w).await;
    let http = reqwest::Client::new();
    let state: Value = http
        .post(format!("{url}/schedules/{grant}/state"))
        .json(&json!({"secret": secret}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    // specs/035: the schedule's buttons are in its group.
    let html = state["html"].as_str().unwrap();
    let group = html
        .split(&format!("<div class=group data-id={id2}>"))
        .nth(1)
        .and_then(|g| g.split("</div></div>").next())
        .unwrap_or_default();
    assert!(group.contains("data-act=extend"), "{html}");
    let r = http
        .post(format!("{url}/schedules/{grant}/act"))
        .json(&json!({"secret": secret, "schedule": id2, "action": "extend"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let after = w.gw.schedules.get("ana", &id2).await.unwrap();
    assert_eq!(after.ends_at, before.ends_at + before.period_secs);
    assert_eq!(
        (after.request.as_str(), after.trigger.clone()),
        (before.request.as_str(), before.trigger),
        "nothing else changes"
    );
}

/// Quiet hours for ana that include this moment (an hour either side,
/// local time), or none.
async fn quiet_now(w: &World, on: bool, daily_max: u32, results_on: bool) {
    let tz = time_zone(Some("Europe/Oslo"));
    let hhmm = |t: u64| {
        jiff::Timestamp::from_second(t as i64)
            .unwrap()
            .to_zoned_datetime(tz.clone())
            .strftime("%H:%M")
            .to_string()
    };
    let now = crate::approvals::now();
    let set = store::NotifySettings {
        quiet_from: if on { hhmm(now - 3600) } else { String::new() },
        quiet_to: if on { hhmm(now + 3600) } else { String::new() },
        daily_max,
        results_on,
    };
    w.gw.schedules
        .set_notify_settings("ana", &set)
        .await
        .unwrap();
}

#[test]
fn quiet_hours_are_local_and_may_run_past_midnight() {
    use crate::notify::quiet_until;
    let tz = time_zone(Some("Europe/Oslo"));
    let at = |d: i8, h: i8, m: i8| {
        jiff::civil::date(2026, 12, d)
            .at(h, m, 0, 0)
            .to_zoned_datetime(tz.clone())
            .unwrap()
            .timestamp()
            .as_second() as u64
    };
    let set = |from: &str, to: &str| store::NotifySettings {
        quiet_from: from.into(),
        quiet_to: to.into(),
        ..Default::default()
    };
    // 22:00 to 07:00: the evening, and the next morning.
    let night = set("22:00", "07:00");
    assert_eq!(quiet_until(&night, at(1, 23, 30), &tz), Some(at(2, 7, 0)));
    assert_eq!(quiet_until(&night, at(2, 3, 0), &tz), Some(at(2, 7, 0)));
    assert_eq!(
        quiet_until(&night, at(1, 22, 0), &tz),
        Some(at(2, 7, 0)),
        "from its first minute"
    );
    assert_eq!(
        quiet_until(&night, at(2, 7, 0), &tz),
        None,
        "over at its end"
    );
    assert_eq!(quiet_until(&night, at(1, 12, 0), &tz), None);
    // A window within one day.
    let nap = set("13:00", "15:00");
    assert_eq!(quiet_until(&nap, at(1, 14, 0), &tz), Some(at(1, 15, 0)));
    assert_eq!(quiet_until(&nap, at(1, 15, 0), &tz), None);
    assert_eq!(quiet_until(&nap, at(1, 9, 0), &tz), None);
    // Off, unset, or a window of no length.
    assert_eq!(
        quiet_until(&store::NotifySettings::default(), at(1, 3, 0), &tz),
        None
    );
    assert_eq!(quiet_until(&set("08:00", "08:00"), at(1, 8, 0), &tz), None);
    // The settings' own rules.
    assert!(set("22:00", "").check().is_err());
    assert!(set("25:00", "07:00").check().is_err());
    assert!(set("10pm", "7am").check().is_err());
    assert!(set("", "").check().is_ok() && night.check().is_ok());
    let mut many = night.clone();
    many.daily_max = 1001;
    assert!(many.check().is_err());
}

#[tokio::test]
async fn quiet_hours_hold_a_runs_notifications_until_they_end() {
    // FR-025a to FR-025c.
    let w = world().await;
    let mut hourly = ferry();
    hourly["trigger"] = json!({"every_minutes": 60});
    let id = approved(
        &w,
        "req-1",
        hourly.clone(),
        json!({WHERE: MAIN, LOUD: false}),
    )
    .await;
    let due = |w: &World, id: &str| {
        let (gw, id) = (w.gw.clone(), id.to_string());
        async move {
            gw.schedules
                .get("ana", &id)
                .await
                .unwrap()
                .next_run_at
                .unwrap()
        }
    };
    quiet_now(&w, true, 10, true).await;
    let msgs = threads(&w, "id-ana")[0].1.len();
    // Inside quiet hours: the result is posted, and nothing rings.
    let out = tick(&w.gw, due(&w, &id).await).await;
    assert_eq!((out.ran, out.posted, out.released), (1, 1, 0));
    assert_eq!(
        threads(&w, "id-ana")[0].1.len(),
        msgs + 1,
        "posting never waits"
    );
    assert_eq!(w.gw.notifier.sent().len(), 0);
    let out = tick(&w.gw, due(&w, &id).await).await;
    assert_eq!((out.posted, out.released), (1, 0));
    assert_eq!(w.gw.notifier.sent().len(), 0);
    assert_eq!(w.gw.schedules.held().await.unwrap()[0].1.len(), 2);

    // A schedule the person marked may ring during quiet hours.
    let loud = approved(&w, "req-2", hourly, json!({WHERE: MAIN, LOUD: true})).await;
    w.gw.schedules
        .ran(&id, u64::MAX / 8, 0, None)
        .await
        .unwrap();
    let out = tick(&w.gw, due(&w, &loud).await).await;
    assert_eq!(out.ran, 1);
    let sent = w.gw.notifier.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].title, "Your agent posted a result");

    // An approval a scheduled run asks is held too, and stays open its
    // usual time from when the quiet hours end.
    let now = crate::approvals::now();
    w.gw.runs.begin("anabot", &id, "task-1");
    let until = crate::notify::approval_held_until(&w.gw, "ana", "anabot", now).await;
    assert!(
        until.is_some_and(|t| t > now && t <= now + 3700),
        "{until:?}"
    );
    // Never one asked during a chat the person started, never for a
    // schedule that may ring, never for someone else.
    {
        let _turn = w.gw.turns.begin("anabot", None);
        assert_eq!(
            crate::notify::approval_held_until(&w.gw, "ana", "anabot", now).await,
            None
        );
    }
    assert_eq!(
        crate::notify::approval_held_until(&w.gw, "ben", "anabot", now).await,
        None
    );
    w.gw.runs.end("anabot");
    assert_eq!(
        crate::notify::approval_held_until(&w.gw, "ana", "anabot", now).await,
        None,
        "no run"
    );
    w.gw.runs.begin("anabot", &loud, "task-2");
    assert_eq!(
        crate::notify::approval_held_until(&w.gw, "ana", "anabot", now).await,
        None
    );
    w.gw.runs.end("anabot");
    let args = json!({"note": "x"});
    let ask = crate::approvals::Ask {
        agent: "anabot",
        shown: None,
        execution: "e1",
        topic: "ana-topic",
        connector: "testgate",
        method: "act",
        description: "A side effect.",
        args: &args,
        fields: json!([]),
        target: None,
        choices: None,
        quiet_until: until,
    };
    let before = w.gw.notifier.sent().len();
    let crate::approvals::Gate::Pending(r) = crate::approvals::ask_person(
        &w.gw.approvals,
        &w.gw.notifier,
        &w.gw.approval_limits(),
        &ask,
        now,
    )
    .await
    else {
        panic!("asked")
    };
    assert_eq!(
        w.gw.notifier.sent().len(),
        before,
        "no ring during quiet hours"
    );
    assert_eq!(
        r.expires_at,
        until.unwrap() + w.gw.settings.approval_ttl_secs
    );

    // Quiet hours end: one notification for everything that waited,
    // saying how many and that an approval is among them, and no more.
    quiet_now(&w, false, 10, true).await;
    let out = tick(&w.gw, crate::approvals::now()).await;
    assert_eq!(out.released, 1);
    let sent = w.gw.notifier.sent();
    let n = sent.last().unwrap();
    assert_eq!(n.title, "While your notifications were quiet");
    assert_eq!(
        n.message,
        "3 updates from your agents are waiting in your chats; 1 of them ask for your approval."
    );
    assert_eq!(n.topic, "ana-topic");
    assert!(!n.message.contains("Ferry"));
    assert_eq!(sent.len(), before + 1);
    assert_eq!(w.gw.schedules.held().await.unwrap(), vec![]);
    assert_eq!(
        tick(&w.gw, crate::approvals::now()).await.released,
        0,
        "once"
    );
}

#[tokio::test]
async fn the_daily_limit_and_the_switch_silence_results_only() {
    let w = world().await;
    let mut hourly = ferry();
    hourly["trigger"] = json!({"every_minutes": 60});
    let id = approved(&w, "req-1", hourly, json!({WHERE: MAIN, LOUD: false})).await;
    let run = |w: &World| {
        let (gw, id) = (w.gw.clone(), id.clone());
        async move {
            let due = gw
                .schedules
                .get("ana", &id)
                .await
                .unwrap()
                .next_run_at
                .unwrap();
            tick(&gw, due).await
        }
    };
    let results = |w: &World| {
        w.gw.notifier
            .sent()
            .iter()
            .filter(|n| n.title == "Your agent posted a result")
            .count()
    };
    // Two a day: the third result is posted without a ring.
    quiet_now(&w, false, 2, true).await;
    for _ in 0..3 {
        assert_eq!(run(&w).await.posted, 1);
    }
    assert_eq!(results(&w), 2);
    // Off: posted, never rung.
    quiet_now(&w, false, 10, false).await;
    assert_eq!(run(&w).await.posted, 1);
    assert_eq!(results(&w), 2);
    // Neither silences a schedule pausing, nor an approval request.
    w.runtime.lock().unwrap().status = 500;
    run(&w).await;
    run(&w).await;
    assert!(
        w.gw.notifier
            .sent()
            .iter()
            .any(|n| n.title == "A schedule was paused")
    );
    let now = crate::approvals::now();
    w.gw.runs.begin("anabot", &id, "t");
    assert_eq!(
        crate::notify::approval_held_until(&w.gw, "ana", "anabot", now).await,
        None,
        "no quiet hours: an approval rings at once"
    );
    // Ben's settings are his own: ana's limit doesn't apply to him.
    assert_eq!(
        w.gw.schedules.notify_settings("ben").await.unwrap(),
        store::NotifySettings::default()
    );
}

#[tokio::test]
async fn only_the_person_sets_their_own_notification_settings() {
    // FR-025.
    let w = world().await;
    let id = approved(&w, "req-1", ferry(), json!({WHERE: MAIN, LOUD: false})).await;
    let (grant, secret) = newest_grant(&w, "id-ana");
    let url = serve_pages(&w).await;
    let http = reqwest::Client::new();
    let post = |path: &str, body: Value| {
        let r = http
            .post(format!("{url}/schedules/{grant}/{path}"))
            .json(&body)
            .send();
        async move {
            let r = r.await.unwrap();
            (
                r.status().as_u16(),
                r.json::<Value>().await.unwrap_or(Value::Null),
            )
        }
    };
    let (s, v) = post("state", json!({"secret": secret})).await;
    assert_eq!(s, 200);
    let html = v["html"].as_str().unwrap();
    assert!(
        html.contains("<h2>Notifications</h2>")
            && html.contains("id=daily_max name=daily_max min=0 max=1000 value=10"),
        "{html}"
    );
    assert!(html.contains("id=results_on name=results_on checked"));
    assert!(html.contains("data-act=loud_on"), "{html}");
    let save = |body: Value| post("settings", body);
    let good = json!({"secret": secret, "quiet_from": "22:00", "quiet_to": "07:00", "daily_max": 5, "results_on": false});
    assert_eq!(save(good).await.0, 200);
    let set = w.gw.schedules.notify_settings("ana").await.unwrap();
    assert_eq!(
        (
            set.quiet_from.as_str(),
            set.quiet_to.as_str(),
            set.daily_max,
            set.results_on
        ),
        ("22:00", "07:00", 5, false)
    );
    let html = post("state", json!({"secret": secret})).await.1["html"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        html.contains("id=quiet_from name=quiet_from value=\"22:00\"")
            && !html.contains("id=results_on name=results_on checked")
    );
    for bad in [
        json!({"secret": secret, "quiet_from": "22:00", "quiet_to": "", "daily_max": 5, "results_on": true}),
        json!({"secret": secret, "quiet_from": "late", "quiet_to": "early", "daily_max": 5, "results_on": true}),
        json!({"secret": secret, "quiet_from": "", "quiet_to": "", "daily_max": 5000, "results_on": true}),
        json!({"secret": secret, "quiet_from": "", "quiet_to": "", "daily_max": 5}),
    ] {
        assert_eq!(save(bad.clone()).await.0, 400, "{bad}");
    }
    assert_eq!(
        save(json!({"secret": "wrong", "quiet_from": "", "quiet_to": "", "daily_max": 1, "results_on": true})).await.0,
        403
    );
    assert_eq!(
        w.gw.schedules
            .notify_settings("ana")
            .await
            .unwrap()
            .daily_max,
        5,
        "unchanged"
    );
    assert_eq!(
        w.gw.schedules.notify_settings("ben").await.unwrap(),
        store::NotifySettings::default()
    );
    // Whether a schedule may ring in quiet hours is the person's too.
    assert_eq!(
        post(
            "act",
            json!({"secret": secret, "schedule": id, "action": "loud_on"})
        )
        .await
        .0,
        200
    );
    assert!(w.gw.schedules.get("ana", &id).await.unwrap().loud);
    assert_eq!(
        post(
            "act",
            json!({"secret": secret, "schedule": id, "action": "loud_off"})
        )
        .await
        .0,
        200
    );
    assert!(!w.gw.schedules.get("ana", &id).await.unwrap().loud);
    // No agent reads or changes any of it: the connector has no such
    // method, and what `list` returns holds none of it.
    for m in ["settings", "quiet", "loud_on"] {
        assert_eq!(
            call(&w, "ana", "anabot", m, json!({}), None)
                .await
                .unwrap_err(),
            "unknown method"
        );
    }
    let listed = call(&w, "ana", "anabot", "list", json!({}), None)
        .await
        .unwrap()
        .to_string();
    assert!(
        !listed.contains("quiet") && !listed.contains("daily_max") && !listed.contains("22:00")
    );
}
