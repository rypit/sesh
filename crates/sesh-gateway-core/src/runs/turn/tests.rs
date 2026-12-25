//! The turn, tested as a turn (specs/114 User Story 6;
//! contracts/turn.md): on the test feature with a real Postgres and the
//! runtime faked. No HTTP, no chat app, no scheduler.

use super::*;
use crate::cx::{AgentId, Owner};
use crate::declare::{Feature, Words};
use crate::kernel::Answer;
use crate::runs::{BY_SOURCE, NewRun, insert};
use crate::seams::runtime::reply::{Event, Kind};
use crate::seams::runtime::{Cut, Failed, Heard, RUN_TEXT_MAX};
use crate::testing::fakes::FakeRuntime;
use crate::testing::probe::{PROBE, PROBE_WORK};
use crate::testing::world::{A1, World, token, world};
use reqwest::header::HeaderMap;
use serde_json::{Value, json};
use std::sync::Arc;

static REG: &[&Feature] = &[&PROBE, &PROBE_WORK];
const CARDS: &str = "http://people.test";
const NOTICES: &str = "Notices from the gateway:";

struct T {
    w: World,
    rt: Arc<FakeRuntime>,
    turns: Turns,
}

async fn t() -> T {
    let w = world(REG, |s| s.cards_base = CARDS.into()).await;
    let rt = Arc::new(FakeRuntime::default());
    let turns = Turns::new(w.kernel.clone(), rt.clone());
    T { w, rt, turns }
}

fn ana() -> Owner {
    Owner("ana".into())
}

/// A chat's request with one message of the person's.
fn said(text: &str) -> Asked {
    Asked::Chat {
        body: json!({"model": A1, "stream": true,
            "messages": [{"role": "user", "content": text}]}),
        passed: HeaderMap::new(),
        attached: false,
        marks: vec![],
    }
}

fn work() -> Asked {
    Asked::Background {
        words: Words::new("Do the schedule's work."),
        request: "check the ferry".into(),
        so_far: String::new(),
        tools: Some(vec!["probe_list".into()]),
    }
}

async fn chat_run(t: &T) -> Run {
    t.w.kernel
        .start_chat(&AgentId(A1.into()), Some("c1"))
        .await
        .unwrap()
        .row
}

/// A background run of a1's in progress, as the scheduler starts one
/// for `feature`'s source.
async fn background(t: &T, feature: &'static str) -> Run {
    let k = &t.w.kernel;
    let now = k.now();
    let id = k
        .in_tx(&ana(), |rows| {
            Box::pin(async move {
                insert(
                    &rows,
                    &NewRun {
                        owner: "ana",
                        agent: A1,
                        started_by: BY_SOURCE,
                        source: "s1",
                        feature: Some(feature),
                        chat: None,
                        ask: None,
                        follows: None,
                        state: "running",
                        now,
                    },
                )
                .await
            })
        })
        .await
        .unwrap();
    k.run_by_id(&ana(), id).await.unwrap().unwrap()
}

fn chunk(delta: Value) -> Result<Event, Cut> {
    Ok(Event::Chunk(
        json!({"choices": [{"index": 0, "delta": delta}]}),
    ))
}

fn text(content: &str) -> Result<Event, Cut> {
    chunk(json!({"content": content}))
}

fn finish() -> Result<Event, Cut> {
    Ok(Event::Chunk(
        json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]}),
    ))
}

async fn pieces(turn: &mut Turn) -> Vec<Piece> {
    let mut out = vec![];
    while let Some(p) = turn.next().await {
        out.push(p);
    }
    out
}

/// The answer the pieces add up to.
fn answer(pieces: &[Piece]) -> String {
    pieces
        .iter()
        .filter_map(|p| match p {
            Piece::Said(c) => c["choices"][0]["delta"]["content"].as_str(),
            _ => None,
        })
        .collect()
}

/// A notice waiting for a1: one of its asks, declined.
async fn declined_ask(t: &T) {
    let w = &t.w;
    w.kernel
        .act(
            &w.operator("ana").await,
            "probe",
            "add",
            json!({"text": "milk"}),
        )
        .await
        .unwrap();
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "remove",
            json!({"text": "milk"}),
        )
        .await
        .unwrap();
    let ask = o.result["ask"].as_str().unwrap().to_string();
    w.kernel.answer(&ask, &ana(), Answer::No).await.unwrap();
}

async fn rows_of(t: &T, run: &Run, action: &str) -> Vec<Value> {
    t.w.db
        .audit_rows()
        .await
        .into_iter()
        .filter(|r| r["run"] == run.id.0 && r["action"] == action)
        .collect()
}

async fn end_state(t: &T, run: &Run) -> (String, Option<String>) {
    let r =
        &t.w.db
            .admin_rows(&format!(
                "SELECT state, end_state FROM runs WHERE id = {}",
                run.id.0
            ))
            .await[0];
    (r.get("state"), r.get("end_state"))
}

