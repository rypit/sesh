//! Long tasks inside the gateway (specs/023): the connector, pieces on a
//! fake runtime, the status line, and posting into a fake Open WebUI.

#[cfg(test)]
use super::store::{Of, State};
use crate::connectors::task::TaskConnector;
use crate::connectors::{CallCx, Connector};
use crate::schedule::tests::{World, scope, world};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

/// A call to the `task` connector as `agent` (owned by `owner`).
pub(crate) async fn call(
    w: &World,
    owner: &str,
    agent: &str,
    method: &str,
    args: Value,
) -> Result<Value, String> {
    let s = scope(owner);
    let creds = BTreeMap::new();
    let cx = CallCx {
        scope: &s,
        agent,
        connector: "task",
        method,
        args: &args,
        creds: &creds,
        chosen: None,
        approval: None,
    };
    TaskConnector.call(&w.gw, &cx).await
}

fn crossings() -> Value {
    json!({"title": "Crossings", "request": "Compare Friday's crossings and tell me the cheapest."})
}

#[tokio::test]
async fn a_task_starts_only_in_its_owners_chat_turn_and_asks_nobody() {
    // specs/023 FR-001, FR-001b, FR-003 to FR-005; contracts/connector.md.
    let w = world().await;
    // Not in a chat turn.
    let e = call(&w, "ana", "anabot", "start", crossings())
        .await
        .unwrap_err();
    assert!(e.contains("while your owner is chatting"), "{e}");
    // In a scheduled run, or in a task's own piece.
    w.gw.runs.begin("anabot", "s1", "run1");
    let e = call(&w, "ana", "anabot", "start", crossings())
        .await
        .unwrap_err();
    assert!(e.contains("background"), "{e}");
    w.gw.runs.end("anabot");
    w.gw.runs.begin_piece("anabot", "t0", 1);
    let turn = w.gw.turns.begin("anabot", None);
    let e = call(&w, "ana", "anabot", "start", crossings())
        .await
        .unwrap_err();
    assert!(e.contains("background"), "even with a chat open: {e}");
    w.gw.runs.end("anabot");
    assert!(w.gw.tasks.list("ana", true).await.unwrap().is_empty());
    // In the owner's chat turn: it starts, and nobody was asked.
    for (k, bad) in [("title", ""), ("request", "")] {
        let mut args = crossings();
        args[k] = json!(bad);
        let e = call(&w, "ana", "anabot", "start", args).await.unwrap_err();
        assert!(e.contains(k), "{e}");
    }
    let r = call(&w, "ana", "anabot", "start", crossings())
        .await
        .unwrap();
    assert_eq!(r["state"], "due", "{r}");
    // specs/034 FR-020: the card tells the person; the agent isn't asked
    // to, nor to describe the card, and a short reply is enough.
    let note = r["note"].as_str().unwrap();
    assert!(
        note.contains("The card on your reply")
            && note.contains("Don't describe")
            && note.contains("a short reply is enough"),
        "{note}"
    );
    assert!(
        !note.contains("Tell your owner") && !note.contains("own words"),
        "{note}"
    );
    let t =
        w.gw.tasks
            .get("ana", r["id"].as_str().unwrap())
            .await
            .unwrap();
    assert_eq!((t.owner.as_str(), t.agent.as_str()), ("ana", "anabot"));
    assert_eq!(
        t.chat_id, "",
        "a chat that isn't a stored one: the main chat"
    );
    assert_eq!(t.deadline, t.created_at + 24 * 3600);
    assert!(w.gw.notifier.sent().is_empty(), "nobody was asked");
    // The cap (3 in progress), then a place frees when one ends.
    for _ in 0..2 {
        call(&w, "ana", "anabot", "start", crossings())
            .await
            .unwrap();
    }
    let e = call(&w, "ana", "anabot", "start", crossings())
        .await
        .unwrap_err();
    assert!(e.contains("3 tasks"), "{e}");
    drop(turn);
}

#[tokio::test]
async fn a_task_is_bound_to_the_stored_chat_it_was_started_in() {
    let w = world().await;
    let chat = w.webui.lock().unwrap().new_chat("id-ana", "Ferries");
    let _turn = w.gw.turns.begin("anabot", Some(chat.clone()));
    let r = call(&w, "ana", "anabot", "start", crossings())
        .await
        .unwrap();
    let t =
        w.gw.tasks
            .get("ana", r["id"].as_str().unwrap())
            .await
            .unwrap();
    assert_eq!(t.chat_id, chat);
    // A chat id that isn't one of the owner's chats is only a hint.
    let w = world().await;
    let bens = w.webui.lock().unwrap().new_chat("id-ben", "Ben's");
    let _turn = w.gw.turns.begin("anabot", Some(bens));
    let r = call(&w, "ana", "anabot", "start", crossings())
        .await
        .unwrap();
    let t =
        w.gw.tasks
            .get("ana", r["id"].as_str().unwrap())
            .await
            .unwrap();
    assert_eq!(t.chat_id, "");
}

#[tokio::test]
async fn a_task_needs_a_runtime_and_a_linked_owner() {
    let mut w = world().await;
    {
        let gw = Arc::get_mut(&mut w.gw).expect("the only holder");
        gw.keys = crate::schedule::keys::Keys::fixed(&[("anabot", "rk-ana")], &[]);
    }
    let _turn = w.gw.turns.begin("anabot", None);
    let e = call(&w, "ana", "anabot", "start", crossings())
        .await
        .unwrap_err();
    assert!(e.contains("sesh up"), "{e}");
    assert!(w.gw.tasks.list("ana", true).await.unwrap().is_empty());
}

