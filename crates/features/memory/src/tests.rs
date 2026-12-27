//! Memory's feature tier (specs/119 T022 to T026, T031, T033, T034): its
//! own rules, on a real Postgres and a real folder on a temporary disk,
//! through the kernel as each surface reaches it, with the model router
//! faked.

use super::store;
use super::{FILE, MEMORY, MEMORY_CARD};
use serde_json::{Value, json};
use sesh_gateway_core::cx::{AgentId, Owner, RunId};
use sesh_gateway_core::declare::{Does, Feature, ToolIn};
use sesh_gateway_core::effects::{Delivery, DeliveryKind};
use sesh_gateway_core::kernel::{Answer, Answered, Authorised, Refused, Settings};
use sesh_gateway_core::testing::world::{A1, Pressed, World, world, world_serving};

static REG: &[&Feature] = &[&MEMORY];
/// With a feature that starts runs, so a background run has its words.
static WITH_RUNS: &[&Feature] = &[&MEMORY, &sesh_feature_schedule::SCHEDULE];

fn ana() -> Owner {
    Owner("ana".into())
}

/// Memory's settings in a world's.
fn with(settings: Value) -> impl FnOnce(&mut Settings) {
    move |s| {
        s.features.insert("memory".into(), settings);
    }
}

/// The fake router's vectors, and the search's settings for them.
fn embedding(s: &mut Settings) {
    s.search.dimensions = Some(3);
    s.search.embed_model = "fake".into();
    s.search.min_similarity = 0.9;
}

async fn call(w: &World, who: &Authorised, action: &str, args: Value) -> Result<Value, Refused> {
    w.kernel
        .act(who, "memory", action, args)
        .await
        .map(|o| o.result)
}

/// The ask a call made, answered yes: how the stored call ended and its
/// result; an error when it was refused as it was to run.
async fn try_yes(w: &World, r: &Value) -> Result<(Answered, Value), Refused> {
    assert_eq!(r["asked"], true, "{r}");
    let id = r["ask"].as_str().unwrap().to_string();
    let by = w.channel.owner(&id);
    let ran = w.kernel.answer(&id, &by, Answer::Yes).await?;
    let rows =
        w.db.admin_rows(&format!(
            "SELECT result::text AS result FROM asks WHERE id = '{id}'"
        ))
        .await;
    let result = rows[0]
        .get::<_, Option<&str>>("result")
        .map(|t| serde_json::from_str(t).unwrap())
        .unwrap_or(Value::Null);
    Ok((ran, result))
}

async fn yes(w: &World, r: &Value) -> (Answered, Value) {
    try_yes(w, r).await.unwrap()
}

async fn remember(w: &World, who: &Authorised, args: Value) -> Value {
    call(w, who, "remember", args).await.unwrap()
}

/// A day's note's header: the zone its times were first written in
/// (specs/124), UTC for the test world's people, who gave none.
const NOTE_HEAD: &str = "---\nzone: UTC\n---\n";

/// The day and the time now, as memory writes them (in UTC: the test
/// world's people gave no zone).
fn today(w: &World) -> (String, String) {
    let at = sesh_core::time::At::utc(w.clock.now());
    (at.day().to_string(), at.clock_line("UTC"))
}

fn note_path(w: &World) -> String {
    super::store::note_path(&today(w).0)
}

/// `owner`'s file at `path`, as the disk holds it.
fn file(w: &World, owner: &str, path: &str) -> Option<String> {
    std::fs::read_to_string(w.folder_of(owner).join(path)).ok()
}

/// Every file under `owner`'s `memory/`, by path.
fn files(w: &World, owner: &str) -> Vec<String> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.push(p.strip_prefix(root).unwrap().to_string_lossy().into_owned());
            }
        }
    }
    let root = w.folder_of(owner);
    let mut out = vec![];
    walk(&root, &root.join("memory"), &mut out);
    out.sort();
    out
}

/// Every index item of kind `memory` of `owner`'s: (ref, text).
async fn indexed(w: &World, owner: &str) -> Vec<(String, String)> {
    w.db.admin_rows(&format!(
        "SELECT i.ref, string_agg(p.text, '' ORDER BY p.seq) AS text \
         FROM index_items i LEFT JOIN index_passages p ON p.item = i.id \
         WHERE i.owner = '{owner}' AND i.kind = 'memory' GROUP BY i.ref ORDER BY i.ref"
    ))
    .await
    .iter()
    .map(|r| {
        (
            r.get("ref"),
            r.get::<_, Option<String>>("text").unwrap_or_default(),
        )
    })
    .collect()
}

/// The settled changes to `owner`'s folder: (kind, origin, source),
/// oldest first, one a commit.
async fn changes(w: &World, owner: &str) -> Vec<(String, String, Option<String>)> {
    w.db.admin_rows(&format!(
        "SELECT kind, origin, source FROM folder_changes WHERE owner = '{owner}' \
         AND state = 'settled' GROUP BY commit, kind, origin, source ORDER BY min(id)"
    ))
    .await
    .iter()
    .map(|r| (r.get("kind"), r.get("origin"), r.get("source")))
    .collect()
}

/// Ends every run in progress: background work (the embedding) waits for
/// none. A new chat's run is then `fresh`'s.
async fn quiet(w: &World) {
    w.db.admin(
        "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 0 WHERE state = 'running'",
    )
    .await;
}

/// A new chat's run of `agent`.
async fn fresh(w: &World, agent: &str, chat: &str) -> (RunId, Authorised) {
    let s = w
        .kernel
        .start_chat(&AgentId(agent.into()), Some(chat))
        .await
        .unwrap();
    (s.run, w.agent_in(agent, s.run))
}

/// A background run of ana's first agent, started by `feature`'s source.
async fn background(w: &World, n: i64, feature: &str) -> Authorised {
    w.db.admin(&format!(
        "INSERT INTO runs (id, owner, agent, started_by, feature, source, state, queued_at, \
         started_at) OVERRIDING SYSTEM VALUE VALUES \
         ({n}, 'ana', '00000000-0000-4000-8000-0000000000a1', 'source', '{feature}', 's1', 'running', 0, 0)"
    ))
    .await;
    w.agent_in("a1", RunId(n))
}

/// The turn's notes for `message` in a new chat of ana's: memory's block.
async fn notes(w: &World, chat: &str, message: &str) -> String {
    quiet(w).await;
    w.kernel.run_deferred().await;
    let (run, _) = fresh(w, A1, chat).await;
    let text = w
        .kernel
        .before_turn(&ana(), run, message, false)
        .await
        .unwrap_or_default();
    match text.split_once("[memory]\n") {
        Some((_, block)) => block.to_string(),
        None => String::new(),
    }
}

#[tokio::test]
async fn the_declaration_is_what_it_should_be() {
    assert!(MEMORY.about.text().chars().count() < 480);
    let tools: Vec<(&str, bool)> = MEMORY
        .offers
        .actions
        .iter()
        .filter(|a| a.surfaces.tool.is_some())
        .map(|a| (a.id, matches!(a.does, Does::Change(_))))
        .collect();
    assert_eq!(
        tools,
        vec![
            ("remember", true),
            ("recall", false),
            ("read", false),
            ("show", false),
            ("forget", true)
        ]
    );
    for a in MEMORY.offers.actions {
        assert_ne!(a.surfaces.tool, Some(ToolIn::ChatRun), "{}", a.id);
    }
    // No tool of an agent's takes a file's whole text or a version
    // (FR-016): only the person's and the operator's actions do.
    for a in MEMORY
        .offers
        .actions
        .iter()
        .filter(|a| a.surfaces.tool.is_some())
    {
        let schema = (a.run.schema)().unwrap().to_string();
        for arg in ["\"text\"", "\"version\""] {
            assert!(!schema.contains(arg), "{}: {arg}", a.id);
        }
    }
    // No table of its own: the files are what it keeps.
    assert!(MEMORY.keeps.schema.owner_tables.is_empty());
    assert_eq!(MEMORY.keeps.folder[0].at, "memory/");
}

// -- T022: remember ----------------------------------------------------------------

#[tokio::test]
async fn an_entry_with_no_place_goes_to_todays_note_with_its_time() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    let r = remember(&w, &a1, json!({"fact": "The ferry leaves at noon"})).await;
    assert_eq!(r["status"], "added");
    let (day, time) = today(&w);
    assert_eq!(
        r["file"],
        super::store::short(&super::store::note_path(&day)).to_string()
    );
    let note = file(&w, "ana", &note_path(&w)).unwrap();
    assert_eq!(
        note,
        format!("{NOTE_HEAD}- {time} The ferry leaves at noon (chat)\n")
    );
    assert_eq!(files(&w, "ana"), vec![note_path(&w)]);
    assert_eq!(
        changes(&w, "ana").await,
        vec![("made".to_string(), "chat".to_string(), None)]
    );
    // One item of search an entry, by the ref the answer gave.
    let items = indexed(&w, "ana").await;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].0, r["ref"].as_str().unwrap());
    assert!(
        items[0].1.ends_with("The ferry leaves at noon"),
        "{items:?}"
    );
    // A stamp-shaped ending the agent wrote is removed: the stamp is
    // the gateway's.
    remember(
        &w,
        &a1,
        json!({"fact": "Mia has football on Thursdays (2020-01-01, you)"}),
    )
    .await;
    let note = file(&w, "ana", &note_path(&w)).unwrap();
    assert!(
        note.ends_with(&format!("- {time} Mia has football on Thursdays (chat)\n")),
        "{note}"
    );
    assert!(file(&w, "ben", &note_path(&w)).is_none(), "ana's alone");
}