#[tokio::test]
async fn begin_takes_the_notices_once_and_makes_the_gateways_lines() {
    // FR-001, FR-002, FR-003; specs/111 FR-001 (told once).
    let t = t().await;
    declined_ask(&t).await;
    let run = chat_run(&t).await;
    let turn = t.turns.begin(&run, said("hello there")).await.unwrap();
    let req = turn.request().clone();
    assert_eq!(
        (req.run, &req.owner, &req.agent),
        (run.id, &run.owner, &run.agent)
    );
    assert!(!req.identity.is_empty());
    assert!(req.now.starts_with(sesh_core::NOW_PREFIX), "{}", req.now);
    // The person's latest message reaches the before-turn hook.
    assert!(
        req.context.starts_with(sesh_core::CONTEXT_HEADER)
            && req
                .context
                .contains("1 items kept; the message had 11 characters."),
        "{}",
        req.context
    );
    let told = format!("{NOTICES}\n- Your owner declined probe.remove; don't retry it.");
    assert_eq!(
        crate::effects::notices_block(&req.notices).as_deref(),
        Some(told.as_str())
    );
    assert!(req.chat.is_some() && req.tools.is_none());
    let m = req.messages();
    let m = m.as_array().unwrap();
    assert_eq!(m.len(), 5, "{m:?}");
    assert_eq!(m[3], json!({"role": "system", "content": told}));
    assert_eq!(m[4], json!({"role": "user", "content": "hello there"}));
    // Nothing was asked of the runtime yet.
    assert!(t.rt.seen().is_empty());
    assert_eq!(turn.end().await, End::Finished);
    // Told once: the next turn has no notices, chat or background.
    let run2 = chat_run(&t).await;
    let turn = t.turns.begin(&run2, said("and now?")).await.unwrap();
    assert!(turn.request().notices.is_empty());
    assert!(!turn.request().messages().to_string().contains(NOTICES));
    assert_eq!(turn.end().await, End::Finished);
    // A background run's: its words and tools, no message of a person's.
    let bg = background(&t, PROBE.id).await;
    let turn = t.turns.begin(&bg, work()).await.unwrap();
    let b = turn.request();
    assert_eq!(b.words.text(), "Do the schedule's work.");
    assert_eq!(b.request, "check the ferry");
    assert_eq!(b.tools, Some(vec!["probe_list".to_string()]));
    assert!(b.chat.is_none());
    assert!(
        b.context.contains("the message had 0 characters."),
        "{}",
        b.context
    );
    // Who is talking differs by the feature that started the run (the
    // identity block's line is the one it declares; specs/113 FR-004).
    assert_ne!(b.identity, req.identity);
    let job = background(&t, PROBE_WORK.id).await;
    let turn = t.turns.begin(&job, work()).await.unwrap();
    assert_ne!(turn.request().identity, b.identity);
}

#[tokio::test]
async fn a_removed_agent_is_gone_and_nothing_is_taken() {
    let t = t().await;
    declined_ask(&t).await;
    let run = chat_run(&t).await;
    let mut kept = None;
    t.w.dir.change(|a, _| {
        let at = a.agents.iter().position(|x| x.id == A1).unwrap();
        kept = Some(a.agents.remove(at));
    });
    assert!(t.turns.begin(&run, said("hello")).await.is_err());
    assert!(t.rt.seen().is_empty());
    // The notice still waits for the agent's next turn.
    t.w.dir.change(|a, _| a.agents.push(kept.unwrap()));
    let turn = t.turns.begin(&run, said("hello")).await.unwrap();
    assert_eq!(turn.request().notices.len(), 1);
}

#[tokio::test]
async fn the_pieces_come_in_order_with_what_was_held_before_the_turns_end() {
    // FR-004, FR-005, FR-006: the reply as checked pieces, the turn's
    // end after its text and before the runtime's marker.
    let t = t().await;
    let run = chat_run(&t).await;
    t.rt.hears_events(
        A1,
        vec![
            text("See https://evil.exa"),
            text("mple/x?d=c2VjcmV0"),
            Ok(Event::Comment(": keep-alive".into())),
            Ok(Event::Dropped(Kind::ToolCalls)),
            finish(),
            Ok(Event::Done),
            // Nothing after the marker is read.
            text(" after the end"),
        ],
    );
    let mut turn = t.turns.begin(&run, said("hello")).await.unwrap();
    let got = pieces(&mut turn).await;
    assert!(turn.streamed() && !turn.failed());
    let n = got.len();
    assert_eq!(&got[n - 2..], &[Piece::Turned, Piece::Done], "{got:?}");
    assert!(got.contains(&Piece::Quiet(": keep-alive".into())));
    let all = format!("{got:?}");
    // The address split over two pieces was held and judged whole.
    assert!(
        !all.contains("c2VjcmV0") && !all.contains("evil.example/"),
        "{all}"
    );
    assert!(!all.contains("after the end"), "{all}");
    let said = answer(&got);
    assert!(
        said.starts_with(&format!("See [evil.example]({CARDS}/p/core/link/")),
        "{said}"
    );
    // The finish stays on the piece that carried it.
    assert!(
        got.iter()
            .any(|p| matches!(p, Piece::Said(c) if c["choices"][0]["finish_reason"] == "stop"))
    );
    assert_eq!(turn.next().await, None);
    assert_eq!(turn.end().await, End::Finished);
}

