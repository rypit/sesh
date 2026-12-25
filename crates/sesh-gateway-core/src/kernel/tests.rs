//! The kernel tier (specs/037 contract §13, ADR 0043 d23): the one path,
//! on the test feature, with a real Postgres. Each test names the ledger
//! lines it checks (`specs/037-features-and-core/ledger/checks.md`).

use super::*;
use crate::cx::Effect;
use crate::declare::InStep;
use crate::declare::Reaches;
use crate::testing::probe::PROBE;
use crate::testing::world::{A1, A2, B1};
use crate::testing::world::{START, World, world};
use serde_json::json;
use std::sync::atomic::Ordering;

static REG: &[&Feature] = &[&PROBE];

async fn w() -> World {
    world(REG, |_| {}).await
}

/// Every item, as the admin sees them: (owner, text).
async fn items(w: &World) -> Vec<(String, String)> {
    w.db.admin_rows("SELECT owner, text FROM probe_items ORDER BY id")
        .await
        .iter()
        .map(|r| (r.get("owner"), r.get("text")))
        .collect()
}

fn pair(owner: &str, text: &str) -> (String, String) {
    (owner.into(), text.into())
}

/// The audit rows' outcomes and reasons, in order.
async fn outcomes(w: &World) -> Vec<(String, String)> {
    w.db.audit_rows()
        .await
        .iter()
        .map(|r| {
            (
                r["outcome"].as_str().unwrap_or("").to_string(),
                r["reason"].as_str().unwrap_or("").to_string(),
            )
        })
        .collect()
}

/// The ask a call made, from its result.
fn ask_of(o: &Outcome) -> String {
    assert_eq!(o.result["asked"], true, "{:?}", o.result);
    let id = o.result["ask"].as_str().unwrap().to_string();
    assert!(
        o.effects
            .iter()
            .any(|e| matches!(e, Effect::Ask(r) if r.id == id)),
        "the ask is an effect for the person"
    );
    id
}

async fn ask_state(w: &World, id: &str) -> (String, bool) {
    let r = &w
        .db
        .admin_rows(&format!(
            "SELECT state, args IS NOT NULL AS has_args FROM asks WHERE id = '{id}'"
        ))
        .await[0];
    (r.get("state"), r.get("has_args"))
}

async fn add(w: &World, who: &Authorised, text: &str) {
    w.kernel
        .act(who, "probe", "add", json!({"text": text}))
        .await
        .expect("added");
}

// ---------------------------------------------------------------------------
// Isolation: the owner comes from the actor

#[tokio::test]
async fn a_handler_sees_only_its_owners_rows() {
    // L-ISO-004
    let w = w().await;
    add(&w, &w.agent("a1", 1), "ana-1").await;
    add(&w, &w.agent("b1", 2), "ben-1").await;
    add(&w, &w.operator("ana").await, "ana-2").await;
    let texts = |o: Outcome| -> Vec<String> {
        o.result
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["text"].as_str().unwrap().to_string())
            .collect()
    };
    let ana = w
        .kernel
        .act(&w.agent("a1", 1), "probe", "list", json!({}))
        .await
        .unwrap();
    assert_eq!(texts(ana), ["ana-1", "ana-2"]);
    let ben = w
        .kernel
        .act(&w.operator("ben").await, "probe", "list", json!({}))
        .await
        .unwrap();
    assert_eq!(texts(ben), ["ben-1"]);
    // An update with no owner clause reaches only the caller's rows.
    w.kernel
        .act(
            &w.agent("b1", 2),
            "probe",
            "touch",
            json!({"text": "ana-1"}),
        )
        .await
        .unwrap();
    let seen =
        w.db.admin_rows("SELECT count(*) AS n FROM probe_items WHERE seen")
            .await;
    assert_eq!(seen[0].get::<_, i64>("n"), 0);
}

#[tokio::test]
async fn nothing_an_agent_adds_to_its_arguments_is_read() {
    // L-ISO-003 (an `owner` sent anyway), L-ISO-007, L-APR-002
    let w = w().await;
    let a1 = w.agent("a1", 1);
    for (action, extra) in [
        ("add", json!({"text": "x", "owner": "ben"})),
        ("add", json!({"text": "x", "user": "ben"})),
        ("remove", json!({"text": "x", "approved": true})),
        ("remove", json!({"text": "x", "chosen": {"a": 1}})),
        ("remove", json!({"text": "x", "approval": "yes"})),
        (
            "send",
            json!({"url": "https://x.example/", "text": "x", "scope": "all"}),
        ),
    ] {
        let r = w.kernel.act(&a1, "probe", action, extra.clone()).await;
        let e = r.unwrap_err();
        assert_eq!(e.status, 400, "{extra}");
        assert!(e.message.ends_with("is not allowed"), "{}", e.message);
    }
    assert!(items(&w).await.is_empty());
    assert!(w.channel.all().is_empty(), "nobody was asked");
    let rows = outcomes(&w).await;
    assert_eq!(rows.len(), 6, "one row each");
    assert!(
        rows.iter()
            .all(|(o, why)| o == "refused" && why == "is not allowed")
    );
}

#[tokio::test]
async fn an_agent_whose_owner_is_gone_gets_no_scope() {
    // L-ISO-002
    let w = w().await;
    let a1 = w.agent("a1", 1);
    for gone in ["household", "", "carl"] {
        w.dir
            .change(|a, _| a.agents.iter_mut().find(|x| x.id == A1).unwrap().owner = gone.into());
        let e = w
            .kernel
            .act(&a1, "probe", "list", json!({}))
            .await
            .unwrap_err();
        assert_eq!(
            (e.status, e.message.as_str()),
            (403, "this agent's owner was removed"),
            "{gone:?}"
        );
    }
    // Removed from the agents file, its next call is refused.
    w.dir.change(|a, _| a.agents.retain(|x| x.id != A1));
    let e = w
        .kernel
        .act(&a1, "probe", "list", json!({}))
        .await
        .unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (403, "agent no longer exists")
    );
    assert_eq!(outcomes(&w).await.len(), 4);
}

#[tokio::test]
async fn every_refusal_at_the_boundary_has_its_status_and_one_audit_row() {
    // L-ISO-009, L-ISO-010, L-AUD-009
    let w = w().await;
    assert_eq!(
        w.kernel.agent("forged", RunId(1)).unwrap_err().status,
        401,
        "an unknown token"
    );
    let a1 = w.agent("a1", 1);
    let a2 = w.agent("a2", 1);
    let cases = [
        (
            &a2,
            "probe",
            "add",
            json!({"text": "x"}),
            403,
            "feature not granted to this agent",
        ),
        (
            &a2,
            "probe",
            "list",
            json!({}),
            403,
            "feature not granted to this agent",
        ),
        (
            &a1,
            "nothing",
            "list",
            json!({}),
            403,
            "feature not granted to this agent",
        ),
        (&a1, "probe", "nothing", json!({}), 404, "no such action"),
        (&a1, "probe", "add", json!({}), 400, "is required"),
        (
            &a1,
            "probe",
            "add",
            json!({"text": ""}),
            400,
            "is too short",
        ),
        (
            &a1,
            "probe",
            "add",
            json!({"text": 5}),
            400,
            "must be a string",
        ),
        (&a1, "probe", "add", json!("x"), 400, "must be an object"),
    ];
    for (who, f, a, args, status, reason) in cases.iter() {
        let e = w.kernel.act(who, f, a, args.clone()).await.unwrap_err();
        assert_eq!(e.status, *status, "{f}.{a} {args}");
        let rows = outcomes(&w).await;
        assert_eq!(
            rows.last().unwrap(),
            &("refused".to_string(), reason.to_string())
        );
        // A text past its bound: the caller is told the bound, which
        // its tool list doesn't show; the audit row keeps the fixed
        // word (specs/047 FR-004; ADR 0048 d5).
        if *reason == "is too short" {
            assert_eq!(e.message, "input.text is too short: at least 1 character");
        }
    }
    assert_eq!(outcomes(&w).await.len(), cases.len(), "one row each");
    assert!(items(&w).await.is_empty());
    // The operator reaches only what is offered as a command, and needs
    // the admin token; an agent's token in its place is refused, audited.
    assert_eq!(
        w.kernel.operator("wrong", "ana").await.unwrap_err().status,
        401
    );
    assert_eq!(
        w.kernel
            .operator(super::super::testing::world::ADMIN, "carl")
            .await
            .unwrap_err()
            .status,
        404
    );
    let e = w.kernel.operator("tok-a1", "ana").await.unwrap_err();
    assert_eq!(e.status, 403);
    let last = w.db.audit_rows().await.pop().unwrap();
    assert_eq!(
        (last["actor"].as_str(), last["agent"].as_str()),
        (Some("agent"), Some(A1))
    );
}

// ---------------------------------------------------------------------------
// The audit log

#[tokio::test]
async fn a_change_is_audited_before_and_after_and_a_read_once() {
    // L-AUD-003
    let w = w().await;
    let a1 = w.agent("a1", 7);
    add(&w, &a1, "x").await;
    w.kernel.act(&a1, "probe", "list", json!({})).await.unwrap();
    let rows = w.db.audit_rows().await;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["outcome"], "attempted");
    assert_eq!(rows[1]["outcome"], "allowed");
    assert!(rows[0]["call"].is_string());
    assert_eq!(rows[0]["call"], rows[1]["call"], "linked by one call id");
    for r in &rows {
        assert_eq!(
            (
                r["actor"].as_str(),
                r["agent"].as_str(),
                r["owner"].as_str(),
                r["run"].as_i64()
            ),
            (Some("agent"), Some(A1), Some("ana"), Some(7))
        );
    }
    assert_eq!(rows[2]["outcome"], "allowed");
    assert_eq!(rows[2]["action"], "list");
    assert!(rows[2]["call"].is_null(), "a read has no call id");
}

#[tokio::test]
async fn with_the_audit_log_refusing_writes_nothing_acts_and_nothing_returns() {
    // L-AUD-002, L-AUD-005
    let w = w().await;
    let a1 = w.agent("a1", 1);
    add(&w, &a1, "before").await;
    w.db.admin(&format!(
        "REVOKE INSERT ON audit FROM {}",
        crate::testing::ROLE
    ))
    .await;
    let e = w
        .kernel
        .act(&a1, "probe", "add", json!({"text": "after"}))
        .await
        .unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (503, "the audit log is unavailable; nothing was done")
    );
    let e = w
        .kernel
        .act(
            &w.operator("ana").await,
            "probe",
            "touch",
            json!({"text": "before"}),
        )
        .await
        .unwrap_err();
    assert_eq!(e.status, 503);
    assert_eq!(items(&w).await, [pair("ana", "before")]);
    assert_eq!(
        w.db.admin_rows("SELECT count(*) AS n FROM probe_items WHERE seen")
            .await[0]
            .get::<_, i64>("n"),
        0
    );
    // A read returns nothing it couldn't record.
    let e = w
        .kernel
        .act(&a1, "probe", "list", json!({}))
        .await
        .unwrap_err();
    assert_eq!((e.status, e.message.as_str()), (503, AUDIT_DOWN));
}

