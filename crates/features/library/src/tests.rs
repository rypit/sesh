//! The library's feature tier (specs/037 contract §13; ADR 0043 d23): its
//! search over the core's index, on a real Postgres, through the kernel
//! as each surface reaches it, and the fixed question set with no model
//! and with stand-in models (the model router faked). Each test names
//! the ledger lines it checks.

use super::check::{FACTS, MANUAL, Sort, questions};
use super::{CHECK, LIBRARY};
use serde_json::{Value, json};
use sesh_feature_memory::MEMORY;
use sesh_gateway_core::declare::{Does, Feature, Searches};
use sesh_gateway_core::kernel::{Authorised, Refused, Settings};
use sesh_gateway_core::testing::fakes::HASHED;
use sesh_gateway_core::testing::probe::PROBE;
use sesh_gateway_core::testing::world::{A1, B1};
use sesh_gateway_core::testing::world::{World, world, world_serving};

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
        .offers
        .actions
        .iter()
        .filter(|a| a.surfaces.tool.is_some())
        .map(|a| (a.id, matches!(a.does, Does::Change(_))))
        .collect();
    assert_eq!(tools, [("search", false)]);
    let commands: Vec<&str> = LIBRARY
        .offers
        .actions
        .iter()
        .filter(|a| a.surfaces.command.is_some())
        .map(|a| a.id)
        .collect();
    assert_eq!(commands, ["status", "rebuild", "check"]);
    for a in LIBRARY.offers.actions {
        if let Does::Change(c) = &a.does {
            assert!(matches!(c.ask, sesh_gateway_core::declare::Ask::Never));
            assert!(!c.standing);
        }
    }
    assert_eq!(LIBRARY.keeps.searches, Searches::Every);
    assert_eq!(
        LIBRARY
            .keeps
            .searchable
            .iter()
            .map(|k| k.id)
            .collect::<Vec<_>>(),
        [CHECK]
    );
    let input = LIBRARY.offers.actions[0].run.input().unwrap();
    assert_eq!(input["required"], json!(["query"]));
    assert_eq!(input["properties"]["query"]["maxLength"], 500);
    assert_eq!(input["properties"]["limit"]["maximum"], 20);
    assert!(input["properties"]["in"].is_object());
    // specs/122 FR-021: a past chat's kinds are named and said for what
    // they are.
    let about = LIBRARY.about.text();
    assert!(
        about.contains("past chats")
            && about.contains("A `chat` is what was said")
            && about.contains("a `chat-post` are sesh's record of a run"),
        "{about}"
    );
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
            "remember",
            json!({"fact": "The ferry to the island leaves at 07:40"}),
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
            "remember",
            json!({"fact": "The oil was changed in May"}),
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
    assert!(fact.get("place").is_none() && fact.get("read").is_none());
    assert!(fact.get("title").is_none(), "no empty title");
    assert_eq!(
        (&v["more"], &v["reranked"], &v["meaning"]),
        (&json!(false), &json!(false), &json!(false))
    );
}

#[tokio::test]
async fn a_reply_says_where_each_result_is_and_takes_a_group() {
    // specs/120 FR-002, FR-003: a kind's `about` comes back with each
    // result; a group's name reads every kind in it.
    static WITH_PROBE: &[&Feature] = &[&PROBE, &LIBRARY];
    let w = world(WITH_PROBE, |_| {}).await;
    let op = w.operator("ana").await;
    for (r, kind) in [("ferry", "note"), ("ferry-scrap", "scrap")] {
        w.kernel
            .act(
                &op,
                "probe",
                "note",
                json!({"ref": r, "body": "The ferry leaves at noon.", "kind": kind}),
            )
            .await
            .unwrap();
    }
    let a1 = w.agent("a1", 1);
    let v = search(&w, &a1, json!({"query": "ferry"})).await;
    let r = v["results"].as_array().unwrap();
    let note = r.iter().find(|h| h["kind"] == "note").unwrap();
    assert_eq!(note["about"], json!({"note": "ferry"}));
    let scrap = r.iter().find(|h| h["kind"] == "scrap").unwrap();
    assert!(scrap.get("about").is_none(), "{scrap}");
    let mut both = kinds(&search(&w, &a1, json!({"query": "ferry", "kind": "jots"})).await);
    both.sort();
    assert_eq!(both, ["note", "scrap"]);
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
                "remember",
                json!({"fact": fact}),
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
    assert_eq!(r, json!({"marked": 2}));
    let s = call(&w, &ana, "status", json!({})).await.unwrap();
    assert_eq!(s["counts"][0]["waiting"], 2);
    let ben = call(&w, &w.operator("ben").await, "status", json!({}))
        .await
        .unwrap();
    assert_eq!(ben["counts"][0]["items"], 1);
    assert_eq!(ben["counts"][0]["waiting"], 0);
    let chat = w
        .kernel
        .start_chat(&sesh_gateway_core::cx::AgentId(A1.into()), Some("c"))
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
            "remember",
            json!({"fact": "The boat is in the harbour"}),
        )
        .await
        .unwrap();
    let s = call(&off, &off.operator("ana").await, "status", json!({}))
        .await
        .unwrap();
    assert_eq!(s["counts"][0]["waiting"], 0);
    assert_eq!(s["meaning"], json!({"model": null, "dimensions": null}));
}

// -- specs/120: every label of a person's folder ------------------------------------

static FOLDER_REG: &[&Feature] = &[
    &MEMORY,
    &sesh_feature_schedule::SCHEDULE,
    &sesh_feature_job::JOB,
    &LIBRARY,
];