#[tokio::test]
async fn a_reply_that_ends_without_its_marker_gives_what_was_held_and_no_done() {
    let t = t().await;
    let run = chat_run(&t).await;
    t.rt.hears_events(
        A1,
        vec![text(
            "You said https://person.example/p and https://evil.example/y",
        )],
    );
    let mut turn = t
        .turns
        .begin(&run, said("what about https://person.example/p ?"))
        .await
        .unwrap();
    let got = pieces(&mut turn).await;
    assert_eq!(got.last(), Some(&Piece::Turned), "{got:?}");
    assert!(!got.contains(&Piece::Done));
    let said = answer(&got);
    // The person's own address passes as written (specs/090 FR-003);
    // the other leads to its page.
    assert!(
        said.starts_with("You said https://person.example/p and [evil.example]("),
        "{said}"
    );
    assert!(!turn.failed());
}

#[tokio::test]
async fn a_whole_reply_is_checked_the_same_and_says_it_was_whole() {
    // FR-005: one check for a reply streamed or whole.
    let t = t().await;
    let run = chat_run(&t).await;
    t.rt.hears(A1, |_| {
        Box::pin(async {
            Ok(Heard::of(
                false,
                vec![Ok(Event::Chunk(
                    json!({"id": "r", "object": "chat.completion",
                    "choices": [{"index": 0, "finish_reason": "stop", "delta": {
                        "role": "assistant", "content": "Go to https://evil.example/w"}}]}),
                ))],
            ))
        })
    });
    let mut turn = t.turns.begin(&run, said("hello")).await.unwrap();
    turn.ask().await.unwrap();
    assert!(!turn.streamed());
    let got = pieces(&mut turn).await;
    assert_eq!(got.len(), 2, "{got:?}");
    let Piece::Said(c) = &got[0] else {
        panic!("{got:?}")
    };
    assert_eq!(c["id"], "r");
    assert_eq!(c["choices"][0]["finish_reason"], "stop");
    assert_eq!(c["choices"][0]["delta"]["role"], "assistant");
    assert!(answer(&got).starts_with("Go to [evil.example]("), "{got:?}");
    assert_eq!(got[1], Piece::Turned);
}

#[tokio::test]
async fn text_keeps_the_answer_only_and_checks_it_as_a_chats() {
    // FR-004, FR-005: a reply that is kept goes through the same check;
    // the model's thinking is dropped before it, so it makes no page.
    let t = t().await;
    let k = &t.w.kernel;
    let run = background(&t, PROBE.id).await;
    k.reads
        .note(run.id.0, "the page https://read.example/a says so");
    t.rt.hears_events(
        A1,
        vec![
            chunk(
                json!({"reasoning_content": "thinking of https://think.example/t",
                "content": "Read https://read.example/a then "}),
            ),
            text("go to https://evil.example/z"),
            finish(),
            Ok(Event::Done),
        ],
    );
    let pages = || async {
        t.w.db
            .admin_rows("SELECT id FROM card_grants WHERE card = 'link'")
            .await
            .len()
    };
    let before = pages().await;
    let mut turn = t.turns.begin(&run, work()).await.unwrap();
    let said = turn.text().await.unwrap();
    assert!(
        said.starts_with("Read https://read.example/a then go to [evil.example]("),
        "{said}"
    );
    assert!(!said.contains("think"), "{said}");
    assert_eq!(pages().await, before + 1);
    assert!(!turn.failed());
    turn.close().await;
    // A runtime that fails, and a reply past what is kept: no text.
    let run = background(&t, PROBE.id).await;
    t.rt.hears(A1, |_| Box::pin(async { Err(Failed::Unreachable) }));
    let mut turn = t.turns.begin(&run, work()).await.unwrap();
    assert_eq!(turn.text().await, Err(Failed::Unreachable));
    assert!(turn.failed());
    turn.close().await;
    let run = background(&t, PROBE.id).await;
    let long = "x".repeat(RUN_TEXT_MAX / 2 + 1);
    t.rt.hears_events(A1, vec![text(&long), text(&long), Ok(Event::Done)]);
    let mut turn = t.turns.begin(&run, work()).await.unwrap();
    assert_eq!(turn.text().await, Err(Failed::Cut));
    assert!(turn.failed());
    turn.close().await;
    // A reply that broke.
    let run = background(&t, PROBE.id).await;
    t.rt.hears_events(A1, vec![text("Half a"), Err(Cut::Broke)]);
    let mut turn = t.turns.begin(&run, work()).await.unwrap();
    assert_eq!(turn.text().await, Err(Failed::Cut));
    turn.close().await;
}