#[tokio::test]
async fn a_change_that_acted_but_could_not_record_its_outcome_says_so() {
    // L-AUD-004
    let w = w().await;
    w.db.admin(
        "CREATE FUNCTION only_intents() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN IF NEW.outcome <> 'attempted' THEN RAISE EXCEPTION 'no'; END IF; RETURN NEW; END $$;
         CREATE TRIGGER only_intents BEFORE INSERT ON audit
           FOR EACH ROW EXECUTE FUNCTION only_intents();",
    )
    .await;
    let a1 = w.agent("a1", 1);
    let e = w
        .kernel
        .act(&a1, "probe", "add", json!({"text": "x"}))
        .await
        .unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (
            500,
            "probe.add was done, but the audit log couldn't record it; don't do it again"
        )
    );
    assert_eq!(items(&w).await, [pair("ana", "x")], "it was done");
    let e = w
        .kernel
        .act(&a1, "probe", "add", json!({"text": "y", "fail": true}))
        .await
        .unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (
            500,
            "probe.add failed, and the audit log couldn't record it"
        )
    );
}

#[tokio::test]
async fn a_handlers_refusal_rolls_back_what_it_wrote() {
    // L-ISO-006 (one transaction per action)
    let w = w().await;
    let e = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "add",
            json!({"text": "x", "fail": true}),
        )
        .await
        .unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (400, "The item was not added.")
    );
    assert!(items(&w).await.is_empty(), "rolled back");
    let rows = w.db.audit_rows().await;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["outcome"], "attempted");
    assert_eq!(rows[1]["outcome"], "refused");
    assert_eq!(rows[0]["call"], rows[1]["call"]);
}

#[tokio::test]
async fn one_agent_holds_no_more_than_its_share_of_connections() {
    // An agent's slow calls hold connections: past `CALLS_AT_ONCE` it is
    // refused, not queued for the pool, and another agent still acts.
    let w = w().await;
    let held: Vec<_> = (0..CALLS_AT_ONCE)
        .map(|_| w.kernel.slots.take(A1).expect("a place"))
        .collect();
    let e = w
        .kernel
        .act(&w.agent("a1", 1), "probe", "add", json!({"text": "x"}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 429);
    assert!(items(&w).await.is_empty(), "nothing was done");
    add(&w, &w.agent("b1", 2), "y").await;
    drop(held);
    add(&w, &w.agent("a1", 1), "z").await;
    assert_eq!(items(&w).await.len(), 2);
}

#[tokio::test]
async fn the_audit_log_names_the_agent_by_its_id() {
    // L-AUD-037 (the gateway's half)
    let w = w().await;
    add(&w, &w.agent("a1", 1), "x").await;
    let rows = w.db.audit_rows().await;
    assert!(rows.iter().all(|r| r["agent"] == A1));
    assert!(
        !format!("{rows:?}").contains("Robin"),
        "never the display name"
    );
}

#[tokio::test]
async fn the_gateways_role_may_only_add_audit_rows_and_prune_old_ones() {
    // L-AUD-013, L-AUD-015 (the function and the role)
    let w = w().await;
    add(&w, &w.agent("a1", 1), "x").await;
    let mut c = w.db.pool.conn().await.unwrap();
    for sql in [
        "SELECT count(*) FROM audit",
        "UPDATE audit SET reason = 'x'",
        "DELETE FROM audit",
        "TRUNCATE audit",
    ] {
        let e = c.execute_core(sql, &[]).await.unwrap_err();
        assert!(e.is_refused(), "{sql}: {e}");
    }
    let audit = Audit::new(w.db.audit.clone());
    assert!(audit.prune(29).await.is_err(), "kept at least 30 days");
    w.db.admin(
        "INSERT INTO audit (at, actor, outcome) SELECT now() - interval '400 days', 'core', 'allowed'
         FROM generate_series(1, 3)",
    )
    .await;
    assert_eq!(audit.prune(365).await.unwrap(), 3);
    assert_eq!(audit.prune(365).await.unwrap(), 0);
    assert_eq!(w.db.audit_rows().await.len(), 2, "the recent rows stay");
}

// ---------------------------------------------------------------------------
// Gates by actor

#[tokio::test]
async fn a_person_or_the_operator_acts_without_a_gate_and_is_always_audited() {
    // L-APR-004
    let w = w().await;
    add(&w, &w.agent("a1", 1), "x").await;
    add(&w, &w.agent("a1", 1), "y").await;
    let removed = w
        .kernel
        .act(&w.person("ana"), "probe", "remove", json!({"text": "x"}))
        .await
        .unwrap();
    assert_eq!(removed.result["removed"], 1);
    w.kernel
        .act(
            &w.operator("ana").await,
            "probe",
            "remove",
            json!({"text": "y"}),
        )
        .await
        .unwrap();
    assert!(items(&w).await.is_empty());
    assert!(w.channel.all().is_empty(), "nobody was asked");
    let rows = w.db.audit_rows().await;
    let tail: Vec<(&str, &str)> = rows[4..]
        .iter()
        .map(|r| (r["actor"].as_str().unwrap(), r["outcome"].as_str().unwrap()))
        .collect();
    assert_eq!(
        tail,
        [
            ("person", "attempted"),
            ("person", "allowed"),
            ("operator", "attempted"),
            ("operator", "allowed")
        ]
    );
    // The same change from an agent asks.
    add(&w, &w.agent("a1", 1), "z").await;
    let o = w
        .kernel
        .act(&w.agent("a1", 1), "probe", "remove", json!({"text": "z"}))
        .await
        .unwrap();
    ask_of(&o);
}

#[tokio::test]
async fn an_agents_change_that_asks_changes_nothing_until_the_person_says_yes() {
    // L-APR-001, L-AUD-007, L-APR-024, L-AUD-006
    let w = w().await;
    let a1 = w.agent("a1", 3);
    add(&w, &a1, "x").await;
    let before = w.db.audit_rows().await.len();
    let o = w
        .kernel
        .act(&a1, "probe", "remove", json!({"text": "x"}))
        .await
        .unwrap();
    let id = ask_of(&o);
    assert_eq!(items(&w).await, [pair("ana", "x")], "nothing changed yet");
    let rows = w.db.audit_rows().await;
    assert_eq!(rows.len(), before + 1, "one row, and no attempt");
    assert_eq!(rows[before]["outcome"], "asked");
    assert_eq!(rows[before]["call"], id.as_str());
    assert_eq!(ask_state(&w, &id).await, ("pending".into(), true));

    let asked = w.channel.last();
    let by = w.channel.owner(&asked);
    assert_eq!(asked, id);
    assert_eq!(
        w.kernel.answer(&id, &by, Answer::Yes).await.unwrap(),
        Answered::Ran("done")
    );
    assert!(items(&w).await.is_empty(), "the stored call ran, at once");
    let rows = w.db.audit_rows().await;
    let tail: Vec<(&str, &str, &str)> = rows[before + 1..]
        .iter()
        .map(|r| {
            (
                r["actor"].as_str().unwrap(),
                r["outcome"].as_str().unwrap(),
                r["call"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        tail,
        [
            ("person", "approved", id.as_str()),
            ("agent", "attempted", id.as_str()),
            ("agent", "allowed", id.as_str())
        ],
        "the decision, then the attempt, then the outcome, one call id"
    );
    // The run is the agent's that asked, in the run that asked.
    assert_eq!(rows[before + 2]["run"], 3);
    assert_eq!(
        rows[before + 3]["reason"],
        format!("approved {id}").as_str()
    );
    assert_eq!(ask_state(&w, &id).await.0, "done");
}

#[tokio::test]
async fn a_change_whose_check_refuses_is_refused_before_anyone_is_asked() {
    // L-APR-057's kernel half (`Change::check`: an agent's call is checked
    // before the gate; a refusal is audited, nobody is asked, nothing a
    // check wrote lasts; a person or the operator is not checked first)
    use crate::testing::probe::NEVER_SITE;
    let w = w().await;
    let a1 = w.agent("a1", 3);
    let before = w.db.audit_rows().await.len();
    let never = json!({"url": format!("https://{NEVER_SITE}/x"), "text": "t"});
    let e = w
        .kernel
        .act(&a1, "probe", "send", never.clone())
        .await
        .unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (400, "That site never takes items; nothing was sent.")
    );
    assert!(w.channel.all().is_empty(), "nobody was asked");
    assert!(
        items(&w).await.is_empty(),
        "the check's write was rolled back"
    );
    let rows = w.db.audit_rows().await;
    assert_eq!(rows.len(), before + 1, "one row, and no attempt");
    assert_eq!(rows[before]["outcome"], "refused");
    assert_eq!(
        rows[before]["reason"],
        "refused before anyone was asked: That site never takes items; nothing was sent."
    );
    let n = w.db.admin_rows("SELECT count(*) AS n FROM asks").await[0].get::<_, i64>("n");
    assert_eq!(n, 0);
    // A call its check passes asks as before.
    let o = w
        .kernel
        .act(
            &a1,
            "probe",
            "send",
            json!({"url": "https://fine.example/x", "text": "t"}),
        )
        .await
        .unwrap();
    ask_of(&o);
    assert!(items(&w).await.is_empty(), "nothing before the yes");
    // The operator acts without the gate, and without the check: the
    // handler is theirs to refuse.
    let op = w.operator("ana").await;
    w.kernel.act(&op, "probe", "send", never).await.unwrap();
    assert_eq!(items(&w).await, [pair("ana", "t")]);
}

#[tokio::test]
async fn an_ask_carries_no_secret_and_its_note_only_points_at_the_chat() {
    // L-APR-034, L-SEC-043; threat model F6: nothing that leaves the core
    // decides an ask.
    let w = w().await;
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "send",
            json!({"url": "https://x.example/", "text": "t"}),
        )
        .await
        .unwrap();
    let id = ask_of(&o);
    let seen = format!("{} {:?}", o.result, o.effects);
    assert!(
        !seen.contains("http"),
        "the agent's result holds no address"
    );
    let stored =
        w.db.admin_rows(&format!(
            "SELECT row_to_json(asks)::text AS r FROM asks WHERE id = '{id}'"
        ))
        .await[0]
            .get::<_, String>("r");
    assert!(!stored.contains("secret"), "{stored}");
    match w.channel.sent().last().unwrap() {
        crate::effects::Notification::Ask { ask, chat, .. } => {
            assert_eq!(ask, &id);
            assert_eq!(chat.as_deref(), Some("chat-a1-1"));
        }
        n => panic!("{n:?}"),
    }
}

#[tokio::test]
async fn only_the_asks_owner_decides_and_an_unknown_ask_is_not_found() {
    // L-APR-021
    let w = w().await;
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "send",
            json!({"url": "https://x.example/", "text": "t"}),
        )
        .await
        .unwrap();
    let id = ask_of(&o);
    for wrong in ["", "ben", "sesh"] {
        let e = w
            .kernel
            .answer(&id, &Owner(wrong.into()), Answer::Yes)
            .await
            .unwrap_err();
        assert_eq!(e.status, 403);
    }
    assert_eq!(ask_state(&w, &id).await.0, "pending");
    let e = w
        .kernel
        .answer("no-such-ask", &Owner("ana".into()), Answer::Yes)
        .await
        .unwrap_err();
    assert_eq!(e.status, 404);
    let rows = outcomes(&w).await;
    assert_eq!(
        rows[rows.len() - 4..],
        [
            ("refused".to_string(), "not the ask's owner".to_string()),
            ("refused".to_string(), "not the ask's owner".to_string()),
            ("refused".to_string(), "not the ask's owner".to_string()),
            ("refused".to_string(), "no such ask".to_string())
        ]
    );
    assert!(items(&w).await.is_empty());
}

#[tokio::test]
async fn approving_runs_the_stored_call_exactly_once_even_in_a_race() {
    // L-APR-022, L-APR-023
    let w = w().await;
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "send",
            json!({"url": "https://x.example/", "text": "t"}),
        )
        .await
        .unwrap();
    let id = ask_of(&o);
    let by = w.channel.owner(&id);
    let racers: Vec<_> = (0..4)
        .map(|_| {
            let (k, id, s) = (w.kernel.clone(), id.clone(), by.clone());
            tokio::spawn(async move { k.answer(&id, &s, Answer::Yes).await })
        })
        .collect();
    let mut won = 0;
    for r in racers {
        match r.await.unwrap() {
            Ok(Answered::Ran("done")) => won += 1,
            Err(e) => assert_eq!(e.status, 409),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(won, 1, "one decision wins");
    assert_eq!(items(&w).await.len(), 1, "it ran exactly once");
    assert_eq!(
        outcomes(&w)
            .await
            .iter()
            .filter(|(o, _)| o == "approved")
            .count(),
        1
    );
    // A decided ask never returns to pending: a later answer conflicts.
    for a in [Answer::Yes, Answer::No] {
        assert_eq!(w.kernel.answer(&id, &by, a).await.unwrap_err().status, 409);
    }
    assert_eq!(ask_state(&w, &id).await.0, "done");
}

#[tokio::test]
async fn an_identical_call_waits_then_collects_the_outcome_once() {
    // L-APR-029, L-APR-030, L-AUD-008
    let w = w().await;
    let a1 = w.agent("a1", 1);
    let args = json!({"url": "https://x.example/", "text": "t"});
    let id = ask_of(
        &w.kernel
            .act(&a1, "probe", "send", args.clone())
            .await
            .unwrap(),
    );
    // The same call, keys in another order: the same ask, still waiting.
    let again = w
        .kernel
        .act(
            &a1,
            "probe",
            "send",
            json!({"text": "t", "url": "https://x.example/"}),
        )
        .await
        .unwrap();
    assert_eq!(ask_of(&again), id);
    assert_eq!(w.channel.all().len(), 1, "asked once, notified once");
    let by = w.channel.owner(&id);
    w.kernel.answer(&id, &by, Answer::Yes).await.unwrap();
    // The next identical call collects the outcome without running again.
    let got = w
        .kernel
        .act(&a1, "probe", "send", args.clone())
        .await
        .unwrap();
    assert_eq!(got.result, json!({"sent": true}));
    assert_eq!(items(&w).await.len(), 1, "not run again");
    let rows = outcomes(&w).await;
    assert_eq!(
        rows.last().unwrap(),
        &(
            "delivered".to_string(),
            format!("outcome of ask {id} delivered; not run again")
        )
    );
    assert_eq!(
        ask_state(&w, &id).await,
        ("done".into(), false),
        "erased once delivered"
    );
    // Once collected, the same call is a new ask.
    let next = w.kernel.act(&a1, "probe", "send", args).await.unwrap();
    assert_ne!(ask_of(&next), id);
}

#[tokio::test]
async fn a_denied_or_expired_ask_never_runs_and_keeps_nothing_of_the_call() {
    // L-APR-028, L-CNT-001 (denial and expiry)
    let w = w().await;
    let a1 = w.agent("a1", 1);
    let args = json!({"url": "https://x.example/", "text": "t"});
    let id = ask_of(
        &w.kernel
            .act(&a1, "probe", "send", args.clone())
            .await
            .unwrap(),
    );
    let by = w.channel.owner(&id);
    assert_eq!(
        w.kernel.answer(&id, &by, Answer::No).await.unwrap(),
        Answered::Denied
    );
    assert_eq!(ask_state(&w, &id).await, ("denied".into(), false));
    let e = w
        .kernel
        .act(&a1, "probe", "send", args.clone())
        .await
        .unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (403, "probe.send was denied by the person; don't retry it")
    );

    // Expired: an identical call is told so; an answer after is refused.
    let args = json!({"url": "https://x.example/", "text": "u"});
    let id = ask_of(
        &w.kernel
            .act(&a1, "probe", "send", args.clone())
            .await
            .unwrap(),
    );
    let by = w.channel.owner(&id);
    w.clock.set(START + 901);
    let e = w.kernel.act(&a1, "probe", "send", args).await.unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (
            403,
            "the ask for probe.send expired; making the call again asks again"
        )
    );
    assert_eq!(ask_state(&w, &id).await, ("expired".into(), false));
    // An expired ask answers as expired whether or not it was marked yet
    // (specs/112 FR-003, ADR 0107 d1).
    assert_eq!(
        w.kernel
            .answer(&id, &by, Answer::Yes)
            .await
            .unwrap_err()
            .status,
        410
    );

    // The sweep expires what nobody asked again about; a late answer is 410.
    let id = ask_of(
        &w.kernel
            .act(
                &a1,
                "probe",
                "send",
                json!({"url": "https://x.example/", "text": "v"}),
            )
            .await
            .unwrap(),
    );
    let by = w.channel.owner(&id);
    w.clock.set(START + 2000);
    let late = w.kernel.answer(&id, &by, Answer::Yes).await.unwrap_err();
    assert_eq!(late.status, 410);
    let id = ask_of(
        &w.kernel
            .act(
                &a1,
                "probe",
                "send",
                json!({"url": "https://x.example/", "text": "w"}),
            )
            .await
            .unwrap(),
    );
    w.clock.set(START + 3000);
    w.kernel.sweep().await.unwrap();
    assert_eq!(ask_state(&w, &id).await, ("expired".into(), false));
    assert!(items(&w).await.is_empty(), "none ever ran");
}

