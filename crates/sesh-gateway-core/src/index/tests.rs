//! The core tier for the index (T015a): put, remove and search through
//! `cx.index` on the test feature, the deferred embedding, and the
//! router faked. Each test names the ledger lines it checks.

use super::*;
use crate::cx::{Outcome, Owner};
use crate::declare::{Action, Does, Keeps, Offers, Print, Surfaces, ToolIn};
use crate::testing::probe::PROBE;
use crate::testing::world::A2;
use crate::testing::world::{START, World, world, world_serving};
use serde_json::json;

/// A `library`-style feature: it searches every kind, and puts none, so a
/// put of another's kind is refused.
static LIB: Feature = Feature {
    id: "lib",
    about: &Words::new("Searches everything."),
    offers: Offers {
        actions: &[
            Action {
                id: "search",
                about: Words::new("Searches everything the person has."),
                does: Does::Read,
                surfaces: Surfaces {
                    tool: Some(ToolIn::AnyRun),
                    command: Some(Print::Json),
                },
                run: crate::typed!(lib_search),
            },
            Action {
                id: "steal",
                about: Words::new("Puts an item of a kind it doesn't declare."),
                does: Does::Read,
                surfaces: Surfaces {
                    tool: Some(ToolIn::AnyRun),
                    command: None,
                },
                run: crate::typed!(lib_steal),
            },
        ],
        ..Offers::NONE
    },
    keeps: Keeps {
        searches: Searches::Every,
        ..Keeps::NONE
    },
    test_only: true,
    ..Feature::NONE
};

/// `search`'s arguments.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct Q {
    q: String,
}

fn lib_search<'a>(cx: &'a mut Cx<'_>, args: Q) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let f = cx.index.search(&args.q, &Options::default()).await?;
        Ok(Outcome::result(json!(
            f.hits
                .iter()
                .map(|h| json!({"kind": h.kind, "ref": h.r#ref}))
                .collect::<Vec<_>>()
        )))
    })
}

fn lib_steal<'a>(
    cx: &'a mut Cx<'_>,
    _: crate::input::NoArgs,
) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        cx.index
            .put(Put {
                kind: "note",
                r#ref: "x",
                title: "",
                fields: json!({}),
                body: "planted",
                ttl: None,
            })
            .await?;
        Ok(Outcome::result(json!({})))
    })
}

static REG: &[&Feature] = &[&PROBE, &LIB];

const FERRY: &str = "The ferry leaves at 07:40 from the east quay.";
const OIL: &str = "Check the oil level with the dipstick while the engine is warm.";
const BELT: &str = "The timing belt is due at 120,000 km.";

async fn note(w: &World, who: &str, r: &str, body: &str) {
    w.kernel
        .act(
            &w.operator(who).await,
            "probe",
            "note",
            json!({"ref": r, "title": "", "body": body}),
        )
        .await
        .unwrap();
}

async fn find(w: &World, who: &str, q: &str) -> Value {
    w.kernel
        .act(&w.operator(who).await, "probe", "find", json!({"q": q}))
        .await
        .unwrap()
        .result
}

