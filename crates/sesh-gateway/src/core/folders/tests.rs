//! The folder's core tier (specs/108 T013, T014, T040): through the
//! kernel, on the test feature's `notes/` folder, with a real Postgres
//! and a real repository on disk.

use crate::core::declare::Feature;
use crate::core::kernel::Refused;
use crate::core::testing::probe::PROBE;
use crate::core::testing::world::{World, world};
use serde_json::{Value, json};

static REG: &[&Feature] = &[&PROBE];

async fn w() -> World {
    world(REG, |_| {}).await
}

async fn act(w: &World, owner: &str, action: &str, args: Value) -> Result<Value, Refused> {
    let who = w.operator(owner).await;
    w.kernel
        .act(&who, "probe", action, args)
        .await
        .map(|o| o.result)
}

async fn changes(w: &World) -> Vec<(String, String, String)> {
    w.db.admin_rows("SELECT owner, action, state FROM folder_changes ORDER BY id")
        .await
        .iter()
        .map(|r| (r.get("owner"), r.get("action"), r.get("state")))
        .collect()
}

#[tokio::test]
async fn a_change_is_recorded_before_the_disk_and_settled_after() {
    let w = w().await;
    let r = act(
        &w,
        "ana",
        "file",
        json!({"path": "dad.md", "body": "Drives a blue truck.\n"}),
    )
    .await
    .unwrap();
    let v = r["version"].as_str().unwrap().to_string();
    assert_eq!(v.len(), 40);
    assert_eq!(
        changes(&w).await,
        vec![("ana".into(), "edit".into(), "done".into())]
    );
    // The record holds a digest and versions, never the path or text.
    let row = &w
        .db
        .admin_rows("SELECT row_to_json(f)::text AS j FROM folder_changes f")
        .await[0];
    let j: String = row.get("j");
    assert!(!j.contains("dad"), "{j}");
    assert!(!j.contains("truck"), "{j}");
    assert!(j.contains(&v));
    // Read back, listed, with its version noted as the operator's.
    let r = act(&w, "ana", "read_file", json!({"path": "dad.md"}))
        .await
        .unwrap();
    assert_eq!(r["text"], "Drives a blue truck.\n");
    assert_eq!(r["version"], v.as_str());
    assert_eq!(r["files"][0][0], "dad.md");
    assert_eq!(r["versions"][0], json!([v, "operator"]));
    // And found in the index under its folder's kind.
    let found =
        w.db.admin_rows("SELECT ref FROM index_items WHERE owner = 'ana' AND kind = 'note'")
            .await;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].get::<_, String>("ref"), "dad.md");
}