#[tokio::test]
async fn an_ask_past_its_time_is_expired_wherever_it_is_read() {
    // specs/112 FR-001 to FR-003 (ADR 0107 d1): where an ask stands is
    // worked out in one place, so an ask past its time is expired to
    // every reader before any sweep has marked it.
    let w = world(REG, |s| s.hold = Duration::from_secs(4)).await;
    let (kernel, a1) = (w.kernel.clone(), w.agent("a1", 1));
    let held = tokio::spawn(async move {
        let started = std::time::Instant::now();
        let r = kernel
            .act(
                &a1,
                "probe",
                "send",
                json!({"url": "https://x.example/", "text": "held"}),
            )
            .await;
        (r, started.elapsed())
    });
    // The call holds on its ask; the ask's time passes meanwhile.
    let id = loop {
        if let Some(id) = w.channel.all().pop() {
            break id;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(ask_state(&w, &id).await.0, "pending");
    w.clock.set(START + 901);
    let (r, took) = held.await.unwrap();
    let e = r.unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (
            403,
            "the ask for probe.send expired; making the call again asks again"
        ),
        "the hold says so at once"
    );
    assert!(
        took < Duration::from_secs(3),
        "{took:?}: before the hold ends"
    );
    assert_eq!(ask_state(&w, &id).await, ("expired".into(), false));

    // The answer: 410 while it is late and unmarked, and 410 once marked.
    let w = self::w().await;
    let a1 = w.agent("a1", 1);
    let args = json!({"url": "https://x.example/", "text": "late"});
    let id = ask_of(
        &w.kernel
            .act(&a1, "probe", "send", args.clone())
            .await
            .unwrap(),
    );
    let by = w.channel.owner(&id);
    w.clock.set(START + 901);
    assert_eq!(ask_state(&w, &id).await.0, "pending", "no sweep ran");
    for marked in ["expired", "expired"] {
        let e = w.kernel.answer(&id, &by, Answer::Yes).await.unwrap_err();
        assert_eq!(
            (e.status, e.message.as_str()),
            (410, "this ask has expired")
        );
        assert_eq!(ask_state(&w, &id).await, (marked.into(), false));
    }
    assert_eq!(
        w.kernel
            .answer(&id, &by, Answer::No)
            .await
            .unwrap_err()
            .status,
        410,
        "a no after its time decides nothing either"
    );
    // The answer marked it, so the agent's same call is a new ask.
    let next = ask_of(&w.kernel.act(&a1, "probe", "send", args).await.unwrap());
    assert_ne!(next, id);

    // The gate: the same call after its time marks it and says so once;
    // the one after asks anew.
    let args = json!({"url": "https://x.example/", "text": "gate"});
    let id = ask_of(
        &w.kernel
            .act(&a1, "probe", "send", args.clone())
            .await
            .unwrap(),
    );
    w.clock.set(START + 2000);
    let e = w
        .kernel
        .act(&a1, "probe", "send", args.clone())
        .await
        .unwrap_err();
    assert_eq!(e.status, 403);
    assert_eq!(ask_state(&w, &id).await, ("expired".into(), false));
    let next = ask_of(&w.kernel.act(&a1, "probe", "send", args).await.unwrap());
    assert_ne!(next, id);
    assert!(items(&w).await.is_empty(), "none ever ran");
}

#[tokio::test]
async fn a_changed_call_or_another_agent_needs_its_own_approval() {
    // L-APR-006
    let w = w().await;
    let args = json!({"url": "https://x.example/", "text": "t"});
    let id = ask_of(
        &w.kernel
            .act(&w.agent("a1", 1), "probe", "send", args.clone())
            .await
            .unwrap(),
    );
    w.kernel
        .answer(&id, &w.channel.owner(&id), Answer::Yes)
        .await
        .unwrap();
    for (who, args) in [
        (A1, json!({"url": "https://x.example/", "text": "other"})),
        (A1, json!({"url": "https://y.example/", "text": "t"})),
        (B1, args.clone()),
    ] {
        let o = w
            .kernel
            .act(&w.agent(who, 1), "probe", "send", args)
            .await
            .unwrap();
        assert_ne!(ask_of(&o), id, "{who}: a call of its own");
    }
    assert_eq!(items(&w).await.len(), 1);
}

#[tokio::test]
async fn before_a_stored_call_runs_it_is_checked_again() {
    // L-APR-025
    let w = w().await;
    let id = ask_of(
        &w.kernel
            .act(
                &w.agent("a1", 1),
                "probe",
                "send",
                json!({"url": "https://x.example/", "text": "t"}),
            )
            .await
            .unwrap(),
    );
    w.dir
        .change(|a, _| a.agents.iter_mut().find(|x| x.id == A1).unwrap().features = vec![]);
    assert_eq!(
        w.kernel
            .answer(&id, &w.channel.owner(&id), Answer::Yes)
            .await
            .unwrap(),
        Answered::Ran("refused")
    );
    assert!(items(&w).await.is_empty());
    let rows = outcomes(&w).await;
    assert_eq!(
        rows.last().unwrap(),
        &(
            "refused".to_string(),
            format!("approved {id}, not run: feature not granted to this agent")
        )
    );
    assert!(!rows.iter().any(|(o, _)| o == "attempted"));
}

/// The audit rows under stored call `call`: (outcome, reason).
async fn rows_of_call(w: &World, call: &str) -> Vec<(String, String)> {
    w.db.audit_rows()
        .await
        .iter()
        .filter(|r| r["call"] == call)
        .map(|r| {
            (
                r["outcome"].as_str().unwrap_or("").to_string(),
                r["reason"].as_str().unwrap_or("").to_string(),
            )
        })
        .collect()
}

#[tokio::test]
async fn a_stored_call_is_refused_the_same_way_whatever_approved_it() {
    // specs/112 FR-007 to FR-011 (ADR 0107 d2): an approved ask's call
    // goes through `Kernel::stored`, as a confirmed step's and a list
    // row's do (their halves are in `confirm/tests.rs` and
    // `runs/tests.rs`). Each refusal: not run, one `refused` row under
    // the call's id that says what let it run and why it didn't, and the
    // ask's entry says refused.
    use crate::testing::probe::SENDS_STOPPED;
    type Break = fn(&World) -> BoxFuture<'_, ()>;
    let cases: [(&str, Break, &str); 5] = [
        (
            "the agent is gone",
            |w| Box::pin(async move { w.dir.change(|a, _| a.agents.retain(|x| x.id != A1)) }),
            "",
        ),
        (
            "its owner changed",
            |w| {
                Box::pin(async move {
                    w.dir.change(|a, _| {
                        a.agents.iter_mut().find(|x| x.id == A1).unwrap().owner = "ben".into()
                    })
                })
            },
            "the agent's owner changed",
        ),
        (
            "its feature was withdrawn",
            |w| {
                Box::pin(async move {
                    w.dir.change(|a, _| {
                        a.agents.iter_mut().find(|x| x.id == A1).unwrap().features = vec![]
                    })
                })
            },
            "feature not granted to this agent",
        ),
        (
            "its arguments no longer fit",
            |w| {
                Box::pin(async move {
                    w.db.admin("UPDATE asks SET args = '{\"url\": 5}'::jsonb")
                        .await
                })
            },
            "",
        ),
        (
            "its check now fails",
            |w| {
                Box::pin(async move {
                    w.db.admin(&format!(
                        "INSERT INTO probe_items (owner, text) VALUES ('ana', '{SENDS_STOPPED}')"
                    ))
                    .await
                })
            },
            "",
        ),
    ];
    for (name, breaks, why) in cases {
        let w = w().await;
        let id = ask_of(
            &w.kernel
                .act(
                    &w.agent("a1", 1),
                    "probe",
                    "send",
                    json!({"url": "https://x.example/", "text": "t"}),
                )
                .await
                .unwrap(),
        );
        let by = w.channel.owner(&id);
        breaks(&w).await;
        assert_eq!(
            w.kernel.answer(&id, &by, Answer::Yes).await.unwrap(),
            Answered::Ran("refused"),
            "{name}"
        );
        assert!(
            w.db.admin_rows("SELECT 1 FROM probe_items WHERE sent_to IS NOT NULL")
                .await
                .is_empty(),
            "{name}: not run"
        );
        let rows = rows_of_call(&w, &id).await;
        let said: Vec<&(String, String)> = rows.iter().filter(|(o, _)| o != "asked").collect();
        // The yes itself, then the one refusal.
        let refused: Vec<&&(String, String)> =
            said.iter().filter(|(o, _)| o == "refused").collect();
        assert_eq!(refused.len(), 1, "{name}: {rows:?}");
        let reason = &refused[0].1;
        assert!(
            reason.starts_with(&format!("approved {id}, not run: ")),
            "{name}: {reason}"
        );
        assert!(reason.ends_with(why), "{name}: {reason}");
        assert!(
            !rows.iter().any(|(o, _)| o == "attempted"),
            "{name}: {rows:?}"
        );
        let entry =
            w.db.admin_rows("SELECT outcome FROM run_entries WHERE run = 1 AND action = 'send'")
                .await;
        assert_eq!(entry.len(), 1, "{name}: the ask's own entry, no other");
        assert_eq!(entry[0].get::<_, String>("outcome"), "refused", "{name}");
        assert_eq!(
            w.db.admin_rows(&format!("SELECT outcome FROM asks WHERE id = '{id}'"))
                .await[0]
                .get::<_, Option<String>>("outcome")
                .as_deref(),
            Some("refused"),
            "{name}"
        );
    }
}

#[tokio::test]
async fn an_ask_runs_only_under_the_owner_it_was_made_for() {
    // L-APR-026
    let w = w().await;
    let id = ask_of(
        &w.kernel
            .act(
                &w.agent("a1", 1),
                "probe",
                "send",
                json!({"url": "https://x.example/", "text": "t"}),
            )
            .await
            .unwrap(),
    );
    // The agent moves to ben before ana says yes.
    w.dir
        .change(|a, _| a.agents.iter_mut().find(|x| x.id == A1).unwrap().owner = "ben".into());
    assert_eq!(
        w.kernel
            .answer(&id, &w.channel.owner(&id), Answer::Yes)
            .await
            .unwrap(),
        Answered::Ran("refused")
    );
    assert!(items(&w).await.is_empty(), "nothing, under either owner");
}

#[tokio::test]
async fn a_call_cut_off_by_a_restart_is_never_run_again() {
    // L-APR-027
    let w = w().await;
    let a1 = w.agent("a1", 1);
    let args = json!({"url": "https://x.example/", "text": "t"});
    let id = ask_of(
        &w.kernel
            .act(&a1, "probe", "send", args.clone())
            .await
            .unwrap(),
    );
    w.db.admin(&format!(
        "UPDATE asks SET state = 'running' WHERE id = '{id}'"
    ))
    .await;
    assert_eq!(w.kernel.recover().await.unwrap(), 1);
    let r = &w
        .db
        .admin_rows(&format!(
            "SELECT state, outcome FROM asks WHERE id = '{id}'"
        ))
        .await[0];
    assert_eq!(
        (r.get::<_, String>("state"), r.get::<_, String>("outcome")),
        ("done".into(), "unknown".into())
    );
    assert_eq!(w.kernel.recover().await.unwrap(), 0);
    assert!(items(&w).await.is_empty());
}

#[tokio::test]
async fn the_hold_returns_an_answer_given_while_it_waits() {
    // L-APR-032
    let w = world(REG, |s| s.hold = Duration::from_secs(10)).await;
    let (kernel, channel) = (w.kernel.clone(), w.channel.clone());
    let person = tokio::spawn(async move {
        loop {
            if let Some(id) = channel.all().pop() {
                return kernel.answer(&id, &channel.owner(&id), Answer::Yes).await;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    });
    let started = std::time::Instant::now();
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "send",
            json!({"url": "https://x.example/", "text": "t"}),
        )
        .await
        .unwrap();
    assert_eq!(
        o.result,
        json!({"sent": true}),
        "the outcome, in the same call"
    );
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "ended at the answer"
    );
    assert_eq!(person.await.unwrap().unwrap(), Answered::Ran("done"));
    assert_eq!(outcomes(&w).await.last().unwrap().0, "delivered");

    // Unanswered, it returns at the end of the hold.
    let w = world(REG, |s| s.hold = Duration::from_millis(300)).await;
    let started = std::time::Instant::now();
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "send",
            json!({"url": "https://x.example/", "text": "t"}),
        )
        .await
        .unwrap();
    ask_of(&o);
    assert!(started.elapsed() >= Duration::from_millis(300));
}

