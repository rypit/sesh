//! The folder store's core tier (specs/119 T012 to T016): through the
//! kernel, on a test feature's place (`pad/`), with a real Postgres and
//! a real repository on a temporary disk.

use super::{Cut, Kind, Write};
use crate::cx::{Cx, Outcome, Refusal, RunId};
use crate::declare::{
    Action, Ask, Change, Does, Feature, InStep, Keeps, Kind as IndexKind, Offers, Place, Print,
    Surfaces, ToolIn, Words,
};
use crate::index::Put;
use crate::kernel::Refused;
use crate::testing::probe::PROBE;
use crate::testing::world::{A1, START, World, world};
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

const BOTH: Surfaces = Surfaces {
    tool: Some(ToolIn::AnyRun),
    command: Some(Print::Json),
};

const fn changes(done: &'static str) -> Does {
    Does::Change(Change {
        scope: &[],
        ask: Ask::Never,
        standing: false,
        repeat_safe: false,
        confirms: true,
        done: Words::new(done),
        check: None,
        counts: true,
        in_step: InStep::Bound,
    })
}

/// A feature with one place, `pad/`, and one searchable kind: each file
/// it writes or is told of is one index item, its path the reference.
static PAD: Feature = Feature {
    id: "pad",
    about: &Words::new("Files the folder store's tests keep."),
    offers: Offers {
        actions: &[
            Action {
                id: "file",
                about: Words::new("Writes a file."),
                does: changes("filed"),
                surfaces: BOTH,
                run: crate::typed!(file),
            },
            Action {
                id: "add",
                about: Words::new("Adds a line to a file."),
                does: changes("added"),
                surfaces: BOTH,
                run: crate::typed!(add),
            },
            Action {
                id: "pair",
                about: Words::new("Writes two files as one change."),
                does: changes("filed"),
                surfaces: BOTH,
                run: crate::typed!(pair),
            },
            Action {
                id: "back",
                about: Words::new("Puts a version back."),
                does: changes("put back"),
                surfaces: BOTH,
                run: crate::typed!(back),
            },
            Action {
                id: "drop",
                about: Words::new("Removes a file."),
                does: changes("removed"),
                surfaces: BOTH,
                run: crate::typed!(drop_file),
            },
            Action {
                id: "shift",
                about: Words::new("Moves a directory."),
                does: changes("moved"),
                surfaces: BOTH,
                run: crate::typed!(shift),
            },
            Action {
                id: "look",
                about: Words::new("Reads a file, its place and its history."),
                does: Does::Read,
                surfaces: BOTH,
                run: crate::typed!(look),
            },
            Action {
                id: "old",
                about: Words::new("Reads a version."),
                does: Does::Read,
                surfaces: BOTH,
                run: crate::typed!(old),
            },
        ],
        ..Offers::NONE
    },
    keeps: Keeps {
        searchable: &[IndexKind {
            id: "pad",
            ttl: None,
            read: None,
            group: None,
            about: None,
        }],
        folder: &[Place {
            at: "pad/",
            label: Words::new("Pad"),
            edit: Some("file"),
            card: None,
            changed: Some(told),
        }],
        ..Keeps::NONE
    },
    ..Feature::NONE
};

/// A feature with no place: `cx.folder()` refuses it.
static BARE: Feature = Feature {
    id: "bare",
    about: &Words::new("A feature that declares no place."),
    offers: Offers {
        actions: &[Action {
            id: "peek",
            about: Words::new("Tries the folder."),
            does: Does::Read,
            surfaces: BOTH,
            run: crate::typed!(peek),
        }],
        ..Offers::NONE
    },
    ..Feature::NONE
};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct File {
    #[schemars(length(min = 0, max = 300))]
    path: String,
    #[schemars(length(min = 0, max = 300000))]
    body: String,
    #[serde(default)]
    from: Option<String>,
    /// Refuse after the write.
    #[serde(default)]
    fail: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Pair {
    a: String,
    b: String,
    body: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Back {
    path: String,
    version: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct OnePath {
    #[schemars(length(min = 0, max = 300))]
    path: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Shift {
    from: String,
    to: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Old {
    version: String,
}

async fn index(cx: &Cx<'_>, path: &str, text: Option<&str>) -> Result<(), Refusal> {
    match text {
        Some(t) => {
            cx.index
                .put(Put {
                    kind: "pad",
                    r#ref: path,
                    title: "",
                    fields: json!({}),
                    body: t,
                    ttl: None,
                })
                .await
        }
        None => cx.index.remove("pad", path).await.map(|_| ()),
    }
}

fn file<'a>(cx: &'a mut Cx<'_>, a: File) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let v = cx
            .folder()?
            .write(
                Kind::Changed,
                &[Write {
                    path: &a.path,
                    text: &a.body,
                    from: a.from.as_deref(),
                }],
            )
            .await?;
        if a.fail {
            // Refuses after the disk was written: the action's
            // transaction rolls back and the started row is left.
            return Err(Refusal::Invalid(Words::new("The file was not kept.")));
        }
        index(cx, &a.path, Some(&a.body)).await?;
        Ok(Outcome::result(json!({ "version": v[0] })))
    })
}

fn add<'a>(cx: &'a mut Cx<'_>, a: File) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let line = a.body.clone();
        let stamp = cx.folder()?.stamp();
        let v = cx
            .folder()?
            .update(&a.path, Kind::Changed, move |was| {
                Ok(Some(format!("{}{line} ({stamp})\n", was.unwrap_or(""))))
            })
            .await?;
        Ok(Outcome::result(json!({ "version": v })))
    })
}

