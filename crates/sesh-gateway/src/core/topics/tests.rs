//! A chat's name is its topic (specs/108 US8; tasks T091, T093): on a
//! real Postgres, a real repository and the small Open WebUI, with the
//! test feature's `notes/` folder as what a topic holds.

use super::*;
use crate::core::cx::RunId;
use crate::core::declare::Feature;
use crate::core::testing::probe::PROBE;
use crate::core::testing::world::{World, world};
use serde_json::{Value, json};

static REG: &[&Feature] = &[&PROBE];

fn ana() -> Owner {
    Owner("ana".into())
}

fn named(w: &World, chat: &str, title: &str) {
    w.webui.lock().unwrap().named_chat("ana", chat, title);
}

fn rename(w: &World, chat: &str, title: &str) {
    w.webui.lock().unwrap().rename(chat, title);
}

async fn topic(w: &World, chat: &str) -> Option<String> {
    w.kernel.topic_of_chat(&ana(), chat).await
}

/// Which topic each chat is kept under, by chat.
async fn kept(w: &World) -> Vec<(String, String)> {
    w.db.admin_rows("SELECT chat, slug FROM chat_topics WHERE owner = 'ana' ORDER BY chat")
        .await
        .iter()
        .map(|r| (r.get("chat"), r.get("slug")))
        .collect()
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.into(), b.into())
}

/// Writes a note in `topic`'s folder; its version.
async fn note(w: &World, topic: &str, path: &str, from: Option<&str>, body: &str) -> String {
    let who = w.operator("ana").await;
    let mut args = json!({"path": path, "body": body, "topic": topic});
    if let Some(f) = from {
        args["from"] = json!(f);
    }
    let r = w
        .kernel
        .act(&who, "probe", "file", args)
        .await
        .unwrap()
        .result;
    r["version"].as_str().unwrap().to_string()
}

async fn read(w: &World, topic: &str, path: &str) -> Value {
    let who = w.operator("ana").await;
    w.kernel
        .act(
            &who,
            "probe",
            "read_file",
            json!({"path": path, "topic": topic}),
        )
        .await
        .unwrap()
        .result
}

async fn refs(w: &World) -> Vec<String> {
    w.db.admin_rows(
        "SELECT ref FROM index_items WHERE owner = 'ana' AND kind = 'note' ORDER BY ref",
    )
    .await
    .iter()
    .map(|r| r.get("ref"))
    .collect()
}

#[tokio::test]
async fn a_chats_name_is_its_topic() {
    // Scenario 1 (FR-070, FR-071): the lower-case slug of the name, with
    // nothing made or asked beforehand. Of the name only the slug is kept.
    let w = world(REG, |_| {}).await;
    named(&w, "c1", "🏠 Rentals: Ravenna, Ohio");
    assert_eq!(
        topic(&w, "c1").await.as_deref(),
        Some("rentals-ravenna-ohio")
    );
    assert_eq!(kept(&w).await, vec![pair("c1", "rentals-ravenna-ohio")]);
    let row = &w
        .db
        .admin_rows("SELECT row_to_json(t)::text AS j FROM chat_topics t")
        .await[0];
    let j: String = row.get("j");
    assert!(!j.contains("Ravenna") && !j.contains('🏠'), "{j}");
    // Asked again, the same; a name with nothing a folder can keep is
    // named by its digest, the same one each time.
    assert_eq!(
        topic(&w, "c1").await.as_deref(),
        Some("rentals-ravenna-ohio")
    );
    named(&w, "c2", "家賃");
    let t = topic(&w, "c2").await.unwrap();
    assert!(t.starts_with("n-") && t.len() == 14, "{t}");
    assert_eq!(topic(&w, "c2").await, Some(t));
}