#[tokio::test]
async fn an_unanswered_ask_is_no_error_and_a_channel_down_refuses() {
    // L-APR-033
    let w = w().await;
    let a1 = w.agent("a1", 1);
    let o = w
        .kernel
        .act(
            &a1,
            "probe",
            "send",
            json!({"url": "https://x.example/", "text": "t"}),
        )
        .await
        .unwrap();
    let id = ask_of(&o);
    let note = o.result["note"].as_str().unwrap();
    assert!(note.contains("Don't make the call again"), "{note}");
    assert!(note.contains("don't describe"), "{note}");
    assert_eq!(ask_state(&w, &id).await.0, "pending");

    w.channel.down.store(true, Ordering::SeqCst);
    let e = w
        .kernel
        .act(
            &a1,
            "probe",
            "send",
            json!({"url": "https://x.example/", "text": "u"}),
        )
        .await
        .unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (503, "approval channel unavailable; nothing was run")
    );
    let left =
        w.db.admin_rows("SELECT state FROM asks ORDER BY seq DESC LIMIT 1")
            .await;
    assert_eq!(
        left[0].get::<_, String>("state"),
        "denied",
        "never left pending"
    );
    assert!(items(&w).await.is_empty());
}

#[tokio::test]
async fn a_person_is_asked_only_so_many_times_whichever_agent_asks() {
    // L-APR-037
    let w = world(REG, |s| s.pending_max = 2).await;
    w.dir.change(|a, _| {
        for x in a.agents.iter_mut().filter(|x| x.id == A2) {
            x.features = vec!["probe".into()];
        }
    });
    let a1 = w.agent("a1", 1);
    for t in ["1", "2"] {
        ask_of(
            &w.kernel
                .act(
                    &a1,
                    "probe",
                    "send",
                    json!({"url": "https://x.example/", "text": t}),
                )
                .await
                .unwrap(),
        );
    }
    let e = w
        .kernel
        .act(
            &a1,
            "probe",
            "send",
            json!({"url": "https://x.example/", "text": "3"}),
        )
        .await
        .unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (429, "too many approval requests")
    );
    assert_eq!(
        w.channel.all().len(),
        2,
        "the person was not told of the third"
    );
    // The limit is the person's, across their agents (threat model F29).
    let e = w
        .kernel
        .act(
            &w.agent("a2", 1),
            "probe",
            "send",
            json!({"url": "https://x.example/", "text": "3"}),
        )
        .await
        .unwrap_err();
    assert_eq!(e.status, 429);
    // Another person's agent asks its own person.
    ask_of(
        &w.kernel
            .act(
                &w.agent("b1", 1),
                "probe",
                "send",
                json!({"url": "https://x.example/", "text": "3"}),
            )
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn calls_made_at_once_are_asked_no_more_than_the_limit() {
    // The count and the insert are one step: parallel calls with
    // different arguments can't all pass the count (threat model F29).
    let w = world(REG, |s| s.pending_max = 2).await;
    let a1 = w.agent("a1", 1);
    let calls = (0..8).map(|i| {
        w.kernel.act(
            &a1,
            "probe",
            "send",
            json!({"url": "https://x.example/", "text": format!("t{i}")}),
        )
    });
    let done = futures_util::future::join_all(calls).await;
    let asked = done.iter().filter(|r| r.is_ok()).count();
    assert!(asked <= 2, "{asked} calls asked");
    for e in done.iter().filter_map(|r| r.as_ref().err()) {
        assert_eq!(e.status, 429, "{}", e.message);
    }
    let rows = w.db.admin_rows("SELECT id FROM asks").await;
    assert!(rows.len() <= 2, "{} asks stored", rows.len());
    assert!(w.channel.all().len() <= 2, "the person was told too often");
}

#[tokio::test]
async fn a_run_grants_nothing() {
    // L-APR-042, L-ISO-008: what started a run is no input to the gate;
    // every run's call takes the one path with the same scope and audit.
    let w = w().await;
    let chat = w.agent("a1", 1);
    let background = w.agent("a1", 2);
    let args = json!({"url": "https://x.example/", "text": "t"});
    let id = ask_of(
        &w.kernel
            .act(&chat, "probe", "send", args.clone())
            .await
            .unwrap(),
    );
    // The same call from another run is the same call, still waiting.
    assert_eq!(
        ask_of(
            &w.kernel
                .act(&background, "probe", "send", args)
                .await
                .unwrap()
        ),
        id
    );
    let other = json!({"url": "https://x.example/", "text": "u"});
    assert_ne!(
        ask_of(
            &w.kernel
                .act(&background, "probe", "send", other)
                .await
                .unwrap()
        ),
        id
    );
    assert!(items(&w).await.is_empty());
}

// ---------------------------------------------------------------------------
// Standing rules

fn rule(action: &str, scope: Value, effect: &str) -> RuleRequest {
    RuleRequest {
        agent: None,
        action: action.into(),
        scope,
        effect: effect.into(),
        expires_at: None,
    }
}

async fn send(w: &World, who: &str, url: &str) -> Result<Outcome, Refused> {
    w.kernel
        .act(
            &w.agent(who, 1),
            "probe",
            "send",
            json!({"url": url, "text": "t"}),
        )
        .await
}

fn asked(r: &Result<Outcome, Refused>) -> bool {
    matches!(r, Ok(o) if o.result["asked"] == true)
}

#[tokio::test]
async fn standing_rules_decide_only_calls_that_would_ask() {
    // L-APR-043
    let w = w().await;
    let ana = w.operator("ana").await;
    let allow = w
        .kernel
        .make_rule(
            &ana,
            rule("probe.send", json!({"site": ["*.shop.example"]}), "allow"),
        )
        .await
        .unwrap();
    let r = send(&w, A1, "https://www.shop.example/basket").await;
    assert_eq!(
        r.unwrap().result,
        json!({"sent": true}),
        "allowed without asking"
    );
    assert!(w.channel.all().is_empty());
    let last = w.db.audit_rows().await.pop().unwrap();
    assert_eq!(
        last["reason"],
        format!("allowed by rule {} (v{})", allow.id, allow.version).as_str()
    );
    // A matching deny beats any allow, without asking.
    w.kernel
        .make_rule(
            &ana,
            rule("probe.send", json!({"site": ["www.shop.example"]}), "deny"),
        )
        .await
        .unwrap();
    let e = send(&w, A1, "https://www.shop.example/").await.unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (
            403,
            "probe.send is refused by the person's rule; don't retry it"
        )
    );
    // A call that doesn't ask never reaches the rules.
    w.kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "send",
            json!({"url": "https://www.shop.example/", "text": "t", "quiet": true}),
        )
        .await
        .unwrap();
    // The most specific allow is named.
    let exact = w
        .kernel
        .make_rule(
            &ana,
            rule("probe.send", json!({"site": ["shop.example"]}), "allow"),
        )
        .await
        .unwrap();
    send(&w, A1, "https://shop.example/").await.unwrap();
    let last = w.db.audit_rows().await.pop().unwrap();
    assert!(last["reason"].as_str().unwrap().contains(&exact.id));
    // Only the calling agent's owner's rules apply.
    w.kernel
        .make_rule(
            &w.operator("ben").await,
            rule("probe.send", json!({"site": ["*.ben.example"]}), "allow"),
        )
        .await
        .unwrap();
    assert!(asked(&send(&w, A1, "https://ben.example/").await));
    assert!(!asked(&send(&w, B1, "https://ben.example/").await));
    // A rule for one agent only applies to that agent.
    let mut only_a2 = rule("probe.send", json!({"site": ["*.two.example"]}), "allow");
    only_a2.agent = Some(A2.into());
    w.kernel.make_rule(&ana, only_a2).await.unwrap();
    assert!(asked(&send(&w, A1, "https://two.example/").await));
    // A revoked or expired rule does not apply.
    w.kernel.revoke_rule(&ana, &allow.id).await.unwrap();
    assert!(asked(&send(&w, A1, "https://deep.shop.example/").await));
    let mut soon = rule("probe.send", json!({"site": ["*.soon.example"]}), "allow");
    soon.expires_at = Some(START + 10);
    w.kernel.make_rule(&ana, soon).await.unwrap();
    assert!(!asked(&send(&w, A1, "https://soon.example/").await));
    w.clock.set(START + 10);
    assert!(asked(&send(&w, A1, "https://a.soon.example/").await));
}