#[tokio::test]
async fn a_person_and_a_subject_each_get_a_page_and_their_list_in_the_same_change() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    let day = today(&w).0;
    let r = remember(
        &w,
        &a1,
        json!({"fact": "Sam is Ana's brother, in Lauvik", "about": "Sam"}),
    )
    .await;
    assert_eq!(
        (r["status"].as_str(), r["file"].as_str()),
        (Some("added"), Some("people/sam.md"))
    );
    let page = file(&w, "ana", "memory/people/sam.md").unwrap();
    assert_eq!(
        page,
        format!(
            "---\nname: Sam\nsummary: Sam is Ana's brother, in Lauvik\n---\n\
             - Sam is Ana's brother, in Lauvik ({day}, chat)\n"
        )
    );
    let list = file(&w, "ana", "memory/people/INDEX.md").unwrap();
    assert_eq!(
        list,
        format!("- [Sam](sam.md): Sam is Ana's brother, in Lauvik ({day})\n")
    );
    // The page and its list are one change.
    let commits =
        w.db.admin_rows("SELECT count(DISTINCT commit) AS c, count(*) AS n FROM folder_changes")
            .await;
    assert_eq!(
        (commits[0].get::<_, i64>("c"), commits[0].get::<_, i64>("n")),
        (1, 2)
    );
    // A second entry about the same person is added to the same page,
    // letter case aside.
    let r = remember(&w, &a1, json!({"fact": "Sam sails", "about": "sam"})).await;
    assert_eq!(r["file"], "people/sam.md");
    let page = file(&w, "ana", "memory/people/sam.md").unwrap();
    assert!(
        page.ends_with(&format!("- Sam sails ({day}, chat)\n")),
        "{page}"
    );
    // Another person whose name makes the same file name gets a second
    // page.
    let r = remember(
        &w,
        &a1,
        json!({"fact": "Works at the quay", "about": "Sam Ø."}),
    )
    .await;
    assert_eq!(r["file"], "people/sam-2.md");
    // A subject likewise, under its own directory.
    let r = remember(
        &w,
        &a1,
        json!({"fact": "The roses were fed in May", "subject": "Garden"}),
    )
    .await;
    assert_eq!(r["file"], "subjects/garden.md");
    let page = file(&w, "ana", "memory/subjects/garden.md").unwrap();
    assert!(page.starts_with("---\ntitle: Garden\nsummary: The roses were fed in May\n---\n"));
    assert!(
        file(&w, "ana", "memory/subjects/INDEX.md")
            .unwrap()
            .starts_with("- [Garden](garden.md): The roses were fed in May")
    );
    assert_eq!(
        files(&w, "ana"),
        vec![
            "memory/people/INDEX.md",
            "memory/people/sam-2.md",
            "memory/people/sam.md",
            "memory/subjects/INDEX.md",
            "memory/subjects/garden.md",
        ]
    );
}

