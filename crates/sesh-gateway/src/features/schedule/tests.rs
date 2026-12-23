//! Schedules' feature tier (specs/037 contract §13; ADR 0043 d23): its own
//! rules on a real Postgres, through the kernel as each surface reaches
//! it, with the core's scheduler driving its runs against a faked runtime
//! and Open WebUI. Each test names the ledger lines it checks.

use super::SCHEDULE;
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
            let t = super::trigger::Trigger::Every { minutes: 60 };
            let agent = if cx.owner.as_str() == "ana" { A1 } else { B1 };
            super::store::insert(
                &cx.rows,
                &super::store::New {
                    id: &id,
                    agent,
                    name: "Seeded",
                    request: &format!("seeded {mark}"),
                    trigger: &t,
                    recipe: None,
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
    sched: Arc<Scheduler>,
    rt: Arc<FakeRuntime>,
    chats: Arc<FakeChats>,
}

async fn s_with(tune: impl FnOnce(&mut Settings)) -> S {
    let w = world(REG, tune).await;
    end_chats(&w).await;
    let rt = Arc::new(FakeRuntime::default());
    let chats = Arc::new(FakeChats::default());
    let sched = Arc::new(Scheduler::new(w.kernel.clone(), rt.clone(), chats.clone()));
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

/// A schedule of `owner`'s as if approved, due at `next`.
async fn schedule(
    w: &World,
    owner: &str,
    agent: &str,
    trigger: Value,
    next: i64,
    ends: i64,
) -> String {
    let id = sesh_core::util::random_hex(16).unwrap();
    w.db.admin(&format!(
        "INSERT INTO schedules (id, owner, agent, name, request, trigger, state, next_run_at, \
         ends_at, period_secs, created_at) VALUES ('{id}', '{owner}', '{agent}', 'Ferry', \
         'Tell me the first sailing.', '{trigger}'::jsonb, 'active', {next}, {ends}, {}, {START})",
        ends - START
    ))
    .await;
    id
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
    json!({"title": "Ferry", "request": "Tell me the first sailing.", "at": "07:00", "days": ["mon", "tue"]})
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
            .offers
            .actions
            .iter()
            .find(|a| a.id == id)
            .unwrap()
            .surfaces
            .tool
    };
    for id in ["propose", "list", "show", "nothing"] {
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
    // No action of any surface edits a schedule's name, request, trigger
    // or agent: there is none that takes them but the proposal.
    for a in SCHEDULE.offers.actions {
        let input = a.run.input().unwrap();
        let props = input["properties"].as_object().cloned().unwrap_or_default();
        if a.id != "propose" {
            for k in ["title", "request", "every_minutes", "at", "watch", "agent"] {
                assert!(!props.contains_key(k), "{}.{k}", a.id);
            }
        }
    }
    // Propose always asks, offers no standing rule, and the person alone
    // chooses where results go.
    let p = SCHEDULE
        .offers
        .actions
        .iter()
        .find(|a| a.id == "propose")
        .unwrap();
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
    let c = SCHEDULE
        .offers
        .actions
        .iter()
        .find(|a| a.id == "cancel")
        .unwrap();
    let Does::Change(c) = &c.does else { panic!() };
    assert!(!c.standing && c.check.is_some());
    let Ask::Always(prompt) = &c.ask else {
        panic!("always asks")
    };
    assert!(prompt.about.is_some() && prompt.choices.is_empty());
    // The database holds it too: the gateway may delete no schedule, nor
    // change what was approved.
    let w = world(REG, |_| {}).await;
    let r = &w
        .db
        .admin_rows(
            "SELECT has_table_privilege('sesh_test_gateway', 'schedules', 'DELETE') AS del, \
             has_column_privilege('sesh_test_gateway', 'schedules', 'request', 'UPDATE') AS req, \
             has_column_privilege('sesh_test_gateway', 'schedules', 'trigger', 'UPDATE') AS tr, \
             has_column_privilege('sesh_test_gateway', 'schedules', 'agent', 'UPDATE') AS ag, \
             has_column_privilege('sesh_test_gateway', 'schedules', 'chat', 'UPDATE') AS ch, \
             has_column_privilege('sesh_test_gateway', 'schedules', 'state', 'UPDATE') AS st",
        )
        .await[0];
    assert!(!r.get::<_, bool>("del"));
    assert!(!r.get::<_, bool>("req") && !r.get::<_, bool>("tr"));
    assert!(!r.get::<_, bool>("ag") && !r.get::<_, bool>("ch"));
    assert!(r.get::<_, bool>("st"));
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
        .admin_rows(
            "SELECT agent::text AS agent, chat, state, next_run_at, request, rings FROM schedules",
        )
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
            json!({"title": "Bins", "request": "Remind me of the bins.", "every_minutes": 1440}),
        )
        .await
        .unwrap();
    let ask = o.result["ask"].as_str().unwrap().to_string();
    let card = ask_card(&w, &ask).await;
    w.press(&card, "yes", json!({})).await.unwrap();
    let chats: Vec<Option<String>> =
        w.db.admin_rows("SELECT chat FROM schedules ORDER BY created_at, name")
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
        json!({"title": "x", "request": "y"}),
        json!({"title": "x", "request": "y", "every_minutes": 5}),
        json!({"title": "x", "request": "y", "at": "25:00"}),
        json!({"title": "x", "request": "y", "at": "07:00", "every_minutes": 60}),
        json!({"title": "x", "request": "y", "every_minutes": 60, "ends": "2020-01-01"}),
        json!({"title": "x", "request": "y", "every_minutes": 60, "ends": "next week"}),
        json!({"title": "x", "request": "y", "every_minutes": 60, "watch": "http://192.168.1.1/admin"}),
        json!({"title": "x", "request": "y", "every_minutes": 60, "watch": "file:///etc/passwd"}),
        json!({"title": "x", "request": "y", "every_minutes": 60, "run": "rm -rf"}),
    ] {
        let r = w
            .kernel
            .act(&w.agent("a1", 1), "schedule", "propose", bad.clone())
            .await;
        assert_eq!(r.unwrap_err().status, 400, "{bad}");
    }
    assert!(w.channel.all().is_empty(), "nobody was asked");
    // The cap: ana has one already; ben's don't count for her.
    let one = schedule(
        &w,
        "ana",
        A1,
        json!({"every_minutes": 60}),
        START + 60,
        START + 86_400,
    )
    .await;
    schedule(
        &w,
        "ben",
        B1,
        json!({"every_minutes": 60}),
        START + 60,
        START + 86_400,
    )
    .await;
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
        checked, 9,
        "each bad one but the unknown field, then the cap"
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
    let id = schedule(
        w,
        "ana",
        A1,
        json!({"every_minutes": 60}),
        START + 60,
        START + 30 * 86_400,
    )
    .await;
    // Not before its time.
    assert_eq!(s.sched.pass().await.settled().await.started, 0);
    w.clock.set(START + 60);
    s.rt.reply(A1, "The first sailing is at 06:10.");
    assert_eq!(s.sched.pass().await.settled().await.started, 1);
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
    assert_eq!(s.sched.pass().await.settled().await.started, 0);
    assert_eq!(
        col(w, &id, "next_run_at").await,
        Some((START + 3660).to_string())
    );
    assert_eq!(col(w, &id, "last_end").await.as_deref(), Some("finished"));
    // Nothing worth telling: nothing is posted, and nobody notified.
    w.clock.set(START + 3660);
    s.rt.then(
        A1,
        calls(w, A1, vec![("nothing", json!({}))], "nothing new"),
    );
    let before = w.channel.sent().len();
    assert_eq!(s.sched.pass().await.settled().await.started, 1);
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
    let id = schedule(
        w,
        "ana",
        A1,
        json!({"every_minutes": 60}),
        START + 60,
        START + 30 * 86_400,
    )
    .await;
    w.clock.set(START + 60);
    s.rt.then(A1, |_| {
        Box::pin(async {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            Ok(Reply::default())
        })
    });
    tokio::join!(async { s.sched.pass().await.settled().await }, async {
        while s.rt.seen().is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        w.a_chat_comes(A1).await;
    });
    assert!(s.chats.posts().is_empty(), "{:?}", s.chats.posts());
    assert_eq!(col(w, &id, "last_end").await.as_deref(), Some("made_way"));
    assert_eq!(col(w, &id, "failures").await.as_deref(), Some("0"));
    assert_eq!(
        col(w, &id, "next_run_at").await,
        Some((START + 3660).to_string())
    );
}

