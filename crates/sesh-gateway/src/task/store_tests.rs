#[cfg(test)]
use super::*;

pub fn sample(owner: &str, id: &str) -> LongTask {
    LongTask::new(
        id,
        owner,
        "anabot",
        "chat-1",
        "Crossings",
        "Compare them.",
        1000,
        24,
    )
}

fn step(task: &str, method: &str, effect: &str) -> Step {
    Step {
        long_task: Some(task.into()),
        connector: "search".into(),
        method: method.into(),
        effect: effect.into(),
        outcome: "ok".into(),
        at: 1001,
        ..Step::default()
    }
}

#[tokio::test]
async fn a_task_is_its_owners_alone() {
    // specs/023 FR-028, SC-008.
    let s = Store::memory();
    s.insert(&sample("ana", "t1"), 3).await.unwrap();
    assert_eq!(s.get("ana", "t1").await.unwrap().title, "Crossings");
    assert_eq!(s.get("ben", "t1").await, Err(TaskError::NotFound));
    assert!(s.list("ben", true).await.unwrap().is_empty());
    assert_eq!(s.list("ana", false).await.unwrap().len(), 1);
    assert_eq!(s.delete("ben", "t1").await, Err(TaskError::NotFound));
}

#[tokio::test]
async fn a_new_task_meets_its_rules_and_the_cap() {
    // data-model.md `long_tasks.title`, `long_tasks.request`; FR-004.
    let s = Store::memory();
    let mut bad = sample("ana", "b1");
    bad.title = String::new();
    assert!(matches!(
        s.insert(&bad, 3).await,
        Err(TaskError::Invalid(_))
    ));
    bad.title = "x".repeat(61);
    assert!(matches!(
        s.insert(&bad, 3).await,
        Err(TaskError::Invalid(_))
    ));
    let mut bad = sample("ana", "b2");
    bad.request = "x".repeat(2001);
    assert!(matches!(
        s.insert(&bad, 3).await,
        Err(TaskError::Invalid(_))
    ));
    let mut bad = sample("ana", "b3");
    bad.chat_id = String::new();
    assert!(matches!(
        s.insert(&bad, 3).await,
        Err(TaskError::Invalid(_))
    ));
    for id in ["t1", "t2"] {
        s.insert(&sample("ana", id), 2).await.unwrap();
    }
    assert_eq!(
        s.insert(&sample("ana", "t3"), 2).await,
        Err(TaskError::Cap(2))
    );
    // Another person's tasks don't count, and an ended one frees a place.
    s.insert(&sample("ben", "t4"), 2).await.unwrap();
    let mut t = s.get("ana", "t1").await.unwrap();
    t.end(State::Cancelled, "person", 1100);
    s.save(&t, State::Due).await.unwrap();
    s.insert(&sample("ana", "t3"), 2).await.unwrap();
    assert_eq!(sample("ana", "x").deadline, 1000 + 24 * 3600);
}

#[tokio::test]
async fn a_task_moves_only_as_the_data_model_says() {
    let s = Store::memory();
    s.insert(&sample("ana", "t1"), 3).await.unwrap();
    let mut t = s.get("ana", "t1").await.unwrap();
    // due → running → waiting → due → running → done.
    t.state = State::Running;
    t.pieces = 1;
    s.save(&t, State::Due).await.unwrap();
    t.wait("approval", "req-1", 1010);
    s.save(&t, State::Running).await.unwrap();
    let got = s.get("ana", "t1").await.unwrap();
    assert_eq!(
        (
            got.state,
            got.waiting_for.as_str(),
            got.waiting_ref.as_str(),
            got.waiting_since
        ),
        (State::Waiting, "approval", "req-1", Some(1010))
    );
    assert_eq!(s.waiting_on("req-1").await.unwrap().len(), 1);
    t.resume();
    s.save(&t, State::Waiting).await.unwrap();
    assert!(s.get("ana", "t1").await.unwrap().waiting_for.is_empty());
    t.state = State::Running;
    s.save(&t, State::Due).await.unwrap();
    t.end(State::Done, "agent", 1020);
    t.result = Some("All compared.".into());
    s.save(&t, State::Running).await.unwrap();
    // Nothing leaves an ended state, and a stale writer changes nothing.
    let mut again = t.clone();
    again.state = State::Due;
    assert_eq!(s.save(&again, State::Done).await, Err(TaskError::State));
    assert_eq!(s.save(&t, State::Running).await, Err(TaskError::State));
    // due can't jump to done without running, and nothing waits from due.
    s.insert(&sample("ana", "t2"), 3).await.unwrap();
    let mut t2 = s.get("ana", "t2").await.unwrap();
    t2.wait("login", "fake-bank.test", 1);
    assert_eq!(s.save(&t2, State::Due).await, Err(TaskError::State));
    // Posting clears the held result.
    let mut posted = s.get("ana", "t1").await.unwrap();
    assert_eq!(s.unposted().await.unwrap().len(), 1);
    posted.posted_at = Some(1030);
    s.save(&posted, State::Done).await.unwrap();
    assert_eq!(s.get("ana", "t1").await.unwrap().result, None);
    assert!(s.unposted().await.unwrap().is_empty());
}