#[tokio::test]
async fn a_hostile_name_stays_a_plain_name_inside_its_place() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    for (name, path) in [
        ("../../etc/passwd", "memory/people/etc-passwd.md"),
        ("INDEX", "memory/people/index-page.md"),
        ("x\n---\nname: Mallory", "memory/people/x-name-mallory.md"),
    ] {
        let r = remember(&w, &a1, json!({"fact": "A fact", "about": name})).await;
        assert_eq!(r["file"], path.trim_start_matches("memory/"), "{name}");
        let page = file(&w, "ana", path).unwrap();
        // One header, of the two keys, whatever the name held.
        assert_eq!(page.matches("---\n").count(), 2, "{page}");
        assert_eq!(page.matches("\nsummary: ").count(), 1, "{page}");
    }
    // Nothing was written outside memory's place.
    let root = w.folder_of("ana");
    let top: Vec<String> = std::fs::read_dir(&root)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n != ".git")
        .collect();
    assert_eq!(top, vec!["memory"]);
    // A name with no letter or digit is refused with why.
    let e = call(
        &w,
        &a1,
        "remember",
        json!({"fact": "A fact", "about": "../.."}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 400);
    assert!(e.message.contains("no letters or digits"), "{}", e.message);
    // And so is more than one place for one entry.
    let e = call(
        &w,
        &a1,
        "remember",
        json!({"fact": "A fact", "about": "Sam", "subject": "Garden"}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 400);
    assert!(e.message.contains("at most one"), "{}", e.message);
}

#[tokio::test]
async fn memorys_limits_hold_with_words_that_say_why() {
    let w = world(REG, with(json!({"max_entries": 2}))).await;
    let a1 = w.agent("a1", 1);
    let e = call(&w, &a1, "remember", json!({"fact": "x".repeat(501)}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 400);
    assert!(e.message.contains("1 to 500 characters"), "{}", e.message);
    assert!(files(&w, "ana").is_empty(), "nothing saved");
    remember(&w, &a1, json!({"fact": "One"})).await;
    remember(&w, &a1, json!({"fact": "Two"})).await;
    let e = call(&w, &a1, "remember", json!({"fact": "Three"}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 409, "full");
    assert!(e.message.contains("2 entries already"), "{}", e.message);
    // An entry that restates one still replaces it.
    assert_eq!(
        remember(&w, &a1, json!({"fact": "two."})).await["status"],
        "updated"
    );
    assert_eq!(indexed(&w, "ana").await.len(), 2);
}

// -- T023: the long-term file --------------------------------------------------------

#[tokio::test]
async fn a_lasting_entry_asks_with_the_lines_before_and_after_and_writes_only_on_yes() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    let day = today(&w).0;
    let r = remember(&w, &a1, json!({"fact": "Lives in Lauvik", "lasting": true})).await;
    assert!(
        file(&w, "ana", "memory/MEMORY.md").is_none(),
        "not before the yes"
    );
    let id = r["ask"].as_str().unwrap().to_string();
    let card = w.card("ana", "core", "ask", Some(&id), Some(A1)).await;
    let html = w.draw(&card).await.unwrap();
    for shown in [
        "Save this to your long-term memory?",
        "The file now",
        "(nothing yet)",
        "The file after",
        &format!("- Lives in Lauvik ({day}, chat)"),
    ] {
        assert!(html.contains(shown), "{shown}: {html}");
    }
    assert!(
        !html.contains("Or decide for calls like it"),
        "no standing rule"
    );
    let (ran, result) = yes(&w, &r).await;
    assert_eq!(ran, Answered::Ran("done"));
    assert_eq!(result["file"], "MEMORY.md");
    assert_eq!(
        file(&w, "ana", "memory/MEMORY.md").unwrap(),
        format!("- Lives in Lauvik ({day}, chat)\n")
    );
    // A no writes nothing.
    let r = remember(&w, &a1, json!({"fact": "Has a red boat", "lasting": true})).await;
    let id = r["ask"].as_str().unwrap().to_string();
    w.kernel
        .answer(&id, &w.channel.owner(&id), Answer::No)
        .await
        .unwrap();
    assert!(
        !file(&w, "ana", "memory/MEMORY.md")
            .unwrap()
            .contains("red boat")
    );
    // A restatement shows the line it replaces, and replaces it in place.
    let r = remember(
        &w,
        &a1,
        json!({"fact": "lives in lauvik.", "lasting": true}),
    )
    .await;
    let id = r["ask"].as_str().unwrap().to_string();
    let html = w
        .draw(&w.card("ana", "core", "ask", Some(&id), Some(A1)).await)
        .await
        .unwrap();
    // The lines before and after show the entry it replaces.
    let after = html.split("The file after").nth(1).unwrap();
    assert!(after.contains("- lives in lauvik."), "{html}");
    assert!(!after.contains("- Lives in Lauvik ("), "{html}");
    let (ran, result) = yes(&w, &r).await;
    assert_eq!(
        (ran, result["status"].as_str()),
        (Answered::Ran("done"), Some("updated"))
    );
    assert_eq!(
        file(&w, "ana", "memory/MEMORY.md").unwrap(),
        format!("- lives in lauvik. ({day}, chat)\n")
    );
}

#[tokio::test]
async fn a_yes_after_the_file_moved_on_writes_nothing_and_the_next_call_asks_again() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    let (_, first) = yes(
        &w,
        &remember(&w, &a1, json!({"fact": "Lives in Lauvik", "lasting": true})).await,
    )
    .await;
    assert_eq!(first["status"], "added");
    // Two asks of the person's, answered one after the other: the second
    // still goes in as it was shown, though the first moved the file on.
    let boat = remember(&w, &a1, json!({"fact": "Has a red boat", "lasting": true})).await;
    let ferry = remember(
        &w,
        &a1,
        json!({"fact": "Takes the morning ferry", "lasting": true}),
    )
    .await;
    assert_eq!(yes(&w, &boat).await.0, Answered::Ran("done"));
    assert_eq!(yes(&w, &ferry).await.0, Answered::Ran("done"));
    let both = file(&w, "ana", "memory/MEMORY.md").unwrap();
    assert!(
        both.contains("Has a red boat") && both.contains("Takes the morning ferry"),
        "{both}"
    );
    // Asked to put a correction in the place of a line...
    let r = remember(
        &w,
        &a1,
        json!({"fact": "lives in lauvik.", "lasting": true}),
    )
    .await;
    assert_eq!(r["asked"], true);
    // ...and the person takes that line out before they answer.
    let version = version_of(&w, "ana", "MEMORY.md").await;
    let without: String = both
        .lines()
        .filter(|l| !l.contains("Lives in Lauvik"))
        .map(|l| format!("{l}\n"))
        .collect();
    call(
        &w,
        &w.operator("ana").await,
        "edit",
        json!({"file": "MEMORY.md", "version": version, "text": format!("# About Ana\n{without}")}),
    )
    .await
    .unwrap();
    let edited = file(&w, "ana", "memory/MEMORY.md").unwrap();
    let (ran, _) = yes(&w, &r).await;
    assert_eq!(
        ran,
        Answered::Ran("refused"),
        "a yes is only to the lines they saw"
    );
    assert_eq!(file(&w, "ana", "memory/MEMORY.md").unwrap(), edited);
    // The agent is told so when it makes the call again, and the call
    // after that asks again, from the file as it stands.
    let e = call(
        &w,
        &a1,
        "remember",
        json!({"fact": "lives in lauvik.", "lasting": true}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 409);
    assert!(
        e.message.contains("Making the call again asks again"),
        "{}",
        e.message
    );
    let r = remember(
        &w,
        &a1,
        json!({"fact": "lives in lauvik.", "lasting": true}),
    )
    .await;
    let id = r["ask"].as_str().unwrap().to_string();
    let html = w
        .draw(&w.card("ana", "core", "ask", Some(&id), Some(A1)).await)
        .await
        .unwrap();
    assert!(
        !html.contains("Lives in Lauvik"),
        "the file as it stands: {html}"
    );
    let (ran, _) = yes(&w, &r).await;
    assert_eq!(ran, Answered::Ran("done"));
    assert!(
        file(&w, "ana", "memory/MEMORY.md")
            .unwrap()
            .ends_with("- lives in lauvik. (2027-01-15, chat)\n")
    );
}

/// The version of `owner`'s memory file `name`, as the operator's read
/// of the folder gives it.
async fn version_of(w: &World, owner: &str, name: &str) -> String {
    let text = file(w, owner, &format!("memory/{name}")).unwrap();
    // A file's version is its git blob id.
    use std::io::Write;
    let mut child = std::process::Command::new("git")
        .args(["hash-object", "--stdin"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    String::from_utf8(child.wait_with_output().unwrap().stdout)
        .unwrap()
        .trim()
        .to_string()
}

#[tokio::test]
async fn a_full_long_term_file_refuses_before_anyone_is_asked_and_drops_nothing() {
    let w = world(REG, with(json!({"long_max_words": 9}))).await;
    let a1 = w.agent("a1", 1);
    let (ran, _) = yes(
        &w,
        &remember(
            &w,
            &a1,
            json!({"fact": "Lives in Lauvik by the harbour", "lasting": true}),
        )
        .await,
    )
    .await;
    assert_eq!(ran, Answered::Ran("done"));
    let before = file(&w, "ana", "memory/MEMORY.md").unwrap();
    let asked = w.channel.all().len();
    let e = call(
        &w,
        &a1,
        "remember",
        json!({"fact": "Has a red boat", "lasting": true}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 409);
    assert!(e.message.contains("at most 9 words"), "{}", e.message);
    assert_eq!(w.channel.all().len(), asked, "nobody was asked");
    assert_eq!(
        file(&w, "ana", "memory/MEMORY.md").unwrap(),
        before,
        "nothing dropped"
    );
}

// -- T024: a correction, recall, read ---------------------------------------------------

#[tokio::test]
async fn a_restatement_replaces_the_entry_where_it_stands_and_the_history_shows_it() {
    let w = world_serving(REG, embedding, &["sesh-embed"]).await;
    let a1 = w.agent("a1", 1);
    let day = today(&w).0;
    remember(
        &w,
        &a1,
        json!({"fact": "The ferry leaves at noon", "subject": "Travel"}),
    )
    .await;
    remember(
        &w,
        &a1,
        json!({"fact": "Tickets are sold on board", "subject": "Travel"}),
    )
    .await;
    quiet(&w).await;
    assert!(
        w.kernel.run_deferred().await.done >= 1,
        "the vectors are made later"
    );
    let (_, a1) = fresh(&w, A1, "chat-2").await;
    // Close in meaning and most words the same: the same entry, in place.
    let r = remember(
        &w,
        &a1,
        json!({"fact": "The boat leaves at noon", "subject": "Travel"}),
    )
    .await;
    assert_eq!(r["status"], "updated");
    let page = file(&w, "ana", "memory/subjects/travel.md").unwrap();
    let body: Vec<&str> = page.lines().skip(4).collect();
    assert_eq!(
        body,
        vec![
            format!("- The boat leaves at noon ({day}, chat)"),
            format!("- Tickets are sold on board ({day}, chat)"),
        ]
    );
    // Close in meaning alone, or words alone: another entry.
    for other in ["Mia's boat is red", "The oil leaves at noon"] {
        let r = remember(&w, &a1, json!({"fact": other, "subject": "Travel"})).await;
        assert_eq!(r["status"], "added", "{other}");
    }
    // An entry that restates one in another file is not a correction of it.
    let r = remember(&w, &a1, json!({"fact": "The boat leaves at noon"})).await;
    assert_eq!(r["status"], "added");
    assert_eq!(indexed(&w, "ana").await.len(), 5, "search stays in step");
    // The file's history shows the change, and the version before reads
    // as it did.
    let op = w.operator("ana").await;
    let card = w
        .card("ana", "memory", FILE, Some("subjects:travel.md"), None)
        .await;
    let html = w.draw(&card).await.unwrap();
    assert!(html.contains("History"), "{html}");
    assert!(
        html.contains("- The ferry leaves at noon"),
        "the line before: {html}"
    );
    let _ = op;
}

#[tokio::test]
async fn recall_gives_each_entry_with_its_file_line_ref_and_where_it_came_from() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    let saved = remember(&w, &a1, json!({"fact": "Sam keeps bees", "about": "Sam"})).await;
    remember(&w, &a1, json!({"fact": "The bins go out on Tuesdays"})).await;
    let found = call(&w, &a1, "recall", json!({"query": "bees"}))
        .await
        .unwrap();
    let found = found.as_array().unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0],
        json!({
            "kind": "memory",
            "text": "Sam keeps bees",
            "file": "people/sam.md",
            "line": 5,
            "ref": saved["ref"],
            "from": "chat",
        })
    );
    // Another person's agent finds nothing of ana's.
    let none = call(&w, &w.agent("b1", 1), "recall", json!({"query": "bees"}))
        .await
        .unwrap();
    assert_eq!(none, json!([]));
}

#[tokio::test]
async fn read_gives_a_window_of_a_memory_file_and_only_memorys_place() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    for n in 0..70 {
        remember(
            &w,
            &a1,
            json!({"fact": format!("Entry number {n} of the day")}),
        )
        .await;
    }
    let name = super::store::short(&super::store::note_path(&today(&w).0)).to_string();
    let r = call(&w, &a1, "read", json!({"file": name})).await.unwrap();
    // Three header lines name the note's zone (specs/124), then 70 entries.
    assert_eq!(
        (r["from"].as_i64(), r["total"].as_i64()),
        (Some(1), Some(73))
    );
    assert_eq!(r["lines"].as_array().unwrap().len(), 60);
    assert_eq!(r["lines"][0]["n"], 1);
    let r = call(&w, &a1, "read", json!({"file": name, "from": 64}))
        .await
        .unwrap();
    let lines = r["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 10);
    assert_eq!(lines[9]["n"], 73);
    assert!(
        lines[9]["text"]
            .as_str()
            .unwrap()
            .contains("Entry number 69")
    );
    // Only memory's place, whatever is named.
    for bad in [
        "../schedules/x/schedule.md",
        "/etc/passwd",
        "people/../../x.md",
        ".git/config",
    ] {
        let e = call(&w, &a1, "read", json!({"file": bad}))
            .await
            .unwrap_err();
        assert!(matches!(e.status, 400 | 404), "{bad}: {}", e.status);
    }
    let e = call(&w, &a1, "read", json!({"file": "people/nobody.md"}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 404);
    // Ben reads nothing of ana's.
    let e = call(&w, &w.agent("b1", 1), "read", json!({"file": name}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 404);
}

#[tokio::test]
async fn two_saves_at_once_to_one_file_both_land() {
    let w = world(REG, |_| {}).await;
    let (a1, a2) = (w.agent("a1", 1), w.agent("a1", 2));
    let (x, y) = tokio::join!(
        call(&w, &a1, "remember", json!({"fact": "First of two at once"})),
        call(
            &w,
            &a2,
            "remember",
            json!({"fact": "Second of two at once"})
        ),
    );
    x.unwrap();
    y.unwrap();
    let note = file(&w, "ana", &note_path(&w)).unwrap();
    assert!(
        note.contains("First of two at once") && note.contains("Second of two at once"),
        "{note}"
    );
    assert_eq!(
        note.strip_prefix(NOTE_HEAD)
            .unwrap_or(&note)
            .lines()
            .count(),
        2
    );
    assert_eq!(indexed(&w, "ana").await.len(), 2);
}

// -- T025: a background run ---------------------------------------------------------------

#[tokio::test]
async fn a_background_run_adds_to_todays_note_and_changes_nothing_else() {
    let w = world(WITH_RUNS, |_| {}).await;
    let a1 = w.agent("a1", 1);
    remember(&w, &a1, json!({"fact": "Sam keeps bees", "about": "Sam"})).await;
    let (_, long) = yes(
        &w,
        &remember(&w, &a1, json!({"fact": "Lives in Lauvik", "lasting": true})).await,
    )
    .await;
    let chats = remember(&w, &a1, json!({"fact": "The bins go out on Tuesdays"})).await;
    let before: Vec<(String, String)> = files(&w, "ana")
        .into_iter()
        .filter(|p| !p.contains("daily-notes"))
        .map(|p| (p.clone(), file(&w, "ana", &p).unwrap()))
        .collect();
    let asked = w.channel.all().len();
    let alone = background(&w, 5000, "schedule").await;
    let time = today(&w).1;
    // Whatever it asks for, the entry goes to today's note, stamped with
    // the source's words, and the answer says so.
    for args in [
        json!({"fact": "Sam has moved to Bergen", "about": "Sam"}),
        json!({"fact": "The garden gate sticks", "subject": "Garden"}),
        json!({"fact": "Prefers the morning ferry", "lasting": true}),
    ] {
        let r = remember(&w, &alone, args.clone()).await;
        assert_eq!(r["noted_only"], true, "{args}");
        assert_eq!(
            r["file"],
            super::store::short(&super::store::note_path(&today(&w).0)).to_string()
        );
        assert!(r["note"].as_str().unwrap().contains("today's note only"));
    }
    let plain = remember(&w, &alone, json!({"fact": "The post came at ten"})).await;
    assert!(plain.get("noted_only").is_none(), "{plain}");
    assert_eq!(w.channel.all().len(), asked, "nobody is asked in a run");
    let note = file(&w, "ana", &note_path(&w)).unwrap();
    assert!(
        note.contains(&format!(
            "- {time} Sam has moved to Bergen (your schedule)\n"
        )),
        "{note}"
    );
    // MEMORY.md, the pages and the lists are as they were (SC-008).
    let after: Vec<(String, String)> = files(&w, "ana")
        .into_iter()
        .filter(|p| !p.contains("daily-notes"))
        .map(|p| (p.clone(), file(&w, "ana", &p).unwrap()))
        .collect();
    assert_eq!(after, before);
    // It replaces and forgets only what it wrote in this run.
    let r = remember(&w, &alone, json!({"fact": "the bins go out on tuesdays."})).await;
    assert_eq!(
        r["status"], "added",
        "the chat's entry is not its to replace"
    );
    let r = remember(&w, &alone, json!({"fact": "the post came at ten."})).await;
    assert_eq!(r["status"], "updated", "its own entry is");
    for theirs in [&chats["ref"], &long["ref"]] {
        let e = call(&w, &alone, "forget", json!({"ref": theirs}))
            .await
            .unwrap_err();
        assert_eq!(e.status, 409, "{}", e.message);
        assert!(
            e.message.contains("entries you saved in this run"),
            "{}",
            e.message
        );
    }
    call(&w, &alone, "forget", json!({"ref": r["ref"]}))
        .await
        .unwrap();
    let note = file(&w, "ana", &note_path(&w)).unwrap();
    assert!(!note.contains("post came at ten"), "{note}");
    assert!(note.contains("The bins go out on Tuesdays"), "{note}");
    assert!(
        file(&w, "ana", "memory/MEMORY.md")
            .unwrap()
            .contains("Lives in Lauvik")
    );
    assert_eq!(w.channel.all().len(), asked);
    // Another run of the same schedule did not write that run's entries.
    let later = background(&w, 5001, "schedule").await;
    let theirs = remember(&w, &alone, json!({"fact": "A parcel is due on Friday"})).await;
    let e = call(&w, &later, "forget", json!({"ref": theirs["ref"]}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 409);
}

// -- T026: the turn's notes ---------------------------------------------------------------

#[tokio::test]
async fn the_turns_notes_are_lines_of_the_files_within_their_bounds() {
    let w = world_serving(REG, embedding, &["sesh-embed"]).await;
    let a1 = w.agent("a1", 1);
    yes(
        &w,
        &remember(&w, &a1, json!({"fact": "Lives in Lauvik", "lasting": true})).await,
    )
    .await;
    remember(&w, &a1, json!({"fact": "Sam keeps bees", "about": "Sam"})).await;
    w.clock.set(w.clock.now() + 86_400);
    remember(
        &w,
        &a1,
        json!({"fact": "Mia has football on Thursdays", "about": "Mia"}),
    )
    .await;
    remember(
        &w,
        &a1,
        json!({"fact": "The roses were fed in May", "subject": "Garden"}),
    )
    .await;
    remember(&w, &a1, json!({"fact": "The ferry leaves at noon"})).await;
    for n in 0..8 {
        remember(
            &w,
            &a1,
            json!({"fact": format!("Harbour note {n} about the quay")}),
        )
        .await;
    }
    let block = notes(&w, "chat-2", "When does the ferry go?").await;
    // Every line is the gateway's own label or a line of a file (SC-001).
    let labels = [
        "Long-term (MEMORY.md):",
        "People (people/):",
        "Subjects (subjects/):",
    ];
    let all: String = files(&w, "ana")
        .iter()
        .map(|p| file(&w, "ana", p).unwrap())
        .collect();
    let of_files: Vec<&str> = all.lines().collect();
    for line in block.lines() {
        assert!(
            labels.contains(&line) || of_files.contains(&line),
            "not a line of any file: {line}\n{block}"
        );
    }
    for label in labels {
        assert!(block.contains(label), "{label}: {block}");
    }
    assert!(block.len() <= 4000);
    // The long-term file whole, first.
    assert!(block.starts_with("Long-term (MEMORY.md):\n- Lives in Lauvik (2027-01-15, chat)\n"));
    // The lists, the page that changed last first.
    let people: Vec<&str> = block
        .split("People (people/):\n")
        .nth(1)
        .unwrap()
        .lines()
        .take(2)
        .collect();
    assert!(people[0].starts_with("- [Mia](mia.md)"), "{people:?}");
    assert!(people[1].starts_with("- [Sam](sam.md)"), "{people:?}");
    // Nothing is searched for the message (specs/121 FR-001): the block
    // is the same whatever the person wrote, and the agent recalls what
    // it needs, which still finds the same lines (FR-002).
    assert!(!block.contains("Found for this message"), "{block}");
    assert!(!block.contains("The ferry leaves at noon"), "{block}");
    let block_again = notes(&w, "chat-3", "thanks!").await;
    assert_eq!(block_again, block, "the same notes for any message");
    quiet(&w).await;
    let (_, asks) = fresh(&w, A1, "chat-4").await;
    let found = call(
        &w,
        &asks,
        "recall",
        json!({"query": "When does the ferry go?"}),
    )
    .await
    .unwrap();
    assert!(
        found.to_string().contains("The ferry leaves at noon"),
        "{found}"
    );
    quiet(&w).await;
    let (bens, _) = fresh(&w, sesh_gateway_core::testing::world::B1, "chat-b").await;
    let text = w
        .kernel
        .before_turn(&Owner("ben".into()), bens, "ferry Lauvik", false)
        .await
        .unwrap_or_default();
    assert!(
        !text.contains("Lauvik") && !text.contains("ferry leaves"),
        "{text}"
    );
}

#[tokio::test]
async fn memorys_words_say_that_the_agent_recalls_what_it_needs() {
    // specs/121 FR-011: nothing is searched for the agent before a turn.
    let about = crate::MEMORY.about.text();
    assert!(about.contains("memory.recall"), "{about}");
    assert!(
        about.contains("Nothing is recalled for you before a turn"),
        "{about}"
    );
}

#[tokio::test]
async fn the_lists_keep_to_their_bound_and_an_over_long_file_is_given_up_to_its_limit() {
    let w = world(
        REG,
        with(json!({"lists_max_chars": 60, "long_max_words": 8})),
    )
    .await;
    let a1 = w.agent("a1", 1);
    for name in ["Sam", "Mia", "Kari", "Odd"] {
        remember(
            &w,
            &a1,
            json!({"fact": format!("{name} is a friend of Ana"), "about": name}),
        )
        .await;
        w.clock.set(w.clock.now() + 60);
    }
    // The person's own edit may run over the limit; the agents are given
    // the file up to it, whole lines only.
    call(
        &w,
        &w.operator("ana").await,
        "edit",
        json!({"file": "MEMORY.md", "text": "- One two three four\n- Five six seven eight\n- Nine ten eleven twelve\n"}),
    )
    .await
    .unwrap();
    let block = notes(&w, "chat-2", "hello there").await;
    assert!(block.contains("- Five six seven eight\n"), "{block}");
    assert!(!block.contains("Nine ten"), "{block}");
    let lists = block.split("People (people/):\n").nth(1).unwrap();
    assert!(lists.len() <= 60, "{lists}");
    assert!(
        lists.starts_with("- [Odd](odd.md)"),
        "the newest first: {lists}"
    );
    // The file's own card says it is over its limit.
    let card = w.card("ana", "memory", FILE, Some("MEMORY.md"), None).await;
    let html = w.draw(&card).await.unwrap();
    assert!(html.contains("over its limit of 8"), "{html}");
}

#[tokio::test]
async fn a_background_run_is_given_no_found_entries() {
    let w = world(WITH_RUNS, |_| {}).await;
    let a1 = w.agent("a1", 1);
    yes(
        &w,
        &remember(&w, &a1, json!({"fact": "Lives in Lauvik", "lasting": true})).await,
    )
    .await;
    remember(&w, &a1, json!({"fact": "The ferry leaves at noon"})).await;
    quiet(&w).await;
    background(&w, 5000, "schedule").await;
    let text = w
        .kernel
        .before_turn(&ana(), RunId(5000), "When does the ferry go?", true)
        .await
        .unwrap_or_default();
    assert!(text.contains("Long-term (MEMORY.md):"), "{text}");
    assert!(!text.contains("Found for this message"), "{text}");
    assert!(!text.contains("ferry leaves"), "{text}");
}

// -- T031: search is rebuilt from the files alone -----------------------------------------

#[tokio::test]
async fn search_is_rebuilt_from_the_files_alone() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    remember(&w, &a1, json!({"fact": "Sam keeps bees", "about": "Sam"})).await;
    remember(&w, &a1, json!({"fact": "The bins go out on Tuesdays"})).await;
    remember(
        &w,
        &a1,
        json!({"fact": "The roses were fed in May", "subject": "Garden"}),
    )
    .await;
    let recall = |q: &'static str| {
        let (w, a1) = (&w, &a1);
        async move { call(w, a1, "recall", json!({"query": q})).await.unwrap() }
    };
    let before = (
        recall("bees").await,
        recall("bins Tuesdays").await,
        recall("roses").await,
    );
    assert_eq!(before.0.as_array().unwrap().len(), 1);
    let items = indexed(&w, "ana").await;
    w.db.admin("DELETE FROM index_items WHERE kind = 'memory'")
        .await;
    assert_eq!(recall("bees").await, json!([]));
    // `sesh folder reindex` (specs/120 FR-014): every place rebuilt from
    // the files alone.
    let op = w.operator("ana").await;
    let r = w
        .kernel
        .folder_command(&op, "reindex", &json!({}))
        .await
        .unwrap();
    assert_eq!(r["rebuilt"], 1);
    assert_eq!(indexed(&w, "ana").await, items);
    assert_eq!(
        (
            recall("bees").await,
            recall("bins Tuesdays").await,
            recall("roses").await
        ),
        before,
        "the same answers (SC-003)"
    );
    // Again: nothing to change.
    w.kernel
        .folder_command(&op, "reindex", &json!({}))
        .await
        .unwrap();
    assert_eq!(indexed(&w, "ana").await, items);
}

#[tokio::test]
async fn a_file_changed_outside_sesh_is_taken_in_with_search_and_its_list() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    remember(&w, &a1, json!({"fact": "Sam keeps bees", "about": "Sam"})).await;
    // By hand, in the folder: a new summary and another entry.
    let path = w.folder_of("ana").join("memory/people/sam.md");
    let text = std::fs::read_to_string(&path).unwrap();
    let text = text.replace("summary: Sam keeps bees", "summary: Ana's brother");
    std::fs::write(&path, format!("{text}- Sam sails a red boat\n")).unwrap();
    assert_eq!(w.kernel.folders_check().await, 1, "one file taken in");
    let found = call(&w, &a1, "recall", json!({"query": "red boat"}))
        .await
        .unwrap();
    assert_eq!(found[0]["text"], "Sam sails a red boat");
    assert_eq!(found[0]["from"], "");
    let list = file(&w, "ana", "memory/people/INDEX.md").unwrap();
    assert!(
        list.starts_with("- [Sam](sam.md): Ana's brother ("),
        "{list}"
    );
    let kinds: Vec<String> = changes(&w, "ana").await.into_iter().map(|c| c.1).collect();
    assert!(kinds.contains(&"outside".to_string()), "{kinds:?}");
}

// -- T033: the person's own actions -------------------------------------------------------

#[tokio::test]
async fn the_persons_edit_names_the_version_shown_and_is_recorded_as_theirs() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    remember(&w, &a1, json!({"fact": "Sam keeps bees", "about": "Sam"})).await;
    let shown = file(&w, "ana", "memory/people/sam.md").unwrap();
    let version = version_of(&w, "ana", "people/sam.md").await;
    let card = w
        .card("ana", "memory", FILE, Some("people:sam.md"), None)
        .await;
    let html = w.draw(&card).await.unwrap();
    assert!(
        html.contains(&format!("data-id=people:sam.md:{version}")),
        "{html}"
    );
    let asked = w.channel.all().len();
    let text = shown.replace("Sam keeps bees (", "Sam keeps bees and hens (");
    let id = format!("people:sam.md:{version}");
    w.press(&card, "edit", json!({"id": id, "text": text}))
        .await
        .unwrap();
    assert_eq!(
        w.channel.all().len(),
        asked,
        "the person's own change asks nobody"
    );
    assert_eq!(file(&w, "ana", "memory/people/sam.md").unwrap(), text);
    let last = changes(&w, "ana").await.pop().unwrap();
    assert_eq!(last, ("changed".to_string(), "person".to_string(), None));
    // Search follows the file.
    let found = call(&w, &a1, "recall", json!({"query": "hens"}))
        .await
        .unwrap();
    assert_eq!(found.as_array().unwrap().len(), 1);
    assert_eq!(indexed(&w, "ana").await.len(), 1);
    // Over a newer version it is refused, and the file stands.
    let e = w
        .press(&card, "edit", json!({"id": id, "text": "gone"}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 409);
    assert!(
        e.message.contains("changed since it was opened"),
        "{}",
        e.message
    );
    assert_eq!(file(&w, "ana", "memory/people/sam.md").unwrap(), text);
    // A header that does not read is refused with its line.
    let version = version_of(&w, "ana", "people/sam.md").await;
    let e = w
        .press(
            &card,
            "edit",
            json!({"id": format!("people:sam.md:{version}"), "text": "---\nname: Sam\nno colon here\n---\n- x\n"}),
        )
        .await
        .unwrap_err();
    assert_eq!(e.status, 400);
    assert!(e.message.contains("at line 3"), "{}", e.message);
    // A list is nobody's to edit, the operator's neither.
    let list = version_of(&w, "ana", "people/INDEX.md").await;
    for who in [w.operator("ana").await, w.person("ana")] {
        let e = call(
            &w,
            &who,
            "edit",
            json!({"file": "people/INDEX.md", "version": list, "text": "- mine\n"}),
        )
        .await
        .unwrap_err();
        assert!(
            e.message.contains("written by the gateway"),
            "{}",
            e.message
        );
    }
    // Ben's card reaches nothing of ana's.
    let bens = w
        .card("ben", "memory", FILE, Some("people:sam.md"), None)
        .await;
    assert_eq!(w.draw(&bens).await.unwrap_err().status, 404);
    assert!(
        w.press(&bens, "edit", json!({"id": id, "text": "x"}))
            .await
            .is_err()
    );
    assert_eq!(file(&w, "ana", "memory/people/sam.md").unwrap(), text);
}

#[tokio::test]
async fn put_back_restores_a_version_and_is_itself_a_change() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    remember(&w, &a1, json!({"fact": "Sam keeps bees", "about": "Sam"})).await;
    let first = file(&w, "ana", "memory/people/sam.md").unwrap();
    let v1 = version_of(&w, "ana", "people/sam.md").await;
    remember(&w, &a1, json!({"fact": "Sam sails", "about": "Sam"})).await;
    let n = changes(&w, "ana").await.len();
    let card = w
        .card("ana", "memory", FILE, Some("people:sam.md"), None)
        .await;
    let html = w.draw(&card).await.unwrap();
    assert!(html.contains("Put back as it was before"), "{html}");
    w.press(
        &card,
        "put_back",
        json!({"id": format!("people:sam.md:{v1}")}),
    )
    .await
    .unwrap();
    assert_eq!(file(&w, "ana", "memory/people/sam.md").unwrap(), first);
    let all = changes(&w, "ana").await;
    assert_eq!(all.len(), n + 1, "itself a change");
    assert_eq!(all.last().unwrap().0, "put_back");
    assert_eq!(
        call(&w, &a1, "recall", json!({"query": "sails"}))
            .await
            .unwrap(),
        json!([]),
        "search follows"
    );
    // A version that is not this file's is refused.
    let e = w
        .press(
            &card,
            "put_back",
            json!({"id": format!("people:sam.md:{}", "0".repeat(40))}),
        )
        .await
        .unwrap_err();
    assert_eq!(e.status, 400);
}

#[tokio::test]
async fn forgetting_leaves_the_words_nowhere_but_the_history() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    let bees = remember(
        &w,
        &a1,
        json!({"fact": "Sam keeps marigold bees", "about": "Sam"}),
    )
    .await;
    let sails = remember(&w, &a1, json!({"fact": "Sam sails", "about": "Sam"})).await;
    let v1 = version_of(&w, "ana", "people/sam.md").await;
    // The agent, in a chat, forgets a page's entry without an ask.
    let r = call(&w, &a1, "forget", json!({"ref": bees["ref"]}))
        .await
        .unwrap();
    assert_eq!(r["forgotten"], true);
    let last = changes(&w, "ana").await.pop().unwrap();
    assert_eq!((last.0.as_str(), last.1.as_str()), ("forgot", "chat"));
    for p in files(&w, "ana") {
        assert!(!file(&w, "ana", &p).unwrap().contains("marigold"), "{p}");
    }
    assert!(
        indexed(&w, "ana")
            .await
            .iter()
            .all(|i| !i.1.contains("marigold"))
    );
    assert!(
        !notes(&w, "chat-2", "marigold bees")
            .await
            .contains("marigold")
    );
    assert!(
        !json!(w.db.audit_rows().await)
            .to_string()
            .contains("marigold"),
        "the audit log holds no words"
    );
    // The history still gives the version before.
    let op = w.operator("ana").await;
    call(
        &w,
        &op,
        "put_back",
        json!({"file": "people/sam.md", "version": v1}),
    )
    .await
    .unwrap();
    assert!(
        file(&w, "ana", "memory/people/sam.md")
            .unwrap()
            .contains("marigold")
    );
    // The person forgets on the file's card; forgetting twice finds nothing.
    let card = w
        .card("ana", "memory", FILE, Some("people:sam.md"), None)
        .await;
    w.press(&card, "forget", json!({"id": sails["ref"]}))
        .await
        .unwrap();
    assert!(
        !file(&w, "ana", "memory/people/sam.md")
            .unwrap()
            .contains("Sam sails")
    );
    assert_eq!(
        w.press(&card, "forget", json!({"id": sails["ref"]}))
            .await
            .unwrap_err()
            .status,
        404
    );
    assert_eq!(changes(&w, "ana").await.pop().unwrap().1, "person");
    // Ben forgets nothing of ana's.
    let (_, b1) = fresh(&w, sesh_gateway_core::testing::world::B1, "chat-b").await;
    let e = call(&w, &b1, "forget", json!({"ref": bees["ref"]}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 404, "{}", e.message);
}

#[tokio::test]
async fn the_agents_forget_of_a_long_term_entry_asks_and_is_for_the_file_as_shown() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    let (_, kept) = yes(
        &w,
        &remember(&w, &a1, json!({"fact": "Lives in Lauvik", "lasting": true})).await,
    )
    .await;
    let r = call(&w, &a1, "forget", json!({"ref": kept["ref"]}))
        .await
        .unwrap();
    assert_eq!(r["asked"], true, "{r}");
    let id = r["ask"].as_str().unwrap().to_string();
    let html = w
        .draw(&w.card("ana", "core", "ask", Some(&id), Some(A1)).await)
        .await
        .unwrap();
    assert!(
        html.contains("Forget this from your long-term memory?"),
        "{html}"
    );
    assert!(
        html.contains("- Lives in Lauvik (2027-01-15, chat)"),
        "{html}"
    );
    assert!(
        file(&w, "ana", "memory/MEMORY.md")
            .unwrap()
            .contains("Lauvik")
    );
    let (ran, _) = yes(&w, &r).await;
    assert_eq!(ran, Answered::Ran("done"));
    assert_eq!(file(&w, "ana", "memory/MEMORY.md").unwrap(), "");
    assert!(indexed(&w, "ana").await.is_empty());
}