#[tokio::test]
async fn a_watched_page_runs_only_when_its_text_changes() {
    // L-RUN-020, L-RUN-021, L-CNT-020
    let s = s_with(with(json!({"pause_after": 2}))).await;
    let w = &s.w;
    let url = "https://93.184.216.34/schedule-watch-test";
    let id = schedule(
        w,
        "ana",
        A1,
        json!({"watch": url, "every_minutes": 60}),
        START + 60,
        START + 30 * 86_400,
    )
    .await;
    let hour = |n: i64| START + 60 + n * 3600;
    // The first check records it; nothing runs.
    watch::tests::set(url, Ok("Status:  In transit"));
    w.clock.set(hour(0));
    assert_eq!(s.sched.pass().await.settled().await.started, 0);
    let first = col(w, &id, "page_digest").await.unwrap();
    assert_eq!(first, watch::digest("Status: In transit"));
    // A reflowed page is the same page.
    watch::tests::set(url, Ok("Status:\n In transit"));
    w.clock.set(hour(1));
    assert_eq!(s.sched.pass().await.settled().await.started, 0);
    // A changed one runs once; its run fails, so the old digest stays.
    watch::tests::set(url, Ok("Status: Delivered"));
    w.clock.set(hour(2));
    s.rt.then(A1, fails());
    assert_eq!(s.sched.pass().await.settled().await.started, 1);
    assert_eq!(col(w, &id, "page_digest").await.unwrap(), first);
    // So the change is found again, and this time kept.
    w.clock.set(hour(3));
    s.rt.reply(A1, "It was delivered.");
    assert_eq!(s.sched.pass().await.settled().await.started, 1);
    assert_eq!(
        col(w, &id, "page_digest").await.unwrap(),
        watch::digest("Status: Delivered")
    );
    w.clock.set(hour(4));
    assert_eq!(s.sched.pass().await.settled().await.started, 0);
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
    s.sched.pass().await.settled().await;
    assert_eq!(col(w, &id, "state").await.as_deref(), Some("active"));
    w.clock.set(hour(6));
    s.sched.pass().await.settled().await;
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
    let id = schedule(
        w,
        "ana",
        A1,
        json!({"every_minutes": 60}),
        START + 60,
        START + 30 * 86_400,
    )
    .await;
    for n in 0..2 {
        w.clock.set(START + 60 + n * 3600);
        s.rt.then(A1, fails());
        assert_eq!(s.sched.pass().await.settled().await.started, 1);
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
    assert_eq!(s.sched.pass().await.settled().await.started, 0);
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
    s.sched.pass().await.settled().await;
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
    let id = schedule(
        w,
        "ana",
        A1,
        json!({"every_minutes": 60}),
        START + 60,
        START + 30 * 86_400,
    )
    .await;
    // a1 is in a chat: the run waits.
    let chat = w
        .kernel
        .start_chat(&crate::core::cx::AgentId(A1.into()), Some("c1"))
        .await
        .unwrap();
    w.clock.set(START + 60);
    assert_eq!(s.sched.pass().await.settled().await.started, 0);
    // Its next time comes while it still waits: that one is skipped.
    w.clock.set(START + 3700);
    assert_eq!(s.sched.pass().await.settled().await.started, 0);
    assert_eq!(col(w, &id, "skipped").await.as_deref(), Some("1"));
    assert_eq!(
        col(w, &id, "next_run_at").await,
        Some((START + 3700 + 3600).to_string())
    );
    w.kernel
        .end_chat(&chat.owner, chat.run, false)
        .await
        .unwrap();
    w.clock.set(START + 3700 + 3600);
    assert_eq!(s.sched.pass().await.settled().await.started, 1);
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
        json!({"every_minutes": 1440}),
        START + 30 * 86_400,
        START + 30 * 86_400,
    )
    .await;
    // Its last week: offered once, by a note with its card and one
    // notification.
    w.clock.set(START + 24 * 86_400);
    s.sched.pass().await.settled().await;
    s.sched.pass().await.settled().await;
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
        col(w, &id, "request").await.as_deref(),
        Some("Tell me the first sailing.")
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
    assert_eq!(s.sched.pass().await.settled().await.started, 0);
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
    let short = schedule(
        w,
        "ana",
        A1,
        json!({"every_minutes": 1440}),
        capped + 86_400,
        capped + 5 * 86_400,
    )
    .await;
    w.db.admin(&format!(
        "UPDATE schedules SET period_secs = {} WHERE id = '{short}'",
        5 * 86_400
    ))
    .await;
    s.sched.pass().await.settled().await;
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
    let id = schedule(
        &w,
        "ana",
        A1,
        json!({"every_minutes": 60}),
        START + 60,
        START + 86_400,
    )
    .await;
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
    schedule(
        &w,
        "ana",
        A1,
        json!({"every_minutes": 60}),
        START + 60,
        START + 86_400,
    )
    .await;
    schedule(
        &w,
        "ben",
        B1,
        json!({"every_minutes": 60}),
        START + 60,
        START + 86_400,
    )
    .await;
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
    let id = schedule(
        w,
        "ana",
        A1,
        json!({"every_minutes": 60}),
        START + 3600,
        START + 30 * 86_400,
    )
    .await;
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
    assert_eq!(s.sched.pass().await.settled().await.started, 1);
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
    s.sched.pass().await.settled().await;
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
    let id = schedule(
        w,
        "ana",
        A1,
        json!({"every_minutes": 60}),
        START + 60,
        START + 30 * 86_400,
    )
    .await;
    // The run asks (a proposal of another schedule) and ends waiting.
    w.clock.set(START + 60);
    s.rt.then(
        A1,
        calls(
            w,
            A1,
            vec![(
                "propose",
                json!({"title": "Bins", "request": "Bins.", "every_minutes": 1440}),
            )],
            "asked",
        ),
    );
    s.sched.pass().await.settled().await;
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
    s.sched.pass().await.settled().await;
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
                json!({"title": "Post", "request": "Post.", "every_minutes": 1440}),
            )],
            "asked",
        ),
    );
    s.sched.pass().await.settled().await;
    let ask = w.channel.last();
    w.clock.set(START + 7260);
    s.rt.reply(A1, "later run");
    assert_eq!(s.sched.pass().await.settled().await.started, 1);
    let card = ask_card(w, &ask).await;
    w.press(&card, "yes", json!({})).await.unwrap();
    s.sched.pass().await.settled().await;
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
            json!({"title": "Ferry", "request": "Tell me the first sailing.", "every_minutes": 60}),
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
    let sched = Arc::new(Scheduler::new(w.kernel.clone(), rt.clone(), chats.clone()));
    // Its result's notification rings through quiet hours.
    w.clock.set(START + 3600);
    rt.reply(A1, "06:10.");
    assert_eq!(sched.pass().await.settled().await.started, 1);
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
    assert_eq!(sched.pass().await.settled().await.started, 1);
    assert_eq!(rang(w), [true, false]);
    // And lets it ring again; the operator may too, and the person is told.
    w.press(&list, "ring", json!({"id": id})).await.unwrap();
    assert_eq!(col(w, &id, "rings").await.as_deref(), Some("true"));
    let op = w.operator("ana").await;
    w.kernel
        .act(&op, "schedule", "hush", json!({"id": id}))
        .await
        .unwrap();
    sched.pass().await.settled().await;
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
    let id = schedule(
        &w,
        "ana",
        A1,
        json!({"every_minutes": 60}),
        START + 60,
        START + 86_400,
    )
    .await;
    let bens = schedule(
        &w,
        "ben",
        B1,
        json!({"every_minutes": 60}),
        START + 60,
        START + 86_400,
    )
    .await;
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
    // It asks, and the card names the schedule from its own row.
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
    let other = schedule(
        &w,
        "ana",
        A1,
        json!({"every_minutes": 60}),
        START + 60,
        START + 86_400,
    )
    .await;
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
async fn the_cancel_asks_sample_is_what_its_card_reads_from_the_row() {
    // `Prompt::samples`: the gallery's picture of cancel's ask is the one
    // the person sees for the same schedule, read from its own row.
    let w = world(REG, |_| {}).await;
    let Does::Change(c) = &SCHEDULE
        .offers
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
    w.db.admin(&format!(
        "INSERT INTO schedules (id, owner, agent, name, request, trigger, state, next_run_at, \
         ends_at, period_secs, created_at) VALUES ('{id}', 'ana', '{A1}', '{}', '{}', \
         '{{\"at\": \"07:30\", \"days\": [\"fri\"]}}'::jsonb, 'active', {}, {}, 86400, {START})",
        name.replace('\'', "''"),
        request.replace('\'', "''"),
        START + 60,
        START + 86_400,
    ))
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
            SCHEDULE
                .offers
                .actions
                .iter()
                .find(|a| a.id == "cancel")
                .unwrap(),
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
    let propose = SCHEDULE
        .offers
        .actions
        .iter()
        .find(|a| a.id == "propose")
        .unwrap();
    let Does::Change(c) = &propose.does else {
        panic!("a change")
    };
    let Ask::Always(p) = &c.ask else {
        panic!("always asks")
    };
    assert_eq!(p.question.text(), "Start this schedule?");
    let html = shot(&format!("schedule/ask-propose-{}", p.samples[0].name));
    assert!(
        html.contains(
            "<h1>Start this schedule?</h1><p class=note>It runs again each time, while you are \
away, until it ends or you cancel it.</p>"
        ),
        "{html}"
    );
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
    let sched = Arc::new(Scheduler::new(w.kernel.clone(), rt.clone(), chats.clone()));
    let id = schedule(
        &w,
        "ana",
        A1,
        json!({"every_minutes": 60}),
        START + 60,
        START + 30 * 86_400,
    )
    .await;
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
    assert_eq!(sched.pass().await.settled().await.started, 1);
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
    assert_eq!(sched.pass().await.settled().await.started, 1);
    let seen = rt.seen();
    assert_eq!(seen.len(), 2);
    assert_ne!(seen[1].words.text(), RUN_WORDS.text());
    assert_eq!(col(&w, &id, "skipped").await.as_deref(), Some("1"));
    assert_eq!(
        col(&w, &id, "next_run_at").await,
        Some((START + 60 + 2 * 3600).to_string())
    );
    // The job over, the schedule fires again at its time.
    w.db.admin(&format!(
        "UPDATE jobs SET state = 'stopped' WHERE id = '{job_id}'"
    ))
    .await;
    w.clock.set(START + 60 + 2 * 3600);
    rt.reply(A1, "The 7:10 is first.");
    assert_eq!(sched.pass().await.settled().await.started, 1);
    assert_eq!(rt.seen()[2].words.text(), RUN_WORDS.text());
    assert_eq!(col(&w, &id, "skipped").await.as_deref(), Some("1"));
    let _ = chats;
}