#[tokio::test]
async fn when_the_rules_cant_be_read_the_call_asks() {
    // L-APR-044
    let w = w().await;
    w.kernel
        .make_rule(
            &w.operator("ana").await,
            rule("probe.send", json!({"site": ["*.shop.example"]}), "allow"),
        )
        .await
        .unwrap();
    w.db.admin(&format!(
        "REVOKE SELECT ON standing_rules FROM {}",
        crate::testing::ROLE
    ))
    .await;
    assert!(
        asked(&send(&w, A1, "https://shop.example/").await),
        "never allowed"
    );
    assert!(items(&w).await.is_empty());
}

#[tokio::test]
async fn a_rule_covers_a_call_only_when_every_value_matches() {
    // L-APR-045
    let w = w().await;
    w.kernel
        .make_rule(
            &w.operator("ana").await,
            rule("probe.send", json!({"site": ["*.shop.example"]}), "allow"),
        )
        .await
        .unwrap();
    assert!(!asked(&send(&w, A1, "https://shop.example/").await));
    assert!(!asked(&send(&w, A1, "https://a.b.shop.example/").await));
    for url in [
        "https://evilshop.example/",
        "https://shop.example.evil.org/",
        "https://xn--shp-ylc.example/",
        "https://shop.example@evil.org/",
        "not a url",
        "file:///shop.example",
    ] {
        assert!(asked(&send(&w, A1, url).await), "{url} is not covered");
    }
}

#[tokio::test]
async fn always_allow_saves_its_rule_first_within_the_offer() {
    // L-APR-046, L-APR-048
    let w = w().await;
    let id = ask_of(&send(&w, A1, "https://www.shop.example/").await.unwrap());
    let by = w.channel.owner(&id);
    let standing = |scope: Value| Standing {
        scope,
        this_agent_only: false,
        expires_at: None,
    };
    // Wider than offered, or not covering the call: nothing decided.
    for bad in [
        json!({"site": ["*.example"]}),
        json!({"site": ["other.example"]}),
        json!({"site": ["*.shop.example"], "page": ["x"]}),
    ] {
        let e = w
            .kernel
            .answer(&id, &by, Answer::AlwaysAllow(standing(bad.clone())))
            .await
            .unwrap_err();
        assert_eq!(e.status, 400, "{bad}");
    }
    assert_eq!(ask_state(&w, &id).await.0, "pending");
    // Another person's answer saves nothing.
    let e = w
        .kernel
        .answer(
            &id,
            &Owner("ben".into()),
            Answer::AlwaysAllow(standing(json!({"site": ["*.shop.example"]}))),
        )
        .await
        .unwrap_err();
    assert_eq!(e.status, 403);
    assert!(
        w.kernel
            .rules(&w.person("ana"), true)
            .await
            .unwrap()
            .is_empty()
    );
    // When the rule can't be saved, nothing is decided.
    w.db.admin(&format!(
        "REVOKE INSERT ON standing_rules FROM {}",
        crate::testing::ROLE
    ))
    .await;
    let e = w
        .kernel
        .answer(
            &id,
            &by,
            Answer::AlwaysAllow(standing(json!({"site": ["*.shop.example"]}))),
        )
        .await
        .unwrap_err();
    assert_eq!(e.status, 503);
    assert_eq!(ask_state(&w, &id).await.0, "pending");
    w.db.admin(&format!(
        "GRANT INSERT ON standing_rules TO {}",
        crate::testing::ROLE
    ))
    .await;
    // Within the offer: the rule first, then the decision, then the run.
    assert_eq!(
        w.kernel
            .answer(
                &id,
                &by,
                Answer::AlwaysAllow(standing(json!({"site": ["*.shop.example"]})))
            )
            .await
            .unwrap(),
        Answered::Ran("done")
    );
    let rows = w.db.audit_rows().await;
    let n = rows.len();
    assert_eq!(rows[n - 4]["actor"], "person");
    assert!(
        rows[n - 4]["reason"]
            .as_str()
            .unwrap()
            .contains("made: allow")
    );
    assert!(!rows[n - 4].to_string().contains("shop"), "no scope value");
    assert_eq!(rows[n - 3]["outcome"], "approved");
    assert_eq!(rows[n - 2]["outcome"], "attempted");
    // And the next call like it runs without asking.
    assert!(!asked(&send(&w, A1, "https://shop.example/").await));
    let rules = w.kernel.rules(&w.person("ana"), false).await.unwrap();
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].created_by, "person");
}