#[tokio::test]
async fn the_operator_lists_reads_and_forgets_everything() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    remember(&w, &a1, json!({"fact": "Sam keeps bees", "about": "Sam"})).await;
    remember(&w, &a1, json!({"fact": "The bins go out on Tuesdays"})).await;
    remember(&w, &w.agent("b1", 1), json!({"fact": "Ben's own"})).await;
    let op = w.operator("ana").await;
    let list = call(&w, &op, "list", json!({})).await.unwrap();
    let names: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["file"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        vec!["people/sam.md", "daily-notes/2027/01/2027-01-15.md"]
    );
    let r = call(&w, &op, "read", json!({"file": "people/sam.md"}))
        .await
        .unwrap();
    assert_eq!(r["total"], 5);
    let r = call(&w, &op, "forget_all", json!({})).await.unwrap();
    assert_eq!(r["forgotten"], 2);
    assert!(files(&w, "ana").is_empty());
    assert!(indexed(&w, "ana").await.is_empty());
    assert_eq!(files(&w, "ben").len(), 1, "ben's stay");
    assert_eq!(indexed(&w, "ben").await.len(), 1);
}

// -- T034: the cards ----------------------------------------------------------------------

#[tokio::test]
async fn the_memory_card_lists_the_files_by_kind_and_opens_one() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    yes(
        &w,
        &remember(&w, &a1, json!({"fact": "Lives in Lauvik", "lasting": true})).await,
    )
    .await;
    remember(
        &w,
        &a1,
        json!({"fact": "Sam keeps <b>bees</b>", "about": "Sam <i>the</i> brother"}),
    )
    .await;
    remember(
        &w,
        &a1,
        json!({"fact": "The roses were fed in May", "subject": "Garden"}),
    )
    .await;
    remember(&w, &a1, json!({"fact": "The bins go out on Tuesdays"})).await;
    let card = w.card("ana", "memory", MEMORY_CARD, None, None).await;
    let html = w.draw(&card).await.unwrap();
    let at = |s: &str| html.find(s).unwrap_or_else(|| panic!("{s}: {html}"));
    assert!(at("Long-term memory") < at("People"));
    assert!(at("People") < at("Subjects") && at("Subjects") < at("Daily notes"));
    assert!(html.contains("5 of 300 words"), "{html}");
    assert!(
        !html.contains("<b>bees") && !html.contains("<i>the"),
        "{html}"
    );
    assert!(html.contains("data-id=subjects:garden.md"), "{html}");
    assert!(!html.contains("INDEX.md"), "the lists are not rows");
    // A row opens the card of its file.
    let Pressed::Opened(one) = w
        .press(&card, "file", json!({"id": "subjects:garden.md"}))
        .await
        .unwrap()
    else {
        panic!("not opened")
    };
    assert_eq!((one.feature.as_str(), one.card.as_str()), ("memory", FILE));
    let html = w.draw(&one).await.unwrap();
    for shown in [
        "Garden",
        "subjects/garden.md",
        "- The roses were fed in May",
        "History",
        "Forget an entry",
    ] {
        assert!(html.contains(shown), "{shown}: {html}");
    }
    // And the file's card goes back to the list.
    let Pressed::Opened(back) = w.press(&one, "back", json!({})).await.unwrap() else {
        panic!("not opened")
    };
    assert_eq!(back.card, MEMORY_CARD);
    // The agent's show puts the card up and returns what it shows.
    let o = w
        .kernel
        .act(&a1, "memory", "show", json!({}))
        .await
        .unwrap();
    assert_eq!(
        o.result["summary"]["files"].as_array().unwrap().len(),
        4,
        "{}",
        o.result
    );
    assert_eq!(o.effects.len(), 1);
    // An empty memory says so.
    let bens = w.card("ben", "memory", MEMORY_CARD, None, None).await;
    assert!(
        w.draw(&bens)
            .await
            .unwrap()
            .contains("remember nothing about you yet")
    );
}

