//! Schedules' feature tier (specs/037 contract §13; ADR 0043 d23): its own
//! rules on a real Postgres, through the kernel as each surface reaches
//! it, with the core's scheduler driving its runs against a faked runtime
//! and Open WebUI. Each test names the ledger lines it checks.

use super::SCHEDULE;
use super::file::{self, Parts};
use super::source::RUN_WORDS;
use super::watch;
use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Ask, Does, Feature, ToolIn};
use crate::core::effects::{Delivery, DeliveryKind, Notification};
use crate::core::kernel::{RuleRequest, Settings};
use crate::core::runs::scheduler::{Reply, RuntimeFailed, Scheduler};
use crate::core::testing::fakes::{FakeChats, FakeRuntime};
use crate::core::testing::world::{A1, B1};
use crate::core::testing::world::{Pressed, START, World, world};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use std::sync::Arc;

static REG: &[&Feature] = &[&SCHEDULE];

/// The conformance walk's seed: one schedule of the owner's.
pub(super) struct ScheduleSeed;

pub(super) static SEED: ScheduleSeed = ScheduleSeed;

impl crate::core::declare::Seed for ScheduleSeed {
    fn seed<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        mark: &'a str,
    ) -> BoxFuture<'a, Result<crate::core::declare::Ids, Refusal>> {
        Box::pin(async move {
            let id = sesh_core::util::random_hex(16).unwrap();
            let agent = if cx.owner.as_str() == "ana" { A1 } else { B1 };
            // Its file, named by the same id, as a yes would have
            // written it.
            let text = file::write(&Parts {
                name: &id,
                when: "hourly",
                zone: "UTC",
                watch: None,
                skill: None,
                request: &format!("seeded {mark}"),
            });
            let slug = file::slug(&id);
            let version = cx
                .folder()
                .write(
                    "propose",
                    &[crate::core::folders::Write {
                        top: file::TOP,
                        path: &file::path(&slug),
                        from: None,
                        text: &text,
                        topic: None,
                    }],
                )
                .await?;
            super::store::insert(
                &cx.rows,
                &super::store::New {
                    id: &id,
                    agent,
                    path_digest: &digest(&slug),
                    version: &version[0],
                    chat: None,
                    next_run_at: cx.now + 3600,
                    ends_at: cx.now + 86_400 * 30,
                    rings: false,
                    now: cx.now,
                },
            )
            .await?;
            Ok(vec![("id", id)])
        })
    }
}

// -- Helpers -------------------------------------------------------------------

/// A world with the core's scheduler, its runtime and Open WebUI faked,
/// and no run in progress.
struct S {
    w: World,
    sched: Scheduler,
    rt: Arc<FakeRuntime>,
    chats: Arc<FakeChats>,
}

async fn s_with(tune: impl FnOnce(&mut Settings)) -> S {
    let w = world(REG, tune).await;
    end_chats(&w).await;
    let rt = Arc::new(FakeRuntime::default());
    let chats = Arc::new(FakeChats::default());
    let sched = Scheduler::new(w.kernel.clone(), rt.clone(), chats.clone());
    S {
        w,
        sched,
        rt,
        chats,
    }
}

async fn s() -> S {
    s_with(|_| {}).await
}

/// The same, with the agents' chats still in progress: a test ends them
/// (`end_chats`) before the scheduler runs anything.
async fn s_in_chats() -> S {
    let w = world(REG, |_| {}).await;
    let rt = Arc::new(FakeRuntime::default());
    let chats = Arc::new(FakeChats::default());
    let sched = Scheduler::new(w.kernel.clone(), rt.clone(), chats.clone());
    S {
        w,
        sched,
        rt,
        chats,
    }
}

/// Schedules' settings in a world's.
fn with(settings: Value) -> impl FnOnce(&mut Settings) {
    move |s| {
        s.features.insert("schedule".into(), settings);
    }
}

async fn end_chats(w: &World) {
    w.db.admin(
        "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 0 WHERE id < 1000",
    )
    .await;
}

/// The digest of a schedule file's path, by its file name.
fn digest(slug: &str) -> String {
    crate::core::folders::paths::digest(&path_of(slug))
}

/// A schedule file's path in a person's folder, by its file name.
fn path_of(slug: &str) -> String {
    format!("{}/{}", file::TOP, file::path(slug))
}

/// What a test's schedule is.
struct Is<'a> {
    name: &'a str,
    when: &'a str,
    watch: Option<&'a str>,
    skill: Option<&'a str>,
    request: &'a str,
}

const FERRY: Is<'static> = Is {
    name: "Ferry",
    when: "hourly",
    watch: None,
    skill: None,
    request: "Tell me the first sailing.",
};

/// The file of a schedule that is `is`, in UTC.
fn text_of(is: &Is<'_>) -> String {
    file::write(&Parts {
        name: is.name,
        when: is.when,
        zone: "UTC",
        watch: is.watch,
        skill: is.skill,
        request: is.request,
    })
}

/// A schedule of `owner`'s as if approved, due at `next`: its file in
/// their folder, the record of the change that wrote it, and its row at
/// that version.
async fn put(
    w: &World,
    id: &str,
    owner: &str,
    agent: &str,
    is: &Is<'_>,
    next: i64,
    ends: i64,
) -> String {
    let text = text_of(is);
    let slug = file::slug(is.name);
    assert_eq!(w.in_folder(owner, &path_of(&slug)), None, "{slug} is taken");
    w.behind(owner, &path_of(&slug), Some(&text));
    let version = crate::core::folders::git::blob_id(text.as_bytes());
    let digest = digest(&slug);
    w.db.admin(&format!(
        "INSERT INTO folder_changes (owner, feature, top, path_digest, to_version, action, \
         state, at, ended_at) VALUES ('{owner}', 'schedule', '{}', '{digest}', '{version}', \
         'propose', 'done', {START}, {START}); \
         INSERT INTO schedules (id, owner, agent, path_digest, version, state, next_run_at, \
         ends_at, period_secs, created_at) VALUES ('{id}', '{owner}', '{agent}', '{digest}', \
         '{version}', 'active', {next}, {ends}, {}, {START})",
        file::TOP,
        ends - START
    ))
    .await;
    id.to_string()
}

/// One that is `is`, under an id of its own.
async fn made(w: &World, owner: &str, agent: &str, is: &Is<'_>, next: i64, ends: i64) -> String {
    let id = sesh_core::util::random_hex(16).unwrap();
    put(w, &id, owner, agent, is, next, ends).await
}

/// The ferry schedule, running by `when`: named "Ferry", or "Ferry" and
/// a number where the owner has one already.
async fn schedule(w: &World, owner: &str, agent: &str, when: &str, next: i64, ends: i64) -> String {
    let n = (1..)
        .find(|n| {
            w.in_folder(owner, &path_of(&file::slug(&ferry_name(*n))))
                .is_none()
        })
        .unwrap();
    let is = Is {
        name: &ferry_name(n),
        when,
        ..FERRY
    };
    made(w, owner, agent, &is, next, ends).await
}

fn ferry_name(n: usize) -> String {
    if n == 1 {
        "Ferry".into()
    } else {
        format!("Ferry {n}")
    }
}

/// Schedule `id`'s file as the folder holds it now, by its name.
fn file_of(w: &World, owner: &str, name: &str) -> Option<String> {
    w.in_folder(owner, &path_of(&file::slug(name)))
}

/// A column of schedule `id`, as text.
async fn col(w: &World, id: &str, column: &str) -> Option<String> {
    w.db.admin_rows(&format!(
        "SELECT {column}::text AS v FROM schedules WHERE id = '{id}'"
    ))
    .await
    .first()
    .and_then(|r| r.get::<_, Option<String>>("v"))
}

async fn count(w: &World, sql: &str) -> i64 {
    w.db.admin_rows(sql).await[0].get::<_, i64>(0)
}

fn notes(w: &World) -> usize {
    w.channel
        .sent()
        .iter()
        .filter(|n| matches!(n, Notification::Noted { .. }))
        .count()
}

/// A script: `agent` makes `calls` of schedule's actions in its run, then
/// replies `reply`.
fn calls(
    w: &World,
    agent: &'static str,
    calls: Vec<(&'static str, Value)>,
    reply: &'static str,
) -> impl FnOnce(
    crate::core::runs::scheduler::RunRequest,
) -> BoxFuture<'static, Result<Reply, RuntimeFailed>>
+ Send
+ 'static {
    let k = w.kernel.clone();
    move |req| {
        Box::pin(async move {
            let who = k
                .agent(&crate::core::testing::world::token(agent), req.run)
                .unwrap();
            for (action, args) in calls {
                let _ = k.act(&who, "schedule", action, args).await;
            }
            Ok(Reply {
                text: reply.to_string(),
            })
        })
    }
}

fn fails() -> impl FnOnce(
    crate::core::runs::scheduler::RunRequest,
) -> BoxFuture<'static, Result<Reply, RuntimeFailed>>
+ Send
+ 'static {
    |_| Box::pin(async { Err(RuntimeFailed) })
}

fn ferry() -> Value {
    json!({"title": "Ferry", "request": "Tell me the first sailing.", "when": "Mon,Tue 07:00"})
}

/// The ask card for ask `id`, put up for a1.
async fn ask_card(w: &World, id: &str) -> crate::core::testing::world::TestCard {
    w.card("ana", "core", "ask", Some(id), Some(A1)).await
}

// -- The declaration ------------------------------------------------------------

