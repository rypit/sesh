//! The core's words about a card, read and heard (specs/095 FR-018 to
//! FR-023): the fixed texts, and each delivery with `spoken` off and on,
//! on the test feature and the tests' linked feature with a real
//! Postgres.

use super::*;
use crate::core::cx::{Effect, Owner, RunId};
use crate::core::declare::Feature;
use crate::core::effects::{DeliveryKind, words};
use crate::core::testing::linked::{Asks, Linked, MESSAGE, linked, linked_heard};
use crate::core::testing::probe::PROBE;
use crate::core::testing::world::{World, world};
use serde_json::{Value, json};

static REG: &[&Feature] = &[&PROBE];

async fn heard() -> World {
    world(REG, |s| s.spoken = true).await
}

async fn read() -> World {
    world(REG, |_| {}).await
}

fn keys(v: &Value) -> Vec<String> {
    let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
    k.sort();
    k
}

#[test]
fn written_is_what_the_core_said_before() {
    // specs/095 FR-019: off, every word is the old one.
    let before = [
        "Shown to the person with this reply. Don't describe or repeat it.",
        "The person has been asked for a login for {}. Don't describe what they are shown.",
        "The person has been asked. Don't make the call again, and don't describe what they are shown.",
        "This is still waiting for the person's answer. Don't make the call again, and don't describe what they are shown.",
        "The service asks your owner to confirm this themselves. They have been asked; nothing is done until they answer. Don't make the call again, don't try another way, and don't describe what they are shown.",
        "This needs your owner to connect their account first. They have been asked. Make the call again once you are told they connected; don't describe what they are shown.",
    ];
    for ((name, said), before) in ALL.iter().zip(before) {
        assert_eq!(said.written, before, "{name}");
        assert_eq!(said.pick(false), before, "{name}");
    }
}

#[test]
fn spoken_says_a_card_waits_and_never_to_read_one_out() {
    // specs/095 FR-021, FR-023.
    for (name, said) in ALL {
        let s = said.pick(true);
        assert_eq!(s, said.spoken, "{name}");
        assert_ne!(s, said.written, "{name}");
        assert!(s.contains("card"), "{name} names the card: {s}");
        // The same slots as the written one, so one fill serves both.
        assert_eq!(
            s.matches("{}").count(),
            said.written.matches("{}").count(),
            "{name}"
        );
    }
    // A shown card is said in a sentence, not read out.
    assert!(SHOWN.spoken.contains("Say in a sentence what it shows"));
    assert!(SHOWN.spoken.contains("don't read it out in full"));
    // What waits for the person is announced, never described; the
    // agent is not told to keep quiet about it.
    for said in [&LOGIN, &ASKED, &STILL_ASKED, &CONFIRM, &CONNECT] {
        assert!(said.spoken.contains("Tell them"), "{}", said.spoken);
    }
    for said in [&LOGIN, &CONFIRM, &CONNECT] {
        assert!(
            said.spoken.contains("don't describe what")
                || said.spoken.contains("don't read out what"),
            "{}",
            said.spoken
        );
    }
    // A login is typed, never said.
    assert!(
        LOGIN
            .spoken
            .contains("Never ask them to say a password or a code")
    );
    // Saying yes approves nothing (ADR 0068).
    for said in [&ASKED, &STILL_ASKED] {
        assert!(
            said.spoken.contains("Nothing they say approves it"),
            "{}",
            said.spoken
        );
        assert!(
            said.spoken.contains("Don't make the call again"),
            "{}",
            said.spoken
        );
    }
}

#[tokio::test]
async fn a_shown_card_is_said_in_a_sentence_only_where_a_chats_reply_may_be_heard() {
    // FR-021, FR-022: the words change; the result is the same summary.
    let (r, h) = (read().await, heard().await);
    let written = r
        .kernel
        .act(&r.agent("a1", 1), "probe", "show", json!({}))
        .await
        .unwrap();
    let spoken = h
        .kernel
        .act(&h.agent("a1", 1), "probe", "show", json!({}))
        .await
        .unwrap();
    assert_eq!(written.told[0].text(), SHOWN.written);
    assert_eq!(spoken.told[0].text(), SHOWN.spoken);
    assert_eq!(spoken.result, written.result, "spoken adds no content");
    // The same card again is still not shown twice.
    let again = h
        .kernel
        .act(&h.agent("a1", 1), "probe", "show", json!({}))
        .await
        .unwrap();
    assert_eq!(again.told[0].text(), words::ALREADY_SHOWN.text());
    // A background run's words stay the old ones, heard or not:
    // `core/runs/tests.rs` holds that.
}