#[tokio::test]
async fn a_chat_open_webui_hasnt_named_has_no_topic() {
    // Scenario 2 (FR-071): no topic on a first turn (no reply yet), nor
    // while the chat is called "New Chat"; then the name counts.
    let w = world(REG, |_| {}).await;
    w.webui.lock().unwrap().new_chat("ana", "c1");
    rename(&w, "c1", "Rentals");
    assert_eq!(topic(&w, "c1").await, None, "no reply yet");
    named(&w, "c2", "New Chat");
    assert_eq!(topic(&w, "c2").await, None, "the placeholder");
    named(&w, "c3", "  ");
    assert_eq!(topic(&w, "c3").await, None, "no name");
    assert_eq!(kept(&w).await, vec![]);
    rename(&w, "c2", "Rentals");
    assert_eq!(topic(&w, "c2").await.as_deref(), Some("rentals"));
    // A chat that had a topic keeps it while its name says nothing.
    rename(&w, "c2", "New Chat");
    assert_eq!(topic(&w, "c2").await.as_deref(), Some("rentals"));
}

#[tokio::test]
async fn chats_of_one_name_share_a_topic() {
    // Scenario 5: the name is the topic, however it is typed.
    let w = world(REG, |_| {}).await;
    named(&w, "c1", "Rentals");
    named(&w, "c2", "rentals!");
    assert_eq!(topic(&w, "c1").await.as_deref(), Some("rentals"));
    assert_eq!(topic(&w, "c2").await.as_deref(), Some("rentals"));
    note(
        &w,
        "rentals",
        "deals.md",
        None,
        "The duplex on Elm Street.\n",
    )
    .await;
    assert_eq!(
        read(&w, "rentals", "deals.md").await["topics"],
        json!(["rentals"])
    );
}

#[tokio::test]
async fn a_chat_keeps_its_topic_when_open_webui_cant_be_read() {
    // Scenario 9: a refused key, as when Open WebUI is down; the turn
    // goes on with what the chat had, and nothing is changed.
    let w = world(REG, |_| {}).await;
    named(&w, "c1", "Rentals");
    assert_eq!(topic(&w, "c1").await.as_deref(), Some("rentals"));
    rename(&w, "c1", "Ohio");
    w.webui.lock().unwrap().keys.remove("ck-ana");
    assert_eq!(topic(&w, "c1").await.as_deref(), Some("rentals"));
    assert_eq!(kept(&w).await, vec![pair("c1", "rentals")]);
    // And a chat with no topic yet has none.
    named(&w, "c2", "Boats");
    assert_eq!(topic(&w, "c2").await, None);
}

#[tokio::test]
async fn a_chat_that_isnt_the_persons_names_nothing() {
    // Scenario 10: the chat id is only a hint. Another person's chat, a
    // chat that never was and an id of the wrong shape all read as gone.
    let w = world(REG, |_| {}).await;
    w.webui
        .lock()
        .unwrap()
        .named_chat("ben", "bens", "Ben's secret plans");
    assert_eq!(topic(&w, "bens").await, None);
    assert_eq!(topic(&w, "nobodys").await, None);
    assert_eq!(topic(&w, "../c1").await, None);
    assert_eq!(kept(&w).await, vec![]);
    // A chat that was the person's and is deleted is kept no longer.
    named(&w, "c1", "Rentals");
    topic(&w, "c1").await;
    w.webui.lock().unwrap().chats.remove("c1");
    assert_eq!(topic(&w, "c1").await, None);
    assert_eq!(kept(&w).await, vec![]);
}