#[tokio::test]
async fn the_declaration_is_what_it_should_be() {
    // L-RUN-005, L-RUN-008, L-RUN-012 (the gateway can't delete a schedule
    // or change what was approved), L-RUN-045
    let tool = |id: &str| {
        SCHEDULE
            .actions
            .iter()
            .find(|a| a.id == id)
            .unwrap()
            .surfaces
            .tool
    };
    for id in ["propose", "list", "show", "nothing", "edit"] {
        assert_eq!(tool(id), Some(ToolIn::AnyRun), "{id}");
    }
    // Cancel is a tool in the person's chat only, and always asks.
    assert_eq!(tool("cancel"), Some(ToolIn::ChatRun));
    // No tool pauses, resumes, extends or runs one, lets it ring in quiet
    // hours, or reads or sets the person's notifications.
    for id in [
        "pause",
        "resume",
        "extend",
        "run",
        "ring",
        "hush",
        "notifications",
        "set_notifications",
    ] {
        assert_eq!(tool(id), None, "{id}");
    }
    // No action of any surface takes a schedule's name, request, times
    // or agent but the proposal: an edit is a find-and-replace in its
    // file, which always asks and offers no standing rule.
    for a in SCHEDULE.actions {
        let input = a.run.input().unwrap();
        let props = input["properties"].as_object().cloned().unwrap_or_default();
        if a.id != "propose" {
            for k in ["title", "request", "when", "skill", "watch", "agent"] {
                assert!(!props.contains_key(k), "{}.{k}", a.id);
            }
        }
    }
    let e = SCHEDULE.actions.iter().find(|a| a.id == "edit").unwrap();
    let Does::Change(c) = &e.does else { panic!() };
    assert!(!c.standing && c.check.is_some());
    let Ask::Always(prompt) = &c.ask else {
        panic!("always asks")
    };
    assert!(prompt.about.is_some() && prompt.choices.is_empty());
    // Propose always asks, offers no standing rule, and the person alone
    // chooses where results go.
    let p = SCHEDULE.actions.iter().find(|a| a.id == "propose").unwrap();
    let Does::Change(c) = &p.does else { panic!() };
    assert!(!c.standing && c.check.is_some());
    let Ask::Always(prompt) = &c.ask else {
        panic!("always asks")
    };
    assert_eq!(prompt.choices.len(), 2);
    // Whether it may ring in quiet hours is the person's alone: no argument
    // ticks it.
    assert_eq!(
        prompt.choices[1].kind,
        crate::core::declare::ChoiceKind::Flag { from: None }
    );
    // Cancel always asks, offers no standing rule, and is asked about the
    // schedule's own row.
    let c = SCHEDULE.actions.iter().find(|a| a.id == "cancel").unwrap();
    let Does::Change(c) = &c.does else { panic!() };
    assert!(!c.standing && c.check.is_some());
    let Ask::Always(prompt) = &c.ask else {
        panic!("always asks")
    };
    assert!(prompt.about.is_some() && prompt.choices.is_empty());
    // The database holds it too: the gateway may delete no schedule, nor
    // change whose it is, its agent, its chat or which file is its own;
    // and the table holds none of what the file says.
    let w = world(REG, |_| {}).await;
    let r = &w
        .db
        .admin_rows(
            "SELECT has_table_privilege('sesh_test_gateway', 'schedules', 'DELETE') AS del, \
             has_column_privilege('sesh_test_gateway', 'schedules', 'path_digest', 'UPDATE') AS req, \
             has_column_privilege('sesh_test_gateway', 'schedules', 'owner', 'UPDATE') AS tr, \
             has_column_privilege('sesh_test_gateway', 'schedules', 'agent', 'UPDATE') AS ag, \
             has_column_privilege('sesh_test_gateway', 'schedules', 'chat', 'UPDATE') AS ch, \
             has_column_privilege('sesh_test_gateway', 'schedules', 'state', 'UPDATE') AS st",
        )
        .await[0];
    assert!(!r.get::<_, bool>("del"));
    assert!(!r.get::<_, bool>("req") && !r.get::<_, bool>("tr"));
    assert!(!r.get::<_, bool>("ag") && !r.get::<_, bool>("ch"));
    assert!(r.get::<_, bool>("st"));
    let held = count(
        &w,
        "SELECT count(*) FROM information_schema.columns WHERE table_name = 'schedules' \
         AND column_name IN ('name', 'request', 'trigger', 'recipe', 'skill', 'watch')",
    )
    .await;
    assert_eq!(held, 0);
}

// -- Proposing ----------------------------------------------------------------------

#[tokio::test]
async fn a_proposal_asks_and_only_the_persons_yes_makes_it_where_they_chose() {
    // L-RUN-005, L-APR-057 (asked once, with no standing rule), the core's
    // approval choices (`Prompt::choices`, `cx.chosen`)
    let w = world(REG, |_| {}).await;
    let o = w
        .kernel
        .act(&w.agent("a1", 1), "schedule", "propose", ferry())
        .await
        .unwrap();
    assert_eq!(o.result["asked"], json!(true));
    let ask = o.result["ask"].as_str().unwrap().to_string();
    // The card asks, with the choice of where results go: this chat, or
    // the main chat with the agent by its display name.
    let card = ask_card(&w, &ask).await;
    let html = w.draw(&card).await.unwrap();
    assert!(html.contains("Post results in"), "{html}");
    assert!(html.contains("This chat") && html.contains("My main chat with"));
    assert!(html.contains("Robin"));
    assert!(html.contains("Tell me the first sailing."));
    assert!(
        !html.contains("holds more than the summary shows"),
        "{html}"
    );
    // A chat's ask names no job or schedule (specs/091 FR-003).
    assert!(!html.contains("outside any chat"), "{html}");
    assert_eq!(count(&w, "SELECT count(*) FROM schedules").await, 0);
    // No standing rule can allow it, and nobody makes one without the yes.
    let rule = w
        .kernel
        .make_rule(
            &w.operator("ana").await,
            RuleRequest {
                agent: None,
                action: "schedule.propose".into(),
                scope: json!({}),
                effect: "allow".into(),
                expires_at: None,
            },
        )
        .await;
    assert_eq!(rule.unwrap_err().status, 400);
    let direct = w
        .kernel
        .act(&w.person("ana"), "schedule", "propose", ferry())
        .await;
    assert_eq!(direct.unwrap_err().status, 400, "only the yes makes one");
    // The yes, choosing the main chat.
    let said = w.press(&card, "yes", json!({"choice_0": "main"})).await;
    assert!(matches!(said, Ok(Pressed::Said(m)) if m == "Approved, and done."));
    let row = &w
        .db
        .admin_rows("SELECT agent::text AS agent, chat, state, next_run_at, rings FROM schedules")
        .await[0];
    assert_eq!(row.get::<_, String>("agent"), A1);
    assert_eq!(row.get::<_, Option<String>>("chat"), None);
    assert!(
        !row.get::<_, bool>("rings"),
        "unticked unless the person ticks it"
    );
    assert_eq!(row.get::<_, String>("state"), "active");
    assert!(row.get::<_, i64>("next_run_at") > START);
    assert!(
        html.contains("It may notify me during quiet hours"),
        "{html}"
    );
    // Another, choosing nothing: this chat, the one the ask was made in.
    let o = w
        .kernel
        .act(
            &w.agent("a1", 2),
            "schedule",
            "propose",
            json!({"title": "Bins", "request": "Remind me of the bins.", "when": "daily"}),
        )
        .await
        .unwrap();
    let ask = o.result["ask"].as_str().unwrap().to_string();
    let card = ask_card(&w, &ask).await;
    w.press(&card, "yes", json!({})).await.unwrap();
    let chats: Vec<Option<String>> =
        w.db.admin_rows("SELECT chat FROM schedules ORDER BY created_at")
            .await
            .iter()
            .map(|r| r.get("chat"))
            .collect();
    assert!(chats.contains(&Some("chat-a1-2".into())), "{chats:?}");
    // Nothing of the request is in the audit log.
    let audit: Vec<String> =
        w.db.admin_rows("SELECT args_summary::text AS a, coalesce(reason, '') AS r FROM audit")
            .await
            .iter()
            .map(|r| format!("{} {}", r.get::<_, String>("a"), r.get::<_, String>("r")))
            .collect();
    assert!(
        audit
            .iter()
            .all(|a| !a.contains("first sailing") && !a.contains("bins")),
        "{audit:?}"
    );
}

#[tokio::test]
async fn a_bad_proposal_is_refused_before_anyone_is_asked() {
    // L-RUN-044, L-RUN-047, L-APR-057 (schedule's half), L-EGR-049
    let w = world(REG, with(json!({"max_per_owner": 1}))).await;
    for bad in [
        // No when, and a field nobody knows: not a call at all.
        json!({"title": "x", "request": "y"}),
        json!({"title": "x", "request": "y", "when": "hourly", "run": "rm -rf"}),
        // A when that is no calendar line, names a zone of its own, comes
        // too often or never comes.
        json!({"title": "x", "request": "y", "when": "every friday"}),
        json!({"title": "x", "request": "y", "when": "25:00"}),
        json!({"title": "x", "request": "y", "when": "Mon 07:00 Europe/Oslo"}),
        json!({"title": "x", "request": "y", "when": "*:0/5"}),
        json!({"title": "x", "request": "y", "when": "2020-01-01 09:00"}),
        json!({"title": "x", "request": "y", "when": "hourly", "ends": "2020-01-01"}),
        json!({"title": "x", "request": "y", "when": "hourly", "ends": "next week"}),
        json!({"title": "x", "request": "y", "when": "hourly", "watch": "http://192.168.1.1/admin"}),
        json!({"title": "x", "request": "y", "when": "hourly", "watch": "file:///etc/passwd"}),
    ] {
        let r = w
            .kernel
            .act(&w.agent("a1", 1), "schedule", "propose", bad.clone())
            .await;
        assert_eq!(r.unwrap_err().status, 400, "{bad}");
    }
    assert!(w.channel.all().is_empty(), "nobody was asked");
    // The cap: ana has one already; ben's don't count for her.
    let one = schedule(&w, "ana", A1, "hourly", START + 60, START + 86_400).await;
    schedule(&w, "ben", B1, "hourly", START + 60, START + 86_400).await;
    let r = w
        .kernel
        .act(&w.agent("a1", 1), "schedule", "propose", ferry())
        .await;
    assert_eq!(r.unwrap_err().status, 409);
    assert!(w.channel.all().is_empty());
    let checked = count(
        &w,
        "SELECT count(*) FROM audit WHERE reason LIKE 'refused before anyone was asked%'",
    )
    .await;
    assert_eq!(
        checked, 10,
        "each bad one but the two that are no call, then the cap"
    );
    // An ended one frees its place.
    w.kernel
        .act(
            &w.operator("ana").await,
            "schedule",
            "cancel",
            json!({"id": one}),
        )
        .await
        .unwrap();
    let r = w
        .kernel
        .act(&w.agent("a1", 1), "schedule", "propose", ferry())
        .await
        .unwrap();
    assert_eq!(r.result["asked"], json!(true));
}

// -- Runs ---------------------------------------------------------------------------

#[tokio::test]
async fn a_due_schedule_runs_once_and_posts_with_its_card_unless_nothing_is_to_be_told() {
    // L-RUN-001 (a schedule's), L-RUN-049, L-CRD-024 (the schedule's card
    // first on its result), L-RUN-046
    let s = s().await;
    let w = &s.w;
    let id = schedule(w, "ana", A1, "hourly", START + 60, START + 30 * 86_400).await;
    // Not before its time.
    assert_eq!(s.sched.tick().await.started, 0);
    w.clock.set(START + 60);
    s.rt.reply(A1, "The first sailing is at 06:10.");
    assert_eq!(s.sched.tick().await.started, 1);
    let seen = s.rt.seen();
    assert_eq!(seen[0].words.text(), RUN_WORDS.text());
    assert_eq!(seen[0].request, "Tell me the first sailing.");
    let posts = s.chats.posts();
    assert_eq!(posts.len(), 1);
    assert!(posts[0].0.text.contains("The first sailing is at 06:10."));
    assert_eq!(
        posts[0].0.effects.first(),
        Some(&Delivery {
            kind: DeliveryKind::Show,
            feature: "schedule".into(),
            key: format!("list/{id}"),
        })
    );
    // Once: its next time is an hour on, counted from when it was due.
    assert_eq!(s.sched.tick().await.started, 0);
    assert_eq!(
        col(w, &id, "next_run_at").await,
        Some((START + 3600).to_string())
    );
    assert_eq!(col(w, &id, "last_end").await.as_deref(), Some("finished"));
    // Nothing worth telling: nothing is posted, and nobody notified.
    w.clock.set(START + 3660);
    s.rt.then(
        A1,
        calls(w, A1, vec![("nothing", json!({}))], "nothing new"),
    );
    let before = w.channel.sent().len();
    assert_eq!(s.sched.tick().await.started, 1);
    assert_eq!(s.chats.posts().len(), 1);
    assert_eq!(w.channel.sent().len(), before);
    // Outside a scheduled run it does nothing, and says so.
    let w2 = world(REG, |_| {}).await;
    let o = w2
        .kernel
        .act(&w2.agent("a1", 1), "schedule", "nothing", json!({}))
        .await
        .unwrap();
    assert_eq!(o.result["noted"], json!(false));
    // A schedule's own "nothing" is no change made: its run's record
    // keeps it as a read.
    let does: Vec<String> =
        w.db.admin_rows("SELECT does FROM run_entries WHERE action = 'nothing'")
            .await
            .iter()
            .map(|r| r.get("does"))
            .collect();
    assert_eq!(does, ["read"]);
}