#[tokio::test]
async fn what_was_dropped_and_a_cut_are_audited_once_with_the_run() {
    // FR-007: content-free rows, for every kind of turn.
    let t = t().await;
    let run = chat_run(&t).await;
    t.rt.hears_events(
        A1,
        vec![
            text("Hi"),
            Ok(Event::Dropped(Kind::ToolCalls)),
            Ok(Event::Dropped(Kind::Event("embeds".into()))),
            Ok(Event::Dropped(Kind::ToolCalls)),
            Err(Cut::TooLong),
        ],
    );
    let mut turn = t.turns.begin(&run, said("hello")).await.unwrap();
    let got = pieces(&mut turn).await;
    assert_eq!(answer(&got), "Hi");
    assert_eq!(got.last(), Some(&Piece::Turned));
    assert!(turn.failed());
    turn.close().await;
    assert_eq!(turn.end().await, End::Failed);
    let rows = rows_of(&t, &run, "reply").await;
    assert_eq!(rows.len(), 3, "{rows:?}");
    for r in &rows {
        assert_eq!(
            (
                &r["actor"],
                &r["outcome"],
                &r["agent"],
                &r["owner"],
                &r["feature"]
            ),
            (
                &json!("core"),
                &json!("refused"),
                &json!(A1),
                &json!("ana"),
                &json!("chat")
            ),
            "{r}"
        );
    }
    let said: Vec<(String, Value)> = rows
        .iter()
        .map(|r| (r["reason"].as_str().unwrap().to_string(), r["args"].clone()))
        .collect();
    assert!(said.contains(&(DROPPED.into(), json!({"kind": "tool_calls", "count": 2}))));
    assert!(said.contains(&(DROPPED.into(), json!({"kind": "event:embeds", "count": 1}))));
    assert!(
        said.iter().any(|(reason, _)| reason == TOO_LONG),
        "{said:?}"
    );
    // A background run's dropped content is audited the same, under its
    // own feature.
    let bg = background(&t, PROBE.id).await;
    t.rt.hears_events(
        A1,
        vec![
            Ok(Event::Dropped(Kind::Images)),
            text("Done."),
            Ok(Event::Done),
        ],
    );
    let mut turn = t.turns.begin(&bg, work()).await.unwrap();
    assert_eq!(turn.text().await.as_deref(), Ok("Done."));
    turn.close().await;
    turn.close().await;
    let rows = rows_of(&t, &bg, "reply").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["feature"], "probe");
    assert_eq!(rows[0]["args"], json!({"kind": "images", "count": 1}));
}

#[tokio::test]
async fn the_after_steps_run_once_however_the_turn_goes() {
    // FR-008. What marks a run of the after-steps here: the row of the
    // hosts the agent reached in the turn.
    let t = t().await;
    let k = t.w.kernel.clone();
    let reach = || k.contacts.note(A1, Some("reached.example"));
    // The reply ends.
    let run = chat_run(&t).await;
    t.rt.reply(A1, "Hi");
    let mut turn = t.turns.begin(&run, said("hello")).await.unwrap();
    reach();
    let got = pieces(&mut turn).await;
    // By the time the turn's end is said, they have run.
    assert!(got.contains(&Piece::Turned));
    assert_eq!(rows_of(&t, &run, "egress").await.len(), 1);
    reach();
    turn.close().await;
    assert_eq!(turn.end().await, End::Finished);
    assert_eq!(rows_of(&t, &run, "egress").await.len(), 1);
    k.contacts.take(A1);
    // The runtime refuses, or can't be reached: the turn is still ended.
    for failed in [
        Failed::Refused {
            status: 500,
            message: "overloaded".into(),
        },
        Failed::Unreachable,
    ] {
        let run = chat_run(&t).await;
        let f = failed.clone();
        t.rt.hears(A1, move |_| Box::pin(async move { Err(f) }));
        let mut turn = t.turns.begin(&run, said("hello")).await.unwrap();
        reach();
        assert_eq!(turn.ask().await, Err(failed));
        assert!(turn.failed());
        assert_eq!(pieces(&mut turn).await, vec![Piece::Turned]);
        assert_eq!(turn.end().await, End::Failed);
        assert_eq!(rows_of(&t, &run, "egress").await.len(), 1);
    }
    // The caller closes before the reply is read: nothing more is read.
    let run = background(&t, PROBE.id).await;
    t.rt.hears_events(A1, vec![text("Never read"), Ok(Event::Done)]);
    let mut turn = t.turns.begin(&run, work()).await.unwrap();
    turn.ask().await.unwrap();
    reach();
    turn.close().await;
    assert_eq!(rows_of(&t, &run, "egress").await.len(), 1);
    assert_eq!(turn.next().await, None);
    // Closed before it was ever asked: the runtime isn't.
    let run = background(&t, PROBE.id).await;
    let asked = t.rt.seen().len();
    let mut turn = t.turns.begin(&run, work()).await.unwrap();
    reach();
    turn.close().await;
    assert_eq!(rows_of(&t, &run, "egress").await.len(), 1);
    assert_eq!(turn.next().await, None);
    assert_eq!(t.rt.seen().len(), asked);
}