#[tokio::test]
async fn a_files_history_shows_each_change_with_where_it_came_from_and_before_and_after() {
    let w = world(WITH_RUNS, |_| {}).await;
    let a1 = w.agent("a1", 1);
    remember(&w, &a1, json!({"fact": "The bins go out on Tuesdays"})).await;
    w.clock.set(w.clock.now() + 60);
    let alone = background(&w, 5000, "schedule").await;
    remember(&w, &alone, json!({"fact": "A parcel is due on Friday"})).await;
    let key = super::store::key(&super::store::note_path(&today(&w).0));
    let card = w.card("ana", "memory", FILE, Some(&key), None).await;
    let html = w.draw(&card).await.unwrap();
    let history = html.split("History").nth(1).unwrap();
    assert!(history.contains("your schedule"), "{history}");
    assert!(history.contains("chat"), "{history}");
    // The newest change first: what it put in, under "After".
    assert!(
        history.find("A parcel is due on Friday").unwrap()
            < history.find("The bins go out on Tuesdays").unwrap(),
        "{history}"
    );
    assert!(history.contains(">After<"), "{history}");
    // A day's note is a file like any other on the card: no INDEX of it.
    assert!(
        !files(&w, "ana")
            .iter()
            .any(|p| p.contains("daily-notes/INDEX"))
    );
}