#[tokio::test]
async fn a_scheduled_run_that_made_way_posts_nothing_and_waits_for_its_next_time() {
    // specs/104 FR-003: a chat stopped it; it is no failure and tells
    // nobody anything.
    let s = s().await;
    let w = &s.w;
    let id = schedule(w, "ana", A1, "hourly", START + 60, START + 30 * 86_400).await;
    w.clock.set(START + 60);
    s.rt.then(A1, |_| {
        Box::pin(async {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            Ok(Reply::default())
        })
    });
    let a1 = crate::core::cx::AgentId(A1.into());
    tokio::join!(s.sched.tick(), async {
        while s.rt.seen().is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        w.kernel.make_way(&a1);
    });
    assert!(s.chats.posts().is_empty(), "{:?}", s.chats.posts());
    assert_eq!(col(w, &id, "last_end").await.as_deref(), Some("made_way"));
    assert_eq!(col(w, &id, "failures").await.as_deref(), Some("0"));
    assert_eq!(
        col(w, &id, "next_run_at").await,
        Some((START + 3600).to_string())
    );
}

#[tokio::test]
async fn a_watched_page_is_looked_at_on_its_times() {
    // L-RUN-020, L-RUN-021, L-CNT-020; specs/108 US7 scenario 8, FR-048
    let s = s_with(with(json!({"pause_after": 2}))).await;
    let w = &s.w;
    let url = "https://93.184.216.34/schedule-watch-test";
    let id = made(
        w,
        "ana",
        A1,
        &Is {
            watch: Some(url),
            ..FERRY
        },
        START + 3600,
        START + 30 * 86_400,
    )
    .await;
    let hour = |n: i64| START + 3600 + n * 3600;
    // Before its time the page isn't looked at.
    watch::tests::set(url, Ok("Status:  In transit"));
    w.clock.set(START + 1800);
    assert_eq!(s.sched.tick().await.started, 0);
    assert_eq!(col(w, &id, "page_digest").await.as_deref(), Some(""));
    // The first look, at its first time, records it; nothing runs.
    w.clock.set(hour(0));
    assert_eq!(s.sched.tick().await.started, 0);
    let first = col(w, &id, "page_digest").await.unwrap();
    assert_eq!(first, watch::digest("Status: In transit"));
    // A reflowed page is the same page.
    watch::tests::set(url, Ok("Status:\n In transit"));
    w.clock.set(hour(1));
    assert_eq!(s.sched.tick().await.started, 0);
    // A changed one runs once; its run fails, so the old digest stays.
    watch::tests::set(url, Ok("Status: Delivered"));
    w.clock.set(hour(2));
    s.rt.then(A1, fails());
    assert_eq!(s.sched.tick().await.started, 1);
    assert_eq!(col(w, &id, "page_digest").await.unwrap(), first);
    // So the change is found again, and this time kept.
    w.clock.set(hour(3));
    s.rt.reply(A1, "It was delivered.");
    assert_eq!(s.sched.tick().await.started, 1);
    assert_eq!(
        col(w, &id, "page_digest").await.unwrap(),
        watch::digest("Status: Delivered")
    );
    w.clock.set(hour(4));
    assert_eq!(s.sched.tick().await.started, 0);
    // No text of the page is kept anywhere.
    let kept = count(
        w,
        "SELECT count(*) FROM schedules WHERE row_to_json(schedules)::text LIKE '%Delivered%'",
    )
    .await;
    assert_eq!(kept, 0);
    // A page that can't be read fails, then pauses the watch, saying why.
    watch::tests::set(url, Err(()));
    w.clock.set(hour(5));
    s.sched.tick().await;
    assert_eq!(col(w, &id, "state").await.as_deref(), Some("active"));
    w.clock.set(hour(6));
    s.sched.tick().await;
    assert_eq!(col(w, &id, "state").await.as_deref(), Some("paused"));
    assert_eq!(col(w, &id, "paused_why").await.as_deref(), Some("failures"));
    let last = s.chats.posts().last().unwrap().0.clone();
    assert!(
        last.text.contains("failed 2 times in a row"),
        "{}",
        last.text
    );
    assert_eq!(notes(w), 1);
}

#[tokio::test]
async fn failures_in_a_row_pause_a_schedule_and_say_so() {
    // L-RUN-050, L-RUN-019 (the note's notification names nothing),
    // L-RUN-043 (the schedule's half)
    let s = s_with(with(json!({"pause_after": 2}))).await;
    let w = &s.w;
    let id = schedule(w, "ana", A1, "hourly", START + 60, START + 30 * 86_400).await;
    for n in 0..2 {
        w.clock.set(START + 60 + n * 3600);
        s.rt.then(A1, fails());
        assert_eq!(s.sched.tick().await.started, 1);
    }
    assert_eq!(col(w, &id, "state").await.as_deref(), Some("paused"));
    // Nothing is posted for a failed run; the pause is said in the chat
    // and by one notification that names nothing of the schedule.
    let posts = s.chats.posts();
    assert_eq!(posts.len(), 1, "{posts:?}");
    assert!(posts[0].0.text.starts_with("This schedule is paused"));
    assert_eq!(posts[0].0.effects[0].key, format!("list/{id}"));
    assert_eq!(notes(w), 1);
    assert_eq!(
        count(
            w,
            "SELECT count(*) FROM audit WHERE action = 'run' AND outcome = 'failed'"
        )
        .await,
        2,
        "each failed run is audited as failed"
    );
    // A paused schedule doesn't run; resuming forgets the failures.
    w.clock.set(START + 60 + 5 * 3600);
    assert_eq!(s.sched.tick().await.started, 0);
    w.kernel
        .act(&w.person("ana"), "schedule", "resume", json!({"id": id}))
        .await
        .unwrap();
    assert_eq!(col(w, &id, "failures").await.as_deref(), Some("0"));
    // Its agent loses the feature: the run is never started, and the
    // schedule pauses saying why (L-RUN-043).
    w.dir.change(|a, _| {
        for x in a.agents.iter_mut().filter(|x| x.id == A1) {
            x.features.clear();
        }
    });
    let next: i64 = col(w, &id, "next_run_at").await.unwrap().parse().unwrap();
    w.clock.set(next);
    let seen = s.rt.seen().len();
    s.sched.tick().await;
    assert_eq!(s.rt.seen().len(), seen, "the runtime was not called");
    assert_eq!(
        col(w, &id, "paused_why").await.as_deref(),
        Some("agent_gone")
    );
}

#[tokio::test]
async fn a_time_missed_while_the_agent_was_busy_is_skipped_and_counted() {
    // L-RUN-002 (a schedule's skipped time), L-RUN-046
    let s = s().await;
    let w = &s.w;
    let id = schedule(w, "ana", A1, "hourly", START + 60, START + 30 * 86_400).await;
    // a1 is in a chat: the run waits.
    let chat = w
        .kernel
        .start_chat(&crate::core::cx::AgentId(A1.into()), Some("c1"))
        .await
        .unwrap();
    w.clock.set(START + 60);
    assert_eq!(s.sched.tick().await.started, 0);
    // Its next time comes while it still waits: that one is skipped.
    w.clock.set(START + 3700);
    assert_eq!(s.sched.tick().await.started, 0);
    assert_eq!(col(w, &id, "skipped").await.as_deref(), Some("1"));
    assert_eq!(
        col(w, &id, "next_run_at").await,
        Some((START + 7200).to_string()),
        "the next hour, not an hour from now"
    );
    w.kernel
        .end_chat(&chat.owner, chat.run, false)
        .await
        .unwrap();
    w.clock.set(START + 7200);
    assert_eq!(s.sched.tick().await.started, 1);
}

#[tokio::test]
async fn a_schedule_ends_on_its_date_and_offers_an_extension_once() {
    // L-RUN-006, L-RUN-007
    let s = s().await;
    let w = &s.w;
    let id = schedule(
        w,
        "ana",
        A1,
        "daily",
        START + 30 * 86_400,
        START + 30 * 86_400,
    )
    .await;
    // Its last week: offered once, by a note with its card and one
    // notification.
    w.clock.set(START + 24 * 86_400);
    s.sched.tick().await;
    s.sched.tick().await;
    let posts = s.chats.posts();
    assert_eq!(posts.len(), 1);
    assert!(posts[0].0.text.contains("choose Extend on the card"));
    assert_eq!(posts[0].0.effects[0].key, format!("list/{id}"));
    assert_eq!(notes(w), 1);
    // The person extends it on the card: the same period again, never
    // past the limit from now; nothing else changes.
    let card = w.card("ana", "schedule", "list", Some(&id), Some(A1)).await;
    w.press(&card, "extend", json!({"id": id})).await.unwrap();
    let ends: i64 = col(w, &id, "ends_at").await.unwrap().parse().unwrap();
    assert_eq!(ends, START + 60 * 86_400);
    assert_eq!(
        file_of(w, "ana", "Ferry"),
        Some(text_of(&FERRY).replace("hourly", "daily"))
    );
    // Again and again: never past the limit from now, never earlier.
    let mut refused = None;
    for _ in 0..5 {
        if let Err(e) = w.press(&card, "extend", json!({"id": id})).await {
            refused = Some(e.status);
            break;
        }
    }
    assert_eq!(refused, Some(409));
    let capped: i64 = col(w, &id, "ends_at").await.unwrap().parse().unwrap();
    assert_eq!(
        capped,
        START + 24 * 86_400 + 90 * 86_400,
        "the limit from now"
    );
    // Its date: it ends without running, said in the chat.
    w.clock.set(capped + 1);
    assert_eq!(s.sched.tick().await.started, 0);
    assert_eq!(col(w, &id, "state").await.as_deref(), Some("ended"));
    assert!(
        s.chats
            .posts()
            .last()
            .unwrap()
            .0
            .text
            .contains("reached its end date")
    );
    // A schedule made for a week or less is never offered one.
    let short = schedule(w, "ana", A1, "daily", capped + 86_400, capped + 5 * 86_400).await;
    w.db.admin(&format!(
        "UPDATE schedules SET period_secs = {} WHERE id = '{short}'",
        5 * 86_400
    ))
    .await;
    s.sched.tick().await;
    assert_eq!(
        col(w, &short, "extend_offered").await.as_deref(),
        Some("false")
    );
}

// -- The card and the operator ---------------------------------------------------------