#[tokio::test]
async fn a_run_has_its_chats_topic() {
    // FR-073, plan D14: a chat's run, and a background run that posts to
    // the chat, read the topic beside the run's row, with no call to
    // Open WebUI; another person's row of the same chat id gives nothing.
    let w = world(REG, |_| {}).await;
    named(&w, "c1", "Rentals");
    topic(&w, "c1").await;
    w.db.admin(
        "INSERT INTO runs (id, owner, agent, started_by, source_kind, source, chat, state, queued_at, started_at) \
         OVERRIDING SYSTEM VALUE VALUES \
         (501, 'ana', '00000000-0000-4000-8000-0000000000a1', 'chat', 'chat', 'c1', 'c1', 'running', 0, 0), \
         (502, 'ana', '00000000-0000-4000-8000-0000000000a1', 'schedule', 'schedule', 's1', 'c1', 'running', 0, 0), \
         (503, 'ana', '00000000-0000-4000-8000-0000000000a1', 'schedule', 'schedule', 's2', NULL, 'running', 0, 0), \
         (504, 'ben', '00000000-0000-4000-8000-0000000000b1', 'chat', 'chat', 'c1', 'c1', 'running', 0, 0)",
    )
    .await;
    w.webui.lock().unwrap().keys.clear();
    let of = |owner: &'static str, n: i64| {
        let k = w.kernel.clone();
        async move {
            k.in_tx(&Owner(owner.into()), |rows| {
                Box::pin(async move { crate::core::runs::get(&rows, RunId(n)).await })
            })
            .await
            .unwrap()
            .unwrap()
            .topic
        }
    };
    assert_eq!(of("ana", 501).await.as_deref(), Some("rentals"));
    assert_eq!(of("ana", 502).await.as_deref(), Some("rentals"));
    assert_eq!(of("ana", 503).await, None);
    assert_eq!(of("ben", 504).await, None);
}

#[tokio::test]
async fn renaming_a_chat_renames_its_folder() {
    // Scenario 7 (FR-076, research R14): every file at its new path with
    // its versions and its times, the index following, nothing left at
    // the old path, recorded before the disk like any change.
    let w = world(REG, |_| {}).await;
    named(&w, "c1", "Rentals");
    topic(&w, "c1").await;
    let v1 = note(
        &w,
        "rentals",
        "deals.md",
        None,
        "The duplex on Elm Street.\n",
    )
    .await;
    w.clock.set(crate::core::testing::world::START + 60);
    let v2 = note(
        &w,
        "rentals",
        "deals.md",
        Some(&v1),
        "The duplex on Elm Street is under contract.\n",
    )
    .await;
    note(
        &w,
        "rentals",
        "people/agent.md",
        None,
        "Dana shows the houses.\n",
    )
    .await;
    assert_eq!(
        refs(&w).await,
        vec!["topics/rentals/deals.md", "topics/rentals/people/agent.md"]
    );

    rename(&w, "c1", "Ohio rentals");
    w.clock.set(crate::core::testing::world::START + 120);
    assert_eq!(topic(&w, "c1").await.as_deref(), Some("ohio-rentals"));
    assert_eq!(kept(&w).await, vec![pair("c1", "ohio-rentals")]);
    assert_eq!(
        w.in_folder("ana", "topics/ohio-rentals/notes/deals.md")
            .as_deref(),
        Some("The duplex on Elm Street is under contract.\n")
    );
    assert!(
        w.in_folder("ana", "topics/ohio-rentals/notes/people/agent.md")
            .is_some()
    );
    assert_eq!(w.in_folder("ana", "topics/rentals/notes/deals.md"), None);
    assert_eq!(
        w.in_folder("ana", "topics/rentals/notes/people/agent.md"),
        None
    );
    // The file is what it was: same version, both versions on record,
    // changed when it was last written, not when its folder moved.
    let r = read(&w, "ohio-rentals", "deals.md").await;
    assert_eq!(r["version"], v2.as_str());
    assert_eq!(r["versions"], json!([[v2, "operator"], [v1, "operator"]]));
    assert_eq!(r["topics"], json!(["ohio-rentals"]));
    let at = crate::core::testing::world::START + 60;
    assert!(
        r["files"]
            .as_array()
            .unwrap()
            .contains(&json!(["deals.md", at])),
        "{r}"
    );
    assert_eq!(read(&w, "rentals", "deals.md").await["versions"], json!([]));
    // The index follows, passages and all.
    assert_eq!(
        refs(&w).await,
        vec![
            "topics/ohio-rentals/deals.md",
            "topics/ohio-rentals/people/agent.md"
        ]
    );
    let passages =
        w.db.admin_rows(
            "SELECT count(*) AS n FROM index_passages WHERE owner = 'ana' AND kind = 'note'",
        )
        .await[0]
            .get::<_, i64>("n");
    assert_eq!(passages, 2);
    // Two records a file, a leaving and an arriving, all settled; none
    // holds a path or a name.
    let moved = w
        .db
        .admin_rows(
            "SELECT state, from_version, to_version, row_to_json(f)::text AS j FROM folder_changes f \
             WHERE action = 'rename' ORDER BY id",
        )
        .await;
    assert_eq!(moved.len(), 4);
    for m in &moved {
        assert_eq!(m.get::<_, String>("state"), "done");
        let j: String = m.get("j");
        assert!(!j.contains("rentals") && !j.contains("deals"), "{j}");
    }
    // A change at the new path goes on from the version it had.
    note(
        &w,
        "ohio-rentals",
        "deals.md",
        Some(&v2),
        "Closed in March.\n",
    )
    .await;
}