#[tokio::test]
async fn due_tasks_come_oldest_first_and_a_restart_makes_running_due() {
    let s = Store::memory();
    let mut late = sample("ana", "late");
    late.created_at = 2000;
    s.insert(&late, 3).await.unwrap();
    s.insert(&sample("ben", "early"), 3).await.unwrap();
    let due: Vec<String> = s.due().await.unwrap().into_iter().map(|t| t.id).collect();
    assert_eq!(due, ["early", "late"]);
    let mut t = s.get("ben", "early").await.unwrap();
    t.state = State::Running;
    t.pieces = 1;
    s.save(&t, State::Due).await.unwrap();
    assert_eq!(s.due().await.unwrap().len(), 1);
    assert_eq!(s.interrupted().await.unwrap(), 1);
    let back = s.get("ben", "early").await.unwrap();
    assert_eq!(
        (back.state, back.pieces),
        (State::Due, 1),
        "the piece counts"
    );
    assert_eq!(s.live().await.unwrap().len(), 2);
}

#[tokio::test]
async fn steps_belong_to_one_task_or_run_and_go_with_it() {
    // data-model.md `task_steps`.
    let s = Store::memory();
    s.insert(&sample("ana", "t1"), 3).await.unwrap();
    s.add_step(&step("t1", "web", "read")).await.unwrap();
    let mut long = step("t1", "web", "read");
    long.summary = "é".repeat(600);
    s.add_step(&long).await.unwrap();
    let mut run = step("t1", "web", "read");
    run.long_task = None;
    run.run = Some("run-1".into());
    s.add_step(&run).await.unwrap();
    let both = Step {
        run: Some("run-1".into()),
        ..step("t1", "web", "read")
    };
    assert!(matches!(
        s.add_step(&both).await,
        Err(TaskError::Invalid(_))
    ));
    let steps = s.steps(Of::Task("t1")).await.unwrap();
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[1].summary.chars().count(), 500, "cut to its limit");
    assert!(steps[0].id < steps[1].id, "in order");
    assert_eq!(s.steps(Of::Run("run-1")).await.unwrap().len(), 1);
    // A live task's record can't be deleted; an ended one goes with its steps.
    assert_eq!(s.delete("ana", "t1").await, Err(TaskError::State));
    let mut t = s.get("ana", "t1").await.unwrap();
    t.end(State::Cancelled, "person", 1100);
    s.save(&t, State::Due).await.unwrap();
    s.delete("ana", "t1").await.unwrap();
    assert!(s.steps(Of::Task("t1")).await.unwrap().is_empty());
    assert_eq!(s.steps(Of::Run("run-1")).await.unwrap().len(), 1);
}

#[tokio::test]
async fn old_ended_tasks_are_pruned_once_posted() {
    // research R11.
    let s = Store::memory();
    for (id, ended, posted) in [
        ("old", 100, true),
        ("unposted", 100, false),
        ("new", 900, true),
    ] {
        s.insert(&sample("ana", id), 9).await.unwrap();
        let mut t = s.get("ana", id).await.unwrap();
        t.end(State::Cancelled, "operator", ended);
        if !posted {
            t.result = Some("held".into());
        }
        s.save(&t, State::Due).await.unwrap();
        s.add_step(&step(id, "web", "read")).await.unwrap();
    }
    s.insert(&sample("ana", "live"), 9).await.unwrap();
    assert_eq!(s.prune(500).await.unwrap(), 1);
    let left: Vec<String> = s
        .list("ana", true)
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.id)
        .collect();
    assert!(
        !left.contains(&"old".to_string()) && left.len() == 3,
        "{left:?}"
    );
    assert!(s.steps(Of::Task("old")).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_broken_store_fails_closed() {
    let s = Store::broken();
    assert_eq!(
        s.insert(&sample("ana", "t1"), 3).await,
        Err(TaskError::Unavailable)
    );
    assert_eq!(s.get("ana", "t1").await, Err(TaskError::Unavailable));
    assert!(s.due().await.is_err() && s.add_step(&step("t1", "web", "read")).await.is_err());
}