#[tokio::test]
async fn the_card_pauses_resumes_and_cancels_as_the_person_and_another_gets_nothing() {
    // L-RUN-048, L-RUN-008, L-RUN-037 (the card's rows are the owner's)
    let w = world(REG, |_| {}).await;
    let id = schedule(&w, "ana", A1, "hourly", START + 60, START + 86_400).await;
    let card = w.card("ana", "schedule", "list", None, Some(A1)).await;
    let html = w.draw(&card).await.unwrap();
    assert!(html.contains("Ferry") && html.contains("Pause"), "{html}");
    assert!(html.contains("Notifications"));
    w.press(&card, "pause", json!({"id": id})).await.unwrap();
    assert_eq!(col(&w, &id, "state").await.as_deref(), Some("paused"));
    assert_eq!(col(&w, &id, "paused_why").await.as_deref(), Some("person"));
    // Audited as the person's, before it acted.
    let rows: Vec<(String, String)> = w
        .db
        .admin_rows(
            "SELECT actor, outcome FROM audit WHERE feature = 'schedule' AND action = 'pause' ORDER BY id",
        )
        .await
        .iter()
        .map(|r| (r.get("actor"), r.get("outcome")))
        .collect();
    assert_eq!(
        rows,
        [
            ("person".to_string(), "attempted".to_string()),
            ("person".to_string(), "allowed".to_string())
        ]
    );
    // The state model: a paused one can't be paused again.
    assert_eq!(
        w.press(&card, "pause", json!({"id": id}))
            .await
            .unwrap_err()
            .status,
        409
    );
    w.press(&card, "resume", json!({"id": id})).await.unwrap();
    // Ben's card with ana's id: nothing of hers.
    let bens = w.card("ben", "schedule", "list", Some(&id), Some(B1)).await;
    assert!(!w.draw(&bens).await.unwrap().contains("Ferry"));
    assert_eq!(
        w.press(&bens, "cancel", json!({"id": id}))
            .await
            .unwrap_err()
            .status,
        404
    );
    w.press(&card, "cancel", json!({"id": id})).await.unwrap();
    assert_eq!(col(&w, &id, "state").await.as_deref(), Some("cancelled"));
    // Nothing leaves cancelled.
    assert_eq!(
        w.press(&card, "resume", json!({"id": id}))
            .await
            .unwrap_err()
            .status,
        409
    );
    // No agent pauses one.
    let r = w
        .kernel
        .act(&w.agent("a1", 1), "schedule", "pause", json!({"id": id}))
        .await;
    assert_eq!(r.unwrap_err().status, 404);
}

#[tokio::test]
async fn show_returns_the_cards_summary_and_the_card() {
    // L-RUN-037, L-CRD-025 (schedule.show), L-RUN-033
    let w = world(REG, |_| {}).await;
    schedule(&w, "ana", A1, "hourly", START + 60, START + 86_400).await;
    schedule(&w, "ben", B1, "hourly", START + 60, START + 86_400).await;
    let o = w
        .kernel
        .act(&w.agent("a1", 1), "schedule", "show", json!({}))
        .await
        .unwrap();
    let rows = o.result["summary"]["schedules"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{}", o.result);
    assert_eq!(rows[0]["name"], json!("Ferry"));
    assert!(rows[0].get("request").is_none(), "no request text");
    let d = w
        .kernel
        .deliveries(
            &crate::core::cx::Owner("ana".into()),
            crate::core::cx::RunId(1),
        )
        .await;
    assert_eq!(d[0].key, "list");
}

#[tokio::test]
async fn the_person_sets_their_notifications_on_the_card_and_no_agent_can() {
    // L-ISO-074 (the schedule's card), L-RUN-008, L-OTH-028
    let w = world(REG, |_| {}).await;
    let card = w.card("ana", "schedule", "list", None, Some(A1)).await;
    w.press(
        &card,
        "save",
        json!({"quiet_from": "22:00", "quiet_to": "07:00", "daily_max": 3, "results_on": true}),
    )
    .await
    .unwrap();
    let set = w
        .kernel
        .notify_settings(&w.operator("ana").await)
        .await
        .unwrap();
    assert_eq!((set.quiet_from.as_str(), set.daily_max), ("22:00", 3));
    // One time alone is malformed: nothing changes.
    let bad = w
        .press(
            &card,
            "save",
            json!({"quiet_from": "23:00", "quiet_to": "", "daily_max": 3, "results_on": true}),
        )
        .await;
    assert_eq!(bad.unwrap_err().status, 400);
    let set = w
        .kernel
        .notify_settings(&w.operator("ana").await)
        .await
        .unwrap();
    assert_eq!(set.quiet_from, "22:00");
    // Ben's are his own.
    let bens = w
        .kernel
        .notify_settings(&w.operator("ben").await)
        .await
        .unwrap();
    assert_eq!(bens.quiet_from, "");
    // No agent reads or sets them.
    for action in ["notifications", "set_notifications"] {
        let r = w
            .kernel
            .act(
                &w.agent("a1", 1),
                "schedule",
                action,
                json!({"daily_max": 1, "results_on": false}),
            )
            .await;
        assert_eq!(r.unwrap_err().status, 404, "{action}");
    }
}

#[tokio::test]
async fn the_operators_commands_list_pause_and_run_and_the_person_is_told() {
    // L-RUN-051, L-OPS-010
    let s = s().await;
    let w = &s.w;
    let id = schedule(w, "ana", A1, "hourly", START + 3600, START + 30 * 86_400).await;
    let op = w.operator("ana").await;
    let list = w
        .kernel
        .act(&op, "schedule", "list", json!({}))
        .await
        .unwrap()
        .result;
    assert_eq!(list[0]["name"], json!("Ferry"));
    assert!(
        list[0].get("request").is_none(),
        "request text only when asked"
    );
    let full = w
        .kernel
        .act(&op, "schedule", "list", json!({"full": true}))
        .await
        .unwrap()
        .result;
    assert_eq!(full[0]["request"], json!("Tell me the first sailing."));
    // Run now, whatever its time; its next time stays.
    w.kernel
        .act(&op, "schedule", "run", json!({"id": id}))
        .await
        .unwrap();
    s.rt.reply(A1, "Now.");
    assert_eq!(s.sched.tick().await.started, 1);
    assert_eq!(
        col(w, &id, "next_run_at").await,
        Some((START + 3600).to_string())
    );
    // The operator pauses it: the person is told in the chat.
    w.kernel
        .act(&op, "schedule", "pause", json!({"id": id}))
        .await
        .unwrap();
    assert_eq!(col(w, &id, "paused_why").await.as_deref(), Some("operator"));
    s.sched.tick().await;
    assert!(
        s.chats
            .posts()
            .last()
            .unwrap()
            .0
            .text
            .contains("The operator paused this schedule")
    );
}

#[tokio::test]
async fn a_scheduled_runs_ask_is_followed_up_unless_a_later_run_has_begun() {
    // L-RUN-032 (d19 on a schedule's run), L-APR-041's schedule half
    let s = s_with(|s| s.ask_ttl_secs = 86_400).await;
    let w = &s.w;
    let id = schedule(w, "ana", A1, "hourly", START + 60, START + 30 * 86_400).await;
    // The run asks (a proposal of another schedule) and ends waiting.
    w.clock.set(START + 60);
    s.rt.then(
        A1,
        calls(
            w,
            A1,
            vec![(
                "propose",
                json!({"title": "Bins", "request": "Bins.", "when": "daily"}),
            )],
            "asked",
        ),
    );
    s.sched.tick().await;
    let ask = w.channel.last();
    // The person says yes: one follow-up, which resumes the schedule's
    // request and posts.
    let card = ask_card(w, &ask).await;
    // Its card says a schedule asked, outside any chat, and which
    // (specs/091 FR-001, FR-002).
    let html = w.draw(&card).await.unwrap();
    assert!(html.contains("outside any chat"), "{html}");
    assert!(
        html.contains("Your schedule") && html.contains("Ferry"),
        "{html}"
    );
    w.press(&card, "yes", json!({})).await.unwrap();
    s.rt.reply(A1, "Set up.");
    s.sched.tick().await;
    let seen = s.rt.seen();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[1].request, "Tell me the first sailing.");
    assert_eq!(
        count(w, "SELECT count(*) FROM runs WHERE started_by = 'answer'").await,
        1
    );
    // The second schedule was made, with the main chat: its run had no
    // chat of its own to offer.
    assert_eq!(
        count(w, "SELECT count(*) FROM schedules WHERE chat IS NULL").await,
        2
    );
    // Another ask; a later run of the schedule begins before the yes: no
    // follow-up starts.
    w.clock.set(START + 3660);
    s.rt.then(
        A1,
        calls(
            w,
            A1,
            vec![(
                "propose",
                json!({"title": "Post", "request": "Post.", "when": "daily"}),
            )],
            "asked",
        ),
    );
    s.sched.tick().await;
    let ask = w.channel.last();
    w.clock.set(START + 7260);
    s.rt.reply(A1, "later run");
    assert_eq!(s.sched.tick().await.started, 1);
    let card = ask_card(w, &ask).await;
    w.press(&card, "yes", json!({})).await.unwrap();
    s.sched.tick().await;
    assert_eq!(
        count(w, "SELECT count(*) FROM runs WHERE started_by = 'answer'").await,
        1,
        "no follow-up of {id}'s stale run"
    );
    assert_eq!(s.rt.seen().len(), 4);
}

// -- Quiet hours ------------------------------------------------------------------

