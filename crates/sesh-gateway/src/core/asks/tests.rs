//! An ask's states, at the ask module's own interface (specs/112 US1,
//! ADR 0107 d1): where it stands, what that shows and says, and every
//! move, against the test database.

use super::*;
use crate::core::cx::Owner;
use crate::core::declare::Feature;
use crate::core::testing::probe::PROBE;
use crate::core::testing::world::{A1, START, World, world};
use serde_json::json;

static REG: &[&Feature] = &[&PROBE];

fn ask(id: &str, text: &str) -> Ask {
    let args = json!({"url": "https://x.example/", "text": text});
    Ask::new(New {
        id: id.into(),
        owner: "ana".into(),
        agent: A1.into(),
        run: 1,
        feature: "probe".into(),
        action: "send".into(),
        identity: identity(A1, "probe", "send", &args),
        created_at: START,
        expires_at: START + 900,
        args,
    })
}

async fn put(w: &World, a: &Ask) {
    let a = a.clone();
    w.kernel
        .in_tx(&Owner("ana".into()), |rows| {
            Box::pin(async move { insert(&rows, &a).await })
        })
        .await
        .expect("inserted");
}

async fn read(w: &World, id: &str) -> Result<Option<Ask>, Error> {
    let id = id.to_string();
    w.kernel
        .in_tx(&Owner("ana".into()), |rows| {
            Box::pin(async move { get(&rows, &id).await })
        })
        .await
}

/// One move, in a transaction of its own: whether it moved.
macro_rules! moved {
    ($w:expr, |$rows:ident| $call:expr) => {
        $w.kernel
            .in_tx(&Owner("ana".into()), |$rows| {
                Box::pin(async move { $call.await })
            })
            .await
            .expect("the move ran")
    };
}

#[test]
fn where_an_ask_stands_is_worked_out_once_for_every_state_and_time() {
    // data-model.md `stands(now)`.
    let mut a = ask("a", "t");
    assert_eq!(a.stands(START + 899), Stands::Waiting);
    assert_eq!(a.stands(START + 900), Stands::Expired, "at its time");
    assert_eq!(a.stands(START + 5000), Stands::Expired, "marked or not");
    a.state = State::Expired;
    assert_eq!(a.stands(START), Stands::Expired);
    a.state = State::Running;
    assert_eq!(a.stands(START + 5000), Stands::Running, "a yes has no time");
    a.state = State::Denied;
    assert_eq!(a.stands(START + 5000), Stands::Denied);
    a.state = State::Done;
    for e in [
        Ending::Done,
        Ending::Refused,
        Ending::Failed,
        Ending::Unknown,
        Ending::Waiting,
    ] {
        a.outcome = Some(e);
        assert_eq!(a.stands(START + 5000), Stands::Ended(e));
    }
    // Done with nothing said of how: nothing was established.
    a.outcome = None;
    assert_eq!(a.stands(START), Stands::Ended(Ending::Unknown));
}

#[test]
fn what_a_card_shows_and_an_agent_is_told_come_from_one_mapping() {
    // data-model.md `shown()` and `said()`: every value has both.
    let all = [
        (Stands::Waiting, Shown::Waiting, None),
        (Stands::Running, Shown::Approved, None),
        (Stands::Ended(Ending::Done), Shown::Done, Some(Said::Done)),
        (
            Stands::Ended(Ending::Unknown),
            Shown::Approved,
            Some(Said::Unknown),
        ),
        (
            Stands::Ended(Ending::Waiting),
            Shown::Approved,
            Some(Said::Waiting),
        ),
        (
            Stands::Ended(Ending::Refused),
            Shown::Approved,
            Some(Said::NotDone),
        ),
        (
            Stands::Ended(Ending::Failed),
            Shown::Approved,
            Some(Said::NotDone),
        ),
        (Stands::Denied, Shown::Declined, Some(Said::Denied)),
        (Stands::Expired, Shown::Expired, Some(Said::Expired)),
    ];
    for (stands, shown, said) in all {
        assert_eq!(stands.shown(), shown, "{stands:?}");
        assert_eq!(stands.said(), said, "{stands:?}");
    }
}

#[test]
fn only_what_ended_unheard_and_held_can_be_collected() {
    let mut a = ask("a", "t");
    assert!(!a.collectable(START), "nothing to collect while it waits");
    a.state = State::Done;
    a.outcome = Some(Ending::Done);
    a.hold_until = Some(START + 100);
    assert!(a.collectable(START + 99));
    assert!(!a.collectable(START + 100), "its hold is over");
    a.delivered_at = Some(START + 1);
    assert!(!a.collectable(START + 2), "heard once");
}