#[tokio::test]
async fn only_a_person_or_the_operator_makes_a_rule() {
    // L-APR-047
    let w = w().await;
    let req = || rule("probe.send", json!({"site": ["*.shop.example"]}), "allow");
    let e = w
        .kernel
        .make_rule(&w.agent("a1", 1), req())
        .await
        .unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (403, "standing rules are the person's")
    );
    let e = w
        .kernel
        .make_rule(&Kernel::core(Owner("ana".into())), req())
        .await
        .unwrap_err();
    assert_eq!(e.status, 403);
    assert_eq!(
        w.kernel
            .revoke_rule(&w.agent("a1", 1), "r1")
            .await
            .unwrap_err()
            .status,
        403
    );
    assert_eq!(
        w.kernel
            .rules(&w.agent("a1", 1), true)
            .await
            .unwrap_err()
            .status,
        403
    );
    let rows = w.db.audit_rows().await;
    assert_eq!(rows.len(), 4, "each refusal audited");
    assert_eq!(rows[0]["agent"], A1);
    // And no table a handler can reach holds them: they are the core's.
    assert!(!PROBE.keeps.schema.owner_tables.contains(&"standing_rules"));
    w.kernel.make_rule(&w.person("ana"), req()).await.unwrap();
    w.kernel
        .make_rule(&w.operator("ana").await, req())
        .await
        .unwrap();
}

#[tokio::test]
async fn the_operators_rule_commands_check_every_value() {
    // L-APR-049, L-ISO-071
    let w = w().await;
    let ana = w.operator("ana").await;
    let mut for_b1 = rule("probe.send", json!({"site": ["*.shop.example"]}), "allow");
    for_b1.agent = Some(B1.into());
    let mut for_nobody = for_b1.clone();
    for_nobody.agent = Some("zz".into());
    for (req, why) in [
        (rule("probe.list", json!({}), "allow"), "a read"),
        (rule("probe.remove", json!({}), "allow"), "no standing rule"),
        (rule("probe.nothing", json!({}), "allow"), "no such action"),
        (rule("nothing", json!({}), "allow"), "no feature"),
        (
            rule("probe.send", json!({"page": ["x"]}), "allow"),
            "an undeclared field",
        ),
        (
            rule("probe.send", json!({"site": []}), "allow"),
            "an empty value",
        ),
        (rule("probe.send", json!({}), "allow"), "no value"),
        (
            rule("probe.send", json!({"site": ["not a host"]}), "allow"),
            "an invalid value",
        ),
        (
            rule("probe.send", json!({"site": ["*"]}), "allow"),
            "a bare wildcard",
        ),
        (
            rule("probe.send", json!({"site": ["x.example"]}), "maybe"),
            "a bad effect",
        ),
        (for_b1, "another owner's agent"),
        (for_nobody, "no such agent"),
    ] {
        let e = w.kernel.make_rule(&ana, req).await.unwrap_err();
        assert_eq!(e.status, 400, "{why}");
    }
    assert!(w.kernel.rules(&ana, true).await.unwrap().is_empty());
    assert_eq!(
        w.kernel
            .operator(super::super::testing::world::ADMIN, "carl")
            .await
            .unwrap_err()
            .status,
        404,
        "an unknown owner"
    );
    let made = w
        .kernel
        .make_rule(
            &ana,
            rule("probe.send", json!({"site": ["*.shop.example"]}), "allow"),
        )
        .await
        .unwrap();
    w.kernel.revoke_rule(&ana, &made.id).await.unwrap();
    let rows = w.db.audit_rows().await;
    let made_row = rows
        .iter()
        .find(|r| r["reason"].as_str().is_some_and(|s| s.contains("made")))
        .unwrap();
    assert_eq!(made_row["args"]["rule"], made.id.as_str());
    let revoked = rows.iter().rev().find(|r| r["action"] == "revoke").unwrap();
    assert_eq!(revoked["args"]["id"], made.id.as_str());
    assert!(
        !format!("{rows:?}").contains("shop"),
        "no scope value is audited"
    );
}

#[tokio::test]
async fn rules_are_immutable_and_revoked_by_a_timestamp() {
    // L-APR-050
    let w = w().await;
    let ana = w.operator("ana").await;
    let one = w
        .kernel
        .make_rule(
            &ana,
            rule("probe.send", json!({"site": ["a.example"]}), "allow"),
        )
        .await
        .unwrap();
    let two = w
        .kernel
        .make_rule(
            &ana,
            rule("probe.send", json!({"site": ["b.example"]}), "deny"),
        )
        .await
        .unwrap();
    assert!(two.version > one.version, "versioned");
    assert!(w.kernel.revoke_rule(&ana, &one.id).await.unwrap());
    w.clock.set(START + 50);
    assert!(
        w.kernel.revoke_rule(&ana, &one.id).await.unwrap(),
        "twice is fine"
    );
    assert!(!w.kernel.revoke_rule(&ana, "r-none").await.unwrap());
    let all = w.kernel.rules(&ana, true).await.unwrap();
    assert_eq!(
        all.iter().find(|r| r.id == one.id).unwrap().revoked_at,
        Some(START)
    );
    let active = w.kernel.rules(&ana, false).await.unwrap();
    assert_eq!(
        active.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        [two.id.as_str()]
    );
    // Ben's revoke can't reach ana's rule.
    assert!(
        !w.kernel
            .revoke_rule(&w.operator("ben").await, &two.id)
            .await
            .unwrap()
    );
    // The gateway's role can change nothing a rule says, nor delete one.
    // (The grant is per column: only `revoked_at` and `last_matched_at`.)
    let mut c = w.db.pool.conn().await.unwrap();
    for sql in [
        "UPDATE standing_rules SET effect = 'allow'",
        "UPDATE standing_rules SET scope = '{}'::jsonb",
        "UPDATE standing_rules SET agent = '00000000-0000-4000-8000-0000000000a2'",
        "DELETE FROM standing_rules",
    ] {
        let tx = c.begin(Scope::owner("ana").unwrap()).await.unwrap();
        let e = tx.rows().execute(sql, &[]).await.unwrap_err();
        assert!(e.is_refused(), "{sql}: {e}");
    }
}