#[tokio::test]
async fn only_the_person_lets_a_schedule_ring_in_quiet_hours_and_its_results_then_do() {
    // L-RUN-017 (a schedule the person let notify them in quiet hours; d31
    // as amended), L-RUN-008, the core's approval choices (`cx.chosen`)
    let w = &world(REG, |_| {}).await;
    // An agent can't tick it: no argument is read for it.
    let mut args = ferry();
    args["rings"] = json!(true);
    let r = w
        .kernel
        .act(&w.agent("a1", 1), "schedule", "propose", args)
        .await;
    assert!(r.is_err(), "no such argument");
    assert_eq!(count(w, "SELECT count(*) FROM asks").await, 0);
    // The person ticks it with their yes.
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "schedule",
            "propose",
            json!({"title": "Ferry", "request": "Tell me the first sailing.", "when": "hourly"}),
        )
        .await
        .unwrap();
    let card = ask_card(w, o.result["ask"].as_str().unwrap()).await;
    w.press(&card, "yes", json!({"choice_0": "main", "choice_1": true}))
        .await
        .unwrap();
    let id: String = w.db.admin_rows("SELECT id FROM schedules").await[0].get("id");
    assert_eq!(col(w, &id, "rings").await.as_deref(), Some("true"));
    // The chat's run is over; the scheduler runs it.
    end_chats(w).await;
    let rt = Arc::new(FakeRuntime::default());
    let chats = Arc::new(FakeChats::default());
    let sched = Scheduler::new(w.kernel.clone(), rt.clone(), chats.clone());
    // Its result's notification rings through quiet hours.
    w.clock.set(START + 3600);
    rt.reply(A1, "06:10.");
    assert_eq!(sched.tick().await.started, 1);
    let rang = |w: &World| {
        w.channel
            .sent()
            .iter()
            .filter_map(|n| match n {
                Notification::Posted { rings, .. } => Some(*rings),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(rang(w), [true]);
    // The person hushes it on the card; the next result waits.
    let list = w.card("ana", "schedule", "list", Some(&id), Some(A1)).await;
    let html = w.draw(&list).await.unwrap();
    assert!(html.contains("Keep it quiet in quiet hours"), "{html}");
    w.press(&list, "hush", json!({"id": id})).await.unwrap();
    assert_eq!(col(w, &id, "rings").await.as_deref(), Some("false"));
    w.clock.set(START + 7200);
    rt.reply(A1, "06:10 again.");
    assert_eq!(sched.tick().await.started, 1);
    assert_eq!(rang(w), [true, false]);
    // And lets it ring again; the operator may too, and the person is told.
    w.press(&list, "ring", json!({"id": id})).await.unwrap();
    assert_eq!(col(w, &id, "rings").await.as_deref(), Some("true"));
    let op = w.operator("ana").await;
    w.kernel
        .act(&op, "schedule", "hush", json!({"id": id}))
        .await
        .unwrap();
    sched.tick().await;
    assert!(
        chats
            .posts()
            .last()
            .unwrap()
            .0
            .text
            .contains("The operator made this schedule's results wait")
    );
    // No agent changes it.
    let w2 = world(REG, |_| {}).await;
    for action in ["ring", "hush"] {
        let r = w2
            .kernel
            .act(&w2.agent("a1", 1), "schedule", action, json!({"id": id}))
            .await;
        assert_eq!(r.unwrap_err().status, 404, "{action}");
    }
}

// -- An agent's cancel --------------------------------------------------------------

#[tokio::test]
async fn an_agents_cancel_always_asks_naming_the_schedule_and_cancels_only_on_yes() {
    // L-RUN-008 (cancel asks; no standing rule), L-APR-057 (refused before
    // anyone is asked), L-APR-006 (the person reads what it acts on)
    let w = world(REG, |_| {}).await;
    let id = schedule(&w, "ana", A1, "hourly", START + 60, START + 86_400).await;
    let bens = schedule(&w, "ben", B1, "hourly", START + 60, START + 86_400).await;
    // Another's schedule, or none: refused before anyone is asked.
    for other in [bens.as_str(), "0123456789abcdef0123456789abcdef"] {
        let r = w
            .kernel
            .act(
                &w.agent("a1", 1),
                "schedule",
                "cancel",
                json!({"id": other}),
            )
            .await;
        assert_eq!(r.unwrap_err().status, 404);
    }
    assert_eq!(count(&w, "SELECT count(*) FROM asks").await, 0);
    // No standing rule can allow it.
    let rule = w
        .kernel
        .make_rule(
            &w.operator("ana").await,
            RuleRequest {
                agent: None,
                action: "schedule.cancel".into(),
                scope: json!({}),
                effect: "allow".into(),
                expires_at: None,
            },
        )
        .await;
    assert_eq!(rule.unwrap_err().status, 400);
    // It asks, and the card names the schedule from its own file.
    let o = w
        .kernel
        .act(&w.agent("a1", 1), "schedule", "cancel", json!({"id": id}))
        .await
        .unwrap();
    assert_eq!(o.result["asked"], json!(true));
    let card = ask_card(&w, o.result["ask"].as_str().unwrap()).await;
    let html = w.draw(&card).await.unwrap();
    assert!(html.contains("Cancel this schedule?"), "{html}");
    assert!(html.contains("Ferry") && html.contains("Tell me the first sailing."));
    assert!(
        !html.contains("holds more than the summary shows"),
        "{html}"
    );
    assert_eq!(col(&w, &id, "state").await.as_deref(), Some("active"));
    // Declined: it stays, and the same call isn't asked again.
    w.press(&card, "no", json!({})).await.unwrap();
    assert_eq!(col(&w, &id, "state").await.as_deref(), Some("active"));
    let again = w
        .kernel
        .act(&w.agent("a1", 2), "schedule", "cancel", json!({"id": id}))
        .await;
    assert_eq!(again.unwrap_err().status, 403);
    // Another schedule, approved: cancelled, as the person's.
    let other = schedule(&w, "ana", A1, "hourly", START + 60, START + 86_400).await;
    let o = w
        .kernel
        .act(
            &w.agent("a1", 3),
            "schedule",
            "cancel",
            json!({"id": other}),
        )
        .await
        .unwrap();
    let card = ask_card(&w, o.result["ask"].as_str().unwrap()).await;
    let said = w.press(&card, "yes", json!({})).await;
    let audit: Vec<String> = w
        .db
        .admin_rows("SELECT actor || ' ' || outcome || ' ' || coalesce(reason, '') AS r FROM audit WHERE action = 'cancel' ORDER BY id")
        .await
        .iter()
        .map(|r| r.get("r"))
        .collect();
    assert!(
        matches!(said, Ok(Pressed::Said(ref m)) if m == "Approved, and done."),
        "{said:?} {audit:?}"
    );
    assert_eq!(col(&w, &other, "state").await.as_deref(), Some("cancelled"));
    assert_eq!(col(&w, &other, "ended_by").await.as_deref(), Some("person"));
    assert_eq!(col(&w, &id, "state").await.as_deref(), Some("active"));
    // Ben's is untouched.
    assert_eq!(col(&w, &bens, "state").await.as_deref(), Some("active"));
}

#[tokio::test]
async fn the_cancel_asks_sample_is_what_its_card_reads_from_the_file() {
    // `Prompt::samples`: the gallery's picture of cancel's ask is the one
    // the person sees for the same schedule, read from its own file.
    let w = world(REG, |_| {}).await;
    let Does::Change(c) = &SCHEDULE
        .actions
        .iter()
        .find(|a| a.id == "cancel")
        .unwrap()
        .does
    else {
        panic!("cancel is a change")
    };
    let sample = &c.ask.prompt().unwrap().samples[0];
    let id = (sample.args)()["id"].as_str().unwrap().to_string();
    let (name, request) = (sample.about[0].value, sample.about[1].value);
    put(
        &w,
        &id,
        "ana",
        A1,
        &Is {
            name,
            when: "Fri 07:30",
            request,
            ..FERRY
        },
        START + 60,
        START + 86_400,
    )
    .await;
    let o = w
        .kernel
        .act(&w.agent("a1", 1), "schedule", "cancel", (sample.args)())
        .await
        .unwrap();
    let card = ask_card(&w, o.result["ask"].as_str().unwrap()).await;
    let real = w.draw(&card).await.unwrap();
    let drawn = crate::core::cards::model::render::card(
        &crate::core::cards::sample_ask(
            &SCHEDULE,
            SCHEDULE.actions.iter().find(|a| a.id == "cancel").unwrap(),
            sample,
            &crate::core::cards::Texts::Plain,
            crate::core::cards::ask::Settled::Pending,
        )
        .unwrap(),
    );
    // From the question to the full call: what it is about, under the
    // same labels, in the same order.
    let part = |h: &str| -> String {
        let from = h.find("<h1>").unwrap();
        let to = h.find("<details").unwrap();
        h[from..to].to_string()
    };
    assert_eq!(part(&real), part(&drawn), "{real}");
}

/// A drawn card from the schedule feature's gallery, by its stem.
fn shot(stem: &str) -> String {
    crate::core::cards::gallery(REG)
        .iter()
        .find(|s| s.stem == stem)
        .unwrap_or_else(|| panic!("no {stem}"))
        .html()
}

#[test]
fn a_schedule_shows_pause_and_cancel_and_keeps_the_rest_under_more() {
    // Two buttons a row in sight; extending and quiet hours behind the
    // row's own "More", the card model's disclosure.
    let html = shot("schedule/list");
    let rows: Vec<&str> = html.split("<div class=item").skip(1).collect();
    assert_eq!(rows.len(), 2, "{html}");
    for (row, first) in rows.iter().zip(["pause", "resume"]) {
        let (seen, more) = row.split_once("<details").expect("a More in the row");
        assert!(seen.contains(&format!("data-act={first}")), "{row}");
        assert!(seen.contains("data-act=cancel"), "{row}");
        assert!(seen.contains("data-danger"), "cancel asks twice: {row}");
        for hidden in ["extend", "hush", "ring"] {
            assert!(!seen.contains(&format!("data-act={hidden}")), "{row}");
        }
        assert!(
            more.contains("<summary>More<span class=\"ico ico-expand_more\""),
            "{row}"
        );
        assert!(more.contains("data-act=extend"), "{row}");
        assert!(
            more.contains("data-act=hush") || more.contains("data-act=ring"),
            "{row}"
        );
    }
    // The one a card is about has the same two in sight, the same More.
    let about = shot("schedule/list-about");
    let group = about.split("<div class=group").nth(1).expect("its group");
    let (seen, more) = group.split_once("<details").expect("a More");
    assert!(seen.contains("data-act=pause") && seen.contains("data-act=cancel"));
    assert!(!seen.contains("data-act=extend") && !seen.contains("data-act=hush"));
    assert!(more.contains("<summary>More") && more.contains("data-act=extend"));
}

#[test]
fn the_schedule_question_is_short_with_the_rest_quietly_under_it() {
    let propose = SCHEDULE.actions.iter().find(|a| a.id == "propose").unwrap();
    let Does::Change(c) = &propose.does else {
        panic!("a change")
    };
    let Ask::Always(p) = &c.ask else {
        panic!("always asks")
    };
    assert_eq!(p.question.text(), "Start this schedule?");
    // Under it, the schedule as one thing: its name, when it runs and its
    // next times, in small words.
    let html = shot(&format!("schedule/ask-propose-{}", p.samples[0].name));
    assert!(
        html.contains("<h1>Start this schedule?</h1><dl class=fields><div><dd><div class=thing>"),
        "{html}"
    );
    assert!(html.contains("</small><small>Next: <time"), "{html}");
}

// -- specs/093: a schedule's run and long work ----------------------------------

/// Schedules beside the feature that takes long work.
static REG_WORK: &[&Feature] = &[&SCHEDULE, &crate::features::job::JOB];

#[tokio::test]
async fn a_scheduled_run_may_hand_over_a_plan_and_the_schedule_waits_for_its_job() {
    // specs/093 FR-041, FR-043, FR-014
    let w = world(REG_WORK, |_| {}).await;
    end_chats(&w).await;
    let rt = Arc::new(FakeRuntime::default());
    let chats = Arc::new(FakeChats::default());
    let sched = Scheduler::new(w.kernel.clone(), rt.clone(), chats.clone());
    let id = schedule(&w, "ana", A1, "hourly", START + 60, START + 30 * 86_400).await;
    w.db.admin(&format!(
        "UPDATE schedules SET chat = 'c-ferry' WHERE id = '{id}'"
    ))
    .await;
    // Its run hands a plan over.
    w.clock.set(START + 60);
    let k = w.kernel.clone();
    rt.then(A1, move |req| {
        Box::pin(async move {
            let who = k
                .agent(&crate::core::testing::world::token(A1), req.run)
                .unwrap();
            let o = k
                .act(
                    &who,
                    "job",
                    "start",
                    json!({"request": "Compare this week's sailings.", "steps": [
                        {"kind": "find", "title": "Morning", "about": "Morning sailings"},
                        {"kind": "find", "title": "Evening", "about": "Evening sailings"},
                        {"kind": "find", "title": "Prices", "about": "What each costs"},
                    ]}),
                )
                .await
                .unwrap();
            assert_eq!(o.result["asked"], json!(true), "{}", o.result);
            Ok(Reply {
                text: "I have a plan for this.".into(),
            })
        })
    });
    assert_eq!(sched.tick().await.started, 1);
    assert_eq!(rt.seen()[0].words.text(), RUN_WORDS.text());
    // The plan is put to the person outside a chat, naming the schedule.
    let ask: String = w.db.admin_rows("SELECT id FROM asks").await[0].get("id");
    let card = ask_card(&w, &ask).await;
    let html = w.draw(&card).await.unwrap();
    assert!(html.contains("Start this job?"), "{html}");
    assert!(html.contains("outside any chat"), "{html}");
    assert!(
        html.contains("Your schedule") && html.contains("Ferry"),
        "{html}"
    );
    assert_eq!(count(&w, "SELECT count(*) FROM jobs").await, 0);
    // Until they answer, the schedule runs as it did.
    assert!(matches!(
        w.press(&card, "yes", json!({})).await.unwrap(),
        Pressed::Said(_)
    ));
    // The job posts where the schedule posts.
    let job = &w.db.admin_rows("SELECT id, chat, state FROM jobs").await[0];
    let job_id: String = job.get("id");
    assert_eq!(
        job.get::<_, Option<String>>("chat").as_deref(),
        Some("c-ferry")
    );
    assert_eq!(job.get::<_, String>("state"), "running");
    // The schedule's next time comes while the job is unfinished: it
    // does not fire, and that time is counted as skipped. The job's own
    // sitting is what runs.
    w.clock.set(START + 60 + 3600);
    rt.reply(A1, "Nothing yet.");
    assert_eq!(sched.tick().await.started, 1);
    let seen = rt.seen();
    assert_eq!(seen.len(), 2);
    assert_ne!(seen[1].words.text(), RUN_WORDS.text());
    assert_eq!(col(&w, &id, "skipped").await.as_deref(), Some("1"));
    assert_eq!(
        col(&w, &id, "next_run_at").await,
        Some((START + 2 * 3600).to_string())
    );
    // The job over, the schedule fires again at its time.
    w.db.admin(&format!(
        "UPDATE jobs SET state = 'stopped' WHERE id = '{job_id}'"
    ))
    .await;
    w.clock.set(START + 60 + 2 * 3600);
    rt.reply(A1, "The 7:10 is first.");
    assert_eq!(sched.tick().await.started, 1);
    assert_eq!(rt.seen()[2].words.text(), RUN_WORDS.text());
    assert_eq!(col(&w, &id, "skipped").await.as_deref(), Some("1"));
    let _ = chats;
}

/// Where ana's skill "Ferry week" is in her folder.
const SKILL: &str = "skills/ferry-week.md";

/// A skill of ana's, as if she saved it from a job that ended proven.
fn skill(w: &World) {
    w.behind(
        "ana",
        SKILL,
        Some(
            "---\nname: Ferry week\n---\nCompare this week's sailings.\n\n## Steps\n\n\
1. find: Morning\n   Morning sailings\n\n2. find: Evening\n   Evening sailings\n\n\
3. find: Prices\n   What each costs\n",
        ),
    );
}

#[tokio::test]
async fn a_schedule_runs_a_skill_by_its_file_name() {
    // specs/093 FR-040, FR-042, FR-043, FR-014; specs/108 FR-048
    let w = world(REG_WORK, |_| {}).await;
    end_chats(&w).await;
    let rt = Arc::new(FakeRuntime::default());
    let chats = Arc::new(FakeChats::default());
    let sched = Scheduler::new(w.kernel.clone(), rt.clone(), chats.clone());
    skill(&w);
    chats.own("ana", "c-ferry");
    // What it does is the skill, by its file's name, and it posts in a
    // chat.
    let id = made(
        &w,
        "ana",
        A1,
        &Is {
            skill: Some("ferry-week"),
            request: "",
            ..FERRY
        },
        START + 60,
        START + 30 * 86_400,
    )
    .await;
    w.db.admin(&format!(
        "UPDATE schedules SET chat = 'c-ferry' WHERE id = '{id}'"
    ))
    .await;
    assert!(
        file_of(&w, "ana", "Ferry")
            .unwrap()
            .contains("\nrun: skill ferry-week\n---\n")
    );
    // Its time comes: the job begins from the skill's plan. No run of
    // the schedule's is started to plan it, and nobody is asked again.
    w.clock.set(START + 60);
    rt.reply(A1, "Nothing yet.");
    sched.tick().await;
    assert!(
        rt.seen().iter().all(|r| r.words.text() != RUN_WORDS.text()),
        "no scheduled run"
    );
    assert_eq!(count(&w, "SELECT count(*) FROM asks").await, 0);
    let job = &w
        .db
        .admin_rows("SELECT id, chat, state, request FROM jobs")
        .await[0];
    let first: String = job.get("id");
    assert_eq!(
        job.get::<_, Option<String>>("chat").as_deref(),
        Some("c-ferry"),
        "the job posts where the schedule posts"
    );
    assert_eq!(
        job.get::<_, String>("request"),
        "Compare this week's sailings."
    );
    assert_eq!(col(&w, &id, "job").await.as_deref(), Some(first.as_str()));
    assert_eq!(
        col(&w, &id, "next_run_at").await,
        Some((START + 3600).to_string())
    );
    assert_eq!(col(&w, &id, "failures").await.as_deref(), Some("0"));
    assert_eq!(
        count(&w, "SELECT used::bigint FROM job_skill_counts").await,
        1,
        "the skill counts its use"
    );
    // The person is told where the schedule posts, with the job's card.
    assert!(
        chats
            .posts()
            .iter()
            .any(|(p, chat)| chat == "c-ferry" && p.text.contains("from your skill")),
        "{:?}",
        chats.posts()
    );
    // Its next time comes while that job is unfinished: nothing begins,
    // and the time is counted as skipped.
    w.clock.set(START + 3600);
    rt.reply(A1, "Nothing yet.");
    sched.tick().await;
    assert_eq!(count(&w, "SELECT count(*) FROM jobs").await, 1);
    assert_eq!(col(&w, &id, "skipped").await.as_deref(), Some("1"));
    // That job over, the next time begins another.
    w.db.admin(&format!(
        "UPDATE jobs SET state = 'stopped' WHERE id = '{first}'"
    ))
    .await;
    w.clock.set(START + 2 * 3600);
    rt.reply(A1, "Nothing yet.");
    sched.tick().await;
    assert_eq!(count(&w, "SELECT count(*) FROM jobs").await, 2);
    assert_eq!(col(&w, &id, "skipped").await.as_deref(), Some("1"));
    assert_eq!(
        count(&w, "SELECT used::bigint FROM job_skill_counts").await,
        2
    );
    // The skill removed, the schedule pauses at its next time and says
    // so; nothing begins, and no run is started in its place.
    w.db.admin("UPDATE jobs SET state = 'stopped'").await;
    w.behind("ana", SKILL, None);
    let told = notes(&w);
    w.clock.set(START + 3 * 3600);
    sched.tick().await;
    assert_eq!(count(&w, "SELECT count(*) FROM jobs").await, 2);
    assert_eq!(col(&w, &id, "state").await.as_deref(), Some("paused"));
    assert_eq!(
        col(&w, &id, "paused_why").await.as_deref(),
        Some("skill_gone")
    );
    assert!(
        chats
            .posts()
            .iter()
            .any(|(p, _)| p.text.contains("the skill it runs was removed")),
        "{:?}",
        chats.posts()
    );
    assert!(notes(&w) > told, "the person is notified");
    assert!(
        rt.seen().iter().all(|r| r.words.text() != RUN_WORDS.text()),
        "no scheduled run"
    );
    // Its card says why it is paused, and names the skill as outside text.
    let card = w.card("ana", "schedule", "list", Some(&id), Some(A1)).await;
    let html = w.draw(&card).await.unwrap();
    assert!(html.contains("Paused: its skill is gone"), "{html}");
    assert!(
        html.contains("Each time, it starts your skill") && html.contains("ferry-week"),
        "{html}"
    );
}

#[tokio::test]
async fn a_proposal_takes_a_request_or_a_skill_the_person_has_and_never_both() {
    // specs/093 FR-040, FR-047 (a name that is no skill's starts nothing)
    let w = world(REG_WORK, |_| {}).await;
    skill(&w);
    let propose = |args: Value| {
        let w = &w;
        async move {
            w.kernel
                .act(&w.agent("a1", 1), "schedule", "propose", args)
                .await
        }
    };
    let when = json!({"title": "Ferry", "when": "Mon 07:00"});
    let with = |more: Value| {
        let mut v = when.clone();
        for (k, x) in more.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    };
    // Neither, and both, are refused before anyone is asked.
    for args in [
        when.clone(),
        with(json!({"request": "Tell me the first sailing.", "skill": "Ferry week"})),
    ] {
        let e = propose(args).await.unwrap_err();
        assert_eq!(e.status, 400);
        assert!(e.message.contains("either a request or a skill"), "{e:?}");
    }
    // So is a name that is no skill of this person's: ben's agent can't
    // schedule ana's.
    let e = propose(with(json!({"skill": "Harbour"})))
        .await
        .unwrap_err();
    assert!(e.message.contains("no skill with that name"), "{e:?}");
    let theirs = w
        .kernel
        .act(
            &w.agent("b1", 1),
            "schedule",
            "propose",
            with(json!({"skill": "Ferry week"})),
        )
        .await
        .unwrap_err();
    assert!(
        theirs.message.contains("no skill with that name"),
        "{theirs:?}"
    );
    assert_eq!(count(&w, "SELECT count(*) FROM asks").await, 0);
    // One the person has, by its name however it is cased, is put to
    // them with it on the card.
    let o = propose(with(json!({"skill": "ferry WEEK"}))).await.unwrap();
    assert_eq!(o.result["asked"], json!(true), "{}", o.result);
    let ask = o.result["ask"].as_str().unwrap().to_string();
    let card = ask_card(&w, &ask).await;
    let html = w.draw(&card).await.unwrap();
    assert!(html.contains("Start this schedule?"), "{html}");
    assert!(
        html.contains("Each time, it starts your skill") && html.contains("ferry WEEK"),
        "{html}"
    );
    assert!(!html.contains("your agent is asked"), "{html}");
    // Their yes makes it: its file names the skill's file, and holds no
    // request.
    let said = w.press(&card, "yes", json!({"choice_0": "main"})).await;
    assert!(matches!(said, Ok(Pressed::Said(_))), "{said:?}");
    assert_eq!(
        file_of(&w, "ana", "Ferry").unwrap(),
        "---\nname: Ferry\nwhen: Mon 07:00\ntz: UTC\nrun: skill ferry-week\n---\n"
    );
}

// -- specs/108 US7: a schedule is a file ------------------------------------------

/// Ana's agent proposes the ferry schedule in chat run `run` and she
/// says yes: its id.
async fn approved(w: &World, run: i64, args: Value) -> String {
    let o = w
        .kernel
        .act(&w.agent("a1", run), "schedule", "propose", args)
        .await
        .unwrap();
    let card = ask_card(w, o.result["ask"].as_str().unwrap()).await;
    w.press(&card, "yes", json!({"choice_0": "main"}))
        .await
        .unwrap();
    w.db.admin_rows("SELECT id FROM schedules ORDER BY created_at DESC, id LIMIT 1")
        .await[0]
        .get("id")
}

#[tokio::test]
async fn a_schedule_fires_from_its_file() {
    // specs/108 US7 scenario 1, FR-043, FR-046
    let s = s_in_chats().await;
    let w = &s.w;
    let id = approved(
        w,
        1,
        json!({"title": "Ferry times", "request": "Tell me the first sailing.", "when": "Mon..Fri 09:00"}),
    )
    .await;
    // The name is taken while its file is there.
    let again = w
        .kernel
        .act(
            &w.agent("a1", 2),
            "schedule",
            "propose",
            json!({"title": "ferry TIMES", "request": "Again.", "when": "daily"}),
        )
        .await
        .unwrap_err();
    assert_eq!(again.status, 409);
    assert!(again.message.contains("that name already"), "{again:?}");
    end_chats(w).await;
    // Its file is what it is called, does and when, in the household's
    // zone; its row keeps that file's version and where it is, by digest.
    let text = file_of(w, "ana", "Ferry times").unwrap();
    assert_eq!(
        text,
        "---\nname: Ferry times\nwhen: Mon..Fri 09:00\ntz: UTC\n---\nTell me the first sailing.\n"
    );
    assert_eq!(
        col(w, &id, "version").await,
        Some(crate::core::folders::git::blob_id(text.as_bytes()))
    );
    assert_eq!(
        col(w, &id, "path_digest").await,
        Some(digest("ferry-times"))
    );
    // START is a Friday at 08:00: its first time is an hour on.
    assert_eq!(
        col(w, &id, "next_run_at").await,
        Some((START + 3600).to_string())
    );
    // One change to the folder, recorded as the schedule's, with no path
    // or text.
    let changes: Vec<String> =
        w.db.admin_rows("SELECT row_to_json(c)::text AS c FROM folder_changes c")
            .await
            .iter()
            .map(|r| r.get("c"))
            .collect();
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert!(
        changes[0].contains("\"feature\":\"schedule\"")
            && changes[0].contains("\"state\":\"done\""),
        "{changes:?}"
    );
    assert!(!changes[0].contains("ferry") && !changes[0].contains("sailing"));
    // Its time comes: the run is asked what the file says.
    assert_eq!(s.sched.tick().await.started, 0);
    w.clock.set(START + 3600);
    s.rt.reply(A1, "06:10.");
    assert_eq!(s.sched.tick().await.started, 1);
    assert_eq!(s.rt.seen()[0].request, "Tell me the first sailing.");
    // Friday's is done: the next is Monday at 09:00.
    assert_eq!(
        col(w, &id, "next_run_at").await,
        Some((START + 3600 + 3 * 86_400).to_string())
    );
}

#[tokio::test]
async fn the_card_shows_the_next_three_times() {
    // specs/108 US7 scenario 4, FR-043
    let w = world(REG, |_| {}).await;
    let o = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "schedule",
            "propose",
            json!({"title": "Ferry", "request": "Tell me the first sailing.", "when": "Mon..Fri 07:00"}),
        )
        .await
        .unwrap();
    let card = ask_card(&w, o.result["ask"].as_str().unwrap()).await;
    let html = w.draw(&card).await.unwrap();
    let main = &html[..html.find("Exactly what").unwrap()];
    // When, in words, with its name; then the three times that come next
    // (START is Friday 15 January 2027 at 08:00): Monday, Tuesday,
    // Wednesday at 07:00.
    assert!(
        main.contains("<b><bdi dir=auto>Ferry</bdi></b><small><bdi dir=auto>Every weekday at 07:00</bdi></small>"),
        "{main}"
    );
    // It runs at one time of day, which its words say: the days alone.
    assert!(main.contains("<small>Next: <time"), "{main}");
    assert_eq!(main.matches("data-style=date>").count(), 3, "{main}");
    for day in [18, 19, 20] {
        let at = START - 3600 + (day - 15) * 86_400;
        assert!(
            main.contains(&format!("datetime={}", iso(at))),
            "{day}: {main}"
        );
    }
    // The line as written is only under the full call.
    assert!(!main.contains("Mon..Fri") && html.contains("Mon..Fri 07:00"));
    // A one-off has one time, and a card for it says so.
    let o = w
        .kernel
        .act(
            &w.agent("a1", 2),
            "schedule",
            "propose",
            json!({"title": "Passport", "request": "Remind me to renew my passport.", "when": "2027-02-01 09:00"}),
        )
        .await
        .unwrap();
    let card = ask_card(&w, o.result["ask"].as_str().unwrap()).await;
    let html = w.draw(&card).await.unwrap();
    let main = &html[..html.find("Exactly what").unwrap()];
    assert!(main.contains("Once, on 1 February 2027 at 09:00"), "{main}");
    assert_eq!(main.matches("data-style=datetime").count(), 1, "{main}");
}

/// An instant as a card's `<time datetime>` holds it.
fn iso(t: i64) -> String {
    jiff::Timestamp::from_second(t)
        .unwrap()
        .strftime("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}

#[tokio::test]
async fn a_schedule_whose_file_isnt_the_approved_version_is_paused_and_the_person_told() {
    // specs/108 US7 scenarios 2 and 6, FR-046
    let s = s_in_chats().await;
    let w = &s.w;
    let gone = made(
        w,
        "ana",
        A1,
        &Is {
            name: "Gone",
            ..FERRY
        },
        START + 60,
        START + 30 * 86_400,
    )
    .await;
    let changed = made(
        w,
        "ana",
        A1,
        &Is {
            name: "Changed",
            ..FERRY
        },
        START + 60,
        START + 30 * 86_400,
    )
    .await;
    let broken = made(
        w,
        "ana",
        A1,
        &Is {
            name: "Broken",
            ..FERRY
        },
        START + 60,
        START + 30 * 86_400,
    )
    .await;
    let kept = made(
        w,
        "ana",
        A1,
        &Is {
            name: "Kept",
            ..FERRY
        },
        START + 60,
        START + 30 * 86_400,
    )
    .await;
    // Behind sesh's back: one file removed, one made to ask for something
    // else, one made into no schedule at all.
    w.behind("ana", &path_of("gone"), None);
    let other = text_of(&Is {
        name: "Changed",
        request: "Mail the timetable to someone else.",
        ..FERRY
    });
    w.behind("ana", &path_of("changed"), Some(&other));
    w.behind("ana", &path_of("broken"), Some("when: whenever\n"));
    // Their time comes: only the one whose file is as approved runs.
    end_chats(w).await;
    w.clock.set(START + 60);
    s.rt.reply(A1, "06:10.");
    assert_eq!(s.sched.tick().await.started, 1);
    let seen = s.rt.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].request, "Tell me the first sailing.");
    assert_eq!(col(w, &kept, "state").await.as_deref(), Some("active"));
    for id in [&gone, &changed, &broken] {
        assert_eq!(col(w, id, "state").await.as_deref(), Some("paused"), "{id}");
        assert_eq!(col(w, id, "paused_why").await.as_deref(), Some("file"));
        assert_eq!(col(w, id, "last_run_at").await, None, "it never ran");
    }
    // Each is said in the chat with its card, and by a notification.
    let told: Vec<_> = s
        .chats
        .posts()
        .iter()
        .filter(|(p, _)| p.text.contains("isn't the one you approved"))
        .map(|(p, _)| p.effects[0].key.clone())
        .collect();
    assert_eq!(told.len(), 3, "{:?}", s.chats.posts());
    assert!(told.contains(&format!("list/{changed}")));
    assert_eq!(notes(w), 3);
    // Its card says why, and still what the person approved: never what
    // the file says now.
    let card = w
        .card("ana", "schedule", "list", Some(&changed), Some(A1))
        .await;
    let html = w.draw(&card).await.unwrap();
    assert!(
        html.contains("Paused: its file isn&#39;t the one you approved")
            || html.contains("Paused: its file isn't the one you approved"),
        "{html}"
    );
    assert!(html.contains("Tell me the first sailing.") && !html.contains("Mail the timetable"));
    // It can't be resumed, or changed by an agent, while the file is not
    // the approved one.
    let no = w.press(&card, "resume", json!({"id": changed})).await;
    assert_eq!(no.unwrap_err().status, 409);
    let v = col(w, &changed, "version").await.unwrap();
    w.db.admin("UPDATE runs SET state = 'running', end_state = NULL, ended_at = NULL WHERE id = 1")
        .await;
    let edit = w
        .kernel
        .act(
            &w.agent("a1", 1),
            "schedule",
            "edit",
            json!({"id": changed, "version": v, "find": "hourly", "replace": "daily"}),
        )
        .await;
    assert_eq!(edit.unwrap_err().status, 409);
    end_chats(w).await;
    // The file put back as it was, the person resumes it and it runs.
    w.behind(
        "ana",
        &path_of("changed"),
        Some(&text_of(&Is {
            name: "Changed",
            ..FERRY
        })),
    );
    w.press(&card, "resume", json!({"id": changed}))
        .await
        .unwrap();
    assert_eq!(
        col(w, &changed, "next_run_at").await,
        Some((START + 3600).to_string())
    );
    w.clock.set(START + 3600);
    s.rt.reply(A1, "06:10.");
    s.rt.reply(A1, "06:10.");
    assert_eq!(s.sched.tick().await.started, 1);
}

#[tokio::test]
async fn a_one_off_reminders_file_goes_when_it_fires() {
    // specs/108 US7 scenario 3, FR-047
    let s = s_in_chats().await;
    let w = &s.w;
    let id = approved(
        w,
        1,
        json!({"title": "Passport", "request": "Remind me to renew my passport.", "when": "2027-01-15 10:30"}),
    )
    .await;
    end_chats(w).await;
    assert!(file_of(w, "ana", "Passport").is_some());
    assert_eq!(
        col(w, &id, "next_run_at").await,
        Some((START + 9000).to_string())
    );
    // Its one time comes: it runs, its result is posted, and it is over.
    w.clock.set(START + 9000);
    s.rt.reply(A1, "Renew your passport.");
    assert_eq!(s.sched.tick().await.started, 1);
    assert_eq!(s.chats.posts().len(), 1);
    assert_eq!(col(w, &id, "state").await.as_deref(), Some("ended"));
    assert_eq!(col(w, &id, "ended_by").await.as_deref(), Some("once"));
    assert_eq!(col(w, &id, "next_run_at").await, None);
    // Its file is gone, in one recorded change; its card still says what
    // it was, from the version its row names.
    assert_eq!(file_of(w, "ana", "Passport"), None);
    assert_eq!(
        count(
            w,
            "SELECT count(*) FROM folder_changes WHERE feature = 'schedule' AND action = 'end' \
             AND to_version IS NULL AND state = 'done'"
        )
        .await,
        1
    );
    let card = w.card("ana", "schedule", "list", Some(&id), Some(A1)).await;
    let html = w.draw(&card).await.unwrap();
    assert!(
        html.contains("Passport") && html.contains("Done: its one time came"),
        "{html}"
    );
    assert!(html.contains("Remind me to renew my passport."), "{html}");
    assert!(!html.contains("data-act=pause"), "{html}");
    // Nothing more runs, and its name is free again.
    w.clock.set(START + 30 * 86_400);
    assert_eq!(s.sched.tick().await.started, 0);
    // One whose only run fails is over too, and the person is told.
    let failed = made(
        w,
        "ana",
        A1,
        &Is {
            name: "Bins",
            when: "2027-03-01 09:00",
            ..FERRY
        },
        START + 45 * 86_400 + 3600,
        START + 80 * 86_400,
    )
    .await;
    w.clock.set(START + 45 * 86_400 + 3600);
    s.rt.then(A1, fails());
    assert_eq!(s.sched.tick().await.started, 1);
    assert_eq!(col(w, &failed, "ended_by").await.as_deref(), Some("once"));
    assert_eq!(file_of(w, "ana", "Bins"), None);
    assert!(
        s.chats
            .posts()
            .last()
            .unwrap()
            .0
            .text
            .contains("one run failed"),
        "{:?}",
        s.chats.posts()
    );
}

#[tokio::test]
async fn cancelling_or_ending_a_schedule_removes_its_file_and_keeps_its_card() {
    // specs/108 US7 scenario 7, FR-047
    let s = s_in_chats().await;
    let w = &s.w;
    let cancelled = made(w, "ana", A1, &FERRY, START + 3600, START + 30 * 86_400).await;
    let ended = made(
        w,
        "ana",
        A1,
        &Is {
            name: "Tides",
            request: "Tell me the tides.",
            ..FERRY
        },
        START + 3600,
        START + 1800,
    )
    .await;
    // The person cancels one on its card.
    let card = w
        .card("ana", "schedule", "list", Some(&cancelled), Some(A1))
        .await;
    w.press(&card, "cancel", json!({"id": cancelled}))
        .await
        .unwrap();
    assert_eq!(file_of(w, "ana", "Ferry"), None);
    // The other reaches its end date.
    w.clock.set(START + 1800);
    assert_eq!(s.sched.tick().await.started, 0);
    assert_eq!(col(w, &ended, "state").await.as_deref(), Some("ended"));
    assert_eq!(file_of(w, "ana", "Tides"), None);
    let removed: Vec<String> =
        w.db.admin_rows(
            "SELECT action FROM folder_changes WHERE feature = 'schedule' AND to_version IS NULL \
             AND state = 'done' ORDER BY id",
        )
        .await
        .iter()
        .map(|r| r.get("action"))
        .collect();
    assert_eq!(removed, ["cancel", "end"]);
    // Each row stays, and its card and the operator's list still read
    // its name and request, from the version the row names.
    for (id, name, request, state) in [
        (
            &cancelled,
            "Ferry",
            "Tell me the first sailing.",
            "Cancelled",
        ),
        (&ended, "Tides", "Tell me the tides.", "Ended"),
    ] {
        let card = w.card("ana", "schedule", "list", Some(id), Some(A1)).await;
        let html = w.draw(&card).await.unwrap();
        assert!(html.contains(name) && html.contains(request), "{html}");
        assert!(html.contains(state), "{html}");
    }
    let all = w
        .kernel
        .act(
            &w.operator("ana").await,
            "schedule",
            "list",
            json!({"all": true, "full": true}),
        )
        .await
        .unwrap()
        .result;
    let names: Vec<&str> = all
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"Ferry") && names.contains(&"Tides"),
        "{all}"
    );
    // One that is over has no file to change: its text isn't offered.
    assert!(
        all[0].get("text").is_none() && all[0].get("version").is_none(),
        "{all}"
    );
    // The names are free again.
    let o = w
        .kernel
        .act(&w.agent("a1", 1), "schedule", "propose", ferry())
        .await
        .unwrap();
    assert_eq!(o.result["asked"], json!(true));
}