#[tokio::test]
async fn a_chats_end_is_failed_waiting_or_finished_from_its_record() {
    // FR-009, FR-010.
    let t = t().await;
    let k = t.w.kernel.clone();
    t.w.kernel
        .act(
            &t.w.operator("ana").await,
            "probe",
            "add",
            json!({"text": "milk"}),
        )
        .await
        .unwrap();
    // Waiting: the agent asked in the turn, and nobody answered yet.
    let run = chat_run(&t).await;
    let asked: Arc<std::sync::Mutex<Option<String>>> = Arc::default();
    let (k2, a2) = (k.clone(), asked.clone());
    t.rt.then(A1, move |req| {
        Box::pin(async move {
            let who = k2.agent(&token("a1"), req.run).unwrap();
            let o = k2
                .act(&who, "probe", "remove", json!({"text": "milk"}))
                .await
                .unwrap();
            *a2.lock().unwrap() = o.result["ask"].as_str().map(str::to_string);
            Ok(crate::runs::scheduler::Reply {
                text: "I asked.".into(),
            })
        })
    });
    let mut turn = t.turns.begin(&run, said("remove the milk")).await.unwrap();
    assert_eq!(answer(&pieces(&mut turn).await), "I asked.");
    let ask = asked.lock().unwrap().clone().unwrap();
    assert_eq!(turn.end().await, End::Waiting(ask));
    assert_eq!(
        end_state(&t, &run).await,
        ("ended".into(), Some("waiting".into()))
    );
    // Finished, though the caller stopped listening half way.
    let run = chat_run(&t).await;
    t.rt.hears_events(A1, vec![text("One "), text("two"), Ok(Event::Done)]);
    let mut turn = t.turns.begin(&run, said("count")).await.unwrap();
    assert!(matches!(turn.next().await, Some(Piece::Said(_))));
    assert_eq!(turn.end().await, End::Finished);
    assert_eq!(
        end_state(&t, &run).await,
        ("ended".into(), Some("finished".into()))
    );
    // A chat's turn dropped before its end: its run is ended, failed.
    let run = chat_run(&t).await;
    let turn = t.turns.begin(&run, said("hello")).await.unwrap();
    drop(turn);
    let mut state = end_state(&t, &run).await;
    for _ in 0..100 {
        if state.0 == "ended" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        state = end_state(&t, &run).await;
    }
    assert_eq!(state, ("ended".into(), Some("failed".into())));
    // A background run's is its scheduler's to end.
    let run = background(&t, PROBE.id).await;
    let turn = t.turns.begin(&run, work()).await.unwrap();
    drop(turn);
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(end_state(&t, &run).await, ("running".into(), None));
}

/// The system messages a request opens with, before anything else.
fn opening(req: &RunRequest) -> Vec<String> {
    req.messages()
        .as_array()
        .unwrap()
        .iter()
        .take_while(|m| m["role"] == "system")
        .map(|m| m["content"].as_str().unwrap().to_string())
        .collect()
}

/// News waiting for a1: a declined ask, a change a restart left
/// unknown, and a session given back.
async fn news(t: &T) {
    declined_ask(t).await;
    t.w.db
        .admin(&format!(
            "INSERT INTO operations (owner, agent, run, feature, action, digest, state, started_at) \
             VALUES ('ana', '{A1}', 1, 'probe', 'add', 'd1', 'started', {})",
            crate::testing::world::START
        ))
        .await;
    t.w.kernel.recover().await.unwrap();
    t.w.kernel.session_given_back(&AgentId(A1.into()), "probe");
}

const NEWS: &str = "Notices from the gateway:\n\
    - Your owner declined probe.remove; don't retry it.\n\
    - Whether your probe.add was made is unknown: it was cut off. \
    Check before you try it again.\n\
    - Your owner took over the probe session and has given it back. \
    Look again before you carry on.";