fn refs(found: &Value) -> Vec<String> {
    found["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["ref"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn words_and_phrases_are_found_before_any_vector() {
    // L-IDX-002, L-IDX-008 (no model), L-IDX-009 (phrases first), L-IDX-011
    let w = world(REG, |_| {}).await;
    note(&w, "ana", "ferry", FERRY).await;
    note(&w, "ana", "oil", OIL).await;
    note(&w, "ana", "belt", BELT).await;
    let f = find(&w, "ana", "oil level").await;
    assert_eq!(refs(&f), ["oil"]);
    assert_eq!(
        (f["meaning"].as_bool(), f["reranked"].as_bool()),
        (Some(false), Some(false))
    );
    assert_eq!(f["hits"][0]["matched"], json!(["words"]));
    assert_eq!(f["hits"][0]["read"], "probe.read({ref: \"oil\", from: 0})");
    // A quoted phrase must appear together and in order, and comes first.
    let f = find(&w, "ana", "\"the timing belt\" oil").await;
    assert_eq!(refs(&f)[0], "belt");
    assert_eq!(f["hits"][0]["matched"], json!(["phrase", "words"]));
    let f = find(&w, "ana", "\"level oil\"").await;
    assert!(
        !f["hits"]
            .as_array()
            .unwrap()
            .iter()
            .any(|h| h["matched"].as_array().unwrap().contains(&json!("phrase")))
    );
    // Codes as written; nothing in a question is an operator.
    assert_eq!(refs(&find(&w, "ana", "120,000").await), ["belt"]);
    assert_eq!(refs(&find(&w, "ana", "07:40 | ! & (").await)[0], "ferry");
    // No word in common: nothing.
    assert!(refs(&find(&w, "ana", "zebra").await).is_empty());
    // Removed, it is not found.
    w.kernel
        .act(&w.agent("a1", 1), "probe", "unnote", json!({"ref": "oil"}))
        .await
        .unwrap();
    assert!(refs(&find(&w, "ana", "dipstick").await).is_empty());
    // A long body is split into passages, each found with its place.
    let long = format!("{} {}", "word ".repeat(600), "needle in the haystack");
    note(&w, "ana", "long", &long).await;
    let f = find(&w, "ana", "needle haystack").await;
    assert_eq!(refs(&f), ["long"]);
    assert!(f["hits"][0]["part"].as_u64().unwrap() > 1);
}

#[tokio::test]
async fn the_index_never_returns_one_owners_items_to_another() {
    // L-IDX-005, L-ISO-067, L-ISO-068 (the core's half), L-CNT-011
    let w = world(REG, |_| {}).await;
    note(&w, "ana", "ferry", FERRY).await;
    note(&w, "ben", "bens-ferry", "Ben's ferry leaves at noon.").await;
    assert_eq!(refs(&find(&w, "ana", "ferry").await), ["ferry"]);
    assert_eq!(refs(&find(&w, "ben", "ferry").await), ["bens-ferry"]);
    assert_eq!(find(&w, "ben", "ferry").await["more"], false);
    // Ben's agent removing ana's ref removes nothing of hers.
    w.kernel
        .act(
            &w.agent("b1", 1),
            "probe",
            "unnote",
            json!({"ref": "ferry"}),
        )
        .await
        .unwrap();
    assert_eq!(refs(&find(&w, "ana", "ferry").await), ["ferry"]);
    // No query, title or passage reaches the audit log.
    let all = json!(w.db.audit_rows().await).to_string();
    for no in ["ferry leaves", "07:40", "noon"] {
        assert!(!all.contains(no), "{no}");
    }
}

#[tokio::test]
async fn a_feature_puts_only_its_kinds_and_searches_what_it_declares() {
    // L-IDX-003
    let w = world(REG, |_| {}).await;
    note(&w, "ana", "ferry", FERRY).await;
    // A feature that declares no kind can put none.
    let e = w
        .kernel
        .act(&w.agent("a1", 1), "lib", "steal", json!({}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 400);
    // One that searches every kind finds the others' items, its owner's
    // only.
    let o = w
        .kernel
        .act(&w.agent("a1", 1), "lib", "search", json!({"q": "ferry"}))
        .await
        .unwrap();
    assert_eq!(o.result, json!([{"kind": "note", "ref": "ferry"}]));
    let o = w
        .kernel
        .act(&w.agent("b1", 1), "lib", "search", json!({"q": "ferry"}))
        .await
        .unwrap();
    assert_eq!(o.result, json!([]));
    // An unknown kind is refused, never searched.
    let e = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "find",
            json!({"q": "ferry", "kind": "memory"}),
        )
        .await
        .unwrap_err();
    assert_eq!(e.status, 400);
    // A kind is a row of the database only through a declared put.
    assert!(
        w.db.admin_rows("SELECT kind FROM index_items")
            .await
            .iter()
            .all(|r| r.get::<_, String>(0) == "note")
    );
}

#[tokio::test]
async fn a_search_of_every_kind_reads_only_the_features_the_agent_is_granted() {
    // Threat model F28: a `library`-style search by an agent reads only
    // the kinds of the features that agent may use.
    let w = world(REG, |_| {}).await;
    note(&w, "ana", "ferry", FERRY).await;
    w.dir.change(|a, _| {
        for x in a.agents.iter_mut().filter(|x| x.id == A2) {
            x.features = vec!["lib".into()];
        }
    });
    let o = w
        .kernel
        .act(&w.agent("a2", 1), "lib", "search", json!({"q": "ferry"}))
        .await
        .unwrap();
    assert_eq!(o.result, json!([]), "a2 isn't granted probe's notes");
    // The operator's search, and an agent granted both, read them.
    let o = w
        .kernel
        .act(&w.agent("a1", 1), "lib", "search", json!({"q": "ferry"}))
        .await
        .unwrap();
    assert_eq!(o.result, json!([{"kind": "note", "ref": "ferry"}]));
    let o = w
        .kernel
        .act(
            &w.operator("ana").await,
            "lib",
            "search",
            json!({"q": "ferry"}),
        )
        .await
        .unwrap();
    assert_eq!(o.result, json!([{"kind": "note", "ref": "ferry"}]));
}

#[tokio::test]
async fn an_item_past_its_time_is_never_found_and_the_sweep_deletes_it() {
    // L-IDX-001
    let w = world(REG, |_| {}).await;
    w.kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "note",
            json!({"ref": "s1", "body": FERRY, "kind": "scrap"}),
        )
        .await
        .unwrap();
    w.clock.set(START + 59);
    assert_eq!(refs(&find(&w, "ana", "ferry").await), ["s1"]);
    w.clock.set(START + 60);
    assert!(
        refs(&find(&w, "ana", "ferry").await).is_empty(),
        "before the sweep"
    );
    // Put again, its time starts again.
    w.kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "note",
            json!({"ref": "s1", "body": FERRY, "kind": "scrap"}),
        )
        .await
        .unwrap();
    assert_eq!(refs(&find(&w, "ana", "ferry").await), ["s1"]);
    w.clock.set(START + 200);
    assert_eq!(w.kernel.index_tick().await.unwrap(), 1);
    assert!(
        w.db.admin_rows("SELECT 1 FROM index_items")
            .await
            .is_empty()
    );
}