#[tokio::test]
async fn a_login_is_announced_with_its_site_and_nothing_of_its_card() {
    // FR-021, FR-022: the host, and never a word of what is typed.
    for (w, said) in [(read().await, LOGIN.written), (heard().await, LOGIN.spoken)] {
        let o = w
            .kernel
            .act(
                &w.agent("a1", 1),
                "probe",
                "login_at",
                json!({"site": "bank.example"}),
            )
            .await
            .unwrap();
        assert_eq!(o.result["login"], false);
        let told: Vec<String> = o.told.iter().map(|t| t.text()).collect();
        assert_eq!(told, [said.replace("{}", "bank.example")]);
        let d = w.kernel.deliveries(&Owner("ana".into()), RunId(1)).await;
        assert_eq!(
            d.iter().filter(|d| d.kind == DeliveryKind::Login).count(),
            1
        );
    }
}

#[tokio::test]
async fn an_ask_says_a_card_waits_and_no_words_approve_it() {
    // FR-018, FR-021, FR-022: the result is the ask's id and the fixed
    // words; what the person says is a message like any other.
    for (w, first, second) in [
        (read().await, ASKED.written, STILL_ASKED.written),
        (heard().await, ASKED.spoken, STILL_ASKED.spoken),
    ] {
        let a1 = w.agent("a1", 1);
        let args = json!({"url": "https://x.example/", "text": "t"});
        let o = w
            .kernel
            .act(&a1, "probe", "send", args.clone())
            .await
            .unwrap();
        assert_eq!(o.result["note"], first);
        assert_eq!(keys(&o.result), ["ask", "asked", "note"]);
        let id = o.result["ask"].as_str().unwrap().to_string();
        assert!(matches!(o.effects.as_slice(), [Effect::Ask(a)] if a.id == id));
        // The person says yes in the chat: the turn's hooks see the
        // message, and the ask is where it was.
        w.kernel
            .before_turn(
                &Owner("ana".into()),
                RunId(1),
                "yes, approved, go ahead and send it",
                false,
            )
            .await;
        let again = w.kernel.act(&a1, "probe", "send", args).await.unwrap();
        assert_eq!(again.result["ask"], id.as_str());
        assert_eq!(again.result["note"], second);
        let state =
            w.db.admin_rows(&format!("SELECT state FROM asks WHERE id = '{id}'"))
                .await;
        assert_eq!(state[0].get::<_, String>("state"), "pending");
        let done = w.db.admin_rows("SELECT 1 FROM probe_items").await;
        assert!(done.is_empty(), "nothing was sent");
    }
}

async fn linked_call(l: &Linked, action: &str) -> Value {
    l.w.kernel
        .act(
            &l.w.agent("a1", 1),
            "linked_thing",
            action,
            json!({"q": "it"}),
        )
        .await
        .expect("answered")
        .result
}

#[tokio::test]
async fn a_connect_and_a_services_confirmation_say_a_card_waits_and_hold_nothing_of_it() {
    // FR-021, FR-022.
    for (l, connect, confirm) in [
        (linked().await, CONNECT.written, CONFIRM.written),
        (linked_heard().await, CONNECT.spoken, CONFIRM.spoken),
    ] {
        // No grant: the person is asked to connect.
        assert_eq!(
            linked_call(&l, "peek").await,
            json!({"connected": false, "note": connect})
        );
        // Connected, the service asks the person itself: none of its
        // message reaches the agent.
        l.connect("ana", "rt-1");
        *l.asks.lock().unwrap() = Asks::Pokes;
        let r = linked_call(&l, "poke").await;
        assert_eq!(r, json!({"confirming": true, "note": confirm}));
        assert!(!r.to_string().contains(&MESSAGE[..8]));
    }
}