fn pair<'a>(cx: &'a mut Cx<'_>, a: Pair) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let v = cx
            .folder()?
            .write(
                Kind::Made,
                &[
                    Write {
                        path: &a.a,
                        text: &a.body,
                        from: None,
                    },
                    Write {
                        path: &a.b,
                        text: &a.body,
                        from: None,
                    },
                ],
            )
            .await?;
        Ok(Outcome::result(json!({ "versions": v })))
    })
}

fn back<'a>(cx: &'a mut Cx<'_>, a: Back) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let v = cx.folder()?.put_back(&a.path, &a.version).await?;
        Ok(Outcome::result(json!({ "version": v })))
    })
}

fn drop_file<'a>(cx: &'a mut Cx<'_>, a: OnePath) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let gone = cx.folder()?.remove(&a.path).await?;
        index(cx, &a.path, None).await?;
        Ok(Outcome::result(json!({ "removed": gone })))
    })
}

fn shift<'a>(cx: &'a mut Cx<'_>, a: Shift) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let n = cx.folder()?.move_to(&a.from, &a.to).await?;
        Ok(Outcome::result(json!({ "moved": n })))
    })
}

fn look<'a>(cx: &'a mut Cx<'_>, a: OnePath) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let folder = cx.folder()?;
        let t = folder.read(&a.path).await?;
        let files: Vec<Value> = folder
            .list("pad/")
            .await?
            .into_iter()
            .map(|l| json!([l.path, l.size, l.at]))
            .collect();
        let history: Vec<Value> = folder
            .history(&a.path, 50)
            .await?
            .into_iter()
            .map(|w| json!({"kind": w.kind, "from": w.from_where, "before": w.before, "after": w.after, "at": w.at}))
            .collect();
        Ok(Outcome::result(json!({
            "text": t.as_ref().map(|t| t.text.clone()),
            "version": t.map(|t| t.version),
            "files": files,
            "history": history,
        })))
    })
}

fn old<'a>(cx: &'a mut Cx<'_>, a: Old) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let t = cx.folder()?.kept(&a.version).await?;
        Ok(Outcome::result(json!({ "text": t })))
    })
}

fn peek<'a>(
    cx: &'a mut Cx<'_>,
    _: crate::input::NoArgs,
) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        cx.folder()?;
        Ok(Outcome::result(json!({})))
    })
}

/// `Place::changed`: each file it is told of is read as it stands and
/// put in the index, or taken out if it is gone.
fn told<'a>(cx: &'a mut Cx<'_>, paths: Vec<String>) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        for p in paths {
            let t = cx.folder()?.read(&p).await?;
            index(cx, &p, t.as_ref().map(|t| t.text.as_str())).await?;
        }
        Ok(())
    })
}

static REG: &[&Feature] = &[&PAD, &BARE, &PROBE];

fn own(name: &str) -> crate::cx::Owner {
    crate::cx::Owner(name.into())
}

async fn w() -> World {
    world(REG, |_| {}).await
}

async fn act(w: &World, owner: &str, action: &str, args: Value) -> Result<Value, Refused> {
    let who = w.operator(owner).await;
    w.kernel
        .act(&who, "pad", action, args)
        .await
        .map(|o| o.result)
}

async fn put(w: &World, owner: &str, path: &str, body: &str, from: Option<&str>) -> String {
    let mut args = json!({"path": path, "body": body});
    if let Some(f) = from {
        args["from"] = json!(f);
    }
    act(w, owner, "file", args).await.unwrap()["version"]
        .as_str()
        .unwrap()
        .to_string()
}

async fn look_at(w: &World, owner: &str, path: &str) -> Value {
    act(w, owner, "look", json!({ "path": path }))
        .await
        .unwrap()
}

/// Each change row: owner, kind, origin, state.
async fn rows(w: &World) -> Vec<(String, String, String, String)> {
    w.db.admin_rows("SELECT owner, kind, origin, state FROM folder_changes ORDER BY id")
        .await
        .iter()
        .map(|r| {
            (
                r.get("owner"),
                r.get("kind"),
                r.get("origin"),
                r.get("state"),
            )
        })
        .collect()
}

fn row(owner: &str, kind: &str, origin: &str, state: &str) -> (String, String, String, String) {
    (owner.into(), kind.into(), origin.into(), state.into())
}

async fn indexed(w: &World, owner: &str) -> Vec<String> {
    w.db.admin_rows(&format!(
        "SELECT ref FROM index_items WHERE owner = '{owner}' AND kind = 'pad' ORDER BY ref"
    ))
    .await
    .iter()
    .map(|r| r.get("ref"))
    .collect()
}

/// Every commit's message in `owner`'s folder, newest first, read with
/// the store's own module.
fn messages(w: &World, owner: &str, path: &str) -> Vec<String> {
    super::git::Repo::open(&w.folder_of(owner))
        .unwrap()
        .versions(path)
        .unwrap()
        .into_iter()
        .map(|v| v.message)
        .collect()
}

fn tip_files(w: &World, owner: &str) -> Vec<String> {
    super::git::Repo::open(&w.folder_of(owner))
        .unwrap()
        .files()
        .unwrap()
        .into_keys()
        .collect()
}