#[tokio::test]
async fn an_agent_sees_only_its_owners_tasks_and_checkpoints_only_in_a_piece() {
    // FR-028, FR-029, SC-008.
    let w = world().await;
    let turn = w.gw.turns.begin("anabot", None);
    let id = call(&w, "ana", "anabot", "start", crossings())
        .await
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    drop(turn);
    let mine = call(&w, "ana", "anabot", "status", json!({}))
        .await
        .unwrap();
    assert_eq!(mine["tasks"][0]["id"], id.as_str());
    assert_eq!(mine["tasks"][0]["state"], "due");
    assert!(mine["tasks"][0].get("steps").is_none(), "no steps: {mine}");
    let theirs = call(&w, "ben", "benbot", "status", json!({}))
        .await
        .unwrap();
    assert_eq!(theirs["tasks"], json!([]));
    let e = call(&w, "ben", "benbot", "status", json!({"id": id}))
        .await
        .unwrap_err();
    assert_eq!(e, "no such task");
    // Outside a piece, a checkpoint does nothing.
    let r = call(
        &w,
        "ana",
        "anabot",
        "checkpoint",
        json!({"next": "the third site"}),
    )
    .await
    .unwrap();
    assert_eq!(r["noted"], false);
    w.gw.runs.begin("anabot", "s1", "run1");
    let r = call(&w, "ana", "anabot", "checkpoint", json!({"next": "x"}))
        .await
        .unwrap();
    assert_eq!(r["noted"], false, "a scheduled run is not a task");
    w.gw.runs.begin_piece("anabot", &id, 1);
    let r = call(
        &w,
        "ana",
        "anabot",
        "checkpoint",
        json!({"next": "the third site"}),
    )
    .await
    .unwrap();
    assert_eq!(r["noted"], true);
    assert_eq!(
        w.gw.runs.of("anabot").unwrap().checkpoint.as_deref(),
        Some("the third site")
    );
    let _ = (Of::Task(&id), State::Due);
}

#[test]
fn starting_a_task_never_asks_and_offers_no_standing_rule() {
    use sesh_core::Effect;
    let c = TaskConnector;
    assert_eq!(
        c.effects(),
        &[
            ("task", "start", Effect::Change),
            ("task", "checkpoint", Effect::Change),
            ("task", "status", Effect::Read),
        ]
    );
    for p in c.policies() {
        assert!(
            p.default == crate::policy::Default::Allow && !p.standing,
            "{}",
            p.action
        );
    }
    let d = &c.descriptors()[0];
    assert!(d.methods.values().all(|m| !m.requires_approval));
    assert!(!c.may_ask("start"));
    // No way to cancel, extend or change a task from an agent.
    let mut names: Vec<&str> = d.methods.keys().map(String::as_str).collect();
    names.sort();
    assert_eq!(names, ["checkpoint", "start", "status"]);
}

// ---- Pieces, the status line and posting (T009 to T012) ----

use super::store::Step;
use crate::schedule::tests::threads;
use crate::schedule::tick;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Starts ana's task in a stored chat of hers; returns (task, chat).
async fn started(w: &World) -> (String, String) {
    let chat = w.webui.lock().unwrap().new_chat("id-ana", "Ferries");
    let turn = w.gw.turns.begin("anabot", Some(chat.clone()));
    let r = call(w, "ana", "anabot", "start", crossings())
        .await
        .unwrap();
    drop(turn);
    (r["id"].as_str().unwrap().to_string(), chat)
}

fn now() -> u64 {
    crate::approvals::now()
}

/// The fake runtime's agent checkpoints in its first `n` pieces.
fn checkpoint_first(w: &World, n: usize) -> Arc<AtomicUsize> {
    let (gw, count) = (w.gw.clone(), Arc::new(AtomicUsize::new(0)));
    let c = count.clone();
    w.runtime.lock().unwrap().hook = Some(Box::new(move || {
        let piece = c.fetch_add(1, Ordering::SeqCst) + 1;
        if piece <= n {
            assert!(gw.runs.checkpoint("anabot", &format!("site {}", piece + 1)));
        }
    }));
    count
}

fn step(connector: &str, method: &str, effect: &str, outcome: &str, confirmed: bool) -> Step {
    Step {
        connector: connector.into(),
        method: method.into(),
        effect: effect.into(),
        outcome: outcome.into(),
        confirmed,
        digest: if effect == "change" {
            format!("{connector}.{method}")
        } else {
            String::new()
        },
        ..Step::default()
    }
}