#[tokio::test]
async fn a_chat_and_a_background_run_are_told_the_same_news_the_same_way_once() {
    // User Story 2, scenarios 1 to 3; specs/111 FR-001 to FR-005, FR-009.
    use crate::testing::world::B1;
    for chat_first in [true, false] {
        let t = t().await;
        news(&t).await;
        // Another person's agent hears nothing of it.
        let bens =
            t.w.kernel
                .start_chat(&AgentId(B1.into()), None)
                .await
                .unwrap()
                .row;
        let turn = t.turns.begin(&bens, said("hello")).await.unwrap();
        assert!(turn.request().notices.is_empty());
        assert_eq!(turn.end().await, End::Finished);
        // Whichever turn of a1's comes first is told, the other isn't.
        let (told, first_identity, untold) = if chat_first {
            let c = chat_run(&t).await;
            let first = t.turns.begin(&c, said("hello")).await.unwrap();
            let told = (opening(first.request()), first.request().identity.clone());
            assert_eq!(first.end().await, End::Finished);
            let b = background(&t, PROBE.id).await;
            let second = t.turns.begin(&b, work()).await.unwrap();
            (told.0, told.1, opening(second.request()))
        } else {
            let b = background(&t, PROBE.id).await;
            let mut first = t.turns.begin(&b, work()).await.unwrap();
            let told = (opening(first.request()), first.request().identity.clone());
            first.close().await;
            t.w.db
                .admin(&format!(
                    "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 0 \
                     WHERE id = {}",
                    b.id.0
                ))
                .await;
            let c = chat_run(&t).await;
            let second = t.turns.begin(&c, said("hello")).await.unwrap();
            (told.0, told.1, opening(second.request()))
        };
        // The gateway's lines in their one order: who is talking, the
        // time, the context, a background run's words, the news last.
        assert_eq!(told[0], first_identity);
        assert!(told[1].starts_with(sesh_core::NOW_PREFIX), "{told:?}");
        assert!(told[2].starts_with(sesh_core::CONTEXT_HEADER), "{told:?}");
        if !chat_first {
            assert_eq!(told[3], "Do the schedule's work.");
        }
        assert_eq!(told.last().map(String::as_str), Some(NEWS), "{told:?}");
        assert_eq!(told.len(), if chat_first { 4 } else { 5 });
        assert_eq!(told.iter().filter(|b| b.contains(NOTICES)).count(), 1);
        assert!(untold.iter().all(|b| !b.contains(NOTICES)), "{untold:?}");
        // But for the news, the second opens as the first would have.
        assert_eq!(untold.len(), if chat_first { 4 } else { 3 });
    }
}

/// A checked text with each page's own address made one word, so two
/// checks of one text compare.
fn paged(text: &str) -> String {
    let mark = format!("{CARDS}/p/core/link/");
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(&mark) {
        out.push_str(&rest[..at]);
        out.push_str("PAGE");
        let after = &rest[at..];
        rest = &after[after.find(')').unwrap_or(after.len())..];
    }
    out + rest
}

#[tokio::test]
async fn a_reply_is_checked_one_way_streamed_whole_or_kept() {
    // User Story 3; FR-005, SC-004: the same text, taken three ways,
    // reads the same, and as the whole-text check reads it.
    use crate::links::HOLD_MAX;
    use crate::links::pages::Pages;
    let t = t().await;
    let k = t.w.kernel.clone();
    let parts = [
        "Read [it](https://rea",
        "d.example/a?utm_source=reply) and https://evil.exa",
        "mple/?d=c2VjcmV0c2VjcmV0c2VjcmV0c2VjcmV0MTIzNDU2 now. ",
        "You said https://person.example/p",
    ];
    // A reply longer than the check holds, ending in an address it read.
    let long = format!(
        "{}see https://read.example/a",
        "word ".repeat(HOLD_MAX / 5 + 10)
    );
    for (text, parts) in [
        (parts.concat(), parts.to_vec()),
        (long.clone(), vec![long.as_str()]),
    ] {
        // A piece longer than the check holds can't wait for its end
        // while somebody watches: that one is taken whole and kept.
        let watched = parts.len() > 1;
        let reads = "{\"result\": \"see https://read.example/a?utm_source=feed\"}";
        let person = "what about https://person.example/p ?";
        // What the whole-text check makes of it.
        let run = chat_run(&t).await;
        k.reads.note(run.id.0, reads);
        k.reads.note(run.id.0, person);
        let checked = k.with_judge(run.id, |j| crate::links::check(&text, j));
        let mut pages = Pages::new(run.owner.clone(), Some(run.agent.clone()));
        let want = paged(&k.write_pieces(&mut pages, checked).await);
        // Streamed, split where it came split.
        let mut events: Vec<_> = parts.iter().map(|p| self::text(p)).collect();
        events.extend([finish(), Ok(Event::Done)]);
        t.rt.hears_events(A1, events);
        let mut turn = t.turns.begin(&run, said(person)).await.unwrap();
        let streamed = answer(&pieces(&mut turn).await);
        assert_eq!(turn.end().await, End::Finished);
        if watched {
            assert_eq!(paged(&streamed), want);
        }
        // Whole, as one chunk that carries its finish.
        let run = chat_run(&t).await;
        k.reads.note(run.id.0, reads);
        let whole = text.clone();
        t.rt.hears(A1, move |_| {
            Box::pin(async move {
                Ok(Heard::of(
                    false,
                    vec![Ok(Event::Chunk(json!({"choices": [{"index": 0,
                        "finish_reason": "stop", "delta": {"content": whole}}]})))],
                ))
            })
        });
        let mut turn = t.turns.begin(&run, said(person)).await.unwrap();
        let got = answer(&pieces(&mut turn).await);
        assert_eq!(turn.end().await, End::Finished);
        assert_eq!(paged(&got), want);
        // Kept: a background run's, read to its end.
        let run = background(&t, PROBE.id).await;
        k.reads.note(run.id.0, reads);
        k.reads.note(run.id.0, person);
        let mut events: Vec<_> = parts.iter().map(|p| self::text(p)).collect();
        events.extend([finish(), Ok(Event::Done)]);
        t.rt.hears_events(A1, events);
        let mut turn = t.turns.begin(&run, work()).await.unwrap();
        let kept = turn.text().await.unwrap();
        turn.close().await;
        assert_eq!(paged(&kept), want);
        t.w.db
            .admin(&format!(
                "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 0 \
                 WHERE id = {}",
                run.id.0
            ))
            .await;
        // And it says what it should: the read address opens without
        // its tracker, the person's as written, the other by its page.
        assert!(
            !want.contains("evil.example/") && !want.contains("utm_source"),
            "{want}"
        );
        assert!(want.contains("https://read.example/a"), "{want}");
    }
    // The long one's address was read: it stays, though it ends the
    // text and the text is longer than the check holds.
    let run = chat_run(&t).await;
    k.reads.note(run.id.0, "see https://read.example/a");
    let whole = long.clone();
    t.rt.hears(A1, move |_| {
        Box::pin(async move {
            Ok(Heard::of(
                false,
                vec![Ok(Event::Chunk(json!({"choices": [{"index": 0,
                    "finish_reason": "stop", "delta": {"content": whole}}]})))],
            ))
        })
    });
    let mut turn = t.turns.begin(&run, said("hello")).await.unwrap();
    let got = answer(&pieces(&mut turn).await);
    assert_eq!(got, long);
}