#[tokio::test]
async fn each_move_moves_once_and_only_from_where_it_may() {
    let w = world(REG, |_| {}).await;
    // pending → running → done; then nothing moves it.
    put(&w, &ask("y", "yes")).await;
    assert!(moved!(w, |r| start(&r, "y", START + 1, &json!({}))));
    assert!(
        !moved!(w, |r| start(&r, "y", START + 2, &json!({}))),
        "one yes wins"
    );
    assert!(!moved!(w, |r| deny(&r, "y", "late", START + 2)));
    assert!(!moved!(w, |r| expire(&r, "y", START + 2)));
    assert_eq!(read(&w, "y").await.unwrap().unwrap().state, State::Running);
    assert!(moved!(w, |r| finish(
        &r,
        "y",
        Ending::Failed,
        None,
        START + 9
    )));
    assert!(
        !moved!(w, |r| finish(&r, "y", Ending::Done, None, START + 9)),
        "it ended once"
    );
    let y = read(&w, "y").await.unwrap().unwrap();
    assert_eq!((y.state, y.outcome), (State::Done, Some(Ending::Failed)));
    assert!(!moved!(w, |r| deny(&r, "y", "late", START + 3)));
    assert!(!moved!(w, |r| expire(&r, "y", START + 3)));

    // pending → denied; then nothing.
    put(&w, &ask("n", "no")).await;
    assert!(
        !moved!(w, |r| finish(&r, "n", Ending::Done, None, START + 9)),
        "nothing ends before a yes"
    );
    assert!(moved!(w, |r| deny(
        &r,
        "n",
        "denied by the person",
        START + 1
    )));
    assert!(!moved!(w, |r| deny(&r, "n", "again", START + 2)));
    assert!(!moved!(w, |r| expire(&r, "n", START + 2)));
    assert!(!moved!(w, |r| start(&r, "n", START + 2, &json!({}))));
    let n = read(&w, "n").await.unwrap().unwrap();
    assert_eq!(n.state, State::Denied);
    assert!(n.args.is_none(), "a denied ask keeps nothing of its call");

    // pending → expired; then nothing.
    put(&w, &ask("e", "late")).await;
    assert!(moved!(w, |r| expire(&r, "e", START + 901)));
    assert!(!moved!(w, |r| expire(&r, "e", START + 902)), "marked once");
    assert!(!moved!(w, |r| start(&r, "e", START + 902, &json!({}))));
    assert_eq!(read(&w, "e").await.unwrap().unwrap().state, State::Expired);

    // Each settled ask is delivered once, with what its agent is told.
    let told = w
        .kernel
        .in_tx(&Owner("ana".into()), |r| {
            Box::pin(async move { take_settled(&r, A1, START + 10).await })
        })
        .await
        .unwrap();
    let said: Vec<Said> = told.iter().map(|s| s.said).collect();
    assert_eq!(said, vec![Said::NotDone, Said::Denied, Said::Expired]);
    assert!(!moved!(w, |r| deliver(&r, "y", START + 11)), "heard once");
}

#[tokio::test]
async fn the_pending_asks_of_a_run_are_the_ask_modules_to_find() {
    let w = world(REG, |_| {}).await;
    put(&w, &ask("p", "one")).await;
    put(&w, &ask("q", "two")).await;
    assert!(moved!(w, |r| deny(&r, "q", "no", START + 1)));
    let waiting = w
        .kernel
        .in_tx(&Owner("ana".into()), |r| {
            Box::pin(async move { waiting_of_run(&r, 1).await })
        })
        .await
        .unwrap();
    assert_eq!(waiting, vec!["p".to_string()]);
}

#[tokio::test]
async fn a_word_outside_the_set_fails_the_read() {
    // FR-001: never taken for some other state.
    let w = world(REG, |_| {}).await;
    put(&w, &ask("s", "odd")).await;
    assert!(read(&w, "s").await.unwrap().is_some());
    w.db.admin(
        "ALTER TABLE asks DROP CONSTRAINT asks_state_check; \
         UPDATE asks SET state = 'paused' WHERE id = 's'",
    )
    .await;
    assert!(read(&w, "s").await.is_err(), "an unknown state");
    w.db.admin(
        "ALTER TABLE asks DROP CONSTRAINT asks_outcome_check; \
         UPDATE asks SET state = 'done', outcome = 'maybe' WHERE id = 's'",
    )
    .await;
    assert!(read(&w, "s").await.is_err(), "an unknown outcome");
}