#[tokio::test]
async fn a_rename_leaves_the_folder_to_another_chat_of_the_old_name() {
    // Scenario 8: the folder stays for the chat that still has the name,
    // and the renamed chat is in the folder of its new name.
    let w = world(REG, |_| {}).await;
    named(&w, "c1", "Rentals");
    named(&w, "c2", "Rentals");
    topic(&w, "c1").await;
    topic(&w, "c2").await;
    note(
        &w,
        "rentals",
        "deals.md",
        None,
        "The duplex on Elm Street.\n",
    )
    .await;
    rename(&w, "c1", "Ohio");
    assert_eq!(topic(&w, "c1").await.as_deref(), Some("ohio"));
    assert!(
        w.in_folder("ana", "topics/rentals/notes/deals.md")
            .is_some()
    );
    assert_eq!(w.in_folder("ana", "topics/ohio/notes/deals.md"), None);
    assert_eq!(
        kept(&w).await,
        vec![pair("c1", "ohio"), pair("c2", "rentals")]
    );
    assert_eq!(topic(&w, "c2").await.as_deref(), Some("rentals"));
    assert_eq!(refs(&w).await, vec!["topics/rentals/deals.md"]);
}

#[tokio::test]
async fn a_deleted_or_renamed_chat_holds_no_folder_back() {
    // FR-076, FR-077: whether another chat still has the name is asked
    // of Open WebUI at the rename. One that is gone, and one that was
    // itself renamed and hasn't spoken since, hold nothing; the folder
    // outlives them and goes with the chat that speaks.
    let w = world(REG, |_| {}).await;
    for c in ["c1", "c2", "c3"] {
        named(&w, c, "Rentals");
        topic(&w, c).await;
    }
    note(
        &w,
        "rentals",
        "deals.md",
        None,
        "The duplex on Elm Street.\n",
    )
    .await;
    w.webui.lock().unwrap().chats.remove("c2");
    rename(&w, "c3", "Boats");
    rename(&w, "c1", "Ohio");
    assert_eq!(topic(&w, "c1").await.as_deref(), Some("ohio"));
    assert!(w.in_folder("ana", "topics/ohio/notes/deals.md").is_some());
    assert_eq!(w.in_folder("ana", "topics/rentals/notes/deals.md"), None);
    // The chat renamed without speaking takes its topic at its own turn.
    assert_eq!(kept(&w).await, vec![pair("c1", "ohio")]);
    assert_eq!(topic(&w, "c3").await.as_deref(), Some("boats"));
}

#[tokio::test]
async fn a_rename_onto_a_folder_with_files_joins_it_and_moves_nothing() {
    let w = world(REG, |_| {}).await;
    named(&w, "c1", "Rentals");
    named(&w, "c2", "Ohio");
    topic(&w, "c1").await;
    topic(&w, "c2").await;
    note(
        &w,
        "rentals",
        "deals.md",
        None,
        "The duplex on Elm Street.\n",
    )
    .await;
    note(
        &w,
        "ohio",
        "deals.md",
        None,
        "Ohio has no state tax on boats.\n",
    )
    .await;
    rename(&w, "c1", "Ohio");
    assert_eq!(topic(&w, "c1").await.as_deref(), Some("ohio"));
    assert_eq!(
        w.in_folder("ana", "topics/ohio/notes/deals.md").as_deref(),
        Some("Ohio has no state tax on boats.\n")
    );
    assert_eq!(
        w.in_folder("ana", "topics/rentals/notes/deals.md")
            .as_deref(),
        Some("The duplex on Elm Street.\n")
    );
    assert_eq!(kept(&w).await, vec![pair("c1", "ohio"), pair("c2", "ohio")]);
    assert_eq!(
        refs(&w).await,
        vec!["topics/ohio/deals.md", "topics/rentals/deals.md"]
    );
    let n =
        w.db.admin_rows("SELECT count(*) AS n FROM folder_changes WHERE action = 'rename'")
            .await[0]
            .get::<_, i64>("n");
    assert_eq!(n, 0);
}