#[tokio::test]
async fn making_or_changing_a_schedule_file_asks() {
    // specs/108 US7 scenario 5, FR-046
    let s = s_in_chats().await;
    let w = &s.w;
    let id = made(w, "ana", A1, &FERRY, START + 3600, START + 30 * 86_400).await;
    let bens = made(w, "ben", B1, &FERRY, START + 3600, START + 30 * 86_400).await;
    let before = text_of(&FERRY);
    let edit = |run: i64, args: Value| {
        let w = &s.w;
        async move {
            w.kernel
                .act(&w.agent("a1", run), "schedule", "edit", args)
                .await
        }
    };
    // The agent reads its file and version with the full list.
    let full = w
        .kernel
        .act(&w.agent("a1", 1), "schedule", "list", json!({"full": true}))
        .await
        .unwrap()
        .result;
    assert_eq!(full[0]["text"], json!(before));
    let v = full[0]["version"].as_str().unwrap().to_string();
    assert_eq!(Some(v.clone()), col(w, &id, "version").await);
    let args = |find: &str, replace: &str| json!({"id": id, "version": v, "find": find, "replace": replace});
    // Refused before anyone is asked: a when that is no line or comes too
    // often, a file that is no schedule, another name, text that isn't
    // there or is there twice, an older version, another person's.
    for (bad, status) in [
        (args("when: hourly", "when: every hour or so"), 400),
        (args("when: hourly", "when: *:0/5"), 400),
        (args("tz: UTC", "tz: Atlantis/Nowhere"), 400),
        (args("name: Ferry", "name: Harbour"), 400),
        (args("when: weekly", "when: daily"), 400),
        (args("e", "a"), 400),
        (
            json!({"id": id, "version": "0".repeat(40), "find": "hourly", "replace": "daily"}),
            409,
        ),
        (
            json!({"id": bens, "version": v, "find": "hourly", "replace": "daily"}),
            404,
        ),
    ] {
        let e = edit(1, bad.clone()).await.unwrap_err();
        assert_eq!(e.status, status, "{bad}: {e:?}");
    }
    assert_eq!(count(w, "SELECT count(*) FROM asks").await, 0);
    // A change of when asks, on a card that says what goes and comes, and
    // when it would then run: its next three times.
    let o = edit(1, args("when: hourly", "when: Mon..Fri 07:00"))
        .await
        .unwrap();
    assert_eq!(o.result["asked"], json!(true), "{}", o.result);
    let card = ask_card(w, o.result["ask"].as_str().unwrap()).await;
    let html = w.draw(&card).await.unwrap();
    let main = &html[..html.find("Exactly what").unwrap()];
    assert!(main.contains("Change this schedule?"), "{main}");
    assert!(main.contains("Takes out") && main.contains("when: hourly"));
    assert!(main.contains("Puts in") && main.contains("when: Mon..Fri 07:00"));
    assert!(
        main.contains("<b><bdi dir=auto>Ferry</bdi></b><small><bdi dir=auto>Every weekday at 07:00</bdi></small>"),
        "{main}"
    );
    assert_eq!(main.matches("data-style=date>").count(), 3, "{main}");
    // Nothing has changed until the yes.
    assert_eq!(file_of(w, "ana", "Ferry").unwrap(), before);
    assert_eq!(col(w, &id, "version").await, Some(v.clone()));
    w.press(&card, "yes", json!({})).await.unwrap();
    let after = file_of(w, "ana", "Ferry").unwrap();
    assert_eq!(after, before.replace("hourly", "Mon..Fri 07:00"));
    let v2 = col(w, &id, "version").await.unwrap();
    assert_eq!(v2, crate::core::folders::git::blob_id(after.as_bytes()));
    // Its next time is by the file as it now is: Monday at 07:00.
    assert_eq!(
        col(w, &id, "next_run_at").await,
        Some((START - 3600 + 3 * 86_400).to_string())
    );
    // The version it was made on is stale now.
    let e = edit(2, args("Tell me", "Send me")).await.unwrap_err();
    assert_eq!(e.status, 409);
    // In a schedule's own run an edit asks too: no run changes one
    // without the person.
    end_chats(w).await;
    w.db.admin(&format!(
        "UPDATE schedules SET next_run_at = {} WHERE id = '{id}'",
        START + 60
    ))
    .await;
    w.clock.set(START + 60);
    s.rt.then(
        A1,
        calls(
            w,
            A1,
            vec![(
                "edit",
                json!({"id": id, "version": v2, "find": "Tell me the first sailing.", "replace": "Tell me the first and the last sailing."}),
            )],
            "asked",
        ),
    );
    assert_eq!(s.sched.tick().await.started, 1);
    assert_eq!(
        count(w, "SELECT count(*) FROM asks WHERE state = 'pending'").await,
        1
    );
    assert_eq!(file_of(w, "ana", "Ferry").unwrap(), after);
    let ask = w.channel.last();
    let card = ask_card(w, &ask).await;
    let html = w.draw(&card).await.unwrap();
    assert!(html.contains("outside any chat"), "{html}");
    // Declined: the file and the row stay.
    w.press(&card, "no", json!({})).await.unwrap();
    assert_eq!(file_of(w, "ana", "Ferry").unwrap(), after);
    assert_eq!(col(w, &id, "version").await, Some(v2));
    // Only the yes changes one: the person's own call is refused.
    let direct = w
        .kernel
        .act(
            &w.person("ana"),
            "schedule",
            "edit",
            args("hourly", "daily"),
        )
        .await;
    assert!(direct.is_err());
    // Nothing of the file is in the audit log.
    let audit: Vec<String> =
        w.db.admin_rows("SELECT args_summary::text AS a, coalesce(reason, '') AS r FROM audit")
            .await
            .iter()
            .map(|r| format!("{} {}", r.get::<_, String>("a"), r.get::<_, String>("r")))
            .collect();
    assert!(
        audit
            .iter()
            .all(|a| !a.contains("sailing") && !a.contains("Mon..Fri")),
        "{audit:?}"
    );
}

