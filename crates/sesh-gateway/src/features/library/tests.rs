//! The library's feature tier (specs/037 contract §13; ADR 0043 d23): its
//! search over the core's index, on a real Postgres, through the kernel
//! as each surface reaches it, and the fixed question set with no model
//! and with stand-in models (the model router faked). Each test names
//! the ledger lines it checks.

use super::check::{FACTS, MANUAL, Sort, questions};
use super::{CHECK, LIBRARY};
use crate::core::declare::{Does, Feature, Searches};
use crate::core::kernel::{Authorised, Refused, Settings};
use crate::core::testing::fakes::HASHED;
use crate::core::testing::probe::PROBE;
use crate::core::testing::world::{A1, B1};
use crate::core::testing::world::{World, world, world_serving};
use crate::features::memory::MEMORY;
use serde_json::{Value, json};

static REG: &[&Feature] = &[&MEMORY, &LIBRARY];

async fn call(w: &World, who: &Authorised, action: &str, args: Value) -> Result<Value, Refused> {
    w.kernel
        .act(who, "library", action, args)
        .await
        .map(|o| o.result)
}

async fn search(w: &World, who: &Authorised, args: Value) -> Value {
    call(w, who, "search", args).await.unwrap()
}

fn kinds(found: &Value) -> Vec<String> {
    found["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["kind"].as_str().unwrap().to_string())
        .collect()
}

async fn check(w: &World, owner: &str) -> Value {
    call(w, &w.operator(owner).await, "check", json!({}))
        .await
        .unwrap()
}

/// Every chat's run ended: background work (the embedding) waits for none.
async fn quiet(w: &World) {
    w.db.admin(
        "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 0 WHERE state = 'running'",
    )
    .await;
}

/// How many index items of the check's kind there are, of anyone's.
async fn check_items(w: &World) -> usize {
    w.db.admin_rows(&format!("SELECT 1 FROM index_items WHERE kind = '{CHECK}'"))
        .await
        .len()
}

#[test]
fn the_declaration_is_what_it_should_be() {
    // L-IDX-004 (needs no approval), L-OTH-024
    let tools: Vec<(&str, bool)> = LIBRARY
        .actions
        .iter()
        .filter(|a| a.surfaces.tool.is_some())
        .map(|a| (a.id, matches!(a.does, Does::Change(_))))
        .collect();
    assert_eq!(tools, [("search", false)]);
    let commands: Vec<&str> = LIBRARY
        .actions
        .iter()
        .filter(|a| a.surfaces.command.is_some())
        .map(|a| a.id)
        .collect();
    assert_eq!(commands, ["status", "rebuild", "check"]);
    for a in LIBRARY.actions {
        if let Does::Change(c) = &a.does {
            assert!(matches!(c.ask, crate::core::declare::Ask::Never));
            assert!(!c.standing);
        }
    }
    assert_eq!(LIBRARY.searches, Searches::Every);
    assert_eq!(
        LIBRARY.searchable.iter().map(|k| k.id).collect::<Vec<_>>(),
        [CHECK]
    );
    let input = LIBRARY.actions[0].run.input().unwrap();
    assert_eq!(input["required"], json!(["query"]));
    assert_eq!(input["properties"]["query"]["maxLength"], 500);
    assert_eq!(input["properties"]["limit"]["maximum"], 20);
    assert!(input["properties"]["in"].is_object());
}

#[tokio::test]
async fn a_search_finds_the_owners_things_of_every_kind_but_the_checks() {
    // L-IDX-004, L-ISO-068, L-CNT-011
    let w = world(REG, |_| {}).await;
    let (a1, b1) = (w.agent("a1", 1), w.agent("b1", 1));
    w.kernel
        .act(
            &a1,
            "memory",
            "add",
            json!({"path": format!("n1-{}.md", 0), "text": "The ferry to the island leaves at 07:40"}),
        )
        .await
        .unwrap();
    // The question set, indexed for ana by a check's first run, holds a
    // passage about the ferry's car deck too: no agent finds it.
    assert_eq!(check(&w, "ana").await["state"], "indexed");
    assert!(check_items(&w).await > 1);
    let found = search(&w, &a1, json!({"query": "ferry"})).await;
    assert_eq!(kinds(&found), ["memory"]);
    assert_eq!(found["results"][0]["matched"], json!(["words"]));
    assert_eq!(
        found["results"][0]["passage"],
        "The ferry to the island leaves at 07:40"
    );
    let found = search(&w, &a1, json!({"query": "brake fluid"})).await;
    assert_eq!(found["results"], json!([]), "the check's passages: none");
    let found = search(&w, &a1, json!({"query": "\"07:40\"", "kind": "memory"})).await;
    assert_eq!(kinds(&found), ["memory"]);
    // Ben's agent, with ana's words, her item's ref and every kind: none
    // of hers, and no hint that there is more.
    let r = found["results"][0]["ref"].as_str().unwrap().to_string();
    for args in [
        json!({"query": "ferry"}),
        json!({"query": "\"leaves at 07:40\""}),
        json!({"query": "ferry", "in": r, "kind": "memory", "limit": 20}),
    ] {
        let theirs = search(&w, &b1, args.clone()).await;
        assert_eq!(theirs["results"], json!([]), "{args}");
        assert_eq!(theirs["more"], false);
    }
    // The check's kind, an unknown kind and bad arguments are refused.
    for bad in [
        json!({"query": "brake", "kind": CHECK}),
        json!({"query": "brake", "kind": "secrets"}),
        json!({}),
        json!({"query": ""}),
        json!({"query": "   "}),
        json!({"query": "x".repeat(501)}),
        json!({"query": "x", "limit": 0}),
        json!({"query": "x", "limit": 21}),
        json!({"query": "x", "owner": "ben"}),
    ] {
        let e = call(&w, &a1, "search", bad.clone()).await.unwrap_err();
        assert_eq!(e.status, 400, "{bad}");
    }
    // No query, title or passage reaches the audit log: the kind, the
    // length of `in` and the limit only.
    let rows = w.db.audit_rows().await;
    let all = json!(rows).to_string();
    for no in ["ferry", "07:40", "brake", "island"] {
        assert!(!all.contains(no), "{no}: {all}");
    }
    assert!(
        rows.iter()
            .any(|r| r["feature"] == "library" && r["args"]["kind"] == "memory"),
        "{all}"
    );
}

#[tokio::test]
async fn a_reply_carries_the_place_only_where_there_is_more_to_read() {
    // L-IDX-012: the test feature's kind says how to read on; memory's
    // facts are whole.
    static WITH_PROBE: &[&Feature] = &[&PROBE, &MEMORY, &LIBRARY];
    let w = world(WITH_PROBE, |_| {}).await;
    let long = format!("{} the oil level is checked warm", "word ".repeat(600));
    w.kernel
        .act(
            &w.operator("ana").await,
            "probe",
            "note",
            json!({"ref": "manual", "title": "manual.pdf", "body": long}),
        )
        .await
        .unwrap();
    w.kernel
        .act(
            &w.agent("a1", 1),
            "memory",
            "add",
            json!({"path": format!("n2-{}.md", 0), "text": "The oil was changed in May"}),
        )
        .await
        .unwrap();
    let v = search(&w, &w.agent("a1", 1), json!({"query": "oil"})).await;
    let r = v["results"].as_array().unwrap();
    let note = r.iter().find(|h| h["kind"] == "note").unwrap();
    assert_eq!(note["title"], "manual.pdf");
    assert!(note["place"]["part"].as_u64().unwrap() > 1, "{note}");
    assert!(note["place"]["to"].as_u64() > note["place"]["from"].as_u64());
    assert!(
        note["read"]
            .as_str()
            .unwrap()
            .starts_with("probe.read({ref: \"manual\", from: ")
    );
    assert_eq!(note["matched"], json!(["words"]));
    let fact = r.iter().find(|h| h["kind"] == "memory").unwrap();
    assert_eq!(fact["ref"], "n2-0.md", "its file");
    assert!(fact.get("title").is_none(), "a path is no title of its own");
    assert_eq!(fact["read"], "memory.read({path: \"n2-0.md\"})");
    assert_eq!(
        (&v["more"], &v["reranked"], &v["meaning"]),
        (&json!(false), &json!(false), &json!(false))
    );
}

#[test]
fn the_set_is_forty_questions_each_with_its_one_passage() {
    // L-IDX-009 (the set itself)
    let q = questions();
    assert_eq!(q.len(), 40);
    let count = |s| q.iter().filter(|x| x.sort == s).count();
    assert_eq!(
        (
            count(Sort::Phrase),
            count(Sort::Code),
            count(Sort::Words),
            count(Sort::Language)
        ),
        (10, 10, 15, 5)
    );
    for x in &q {
        assert!(
            MANUAL.contains(x.expect) || FACTS.contains(x.expect),
            "{}",
            x.expect
        );
        assert!(!x.ask.is_empty());
    }
    assert_eq!(FACTS.lines().count(), 20);
}

#[tokio::test]
async fn phrases_and_codes_are_found_with_no_model_at_all() {
    // L-IDX-009, L-IDX-010, L-OPS-009 (the check answers with numbers and
    // leaves nothing behind)
    let w = world(REG, |_| {}).await;
    assert_eq!(check(&w, "ana").await["state"], "indexed");
    // The manual is several passages, each findable by itself.
    let s = call(&w, &w.operator("ana").await, "status", json!({}))
        .await
        .unwrap();
    let c = s["counts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["kind"] == CHECK)
        .unwrap()
        .clone();
    assert!(c["passages"].as_u64().unwrap() > 24, "{s}");
    assert_eq!(
        c["waiting"], 0,
        "nothing waits for a model that isn't there"
    );
    let r = check(&w, "ana").await;
    assert_eq!(r["state"], "checked", "{r}");
    assert_eq!(
        r["phrase"],
        json!({"asked": 10, "found": 10}),
        "SC-002: an exact phrase finds its passage first"
    );
    assert_eq!(
        r["code"],
        json!({"asked": 10, "found": 10}),
        "codes and names match as written"
    );
    assert_eq!(
        (&r["meaning"], &r["reranked"]),
        (&json!(false), &json!(false))
    );
    // A report holds numbers only, and the set is gone again.
    let text = r.to_string();
    for no in ["oil", "coolant", "trailer", "Car manual"] {
        assert!(!text.contains(no), "{no}");
    }
    assert_eq!(check_items(&w).await, 0);
    // Nothing of the set reached the audit log.
    let all = json!(w.db.audit_rows().await).to_string();
    assert!(!all.contains("coolant") && !all.contains("dipstick"));
}

/// The stand-in models' settings.
fn stand_in(s: &mut Settings) {
    s.search.dimensions = Some(HASHED as u32);
    s.search.embed_model = "hashed".into();
    // Hashed words score unrelated text near 0.
    s.search.min_similarity = 0.2;
}

#[tokio::test]
async fn with_stand_in_models_search_stays_above_its_floor() {
    // L-IDX-009 (with stand-in models), L-IDX-010
    let w = world_serving(REG, stand_in, &["sesh-embed", "sesh-rerank"]).await;
    w.router
        .hashed
        .store(true, std::sync::atomic::Ordering::SeqCst);
    quiet(&w).await;
    assert_eq!(check(&w, "ana").await["state"], "indexed");
    let waiting = check(&w, "ana").await;
    assert_eq!(waiting["state"], "embedding", "{waiting}");
    assert!(waiting["waiting"].as_u64().unwrap() > 24);
    while w.kernel.run_deferred().await.done > 0 {}
    let r = check(&w, "ana").await;
    assert_eq!(r["state"], "checked", "{r}");
    assert_eq!(
        (&r["meaning"], &r["reranked"]),
        (&json!(true), &json!(true))
    );
    // The reranker never moves a phrase's passage off the top.
    assert_eq!(r["phrase"]["found"], 10, "{r}");
    assert_eq!(r["code"]["found"], 10, "{r}");
    // Stand-in vectors know only shared words: a floor, not SC-001.
    assert!(r["words"]["found"].as_u64().unwrap() >= 11, "{r}");
    assert!(r["in_first_three"].as_u64().unwrap() >= 31, "{r}");
    assert_eq!(check_items(&w).await, 0);
    // Another owner's check finds none of ana's: it indexes its own.
    assert_eq!(check(&w, "ben").await["state"], "indexed");
}

#[tokio::test]
async fn the_operator_sees_one_persons_counts_and_has_them_embedded_again() {
    // L-OPS-009, L-OPS-006 (memory's status is the index's)
    let w = world_serving(
        REG,
        |s| {
            s.search.dimensions = Some(3);
            s.search.embed_model = "fake".into();
        },
        &["sesh-embed"],
    )
    .await;
    for (who, fact) in [
        (A1, "The boat is in the harbour"),
        (A1, "The engine needs oil"),
        (B1, "Ben's ferry leaves at noon"),
    ] {
        w.kernel
            .act(
                &w.agent(who, 1),
                "memory",
                "add",
                json!({"path": format!("n3-{}.md", fact.len()), "text": fact}),
            )
            .await
            .unwrap();
    }
    quiet(&w).await;
    let ana = w.operator("ana").await;
    let s = call(&w, &ana, "status", json!({})).await.unwrap();
    assert_eq!(
        s,
        json!({
            "counts": [{"kind": "memory", "items": 2, "passages": 2, "waiting": 2, "expiring": 0}],
            "meaning": {"model": "fake", "dimensions": 3},
            "reranking": false,
        })
    );
    while w.kernel.run_deferred().await.done > 0 {}
    let s = call(&w, &ana, "status", json!({})).await.unwrap();
    assert_eq!(s["counts"][0]["waiting"], 0);
    // A rebuild marks hers, and only hers; search answers meanwhile.
    let r = call(&w, &ana, "rebuild", json!({})).await.unwrap();
    assert_eq!(r, json!({"marked": 2}), "each file's text");
    let s = call(&w, &ana, "status", json!({})).await.unwrap();
    assert_eq!(s["counts"][0]["waiting"], 2);
    let ben = call(&w, &w.operator("ben").await, "status", json!({}))
        .await
        .unwrap();
    assert_eq!(ben["counts"][0]["items"], 1);
    assert_eq!(ben["counts"][0]["waiting"], 0);
    let chat = w
        .kernel
        .start_chat(&crate::core::cx::AgentId(A1.into()), Some("c"))
        .await
        .unwrap();
    let found = search(&w, &w.agent_in("a1", chat.run), json!({"query": "boat"})).await;
    assert_eq!(kinds(&found), ["memory"]);
    // With no embedding model, nothing is said to wait.
    let off = world(REG, |_| {}).await;
    off.kernel
        .act(
            &off.agent("a1", 1),
            "memory",
            "add",
            json!({"path": format!("n4-{}.md", 0), "text": "The boat is in the harbour"}),
        )
        .await
        .unwrap();
    let s = call(&off, &off.operator("ana").await, "status", json!({}))
        .await
        .unwrap();
    assert_eq!(s["counts"][0]["waiting"], 0);
    assert_eq!(s["meaning"], json!({"model": null, "dimensions": null}));
}

#[tokio::test]
async fn a_search_finds_another_topics_file_under_its_full_path() {
    // specs/108 FR-074: a search covers everything of the person's from
    // any chat; a topic's hit names its topic, and reads there.
    let w = world(REG, |_| {}).await;
    quiet(&w).await;
    let turn = |chat: &'static str, title: &'static str| {
        let w = &w;
        async move {
            w.webui.lock().unwrap().named_chat("ana", chat, title);
            quiet(w).await;
            let s = w
                .kernel
                .start_chat(&crate::core::cx::AgentId(A1.into()), Some(chat))
                .await
                .unwrap();
            w.kernel
                .topic_of_chat(&crate::core::cx::Owner("ana".into()), chat)
                .await;
            w.agent_in("a1", s.run)
        }
    };
    let rentals = turn("c1", "Rentals").await;
    w.kernel
        .act(
            &rentals,
            "memory",
            "add",
            json!({"path": "topic/deals.md", "text": "The duplex on Elm Street is listed at 140,000.\n"}),
        )
        .await
        .unwrap();
    let boats = turn("c2", "Boats").await;
    let found = search(&w, &boats, json!({"query": "\"Elm Street\""})).await;
    let hit = &found["results"][0];
    assert_eq!(hit["kind"], "memory");
    assert_eq!(hit["ref"], "topics/rentals/deals.md");
    assert_eq!(
        hit["read"],
        "memory.read({path: \"topics/rentals/deals.md\"})"
    );
    let r = w
        .kernel
        .act(
            &boats,
            "memory",
            "read",
            json!({"path": "topics/rentals/deals.md"}),
        )
        .await
        .unwrap()
        .result;
    assert_eq!(
        r["text"],
        "The duplex on Elm Street is listed at 140,000.\n"
    );
    // Another person's search finds nothing of it.
    let s = w
        .kernel
        .start_chat(&crate::core::cx::AgentId(B1.into()), None)
        .await
        .unwrap();
    let b1 = w.agent_in("b1", s.run);
    let found = search(&w, &b1, json!({"query": "\"Elm Street\""})).await;
    assert_eq!(found["results"], json!([]));
}