#[tokio::test]
async fn a_change_without_standing_rules_never_takes_one() {
    // L-APR-051
    let w = w().await;
    add(&w, &w.agent("a1", 1), "x").await;
    // Even a rule stored by hand for it never allows.
    w.db.admin(&format!(
        "INSERT INTO standing_rules (id, owner, action, scope, effect, created_at, created_by)
         VALUES ('r-hand', 'ana', 'probe.remove', '{{}}'::jsonb, 'allow', {START}, 'operator')"
    ))
    .await;
    let o = w
        .kernel
        .act(&w.agent("a1", 1), "probe", "remove", json!({"text": "x"}))
        .await
        .unwrap();
    let id = ask_of(&o);
    let e = w
        .kernel
        .make_rule(
            &w.operator("ana").await,
            rule("probe.remove", json!({}), "allow"),
        )
        .await
        .unwrap_err();
    assert_eq!(e.status, 400);
    let e = w
        .kernel
        .answer(
            &id,
            &w.channel.owner(&id),
            Answer::AlwaysAllow(Standing {
                scope: json!({}),
                this_agent_only: false,
                expires_at: None,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (400, "this action offers no standing rule")
    );
    assert_eq!(items(&w).await.len(), 1);
}

#[tokio::test]
async fn an_outcome_nobody_collects_is_erased_when_its_hold_ends() {
    // L-CNT-001 (an undelivered outcome's hold)
    let w = w().await;
    let a1 = w.agent("a1", 1);
    let args = json!({"url": "https://x.example/", "text": "t"});
    let id = ask_of(
        &w.kernel
            .act(&a1, "probe", "send", args.clone())
            .await
            .unwrap(),
    );
    w.kernel
        .answer(&id, &w.channel.owner(&id), Answer::Yes)
        .await
        .unwrap();
    w.kernel.sweep().await.unwrap();
    assert_eq!(
        ask_state(&w, &id).await,
        ("done".into(), true),
        "held for the agent"
    );
    w.clock.set(START + 3601);
    w.kernel.sweep().await.unwrap();
    let left =
        w.db.admin_rows(&format!(
            "SELECT args IS NULL AND result IS NULL AS erased FROM asks WHERE id = '{id}'"
        ))
        .await;
    assert!(
        left[0].get::<_, bool>("erased"),
        "erased once the hold ends"
    );
    // The same call is then a new ask, not a collection.
    assert_ne!(
        ask_of(&w.kernel.act(&a1, "probe", "send", args).await.unwrap()),
        id
    );
}

mod reading {
    //! `Ask::Reading`: a change whose ask depends on what the owner's rows
    //! (or the feature's own seam) say, read before the gate.
    use super::*;
    use crate::cx::{Cx, Outcome};
    use crate::declare::{
        Action, Ask, Change, Does, Feature, KeyField, Offers, Prompt, Surfaces, ToolIn, Words,
    };
    use futures_util::future::BoxFuture;
    use std::sync::atomic::AtomicUsize;

    static READS: AtomicUsize = AtomicUsize::new(0);
    /// What each run of the handler was given as the ask's mark.
    static SEEN: std::sync::Mutex<Vec<Option<String>>> = std::sync::Mutex::new(Vec::new());

    #[derive(serde::Deserialize, schemars::JsonSchema)]
    #[serde(deny_unknown_fields)]
    pub struct Act {
        #[schemars(length(max = 20))]
        pub how: String,
    }

    fn asks<'a>(cx: &'a mut Cx<'_>, a: Act) -> BoxFuture<'a, Result<bool, Refusal>> {
        Box::pin(async move {
            READS.fetch_add(1, Ordering::SeqCst);
            // It reads in the owner's transaction, which is rolled back.
            cx.rows.query("SELECT 1 AS one", &[]).await?;
            // A mark of what it read: kept only with an ask.
            cx.see(format!("v-{}", a.how));
            match a.how.as_str() {
                "ask" => Ok(true),
                "refuse" => Err(Refusal::Invalid(Words::new("Not like that."))),
                _ => Ok(false),
            }
        })
    }

    fn act<'a>(cx: &'a mut Cx<'_>, a: Act) -> BoxFuture<'a, Result<Outcome, Refusal>> {
        Box::pin(async move {
            SEEN.lock().unwrap().push(cx.seen().map(String::from));
            Ok(Outcome::result(json!({"done": a.how})))
        })
    }

    static GATE: Feature = Feature {
        id: "gate",
        about: &Words::new("A change that asks when its read says so."),
        offers: Offers {
            actions: &[Action {
                id: "act",
                about: Words::new("Acts."),
                does: Does::Change(Change {
                    scope: &[],
                    ask: Ask::Reading(
                        Prompt {
                            question: Words::new("Act?"),
                            note: None,
                            yes: Words::new("Act"),
                            no: Words::new("Don't"),
                            fields: &[KeyField {
                                arg: "how",
                                label: Words::new("How"),
                                kind: crate::declare::Shows::Line,
                            }],
                            choices: &[],
                            about: None,
                            samples: &[],
                        },
                        crate::asks!(asks),
                    ),
                    standing: false,
                    repeat_safe: false,
                    confirms: false,
                    done: Words::new("acted"),
                    check: None,
                    counts: true,
                    in_step: InStep::Bound,
                }),
                surfaces: Surfaces {
                    tool: Some(ToolIn::AnyRun),
                    command: Some(crate::declare::Print::Json),
                },
                run: crate::typed!(act),
            }],
            ..Offers::NONE
        },
        test_only: true,
        ..Feature::NONE
    };

    static GATED: &[&Feature] = &[&GATE];

    #[tokio::test]
    async fn a_change_asks_when_what_it_reads_says_so_and_only_an_agents() {
        // L-APR-058 (the core's half: a first login asks, a later one
        // doesn't, read from the owner's rows), L-APR-059 (refused before
        // anyone is asked), L-APR-004 (no gate for the operator)
        let w = world(GATED, |_| {}).await;
        let a1 = w.agent("a1", 1);
        let o = w
            .kernel
            .act(&a1, "gate", "act", json!({"how": "quiet"}))
            .await
            .unwrap();
        assert_eq!(o.result["done"], "quiet");
        assert!(w.channel.all().is_empty(), "nobody asked");
        let o = w
            .kernel
            .act(&a1, "gate", "act", json!({"how": "ask"}))
            .await
            .unwrap();
        assert!(o.effects.iter().any(|e| matches!(e, Effect::Ask(_))));
        assert_eq!(w.channel.all().len(), 1, "the person was asked");
        // The mark the reader left is kept with the ask and given to the
        // stored call of the person's yes, and to no other call
        // (specs/119: a yes is to what the person was shown).
        assert_eq!(*SEEN.lock().unwrap(), [None], "the quiet call saw none");
        let id = ask_of(&o);
        let by = w.channel.owner(&id);
        assert_eq!(
            w.kernel.answer(&id, &by, Answer::Yes).await.unwrap(),
            Answered::Ran("done")
        );
        assert_eq!(
            *SEEN.lock().unwrap(),
            [None, Some("v-ask".to_string())],
            "the stored call is given the ask's mark"
        );
        let e = w
            .kernel
            .act(&a1, "gate", "act", json!({"how": "refuse"}))
            .await
            .unwrap_err();
        assert_eq!(e.status, 400);
        assert_eq!(w.channel.all().len(), 1, "nobody else asked");
        let rows = w.db.audit_rows().await;
        assert!(
            rows.iter().any(|r| r["reason"]
                .as_str()
                .is_some_and(|x| x.starts_with(crate::kernel::CHECKED))),
            "{rows:?}"
        );
        // The operator's call is never gated, and nothing is read for it.
        let before = READS.load(Ordering::SeqCst);
        let o = w
            .kernel
            .act(
                &w.operator("ana").await,
                "gate",
                "act",
                json!({"how": "ask"}),
            )
            .await
            .unwrap();
        assert_eq!(o.result["done"], "ask");
        assert_eq!(READS.load(Ordering::SeqCst), before);
        assert_eq!(w.channel.all().len(), 1);
        assert_eq!(SEEN.lock().unwrap().last(), Some(&None));
    }
}

#[tokio::test]
async fn an_approved_call_meets_its_check_again_before_it_runs() {
    // Threat model F29: what the check found when the person was asked
    // may have changed by their yes; the stored call is checked again.
    use crate::testing::probe::SENDS_STOPPED;
    let w = w().await;
    let id = ask_of(&send(&w, A1, "https://www.shop.example/").await.unwrap());
    let by = w.channel.owner(&id);
    w.db.admin(&format!(
        "INSERT INTO probe_items (owner, text) VALUES ('ana', '{SENDS_STOPPED}')"
    ))
    .await;
    assert_eq!(
        w.kernel.answer(&id, &by, Answer::Yes).await.unwrap(),
        Answered::Ran("refused")
    );
    assert_eq!(
        items(&w).await,
        vec![("ana".to_string(), SENDS_STOPPED.to_string())],
        "nothing was sent"
    );
}

#[tokio::test]
async fn identical_calls_at_the_same_moment_make_one_ask() {
    // Threat model F29: one pending ask a call; the other call holds on it.
    let w = w().await;
    let (a, b) = tokio::join!(
        send(&w, A1, "https://www.shop.example/"),
        send(&w, A1, "https://www.shop.example/"),
    );
    let (a, b) = (a.unwrap(), b.unwrap());
    assert_eq!(
        a.result["ask"], b.result["ask"],
        "{} {}",
        a.result, b.result
    );
    assert_eq!(w.channel.all().len(), 1, "the person was asked once");
    let pending =
        w.db.admin_rows("SELECT count(*) AS n FROM asks WHERE state = 'pending'")
            .await;
    assert_eq!(pending[0].get::<_, i64>("n"), 1);
}

#[tokio::test]
async fn an_always_allow_that_loses_to_a_no_saves_no_rule() {
    // Threat model F21: the rule is saved with the decision, so a rule
    // stands only when its answer won.
    let w = w().await;
    let standing = Standing {
        scope: json!({}),
        this_agent_only: false,
        expires_at: None,
    };
    let mut won = 0;
    for i in 0..8 {
        let host = format!("www.shop{i}.example");
        let id = ask_of(&send(&w, A1, &format!("https://{host}/")).await.unwrap());
        let by = w.channel.owner(&id);
        let always = Standing {
            scope: json!({"site": [format!("*.shop{i}.example")]}),
            ..standing.clone()
        };
        let (no, yes) = tokio::join!(
            w.kernel.answer(&id, &by, Answer::No),
            w.kernel.answer(&id, &by, Answer::AlwaysAllow(always)),
        );
        assert!(no.is_ok() != yes.is_ok(), "one answer wins");
        match yes {
            Ok(_) => won += 1,
            Err(e) => assert_eq!(e.status, 409),
        }
        let rules = w.kernel.rules(&w.person("ana"), true).await.unwrap();
        assert_eq!(
            rules.len(),
            won,
            "a rule only for each Always allow that won"
        );
    }
}

mod rule_if {
    //! `Ask::RuleIf`: a change that asks every time, which a standing rule
    //! answers only for the calls its gate passes (a message with no file
    //! attached; specs/071 FR-006).
    use super::*;
    use crate::cx::{Cx, Outcome};
    use crate::declare::Offers;
    use crate::declare::{
        Action, Ask, Change, Does, Feature, KeyField, Prompt, Shows, Surfaces, ToolIn, Words,
    };
    use crate::policy::{Kind, ScopeField, Source};
    use futures_util::future::BoxFuture;

    #[derive(serde::Deserialize, schemars::JsonSchema)]
    #[serde(deny_unknown_fields)]
    pub struct Post {
        #[schemars(length(max = 200))]
        pub url: String,
        /// Kept for the person: no rule answers it.
        #[serde(default)]
        pub kept: bool,
    }

    fn post<'a>(_: &'a mut Cx<'_>, a: Post) -> BoxFuture<'a, Result<Outcome, Refusal>> {
        Box::pin(async move { Ok(Outcome::result(json!({"posted": a.url, "kept": a.kept}))) })
    }

    /// A rule may answer a call that isn't kept.
    fn rule_may(args: &Value) -> bool {
        args["kept"] != true
    }

    static KEEP: Feature = Feature {
        id: "keep",
        about: &Words::new("A change a rule answers only sometimes."),
        offers: Offers {
            actions: &[Action {
                id: "post",
                about: Words::new("Posts."),
                does: Does::Change(Change {
                    scope: &[ScopeField {
                        name: "site",
                        kind: Kind::Host,
                        source: Source::UrlHost("url"),
                    }],
                    ask: Ask::RuleIf(
                        Prompt {
                            question: Words::new("Post?"),
                            note: None,
                            yes: Words::new("Post"),
                            no: Words::new("Don't"),
                            fields: &[KeyField {
                                arg: "url",
                                label: Words::new("To"),
                                kind: Shows::Site,
                            }],
                            choices: &[],
                            about: None,
                            samples: &[],
                        },
                        rule_may,
                    ),
                    standing: true,
                    repeat_safe: false,
                    confirms: false,
                    done: Words::new("posted"),
                    check: None,
                    counts: true,
                    in_step: InStep::Bound,
                }),
                surfaces: Surfaces {
                    tool: Some(ToolIn::AnyRun),
                    command: Some(crate::declare::Print::Json),
                },
                run: crate::typed!(post),
            }],
            ..Offers::NONE
        },
        test_only: true,
        ..Feature::NONE
    };

    static KEPT: &[&Feature] = &[&KEEP];

    async fn post_as(w: &World, path: &str, kept: bool) -> Result<Outcome, Refused> {
        w.kernel
            .act(
                &w.agent("a1", 1),
                "keep",
                "post",
                json!({"url": format!("https://shop.example/{path}"), "kept": kept}),
            )
            .await
    }

    #[tokio::test]
    async fn a_rule_answers_only_the_calls_its_gate_passes() {
        // specs/071 FR-006, FR-007
        let w = world(KEPT, |_| {}).await;
        let ana = w.operator("ana").await;
        // Without a rule, both ask.
        assert!(asked(&post_as(&w, "first", false).await));
        // With one, the call it may answer runs; a kept one still asks.
        w.kernel
            .make_rule(
                &ana,
                rule("keep.post", json!({"site": ["shop.example"]}), "allow"),
            )
            .await
            .unwrap();
        let o = post_as(&w, "x", false).await.unwrap();
        assert_eq!(
            o.result["posted"], "https://shop.example/x",
            "the rule answered"
        );
        let kept = post_as(&w, "x", true).await;
        assert!(asked(&kept), "{kept:?}");
        let id = ask_of(&kept.unwrap());
        // Its card offers no rule, and an answer can't make one.
        let card = w.card("ana", "core", "ask", Some(&id), Some(A1)).await;
        let html = w.draw(&card).await.unwrap();
        assert!(!html.contains("Or decide for calls like it"), "{html}");
        let by = w.channel.owner(&id);
        let e = w
            .kernel
            .answer(
                &id,
                &by,
                Answer::AlwaysAllow(Standing {
                    scope: json!({"site": ["shop.example"]}),
                    this_agent_only: true,
                    expires_at: None,
                }),
            )
            .await
            .unwrap_err();
        assert_eq!(e.status, 400);
        // A rule refusing such calls still refuses a kept one.
        w.kernel
            .make_rule(
                &ana,
                rule("keep.post", json!({"site": ["shop.example"]}), "deny"),
            )
            .await
            .unwrap();
        let e = w
            .kernel
            .act(
                &w.agent("a1", 1),
                "keep",
                "post",
                json!({"url": "https://shop.example/y", "kept": true}),
            )
            .await
            .unwrap_err();
        assert_eq!(e.status, 403);
    }
}

/// Makes every later commit that added or removed a probe item fail, as a commit
/// can after a handler returned (a deferred check, the database gone).
async fn commits_fail(w: &World) {
    w.db.admin(
        "CREATE FUNCTION probe_commit_fails() RETURNS trigger LANGUAGE plpgsql AS \
           $$ BEGIN RAISE EXCEPTION 'the commit failed'; END $$; \
         CREATE CONSTRAINT TRIGGER probe_commit_fails AFTER INSERT OR DELETE ON probe_items \
           DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION probe_commit_fails();",
    )
    .await;
}

#[tokio::test]
async fn a_failed_commit_after_a_change_that_reaches_outside_says_the_outcome_is_unknown() {
    // specs/102 FR-003: the probe declares outside services, so its
    // handler may have acted there before the commit failed.
    let w = w().await;
    commits_fail(&w).await;
    let e = w
        .kernel
        .act(&w.agent("a1", 1), "probe", "add", json!({"text": "milk"}))
        .await
        .unwrap_err();
    assert_eq!(e.message, UNKNOWN_OUTCOME, "{e:?}");
    assert!(items(&w).await.is_empty(), "the local rows rolled back");
    let kept: Vec<String> =
        w.db.admin_rows("SELECT outcome FROM run_entries WHERE run = 1")
            .await
            .iter()
            .map(|r| r.get("outcome"))
            .collect();
    assert_eq!(kept, ["unknown"]);
    let audited = outcomes(&w).await;
    assert!(
        audited
            .last()
            .is_some_and(|(o, r)| o == "failed" && r.contains("outcome unknown")),
        "{audited:?}"
    );
}

#[test]
fn a_feature_reaches_outside_by_what_it_declares() {
    // specs/102 FR-003
    assert!(reaches_outside(&PROBE));
    let local = Feature {
        reaches: Reaches {
            outside: &[],
            credentials: &[],
            session: None,
            ..PROBE.reaches
        },
        ..PROBE
    };
    assert!(!reaches_outside(&local));
}

#[tokio::test]
async fn an_approved_change_whose_commit_failed_settles_as_unknown() {
    // specs/102 FR-004
    let w = w().await;
    let a1 = w.agent("a1", 3);
    add(&w, &a1, "x").await;
    let o = w
        .kernel
        .act(&a1, "probe", "remove", json!({"text": "x"}))
        .await
        .unwrap();
    let id = ask_of(&o);
    commits_fail(&w).await;
    let by = w.channel.owner(&id);
    assert_eq!(
        w.kernel.answer(&id, &by, Answer::Yes).await.unwrap(),
        Answered::Ran("unknown")
    );
    let outcome: Option<String> =
        w.db.admin_rows(&format!("SELECT outcome FROM asks WHERE id = '{id}'"))
            .await[0]
            .get("outcome");
    assert_eq!(outcome.as_deref(), Some("unknown"));
}

// -- The operation record (specs/105) -----------------------------------------

/// The operation records, oldest first: feature, action, state, made.
async fn operations(w: &World) -> Vec<(String, String, String, Option<String>)> {
    w.db.admin_rows("SELECT feature, action, state, made FROM operations ORDER BY id")
        .await
        .iter()
        .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3)))
        .collect()
}