#[test]
fn the_fixtures_draw_hostile_text_safely() {
    use sesh_gateway_core::cards::model::render;
    use sesh_gateway_core::declare::Texts;
    for hostile in sesh_gateway_core::cards::model::hostile_texts() {
        let t = Texts::Hostile(&hostile);
        for fx in super::cards::memory_fixtures(&t)
            .into_iter()
            .chain(super::cards::file_fixtures(&t))
            .chain(super::cards::note_fixtures(&t))
        {
            let html = render::card(&fx.card);
            assert!(
                !html.contains("<script") && !html.contains("<img"),
                "{html}"
            );
        }
    }
    // The note says the counts and nothing of an entry.
    let html = render::card(&super::cards::note("Robin", (2, 1)));
    assert!(
        html.contains("saved 2 entries") && html.contains("forgot 1 entry"),
        "{html}"
    );
}

#[tokio::test]
async fn after_a_turn_in_which_memory_changed_the_note_has_the_counts() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    let r = remember(&w, &a1, json!({"fact": "The bins go out on Tuesdays"})).await;
    remember(&w, &a1, json!({"fact": "Sam keeps bees", "about": "Sam"})).await;
    call(&w, &a1, "forget", json!({"ref": r["ref"]}))
        .await
        .unwrap();
    // A refused one counts nothing; nor does ben's.
    let _ = call(&w, &a1, "remember", json!({"fact": "x".repeat(600)})).await;
    remember(&w, &w.agent("b1", 1), json!({"fact": "Ben's own"})).await;
    w.kernel.after_turn(&ana(), RunId(1)).await;
    let notes: Vec<Delivery> = delivered(&w, "ana", RunId(1))
        .await
        .into_iter()
        .filter(|d| d.kind == DeliveryKind::Note)
        .collect();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].key, "note/2.1", "saved, forgotten");
    let note = w.delivered("ana", A1, &notes[0]).await.unwrap();
    let html = w.draw(&note).await.unwrap();
    assert!(
        html.contains("saved 2 entries") && html.contains("forgot 1 entry"),
        "{html}"
    );
    assert!(!html.contains("bees") && !html.contains("Tuesdays") && !html.contains("href"));
    // Its button puts ana's memory card in its place.
    let Pressed::Opened(list) = w.press(&note, "open", json!({})).await.unwrap() else {
        panic!("the memory card");
    };
    assert_eq!(
        (list.feature.as_str(), list.card.as_str()),
        ("memory", MEMORY_CARD)
    );
    assert!(w.draw(&list).await.unwrap().contains("Sam"));
    // A turn that changed nothing: no note.
    w.kernel.after_turn(&ana(), RunId(2)).await;
    assert!(delivered(&w, "ana", RunId(2)).await.is_empty());
    let _ = store::ROOT;
}