/// A recipe of ana's, as if she saved it from a job that ended proven.
async fn recipe(w: &World, name: &str) {
    let id = sesh_core::util::random_hex(16).unwrap();
    let steps = json!([
        {"kind": "find", "title": "Morning", "about": "Morning sailings"},
        {"kind": "find", "title": "Evening", "about": "Evening sailings"},
        {"kind": "find", "title": "Prices", "about": "What each costs"},
    ]);
    w.db.admin(&format!(
        "INSERT INTO job_recipes (id, owner, name, request, steps, made_at) VALUES \
         ('{id}', 'ana', '{name}', 'Compare this week''s sailings.', '{steps}'::jsonb, {START})"
    ))
    .await;
}

#[tokio::test]
async fn a_schedule_with_a_recipe_begins_its_job_with_no_run_and_pauses_when_it_is_gone() {
    // specs/093 FR-040, FR-042, FR-043, FR-014
    let w = world(REG_WORK, |_| {}).await;
    end_chats(&w).await;
    let rt = Arc::new(FakeRuntime::default());
    let chats = Arc::new(FakeChats::default());
    let sched = Arc::new(Scheduler::new(w.kernel.clone(), rt.clone(), chats.clone()));
    recipe(&w, "Ferry week").await;
    chats.own("ana", "c-ferry");
    let id = schedule(
        &w,
        "ana",
        A1,
        json!({"every_minutes": 60}),
        START + 60,
        START + 30 * 86_400,
    )
    .await;
    // What it does is the recipe, by its name, and it posts in a chat.
    w.db.admin(&format!(
        "UPDATE schedules SET chat = 'c-ferry', request = '', recipe = 'ferry WEEK' \
         WHERE id = '{id}'"
    ))
    .await;
    // Its time comes: the job begins from the recipe's plan. No run of
    // the schedule's is started to plan it, and nobody is asked again.
    w.clock.set(START + 60);
    rt.reply(A1, "Nothing yet.");
    sched.pass().await.settled().await;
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
        Some((START + 60 + 3600).to_string())
    );
    assert_eq!(col(&w, &id, "failures").await.as_deref(), Some("0"));
    assert_eq!(
        count(&w, "SELECT used::bigint FROM job_recipes").await,
        1,
        "the recipe counts its use"
    );
    // The person is told where the schedule posts, with the job's card.
    assert!(
        chats
            .posts()
            .iter()
            .any(|(p, chat)| chat == "c-ferry" && p.text.contains("from your recipe")),
        "{:?}",
        chats.posts()
    );
    // Its next time comes while that job is unfinished: nothing begins,
    // and the time is counted as skipped.
    w.clock.set(START + 60 + 3600);
    rt.reply(A1, "Nothing yet.");
    sched.pass().await.settled().await;
    assert_eq!(count(&w, "SELECT count(*) FROM jobs").await, 1);
    assert_eq!(col(&w, &id, "skipped").await.as_deref(), Some("1"));
    // That job over, the next time begins another.
    w.db.admin(&format!(
        "UPDATE jobs SET state = 'stopped' WHERE id = '{first}'"
    ))
    .await;
    w.clock.set(START + 60 + 2 * 3600);
    rt.reply(A1, "Nothing yet.");
    sched.pass().await.settled().await;
    assert_eq!(count(&w, "SELECT count(*) FROM jobs").await, 2);
    assert_eq!(col(&w, &id, "skipped").await.as_deref(), Some("1"));
    assert_eq!(count(&w, "SELECT used::bigint FROM job_recipes").await, 2);
    // The recipe removed, the schedule pauses at its next time and says
    // so; nothing begins, and no run is started in its place.
    w.db.admin("UPDATE jobs SET state = 'stopped'").await;
    w.db.admin("DELETE FROM job_recipes").await;
    let told = notes(&w);
    w.clock.set(START + 60 + 3 * 3600);
    sched.pass().await.settled().await;
    assert_eq!(count(&w, "SELECT count(*) FROM jobs").await, 2);
    assert_eq!(col(&w, &id, "state").await.as_deref(), Some("paused"));
    assert_eq!(
        col(&w, &id, "paused_why").await.as_deref(),
        Some("recipe_gone")
    );
    assert!(
        chats
            .posts()
            .iter()
            .any(|(p, _)| p.text.contains("the recipe it runs was removed")),
        "{:?}",
        chats.posts()
    );
    assert!(notes(&w) > told, "the person is notified");
    assert!(
        rt.seen().iter().all(|r| r.words.text() != RUN_WORDS.text()),
        "no scheduled run"
    );
    // Its card says why it is paused, and names the recipe as outside text.
    let card = w.card("ana", "schedule", "list", Some(&id), Some(A1)).await;
    let html = w.draw(&card).await.unwrap();
    assert!(html.contains("Paused: its recipe is gone"), "{html}");
    assert!(
        html.contains("Each time, it starts your recipe") && html.contains("ferry WEEK"),
        "{html}"
    );
}