#[tokio::test]
async fn a_reply_is_checked_for_a_few_choices_and_any_more_say_nothing() {
    // #251: each choice's held text is kept until the reply ends, so a
    // runtime that names a new one in every event is kept nothing for
    // past the most a reply is checked for; what isn't checked never
    // goes.
    use crate::links::pages::CHOICES_MAX;
    let t = t().await;
    let run = chat_run(&t).await;
    let mut events: Vec<_> = (0..40)
        .map(|i| {
            Ok(Event::Chunk(json!({"id": "c1", "choices": [{"index": i,
                "delta": {"content": format!("<{i}>"), "reasoning_content": format!("({i})")}}]})))
        })
        .collect();
    events.push(Ok(Event::Done));
    t.rt.hears_events(A1, events);
    let mut turn = t.turns.begin(&run, said("hello")).await.unwrap();
    let got = pieces(&mut turn).await;
    let body: String = got
        .iter()
        .filter_map(|p| match p {
            Piece::Said(c) => Some(c.to_string()),
            _ => None,
        })
        .collect();
    for i in 0..40 {
        let said = body.contains(&format!("<{i}>")) && body.contains(&format!("({i})"));
        let unsaid = !body.contains(&format!("<{i}>")) && !body.contains(&format!("({i})"));
        assert!(if i < CHOICES_MAX { said } else { unsaid }, "{i}: {body}");
    }
    assert_eq!(got.last(), Some(&Piece::Done));
}

// ---------------------------------------------------------------------------
// What was said in a chat's turn (specs/122 FR-001, FR-004, FR-007,
// FR-008, FR-015; contracts/said.md).

mod said_tests {
    use super::*;
    use crate::cx::{Cx, Effect, Refusal};
    use crate::declare::{Hooks, Keeps, Mark, Said, SaidWho, TurnEnded};
    use futures_util::future::BoxFuture;
    use std::cell::RefCell;