/// Every chat's run ended.
async fn quiet(w: &World) {
    w.db.admin(
        "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 0 \
         WHERE state = 'running'",
    )
    .await;
}

fn embedding(s: &mut crate::kernel::Settings) {
    s.search.dimensions = Some(3);
    s.search.embed_model = "fake".into();
    s.search.passage_prefix = "passage: ".into();
    s.search.query_prefix = "query: ".into();
    s.search.min_similarity = 0.9;
}

#[tokio::test]
async fn vectors_are_deferred_work_one_owners_passages_a_call() {
    // L-IDX-007, L-IDX-008, L-ISO-069, L-MDL-011, L-CNT-012, L-CNT-037
    let w = world_serving(REG, embedding, &["sesh-embed", "sesh-rerank"]).await;
    // A background purpose waits while a chat's run is in progress: the
    // world's chats end first.
    quiet(&w).await;
    note(&w, "ana", "ferry", FERRY).await;
    note(&w, "ana", "oil", OIL).await;
    note(&w, "ben", "bens", "Ben's boat is in the harbour.").await;
    // Nothing was embedded in the actions: it waits.
    let calls = |w: &World| {
        w.router
            .seen
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.0 == "/v1/embeddings")
            .count()
    };
    let waiting: i64 = w
        .kernel
        .index_status()
        .await
        .unwrap()
        .iter()
        .map(|c| c.waiting)
        .sum();
    assert_eq!(waiting, 3);
    assert!(
        w.db.admin_rows("SELECT 1 FROM index_passages WHERE embedding IS NOT NULL")
            .await
            .is_empty()
    );
    let before = calls(&w);
    assert_eq!(w.kernel.run_deferred().await.done, 2, "one item an owner");
    assert_eq!(calls(&w) - before, 2);
    for (_, _, body) in w.router.seen.lock().unwrap().iter() {
        if body["input"].is_array() && body["input"][0].as_str().unwrap().starts_with("passage:") {
            let user = body["user"].as_str().unwrap();
            let texts = body["input"].to_string();
            assert_eq!(user.ends_with(":ben"), texts.contains("Ben"), "{user}");
            assert!(!(texts.contains("Ben") && texts.contains("ferry")));
        }
    }
    let waiting: i64 = w
        .kernel
        .index_status()
        .await
        .unwrap()
        .iter()
        .map(|c| c.waiting)
        .sum();
    assert_eq!(waiting, 0);
    // A question in other words finds its passage by meaning, the
    // owner's own only.
    let f = find(&w, "ana", "boat times").await;
    assert_eq!(f["meaning"], true);
    assert_eq!(refs(&f), ["ferry"]);
    assert_eq!(f["hits"][0]["matched"], json!(["meaning"]));
    assert!(refs(&find(&w, "ben", "engine").await).is_empty());
    // Reranked, when asked.
    let o = w
        .kernel
        .act(
            &w.operator("ana").await,
            "probe",
            "find",
            json!({"q": "ferry oil", "rerank": true}),
        )
        .await
        .unwrap();
    assert_eq!(o.result["reranked"], true);
    // A rebuild marks them to be embedded again; old vectors serve.
    assert_eq!(w.kernel.index_rebuild(Some("ana")).await.unwrap(), 2);
    assert_eq!(refs(&find(&w, "ana", "boat times").await), ["ferry"]);
    // The model down: words still work, the work waits and is tried again.
    *w.router.status.lock().unwrap() = 503;
    w.kernel.index_tick().await.unwrap();
    assert_eq!(w.kernel.run_deferred().await.retried, 1);
    let f = find(&w, "ana", "ferry").await;
    assert_eq!(
        (refs(&f), f["meaning"].as_bool()),
        (vec!["ferry".to_string()], Some(false))
    );
    note(&w, "ana", "belt", BELT).await;
    // Every model call is one audit row of the core's, with no content.
    let rows = w.db.audit_rows().await;
    let model: Vec<&Value> = rows.iter().filter(|r| r["feature"] == "model").collect();
    assert!(
        model
            .iter()
            .any(|r| r["action"] == "embed" && r["outcome"] == "allowed")
    );
    assert!(model.iter().any(|r| r["action"] == "embed-query"));
    assert!(model.iter().any(|r| r["outcome"] == "failed"));
    assert!(
        model
            .iter()
            .all(|r| r["actor"] == "core" && r["owner"].is_string())
    );
    let all = json!(rows).to_string();
    for no in ["leaves at", "harbour", "boat times", "dipstick"] {
        assert!(!all.contains(no), "{no}: {all}");
    }
    // Status: counts by owner and kind, nothing else.
    let s = w.kernel.index_status().await.unwrap();
    assert_eq!(
        s.iter()
            .map(|c| (c.owner.as_str(), c.kind.as_str(), c.items))
            .collect::<Vec<_>>(),
        [("ana", "note", 3), ("ben", "note", 1)]
    );
    let _ = Owner("ana".into());
}

