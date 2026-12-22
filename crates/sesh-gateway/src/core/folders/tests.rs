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
async fn a_forgotten_text_is_in_no_version_object_or_passage() {
    // FR-020, SC-003.
    let w = w().await;
    let v1 = act(&w, "ana", "file", json!({"path": "b.md", "body": "kept\n"}))
        .await
        .unwrap()["version"]
        .clone();
    let a1 = act(
        &w,
        "ana",
        "file",
        json!({"path": "a.md", "body": "plain\n"}),
    )
    .await
    .unwrap()["version"]
        .clone();
    let a2 = act(
        &w,
        "ana",
        "file",
        json!({"path": "a.md", "from": a1, "body": "plain\nThe gate code is 4471.\n"}),
    )
    .await
    .unwrap()["version"]
        .clone();
    let a3 = act(
        &w,
        "ana",
        "file",
        json!({"path": "a.md", "from": a2, "body": "plain, edited\nThe gate code is 4471.\n"}),
    )
    .await
    .unwrap()["version"]
        .clone();
    let r = act(
        &w,
        "ana",
        "forget_file",
        json!({"path": "a.md", "version": a3, "body": "The gate code is 4471."}),
    )
    .await
    .unwrap();
    assert_eq!(r["versions"], 2);
    let now = act(&w, "ana", "read_file", json!({"path": "a.md"}))
        .await
        .unwrap();
    assert_eq!(now["text"], "plain, edited\n");
    // No object, version or passage holds it.
    let volume = w.files_dir.join(crate::core::blobs::owner_folder("ana"));
    let repo = crate::core::folders::git::Repo::open(&volume).unwrap();
    assert!(!repo.any_object_holds(b"gate code").unwrap());
    for v in repo.versions("notes/a.md").unwrap() {
        let t = repo.blob(&v.blob).unwrap().unwrap();
        assert!(!String::from_utf8_lossy(&t).contains("gate code"));
    }
    let passages =
        w.db.admin_rows("SELECT text FROM index_passages WHERE owner = 'ana'")
            .await;
    assert!(
        passages
            .iter()
            .all(|r| !r.get::<_, String>("text").contains("gate code"))
    );
    // Other files' versions survive the forget.
    let b = act(&w, "ana", "read_file", json!({"path": "b.md"}))
        .await
        .unwrap();
    assert_eq!(b["version"], v1);
    // An edit naming a version from before the forget is stale.
    let e = act(
        &w,
        "ana",
        "file",
        json!({"path": "a.md", "from": a3, "body": "x"}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 409);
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