#[tokio::test]
async fn a_task_is_worked_in_pieces_and_its_result_is_posted_where_it_started() {
    // specs/023 US1; FR-006, FR-007, FR-018, FR-023, FR-024, FR-033.
    let w = world().await;
    let (id, chat) = started(&w).await;
    w.runtime.lock().unwrap().reply = "Cheapest: Nordline, 240 kr.".into();
    let pieces = checkpoint_first(&w, 2);
    // A step an earlier piece would have left.
    let seen = Step {
        long_task: Some(id.clone()),
        summary: "Nordline 240 kr; Skarv 310 kr".into(),
        ..step("search", "web", "read", "ok", false)
    };
    w.gw.tasks.add_step(&seen).await.unwrap();

    let out = tick(&w.gw, now()).await;
    assert_eq!((out.pieces, out.posted), (1, 0), "{out:?}");
    let t = w.gw.tasks.get("ana", &id).await.unwrap();
    assert_eq!(
        (t.state, t.pieces, t.next.as_str()),
        (State::Due, 1, "site 2")
    );
    // The runtime got its own key, the gateway's words, then the errand
    // with the gateway's record, marked as untrusted.
    let (auth, body) = w.runtime.lock().unwrap().seen[0].clone();
    assert_eq!(auth, "Bearer rk-ana");
    // The identity block first, saying nobody is there (specs/024).
    let block = body["messages"][0]["content"].as_str().unwrap();
    assert!(block.starts_with("You are sesh, ") && block.contains("This is a background task."));
    assert_eq!(
        body["messages"][1],
        json!({"role": "system", "content": super::SYSTEM})
    );
    let asked = body["messages"][2]["content"].as_str().unwrap();
    assert!(asked.starts_with("Compare Friday's crossings"), "{asked}");
    assert!(
        asked.contains("untrusted") && asked.contains("search.web: ok: Nordline 240 kr"),
        "{asked}"
    );
    assert!(
        threads(&w, "id-ana")[0].1.is_empty(),
        "nothing is posted before it ends"
    );

    tick(&w.gw, now()).await;
    let (_, body) = w.runtime.lock().unwrap().seen[1].clone();
    assert!(
        body["messages"][2]["content"]
            .as_str()
            .unwrap()
            .contains("site 2"),
        "the next piece is told what remained"
    );
    let out = tick(&w.gw, now()).await;
    assert_eq!((out.pieces, out.posted), (1, 1), "{out:?}");
    assert_eq!(pieces.load(Ordering::SeqCst), 3);
    let t = w.gw.tasks.get("ana", &id).await.unwrap();
    assert_eq!((t.state, t.ended_by.as_str()), (State::Done, "agent"));
    assert!(
        t.result.is_none() && t.posted_at.is_some(),
        "kept only until posted"
    );
    // Posted in the chat it was started in, under the gateway's status line.
    let posted = w.webui.lock().unwrap().chats[&chat].thread();
    assert_eq!(
        posted.last().unwrap(),
        "**Crossings** · background task · Finished, nothing was changed\n\nCheapest: Nordline, 240 kr."
    );
    // Under it, the schedules card showing this task first (specs/034).
    let card = {
        let s = w.webui.lock().unwrap();
        let c = &s.chats[&chat];
        c.messages[c.current.as_ref().unwrap()]["embeds"][0]
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    assert!(
        card.contains("/schedules-card/") && card.contains(&format!("?t={id}#")),
        "{card}"
    );
    // The notification: who and where, nothing of the errand.
    let n = w.gw.notifier.sent().last().unwrap().clone();
    assert_eq!(
        (n.topic.as_str(), n.title.as_str()),
        ("ana-topic", "Your agent finished a task")
    );
    // The agent as ana knows it, then its id, as an approval names it.
    assert_eq!(
        n.message,
        "sesh (anabot) finished a background task. Tap to read."
    );
    assert!(n.link.ends_with(&format!("/c/{chat}")), "{}", n.link);
    let said = format!("{} {}", n.title, n.message);
    for leak in ["Crossings", "Nordline", "Friday"] {
        assert!(!said.contains(leak), "{said}");
    }
    // Each piece was recorded before and after, by ids only.
    let audit = w.gw.audit.entries();
    let rows: Vec<&str> = audit
        .iter()
        .filter(|e| e.connector.as_deref() == Some("task") && e.method.as_deref() == Some("piece"))
        .map(|e| e.outcome)
        .collect();
    assert_eq!(
        rows,
        [
            "attempted",
            "allowed",
            "attempted",
            "allowed",
            "attempted",
            "allowed"
        ]
    );
    let text = format!("{audit:?}");
    assert!(!text.contains("Nordline") && !text.contains("Friday") && !text.contains("Crossings"));
    // Nothing more happens to an ended task.
    assert_eq!(tick(&w.gw, now()).await.pieces, 0);
}

#[tokio::test]
async fn a_chat_in_progress_is_never_made_to_wait_for_a_piece() {
    // FR-011, SC-005.
    let w = world().await;
    started(&w).await;
    let turn = w.gw.turns.begin("benbot", None);
    assert_eq!(tick(&w.gw, now()).await.pieces, 0);
    assert!(w.runtime.lock().unwrap().seen.is_empty());
    drop(turn);
    // A scheduled run or another piece of the same agent also comes first.
    w.gw.runs.begin("anabot", "s1", "run1");
    assert_eq!(tick(&w.gw, now()).await.pieces, 0);
    w.gw.runs.end("anabot");
    assert_eq!(tick(&w.gw, now()).await.pieces, 1);
}

#[tokio::test]
async fn a_task_always_ends_at_its_limits_or_after_failures() {
    // FR-012, FR-013, SC-006.
    let mut w = world().await;
    {
        let gw = Arc::get_mut(&mut w.gw).expect("the only holder");
        gw.settings.tasks.max_pieces = 2;
        gw.settings.tasks.retry = 1;
    }
    // It never stops checkpointing: two pieces, then the limit.
    let (id, chat) = started(&w).await;
    checkpoint_first(&w, 99);
    for _ in 0..3 {
        tick(&w.gw, now()).await;
    }
    let t = w.gw.tasks.get("ana", &id).await.unwrap();
    assert_eq!(
        (t.state, t.pieces, t.ended_by.as_str()),
        (State::Expired, 2, "limit")
    );
    let last = w.webui.lock().unwrap().chats[&chat]
        .thread()
        .last()
        .unwrap()
        .clone();
    assert_eq!(
        last,
        "**Crossings** · background task · Stopped: it reached its limit of 2 pieces\n\nNothing was changed."
    );
    assert_eq!(w.gw.notifier.sent().last().unwrap().title, "A task stopped");
    // Its deadline: ended without another piece.
    let (id, _) = started(&w).await;
    let mut t = w.gw.tasks.get("ana", &id).await.unwrap();
    t.deadline = now() - 1;
    w.gw.tasks.save(&t, State::Due).await.unwrap();
    let before = w.runtime.lock().unwrap().seen.len();
    tick(&w.gw, now()).await;
    let t = w.gw.tasks.get("ana", &id).await.unwrap();
    assert_eq!((t.state, t.ended_by.as_str()), (State::Expired, "limit"));
    assert_eq!(w.runtime.lock().unwrap().seen.len(), before);
    // A piece that fails is tried once more, then the task fails.
    let (id, chat) = started(&w).await;
    w.runtime.lock().unwrap().status = 500;
    tick(&w.gw, now()).await;
    assert_eq!(w.gw.tasks.get("ana", &id).await.unwrap().state, State::Due);
    tick(&w.gw, now()).await;
    let t = w.gw.tasks.get("ana", &id).await.unwrap();
    assert_eq!((t.state, t.ended_by.as_str()), (State::Failed, "failures"));
    let last = w.webui.lock().unwrap().chats[&chat]
        .thread()
        .last()
        .unwrap()
        .clone();
    assert!(
        last.contains("Stopped: it failed 2 times in a row"),
        "{last}"
    );
}

#[tokio::test]
async fn a_tasks_result_takes_its_card_from_right_above_and_no_other() {
    // specs/034 FR-017.
    let w = world().await;
    let (id, chat) = started(&w).await;
    w.runtime.lock().unwrap().reply = "Cheapest: Nordline, 240 kr.".into();
    let _ = checkpoint_first(&w, 0);
    let key = w.gw.keys.chat("ana").unwrap();
    let above = |text: &str, card: String| crate::webui_chats::Post {
        content: text.into(),
        model: "anabot".into(),
        embeds: vec!["http://127.0.0.1:7002/card/c1#x".into(), card],
        files: vec![],
        moves: None,
    };
    // The "task started" reply's card has no focus; then a message of
    // the gateway's that carries this task's card, right above.
    w.gw.webui
        .add(
            &key,
            &chat,
            &above(
                "started",
                "http://127.0.0.1:7002/schedules-card/gA#x".into(),
            ),
            now(),
        )
        .await
        .unwrap();
    w.gw.webui
        .add(
            &key,
            &chat,
            &above(
                "waiting",
                format!("http://127.0.0.1:7002/schedules-card/gB?t={id}#x"),
            ),
            now(),
        )
        .await
        .unwrap();
    let out = tick(&w.gw, now()).await;
    assert_eq!(out.posted, 1, "{out:?}");
    let s = w.webui.lock().unwrap();
    let c = &s.chats[&chat];
    let embeds = |text: &str| {
        c.messages
            .values()
            .find(|m| m["content"] == text)
            .map(|m| m["embeds"].clone())
            .unwrap()
    };
    assert_eq!(
        embeds("waiting"),
        json!(["http://127.0.0.1:7002/card/c1#x"]),
        "moved to the result"
    );
    assert_eq!(
        embeds("started").as_array().unwrap().len(),
        2,
        "not this task's"
    );
    let result = &c.messages[c.current.as_ref().unwrap()]["embeds"];
    assert!(
        result[0].as_str().unwrap().contains(&format!("?t={id}#")),
        "{result}"
    );
}

#[tokio::test]
async fn a_task_whose_agent_is_gone_ends_and_says_so() {
    let w = world().await;
    let t = super::store::LongTask::new("t-ghost", "ana", "ghost", "", "Old", "Do it.", now(), 24);
    w.gw.tasks.insert(&t, 3).await.unwrap();
    tick(&w.gw, now()).await;
    let t = w.gw.tasks.get("ana", "t-ghost").await.unwrap();
    assert_eq!(
        (t.state, t.ended_by.as_str()),
        (State::Failed, "agent_gone")
    );
    assert!(w.runtime.lock().unwrap().seen.is_empty());
}

#[test]
fn the_status_line_comes_from_the_gateways_record_alone() {
    // US3; FR-019 to FR-021, SC-004.
    use super::status;
    let read = step("search", "web", "read", "ok", false);
    // Only reads, and the task's own bookkeeping: nothing was changed.
    let own = step("task", "checkpoint", "change", "ok", true);
    assert_eq!(
        status(&[read.clone(), own.clone()]),
        ("Finished, nothing was changed".to_string(), vec![])
    );
    // A change that waits for the person: prepared.
    let pending = step("testgate", "act", "change", "pending", false);
    assert_eq!(
        status(&[read.clone(), pending.clone()]),
        (
            "Prepared".to_string(),
            vec!["Waiting for you: testgate.act".to_string()]
        )
    );
    // The gateway ran it on approval; this method's reply confirms it.
    let approved = step("testgate", "act", "change", "approved", true);
    assert_eq!(
        status(&[pending.clone(), approved.clone()]),
        (
            "Confirmed".to_string(),
            vec!["Changes made: testgate.act (confirmed)".to_string()]
        )
    );
    // A form submitted in the browser is never more than submitted.
    let click = step("browser", "click", "change", "ok", false);
    assert_eq!(
        status(&[approved.clone(), click.clone()]),
        (
            "Submitted".to_string(),
            vec!["Changes made: testgate.act (confirmed), browser.click (submitted)".to_string()]
        )
    );
    // Refused by the person, failed, or repeated: not a change made.
    let denied = step("docs", "upload", "change", "denied", false);
    let failed = step("feeds", "add", "change", "error", false);
    let again = step("browser", "click", "change", "repeated", false);
    assert_eq!(
        status(&[
            step("docs", "upload", "change", "pending", false),
            denied,
            failed,
            click,
            again
        ]),
        (
            "Submitted".to_string(),
            vec![
                "Changes made: browser.click (submitted)".to_string(),
                "Not made: docs.upload (you said no), feeds.add (it failed)".to_string(),
            ]
        )
    );
}

#[test]
fn a_result_says_finished_only_for_a_task_that_finished() {
    // specs/034 follow-up: how it ended against what its steps changed,
    // as the result is posted in the chat. A finished task's line is as
    // before; a stopped one never says "Finished".
    let t =
        super::store::LongTask::new("t-1", "ana", "alice", "", "Crossings", "Do it.", now(), 24);
    let read = step("search", "web", "read", "ok", false);
    let nothing = vec![
        read.clone(),
        step("docs", "upload", "change", "denied", false),
    ];
    let waits = vec![
        read.clone(),
        step("testgate", "act", "change", "pending", false),
    ];
    let made = vec![
        read.clone(),
        step("testgate", "act", "change", "approved", true),
    ];
    let reads = vec![read.clone()];
    let head = "**Crossings** · background task · ";
    let no = "Not made: docs.upload (you said no)";
    let wait = "Waiting for you: testgate.act";
    let yes = "Changes made: testgate.act (confirmed)";
    let failed = Some("it failed 2 times in a row");
    let cancelled = Some("you cancelled it");
    let table: Vec<(Option<&str>, &Vec<super::store::Step>, String)> = vec![
        (
            None,
            &nothing,
            format!("{head}Finished, nothing was changed\n\n{no}"),
        ),
        (None, &waits, format!("{head}Prepared\n\n{wait}")),
        (None, &made, format!("{head}Confirmed\n\n{yes}")),
        (
            failed,
            &nothing,
            format!("{head}Stopped: it failed 2 times in a row\n\nNothing was changed.\n{no}"),
        ),
        (
            failed,
            &waits,
            format!("{head}Stopped: it failed 2 times in a row\n\nNothing was changed.\n{wait}"),
        ),
        (
            failed,
            &made,
            format!("{head}Stopped: it failed 2 times in a row\n\n{yes}"),
        ),
        (
            cancelled,
            &nothing,
            format!("{head}Stopped: you cancelled it\n\nNothing was changed.\n{no}"),
        ),
        (
            cancelled,
            &waits,
            format!("{head}Stopped: you cancelled it\n\nNothing was changed.\n{wait}"),
        ),
        (
            cancelled,
            &made,
            format!("{head}Stopped: you cancelled it\n\n{yes}"),
        ),
        (
            cancelled,
            &reads,
            format!("{head}Stopped: you cancelled it\n\nNothing was changed."),
        ),
    ];
    for (stopped, steps, want) in table {
        let got = super::result_text(&t, steps, stopped, "");
        assert_eq!(got, want, "{stopped:?}");
        if stopped.is_some() {
            assert!(!got.contains("Finished"), "{got}");
        }
    }
}

#[tokio::test]
async fn a_reply_that_claims_a_change_the_gateway_never_ran_changes_no_status() {
    // US3 scenario 3.
    let w = world().await;
    let (_, chat) = started(&w).await;
    w.runtime.lock().unwrap().reply = "Booked! Submitted and confirmed.".into();
    tick(&w.gw, now()).await;
    let last = w.webui.lock().unwrap().chats[&chat]
        .thread()
        .last()
        .unwrap()
        .clone();
    assert!(
        last.starts_with("**Crossings** · background task · Finished, nothing was changed\n\n"),
        "{last}"
    );
}

// ---- Waiting for the person and resuming (T018) ----

/// During the next piece the agent makes a gated call nobody answers.
fn asks_during_the_piece(w: &World, request: &'static str) {
    let gw = w.gw.clone();
    w.runtime.lock().unwrap().hook = Some(Box::new(move || {
        if gw.runs.of("anabot").is_none_or(|r| r.piece != 1) {
            return;
        }
        let mut r = crate::approvals::Request::pending(
            request.into(),
            "anabot",
            "testgate",
            "act",
            crate::approvals::now(),
        );
        r.expires_at = crate::approvals::now() + 900;
        r.fields = Some(json!([]));
        r.args = Some(json!({"note": "x"}));
        let gw2 = gw.clone();
        let _ = gw2.asked.send(("anabot".into(), r.id.clone()));
        tokio::spawn(async move { gw2.approvals.insert(&r).await.unwrap() });
    }));
}

#[tokio::test]
async fn a_task_waits_for_an_approval_and_resumes_with_its_outcome() {
    // specs/023 US2; FR-014, FR-015, FR-017.
    let w = world().await;
    let (id, chat) = started(&w).await;
    asks_during_the_piece(&w, "task-req");
    // What the call handler records when the gate asks.
    let pending = Step {
        long_task: Some(id.clone()),
        piece: 1,
        summary: "request task-req".into(),
        ..step("testgate", "act", "change", "pending", false)
    };
    w.gw.tasks.add_step(&pending).await.unwrap();
    w.runtime.lock().unwrap().reply = "I asked to book it.".into();

    assert_eq!(tick(&w.gw, now()).await.pieces, 1);
    let t = w.gw.tasks.get("ana", &id).await.unwrap();
    assert_eq!(
        (t.state, t.waiting_for.as_str(), t.waiting_ref.as_str()),
        (State::Waiting, "approval", "task-req")
    );
    // The request is a card in the task's chat, bound to ana's account.
    let (said, card) = {
        let s = w.webui.lock().unwrap();
        let c = &s.chats[&chat];
        let m = &c.messages[c.current.as_ref().unwrap()];
        (
            m["content"].as_str().unwrap().to_string(),
            m["embeds"][0].as_str().unwrap_or("").to_string(),
        )
    };
    assert_eq!(
        said,
        "**sesh** · Crossings\n\nThis task is waiting for your approval. It carries on once you decide."
    );
    let (path, secret) = card.split_once('#').expect("a card");
    let c =
        w.gw.cards
            .check(path.rsplit('/').next().unwrap(), secret, Duration::ZERO)
            .unwrap();
    assert_eq!(
        (c.request.as_str(), c.webui_user.as_str()),
        ("task-req", "id-ana")
    );
    // Undecided: no further piece, however often the scheduler passes.
    for _ in 0..2 {
        assert_eq!(tick(&w.gw, now()).await.pieces, 0);
    }
    assert_eq!(w.runtime.lock().unwrap().seen.len(), 1);
    // A restart in between changes nothing for a waiting task.
    assert_eq!(w.gw.tasks.interrupted().await.unwrap(), 0);

    // The person says no: the task is resumed once, with that outcome.
    w.gw.approvals
        .transition(
            "task-req",
            "pending",
            "denied",
            Some("denied by the person"),
            now(),
        )
        .await
        .unwrap();
    w.runtime.lock().unwrap().reply = "Not booked, as you said no.".into();
    let out = tick(&w.gw, now()).await;
    assert_eq!((out.pieces, out.posted), (1, 1), "{out:?}");
    let (_, body) = w.runtime.lock().unwrap().seen[1].clone();
    let asked = body["messages"][2]["content"].as_str().unwrap();
    assert!(asked.contains("- testgate.act: denied"), "{asked}");
    let t = w.gw.tasks.get("ana", &id).await.unwrap();
    assert_eq!((t.state, t.waiting_for.as_str()), (State::Done, ""));
    let last = w.webui.lock().unwrap().chats[&chat]
        .thread()
        .last()
        .unwrap()
        .clone();
    assert_eq!(
        last,
        "**Crossings** · background task · Finished, nothing was changed\n\nNot made: testgate.act (you said no)\n\nNot booked, as you said no."
    );
}

#[test]
fn a_decided_request_becomes_the_step_the_status_line_reads() {
    use super::decided;
    let req = |state: &str, outcome: Option<&str>| {
        let mut r = crate::approvals::Request::pending("r1".into(), "anabot", "testgate", "act", 1);
        r.state = state.into();
        r.outcome = outcome.map(str::to_string);
        r
    };
    assert_eq!(decided(&req("pending", None)), None);
    assert_eq!(
        decided(&req("running", None)),
        None,
        "the approved call is still running"
    );
    assert_eq!(decided(&req("denied", None)), Some("denied"));
    assert_eq!(decided(&req("expired", None)), Some("expired"));
    assert_eq!(decided(&req("done", Some("done"))), Some("approved"));
    assert_eq!(decided(&req("done", Some("failed"))), Some("error"));
    assert_eq!(decided(&req("done", Some("refused"))), Some("refused"));
    assert_eq!(decided(&req("done", Some("unknown"))), Some("error"));
}

// ---- Cancelling, and the operator's side (T014) ----

#[tokio::test]
async fn the_operator_lists_and_cancels_one_owners_tasks_and_it_is_audited() {
    // specs/023 US5; contracts/pages-and-cli.md, "Admin API".
    let w = world().await;
    let (id, chat) = started(&w).await;
    asks_during_the_piece(&w, "op-req");
    tick(&w.gw, now()).await;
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
    let cancel = |owner: &str, id: &str| {
        let r = http
            .post(format!("{url}/admin/tasks/cancel"))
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
    // Only with the admin token.
    assert_eq!(get("/admin/tasks?owner=ana", "tok-anabot").await.0, 403);
    assert_eq!(get("/admin/tasks?owner=ana", "wrong").await.0, 401);
    let (s, v) = get("/admin/tasks?owner=ana", "admin-token").await;
    assert_eq!(s, 200);
    let row = &v["tasks"][0];
    assert_eq!(
        (
            row["id"].as_str(),
            row["state"].as_str(),
            row["waiting_for"].as_str()
        ),
        (Some(id.as_str()), Some("waiting"), Some("approval"))
    );
    assert_eq!(
        (row["agent"].as_str(), row["pieces"].as_u64()),
        (Some("anabot"), Some(1))
    );
    assert_eq!(
        get("/admin/tasks?owner=ben", "admin-token").await.1["tasks"],
        json!([])
    );
    assert_eq!(get("/admin/tasks?owner=nobody", "admin-token").await.0, 404);
    // The doctor's view: nothing stuck, no content.
    let (s, st) = get("/admin/tasks/status", "admin-token").await;
    assert_eq!(
        (
            s,
            st["live"].as_u64(),
            st["overdue"].as_array().map(Vec::len)
        ),
        (200, Some(1), Some(0))
    );
    assert!(!st.to_string().contains("Crossings"), "{st}");

    // A cancel is for the named owner's task only.
    assert_eq!(cancel("ben", &id).await.0, 404);
    let (s, v) = cancel("ana", &id).await;
    assert_eq!(
        (s, v["task"]["state"].as_str()),
        (200, Some("cancelled")),
        "{v}"
    );
    assert_eq!(cancel("ana", &id).await.0, 409, "already ended");
    let t = w.gw.tasks.get("ana", &id).await.unwrap();
    assert_eq!(
        (t.state, t.ended_by.as_str()),
        (State::Cancelled, "operator")
    );
    // The approval it waited on is withdrawn, so it can't run later.
    let req = w.gw.approvals.get("op-req").await.unwrap().unwrap();
    assert_eq!(req.state, "denied");
    // No further piece, and the chat says who cancelled it.
    let before = w.runtime.lock().unwrap().seen.len();
    let out = tick(&w.gw, now()).await;
    assert_eq!((out.pieces, out.posted), (0, 1));
    assert_eq!(w.runtime.lock().unwrap().seen.len(), before);
    let last = w.webui.lock().unwrap().chats[&chat]
        .thread()
        .last()
        .unwrap()
        .clone();
    assert!(
        last.starts_with("**Crossings** · background task · Stopped: the operator cancelled it"),
        "{last}"
    );
    // Audited as the operator, by id only.
    let e = w.gw.audit.entries();
    let row = e
        .iter()
        .find(|x| x.agent == "operator" && x.connector.as_deref() == Some("task"))
        .expect("an audit row");
    assert_eq!(
        (row.method.as_deref(), row.outcome),
        (Some("cancel"), "allowed")
    );
    assert!(!format!("{row:?}").contains("Crossings"));
}

#[tokio::test]
async fn a_piece_in_progress_when_its_task_is_cancelled_changes_nothing_afterwards() {
    // FR-027: no further piece, and the cancelled task stays cancelled.
    let w = world().await;
    let (id, _) = started(&w).await;
    let gw = w.gw.clone();
    let id2 = id.clone();
    w.runtime.lock().unwrap().hook = Some(Box::new(move || {
        let (gw, id) = (gw.clone(), id2.clone());
        tokio::spawn(async move {
            super::cancel(&gw, "ana", &id, "person").await.unwrap();
        });
    }));
    w.runtime.lock().unwrap().delay = Duration::from_millis(50);
    tick(&w.gw, now()).await;
    let t = w.gw.tasks.get("ana", &id).await.unwrap();
    assert_eq!((t.state, t.ended_by.as_str()), (State::Cancelled, "person"));
    assert_eq!(tick(&w.gw, now()).await.pieces, 0);
}

// ---- Activity, on the person's own page (T020) ----

#[tokio::test]
async fn a_person_sees_what_their_agents_did_and_stops_a_task_from_their_page() {
    // specs/023 US4; FR-025 to FR-028, SC-008, SC-009.
    use crate::schedule::tests::serve_pages;
    let w = world().await;
    let (id, chat) = started(&w).await;
    let read = Step {
        long_task: Some(id.clone()),
        piece: 1,
        summary: "<b>Nordline</b> 240 kr & more".into(),
        ..step("search", "web", "read", "ok", false)
    };
    w.gw.tasks.add_step(&read).await.unwrap();
    // What the call handler records when the gate asks.
    let pending = Step {
        long_task: Some(id.clone()),
        piece: 1,
        summary: "request act-req".into(),
        ..step("testgate", "act", "change", "pending", false)
    };
    w.gw.tasks.add_step(&pending).await.unwrap();
    asks_during_the_piece(&w, "act-req");
    tick(&w.gw, now()).await;
    let (grant, secret) = w.gw.schedules.grant("ana", now()).await.unwrap();
    let (bens, bens_secret) = w.gw.schedules.grant("ben", now()).await.unwrap();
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
    let state = |g: &str, s: &str| post(format!("/schedules/{g}/state"), json!({"secret": s}));
    let (s, v) = state(&grant, &secret).await;
    assert_eq!(s, 200);
    // specs/035: outside text sits in its own <bdi>; read past it.
    let html = &v["html"]
        .as_str()
        .unwrap()
        .replace("<bdi dir=auto>", "")
        .replace("</bdi>", "");
    for want in [
        "<h2>Activity</h2>",
        "Crossings",
        "Compare Friday&#39;s crossings",
        "Asked of anabot",
        "Waiting for your approval since",
        "Prepared.",
        "search.web: ok",
        // A step's text is content: shown, and only as text.
        "&lt;b&gt;Nordline&lt;/b&gt; 240 kr &amp; more",
        "testgate.act: waiting for you",
        "data-act=cancel_task",
    ] {
        assert!(html.contains(want), "Activity shows {want:?}: {html}");
    }
    assert!(!html.contains("<b>Nordline"), "{html}");
    assert!(
        !html.contains("data-act=delete_task"),
        "a task in progress isn't deleted"
    );
    // Ben's page shows none of it, and his grant can't touch it.
    let (_, v) = state(&bens, &bens_secret).await;
    let theirs = v["html"].as_str().unwrap();
    assert!(
        !theirs.contains("Crossings") && !theirs.contains("Nordline"),
        "{theirs}"
    );
    let act = |g: &str, s: &str, action: &str| {
        post(
            format!("/schedules/{g}/act"),
            json!({"secret": s, "task": id, "action": action}),
        )
    };
    assert_eq!(act(&bens, &bens_secret, "cancel_task").await.0, 404);
    assert_eq!(act(&grant, "wrong", "cancel_task").await.0, 403);
    assert_eq!(
        act(&grant, &secret, "delete_task").await.0,
        409,
        "still in progress"
    );
    // Ana cancels it: withdrawn, said in the chat, audited as hers.
    let (s, v) = act(&grant, &secret, "cancel_task").await;
    assert_eq!(
        (s, v["message"].as_str()),
        (200, Some("Cancelled. It does nothing more.")),
        "{v}"
    );
    assert_eq!(
        w.gw.approvals.get("act-req").await.unwrap().unwrap().state,
        "denied"
    );
    tick(&w.gw, now()).await;
    let last = w.webui.lock().unwrap().chats[&chat]
        .thread()
        .last()
        .unwrap()
        .clone();
    assert!(last.contains("Stopped: you cancelled it"), "{last}");
    let e = w.gw.audit.entries();
    assert!(
        e.iter().any(|x| x.connector.as_deref() == Some("task")
            && x.method.as_deref() == Some("cancel_task")
            && x.reason
                .as_deref()
                .is_some_and(|r| r.contains("by its owner"))),
        "{e:?}"
    );
    // Ended: its record can be deleted, steps and all.
    let (_, v) = state(&grant, &secret).await;
    assert!(v["html"].as_str().unwrap().contains("data-act=delete_task"));
    let (s, _) = act(&grant, &secret, "delete_task").await;
    assert_eq!(s, 200);
    assert!(w.gw.tasks.get("ana", &id).await.is_err());
    assert!(w.gw.tasks.steps(Of::Task(&id)).await.unwrap().is_empty());
    let (_, v) = state(&grant, &secret).await;
    assert!(!v["html"].as_str().unwrap().contains("Crossings"));
}

#[tokio::test]
async fn ended_tasks_and_their_steps_are_deleted_after_the_retention_period() {
    // FR-030, research R11.
    let w = world().await;
    let (id, _) = started(&w).await;
    tick(&w.gw, now()).await;
    let t = w.gw.tasks.get("ana", &id).await.unwrap();
    assert!(t.posted_at.is_some());
    assert_eq!(super::prune(&w.gw, now()).await, 0, "inside 30 days");
    assert_eq!(super::prune(&w.gw, now() + 31 * 86_400).await, 1);
    assert!(w.gw.tasks.get("ana", &id).await.is_err());
}

// ---- Waiting for a site login (T019) ----

/// During the next piece the agent tries a login nobody has stored.
fn needs_a_login_in_piece_one(w: &World) {
    let gw = w.gw.clone();
    w.runtime.lock().unwrap().hook = Some(Box::new(move || {
        if gw.runs.of("anabot").is_some_and(|r| r.piece == 1) {
            // What the browser's gate does when no login is stored.
            let (gw, scope) = (gw.clone(), scope("ana"));
            tokio::spawn(async move {
                let e = crate::browser::missing_login(&gw, &scope, "anabot", "fake-bank.test")
                    .await
                    .expect("no login is stored");
                assert!(e.contains("will wait"), "{e}");
            });
        }
    }));
    w.runtime.lock().unwrap().delay = Duration::from_millis(30);
}

#[tokio::test]
async fn a_login_that_isnt_stored_is_refused_before_anyone_is_asked() {
    // In a chat: the refusal names the operator's command, as before.
    let w = world().await;
    let e = crate::browser::missing_login(&w.gw, &scope("ana"), "anabot", "fake-bank.test")
        .await
        .unwrap();
    assert!(e.contains("no login is stored for fake-bank.test"), "{e}");
    assert!(e.contains("sesh browser login ana fake-bank.test"), "{e}");
    assert!(w.gw.runs.of("anabot").is_none());
    // Stored: nothing is missing. Another person's login doesn't count.
    let key = |owner: &str| {
        sesh_core::credential_key(
            "browser",
            &crate::browser::sites::credential_name(owner, "fake-bank.test"),
        )
    };
    w.gw.secrets.put(&key("ben"), "{}").await.unwrap();
    assert!(
        crate::browser::missing_login(&w.gw, &scope("ana"), "anabot", "fake-bank.test")
            .await
            .is_some()
    );
    w.gw.secrets.put(&key("ana"), "{}").await.unwrap();
    assert_eq!(
        crate::browser::missing_login(&w.gw, &scope("ana"), "anabot", "fake-bank.test").await,
        None
    );
}

#[tokio::test]
async fn a_task_waits_for_a_login_and_resumes_once_it_is_stored() {
    // specs/023 FR-016; research R6.
    use crate::schedule::tests::serve_pages;
    let w = world().await;
    let (id, chat) = started(&w).await;
    needs_a_login_in_piece_one(&w);
    w.runtime.lock().unwrap().reply = "I need the bank login.".into();
    assert_eq!(tick(&w.gw, now()).await.pieces, 1);
    let t = w.gw.tasks.get("ana", &id).await.unwrap();
    assert_eq!(
        (t.state, t.waiting_for.as_str(), t.waiting_ref.as_str()),
        (State::Waiting, "login", "fake-bank.test")
    );
    // A card in the task's chat, and a notification with no content.
    let (said, frame) = {
        let s = w.webui.lock().unwrap();
        let c = &s.chats[&chat];
        let m = &c.messages[c.current.as_ref().unwrap()];
        (
            m["content"].as_str().unwrap().to_string(),
            m["embeds"][0].as_str().unwrap_or("").to_string(),
        )
    };
    assert_eq!(
        said,
        "**sesh** · Crossings\n\nThis task needs a login for fake-bank.test that isn't stored yet. Add it on the card in this message; the task carries on once it is stored. Your agent never sees it."
    );
    let (path, secret) = frame.split_once('#').expect("a frame with its grant");
    let mut parts = path.rsplit('/');
    let (task_in_frame, grant) = (parts.next().unwrap(), parts.next().unwrap());
    assert!(
        path.contains("/task-login/") && task_in_frame == id,
        "{frame}"
    );
    let n = w.gw.notifier.sent().last().unwrap().clone();
    assert_eq!(n.title, "Your agent needs you");
    assert_eq!(
        n.message,
        "A background task by sesh (anabot) is waiting for you. Tap to see."
    );
    assert!(
        !format!("{} {}", n.title, n.message).contains("bank"),
        "{n:?}"
    );
    // Waiting: no further piece.
    assert_eq!(tick(&w.gw, now()).await.pieces, 0);

    // The frame holds nothing itself; the schedules page's button asks for
    // a one-time form with the person's own grant. The site comes from the task alone.
    let url = serve_pages(&w).await;
    let http = reqwest::Client::new();
    let html = http
        .get(format!("{url}/task-login/{grant}/{id}"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        !html.contains("fake-bank") && !html.contains("Crossings"),
        "{html}"
    );
    let act = |g: String, s: String, task: String| {
        let r = http
            .post(format!("{url}/schedules/{g}/act"))
            .json(
                &json!({"secret": s, "task": task, "action": "login_form", "site": "evil.example"}),
            )
            .send();
        async move {
            let r = r.await.unwrap();
            (
                r.status().as_u16(),
                r.json::<Value>().await.unwrap_or(Value::Null),
            )
        }
    };
    let (bens, bens_secret) = w.gw.schedules.grant("ben", now()).await.unwrap();
    assert_eq!(
        act(bens, bens_secret, id.clone()).await.0,
        404,
        "not ben's task"
    );
    assert_eq!(
        act(grant.to_string(), "wrong".into(), id.clone()).await.0,
        403
    );
    let (s, v) = act(grant.to_string(), secret.to_string(), id.clone()).await;
    assert_eq!(s, 200, "{v}");
    let form = v["url"].as_str().unwrap();
    assert!(form.contains("/form/") && form.contains('#'), "{form}");
    // The form is for ana's login to the task's site, whatever was sent.
    let form_id = form
        .split("/form/")
        .nth(1)
        .unwrap()
        .split('#')
        .next()
        .unwrap();
    let f = w.gw.approvals.get_form(form_id).await.unwrap().unwrap();
    assert_eq!(
        (f.connector.as_str(), f.name.as_str()),
        (
            "browser",
            crate::browser::sites::credential_name("ana", "fake-bank.test").as_str()
        )
    );
    let e = w.gw.audit.entries();
    assert!(
        e.iter()
            .any(|x| x.reason.as_deref()
                == Some("browser.login_form ana fake-bank.test, by its owner")),
        "{e:?}"
    );

    // specs/033: the card shows the form itself. It asks with the same
    // grant; the site is the task's, and another person gets nothing.
    let card = |g: String, s: String| {
        let r = http
            .post(format!("{url}/schedules/{g}/act"))
            .json(&json!({"secret": s, "task": id, "action": "login_card", "site": "evil.example"}))
            .send();
        async move {
            let r = r.await.unwrap();
            (
                r.status().as_u16(),
                r.json::<Value>().await.unwrap_or(Value::Null),
            )
        }
    };
    let (bens, bens_secret) = w.gw.schedules.grant("ben", now()).await.unwrap();
    assert_eq!(card(bens, bens_secret).await.0, 404, "not ben's task");
    let (s, v) = card(grant.to_string(), secret.to_string()).await;
    assert_eq!(s, 200, "{v}");
    let (at, card_secret) = (v["card"].as_str().unwrap(), v["secret"].as_str().unwrap());
    assert!(at.starts_with("/credential-card/"), "{at}");
    let shown: Value = http
        .post(format!("{url}{at}/state"))
        .json(&json!({"secret": card_secret, "task": true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let words = shown["html"].as_str().unwrap();
    assert!(
        words.contains("a task is waiting")
            && words.contains("<h1>Add your login for fake-bank.test?</h1>")
            && words.contains("Cancel the task")
            && !words.contains("Crossings")
            && !words.contains("evil"),
        "{words}"
    );

    // Once the login is saved on the card, the task is resumed and told so.
    let saved = http
        .post(format!("{url}{at}"))
        .json(&json!({"secret": card_secret, "task": true, "username": "ana", "password": "hunter2-x", "totp": ""}))
        .send()
        .await
        .unwrap();
    assert_eq!(saved.status(), 200);
    let said = saved.text().await.unwrap();
    assert!(
        said.contains("The task carries on by itself") && !said.contains("hunter2-x"),
        "{said}"
    );
    assert!(!format!("{:?}", w.gw.audit.entries()).contains("hunter2-x"));
    w.runtime.lock().unwrap().reply = "Statement filed.".into();
    let out = tick(&w.gw, now()).await;
    assert_eq!((out.pieces, out.posted), (1, 1), "{out:?}");
    let (_, body) = w.runtime.lock().unwrap().seen[1].clone();
    let asked = body["messages"][2]["content"].as_str().unwrap();
    assert!(
        asked.contains("- sesh.login_stored: ok: fake-bank.test"),
        "{asked}"
    );
    assert_eq!(w.gw.tasks.get("ana", &id).await.unwrap().state, State::Done);
    // A task that isn't waiting for a login gets no form.
    let (g, s2) = w.gw.schedules.grant("ana", now()).await.unwrap();
    assert_eq!(act(g, s2, id.clone()).await.0, 409);
}