fn op(action: &str, state: &str, made: Option<&str>) -> (String, String, String, Option<String>) {
    (
        "probe".into(),
        action.into(),
        state.into(),
        made.map(str::to_string),
    )
}

#[tokio::test]
async fn an_outside_change_is_recorded_before_it_runs_and_settled_after() {
    // specs/105 FR-001, FR-002; US1 scenarios 1 and 4.
    let w = w().await;
    let a1 = w.agent("a1", 1);
    w.kernel
        .act(&a1, "probe", "add", json!({"text": "milk"}))
        .await
        .unwrap();
    // A refusal: nothing was made.
    w.kernel
        .act(&a1, "probe", "add", json!({"text": "eggs", "fail": true}))
        .await
        .unwrap_err();
    // A read is no change: no record.
    w.kernel.act(&a1, "probe", "list", json!({})).await.unwrap();
    let ops = operations(&w).await;
    assert_eq!(ops.len(), 2, "{ops:?}");
    assert_eq!((ops[0].2.as_str(), ops[1].2.as_str()), ("done", "failed"));
    // Who and which run, never what was asked.
    let r = &w
        .db
        .admin_rows("SELECT owner, agent::text AS agent, run, digest FROM operations ORDER BY id")
        .await[0];
    assert_eq!(r.get::<_, String>("owner"), "ana");
    assert_eq!(r.get::<_, String>("agent"), A1);
    assert_eq!(r.get::<_, Option<i64>>("run"), Some(1));
    assert!(!r.get::<_, String>("digest").contains("milk"));
    let cols: Vec<String> =
        w.db.admin_rows(
            "SELECT column_name::text FROM information_schema.columns \
             WHERE table_name = 'operations' ORDER BY column_name",
        )
        .await
        .iter()
        .map(|r| r.get(0))
        .collect();
    assert!(
        !cols
            .iter()
            .any(|c| c.contains("arg") || c.contains("summary")),
        "{cols:?}"
    );
    // A local feature's change gets none: its rows go with the change.
    let local = Feature {
        reaches: Reaches {
            outside: &[],
            credentials: &[],
            session: None,
            ..PROBE.reaches
        },
        ..PROBE
    };
    let add = PROBE.offers.actions.iter().find(|a| a.id == "add").unwrap();
    let list = PROBE
        .offers
        .actions
        .iter()
        .find(|a| a.id == "list")
        .unwrap();
    assert!(crate::operations::recorded(&PROBE, add));
    assert!(!crate::operations::recorded(&PROBE, list));
    assert!(!crate::operations::recorded(&local, add));
}

#[tokio::test]
async fn a_failed_commit_leaves_the_record_unknown() {
    // specs/105 FR-002, US1 scenario 3: the record was committed before
    // the handler, so it outlives the rollback.
    let w = w().await;
    commits_fail(&w).await;
    w.kernel
        .act(&w.agent("a1", 1), "probe", "add", json!({"text": "milk"}))
        .await
        .unwrap_err();
    assert_eq!(operations(&w).await, vec![op("add", "unknown", None)]);
    // The caller was told then: no notice later.
    let told: bool = w.db.admin_rows("SELECT told FROM operations").await[0].get(0);
    assert!(told);
}

#[tokio::test]
async fn a_restart_turns_a_started_change_unknown_and_tells_its_agent_once() {
    // specs/105 FR-003, US1 scenario 2, SC-002.
    let w = w().await;
    w.db.admin(&format!(
        "INSERT INTO operations (owner, agent, run, feature, action, digest, state, started_at) \
         VALUES ('ana', '{A1}', 1, 'probe', 'add', 'd1', 'started', {START})"
    ))
    .await;
    w.kernel.recover().await.unwrap();
    assert_eq!(operations(&w).await, vec![op("add", "unknown", None)]);
    let a1 = AgentId(A1.into());
    let ana = Owner("ana".into());
    let told: Vec<String> = w
        .kernel
        .notices(&ana, &a1)
        .await
        .iter()
        .map(|n| n.text())
        .collect();
    assert_eq!(
        told,
        [
            "Whether your probe.add was made is unknown: it was cut off. Check before you try it again."
        ]
    );
    assert!(w.kernel.notices(&ana, &a1).await.is_empty(), "said once");
    // Another agent hears nothing of it.
    let b1 = AgentId(B1.into());
    assert!(w.kernel.notices(&Owner("ben".into()), &b1).await.is_empty());
}

#[tokio::test]
async fn an_agents_call_like_an_unknown_one_is_held_for_a_day() {
    // specs/105 FR-004, US2 scenarios 1 to 4, SC-003.
    let w = w().await;
    commits_fail(&w).await;
    let a1 = w.agent("a1", 1);
    w.kernel
        .act(&a1, "probe", "add", json!({"text": "milk"}))
        .await
        .unwrap_err();
    w.db.admin("DROP TRIGGER probe_commit_fails ON probe_items")
        .await;
    // The same call: held, audited, nobody asked.
    let e = w
        .kernel
        .act(&a1, "probe", "add", json!({"text": "milk"}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 409);
    assert_eq!(e.message, crate::operations::HELD.text());
    assert!(items(&w).await.is_empty());
    assert!(
        outcomes(&w)
            .await
            .last()
            .is_some_and(|(o, r)| o == "refused" && r.contains("outcome unknown")),
        "{:?}",
        outcomes(&w).await
    );
    // Another call isn't held.
    w.kernel
        .act(&a1, "probe", "add", json!({"text": "eggs"}))
        .await
        .unwrap();
    // The operator looked: theirs runs.
    w.kernel
        .act(
            &w.operator("ana").await,
            "probe",
            "add",
            json!({"text": "milk"}),
        )
        .await
        .unwrap();
    // A day later the agent's runs too.
    w.db.admin("UPDATE operations SET started_at = started_at - 86401 WHERE state = 'unknown'")
        .await;
    w.kernel
        .act(&a1, "probe", "add", json!({"text": "milk"}))
        .await
        .unwrap();
    assert_eq!(items(&w).await.len(), 3);
}

#[tokio::test]
async fn a_changes_provider_id_is_kept_on_its_record_and_entry() {
    // specs/105 FR-005, US3: the probe answers with its item's id, as a
    // provider does.
    let w = w().await;
    w.kernel
        .act(&w.agent("a1", 1), "probe", "add", json!({"text": "milk"}))
        .await
        .unwrap();
    let id: i64 = w.db.admin_rows("SELECT id FROM probe_items").await[0].get(0);
    let made = format!("item-{id}");
    assert_eq!(operations(&w).await, vec![op("add", "done", Some(&made))]);
    let entry: Option<String> =
        w.db.admin_rows("SELECT made FROM run_entries WHERE run = 1")
            .await[0]
            .get(0);
    assert_eq!(entry.as_deref(), Some(made.as_str()));
}

#[tokio::test]
async fn ended_records_go_with_the_runs() {
    // specs/105 FR-008: kept as long as the runs, never while started.
    let w = w().await;
    let old = START - 31 * 86_400;
    w.db.admin(&format!(
        "INSERT INTO operations (owner, feature, action, digest, state, started_at, ended_at) VALUES \
         ('ana', 'probe', 'add', 'd1', 'done', {old}, {old}), \
         ('ana', 'probe', 'add', 'd2', 'started', {old}, NULL), \
         ('ana', 'probe', 'add', 'd3', 'unknown', {START}, {START})"
    ))
    .await;
    w.kernel.prune_runs().await.unwrap();
    let left: Vec<String> =
        w.db.admin_rows("SELECT digest FROM operations ORDER BY digest")
            .await
            .iter()
            .map(|r| r.get(0))
            .collect();
    assert_eq!(left, ["d2", "d3"]);
}
