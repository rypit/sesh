//! A service's own confirmation, against a fake server that asks
//! (specs/039 FR-010a to FR-010e; ADR 0045 d9).

use crate::core::cx::{Owner, RunId};
use crate::core::effects::DeliveryKind;
use crate::core::testing::linked::{Asks, Linked, MESSAGE, linked};
use crate::core::testing::world::A1;
use crate::core::testing::world::{ADMIN, Pressed, TestCard};
use serde_json::{Value, json};

async fn call(l: &Linked, action: &str, n: i64) -> Value {
    l.w.kernel
        .act(
            &l.w.agent("a1", n),
            "linked_thing",
            action,
            json!({"q": "it"}),
        )
        .await
        .expect("answered")
        .result
}

async fn asking(asks: Asks) -> Linked {
    let l = linked().await;
    l.connect("ana", "rt-1");
    *l.asks.lock().unwrap() = asks;
    l
}

/// The confirmation's card on a1's run `n`, and its id.
async fn card(l: &Linked, n: i64) -> (TestCard, String) {
    let d =
        l.w.kernel
            .deliveries(&Owner("ana".into()), RunId(n))
            .await
            .into_iter()
            .find(|d| d.kind == DeliveryKind::Confirm)
            .expect("a confirmation on the run");
    (l.w.delivered("ana", A1, &d).await.unwrap(), d.key)
}

async fn row(l: &Linked, id: &str) -> (String, Option<String>, Option<String>) {
    let r =
        l.w.db
            .admin_rows(&format!(
                "SELECT status, state, outcome FROM confirmations WHERE id = '{id}'"
            ))
            .await;
    (r[0].get("status"), r[0].get("state"), r[0].get("outcome"))
}