#[tokio::test]
async fn a_change_is_recorded_before_the_disk_and_settled_after() {
    // T012: a started row, the file, one commit, the row settled.
    let w = w().await;
    let v = put(&w, "ana", "pad/dad.md", "Drives a blue truck.\n", None).await;
    assert_eq!(v.len(), 40);
    assert_eq!(
        rows(&w).await,
        vec![row("ana", "made", "operator", "settled")]
    );
    // The file is a plain file in the person's own directory.
    let on_disk = std::fs::read_to_string(w.folder_of("ana").join("pad/dad.md")).unwrap();
    assert_eq!(on_disk, "Drives a blue truck.\n");
    assert!(!w.folder_of("ben").exists(), "nobody else's folder is made");
    // The record holds a digest and versions, never the path or text.
    let j: String =
        w.db.admin_rows("SELECT row_to_json(f)::text AS j FROM folder_changes f")
            .await[0]
            .get("j");
    assert!(
        !j.contains("dad") && !j.contains("truck") && !j.contains("pad/"),
        "{j}"
    );
    assert!(j.contains(&v) && j.contains(&super::paths::digest("pad/dad.md")));
    // The commit's message is fixed words.
    assert_eq!(
        messages(&w, "ana", "pad/dad.md"),
        vec!["changed, from operator"]
    );
    // Read back, listed and in its history.
    let r = look_at(&w, "ana", "pad/dad.md").await;
    assert_eq!(r["text"], "Drives a blue truck.\n");
    assert_eq!(r["version"], v.as_str());
    assert_eq!(r["files"], json!([["pad/dad.md", 21, START]]));
    assert_eq!(
        r["history"],
        json!([{"kind": "made", "from": "operator", "before": null, "after": v, "at": START}])
    );
    assert_eq!(indexed(&w, "ana").await, vec!["pad/dad.md"]);
}

#[tokio::test]
async fn unchanged_text_writes_nothing() {
    let w = w().await;
    let v = put(&w, "ana", "pad/a.md", "one\n", None).await;
    let again = put(&w, "ana", "pad/a.md", "one\n", Some(&v)).await;
    assert_eq!(again, v);
    assert_eq!(rows(&w).await.len(), 1, "no record for a change of nothing");
    assert_eq!(messages(&w, "ana", "pad/a.md").len(), 1);
}