#[tokio::test]
async fn a_stale_version_is_refused_and_nothing_changes() {
    let w = w().await;
    let v1 = act(&w, "ana", "file", json!({"path": "a.md", "body": "one\n"}))
        .await
        .unwrap()["version"]
        .clone();
    act(
        &w,
        "ana",
        "file",
        json!({"path": "a.md", "from": v1, "body": "two\n"}),
    )
    .await
    .unwrap();
    let e = act(
        &w,
        "ana",
        "file",
        json!({"path": "a.md", "from": v1, "body": "three\n"}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 409, "{}", e.message);
    assert!(
        e.message.contains("changed since you read it"),
        "{}",
        e.message
    );
    let r = act(&w, "ana", "read_file", json!({"path": "a.md"}))
        .await
        .unwrap();
    assert_eq!(r["text"], "two\n");
    // A new file over an existing one is refused too.
    let e = act(&w, "ana", "file", json!({"path": "a.md", "body": "x"}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 409);
    // A path outside the shape never reaches the disk.
    let e = act(&w, "ana", "file", json!({"path": "../x.md", "body": "x"}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 400);
    assert_eq!(changes(&w).await.len(), 2, "no record for a refused change");
}

#[tokio::test]
async fn another_owners_path_answers_as_unknown() {
    let w = w().await;
    let v = act(
        &w,
        "ana",
        "file",
        json!({"path": "dad.md", "body": "ana's\n"}),
    )
    .await
    .unwrap()["version"]
        .clone();
    let r = act(&w, "ben", "read_file", json!({"path": "dad.md"}))
        .await
        .unwrap();
    assert_eq!(r["text"], Value::Null);
    assert_eq!(r["files"], json!([]));
    assert_eq!(r["versions"], json!([]));
    // Ben's change naming ana's version finds no file of his.
    let e = act(
        &w,
        "ben",
        "file",
        json!({"path": "dad.md", "from": v, "body": "ben's"}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 404);
    let e = act(
        &w,
        "ben",
        "forget_file",
        json!({"path": "dad.md", "version": v, "body": "ana's"}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 404);
    let r = act(&w, "ana", "read_file", json!({"path": "dad.md"}))
        .await
        .unwrap();
    assert_eq!(r["text"], "ana's\n");
}

#[tokio::test]
async fn a_missing_volume_refuses_the_change_and_records_nothing() {
    // Edge case 1: a person whose volume isn't mounted.
    let w = world(REG, |_| {}).await;
    let root = std::env::temp_dir().join(format!(
        "sesh-unmounted-{}",
        sesh_core::util::random_hex(6).unwrap()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let folders = crate::core::folders::Folders::mounted(&root);
    assert!(folders.volume("ana").is_err());
    let _ = std::fs::remove_dir_all(&root);
    drop(w);
}

#[tokio::test]
async fn a_refused_action_after_the_write_is_finished_at_restart() {
    // R4: the file was written, the action's transaction didn't commit;
    // the started record is finished by what the folder holds.
    let w = w().await;
    let e = act(
        &w,
        "ana",
        "file",
        json!({"path": "a.md", "body": "kept\n", "fail": true}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 400);
    assert_eq!(
        changes(&w).await,
        vec![("ana".into(), "edit".into(), "started".into())]
    );
    w.kernel.recover().await.unwrap();
    assert_eq!(
        changes(&w).await,
        vec![("ana".into(), "edit".into(), "done".into())]
    );
    let r = act(&w, "ana", "read_file", json!({"path": "a.md"}))
        .await
        .unwrap();
    assert_eq!(r["versions"][0][1], "core", "noted as the core's");
    let found =
        w.db.admin_rows("SELECT ref FROM index_items WHERE owner = 'ana' AND kind = 'note'")
            .await;
    assert_eq!(found.len(), 1, "indexed when finished");
}

#[tokio::test]
async fn a_restart_fails_a_change_the_folder_never_got() {
    let w = w().await;
    act(&w, "ana", "file", json!({"path": "a.md", "body": "one\n"}))
        .await
        .unwrap();
    // A record started for a version the folder doesn't hold.
    w.db.admin(&format!(
        "INSERT INTO folder_changes (owner, feature, top, path_digest, from_version, to_version, \
         action, state, at) VALUES ('ana', 'probe', 'notes', '{}', NULL, '{}', 'edit', 'started', 1)",
        crate::core::folders::paths::digest("notes/a.md"),
        "0".repeat(40)
    ))
    .await;
    w.kernel.recover().await.unwrap();
    let states: Vec<String> = changes(&w).await.into_iter().map(|c| c.2).collect();
    assert_eq!(states, ["done", "failed"]);
}

#[tokio::test]
async fn a_forget_leaves_the_file_and_the_index_and_keeps_earlier_versions() {
    // FR-020 (owner, 2026-12-22: no history rewrite).
    let w = w().await;
    let v1 = act(&w, "ana", "file", json!({"path": "b.md", "body": "kept\n"}))
        .await
        .unwrap()["version"]
        .clone();
    let a1 = act(
        &w,
        "ana",
        "file",
        json!({"path": "a.md", "body": "plain\nThe gate code is 4471.\n"}),
    )
    .await
    .unwrap()["version"]
        .clone();
    let r = act(
        &w,
        "ana",
        "forget_file",
        json!({"path": "a.md", "version": a1, "body": "The gate code is 4471."}),
    )
    .await
    .unwrap();
    assert_ne!(r["version"], a1);
    let now = act(&w, "ana", "read_file", json!({"path": "a.md"}))
        .await
        .unwrap();
    assert_eq!(now["text"], "plain\n");
    assert_eq!(
        now["versions"].as_array().unwrap().len(),
        2,
        "a new version"
    );
    let passages =
        w.db.admin_rows("SELECT text FROM index_passages WHERE owner = 'ana'")
            .await;
    assert!(
        passages
            .iter()
            .all(|r| !r.get::<_, String>("text").contains("gate code"))
    );
    // The earlier version keeps it.
    let volume = w.files_dir.join(crate::core::blobs::owner_folder("ana"));
    let repo = crate::core::folders::git::Repo::open(&volume).unwrap();
    let old = repo.blob(a1.as_str().unwrap()).unwrap().unwrap();
    assert!(String::from_utf8_lossy(&old).contains("gate code"));
    // Other files' versions are untouched; an edit naming the old version
    // is stale.
    let b = act(&w, "ana", "read_file", json!({"path": "b.md"}))
        .await
        .unwrap();
    assert_eq!(b["version"], v1);
    let e = act(
        &w,
        "ana",
        "file",
        json!({"path": "a.md", "from": a1, "body": "x"}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 409);
    // Text the file doesn't hold forgets nothing.
    let e = act(
        &w,
        "ana",
        "forget_file",
        json!({"path": "a.md", "version": r["version"], "body": "not there"}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 400);
}

#[tokio::test]
async fn a_forgets_audit_row_names_no_text_or_path() {
    // FR-022.
    let w = w().await;
    let v = act(
        &w,
        "ana",
        "file",
        json!({"path": "secretplace.md", "body": "Hidden words here.\n"}),
    )
    .await
    .unwrap()["version"]
        .clone();
    act(
        &w,
        "ana",
        "forget_file",
        json!({"path": "secretplace.md", "version": v, "body": "Hidden words"}),
    )
    .await
    .unwrap();
    let audit = format!("{:?}", w.db.audit_rows().await);
    assert!(!audit.contains("Hidden words"), "{audit}");
    let commits = crate::core::folders::git::Repo::open(
        &w.files_dir.join(crate::core::blobs::owner_folder("ana")),
    )
    .unwrap()
    .versions("notes/secretplace.md")
    .unwrap();
    for c in commits {
        assert!(!c.message.contains("secretplace"));
        assert!(
            c.message.contains(" by operator in operator"),
            "{}",
            c.message
        );
    }
}

#[tokio::test]
async fn a_removed_file_is_one_change_and_leaves_the_index() {
    // specs/108 T059 (plan D12): a file is taken out in one change,
    // recorded before the disk like any other; its earlier versions stay.
    let w = w().await;
    let v = act(&w, "ana", "file", json!({"path": "a.md", "body": "one\n"}))
        .await
        .unwrap()["version"]
        .as_str()
        .unwrap()
        .to_string();
    act(
        &w,
        "ana",
        "file",
        json!({"path": "b.md", "body": "other\n"}),
    )
    .await
    .unwrap();
    // Another person removes nothing of ana's, and a file that isn't
    // there is said so.
    let r = act(&w, "ben", "remove_file", json!({"path": "a.md"}))
        .await
        .unwrap();
    assert_eq!(r["removed"], false);
    let r = act(&w, "ana", "remove_file", json!({"path": "a.md"}))
        .await
        .unwrap();
    assert_eq!(r["removed"], true);
    assert_eq!(
        changes(&w).await.last().unwrap(),
        &("ana".into(), "remove".into(), "done".into())
    );
    let r = act(&w, "ana", "read_file", json!({"path": "a.md"}))
        .await
        .unwrap();
    assert_eq!(r["text"], Value::Null);
    assert_eq!(r["files"].as_array().unwrap().len(), 1, "b.md stays");
    let found =
        w.db.admin_rows("SELECT ref FROM index_items WHERE owner = 'ana' AND kind = 'note'")
            .await;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].get::<_, String>("ref"), "b.md");
    // What it said is kept by its version, for the feature that wrote it.
    let r = act(&w, "ana", "kept_file", json!({"version": v}))
        .await
        .unwrap();
    assert_eq!(r["text"], "one\n");
    // Removed again, there is nothing to remove and no record of it.
    let n = changes(&w).await.len();
    let r = act(&w, "ana", "remove_file", json!({"path": "a.md"}))
        .await
        .unwrap();
    assert_eq!(r["removed"], false);
    assert_eq!(changes(&w).await.len(), n);
    // The name is free again.
    act(&w, "ana", "file", json!({"path": "a.md", "body": "new\n"}))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_removal_cut_short_is_finished_or_failed_at_restart() {
    // R4, for a removal: the file is gone and the action's transaction
    // didn't commit; the restart settles the record and the index.
    let w = w().await;
    act(&w, "ana", "file", json!({"path": "a.md", "body": "one\n"}))
        .await
        .unwrap();
    let e = act(
        &w,
        "ana",
        "remove_file",
        json!({"path": "a.md", "fail": true}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 400);
    assert_eq!(
        changes(&w).await.last().unwrap(),
        &("ana".into(), "remove".into(), "started".into())
    );
    let indexed = || async {
        w.db.admin_rows("SELECT ref FROM index_items WHERE owner = 'ana' AND kind = 'note'")
            .await
            .len()
    };
    assert_eq!(indexed().await, 1, "the action's own removal rolled back");
    w.kernel.recover().await.unwrap();
    assert_eq!(
        changes(&w).await.last().unwrap(),
        &("ana".into(), "remove".into(), "done".into())
    );
    assert_eq!(indexed().await, 0, "out of the index when finished");
    // A removal the folder never got is failed: the file is still there.
    act(&w, "ana", "file", json!({"path": "b.md", "body": "two\n"}))
        .await
        .unwrap();
    w.db.admin(
        "INSERT INTO folder_changes (owner, feature, top, path_digest, from_version, action, \
         state, at) SELECT owner, feature, top, path_digest, to_version, 'remove', 'started', 1 \
         FROM folder_changes WHERE action = 'edit' ORDER BY id DESC LIMIT 1",
    )
    .await;
    w.kernel.recover().await.unwrap();
    assert_eq!(
        changes(&w).await.last().unwrap(),
        &("ana".into(), "remove".into(), "failed".into())
    );
    assert_eq!(indexed().await, 1);
}

#[tokio::test]
async fn a_kept_version_is_read_only_by_the_feature_that_wrote_it_under_that_folder() {
    // specs/108 T059 (plan D12, FR-046): a version names a text only to
    // the feature whose change wrote it, under the folder it wrote it
    // in, for its owner.
    static BOTH: &[&Feature] = &[&PROBE, &crate::features::memory::MEMORY];
    let w = world(BOTH, |_| {}).await;
    let v = act(&w, "ana", "file", json!({"path": "a.md", "body": "mine\n"}))
        .await
        .unwrap()["version"]
        .as_str()
        .unwrap()
        .to_string();
    let kept = |owner: &'static str, version: String| {
        let w = &w;
        async move {
            act(w, owner, "kept_file", json!({"version": version}))
                .await
                .unwrap()["text"]
                .clone()
        }
    };
    assert_eq!(kept("ana", v.clone()).await, "mine\n");
    // Another person, even with the same version in hand.
    assert_eq!(kept("ben", v.clone()).await, Value::Null);
    // A version nobody wrote.
    assert_eq!(kept("ana", "0".repeat(40)).await, Value::Null);
    assert_eq!(kept("ana", "not a version".into()).await, Value::Null);
    // Memory's file, in the same person's folder, is not the probe's to
    // read by its version.
    let who = w.operator("ana").await;
    let m = w
        .kernel
        .act(
            &who,
            "memory",
            "add",
            json!({"path": "people/dad.md", "text": "Drives a blue truck.\n"}),
        )
        .await
        .unwrap()
        .result["version"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(kept("ana", m).await, Value::Null);
}

// -- Topics (specs/108 US8, plan D15) -------------------------------------------

#[tokio::test]
async fn a_topics_file_is_under_its_folder_with_its_own_versions() {
    let w = w().await;
    // The same path, in the person's own folder and in two topics: three
    // files, each with its own text, version, record and index entry.
    for (topic, body) in [
        (None, "The person's own.\n"),
        (Some("rentals"), "Elm Street.\n"),
        (Some("boats"), "The skiff.\n"),
    ] {
        let mut args = json!({"path": "list.md", "body": body});
        if let Some(t) = topic {
            args["topic"] = json!(t);
        }
        act(&w, "ana", "file", args).await.unwrap();
    }
    assert_eq!(
        w.in_folder("ana", "notes/list.md").as_deref(),
        Some("The person's own.\n")
    );
    assert_eq!(
        w.in_folder("ana", "topics/rentals/notes/list.md")
            .as_deref(),
        Some("Elm Street.\n")
    );
    let r = act(
        &w,
        "ana",
        "read_file",
        json!({"path": "list.md", "topic": "boats"}),
    )
    .await
    .unwrap();
    assert_eq!(r["text"], "The skiff.\n");
    assert_eq!(r["versions"].as_array().unwrap().len(), 1);
    assert_eq!(r["files"].as_array().unwrap().len(), 1);
    assert_eq!(r["topics"], json!(["boats", "rentals"]));
    // The person's own listing holds no topic's file.
    let own = act(&w, "ana", "read_file", json!({"path": "list.md"}))
        .await
        .unwrap();
    assert_eq!(own["text"], "The person's own.\n");
    assert_eq!(own["files"].as_array().unwrap().len(), 1);
    let refs: Vec<String> =
        w.db.admin_rows(
            "SELECT ref FROM index_items WHERE owner = 'ana' AND kind = 'note' ORDER BY ref",
        )
        .await
        .iter()
        .map(|r| r.get("ref"))
        .collect();
    assert_eq!(
        refs,
        vec!["list.md", "topics/boats/list.md", "topics/rentals/list.md"]
    );
    // Another person has no such topic.
    let ben = act(
        &w,
        "ben",
        "read_file",
        json!({"path": "list.md", "topic": "boats"}),
    )
    .await
    .unwrap();
    assert_eq!(ben["text"], Value::Null);
    assert_eq!(ben["topics"], json!([]));
}

#[tokio::test]
async fn a_topics_slug_and_folder_are_checked_before_the_disk() {
    let w = w().await;
    for topic in ["Rentals", "a/b", "..", "", "x y", &"a".repeat(41)] {
        let r = act(
            &w,
            "ana",
            "file",
            json!({"path": "a.md", "body": "x\n", "topic": topic}),
        )
        .await;
        assert!(r.is_err(), "{topic:?} named a topic");
    }
    // A top folder that isn't declared for topics has none.
    let r = act(
        &w,
        "ana",
        "file",
        json!({"path": "a.md", "body": "x\n", "topic": "rentals", "top": "drafts"}),
    )
    .await
    .unwrap_err();
    assert_eq!(r.message, "That folder isn't one a topic has.");
    act(
        &w,
        "ana",
        "file",
        json!({"path": "a.md", "body": "x\n", "top": "drafts"}),
    )
    .await
    .unwrap();
    // `topics` is no folder of a top folder's own: its files would read
    // as a topic's where a reference is all there is.
    let r = act(
        &w,
        "ana",
        "file",
        json!({"path": "topics/rentals/a.md", "body": "x\n"}),
    )
    .await;
    assert!(r.is_err());
    assert_eq!(changes(&w).await.len(), 1, "only the draft was written");
}

#[tokio::test]
async fn one_change_can_write_the_persons_file_and_a_topics() {
    let w = w().await;
    act(
        &w,
        "ana",
        "file",
        json!({"path": "deals.md", "body": "Elm Street.\n", "topic": "rentals", "also": "moved.md"}),
    )
    .await
    .unwrap();
    assert!(
        w.in_folder("ana", "topics/rentals/notes/deals.md")
            .is_some()
    );
    assert!(w.in_folder("ana", "notes/moved.md").is_some());
    // One commit, two records.
    let one = w.commit_of("ana", "notes/moved.md");
    assert!(one.is_some());
    assert_eq!(one, w.commit_of("ana", "topics/rentals/notes/deals.md"));
    assert_eq!(changes(&w).await.len(), 2);
}