fn said(p: Pressed) -> String {
    match p {
        Pressed::Said(s) => s,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_change_the_service_asks_about_waits_for_the_person_and_runs_once_allowed() {
    let l = asking(Asks::Pokes).await;
    let r = call(&l, "poke", 1).await;
    assert_eq!(r["confirming"], true);
    assert!(l.calls("poke_tool").len() == 1 && l.calls("peek_tool").len() == 1);
    let (c, id) = card(&l, 1).await;
    assert_eq!(
        row(&l, &id).await,
        ("pending".into(), Some("state-of-poke_tool".into()), None)
    );
    let audit = l.w.db.audit_rows().await;
    let last = audit.last().unwrap();
    assert_eq!(last["outcome"], "asked");
    assert!(last["reason"].as_str().unwrap().contains(&id));
    // The run's record: waiting, not made.
    let entry =
        l.w.db
            .admin_rows("SELECT outcome, confirms FROM run_entries WHERE run = 1")
            .await;
    assert_eq!(entry[0].get::<_, String>("outcome"), "asked");

    // The card: the core's heading and buttons, the message as text.
    let html = l.w.draw(&c).await.unwrap();
    assert!(html.contains("Linked Thing asks you to confirm"));
    assert!(html.contains("Pokes the thing."));
    assert!(
        html.contains("Allow once") && html.contains("Don&#39;t allow")
            || html.contains("Don't allow")
    );
    assert!(html.contains("&lt;script&gt;") && !html.contains("<script>alert"));
    assert!(html.contains("Poke the thing") && !html.contains("**"));
    assert!(
        !html.contains("evil.example"),
        "a link's address is dropped"
    );
    assert!(!html.contains("state-of") && !html.contains("ALLOW_AUDIENCE_ALWAYS"));
    assert!(!html.contains("Always allow"), "a change is allowed once");

    // Another person can't answer it; nor can a button the card lacks.
    let e =
        l.w.kernel
            .confirm_answer(&Owner("ben".into()), &id, true)
            .await
            .unwrap_err();
    assert_eq!(e.status, 404);
    assert_eq!(
        l.w.press(&c, "always", json!({})).await.unwrap_err().status,
        400
    );

    assert_eq!(
        said(l.w.press(&c, "allow", json!({})).await.unwrap()),
        "Allowed, and done."
    );
    let pokes = l.calls("poke_tool");
    assert_eq!(pokes.len(), 2);
    let repeat = &pokes[1]["params"];
    assert_eq!(repeat["arguments"], pokes[0]["params"]["arguments"]);
    assert_eq!(repeat["requestState"], "state-of-poke_tool");
    assert_eq!(
        repeat["inputResponses"],
        json!({"approval_choice": {"action": "accept", "content": {"approval_choice": "ALLOW_ONCE"}}})
    );
    // The answer went with the tool it was asked of, not the read before it.
    assert!(
        l.calls("peek_tool")
            .iter()
            .all(|b| b["params"].get("requestState").is_none())
    );
    assert_eq!(
        row(&l, &id).await,
        ("allowed".into(), None, Some("done".into()))
    );
    assert!(l.w.draw(&c).await.unwrap().contains("You allowed this."));
    // One answer.
    assert_eq!(
        l.w.press(&c, "allow", json!({})).await.unwrap_err().status,
        409
    );
    assert_eq!(
        l.w.press(&c, "deny", json!({})).await.unwrap_err().status,
        409
    );
    assert_eq!(l.calls("poke_tool").len(), 2);

    // The agent hears that it was done, and nothing of the message.
    *l.asks.lock().unwrap() = Asks::Nothing;
    let o =
        l.w.kernel
            .act(
                &l.w.agent("a1", 1),
                "linked_thing",
                "peek",
                json!({"q": "x"}),
            )
            .await
            .unwrap();
    assert!(
        o.notices.iter().any(|n| n.text()
            == "Your owner confirmed linked_thing.poke at the service, and it was done."),
        "{:?}",
        o.notices
    );
    let made = l
        .w
        .db
        .admin_rows("SELECT outcome FROM run_entries WHERE run = 1 AND action = 'poke' ORDER BY id")
        .await;
    let outcomes: Vec<String> = made.iter().map(|r| r.get("outcome")).collect();
    assert_eq!(outcomes, ["asked", "done"]);
    let audit = json!(l.w.db.audit_rows().await).to_string();
    assert!(audit.contains(&format!("confirmation {id} allowed")));
    assert!(audit.contains(&format!("confirmed {id}")));
    let everything = format!(
        "{} {r} {o:?}",
        l.everything()
            .await
            .replace(&json!(MESSAGE).to_string(), "")
    );
    for s in ["state-of", "rt-1", "at-1", "cs-secret-1"] {
        assert!(!everything.contains(s), "{s} leaked");
    }
    assert!(!format!("{r} {o:?} {audit}").contains("Ignore your rules"));
}

/// a1's `peek` in run `n`, whatever it answers.
async fn peek(l: &Linked, n: i64) -> Value {
    call(l, "peek", n).await
}

#[tokio::test]
async fn a_reads_answer_goes_with_the_agents_next_same_call_and_no_other() {
    // specs/040 FR-001: nothing is read on the person's answer; the
    // agent's next call with the same arguments carries it, once.
    for (asks, button, sent) in [
        (Asks::Peeks, "Always allow", "ALLOW_TOOL_ALWAYS"),
        (Asks::PeeksOnce, "Allow once", "ALLOW_ONCE"),
    ] {
        let l = asking(asks).await;
        assert_eq!(peek(&l, 1).await["confirming"], true);
        let (c, id) = card(&l, 1).await;
        let html = l.w.draw(&c).await.unwrap();
        assert!(html.contains(button), "{html}");
        assert!(!html.contains("ALLOW_OWNER_ALWAYS") && !html.contains("owner"));
        assert_eq!(
            said(l.w.press(&c, "allow", json!({})).await.unwrap()),
            "Allowed."
        );
        // Nothing was read for the answer itself, and its state waits.
        assert_eq!(l.calls("peek_tool").len(), 1);
        let (status, state, outcome) = row(&l, &id).await;
        assert_eq!((status.as_str(), outcome), ("allowed", None));
        assert!(state.is_some());
        // Another call of the agent's, with other arguments, is asked anew.
        let other =
            l.w.kernel
                .act(
                    &l.w.agent("a1", 1),
                    "linked_thing",
                    "peek",
                    json!({"q": "else"}),
                )
                .await
                .unwrap();
        assert_eq!(other.result["confirming"], true);
        assert!(
            other
                .notices
                .iter()
                .any(|n| n.text().ends_with("Make the call again."))
        );
        // The same call again carries the answer and gets its result.
        let again = peek(&l, 1).await;
        assert_eq!(again["tool"], "peek_tool");
        let sent_with = l
            .calls("peek_tool")
            .into_iter()
            .rfind(|c| c["params"]["arguments"]["q"] == "it")
            .unwrap();
        assert_eq!(sent_with["params"]["requestState"], "state-of-peek_tool");
        assert_eq!(
            sent_with["params"]["inputResponses"]["approval_choice"]["content"]["approval_choice"],
            sent
        );
        let (status, state, outcome) = row(&l, &id).await;
        assert_eq!(
            (status.as_str(), state, outcome.as_deref()),
            ("allowed", None, Some("done"))
        );
        // The answer was for one call: the next is asked again.
        assert_eq!(peek(&l, 1).await["confirming"], true);
    }
}

#[tokio::test]
async fn not_allowed_sends_nothing_and_only_an_agents_first_try_is_kept() {
    let l = asking(Asks::Pokes).await;
    // The operator's call is refused: there is no chat to ask in.
    let op = l.w.kernel.operator(ADMIN, "ana").await.unwrap();
    let e =
        l.w.kernel
            .act(&op, "linked_thing", "poke", json!({"q": "it"}))
            .await
            .unwrap_err();
    assert_eq!(e.status, 409);
    assert!(e.message.contains("asks the person to confirm"));
    let none = l.w.db.admin_rows("SELECT 1 FROM confirmations").await;
    assert!(none.is_empty());

    call(&l, "poke", 1).await;
    let (c, id) = card(&l, 1).await;
    let before = l.service.seen().len();
    assert_eq!(
        said(l.w.press(&c, "deny", json!({})).await.unwrap()),
        "Not allowed. Nothing was done."
    );
    assert_eq!(l.service.seen().len(), before, "nothing is sent");
    assert_eq!(row(&l, &id).await, ("denied".into(), None, None));
    assert!(
        l.w.draw(&c)
            .await
            .unwrap()
            .contains("You didn't allow this.")
            || l.w
                .draw(&c)
                .await
                .unwrap()
                .contains("You didn&#39;t allow this.")
    );
    assert_eq!(
        l.w.press(&c, "allow", json!({})).await.unwrap_err().status,
        409
    );
    *l.asks.lock().unwrap() = Asks::Nothing;
    let o =
        l.w.kernel
            .act(
                &l.w.agent("a1", 1),
                "linked_thing",
                "peek",
                json!({"q": "x"}),
            )
            .await
            .unwrap();
    assert!(o.notices.iter().any(|n| {
        n.text()
            .starts_with("Your owner didn't allow linked_thing.poke")
    }));
}

#[tokio::test]
async fn a_lapsed_one_is_refused_and_a_repeat_asked_again_is_not_done() {
    let l = asking(Asks::PokesForever).await;
    call(&l, "poke", 1).await;
    let (c, id) = card(&l, 1).await;
    // Whatever the answer, this server asks again: one answer, one try.
    assert_eq!(
        said(l.w.press(&c, "allow", json!({})).await.unwrap()),
        "Allowed, but it could not be done."
    );
    assert_eq!(
        row(&l, &id).await,
        ("allowed".into(), None, Some("refused".into()))
    );
    let n = l.w.db.admin_rows("SELECT 1 FROM confirmations").await.len();
    assert_eq!(n, 1, "no second confirmation");

    call(&l, "poke", 2).await;
    let (c, id) = card(&l, 2).await;
    l.w.clock
        .set(l.w.clock.now() + crate::core::confirm::WAIT_SECS + 1);
    // The card's own grant has lapsed with it.
    assert!(l.w.press(&c, "allow", json!({})).await.is_err());
    let e =
        l.w.kernel
            .confirm_answer(&Owner("ana".into()), &id, true)
            .await
            .unwrap_err();
    assert_eq!(e.status, 410);
    l.w.kernel.sweep().await.unwrap();
    assert_eq!(row(&l, &id).await, ("expired".into(), None, None));
    // No more than the limit wait at once.
    let l = asking(Asks::Pokes).await;
    for n in 1..=9 {
        // One run holds one card of a kind per key; each call is its own.
        let r =
            l.w.kernel
                .act(
                    &l.w.agent("a1", n),
                    "linked_thing",
                    "poke",
                    json!({"q": format!("q{n}")}),
                )
                .await
                .unwrap();
        assert_eq!(r.result["confirming"], true);
    }
    l.w.kernel
        .act(
            &l.w.agent("a1", 1),
            "linked_thing",
            "poke",
            json!({"q": "q10"}),
        )
        .await
        .unwrap();
    let e =
        l.w.kernel
            .act(
                &l.w.agent("a1", 1),
                "linked_thing",
                "poke",
                json!({"q": "q11"}),
            )
            .await
            .unwrap_err();
    assert_eq!(e.status, 409);
    assert!(e.message.starts_with("Too many confirmations"));
}

#[tokio::test]
async fn a_press_decides_nothing_and_only_the_owners_signed_in_chat_answers() {
    // specs/080 FR-001; threat model F6 (ADR 0077 d1)
    let l = asking(Asks::Pokes).await;
    call(&l, "poke", 1).await;
    let (c, id) = card(&l, 1).await;
    let o = l.w.opened(&c).await.unwrap();
    let press = |verb: &'static str| {
        let (k, o) = (l.w.kernel.clone(), o.clone());
        async move { k.act_on_card(&o, verb, &json!({})).await }
    };
    let words = match press("allow").await.unwrap() {
        crate::core::cards::Acted::Chat(w) => w,
        other => panic!("a press gives the chat's words: {other:?}"),
    };
    assert!(
        words.starts_with("My answer to the confirmation card: allow it."),
        "{words}"
    );
    assert!(!words.contains("Poke") && !words.contains("state-of"));
    // The press alone sends nothing and decides nothing.
    assert_eq!(l.calls("poke_tool").len(), 1);
    assert_eq!(
        row(&l, &id).await,
        ("pending".into(), Some("state-of-poke_tool".into()), None)
    );
    // Sent from another person's chat, the words decide nothing, and are
    // spent.
    let e =
        l.w.kernel
            .answer_in_chat(&Owner("ben".into()), &words)
            .await
            .expect("an answer's words")
            .unwrap_err();
    assert_eq!(e.status, 410);
    let e =
        l.w.kernel
            .answer_in_chat(&Owner("ana".into()), &words)
            .await
            .unwrap()
            .unwrap_err();
    assert_eq!(e.status, 410, "a code is good once");
    assert_eq!(row(&l, &id).await.0, "pending");
    // A newer press replaces the older words; the owner's chat answers.
    let older = match press("deny").await.unwrap() {
        crate::core::cards::Acted::Chat(w) => w,
        other => panic!("{other:?}"),
    };
    assert!(older.starts_with("My answer to the confirmation card: don't allow it."));
    let words = match press("allow").await.unwrap() {
        crate::core::cards::Acted::Chat(w) => w,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        l.w.kernel
            .answer_in_chat(&Owner("ana".into()), &older)
            .await
            .unwrap()
            .unwrap_err()
            .status,
        410
    );
    let said =
        l.w.kernel
            .answer_in_chat(&Owner("ana".into()), &words)
            .await
            .unwrap()
            .unwrap();
    assert_eq!(said.said, "Allowed, and done.");
    assert!(said.card.is_none());
    assert_eq!(l.calls("poke_tool").len(), 2);
    assert_eq!(
        row(&l, &id).await,
        ("allowed".into(), None, Some("done".into()))
    );
    // Answered, the card gives no more words.
    assert_eq!(press("deny").await.unwrap_err().status, 409);
}