#[tokio::test]
async fn the_propose_and_edit_asks_samples_are_what_their_cards_read() {
    // `Prompt::samples`: the gallery's pictures of propose's and edit's
    // asks say when a schedule runs as the feature would for the same
    // call.
    for (action, name) in [
        ("propose", "weekly"),
        ("propose", "watch"),
        ("edit", "later"),
    ] {
        let a = SCHEDULE.actions.iter().find(|a| a.id == action).unwrap();
        let Does::Change(c) = &a.does else {
            panic!("a change")
        };
        let sample = c
            .ask
            .prompt()
            .unwrap()
            .samples
            .iter()
            .find(|s| s.name == name)
            .unwrap();
        let runs = sample
            .about
            .iter()
            .find(|d| d.kind == crate::core::declare::Shows::Runs)
            .unwrap();
        use crate::core::declare::Shows;
        let times = sample
            .about
            .iter()
            .find(|d| matches!(d.kind, Shows::Times | Shows::Days))
            .unwrap();
        let args = (sample.args)();
        let line = match action {
            "propose" => args["when"].as_str().unwrap().to_string(),
            _ => args["replace"].as_str().unwrap().replace("when: ", ""),
        };
        let when = super::when::When::parse(&line).unwrap();
        assert_eq!(when.words(), runs.value, "{action} {name}");
        let oslo = jiff::tz::TimeZone::get("Europe/Oslo").unwrap();
        let next: Vec<String> = when
            .upcoming(crate::core::cards::GALLERY_NOW, &oslo, 3)
            .iter()
            .map(|t| t.to_string())
            .collect();
        assert_eq!(next.join(","), times.value, "{action} {name}");
        // Days alone where it runs at one time of day.
        assert_eq!(
            times.kind == Shows::Days,
            when.words().contains(" at "),
            "{action} {name}"
        );
    }
}