#[tokio::test]
async fn a_model_unset_embeds_nothing_and_asks_nobody() {
    // L-IDX-008, L-MDL-015 (no call when unconfigured)
    let w = world(REG, embedding).await;
    note(&w, "ana", "ferry", FERRY).await;
    assert_eq!(w.kernel.run_deferred().await.done, 1);
    assert!(w.router.seen.lock().unwrap().is_empty());
    let f = find(&w, "ana", "boat").await;
    assert_eq!((refs(&f).len(), f["meaning"].as_bool()), (0, Some(false)));
}

async fn find_kind(w: &World, who: &str, q: &str, kind: &str) -> Result<Value, ()> {
    w.kernel
        .act(
            &w.operator(who).await,
            "probe",
            "find",
            json!({"q": q, "kind": kind}),
        )
        .await
        .map(|o| o.result)
        .map_err(|_| ())
}

#[tokio::test]
async fn a_search_may_name_a_group_and_each_hit_says_where_it_is() {
    // specs/120 FR-002, FR-003: a kind's group reads every kind in it;
    // a hit carries what its kind says of where it is.
    let w = world(REG, |_| {}).await;
    note(&w, "ana", "ferry", FERRY).await;
    w.kernel
        .act(
            &w.operator("ana").await,
            "probe",
            "note",
            json!({"ref": "ferry-scrap", "body": "A ferry scrap.", "kind": "scrap"}),
        )
        .await
        .unwrap();
    let both = find_kind(&w, "ana", "ferry", "jots").await.unwrap();
    let mut kinds: Vec<&str> = both["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["kind"].as_str().unwrap())
        .collect();
    kinds.sort();
    assert_eq!(kinds, ["note", "scrap"]);
    let one = find_kind(&w, "ana", "ferry", "scrap").await.unwrap();
    assert_eq!(refs(&one), ["ferry-scrap"]);
    // The note's kind says where a hit is; the scrap's says nothing.
    let all = find(&w, "ana", "ferry").await;
    for h in all["hits"].as_array().unwrap() {
        match h["kind"].as_str().unwrap() {
            "note" => assert_eq!(h["about"], json!({"note": "ferry"})),
            _ => assert!(h["about"].is_null(), "{h}"),
        }
    }
    // A name that is neither a kind nor a group is refused.
    assert!(find_kind(&w, "ana", "ferry", "nope").await.is_err());
}