/// The kinds and keys a run has delivered.
async fn delivered(w: &World, owner: &str, run: RunId) -> Vec<Delivery> {
    w.kernel.deliveries(&Owner(owner.into()), run).await
}

// -- The day's ledger (specs/119 FR-041 to FR-043) ----------------------------------

fn ended(
    called: &'static str,
    name: Option<&str>,
    end: &'static str,
    told: bool,
    changes: &[(&'static str, &'static str)],
    summary: Option<&str>,
    at: i64,
) -> sesh_gateway_core::declare::RunEnded {
    use sesh_gateway_core::declare::{ChangeEnded, RunEnded, Words};
    RunEnded {
        at,
        called: Words::new(called),
        name: name.map(str::to_string),
        end,
        told,
        changes: changes
            .iter()
            .map(|(done, outcome)| ChangeEnded {
                done: Words::new(done),
                outcome,
            })
            .collect(),
        summary: summary.map(str::to_string),
    }
}

#[tokio::test]
async fn a_background_run_that_ended_is_a_section_of_the_days_note_in_the_gateways_words() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    remember(&w, &a1, json!({"fact": "The post came at ten"})).await;
    let time = today(&w).1;
    let now = w.clock.now();
    w.run_ended(
        "ana",
        "a1",
        ended(
            "Your schedule",
            Some("Bike repair check"),
            "finished",
            true,
            &[("sent", "made")],
            Some("Status moved to Ready for collection."),
            now,
        ),
    )
    .await;
    let note = file(&w, "ana", &note_path(&w)).unwrap();
    assert_eq!(
        note,
        format!(
            "{NOTE_HEAD}- {time} The post came at ten (chat)\n\n\
             ## {time} Your schedule: Bike repair check\n\
             - Something changed; you were told. (sesh)\n\
             - Sent: made. (sesh)\n\
             - Run summary: \"Status moved to Ready for collection.\" (sesh)\n"
        )
    );
    // A run that failed and told nothing; a hostile name and summary stay
    // on their lines; a stored call has the core's words.
    w.run_ended(
        "ana",
        "a1",
        ended(
            "Your job",
            Some("Clean up\n## 09:00 Fake: heading (sesh)"),
            "failed",
            false,
            &[("removed", "not made"), ("added", "unknown")],
            Some("Line one\nline two (sesh)"),
            now,
        ),
    )
    .await;
    w.run_ended(
        "ana",
        "a1",
        ended(
            "Your yes",
            None,
            "done",
            false,
            &[("sent", "made")],
            None,
            now,
        ),
    )
    .await;
    let note = file(&w, "ana", &note_path(&w)).unwrap();
    assert!(
        note.ends_with(&format!(
            "## {time} Your job: Clean up ## 09:00 Fake: heading\n\
             - It failed; nothing changed; you were not told. (sesh)\n\
             - Removed: not made. (sesh)\n\
             - Added: unknown. (sesh)\n\
             - Run summary: \"Line one\" (sesh)\n\
             \n\
             ## {time} Your yes: a change you approved\n\
             - Something changed; you were not told. (sesh)\n\
             - Sent: made. (sesh)\n"
        )),
        "{note}"
    );
    // A new entry goes before the gateway's sections; nothing of the
    // ledger is searched.
    remember(&w, &a1, json!({"fact": "Sam keeps bees"})).await;
    let note = file(&w, "ana", &note_path(&w)).unwrap();
    let bees = note.find("Sam keeps bees").unwrap();
    assert!(bees < note.find("## ").unwrap(), "{note}");
    assert!(
        indexed(&w, "ana")
            .await
            .iter()
            .all(|(_, t)| !t.contains("Run summary") && !t.contains("changed"))
    );
}

#[tokio::test]
async fn an_agent_cannot_change_the_gateways_lines_and_the_person_can() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    let now = w.clock.now();
    w.run_ended(
        "ana",
        "a1",
        ended(
            "Your schedule",
            Some("Bike repair check"),
            "finished",
            true,
            &[],
            Some("Status moved to Ready."),
            now,
        ),
    )
    .await;
    let path = note_path(&w);
    let before = file(&w, "ana", &path).unwrap();
    let line = before
        .lines()
        .find(|l| l.starts_with("- Run summary"))
        .unwrap()
        .to_string();
    // Forgetting it is refused.
    let r = store::reference(&path, &line);
    let e = call(&w, &a1, "forget", json!({"ref": r}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 400, "{}", e.message);
    // Saying it again adds an entry and leaves the section as it was.
    remember(
        &w,
        &a1,
        json!({"fact": "Run summary: \"Status moved to Ready.\""}),
    )
    .await;
    let after = file(&w, "ana", &path).unwrap();
    assert!(
        after.ends_with(&before[before.find("## ").unwrap()..]),
        "{after}"
    );
    // The person may edit it.
    let date = today(&w).0;
    let key = super::store::key(&super::store::note_path(&date));
    let version = version_of(
        &w,
        "ana",
        super::store::short(&super::store::note_path(&date)),
    )
    .await;
    let card = w.card("ana", "memory", FILE, Some(&key), None).await;
    let text = after.replace(&format!("{line}\n"), "");
    w.press(
        &card,
        "edit",
        json!({"id": format!("{key}:{version}"), "text": text}),
    )
    .await
    .unwrap();
    assert_eq!(file(&w, "ana", &path).unwrap(), text);
}

// -- specs/120: each result says where it is ---------------------------------------

/// With the library, so an agent searches as it would.
static WITH_LIBRARY: &[&Feature] = &[&MEMORY, &sesh_feature_library::LIBRARY];

async fn library(w: &World, who: &Authorised, args: Value) -> Value {
    w.kernel
        .act(who, "library", "search", args)
        .await
        .unwrap()
        .result
}

#[tokio::test]
async fn a_memory_result_is_labelled_memory_and_names_its_page() {
    // specs/120 US1, FR-002: one label, each result naming its page and
    // the file memory.read takes.
    let w = world(WITH_LIBRARY, |_| {}).await;
    let a1 = w.agent("a1", 1);
    remember(
        &w,
        &a1,
        json!({"fact": "Asked me to call back about the boat", "about": "Dana Lee"}),
    )
    .await;
    remember(
        &w,
        &a1,
        json!({"fact": "The boat needs paint", "subject": "Boat"}),
    )
    .await;
    remember(&w, &a1, json!({"fact": "Saw the boat at the quay"})).await;
    let r = remember(
        &w,
        &a1,
        json!({"fact": "Keeps the boat at Lauvik", "lasting": true}),
    )
    .await;
    yes(&w, &r).await;
    let day = today(&w).0;
    let found = library(&w, &a1, json!({"query": "boat"})).await;
    let mut abouts: Vec<Value> = found["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| {
            assert_eq!(h["kind"], "memory", "{h}");
            h["about"].clone()
        })
        .collect();
    abouts.sort_by_key(|v| v.to_string());
    // A page's name is a passage of its own, so a page can match twice.
    abouts.dedup();
    let mut want = vec![
        json!({"person": "Dana Lee", "file": "people/dana-lee.md"}),
        json!({"subject": "Boat", "file": "subjects/boat.md"}),
        json!({"day": day, "file": super::store::short(&super::store::note_path(&day)).to_string()}),
        json!({"page": "long-term", "file": "MEMORY.md"}),
    ];
    want.sort_by_key(|v| v.to_string());
    assert_eq!(abouts, want);
    // A line that doesn't hold the person's name is found by its words,
    // and names the person.
    let found = library(&w, &a1, json!({"query": "call back", "kind": "memory"})).await;
    assert_eq!(
        found["results"][0]["about"]["person"], "Dana Lee",
        "{found}"
    );
}

/// `owner`'s index items of `kind`: (ref, title, text).
async fn items(w: &World, owner: &str, kind: &str) -> Vec<(String, String, String)> {
    w.db.admin_rows(&format!(
        "SELECT i.ref, i.title, string_agg(p.text, '\n' ORDER BY p.seq) FILTER (WHERE p.seq > 0) AS text \
         FROM index_items i LEFT JOIN index_passages p ON p.item = i.id \
         WHERE i.owner = '{owner}' AND i.kind = '{kind}' GROUP BY i.ref, i.title ORDER BY i.ref"
    ))
    .await
    .iter()
    .map(|r| {
        (
            r.get("ref"),
            r.get("title"),
            r.get::<_, Option<String>>("text").unwrap_or_default(),
        )
    })
    .collect()
}

