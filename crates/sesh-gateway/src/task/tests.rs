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