#[tokio::test]
async fn a_rename_cut_short_is_set_right_at_start_and_at_the_next_turn() {
    // Research R14: the gateway stops after the folder moved and before
    // its records were settled. At start the change is finished by what
    // the folder holds (the index following), and the chat's next turn
    // finds its old folder empty and only moves itself.
    let w = world(REG, |_| {}).await;
    named(&w, "c1", "Rentals");
    topic(&w, "c1").await;
    let v = note(
        &w,
        "rentals",
        "deals.md",
        None,
        "The duplex on Elm Street.\n",
    )
    .await;
    let (old, new) = (
        "topics/rentals/notes/deals.md",
        "topics/ohio/notes/deals.md",
    );
    w.db.admin(&format!(
        "INSERT INTO folder_changes (owner, feature, top, path_digest, from_version, to_version, action, state, at) VALUES \
         ('ana', 'probe', 'notes', '{}', '{v}', NULL, 'rename', 'started', 0), \
         ('ana', 'probe', 'notes', '{}', NULL, '{v}', 'rename', 'started', 0)",
        paths::digest(old),
        paths::digest(new),
    ))
    .await;
    {
        let vol = w.kernel.seams.folders.volume("ana").unwrap();
        let repo = crate::core::folders::git::Repo::open(&vol).unwrap();
        let tip = repo.tip().unwrap();
        repo.rename(
            tip.as_deref(),
            &[(old.into(), new.into())],
            "rename by sesh in core",
            0,
        )
        .unwrap();
    }
    assert_eq!(folders::recover(&w.kernel).await.unwrap(), (2, 0));
    assert_eq!(refs(&w).await, vec!["topics/ohio/deals.md"]);
    rename(&w, "c1", "Ohio");
    assert_eq!(topic(&w, "c1").await.as_deref(), Some("ohio"));
    assert_eq!(kept(&w).await, vec![pair("c1", "ohio")]);
    assert_eq!(read(&w, "ohio", "deals.md").await["version"], v.as_str());

    // And one that stopped before the folder moved is failed: nothing
    // moved, and the next turn makes the move.
    named(&w, "c2", "Boats");
    topic(&w, "c2").await;
    let v = note(&w, "boats", "list.md", None, "The skiff needs a motor.\n").await;
    w.db.admin(&format!(
        "INSERT INTO folder_changes (owner, feature, top, path_digest, from_version, to_version, action, state, at) VALUES \
         ('ana', 'probe', 'notes', '{}', '{v}', NULL, 'rename', 'started', 0), \
         ('ana', 'probe', 'notes', '{}', NULL, '{v}', 'rename', 'started', 0)",
        paths::digest("topics/boats/notes/list.md"),
        paths::digest("topics/sailing/notes/list.md"),
    ))
    .await;
    assert_eq!(folders::recover(&w.kernel).await.unwrap(), (0, 2));
    assert!(w.in_folder("ana", "topics/boats/notes/list.md").is_some());
    rename(&w, "c2", "Sailing");
    assert_eq!(topic(&w, "c2").await.as_deref(), Some("sailing"));
    assert!(w.in_folder("ana", "topics/sailing/notes/list.md").is_some());
    assert_eq!(
        refs(&w).await,
        vec!["topics/ohio/deals.md", "topics/sailing/list.md"]
    );
}