/// One search's results as (kind, ref), in order.
fn found(v: &Value) -> Vec<(String, String)> {
    v["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| {
            (
                h["kind"].as_str().unwrap().to_string(),
                h["ref"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

#[tokio::test]
async fn every_label_of_a_folder_is_found_named_and_rebuilt_from_the_files() {
    // specs/120 SC-001 to SC-003, FR-001 to FR-003, FR-011, FR-014,
    // FR-015, FR-017.
    use sesh_gateway_core::declare::{RunEnded, Words};
    let w = world(FOLDER_REG, |_| {}).await;
    let (a1, b1) = (w.agent("a1", 1), w.agent("b1", 1));
    w.kernel
        .act(
            &a1,
            "memory",
            "remember",
            json!({"fact": "Dana asked about the albatross", "about": "Dana Lee"}),
        )
        .await
        .unwrap();
    w.run_ended(
        "ana",
        "a1",
        RunEnded {
            at: w.clock.now(),
            called: Words::new("Your schedule"),
            name: Some("Bike check".into()),
            end: "finished",
            told: true,
            changes: vec![],
            summary: Some("The bike is ready, said the cormorant.".into()),
        },
    )
    .await;
    let root = w.folder_of("ana");
    let write = |path: &str, text: &str| {
        let p = root.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    write("memory/ideas.md", "A heron feeder by the shed\n");
    write(
        "schedules/ferry/schedule.md",
        "---\nname: Ferry\nwhen: *-*-* 07:00\ntz: UTC\n---\n## Each time\nCheck the puffin sailing.\n",
    );
    write(
        "schedules/ferry/state.md",
        "Last seen: the gannet timetable\n",
    );
    write(
        "schedules/ferry/log.md",
        "- 2026-12-24 07:00 something changed · told · \"The kittiwake ferry is late\"\n",
    );
    write("schedules/ferry/notes.md", "Ask about the guillemot fare\n");
    write(
        "skills/hike.md",
        "---\nname: Saturday hike\n---\nPlan the osprey hike.\n\n## Steps\n\n1. find: Check the weather\n   Saturday's forecast for the hills\n",
    );
    write("skills/ideas.txt", "A plover walk in spring\n");
    assert!(w.kernel.folders_check().await >= 1);
    // One search for each label: found, named with its kind, and saying
    // where it is.
    let cases = [
        ("albatross", "memory"),
        ("cormorant", "run"),
        ("heron", "memory-other"),
        ("puffin", "schedule-brief"),
        ("gannet", "schedule-state"),
        ("kittiwake", "schedule-log"),
        ("guillemot", "schedule-other"),
        ("osprey", "skill"),
        ("plover", "skill-other"),
    ];
    let mut before = vec![];
    for (word, kind) in cases {
        let v = search(&w, &a1, json!({ "query": word })).await;
        let hits = found(&v);
        assert!(!hits.is_empty(), "{word}: {v}");
        assert!(hits.iter().all(|(k, _)| k == kind), "{word}: {v}");
        assert!(v["results"][0]["about"].is_object(), "{word}: {v}");
        before.push(hits);
        // Ben's agent finds nothing of ana's, of any kind.
        let theirs = search(&w, &b1, json!({ "query": word })).await;
        assert_eq!(theirs["results"], json!([]), "{word}");
    }
    // Groups: a schedule's three kinds, and every place's other files.
    let mut sched = kinds(
        &search(
            &w,
            &a1,
            json!({"query": "puffin gannet kittiwake guillemot", "kind": "schedule"}),
        )
        .await,
    );
    sched.sort();
    sched.dedup();
    assert_eq!(sched, ["schedule-brief", "schedule-log", "schedule-state"]);
    let mut other = kinds(
        &search(
            &w,
            &a1,
            json!({"query": "heron guillemot plover", "kind": "other"}),
        )
        .await,
    );
    other.sort();
    other.dedup();
    assert_eq!(other, ["memory-other", "schedule-other", "skill-other"]);
    // A list of pages is never an item, whatever its words.
    assert!(root.join("memory/people/INDEX.md").exists());
    assert!(
        w.db.admin_rows("SELECT 1 FROM index_items WHERE ref LIKE '%INDEX%'")
            .await
            .is_empty()
    );
    // An old version's words are found nowhere.
    write("schedules/ferry/state.md", "Last seen: nothing\n");
    assert!(w.kernel.folders_check().await >= 1);
    assert_eq!(
        search(&w, &a1, json!({"query": "gannet"})).await["results"],
        json!([])
    );
    write(
        "schedules/ferry/state.md",
        "Last seen: the gannet timetable\n",
    );
    assert!(w.kernel.folders_check().await >= 1);
    // The status counts each kind.
    let status = call(&w, &w.operator("ana").await, "status", json!({}))
        .await
        .unwrap();
    let counted: Vec<&str> = status["counts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["kind"].as_str().unwrap())
        .collect();
    for (_, kind) in cases {
        assert!(counted.contains(&kind), "{kind}: {status}");
    }
    // Rebuilt from the files alone: the same results.
    w.db.admin("DELETE FROM index_items WHERE owner = 'ana'")
        .await;
    let r = w
        .kernel
        .folder_command(&w.operator("ana").await, "reindex", &json!({}))
        .await
        .unwrap();
    assert_eq!(r["rebuilt"], 3);
    for ((word, _), was) in cases.iter().zip(&before) {
        let v = search(&w, &a1, json!({ "query": word })).await;
        assert_eq!(&found(&v), was, "{word}");
    }
}