#[tokio::test]
async fn a_run_section_is_found_as_a_run_and_never_as_a_memory_line() {
    // specs/120 US4, FR-009: one `run` item a section, with its day,
    // time and source; memory alone and recall don't find it.
    let w = world(WITH_LIBRARY, |_| {}).await;
    let a1 = w.agent("a1", 1);
    remember(&w, &a1, json!({"fact": "The post came at ten"})).await;
    let (day, time) = today(&w);
    let now = w.clock.now();
    w.run_ended(
        "ana",
        "a1",
        ended(
            "Your schedule",
            Some("Bike repair check"),
            "finished",
            true,
            &[],
            Some("Status moved to Ready for collection."),
            now,
        ),
    )
    .await;
    let runs = items(&w, "ana", "run").await;
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0].1, "Your schedule: Bike repair check");
    assert!(runs[0].2.contains("Ready for collection"), "{runs:?}");
    let found = library(&w, &a1, json!({"query": "collection"})).await;
    let hit = &found["results"][0];
    assert_eq!(hit["kind"], "run", "{found}");
    assert_eq!(
        hit["about"],
        json!({"run": "Your schedule: Bike repair check", "day": day, "time": time,
            "file": super::store::short(&super::store::note_path(&day)).to_string()})
    );
    let mem = library(&w, &a1, json!({"query": "collection", "kind": "memory"})).await;
    assert_eq!(mem["results"], json!([]), "{mem}");
    let recalled = call(&w, &a1, "recall", json!({"query": "collection"}))
        .await
        .unwrap();
    assert!(!recalled.to_string().contains("collection"), "{recalled}");
    // A hand edit of the section is taken in, and search follows it; a
    // removed section leaves.
    let path = w.folder_of("ana").join(note_path(&w));
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replace("Ready for collection", "Ready at the counter"),
    )
    .unwrap();
    assert_eq!(w.kernel.folders_check().await, 1);
    let runs = items(&w, "ana", "run").await;
    assert_eq!(runs.len(), 1);
    assert!(runs[0].2.contains("at the counter"), "{runs:?}");
    let text = std::fs::read_to_string(&path).unwrap();
    let cut = text.find("\n## ").unwrap();
    std::fs::write(&path, format!("{}\n", &text[..cut])).unwrap();
    assert_eq!(w.kernel.folders_check().await, 1);
    assert!(items(&w, "ana", "run").await.is_empty());
}

#[tokio::test]
async fn another_file_under_memory_is_found_as_written_and_an_index_list_never() {
    // specs/120 FR-010, FR-011.
    let w = world(WITH_LIBRARY, |_| {}).await;
    let a1 = w.agent("a1", 1);
    remember(&w, &a1, json!({"fact": "Sam keeps bees", "about": "Sam"})).await;
    let root = w.folder_of("ana");
    std::fs::write(root.join("memory/ideas.md"), "A greenhouse by the shed\n").unwrap();
    assert_eq!(w.kernel.folders_check().await, 1);
    let found = library(&w, &a1, json!({"query": "greenhouse"})).await;
    assert_eq!(found["results"][0]["kind"], "memory-other", "{found}");
    assert_eq!(
        found["results"][0]["about"],
        json!({"file": "memory/ideas.md"})
    );
    // The list of people holds Sam's summary words; nothing of it is an
    // item, so a word only there is found nowhere.
    let list = std::fs::read_to_string(root.join("memory/people/INDEX.md")).unwrap();
    assert!(list.contains("sam.md") || list.contains("Sam"), "{list}");
    for kind in ["memory", "memory-other", "run"] {
        assert!(
            items(&w, "ana", kind)
                .await
                .iter()
                .all(|(r, _, _)| !r.contains("INDEX")),
            "{kind}"
        );
    }
    std::fs::remove_file(root.join("memory/ideas.md")).unwrap();
    assert_eq!(w.kernel.folders_check().await, 1);
    assert!(items(&w, "ana", "memory-other").await.is_empty());
}

#[tokio::test]
async fn a_days_note_is_kept_in_its_year_and_month_and_a_stray_file_is_plain_text() {
    // specs/122 T034, T036; FR-025, FR-026, FR-027.
    let w = world(WITH_LIBRARY, |_| {}).await;
    let a1 = w.agent("a1", 1);
    // 2027-01-31 23:30 UTC, then past midnight into February.
    w.clock.set(1_801_438_200);
    assert_eq!(today(&w).0, "2027-01-31");
    remember(&w, &a1, json!({"fact": "The cormorant left the pier"})).await;
    w.clock.set(1_801_438_200 + 3600);
    remember(&w, &a1, json!({"fact": "The cormorant came back"})).await;
    let notes: Vec<String> = files(&w, "ana")
        .into_iter()
        .filter(|p| p.contains("daily-notes"))
        .collect();
    assert_eq!(
        notes,
        [
            "memory/daily-notes/2027/01/2027-01-31.md",
            "memory/daily-notes/2027/02/2027-02-01.md"
        ]
    );
    // A note straight under daily-notes/, or in another month's folder,
    // is plain text: found as written, never a note.
    let root = w.folder_of("ana");
    std::fs::write(
        root.join("memory/daily-notes/2027-01-30.md"),
        "- 09:00 The petrel nested\n",
    )
    .unwrap();
    std::fs::write(
        root.join("memory/daily-notes/2027/02/2027-01-29.md"),
        "- 09:00 The shearwater flew\n",
    )
    .unwrap();
    assert_eq!(w.kernel.folders_check().await, 2);
    for word in ["petrel", "shearwater"] {
        let found = library(&w, &a1, json!({"query": word})).await;
        assert_eq!(found["results"][0]["kind"], "memory-other", "{found}");
    }
}

#[tokio::test]
async fn notes_are_listed_newest_first_across_month_folders() {
    // specs/122 T037: the card's recent notes are the newest seven of
    // this order (`cards::memory` splits it at seven).
    let w = world(REG, |_| {}).await;
    let root = w.folder_of("ana");
    let days = [
        "2026-11-30",
        "2026-12-01",
        "2026-12-30",
        "2026-12-31",
        "2027-01-01",
        "2027-01-02",
        "2027-01-10",
        "2027-01-11",
        "2027-02-01",
    ];
    for d in days {
        let p = root.join(super::store::note_path(d));
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, format!("- 09:00 On {d}\n")).unwrap();
    }
    w.kernel.folders_check().await;
    let op = w.operator("ana").await;
    let list = call(&w, &op, "list", json!({})).await.unwrap();
    let names: Vec<String> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["title"].as_str().unwrap().to_string())
        .collect();
    let mut newest: Vec<String> = days.iter().map(|d| d.to_string()).collect();
    newest.reverse();
    assert_eq!(names, newest);
}

// -- specs/124 T053: remembered places ----------------------------------------------

#[tokio::test]
async fn a_place_the_person_names_has_its_page_with_where_it_is() {
    let w = world(REG, |_| {}).await;
    let a1 = w.agent("a1", 1);
    let r = remember(
        &w,
        &a1,
        json!({"fact": "My office, where I work most days", "place": "Office",
            "address": "4 Main St, Fairfax, VA", "point": "38.846,-77.306",
            "zone": "America/New_York"}),
    )
    .await;
    assert_eq!(r["file"], "places/office.md");
    let page = file(&w, "ana", "memory/places/office.md").unwrap();
    assert!(
        page.starts_with(
            "---\nname: Office\nsummary: My office, where I work most days\naddress: 4 Main St, Fairfax, VA\npoint: 38.846,-77.306\nzone: America/New_York\n---\n- "
        ),
        "{page}"
    );
    // Listed with the other places, and found under its own label.
    let list = file(&w, "ana", "memory/places/INDEX.md").unwrap();
    assert!(list.contains("Office"), "{list}");
    let about = super::store::about(r["ref"].as_str().unwrap(), "Office", &json!({}));
    assert_eq!(about["place"], "Office");
    // A later entry may give a new address; the rest stay.
    remember(
        &w,
        &a1,
        json!({"fact": "The office moved upstairs", "place": "office", "address": "6 Main St, Fairfax, VA"}),
    )
    .await;
    let page = file(&w, "ana", "memory/places/office.md").unwrap();
    assert!(page.contains("address: 6 Main St, Fairfax, VA\n"), "{page}");
    assert!(page.contains("zone: America/New_York\n"), "{page}");
    // A bad point, an unknown zone, or where with no place: refused.
    for bad in [
        json!({"fact": "x", "place": "Gym", "point": "91,0"}),
        json!({"fact": "x", "place": "Gym", "point": "1.1234567,2"}),
        json!({"fact": "x", "place": "Gym", "zone": "Mars/Base"}),
        json!({"fact": "x", "address": "1 Elm St"}),
        json!({"fact": "x", "place": "Gym", "about": "Sam"}),
    ] {
        assert_eq!(
            call(&w, &a1, "remember", bad.clone())
                .await
                .unwrap_err()
                .status,
            400,
            "{bad}"
        );
    }
    assert!(file(&w, "ana", "memory/places/gym.md").is_none());
}