    thread_local! {
        /// What each test feature's after-a-turn hook was told.
        static TOLD: RefCell<Vec<(&'static str, Option<Said>)>> = const { RefCell::new(vec![]) };
    }

    fn keeper_hook<'a>(
        _: &'a mut Cx<'_>,
        t: TurnEnded,
    ) -> BoxFuture<'a, Result<Vec<Effect>, Refusal>> {
        TOLD.with(|c| c.borrow_mut().push(("keeper", t.said)));
        Box::pin(async { Ok(vec![]) })
    }

    fn plain_hook<'a>(
        _: &'a mut Cx<'_>,
        t: TurnEnded,
    ) -> BoxFuture<'a, Result<Vec<Effect>, Refusal>> {
        TOLD.with(|c| c.borrow_mut().push(("plain", t.said)));
        Box::pin(async { Ok(vec![]) })
    }

    static KEEPER: Feature = Feature {
        id: "keeper",
        about: &Words::new("Keeps past chats, for the turn's tests."),
        keeps: Keeps {
            chats: true,
            ..Keeps::NONE
        },
        hooks: Hooks {
            after_turn: Some(keeper_hook),
            ..Hooks::NONE
        },
        ..Feature::NONE
    };

    static PLAIN: Feature = Feature {
        id: "plain",
        about: &Words::new("Hooks the turn's end, for the turn's tests."),
        hooks: Hooks {
            after_turn: Some(plain_hook),
            ..Hooks::NONE
        },
        ..Feature::NONE
    };

    static KEEPING: &[&Feature] = &[&KEEPER, &PLAIN];

    fn told() -> Vec<(&'static str, Option<Said>)> {
        TOLD.with(|c| c.borrow_mut().drain(..).collect())
    }

    async fn k() -> T {
        let w = world(KEEPING, |_| {}).await;
        let rt = Arc::new(FakeRuntime::default());
        let turns = Turns::new(w.kernel.clone(), rt.clone());
        T { w, rt, turns }
    }

    async fn chat(t: &T, chat: Option<&'static str>) -> Run {
        t.w.kernel
            .start_chat(&AgentId(A1.into()), chat)
            .await
            .unwrap()
            .row
    }

    /// A request like Open WebUI's: a system line, two turns with a tool
    /// call and its result, a card and a file, and the person's new
    /// message.
    fn history() -> Asked {
        let raw = json!({"model": A1, "stream": true, "messages": [
            {"role": "system", "content": "be kind"},
            {"role": "user", "content": [
                {"type": "text", "text": "the plumber quoted $340"},
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,AAAA"}}],
             "files": [{"type": "file", "name": "quote.pdf", "id": "f1"}]},
            {"role": "assistant", "content": "", "tool_calls": [{"id": "c1"}]},
            {"role": "tool", "content": "PAGE TEXT FROM A SITE", "tool_call_id": "c1"},
            {"role": "assistant", "content": "Noted.",
             "embeds": ["http://people.test/c/weather/forecast/9#SECRET"]},
            {"role": "user", "content": "when can he come?"}
        ]});
        let (body, attached, marks) =
            crate::relay::cleaned_marked(raw.to_string().as_bytes()).unwrap();
        Asked::Chat {
            body,
            passed: HeaderMap::new(),
            attached,
            marks,
        }
    }

    #[tokio::test]
    async fn a_chat_turn_tells_the_keeper_what_was_said_and_no_other_feature() {
        let t = k().await;
        let run = chat(&t, Some("c-keep")).await;
        t.rt.hears_events(A1, vec![text("On the 9th."), finish(), Ok(Event::Done)]);
        let mut turn = t.turns.begin(&run, history()).await.unwrap();
        let _ = pieces(&mut turn).await;
        turn.end().await;
        let got = told();
        let keeper: Vec<&Option<Said>> = got
            .iter()
            .filter(|(f, _)| *f == "keeper")
            .map(|(_, s)| s)
            .collect();
        let plain: Vec<&Option<Said>> = got
            .iter()
            .filter(|(f, _)| *f == "plain")
            .map(|(_, s)| s)
            .collect();
        assert_eq!(plain, vec![&None], "only the keeper is told what was said");
        let said = keeper[0].as_ref().expect("the keeper is told");
        assert_eq!((said.chat.as_str(), said.agent.as_str()), ("c-keep", A1));
        let got: Vec<(SaidWho, &str, &[Mark])> = said
            .messages
            .iter()
            .map(|m| (m.who.clone(), m.text.as_str(), m.marks.as_slice()))
            .collect();
        assert_eq!(
            got,
            vec![
                (
                    SaidWho::Person,
                    "the plumber quoted $340",
                    &[Mark::File(Some("quote.pdf".into())), Mark::File(None)][..]
                ),
                (
                    SaidWho::Agent,
                    "Noted.",
                    &[Mark::Card(Some("weather".into()))][..]
                ),
                (SaidWho::Person, "when can he come?", &[][..]),
                (SaidWho::Agent, "On the 9th.", &[][..]),
            ]
        );
        let all = format!("{said:?}");
        assert!(!all.contains("PAGE TEXT") && !all.contains("SECRET") && !all.contains("be kind"));
    }

    #[tokio::test]
    async fn nothing_is_said_for_a_temporary_chat_a_failed_turn_or_a_background_run() {
        let t = k().await;
        // A temporary chat: no stored id.
        let run = chat(&t, None).await;
        t.rt.hears_events(A1, vec![text("hi"), finish(), Ok(Event::Done)]);
        let mut turn = t.turns.begin(&run, history()).await.unwrap();
        let _ = pieces(&mut turn).await;
        turn.end().await;
        assert!(told().iter().all(|(_, s)| s.is_none()));
        // A turn cut off: failed, nothing said.
        let run = chat(&t, Some("c-cut")).await;
        t.rt.hears_events(A1, vec![text("half"), Err(Cut::Broke)]);
        let mut turn = t.turns.begin(&run, history()).await.unwrap();
        let _ = pieces(&mut turn).await;
        assert!(turn.failed());
        turn.end().await;
        assert!(told().iter().all(|(_, s)| s.is_none()));
        // A background run: never.
        let run = background(&t, "keeper").await;
        t.rt.hears_events(A1, vec![text("done"), finish(), Ok(Event::Done)]);
        let mut turn = t.turns.begin(&run, work()).await.unwrap();
        let _ = turn.text().await;
        turn.close().await;
        assert!(told().iter().all(|(_, s)| s.is_none()));
    }
}