#[tokio::test]
async fn a_proposal_takes_a_request_or_a_recipe_the_person_has_and_never_both() {
    // specs/093 FR-040, FR-047 (a name that is no recipe's starts nothing)
    let w = world(REG_WORK, |_| {}).await;
    recipe(&w, "Ferry week").await;
    let propose = |args: Value| {
        let w = &w;
        async move {
            w.kernel
                .act(&w.agent("a1", 1), "schedule", "propose", args)
                .await
        }
    };
    let when = json!({"title": "Ferry", "at": "07:00", "days": ["mon"]});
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
        with(json!({"request": "Tell me the first sailing.", "recipe": "Ferry week"})),
    ] {
        let e = propose(args).await.unwrap_err();
        assert_eq!(e.status, 400);
        assert!(e.message.contains("either a request or a recipe"), "{e:?}");
    }
    // So is a name that is no recipe of this person's: ben's agent can't
    // schedule ana's.
    let e = propose(with(json!({"recipe": "Harbour"})))
        .await
        .unwrap_err();
    assert!(e.message.contains("no recipe with that name"), "{e:?}");
    let theirs = w
        .kernel
        .act(
            &w.agent("b1", 1),
            "schedule",
            "propose",
            with(json!({"recipe": "Ferry week"})),
        )
        .await
        .unwrap_err();
    assert!(
        theirs.message.contains("no recipe with that name"),
        "{theirs:?}"
    );
    assert_eq!(count(&w, "SELECT count(*) FROM asks").await, 0);
    // One the person has is put to them with its name on the card.
    let o = propose(with(json!({"recipe": "ferry week"})))
        .await
        .unwrap();
    assert_eq!(o.result["asked"], json!(true), "{}", o.result);
    let ask = o.result["ask"].as_str().unwrap().to_string();
    let card = ask_card(&w, &ask).await;
    let html = w.draw(&card).await.unwrap();
    assert!(html.contains("Start this schedule?"), "{html}");
    assert!(
        html.contains("Each time, it starts your recipe") && html.contains("ferry week"),
        "{html}"
    );
    assert!(!html.contains("your agent is asked"), "{html}");
    // Their yes makes it: the recipe's name is kept, and no request.
    let said = w.press(&card, "yes", json!({"choice_0": "main"})).await;
    assert!(matches!(said, Ok(Pressed::Said(_))), "{said:?}");
    let row = &w
        .db
        .admin_rows("SELECT request, recipe FROM schedules")
        .await[0];
    assert_eq!(row.get::<_, String>("request"), "");
    assert_eq!(
        row.get::<_, Option<String>>("recipe").as_deref(),
        Some("ferry week")
    );
}