#[tokio::test]
async fn a_stale_version_or_a_new_file_that_exists_is_refused_and_nothing_changes() {
    let w = w().await;
    let v1 = put(&w, "ana", "pad/a.md", "one\n", None).await;
    put(&w, "ana", "pad/a.md", "two\n", Some(&v1)).await;
    let e = act(
        &w,
        "ana",
        "file",
        json!({"path": "pad/a.md", "from": v1, "body": "three\n"}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 409, "{}", e.message);
    assert!(
        e.message.contains("changed since it was read"),
        "{}",
        e.message
    );
    let e = act(&w, "ana", "file", json!({"path": "pad/a.md", "body": "x"}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 409, "a new file over one that exists");
    let e = act(
        &w,
        "ana",
        "file",
        json!({"path": "pad/none.md", "from": v1, "body": "x"}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 404, "a version of a file that isn't there");
    assert_eq!(look_at(&w, "ana", "pad/a.md").await["text"], "two\n");
    assert_eq!(rows(&w).await.len(), 2, "no record for a refused change");
}

#[tokio::test]
async fn every_spelling_of_another_place_is_refused_and_nothing_is_read() {
    // FR-002, contracts/folder.md "Tests that must exist".
    let w = w().await;
    put(&w, "ana", "pad/dad.md", "ana's\n", None).await;
    put(&w, "ben", "pad/own.md", "ben's\n", None).await;
    // Another owner's path names nothing of theirs.
    let r = look_at(&w, "ben", "pad/dad.md").await;
    assert_eq!(r["text"], Value::Null);
    assert_eq!(r["history"], json!([]));
    assert_eq!(r["files"].as_array().unwrap().len(), 1);
    let ana = crate::blobs::owner_folder("ana");
    for bad in [
        "../pad/dad.md".to_string(),
        format!("../{ana}/pad/dad.md"),
        format!("pad/../../{ana}/pad/dad.md"),
        format!("/{ana}/pad/dad.md"),
        "pad%2f..%2f..%2fx.md".to_string(),
        "pad/.git/config".to_string(),
        ".git/config".to_string(),
        ".git/HEAD".to_string(),
        "pad/a\0.md".to_string(),
        String::new(),
    ] {
        for action in ["look", "drop"] {
            let e = act(&w, "ben", action, json!({ "path": bad }))
                .await
                .unwrap_err();
            assert_eq!(e.status, 400, "{action} {bad:?}: {}", e.message);
            assert!(!e.message.contains("ana's"));
        }
        let e = act(&w, "ben", "file", json!({"path": bad, "body": "x"}))
            .await
            .unwrap_err();
        assert_eq!(e.status, 400, "file {bad:?}");
    }
    // A place the feature didn't declare, though the path is well made.
    for other in ["memory/MEMORY.md", "other/x.md", "padx/x.md", "x.md"] {
        let e = act(&w, "ben", "look", json!({ "path": other }))
            .await
            .unwrap_err();
        assert_eq!(e.status, 400, "{other}");
        assert!(
            e.message.contains("isn't one this can reach"),
            "{}",
            e.message
        );
    }
    // A link planted in ben's folder to ana's file is not followed.
    #[cfg(unix)]
    {
        let target = w.folder_of("ana").join("pad/dad.md");
        std::os::unix::fs::symlink(&target, w.folder_of("ben").join("pad/link.md")).unwrap();
        std::os::unix::fs::symlink(
            w.folder_of("ana").join("pad"),
            w.folder_of("ben").join("pad/dir"),
        )
        .unwrap();
        for path in ["pad/link.md", "pad/dir/dad.md"] {
            let e = act(&w, "ben", "look", json!({ "path": path }))
                .await
                .unwrap_err();
            assert_eq!(e.status, 400, "{path}: {}", e.message);
            let e = act(&w, "ben", "file", json!({"path": path, "body": "over"}))
                .await
                .unwrap_err();
            assert_eq!(e.status, 400, "{path}");
        }
        // Nor listed, nor taken in by the check.
        assert_eq!(
            look_at(&w, "ben", "pad/own.md").await["files"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(w.kernel.folder_check(&own("ben")).await.unwrap(), 0);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "ana's\n");
    }
    // A feature that declares no place has no folder.
    let who = w.operator("ana").await;
    let e = w
        .kernel
        .act(&who, "bare", "peek", json!({}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 400);
    assert!(
        e.message.contains("isn't one this can reach"),
        "{}",
        e.message
    );
}

#[tokio::test]
async fn two_writers_at_once_both_land() {
    // FR-006: one change at a time in a folder; nothing is lost.
    let w = w().await;
    let (op, agent) = (w.operator("ana").await, w.agent("a1", 1));
    let (a, b) = tokio::join!(
        w.kernel.act(
            &op,
            "pad",
            "add",
            json!({"path": "pad/log.md", "body": "from the operator"})
        ),
        w.kernel.act(
            &agent,
            "pad",
            "add",
            json!({"path": "pad/log.md", "body": "from the agent"})
        ),
    );
    a.unwrap();
    b.unwrap();
    let text = look_at(&w, "ana", "pad/log.md").await["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(text.contains("from the operator (operator)\n"), "{text}");
    assert!(text.contains("from the agent (chat)\n"), "{text}");
    assert_eq!(text.lines().count(), 2);
    let made = rows(&w).await;
    assert_eq!(made.len(), 2);
    assert!(made.iter().all(|r| r.3 == "settled"));
    let mut said = messages(&w, "ana", "pad/log.md");
    said.sort();
    assert_eq!(said, vec!["changed, from chat", "changed, from operator"]);
    // The agent's row names the agent and its run; the origin was never
    // an argument's.
    let r = &w
        .db
        .admin_rows("SELECT agent::text AS agent, run FROM folder_changes WHERE origin = 'chat'")
        .await[0];
    assert_eq!(r.get::<_, String>("agent"), A1);
    assert!(r.get::<_, Option<i64>>("run").is_some());
}

#[tokio::test]
async fn a_background_runs_change_says_its_source() {
    // D6: the words a run's source declares, from the run's record.
    let w = w().await;
    w.db.admin(&format!(
        "INSERT INTO runs (id, owner, agent, started_by, feature, source, state, queued_at, started_at) \
         OVERRIDING SYSTEM VALUE VALUES (5000, 'ana', '{A1}', 'source', 'probe', 'p1', 'running', {START}, {START})"
    ))
    .await;
    let agent = w.agent_in("a1", RunId(5000));
    w.kernel
        .act(
            &agent,
            "pad",
            "add",
            json!({"path": "pad/log.md", "body": "checked"}),
        )
        .await
        .unwrap();
    assert_eq!(
        look_at(&w, "ana", "pad/log.md").await["text"],
        "checked (your probe)\n"
    );
    assert_eq!(
        messages(&w, "ana", "pad/log.md"),
        vec!["changed, from your probe"]
    );
    let r = &w
        .db
        .admin_rows("SELECT origin, source, run FROM folder_changes")
        .await[0];
    assert_eq!(r.get::<_, String>("origin"), "run");
    assert_eq!(
        r.get::<_, Option<String>>("source").as_deref(),
        Some("Your probe")
    );
    assert_eq!(r.get::<_, Option<i64>>("run"), Some(5000));
    assert_eq!(
        look_at(&w, "ana", "pad/log.md").await["history"][0]["from"],
        "your probe"
    );
}

#[tokio::test]
async fn several_files_in_one_write_are_one_commit() {
    let w = w().await;
    act(
        &w,
        "ana",
        "pair",
        json!({"a": "pad/x/one.md", "b": "pad/x/two.md", "body": "same\n"}),
    )
    .await
    .unwrap();
    let commits: Vec<String> =
        w.db.admin_rows("SELECT commit FROM folder_changes ORDER BY id")
            .await
            .iter()
            .map(|r| r.get("commit"))
            .collect();
    assert_eq!(commits.len(), 2);
    assert_eq!(commits[0], commits[1], "one commit holds both");
    let repo = super::git::Repo::open(&w.folder_of("ana")).unwrap();
    assert_eq!(repo.tip().unwrap().as_deref(), Some(commits[0].as_str()));
    assert_eq!(tip_files(&w, "ana"), vec!["pad/x/one.md", "pad/x/two.md"]);
}

#[tokio::test]
async fn a_write_cut_off_is_finished_or_failed_by_what_the_folder_holds() {
    // T012, FR-006: after the started row, after the file and after the
    // commit; the file is whole each time.
    let w = w().await;
    let ana = own("ana");
    let v0 = put(&w, "ana", "pad/a.md", "zero\n", None).await;
    let file = w.folder_of("ana").join("pad/a.md");

    // After the started row: nothing reached the disk; the row fails.
    w.kernel.seams.folders.cut_next(Some(Cut::AfterStarted));
    let e = act(
        &w,
        "ana",
        "file",
        json!({"path": "pad/a.md", "from": v0, "body": "one\n"}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 503, "{}", e.message);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "zero\n");
    assert_eq!(
        rows(&w).await[1],
        row("ana", "changed", "operator", "started")
    );
    w.kernel.folder_check(&ana).await.unwrap();
    assert_eq!(
        rows(&w).await[1],
        row("ana", "changed", "operator", "failed")
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "zero\n");
    assert_eq!(messages(&w, "ana", "pad/a.md").len(), 1);

    // After the file: the disk holds the new text and the history does
    // not; recovery writes the commit, settles and tells the feature.
    w.kernel.seams.folders.cut_next(Some(Cut::AfterFile));
    act(
        &w,
        "ana",
        "file",
        json!({"path": "pad/a.md", "from": v0, "body": "one\n"}),
    )
    .await
    .unwrap_err();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "one\n");
    assert_eq!(messages(&w, "ana", "pad/a.md").len(), 1, "no commit yet");
    assert_eq!(rows(&w).await[2].3, "started");
    w.kernel.folder_check(&ana).await.unwrap();
    assert_eq!(
        rows(&w).await[2],
        row("ana", "changed", "operator", "settled")
    );
    assert_eq!(
        messages(&w, "ana", "pad/a.md"),
        vec!["changed, from operator", "changed, from operator"],
        "the commit says where the change came from, not that it was recovered"
    );
    let r = look_at(&w, "ana", "pad/a.md").await;
    assert_eq!(r["text"], "one\n");
    assert_eq!(r["history"].as_array().unwrap().len(), 2);
    let v1 = r["version"].as_str().unwrap().to_string();
    // Search followed: the feature was told and read the file again.
    let body: String =
        w.db.admin_rows(
            "SELECT p.text FROM index_passages p JOIN index_items i ON i.id = p.item \
             WHERE i.ref = 'pad/a.md'",
        )
        .await[0]
            .get("text");
    assert_eq!(body.trim(), "one");

    // After the commit: only the row is left to settle.
    w.kernel.seams.folders.cut_next(Some(Cut::AfterCommit));
    act(
        &w,
        "ana",
        "file",
        json!({"path": "pad/a.md", "from": v1, "body": "two\n"}),
    )
    .await
    .unwrap_err();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "two\n");
    assert_eq!(messages(&w, "ana", "pad/a.md").len(), 3);
    assert_eq!(rows(&w).await[3].3, "started");
    // The next change to the folder finishes it first.
    put(&w, "ana", "pad/b.md", "other\n", None).await;
    let all = rows(&w).await;
    assert_eq!(all[3], row("ana", "changed", "operator", "settled"));
    assert_eq!(all[4], row("ana", "made", "operator", "settled"));
    assert_eq!(messages(&w, "ana", "pad/a.md").len(), 3, "no second commit");
    assert_eq!(
        look_at(&w, "ana", "pad/a.md").await["history"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    // Nothing is left beside the files.
    let left: Vec<String> = std::fs::read_dir(w.folder_of("ana").join("pad"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(left.iter().all(|n| !n.starts_with('.')), "{left:?}");
}

#[tokio::test]
async fn a_refused_action_after_the_write_stands_and_is_finished_later() {
    // Research R3, "the disk wins": the file was written and the
    // action's transaction did not commit.
    let w = w().await;
    let e = act(
        &w,
        "ana",
        "file",
        json!({"path": "pad/a.md", "body": "kept\n", "fail": true}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 400);
    assert_eq!(
        rows(&w).await,
        vec![row("ana", "made", "operator", "started")]
    );
    assert!(
        indexed(&w, "ana").await.is_empty(),
        "its index write rolled back"
    );
    assert_eq!(
        w.kernel.folders_check().await,
        0,
        "nothing came from outside"
    );
    assert_eq!(
        rows(&w).await,
        vec![row("ana", "made", "operator", "settled")]
    );
    assert_eq!(look_at(&w, "ana", "pad/a.md").await["text"], "kept\n");
    assert_eq!(
        indexed(&w, "ana").await,
        vec!["pad/a.md"],
        "search followed"
    );
}

#[tokio::test]
async fn a_files_history_shows_each_change_and_a_version_can_be_put_back() {
    // T014, FR-005.
    let w = w().await;
    let mut versions = vec![];
    let mut from: Option<String> = None;
    for (i, text) in ["one\n", "two\n", "three\n", "four\n", "five\n"]
        .iter()
        .enumerate()
    {
        w.clock.set(START + 60 * i as i64);
        let v = put(&w, "ana", "pad/a.md", text, from.as_deref()).await;
        versions.push(v.clone());
        from = Some(v);
    }
    let h = look_at(&w, "ana", "pad/a.md").await["history"].clone();
    let h = h.as_array().unwrap();
    assert_eq!(h.len(), 5);
    assert_eq!(h[0]["after"], versions[4].as_str(), "newest first");
    assert_eq!(h[0]["before"], versions[3].as_str());
    assert_eq!(h[0]["at"], START + 240);
    assert_eq!(h[0]["kind"], "changed");
    assert_eq!(h[4]["kind"], "made");
    assert_eq!(h[4]["before"], Value::Null);
    assert!(h.iter().all(|c| c["from"] == "operator"));
    // A version's text, from git.
    let t = act(&w, "ana", "old", json!({ "version": versions[1] }))
        .await
        .unwrap();
    assert_eq!(t["text"], "two\n");
    // Another person's version, and one nobody wrote, are not theirs.
    let t = act(&w, "ben", "old", json!({ "version": versions[1] }))
        .await
        .unwrap();
    assert_eq!(t["text"], Value::Null);
    let t = act(&w, "ana", "old", json!({ "version": "0".repeat(40) }))
        .await
        .unwrap();
    assert_eq!(t["text"], Value::Null);
    // Put back: itself a change; nothing is rewritten or pruned.
    w.clock.set(START + 600);
    act(
        &w,
        "ana",
        "back",
        json!({"path": "pad/a.md", "version": versions[1]}),
    )
    .await
    .unwrap();
    let r = look_at(&w, "ana", "pad/a.md").await;
    assert_eq!(r["text"], "two\n");
    let h = r["history"].as_array().unwrap();
    assert_eq!(h.len(), 6);
    assert_eq!(h[0]["kind"], "put_back");
    assert_eq!(h[0]["before"], versions[4].as_str());
    assert_eq!(h[0]["after"], versions[1].as_str());
    let said = messages(&w, "ana", "pad/a.md");
    assert_eq!(said.len(), 6);
    assert_eq!(said[0], "put back, from operator");
    // A version that was never this file's is refused.
    put(&w, "ana", "pad/b.md", "b's\n", None).await;
    let b = look_at(&w, "ana", "pad/b.md").await["version"]
        .as_str()
        .unwrap()
        .to_string();
    let e = act(&w, "ana", "back", json!({"path": "pad/a.md", "version": b}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 400);
}

#[tokio::test]
async fn a_file_changed_outside_sesh_is_taken_in_as_its_own_change() {
    // T015, FR-020.
    let w = w().await;
    let ana = own("ana");
    let v0 = put(&w, "ana", "pad/a.md", "one\n", None).await;
    put(&w, "ana", "pad/gone.md", "soon gone\n", None).await;
    let dir = w.folder_of("ana");
    // The operator edits one file by hand, adds one and removes one.
    std::fs::write(dir.join("pad/a.md"), "one, by hand\n").unwrap();
    std::fs::create_dir_all(dir.join("pad/new")).unwrap();
    std::fs::write(dir.join("pad/new/b.md"), "made by hand\n").unwrap();
    std::fs::remove_file(dir.join("pad/gone.md")).unwrap();
    // A file outside every declared place, and a hidden one, are left.
    std::fs::create_dir_all(dir.join("elsewhere")).unwrap();
    std::fs::write(dir.join("elsewhere/x.md"), "not sesh's\n").unwrap();
    std::fs::write(dir.join("pad/.draft.md"), "hidden\n").unwrap();
    w.clock.set(START + 3600);
    assert_eq!(w.kernel.folder_check(&ana).await.unwrap(), 3);
    assert_eq!(w.kernel.folder_check(&ana).await.unwrap(), 0, "once");
    let r = look_at(&w, "ana", "pad/a.md").await;
    assert_eq!(r["text"], "one, by hand\n");
    assert_eq!(
        r["history"][0],
        json!({"kind": "changed", "from": "outside sesh", "before": v0,
               "after": r["version"], "at": START + 3600})
    );
    assert_eq!(
        messages(&w, "ana", "pad/a.md")[0],
        "changed, from outside sesh"
    );
    let r = look_at(&w, "ana", "pad/new/b.md").await;
    assert_eq!(r["history"][0]["kind"], "made");
    assert_eq!(r["history"][0]["from"], "outside sesh");
    let r = look_at(&w, "ana", "pad/gone.md").await;
    assert_eq!(r["text"], Value::Null);
    assert_eq!(r["history"][0]["kind"], "removed");
    assert_eq!(tip_files(&w, "ana"), vec!["pad/a.md", "pad/new/b.md"]);
    // One commit took all three in, and each place's feature was told.
    let commits: std::collections::BTreeSet<String> =
        w.db.admin_rows("SELECT commit FROM folder_changes WHERE origin = 'outside'")
            .await
            .iter()
            .map(|r| r.get("commit"))
            .collect();
    assert_eq!(commits.len(), 1);
    assert_eq!(indexed(&w, "ana").await, vec!["pad/a.md", "pad/new/b.md"]);
    // The audit log says that it happened, with a count and no path.
    let audit = w
        .db
        .admin_rows("SELECT actor, outcome, args_summary::text AS a, reason FROM audit WHERE feature = 'folder' ORDER BY id")
        .await;
    assert_eq!(audit.len(), 2, "attempted, then allowed");
    assert_eq!(audit[1].get::<_, String>("outcome"), "allowed");
    let said: String = audit[1].get("a");
    assert!(!said.contains("pad") && !said.contains("hand"), "{said}");
}

#[tokio::test]
async fn a_change_to_a_file_edited_by_hand_keeps_the_hands_edit_in_the_history() {
    // The drift is committed as its own change before the agent's.
    let w = w().await;
    put(&w, "ana", "pad/a.md", "one\n", None).await;
    std::fs::write(w.folder_of("ana").join("pad/a.md"), "one, by hand\n").unwrap();
    act(&w, "ana", "add", json!({"path": "pad/a.md", "body": "two"}))
        .await
        .unwrap();
    let r = look_at(&w, "ana", "pad/a.md").await;
    assert_eq!(r["text"], "one, by hand\ntwo (operator)\n");
    let h = r["history"].as_array().unwrap();
    assert_eq!(h.len(), 3);
    assert_eq!(h[0]["from"], "operator");
    assert_eq!(h[1]["from"], "outside sesh");
    assert_eq!(h[0]["before"], h[1]["after"]);
    assert_eq!(
        act(&w, "ana", "old", json!({ "version": h[1]["after"] }))
            .await
            .unwrap()["text"],
        "one, by hand\n"
    );
}

#[tokio::test]
async fn a_directory_moves_and_a_file_is_removed_as_one_change_each() {
    let w = w().await;
    let v = put(&w, "ana", "pad/bike/brief.md", "Check the page.\n", None).await;
    put(&w, "ana", "pad/bike/log.md", "- ran\n", None).await;
    let r = act(
        &w,
        "ana",
        "shift",
        json!({"from": "pad/bike/", "to": "pad/ended/bike-2026/"}),
    )
    .await
    .unwrap();
    assert_eq!(r["moved"], 2);
    assert_eq!(
        tip_files(&w, "ana"),
        vec!["pad/ended/bike-2026/brief.md", "pad/ended/bike-2026/log.md"]
    );
    assert!(
        !w.folder_of("ana").join("pad/bike").exists(),
        "the empty directory went"
    );
    let r = look_at(&w, "ana", "pad/ended/bike-2026/brief.md").await;
    assert_eq!(r["text"], "Check the page.\n");
    assert_eq!(r["history"][0]["kind"], "moved");
    assert_eq!(r["history"][0]["after"], v.as_str());
    let was = look_at(&w, "ana", "pad/bike/brief.md").await;
    assert_eq!(was["text"], Value::Null);
    assert_eq!(was["history"][0]["kind"], "moved");
    assert_eq!(was["history"][0]["after"], Value::Null);
    let moved: std::collections::BTreeSet<String> =
        w.db.admin_rows("SELECT commit FROM folder_changes WHERE kind = 'moved'")
            .await
            .iter()
            .map(|r| r.get("commit"))
            .collect();
    assert_eq!(moved.len(), 1, "one commit moved both");
    // Moving onto a directory that holds files is refused.
    put(&w, "ana", "pad/other/x.md", "x\n", None).await;
    let e = act(
        &w,
        "ana",
        "shift",
        json!({"from": "pad/other/", "to": "pad/ended/bike-2026/"}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 409);
    // A removal keeps the history, and what the file said.
    let r = act(&w, "ana", "drop", json!({"path": "pad/other/x.md"}))
        .await
        .unwrap();
    assert_eq!(r["removed"], true);
    let r = act(&w, "ana", "drop", json!({"path": "pad/other/x.md"}))
        .await
        .unwrap();
    assert_eq!(r["removed"], false);
    let gone = look_at(&w, "ana", "pad/other/x.md").await;
    assert_eq!(gone["history"][0]["kind"], "removed");
    let before = gone["history"][0]["before"].as_str().unwrap();
    assert_eq!(
        act(&w, "ana", "old", json!({ "version": before }))
            .await
            .unwrap()["text"],
        "x\n"
    );
}

#[tokio::test]
async fn text_that_is_too_long_or_holds_a_nul_is_refused() {
    let w = w().await;
    let e = act(
        &w,
        "ana",
        "file",
        json!({"path": "pad/a.md", "body": "a\0b"}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 400);
    let big = "x".repeat(super::MAX_TEXT + 1);
    let e = act(&w, "ana", "file", json!({"path": "pad/a.md", "body": big}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 400);
    assert!(rows(&w).await.is_empty());
    assert!(!w.folder_of("ana").join("pad/a.md").exists());
}

#[tokio::test]
async fn an_ordinary_git_reads_every_change_in_a_persons_folder() {
    // SC-011, through the store: the files beside their history.
    let w = w().await;
    let v = put(&w, "ana", "pad/a.md", "one\n", None).await;
    put(&w, "ana", "pad/a.md", "two\n", Some(&v)).await;
    let dir = w.folder_of("ana");
    let Some(log) = super::git::tests::git(&dir, &["log", "--format=%s"]) else {
        return;
    };
    assert_eq!(log, "changed, from operator\nchanged, from operator\n");
    assert_eq!(
        super::git::tests::git(&dir, &["show", "HEAD:pad/a.md"]).unwrap(),
        "two\n"
    );
    // What a plain `git status` shows is recorded, not promised: sesh
    // writes no index, so git sees the committed files as not staged.
    let status = super::git::tests::git(&dir, &["status", "--short"]).unwrap();
    eprintln!("git status --short in a person's folder:\n{status}");
}

#[tokio::test]
async fn the_operator_reads_checks_and_removes_a_persons_folder() {
    // T020, T021 (FR-007, FR-020): `sesh folder where|list|read|check|remove`.
    let w = w().await;
    let v = put(&w, "ana", "pad/a.md", "one\n", None).await;
    put(&w, "ana", "pad/x/b.md", "two\n", None).await;
    put(&w, "ben", "pad/own.md", "ben's\n", None).await;
    let op = w.operator("ana").await;
    let run = |action: &'static str, args: Value| {
        let (k, op) = (w.kernel.clone(), op.clone());
        async move { k.folder_command(&op, action, &args).await }
    };
    let at = run("where", json!({})).await.unwrap();
    assert_eq!(
        at["folder"],
        w.folder_of("ana").to_string_lossy().as_ref(),
        "named by the owner's digest, never their id"
    );
    assert!(!at["folder"].as_str().unwrap().contains("ana"));
    let files = run("list", json!({})).await.unwrap();
    assert_eq!(
        files,
        json!([
            {"path": "pad/a.md", "size": 4, "changed_at": START},
            {"path": "pad/x/b.md", "size": 4, "changed_at": START},
        ])
    );
    let r = run("read", json!({"path": "pad/a.md"})).await.unwrap();
    assert_eq!(r, json!({"text": "one\n", "version": v}));
    assert_eq!(
        run("read", json!({"path": "pad/none.md"}))
            .await
            .unwrap_err()
            .status,
        404
    );
    for bad in ["../x.md", ".git/config", "elsewhere/x.md"] {
        let e = run("read", json!({ "path": bad })).await.unwrap_err();
        assert_eq!(e.status, 400, "{bad}");
    }
    assert_eq!(
        run("list", json!({"path": "x"})).await.unwrap_err().status,
        400
    );
    assert_eq!(run("nope", json!({})).await.unwrap_err().status, 404);
    // Only the operator: an agent and the person are refused.
    for who in [w.agent("a1", 1), w.person("ana")] {
        let e = w
            .kernel
            .folder_command(&who, "list", &json!({}))
            .await
            .unwrap_err();
        assert_eq!(e.status, 403);
    }
    // The check takes in what changed by hand.
    std::fs::write(w.folder_of("ana").join("pad/a.md"), "one, by hand\n").unwrap();
    assert_eq!(
        run("check", json!({})).await.unwrap(),
        json!({"taken_in": 1})
    );
    assert_eq!(
        run("check", json!({})).await.unwrap(),
        json!({"taken_in": 0})
    );
    // Removed whole: the directory with its history, every record of a
    // change to it, and what search held of it. Ben's is untouched.
    assert_eq!(
        run("remove", json!({})).await.unwrap(),
        json!({"removed": 2})
    );
    assert!(!w.folder_of("ana").exists());
    assert!(indexed(&w, "ana").await.is_empty());
    assert!(rows(&w).await.iter().all(|r| r.0 == "ben"));
    assert_eq!(indexed(&w, "ben").await, vec!["pad/own.md"]);
    assert_eq!(look_at(&w, "ben", "pad/own.md").await["text"], "ben's\n");
    assert_eq!(run("list", json!({})).await.unwrap(), json!([]));
    assert_eq!(
        run("remove", json!({})).await.unwrap(),
        json!({"removed": 0})
    );
    // A folder made again starts with no history.
    put(&w, "ana", "pad/a.md", "new\n", None).await;
    assert_eq!(
        look_at(&w, "ana", "pad/a.md").await["history"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // Audited as the operator's: a change before and after, with counts
    // and never a path or a file's words.
    let audit =
        w.db.admin_rows(
            "SELECT action, outcome, coalesce(reason, '') AS reason, args_summary::text AS a \
             FROM audit WHERE feature = 'folder' AND actor = 'operator' ORDER BY id",
        )
        .await;
    let said: Vec<(String, String)> = audit
        .iter()
        .map(|r| (r.get("action"), r.get("outcome")))
        .collect();
    assert!(said.contains(&("remove".into(), "attempted".into())));
    assert!(said.contains(&("remove".into(), "allowed".into())));
    assert!(said.contains(&("check".into(), "attempted".into())));
    assert!(said.contains(&("read".into(), "allowed".into())));
    for r in &audit {
        let all = format!(
            "{} {}",
            r.get::<_, String>("reason"),
            r.get::<_, String>("a")
        );
        assert!(
            !all.contains("pad") && !all.contains("hand") && !all.contains("one"),
            "{all}"
        );
    }
}

#[tokio::test]
async fn a_context_that_only_reads_changes_no_file() {
    // A check's, an ask's reader's and a card's draw's transaction is
    // rolled back, so a change made in one would stand with no record:
    // it is refused before the disk.
    let w = w().await;
    put(&w, "ana", "pad/a.md", "one\n", None).await;
    let before = rows(&w).await.len();
    let owner = own("ana");
    let actor = crate::cx::Actor::Operator {
        owner: owner.clone(),
    };
    for path in ["pad/a.md", "pad/new.md"] {
        let got = w
            .kernel
            .with_cx(crate::cx::Open::read(&PAD, &owner, &actor), move |cx| {
                Box::pin(async move {
                    cx.folder()?
                        .update(path, Kind::Changed, |_| Ok(Some("sneaked\n".into())))
                        .await
                })
            })
            .await;
        assert!(
            matches!(got, Err(crate::cx::Lost::Code(Refusal::Invalid(_)))),
            "{path}"
        );
    }
    assert_eq!(look_at(&w, "ana", "pad/a.md").await["text"], "one\n");
    assert_eq!(look_at(&w, "ana", "pad/new.md").await["text"], Value::Null);
    assert_eq!(rows(&w).await.len(), before, "nothing was recorded");
}

#[tokio::test]
async fn recovery_claims_no_row_of_a_change_in_progress() {
    // A change holds the folder from before its row is started until
    // the row is settled in its own transaction. Recovery that claimed
    // a started row and then waited for the folder would hold the row
    // the change has yet to settle, and the two would wait on each other
    // for good (two saves at once to one file).
    let w = w().await;
    put(&w, "ana", "pad/a.md", "one\n", None).await;
    let owner = own("ana");
    let lock = w.kernel.seams.folders.lock("ana");
    let held = lock.lock().await;
    let ids = w
        .kernel
        .in_tx(&owner, |rows| {
            Box::pin(async move {
                super::changes::start(
                    &rows,
                    &[super::changes::Planned {
                        feature: "pad",
                        digest: super::paths::digest("pad/b.md"),
                        from: None,
                        to: Some(super::git::blob_id(b"two\n")),
                        kind: "made",
                    }],
                    &super::Origin::OUTSIDE,
                    START,
                )
                .await
            })
        })
        .await
        .unwrap();
    // Recovery begins while the change is under way.
    let (k, o) = (w.kernel.clone(), owner.clone());
    let recovering = tokio::spawn(async move {
        k.with_core(&o, |w| Box::pin(async move { super::recover(&w).await }))
            .await
    });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    // The change settles its row: nothing else holds it.
    let settled = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        w.kernel.in_tx(&owner, move |rows| {
            Box::pin(async move { super::changes::settle(&rows, &ids, None, START).await })
        }),
    )
    .await;
    assert!(
        settled.is_ok(),
        "recovery held a row of a change in progress"
    );
    settled.unwrap().unwrap();
    drop(held);
    let done = tokio::time::timeout(std::time::Duration::from_secs(5), recovering)
        .await
        .expect("recovery ends once the folder is free")
        .unwrap()
        .unwrap();
    assert_eq!(done, (0, 0), "nothing was left for it to finish");
}

#[tokio::test]
async fn reindex_tells_every_place_of_every_file_so_search_is_rebuilt() {
    // specs/120 FR-014: `sesh folder reindex` rebuilds every place's
    // items from the files alone.
    let w = w().await;
    put(&w, "ana", "pad/a.md", "one\n", None).await;
    put(&w, "ana", "pad/x/b.md", "two\n", None).await;
    put(&w, "ben", "pad/own.md", "ben's\n", None).await;
    let count = |who: &'static str| {
        let db = &w.db;
        async move {
            db.admin_rows(&format!(
                "SELECT 1 FROM index_items WHERE owner = '{who}' AND kind = 'pad'"
            ))
            .await
            .len()
        }
    };
    let before = count("ana").await;
    assert!(before >= 2, "{before}");
    w.db.admin("DELETE FROM index_items WHERE owner = 'ana'")
        .await;
    assert_eq!(count("ana").await, 0);
    let op = w.operator("ana").await;
    let r = w
        .kernel
        .folder_command(&op, "reindex", &json!({}))
        .await
        .unwrap();
    assert_eq!(r, json!({"rebuilt": 1}));
    assert_eq!(count("ana").await, before);
    assert_eq!(count("ben").await, 1, "ben's untouched");
    // Only the operator.
    let e = w
        .kernel
        .folder_command(&w.agent("a1", 1), "reindex", &json!({}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 403);
}
