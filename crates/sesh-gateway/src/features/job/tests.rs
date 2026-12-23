//! Jobs' feature tier (specs/093): its own rules on a real Postgres,
//! through the kernel as each surface reaches it, with the core's
//! scheduler driving its runs against a faked runtime and Open WebUI.

use super::JOB;
use super::source;
use crate::core::agents::{self, Surface, observe};
use crate::core::cx::{AgentId, Cx, Refusal, RunId};
use crate::core::declare::{Ask, Does, Feature, ToolIn};
use crate::core::kernel::Settings;
use crate::core::runs::scheduler::{Reply, RunRequest, RuntimeFailed, Scheduler};
use crate::core::seams::executor::{Executor, Ran, Script};
use crate::core::testing::fakes::{FakeChats, FakeRuntime};
use crate::core::testing::probe::PROBE;
use crate::core::testing::world::{A1, B1, Pressed, TestCard, World, world};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

static REG: &[&Feature] = &[&PROBE, &JOB];

/// The conformance walk's seed: one job of the owner's.
pub(super) struct JobSeed;

pub(super) static SEED: JobSeed = JobSeed;

impl crate::core::declare::Seed for JobSeed {
    fn seed<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        mark: &'a str,
    ) -> BoxFuture<'a, Result<crate::core::declare::Ids, Refusal>> {
        Box::pin(async move {
            use super::plan::{Kind, Planned};
            use crate::core::testing::world::{A1, B1};
            let id = sesh_core::util::random_hex(16).unwrap();
            let agent = if cx.owner.as_str() == "ana" { A1 } else { B1 };
            let step = |kind, title: &str| Planned {
                kind,
                title: title.into(),
                about: format!("seeded {mark}"),
                tool: None,
                args: None,
                hours: None,
                question: None,
            };
            super::store::insert(
                &cx.rows,
                &super::store::New {
                    id: &id,
                    agent,
                    chat: None,
                    request: &format!("seeded {mark}"),
                    steps: &[
                        step(Kind::Find, "Look"),
                        step(Kind::Write, "Write"),
                        step(Kind::Final, "Final Review"),
                    ],
                    skill: None,
                    now: cx.now,
                },
            )
            .await?;
            // A skill whose file is named by the same id, so the one `id`
            // the walk passes finds the job for the job's actions and the
            // skill for `remove`.
            let text = format!(
                "---\nname: {id}\n---\nseeded {mark}\n\n## Steps\n\n\
1. find: Look\n   seeded {mark}\n\n2. find: Look again\n   seeded {mark}\n"
            );
            cx.folder()
                .write(
                    "save",
                    &[crate::core::folders::Write {
                        top: super::skill::TOP,
                        path: &super::skill::path(&id),
                        from: None,
                        text: &text,
                        topic: None,
                    }],
                )
                .await?;
            Ok(vec![("id", id)])
        })
    }
}

// -- Helpers -------------------------------------------------------------------

/// No agent here has scripts: an executor that runs nothing.
struct NoScripts;

impl Executor for NoScripts {
    fn run<'a>(&'a self, _agent: &'a str, _s: &'a Script<'a>) -> BoxFuture<'a, Ran> {
        Box::pin(async { Ran::Timeout })
    }

    fn host(&self, _agent: &str) -> Option<String> {
        None
    }
}

/// A world with the core's scheduler, its runtime and Open WebUI faked,
/// and the agent's surface, through which a run's calls are kept.
struct J {
    w: World,
    sched: Scheduler,
    rt: Arc<FakeRuntime>,
    chats: Arc<FakeChats>,
    surface: Arc<Surface>,
}

/// What a sitting's calls came back with: whether each was an error,
/// and its text.
type Back = Arc<Mutex<Vec<(bool, String)>>>;

async fn j_with(tune: impl FnOnce(&mut Settings)) -> J {
    let w = world(REG, tune).await;
    let rt = Arc::new(FakeRuntime::default());
    let chats = Arc::new(FakeChats::default());
    let sched = Scheduler::new(w.kernel.clone(), rt.clone(), chats.clone());
    let surface = Arc::new(Surface::new(
        w.kernel.clone(),
        Arc::new(NoScripts),
        agents::Settings {
            status_base: "http://people.test".into(),
            ..agents::Settings::default()
        },
    ));
    J {
        w,
        sched,
        rt,
        chats,
        surface,
    }
}

async fn j() -> J {
    j_with(|_| {}).await
}

async fn end_chats(w: &World) {
    w.db.admin(
        "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 0 WHERE id < 1000",
    )
    .await;
}

fn step(kind: &str, title: &str) -> Value {
    json!({"kind": kind, "title": title, "about": format!("{title} for the hike")})
}

fn do_step(title: &str, tool: &str) -> Value {
    json!({"kind": "do", "title": title, "about": "Keep it", "tool": tool})
}

fn plan(steps: Vec<Value>) -> Value {
    json!({"request": "Plan Saturday's hike.", "steps": steps})
}

/// Three things to find: long work.
fn finds() -> Value {
    finds_for("Plan Saturday's hike.")
}

/// The same for another request: a call made again in the same words
/// collects the first one's answer and asks nobody.
fn finds_for(request: &str) -> Value {
    json!({"request": request, "steps": [
        step("find", "Trails"),
        step("find", "Weather"),
        step("find", "Parking"),
    ]})
}

/// Agent a1 hands `plan` over in its chat run `n`; the ask's id.
async fn hand(j: &J, n: i64, plan: Value) -> String {
    let o =
        j.w.kernel
            .act(&j.w.agent("a1", n), "job", "start", plan)
            .await
            .unwrap();
    assert_eq!(o.result["asked"], json!(true), "{}", o.result);
    o.result["ask"].as_str().unwrap().to_string()
}

async fn ask_card(w: &World, id: &str) -> TestCard {
    w.card("ana", "core", "ask", Some(id), Some(A1)).await
}

/// The id of the job that took chat run `n`.
async fn took(w: &World, n: i64) -> String {
    w.db.admin_rows(&format!("SELECT id FROM jobs WHERE taken_run = {n}"))
        .await[0]
        .get("id")
}

/// Ana starts `plan`, handed over in a1's chat run `n`; the chats are
/// over, so the scheduler runs its steps. The job's id.
async fn started_in(j: &J, n: i64, plan: Value) -> String {
    let ask = hand(j, n, plan).await;
    let card = ask_card(&j.w, &ask).await;
    j.w.press(&card, "yes", json!({})).await.unwrap();
    let id = took(&j.w, n).await;
    end_chats(&j.w).await;
    id
}

async fn started(j: &J, plan: Value) -> String {
    started_in(j, 1, plan).await
}

/// A column of job `id`, as text.
async fn col(w: &World, id: &str, column: &str) -> String {
    w.db.admin_rows(&format!(
        "SELECT {column}::text AS v FROM jobs WHERE id = '{id}'"
    ))
    .await[0]
        .get::<_, Option<String>>("v")
        .unwrap_or_default()
}

/// A column of step `n` of job `id`, as text.
async fn step_col(w: &World, id: &str, n: i32, column: &str) -> String {
    w.db.admin_rows(&format!(
        "SELECT {column}::text AS v FROM job_steps WHERE job = '{id}' AND n = {n}"
    ))
    .await[0]
        .get::<_, Option<String>>("v")
        .unwrap_or_default()
}

async fn count(w: &World, sql: &str) -> i64 {
    w.db.admin_rows(sql).await[0].get::<_, i64>(0)
}

/// Something of ana's for a read to bring back.
async fn item(w: &World, text: &str) {
    w.db.admin(&format!(
        "INSERT INTO probe_items (owner, text) VALUES ('ana', '{text}')"
    ))
    .await;
}

/// A script: a1 makes `calls` through its surface in the run, so the
/// gate keeps each, then replies `reply`. What came back lands in
/// `back`.
fn sits(
    j: &J,
    calls: Vec<(&'static str, Value)>,
    reply: &'static str,
) -> (
    impl FnOnce(RunRequest) -> BoxFuture<'static, Result<Reply, RuntimeFailed>> + Send + 'static,
    Back,
) {
    let surface = j.surface.clone();
    let back: Back = Arc::default();
    let out = back.clone();
    let script = move |req: RunRequest| -> BoxFuture<'static, Result<Reply, RuntimeFailed>> {
        Box::pin(async move {
            for (tool, args) in calls {
                let r = surface
                    .direct(
                        &AgentId(A1.into()),
                        Some(req.run),
                        tool,
                        args,
                        std::future::pending::<()>(),
                        &agents::mcp::Plain,
                    )
                    .await;
                out.lock().unwrap().push(r);
            }
            Ok(Reply {
                text: reply.to_string(),
            })
        })
    };
    (script, back)
}

/// One sitting: a1 makes `calls`, replies `reply`, and the scheduler
/// passes once. What the calls came back with.
async fn sit(j: &J, calls: Vec<(&'static str, Value)>, reply: &'static str) -> Vec<(bool, String)> {
    let (script, back) = sits(j, calls, reply);
    j.rt.then(A1, script);
    j.sched.tick().await;
    back.lock().unwrap().clone()
}

fn list() -> (&'static str, Value) {
    ("probe_list", json!({}))
}

/// A call in a1's chat run `n`, through its surface.
async fn in_chat(j: &J, n: i64, tool: &str, args: Value) -> (bool, String) {
    j.surface
        .direct(
            &AgentId(A1.into()),
            Some(RunId(n)),
            tool,
            args,
            std::future::pending::<()>(),
            &agents::mcp::Plain,
        )
        .await
}

fn posts(j: &J) -> Vec<String> {
    j.chats
        .posts()
        .iter()
        .map(|(p, _)| p.text.clone())
        .collect()
}

async fn track(w: &World, id: &str) -> TestCard {
    w.card("ana", "job", "track", Some(id), Some(A1)).await
}

// -- The declaration ------------------------------------------------------------

#[tokio::test]
async fn the_declaration_is_what_it_should_be() {
    // FR-014, FR-068: the agent's one tool is `start`, which always asks
    // and has no standing rule; no tool reads, stops, answers or skips.
    let tool = |id: &str| {
        JOB.actions
            .iter()
            .find(|a| a.id == id)
            .unwrap()
            .surfaces
            .tool
    };
    assert_eq!(tool("start"), Some(ToolIn::AnyRun));
    for id in ["stop", "answer", "retry", "skip", "page", "list"] {
        assert_eq!(tool(id), None, "{id}");
    }
    let s = JOB.actions.iter().find(|a| a.id == "start").unwrap();
    let Does::Change(c) = &s.does else { panic!() };
    assert!(!c.standing && c.check.is_some());
    assert!(matches!(c.ask, Ask::Always(_)));
    // The person alone answers and skips: neither is a command.
    for id in ["answer", "retry", "skip"] {
        let a = JOB.actions.iter().find(|a| a.id == id).unwrap();
        assert!(a.surfaces.command.is_none(), "{id}");
    }
    // Its words follow the tool-words contract: the core says who is
    // asked.
    assert!(!s.about.text().contains("asked"), "{}", s.about.text());
}

// -- T021: a plan is put to the person -----------------------------------------

#[tokio::test]
async fn a_plan_is_put_to_the_person_and_not_now_keeps_nothing() {
    // FR-013, FR-014
    let j = j().await;
    let ask = hand(
        &j,
        1,
        plan(vec![
            step("find", "Trails"),
            step("find", "<b>Weather</b>"),
            do_step("Add it", "probe_add"),
            step("write", "Write up"),
        ]),
    )
    .await;
    // Nothing is kept before the yes.
    assert_eq!(count(&j.w, "SELECT count(*) FROM jobs").await, 0);
    let card = ask_card(&j.w, &ask).await;
    let html = j.w.draw(&card).await.unwrap();
    assert!(html.contains("Start this job?"), "{html}");
    assert!(
        html.contains("Plan Saturday") && html.contains("Trails"),
        "{html}"
    );
    // The agent's titles are outside text, and the last write step gives
    // way to the gateway's Final Review.
    assert!(
        html.contains("&lt;b&gt;Weather&lt;/b&gt;") && !html.contains("<b>Weather"),
        "{html}"
    );
    let shown = html.split("<details").next().unwrap();
    assert!(
        shown.contains("Final Review") && !shown.contains("Write up"),
        "{html}"
    );
    assert!(html.contains("probe_add"), "{html}");
    // The plan is drawn as the tracker draws a job: one step a mark on
    // the line, none of them begun.
    assert!(shown.contains("<ol class=track><li class=open>"), "{html}");
    assert_eq!(
        shown.matches("<li class=open>").count(),
        shown.matches("<li class=").count(),
        "{html}"
    );
    assert!(
        html.contains(">Start<") && html.contains(">Not now<"),
        "{html}"
    );
    j.w.press(&card, "no", json!({})).await.unwrap();
    assert_eq!(count(&j.w, "SELECT count(*) FROM jobs").await, 0);
    assert_eq!(count(&j.w, "SELECT count(*) FROM job_steps").await, 0);
    end_chats(&j.w).await;
    assert_eq!(j.sched.tick().await.started, 0);
}

#[tokio::test]
async fn a_plan_is_refused_before_anyone_is_asked() {
    // FR-010, FR-012, FR-032
    let j = j().await;
    let refused = |r: Result<crate::core::cx::Outcome, crate::core::kernel::Refused>| {
        r.err().map(|e| e.message).unwrap_or_default()
    };
    let act = |n: i64, p: Value| {
        let (k, who) = (j.w.kernel.clone(), j.w.agent("a1", n));
        async move { k.act(&who, "job", "start", p).await }
    };
    // Small work is done now.
    let small = refused(act(1, plan(vec![step("find", "Look"), step("write", "Write")])).await);
    assert_eq!(small, super::plan::SMALL.text());
    // A do step names a tool of the agent's own that changes something.
    let read = refused(
        act(
            1,
            plan(vec![
                step("find", "A"),
                step("find", "B"),
                do_step("C", "probe_list"),
            ]),
        )
        .await,
    );
    assert!(
        read.starts_with("The plan was not taken. Step 3 is a do step"),
        "{read}"
    );
    assert_eq!(count(&j.w, "SELECT count(*) FROM asks").await, 0);
    // Three unfinished jobs are the most a person may have.
    for n in 1..=3 {
        let ask = hand(&j, n, finds_for(&format!("Plan hike {n}."))).await;
        j.w.press(&ask_card(&j.w, &ask).await, "yes", json!({}))
            .await
            .unwrap();
    }
    assert_eq!(count(&j.w, "SELECT count(*) FROM jobs").await, 3);
    let asks = count(&j.w, "SELECT count(*) FROM asks").await;
    let full = refused(act(4, finds()).await);
    assert_eq!(
        full,
        "Your owner has 3 jobs that are not finished, the most they may. Nothing was started. \
Reply with what you have."
    );
    assert_eq!(count(&j.w, "SELECT count(*) FROM asks").await, asks);
    // Ben has none of them: his agent's plan is put to him.
    let o =
        j.w.kernel
            .act(&j.w.agent("b1", 1), "job", "start", finds())
            .await
            .unwrap();
    assert_eq!(o.result["asked"], json!(true));
}

#[tokio::test]
async fn once_a_plan_is_handed_over_the_run_only_replies() {
    // FR-015
    let j = j().await;
    item(&j.w, "one").await;
    let (err, out) = in_chat(&j, 1, "probe_list", json!({})).await;
    assert!(!err, "{out}");
    let (_, out) = in_chat(&j, 1, "job_start", finds()).await;
    assert!(out.contains("\"asked\":true"), "{out}");
    // The plan is with the person: nothing more is called.
    let (err, out) = in_chat(&j, 1, "probe_list", json!({})).await;
    assert!(err && out == observe::WITH, "{out}");
    let ask: String = j.w.db.admin_rows("SELECT id FROM asks").await[0].get("id");
    let said =
        j.w.press(&ask_card(&j.w, &ask).await, "yes", json!({}))
            .await
            .unwrap();
    assert!(matches!(said, Pressed::Said(_) | Pressed::Opened(_)));
    let id = took(&j.w, 1).await;
    assert_eq!(col(&j.w, &id, "taken_run").await, "1");
    assert_eq!(col(&j.w, &id, "chat").await, "chat-a1-1");
    // The job has the run's work now.
    let (err, out) = in_chat(&j, 1, "probe_list", json!({})).await;
    assert!(err && out == observe::TAKEN, "{out}");
    // Another chat of the agent's goes on as ever.
    let (err, _) = in_chat(&j, 2, "probe_list", json!({})).await;
    assert!(!err);
    // The tracker card is the job's.
    let html = j.w.draw(&track(&j.w, &id).await).await.unwrap();
    assert!(
        html.contains("Trails") && html.contains("Final Review"),
        "{html}"
    );
}

// -- T022: one step a run --------------------------------------------------------

#[tokio::test]
async fn a_job_runs_one_step_a_sitting_and_proves_each_from_the_record() {
    // FR-016, FR-019, FR-020, FR-027, FR-028
    let j = j().await;
    item(&j.w, "ridge trail").await;
    let id = started(
        &j,
        plan(vec![
            step("find", "Trails"),
            step("find", "Weather"),
            do_step("Add it", "probe_add"),
            step("write", "Write up"),
        ]),
    )
    .await;
    assert_eq!(count(&j.w, "SELECT count(*) FROM job_steps").await, 4);

    // Step 1: a read that brings something back proves it.
    let got = sit(&j, vec![list()], "The ridge trail is open.").await;
    assert!(!got[0].0, "{got:?}");
    let seen = j.rt.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].words.text(), source::step_words(1, 10).text());
    assert!(seen[0].so_far.is_empty());
    let page = &seen[0].request;
    assert!(page.contains("Plan Saturday's hike."), "{page}");
    assert!(
        page.contains("Trails") && page.contains("Final Review"),
        "{page}"
    );
    assert!(
        page.trim_end()
            .ends_with("Do step 1 only. You have 10 calls."),
        "{page}"
    );
    assert_eq!(step_col(&j.w, &id, 1, "state").await, "proven");
    assert_eq!(
        step_col(&j.w, &id, 1, "note").await,
        "The ridge trail is open."
    );
    assert_eq!(col(&j.w, &id, "step").await, "2");
    // Nothing is posted for a step.
    assert!(posts(&j).is_empty(), "{:?}", posts(&j));

    // Step 2: the same result again is nothing new; a new one proves it.
    item(&j.w, "rain at noon").await;
    sit(&j, vec![list()], "Rain at noon.").await;
    let page = &j.rt.seen()[1].request;
    assert!(page.contains("The ridge trail is open."), "{page}");
    assert!(
        page.trim_end()
            .ends_with("Do step 2 only. You have 10 calls."),
        "{page}"
    );
    assert_eq!(step_col(&j.w, &id, 2, "state").await, "proven");

    // Step 3: its change, made by its tool, proves it.
    let got = sit(
        &j,
        vec![("probe_add", json!({"text": "pack a coat"}))],
        "Added.",
    )
    .await;
    assert!(!got[0].0, "{got:?}");
    assert_eq!(step_col(&j.w, &id, 3, "state").await, "proven");
    assert_eq!(
        count(
            &j.w,
            "SELECT count(*) FROM probe_items WHERE text = 'pack a coat'"
        )
        .await,
        1
    );

    // Final Review: no tools, and its reply is the result.
    let got = sit(&j, vec![list()], "Take the ridge trail early, with a coat.").await;
    assert!(
        got[0].0 && got[0].1.contains(&source::NO_TOOLS.text()),
        "{got:?}"
    );
    assert_eq!(j.rt.seen()[3].words.text(), source::FINAL_WORDS.text());
    assert_eq!(col(&j.w, &id, "state").await, "done");
    let posts = posts(&j);
    assert_eq!(posts.len(), 1, "{posts:?}");
    assert!(
        posts[0].contains("Job done: every step is proven."),
        "{posts:?}"
    );
    assert!(
        posts[0].contains("Take the ridge trail early, with a coat."),
        "{posts:?}"
    );
    // It runs nothing more.
    assert_eq!(j.sched.tick().await.started, 0);
    // The card shows each step proven.
    let html = j.w.draw(&track(&j.w, &id).await).await.unwrap();
    assert_eq!(html.matches("class=proven").count(), 4, "{html}");
}

#[tokio::test]
async fn a_step_with_no_reply_gets_its_note_from_the_record_and_a_write_step_needs_a_note() {
    // FR-016 (write), FR-020
    let j = j().await;
    item(&j.w, "ridge trail").await;
    let id = started(
        &j,
        plan(vec![
            step("find", "Trails"),
            step("write", "Draft"),
            step("find", "Weather"),
            step("find", "Parking"),
        ]),
    )
    .await;
    sit(&j, vec![list()], "").await;
    assert_eq!(step_col(&j.w, &id, 1, "state").await, "proven");
    let note = step_col(&j.w, &id, 1, "note").await;
    assert!(note.contains("probe_list"), "{note}");
    // A write step with nothing written is not proven.
    sit(&j, vec![], "").await;
    assert_eq!(step_col(&j.w, &id, 2, "state").await, "open");
    assert_eq!(step_col(&j.w, &id, 2, "why").await, "no_note");
    sit(&j, vec![], "A draft of the day.").await;
    assert_eq!(step_col(&j.w, &id, 2, "state").await, "proven");
}

#[tokio::test]
async fn a_step_that_brings_nothing_new_is_tried_again_then_the_job_is_stuck() {
    // FR-016 (find), FR-018, FR-022, FR-023, FR-034
    let j = j().await;
    item(&j.w, "ridge trail").await;
    // What the chat read before the plan is the job's, and its first
    // step's: the card says it was found before the job started.
    let (err, _) = in_chat(&j, 1, "probe_list", json!({})).await;
    assert!(!err);
    let id = started(&j, finds()).await;
    sit(&j, vec![list()], "I found the ridge trail.").await;
    assert_eq!(step_col(&j.w, &id, 1, "state").await, "proven");
    let html = j.w.draw(&track(&j.w, &id).await).await.unwrap();
    assert!(html.contains("before the job started"), "{html}");
    // Step 2 reads what the job holds already: a reply is no proof.
    sit(&j, vec![list()], "I found the weather.").await;
    assert_eq!(step_col(&j.w, &id, 2, "state").await, "open");
    assert_eq!(step_col(&j.w, &id, 2, "tries").await, "1");
    assert_eq!(step_col(&j.w, &id, 2, "why").await, "no_new");
    sit(&j, vec![], "Done!").await;
    // The second try's page said why the first did not count.
    let page = &j.rt.seen()[2].request;
    assert!(page.contains("did not count"), "{page}");
    assert_eq!(col(&j.w, &id, "state").await, "stuck");
    assert_eq!(step_col(&j.w, &id, 2, "state").await, "stuck");
    // The person is told once, with the card; nothing runs.
    j.sched.tick().await;
    j.sched.tick().await;
    let said = posts(&j);
    assert_eq!(
        said.iter()
            .filter(|p| p.contains("This job is stuck at a step."))
            .count(),
        1,
        "{said:?}"
    );
    assert_eq!(j.rt.seen().len(), 3);
    let card = track(&j.w, &id).await;
    let html = j.w.draw(&card).await.unwrap();
    assert!(
        html.contains("class=stuck") && html.contains(">Retry<"),
        "{html}"
    );
    assert!(
        html.contains(">Skip this step<") && html.contains(">Stop<"),
        "{html}"
    );
    // The operator can't skip a step; the agent has no such tool.
    let op = j.w.operator("ana").await;
    assert!(
        j.w.kernel
            .act(&op, "job", "skip", json!({"id": id}))
            .await
            .is_err()
    );
    // Retry: two more tries.
    j.w.press(&card, "retry", json!({"id": id})).await.unwrap();
    assert_eq!(col(&j.w, &id, "state").await, "running");
    assert_eq!(step_col(&j.w, &id, 2, "tries").await, "0");
    sit(&j, vec![], "Nothing.").await;
    sit(&j, vec![], "Nothing.").await;
    assert_eq!(col(&j.w, &id, "state").await, "stuck");
    // Skip: the step is never proven, and the job goes on.
    let card = track(&j.w, &id).await;
    j.w.press(&card, "skip", json!({"id": id})).await.unwrap();
    assert_eq!(step_col(&j.w, &id, 2, "state").await, "skipped");
    assert_eq!(col(&j.w, &id, "step").await, "3");
    item(&j.w, "rain").await;
    sit(&j, vec![list()], "Rain.").await;
    assert_eq!(step_col(&j.w, &id, 3, "state").await, "proven");
    let html = j.w.draw(&track(&j.w, &id).await).await.unwrap();
    assert!(
        html.contains("class=skipped") && html.contains("Skipped by you"),
        "{html}"
    );
}

#[tokio::test]
async fn a_sitting_that_used_every_call_and_found_something_sits_again() {
    // FR-021
    let j = j_with(|s| {
        s.calls = 2;
        s.hand_over = 2;
    })
    .await;
    item(&j.w, "ridge trail").await;
    let id = started(&j, finds()).await;
    sit(
        &j,
        vec![list(), ("probe_find", json!({"q": "ridge"}))],
        "Still looking.",
    )
    .await;
    // Not judged yet: the same step sits again, in the same try.
    assert_eq!(step_col(&j.w, &id, 1, "state").await, "open");
    assert_eq!(step_col(&j.w, &id, 1, "tries").await, "0");
    assert_eq!(step_col(&j.w, &id, 1, "sittings").await, "1");
    assert_eq!(step_col(&j.w, &id, 1, "note").await, "Still looking.");
    sit(&j, vec![], "The ridge trail.").await;
    assert!(j.rt.seen()[1].request.contains("Do step 1 only."));
    // Judged over both sittings: the first one's read proves it.
    assert_eq!(step_col(&j.w, &id, 1, "state").await, "proven");
    assert_eq!(col(&j.w, &id, "sittings").await, "2");
}

/// A sitting the runtime doesn't answer within the run's limit.
fn too_slow(j: &J) {
    j.rt.then(
        A1,
        |_req: RunRequest| -> BoxFuture<'static, Result<Reply, RuntimeFailed>> {
            Box::pin(async {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                Ok(Reply {
                    text: "late".into(),
                })
            })
        },
    );
}

#[tokio::test]
async fn a_sitting_cut_short_by_its_limit_gets_another_sitting() {
    // specs/104 FR-009: a slow model is no failed try until the try's
    // sittings are used.
    let j = j_with(|s| s.run_secs = 1).await;
    let id = started(&j, finds()).await;
    too_slow(&j);
    j.sched.tick().await;
    assert_eq!(step_col(&j.w, &id, 1, "state").await, "open");
    assert_eq!(step_col(&j.w, &id, 1, "tries").await, "0");
    assert_eq!(step_col(&j.w, &id, 1, "sittings").await, "1");
    too_slow(&j);
    j.sched.tick().await;
    assert_eq!(step_col(&j.w, &id, 1, "tries").await, "0");
    // The try's last sitting cut short is a failed try, as before.
    too_slow(&j);
    j.sched.tick().await;
    assert_eq!(step_col(&j.w, &id, 1, "tries").await, "1");
    assert_eq!(step_col(&j.w, &id, 1, "why").await, "broke");
}

#[tokio::test]
async fn a_step_that_made_way_is_no_try() {
    // specs/104 FR-002: a chat stopped the step's sitting; the step runs
    // again later, with its tries and the try's sittings as they were.
    let j = j().await;
    let id = started(&j, finds()).await;
    too_slow(&j);
    let a1 = AgentId(A1.into());
    tokio::join!(j.sched.tick(), async {
        while j.rt.seen().is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        j.w.kernel.make_way(&a1);
    });
    assert_eq!(step_col(&j.w, &id, 1, "state").await, "open");
    assert_eq!(step_col(&j.w, &id, 1, "tries").await, "0");
    assert_eq!(step_col(&j.w, &id, 1, "sittings").await, "0");
    assert_eq!(col(&j.w, &id, "sittings").await, "1");
    assert!(posts(&j).is_empty(), "{:?}", posts(&j));
    // The next pass sits the same step again.
    item(&j.w, "ridge trail").await;
    sit(&j, vec![list()], "The ridge trail.").await;
    assert_eq!(step_col(&j.w, &id, 1, "state").await, "proven");
}

#[tokio::test]
async fn final_review_with_no_result_is_tried_once_more_then_the_notes_are_posted() {
    // FR-027
    let j = j().await;
    let id = started(&j, finds()).await;
    for text in ["ridge", "rain", "lot b"] {
        item(&j.w, text).await;
        sit(&j, vec![list()], "Found it.").await;
    }
    assert_eq!(col(&j.w, &id, "step").await, "4");
    sit(&j, vec![], "").await;
    assert_eq!(col(&j.w, &id, "state").await, "running");
    assert!(posts(&j).is_empty());
    sit(&j, vec![], "").await;
    assert_eq!(col(&j.w, &id, "state").await, "done");
    assert_eq!(col(&j.w, &id, "ended_why").await, "no_result");
    let posts = posts(&j);
    assert_eq!(posts.len(), 1, "{posts:?}");
    assert!(posts[0].contains("no result was written"), "{posts:?}");
    assert!(posts[0].contains("- Trails: Found it."), "{posts:?}");
}

#[tokio::test]
async fn a_job_stops_when_its_sittings_are_used_up() {
    // FR-029
    let j = j_with(|s| {
        s.calls = 1;
        s.hand_over = 1;
        s.features
            .insert("job".into(), json!({"sittings": 5, "sittings_a_try": 6}));
    })
    .await;
    let id = started(&j, finds()).await;
    for n in 0..5 {
        item(&j.w, &format!("thing {n}")).await;
        sit(&j, vec![list()], "More.").await;
    }
    assert_eq!(col(&j.w, &id, "sittings").await, "5");
    assert_eq!(col(&j.w, &id, "state").await, "running");
    j.sched.tick().await;
    assert_eq!(col(&j.w, &id, "state").await, "stopped");
    assert_eq!(col(&j.w, &id, "ended_why").await, "sittings");
    assert_eq!(j.rt.seen().len(), 5);
    j.sched.tick().await;
    assert!(
        posts(&j).iter().any(|p| p.contains("used every sitting")),
        "{:?}",
        posts(&j)
    );
    // Its rows are kept.
    assert_eq!(count(&j.w, "SELECT count(*) FROM job_steps").await, 4);
}

#[tokio::test]
async fn the_person_and_the_operator_stop_a_job_and_it_runs_nothing_more() {
    // FR-029, FR-068
    let j = j().await;
    let id = started(&j, finds()).await;
    let card = track(&j.w, &id).await;
    let html = j.w.draw(&card).await.unwrap();
    assert!(
        html.contains("class=running") && html.contains(">Stop<"),
        "{html}"
    );
    j.w.press(&card, "stop", json!({"id": id})).await.unwrap();
    assert_eq!(col(&j.w, &id, "state").await, "stopped");
    assert_eq!(col(&j.w, &id, "ended_why").await, "person");
    assert_eq!(j.sched.tick().await.started, 0);
    // Stopped twice is refused.
    let op = j.w.operator("ana").await;
    assert!(
        j.w.kernel
            .act(&op, "job", "stop", json!({"id": id}))
            .await
            .is_err()
    );
    // The operator stops another, reads its page and lists them.
    let id2 = {
        j.w.db
            .admin(
                "UPDATE runs SET state = 'running', end_state = NULL, ended_at = NULL WHERE id = 2",
            )
            .await;
        started_in(&j, 2, finds_for("Plan Sunday's hike.")).await
    };
    let page =
        j.w.kernel
            .act(&op, "job", "page", json!({"id": id2}))
            .await
            .unwrap();
    assert!(
        page.result.to_string().contains("Trails"),
        "{}",
        page.result
    );
    let all =
        j.w.kernel
            .act(&op, "job", "list", json!({"all": true}))
            .await
            .unwrap();
    assert_eq!(all.result.as_array().unwrap().len(), 2);
    // Where each step stands, for the eval's score (FR-062): its kind,
    // state and proof's kind, and nothing it found.
    for job in all.result.as_array().unwrap() {
        let plan = job["plan"].as_array().unwrap();
        assert_eq!(plan.len() as u64, job["steps"].as_u64().unwrap(), "{job}");
        assert_eq!(plan.last().unwrap()["kind"], "final", "{job}");
        assert!(
            plan.iter()
                .all(|s| s["state"].is_string() && s["n"].is_number() && s.get("note").is_none()),
            "{job}"
        );
    }
    j.w.kernel
        .act(&op, "job", "stop", json!({"id": id2}))
        .await
        .unwrap();
    assert_eq!(col(&j.w, &id2, "ended_why").await, "operator");
}

// -- T023: what a job's run may do ----------------------------------------------

#[tokio::test]
async fn a_job_is_its_owners_alone_from_every_surface() {
    let j = j().await;
    let id = started(&j, finds()).await;
    let ben = j.w.person("ben");
    for action in ["stop", "retry", "skip"] {
        assert!(
            j.w.kernel
                .act(&ben, "job", action, json!({"id": id}))
                .await
                .is_err(),
            "{action}"
        );
    }
    let op = j.w.operator("ben").await;
    assert!(
        j.w.kernel
            .act(&op, "job", "page", json!({"id": id}))
            .await
            .is_err()
    );
    let all =
        j.w.kernel
            .act(&op, "job", "list", json!({"all": true}))
            .await
            .unwrap();
    assert_eq!(all.result, json!([]));
    assert_eq!(col(&j.w, &id, "state").await, "running");
    // Ben's scheduler pass starts nothing of ana's for his agent.
    let _ = B1;
}

#[tokio::test]
async fn in_a_jobs_run_a_change_is_made_only_by_the_step_that_names_its_tool() {
    // FR-038, FR-059, FR-066, FR-068
    let j = j().await;
    item(&j.w, "ridge trail").await;
    let id = started(
        &j,
        plan(vec![
            step("find", "Trails"),
            do_step("Add it", "probe_add"),
            do_step("Mark it", "probe_touch"),
            step("find", "Weather"),
        ]),
    )
    .await;
    // A find step: a change is neither asked nor made; a note of sesh's
    // own is; and a plan is not started from inside a job.
    let got = sit(
        &j,
        vec![
            ("probe_add", json!({"text": "sneaked"})),
            ("probe_remove", json!({"text": "ridge trail"})),
            ("probe_note", json!({"ref": "n1", "body": "kept for later"})),
            ("job_start", finds()),
            list(),
        ],
        "Found.",
    )
    .await;
    assert!(
        got[0].0 && got[0].1.contains(&source::NOT_THIS_STEP.text()),
        "{got:?}"
    );
    assert!(
        got[1].0 && got[1].1.contains(&source::NOT_THIS_STEP.text()),
        "{got:?}"
    );
    assert!(!got[2].0, "{got:?}");
    assert!(
        got[3].0 && got[3].1.contains(&source::ALREADY.text()),
        "{got:?}"
    );
    assert_eq!(
        count(
            &j.w,
            "SELECT count(*) FROM probe_items WHERE text = 'sneaked'"
        )
        .await,
        0
    );
    assert_eq!(
        count(&j.w, "SELECT count(*) FROM asks WHERE state = 'pending'").await,
        0
    );
    assert_eq!(step_col(&j.w, &id, 1, "state").await, "proven");
    // The do step: another tool's change is not made; its own is, once.
    let got = sit(
        &j,
        vec![
            ("probe_touch", json!({"text": "ridge trail"})),
            ("probe_add", json!({"text": "coat"})),
        ],
        "Added.",
    )
    .await;
    assert!(
        got[0].0 && got[0].1.contains(&source::NOT_THIS_STEP.text()),
        "{got:?}"
    );
    assert!(!got[1].0, "{got:?}");
    assert_eq!(step_col(&j.w, &id, 2, "state").await, "proven");
    // A later step can't make it again, whatever it is told.
    let got = sit(&j, vec![("probe_add", json!({"text": "coat"}))], "Again.").await;
    assert!(got[0].0, "{got:?}");
    assert_eq!(
        count(&j.w, "SELECT count(*) FROM probe_items WHERE text = 'coat'").await,
        1
    );
}

#[tokio::test]
async fn a_jobs_run_names_its_steps_tools() {
    // specs/104 FR-005, US3 scenarios 1 to 3: a small model sees only
    // what the step may use.
    let j = j().await;
    item(&j.w, "ridge trail").await;
    started(
        &j,
        plan(vec![
            step("find", "Trails"),
            step("find", "Weather"),
            do_step("Add it", "probe_add"),
        ]),
    )
    .await;
    let named = |j: &J| j.rt.seen().last().and_then(|r| r.tools.clone());
    sit(&j, vec![list()], "Found.").await;
    item(&j.w, "sunny").await;
    sit(&j, vec![list()], "Found.").await;
    let find = named(&j).expect("a job's run names its tools");
    assert!(find.iter().any(|t| t == "probe_list"), "{find:?}");
    assert!(find.iter().any(|t| t == "probe_note"), "{find:?}");
    assert!(!find.iter().any(|t| t == "probe_add"), "{find:?}");
    assert!(!find.iter().any(|t| t.starts_with("job_")), "{find:?}");
    assert!(!find.iter().any(|t| t == "execute"), "no scripts: {find:?}");
    sit(&j, vec![("probe_add", json!({"text": "kept"}))], "Added.").await;
    let doing = named(&j).expect("a do step names its tools");
    assert!(doing.iter().any(|t| t == "probe_add"), "{doing:?}");
    assert!(!doing.iter().any(|t| t == "probe_touch"), "{doing:?}");
    assert!(doing.iter().any(|t| t == "probe_list"), "{doing:?}");
    sit(&j, vec![], "All done.").await;
    assert_eq!(named(&j), Some(vec![]), "Final Review offers no tool");
}

#[tokio::test]
async fn a_change_the_chat_made_before_the_plan_is_not_made_again_by_the_job() {
    // FR-038
    let j = j().await;
    item(&j.w, "ridge trail").await;
    let (err, out) = in_chat(&j, 1, "probe_add", json!({"text": "coat"})).await;
    assert!(!err, "{out}");
    let id = started(
        &j,
        plan(vec![
            step("find", "Trails"),
            step("find", "Weather"),
            do_step("Add it", "probe_add"),
        ]),
    )
    .await;
    sit(&j, vec![list()], "Found.").await;
    item(&j.w, "rain").await;
    sit(&j, vec![list()], "Found.").await;
    assert_eq!(col(&j.w, &id, "step").await, "3");
    let got = sit(&j, vec![("probe_add", json!({"text": "coat"}))], "Added.").await;
    assert!(
        got[0].1.contains(crate::core::kernel::ALREADY_MADE),
        "{got:?}"
    );
    assert_eq!(
        count(&j.w, "SELECT count(*) FROM probe_items WHERE text = 'coat'").await,
        1
    );
    // The change the chat made for this job is the step's proof.
    assert_eq!(step_col(&j.w, &id, 3, "state").await, "proven");
}

#[tokio::test]
async fn a_change_in_a_jobs_run_asks_as_in_a_chat_and_waiting_is_not_a_try() {
    // FR-022, FR-036, FR-037
    let j = j().await;
    item(&j.w, "ridge trail").await;
    let id = started(
        &j,
        plan(vec![
            step("find", "Trails"),
            do_step("Clear it", "probe_remove"),
            step("find", "Weather"),
        ]),
    )
    .await;
    sit(&j, vec![list()], "Found.").await;
    let got = sit(
        &j,
        vec![("probe_remove", json!({"text": "ridge trail"}))],
        "I asked.",
    )
    .await;
    assert!(got[0].1.contains("\"asked\":true"), "{got:?}");
    // The sitting ended waiting: not a try, and nothing runs meanwhile.
    assert_eq!(step_col(&j.w, &id, 2, "tries").await, "0");
    assert_eq!(step_col(&j.w, &id, 2, "state").await, "open");
    assert_eq!(j.sched.tick().await.started, 0);
    let html = j.w.draw(&track(&j.w, &id).await).await.unwrap();
    assert!(html.contains("Waiting for your yes"), "{html}");
    // The ask names the job.
    let ask: String =
        j.w.db
            .admin_rows("SELECT id FROM asks WHERE state = 'pending'")
            .await[0]
            .get("id");
    let html = j.w.draw(&ask_card(&j.w, &ask).await).await.unwrap();
    assert!(html.contains("Plan Saturday"), "{html}");
    // Their yes makes the change; the step is proven by it and the job
    // goes on at the next.
    j.w.press(&ask_card(&j.w, &ask).await, "yes", json!({}))
        .await
        .unwrap();
    assert_eq!(count(&j.w, "SELECT count(*) FROM probe_items").await, 0);
    item(&j.w, "rain").await;
    sit(&j, vec![list()], "Rain.").await;
    assert_eq!(step_col(&j.w, &id, 2, "state").await, "proven");
    assert_eq!(step_col(&j.w, &id, 3, "state").await, "proven");
}

#[tokio::test]
async fn a_yes_given_the_moment_a_step_asks_still_proves_the_step() {
    // FR-022, FR-038: the run's record holds the ask before anyone can
    // answer it, so a yes that comes while the person is still being
    // told is the step's proof, and the change is not made twice.
    let j = j().await;
    item(&j.w, "ridge trail").await;
    let id = started(
        &j,
        plan(vec![
            step("find", "Trails"),
            do_step("Clear it", "probe_remove"),
            step("find", "Weather"),
        ]),
    )
    .await;
    sit(&j, vec![list()], "Found.").await;
    let before = j.w.channel.all().len();
    j.w.channel
        .slow
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let yes = async {
        let ask = loop {
            let all = j.w.channel.all();
            if all.len() > before {
                break all[before].clone();
            }
            tokio::task::yield_now().await;
        };
        j.w.press(&ask_card(&j.w, &ask).await, "yes", json!({}))
            .await
            .unwrap();
        j.w.channel
            .slow
            .store(false, std::sync::atomic::Ordering::SeqCst);
        j.w.channel.go.notify_one();
    };
    let (got, ()) = tokio::join!(
        sit(
            &j,
            vec![("probe_remove", json!({"text": "ridge trail"}))],
            "Cleared.",
        ),
        yes
    );
    assert!(!got[0].1.contains("\"asked\":true"), "{got:?}");
    assert_eq!(count(&j.w, "SELECT count(*) FROM probe_items").await, 0);
    assert_eq!(step_col(&j.w, &id, 2, "state").await, "proven");
    assert_eq!(
        count(
            &j.w,
            "SELECT count(*) FROM run_entries WHERE action = 'remove' AND outcome = 'done'"
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &j.w,
            "SELECT count(*) FROM run_entries WHERE outcome = 'asked'"
        )
        .await,
        0
    );
}

// -- T031, T032: the second check ------------------------------------------------

/// A plan of two things to find and a note: small work.
fn small_for(request: &str) -> Value {
    json!({"request": request, "steps": [step("find", "Look"), step("write", "Write")]})
}

async fn rests(w: &World) -> Vec<(String, String, i64, i32)> {
    w.db.admin_rows("SELECT id, state, run, results FROM job_rests ORDER BY made_at, id")
        .await
        .iter()
        .map(|r| (r.get("id"), r.get("state"), r.get("run"), r.get("results")))
        .collect()
}

async fn rest_card(w: &World, id: &str) -> TestCard {
    w.card("ana", "job", "continue", Some(id), Some(A1)).await
}

#[tokio::test]
async fn a_small_plan_handed_over_once_the_sitting_is_spent_is_a_job_whatever_its_shape() {
    // FR-034
    let j = j_with(|s| {
        s.hand_over = 2;
        s.calls = 4;
    })
    .await;
    item(&j.w, "one").await;
    // Before the hand-over point, small work is done now.
    let (err, out) = in_chat(&j, 1, "job_start", small_for("Look once.")).await;
    assert!(
        err && out.contains(super::plan::SMALL.text().as_str()),
        "{out}"
    );
    // After the line of FR-033, the same shape is taken.
    in_chat(&j, 1, "probe_list", json!({})).await;
    let (_, out) = in_chat(&j, 1, "probe_add", json!({"text": "a"})).await;
    assert!(
        out.contains(&observe::hand_over(Some("job_start"))),
        "{out}"
    );
    let (err, out) = in_chat(&j, 1, "job_start", small_for("Look twice.")).await;
    assert!(!err && out.contains("\"asked\":true"), "{out}");
    // And after calls close.
    in_chat(&j, 2, "probe_list", json!({})).await;
    for t in ["b", "c", "d"] {
        in_chat(&j, 2, "probe_add", json!({"text": t})).await;
    }
    let (err, _) = in_chat(&j, 2, "probe_list", json!({})).await;
    assert!(err, "the sitting's calls are closed");
    let (err, out) = in_chat(&j, 2, "job_start", small_for("Look again.")).await;
    assert!(!err && out.contains("\"asked\":true"), "{out}");
    // Started, what the run read before it is the first step's record.
    let ask: String = j.w.db.admin_rows("SELECT id FROM asks WHERE run = 2").await[0].get("id");
    j.w.press(&ask_card(&j.w, &ask).await, "yes", json!({}))
        .await
        .unwrap();
    let id = took(&j.w, 2).await;
    assert_eq!(step_col(&j.w, &id, 1, "kind").await, "find");
    assert_eq!(col(&j.w, &id, "state").await, "running");
}

#[tokio::test]
async fn a_run_that_used_up_its_calls_gets_the_continue_card() {
    // FR-035
    let j = j_with(|s| s.calls = 3).await;
    let ana = crate::core::cx::Owner("ana".into());
    item(&j.w, "one").await;
    // A run that ends within its calls gets no card.
    in_chat(&j, 2, "probe_list", json!({})).await;
    j.w.kernel.after_turn(&ana, RunId(2)).await;
    assert!(rests(&j.w).await.is_empty());
    // One that used them up and handed a plan over gets none either.
    in_chat(&j, 3, "probe_list", json!({})).await;
    for t in ["x", "y"] {
        in_chat(&j, 3, "probe_add", json!({"text": t})).await;
    }
    let (_, out) = in_chat(&j, 3, "job_start", finds_for("Plan the other hike.")).await;
    assert!(out.contains("\"asked\":true"), "{out}");
    j.w.kernel.after_turn(&ana, RunId(3)).await;
    assert!(rests(&j.w).await.is_empty());
    // One that used them up with nothing handed over gets the card.
    in_chat(&j, 1, "probe_list", json!({})).await;
    for t in ["a", "b"] {
        in_chat(&j, 1, "probe_add", json!({"text": t})).await;
    }
    let (err, out) = in_chat(&j, 1, "probe_list", json!({})).await;
    assert!(err && out.contains("calls"), "{out}");
    j.w.kernel.after_turn(&ana, RunId(1)).await;
    let all = rests(&j.w).await;
    assert_eq!(all.len(), 1, "{all:?}");
    let (id, state, run, results) = all[0].clone();
    assert_eq!((state.as_str(), run), ("offered", 1));
    let held = count(
        &j.w,
        "SELECT count(*) FROM run_calls WHERE run = 1 AND held IS NOT NULL",
    )
    .await;
    assert!(
        held >= 1 && i64::from(results) == held,
        "{results} of {held}"
    );
    use crate::core::effects::DeliveryKind;
    let shown: Vec<(String, String)> =
        j.w.kernel
            .deliveries(&ana, RunId(1))
            .await
            .into_iter()
            .filter(|d| d.kind == DeliveryKind::Show)
            .map(|d| (d.feature, d.key))
            .collect();
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert_eq!(shown[0].0, "job");
    assert!(shown[0].1.contains(&id), "{shown:?}");
    // The card says so in the gateway's words, and how much was found.
    let card = rest_card(&j.w, &id).await;
    let html = j.w.draw(&card).await.unwrap();
    assert!(
        html.contains("used every call one sitting has") && html.contains("Its record holds"),
        "{html}"
    );
    assert!(html.contains("Continue"), "{html}");
    // The turn's end told twice offers it once.
    j.w.kernel.after_turn(&ana, RunId(1)).await;
    assert_eq!(rests(&j.w).await.len(), 1);
    // Ben can't continue ana's.
    let bens =
        j.w.card("ben", "job", "continue", Some(&id), Some(B1))
            .await;
    assert!(
        j.w.press(&bens, "continue", json!({"id": id}))
            .await
            .is_err()
    );
    assert_eq!(rests(&j.w).await[0].1, "offered");
}

#[tokio::test]
async fn continue_starts_one_run_with_the_record_and_its_reply_is_the_result() {
    // FR-035
    let j = j_with(|s| s.calls = 3).await;
    let ana = crate::core::cx::Owner("ana".into());
    item(&j.w, "ridge trail").await;
    in_chat(&j, 1, "probe_list", json!({})).await;
    for t in ["a", "b"] {
        in_chat(&j, 1, "probe_add", json!({"text": t})).await;
    }
    j.w.kernel.after_turn(&ana, RunId(1)).await;
    let id = rests(&j.w).await[0].0.clone();
    end_chats(&j.w).await;
    // Nothing runs until the person presses Continue.
    j.sched.tick().await;
    assert!(j.rt.seen().is_empty());
    let card = rest_card(&j.w, &id).await;
    j.w.press(&card, "continue", json!({"id": id}))
        .await
        .unwrap();
    assert!(
        j.w.press(&card, "continue", json!({"id": id}))
            .await
            .is_err()
    );
    let html = j.w.draw(&card).await.unwrap();
    assert!(html.contains("Continuing in the background"), "{html}");
    sit(&j, vec![list()], "The ridge trail is the one.").await;
    let seen = j.rt.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].words.text(), source::REST_WORDS.text());
    assert!(
        seen[0]
            .words
            .text()
            .ends_with(&observe::hand_over(Some("job_start"))),
        "FR-033's line"
    );
    let page = &seen[0].request;
    assert!(page.starts_with("# Unfinished work\n"), "{page}");
    assert!(
        page.contains("Results the record already holds\n- probe_list {} -> ")
            && page.contains("ridge trail"),
        "{page}"
    );
    // Its reply is posted in the chat as the result, once.
    let said = posts(&j);
    assert!(
        said.iter()
            .any(|p| p.contains("The ridge trail is the one.")),
        "{said:?}"
    );
    assert_eq!(rests(&j.w).await[0].1, "done");
    j.sched.tick().await;
    assert_eq!(j.rt.seen().len(), 1);
    assert_eq!(count(&j.w, "SELECT count(*) FROM jobs").await, 0);
}

#[tokio::test]
async fn a_plan_handed_over_after_continue_asks_and_is_a_job_with_what_was_found() {
    // FR-035, FR-034, FR-014
    let j = j_with(|s| s.calls = 3).await;
    let ana = crate::core::cx::Owner("ana".into());
    item(&j.w, "ridge trail").await;
    in_chat(&j, 1, "probe_list", json!({})).await;
    for t in ["a", "b"] {
        in_chat(&j, 1, "probe_add", json!({"text": t})).await;
    }
    j.w.kernel.after_turn(&ana, RunId(1)).await;
    let id = rests(&j.w).await[0].0.clone();
    end_chats(&j.w).await;
    j.w.press(&rest_card(&j.w, &id).await, "continue", json!({"id": id}))
        .await
        .unwrap();
    // The run hands over a small plan: it is a job whatever its shape,
    // and is put to the person like any plan.
    let back = sit(
        &j,
        vec![("job_start", small_for("Pick a trail."))],
        "I have a plan for the rest.",
    )
    .await;
    assert!(
        !back[0].0 && back[0].1.contains("\"asked\":true"),
        "{back:?}"
    );
    assert_eq!(count(&j.w, "SELECT count(*) FROM jobs").await, 0);
    let ask: String = j.w.db.admin_rows("SELECT id FROM asks").await[0].get("id");
    let html = j.w.draw(&ask_card(&j.w, &ask).await).await.unwrap();
    assert!(html.contains("Start this job?"), "{html}");
    j.w.press(&ask_card(&j.w, &ask).await, "yes", json!({}))
        .await
        .unwrap();
    // The job is the rest's: what the sitting that ran out read is its
    // first step's record.
    assert_eq!(col(&j.w, &id, "state").await, "running");
    assert_eq!(col(&j.w, &id, "taken_run").await, "1");
    assert_eq!(col(&j.w, &id, "chat").await, "chat-a1-1");
    // Its first step sits, and is proven by what was read before.
    sit(&j, vec![], "Nothing more to look up.").await;
    let page = &j.rt.seen()[1].request;
    assert!(
        page.starts_with("# Job\n") && page.contains("ridge trail"),
        "{page}"
    );
    assert_eq!(step_col(&j.w, &id, 1, "state").await, "proven");
    assert!(
        step_col(&j.w, &id, 1, "proof").await.contains("\"before\""),
        "{}",
        step_col(&j.w, &id, 1, "proof").await
    );
}

// -- Ask, wait and stuck (FR-021 to FR-026, FR-029) ------------------------------

use crate::core::testing::world::START;

const DAY: i64 = 86_400;

fn ask_step() -> Value {
    json!({"kind": "ask", "title": "Which trail", "about": "The person picks",
           "question": "Which trail: the ridge or the lake?"})
}

/// A wait step that repeats `probe_list` until it brings something.
fn look_step() -> Value {
    json!({"kind": "wait", "title": "Wait for the list", "about": "Until something is on it",
           "tool": "probe_list", "args": "{}"})
}

/// The labels the gate kept for job `id`'s calls, oldest first.
async fn labels(w: &World, id: &str) -> Vec<String> {
    w.db.admin_rows(&format!(
        "SELECT c.label FROM run_calls c JOIN runs r ON r.id = c.run \
         WHERE r.source = '{id}' ORDER BY c.id"
    ))
    .await
    .iter()
    .map(|r| r.get::<_, String>("label"))
    .collect()
}

#[tokio::test]
async fn an_ask_step_waits_for_the_persons_answer_and_no_model_runs() {
    // FR-016 (ask), FR-021, FR-024
    let j = j().await;
    item(&j.w, "ridge trail").await;
    let id = started(
        &j,
        plan(vec![
            step("find", "Trails"),
            ask_step(),
            step("find", "Weather"),
            step("find", "Parking"),
            step("write", "Write up"),
        ]),
    )
    .await;
    sit(&j, vec![list()], "The ridge and the lake are open.").await;
    assert_eq!(col(&j.w, &id, "step").await, "2");
    // The question is the job's, asked once; no model runs while it waits.
    j.sched.tick().await;
    j.sched.tick().await;
    assert_eq!(j.rt.seen().len(), 1);
    let said = posts(&j);
    assert_eq!(
        said.iter()
            .filter(|p| p.contains("This job has a question for you."))
            .count(),
        1,
        "{said:?}"
    );
    assert_eq!(col(&j.w, &id, "sittings").await, "1");
    let card = track(&j.w, &id).await;
    let html = j.w.draw(&card).await.unwrap();
    assert!(
        html.contains("Waiting for your answer")
            && html.contains("Which trail: the ridge or the lake?")
            && html.contains(">Answer<"),
        "{html}"
    );
    // Only the person answers, and with something.
    let op = j.w.operator("ana").await;
    assert!(
        j.w.kernel
            .act(&op, "job", "answer", json!({"id": id, "text": "The lake"}))
            .await
            .is_err()
    );
    assert!(
        j.w.press(&card, "answer", json!({"id": id, "text": "  "}))
            .await
            .is_err()
    );
    assert_eq!(step_col(&j.w, &id, 2, "state").await, "open");
    j.w.press(
        &card,
        "answer",
        json!({"id": id, "text": "The ridge <b>please</b>"}),
    )
    .await
    .unwrap();
    assert_eq!(step_col(&j.w, &id, 2, "state").await, "proven");
    assert!(
        step_col(&j.w, &id, 2, "proof").await.contains("ask"),
        "{}",
        step_col(&j.w, &id, 2, "proof").await
    );
    let html = j.w.draw(&track(&j.w, &id).await).await.unwrap();
    assert!(html.contains("You answered"), "{html}");
    assert!(!html.contains("<b>please</b>"), "{html}");
    // A second answer has no question to go to.
    assert!(
        j.w.press(&card, "answer", json!({"id": id, "text": "The lake"}))
            .await
            .is_err()
    );
    // The answer is on the next step's page, as the person's words.
    item(&j.w, "rain").await;
    sit(&j, vec![list()], "Rain on the ridge.").await;
    let page = &j.rt.seen()[1].request;
    assert!(
        page.contains("The person answered: The ridge <b>please</b>"),
        "{page}"
    );
    assert_eq!(step_col(&j.w, &id, 3, "state").await, "proven");
}

#[tokio::test]
async fn a_question_nobody_answers_for_a_week_leaves_the_job_stuck() {
    // FR-024, FR-022, FR-029
    let j = j().await;
    item(&j.w, "ridge trail").await;
    let id = started(
        &j,
        plan(vec![
            step("find", "Trails"),
            ask_step(),
            step("find", "Weather"),
            step("find", "Parking"),
            step("write", "Write up"),
        ]),
    )
    .await;
    sit(&j, vec![list()], "The ridge and the lake are open.").await;
    j.sched.tick().await;
    j.w.clock.set(START + 7 * DAY - 60);
    j.sched.tick().await;
    assert_eq!(col(&j.w, &id, "state").await, "running");
    j.w.clock.set(START + 7 * DAY + 60);
    j.sched.tick().await;
    assert_eq!(col(&j.w, &id, "state").await, "stuck");
    assert_eq!(step_col(&j.w, &id, 2, "why").await, "no_answer");
    let said = posts(&j);
    assert_eq!(
        said.iter()
            .filter(|p| p.contains("This job is stuck at a step."))
            .count(),
        1,
        "{said:?}"
    );
    assert_eq!(j.rt.seen().len(), 1);
    // Retry asks again: the question waits another week.
    let card = track(&j.w, &id).await;
    j.w.press(&card, "retry", json!({"id": id})).await.unwrap();
    j.sched.tick().await;
    let html = j.w.draw(&track(&j.w, &id).await).await.unwrap();
    assert!(html.contains("Waiting for your answer"), "{html}");
    // A stuck job nobody touches for thirty days is removed (FR-029).
    j.w.clock.set(START + 15 * DAY);
    j.sched.tick().await;
    assert_eq!(col(&j.w, &id, "state").await, "stuck");
    j.w.clock.set(START + 44 * DAY);
    j.sched.tick().await;
    assert_eq!(count(&j.w, "SELECT count(*) FROM jobs").await, 1);
    j.w.clock.set(START + 46 * DAY);
    j.sched.tick().await;
    assert_eq!(count(&j.w, "SELECT count(*) FROM jobs").await, 0);
    assert_eq!(count(&j.w, "SELECT count(*) FROM job_steps").await, 0);
}

#[tokio::test]
async fn a_timed_wait_makes_no_run_and_ends_at_its_time() {
    // FR-016 (wait), FR-025
    let j = j().await;
    item(&j.w, "ridge trail").await;
    let id = started(
        &j,
        plan(vec![
            step("find", "Trails"),
            json!({"kind": "wait", "title": "Wait for the forecast",
                   "about": "Friday's is the one that counts", "hours": 2}),
            step("find", "Weather"),
            step("write", "Write up"),
        ]),
    )
    .await;
    sit(&j, vec![list()], "The ridge trail is open.").await;
    j.sched.tick().await;
    assert_eq!(col(&j.w, &id, "step").await, "2");
    let html = j.w.draw(&track(&j.w, &id).await).await.unwrap();
    assert!(html.contains("Waiting until"), "{html}");
    j.w.clock.set(START + 2 * 3600 - 60);
    j.sched.tick().await;
    assert_eq!(step_col(&j.w, &id, 2, "state").await, "open");
    assert_eq!(j.rt.seen().len(), 1);
    // At its time the step is proven by the wait itself, and the next
    // step sits in the same pass.
    j.w.clock.set(START + 2 * 3600 + 60);
    item(&j.w, "rain").await;
    sit(&j, vec![list()], "Rain on Saturday.").await;
    assert_eq!(step_col(&j.w, &id, 2, "state").await, "proven");
    assert!(
        step_col(&j.w, &id, 2, "proof").await.contains("waited"),
        "{}",
        step_col(&j.w, &id, 2, "proof").await
    );
    assert_eq!(step_col(&j.w, &id, 2, "sittings").await, "0");
    assert_eq!(step_col(&j.w, &id, 3, "state").await, "proven");
    assert_eq!(col(&j.w, &id, "sittings").await, "2");
    // Nothing was posted for the wait.
    assert!(posts(&j).is_empty(), "{:?}", posts(&j));
}

#[test]
fn no_install_sets_a_look_faster_than_once_a_minute() {
    // FR-025, FR-063: the eval shortens a wait by its own stack's clock;
    // an install's settings cannot go below the floor.
    use crate::core::declare::check_settings;
    let set = |v: Value| {
        std::collections::BTreeMap::from([("job".to_string(), json!({"look_minutes": v}))])
    };
    assert!(check_settings(REG, &set(json!(1))).is_ok());
    for bad in [json!(0), json!(0.5), json!(-1), json!("1")] {
        assert_eq!(
            check_settings(REG, &set(bad.clone())).unwrap_err(),
            "job.look_minutes must be a number from 1 to 1440",
            "{bad}"
        );
    }
}

#[tokio::test]
async fn a_wait_that_looks_reads_on_a_timer_with_no_model_until_something_arrives() {
    // FR-025, FR-026
    let j = j().await;
    let id = started(
        &j,
        plan(vec![
            look_step(),
            step("find", "Weather"),
            step("find", "Parking"),
            step("write", "Write up"),
        ]),
    )
    .await;
    // The first look is made at once, by the gateway: no model runs.
    j.sched.tick().await;
    assert_eq!(j.rt.seen().len(), 0);
    assert_eq!(labels(&j.w, &id).await, vec!["empty"]);
    // An empty look is no failed try and no sitting.
    assert_eq!(step_col(&j.w, &id, 1, "state").await, "open");
    assert_eq!(step_col(&j.w, &id, 1, "tries").await, "0");
    assert_eq!(col(&j.w, &id, "sittings").await, "0");
    assert_eq!(
        step_col(&j.w, &id, 1, "wake_at").await,
        (START + 30 * 60).to_string()
    );
    let html = j.w.draw(&track(&j.w, &id).await).await.unwrap();
    assert!(html.contains("Waiting for something to arrive"), "{html}");
    // Before its time nothing looks.
    j.w.clock.set(START + 29 * 60);
    j.sched.tick().await;
    assert_eq!(labels(&j.w, &id).await.len(), 1);
    // It looks again, and again finds nothing.
    j.w.clock.set(START + 31 * 60);
    j.sched.tick().await;
    assert_eq!(labels(&j.w, &id).await.len(), 2);
    assert_eq!(step_col(&j.w, &id, 1, "state").await, "open");
    assert_eq!(step_col(&j.w, &id, 1, "tries").await, "0");
    // A day later something is there: the look proves the step, and its
    // note is the start of what the look brought.
    item(&j.w, "ridge trail").await;
    j.w.clock.set(START + DAY);
    j.sched.tick().await;
    assert_eq!(step_col(&j.w, &id, 1, "state").await, "proven");
    assert!(
        step_col(&j.w, &id, 1, "proof").await.contains("arrived"),
        "{}",
        step_col(&j.w, &id, 1, "proof").await
    );
    assert!(
        step_col(&j.w, &id, 1, "note").await.contains("ridge trail"),
        "{}",
        step_col(&j.w, &id, 1, "note").await
    );
    assert_eq!(j.rt.seen().len(), 0);
    assert_eq!(col(&j.w, &id, "sittings").await, "0");
    assert!(posts(&j).is_empty(), "{:?}", posts(&j));
    let html = j.w.draw(&track(&j.w, &id).await).await.unwrap();
    assert!(html.contains("something arrived"), "{html}");
    // The next step's page holds what the look brought, as data.
    item(&j.w, "rain").await;
    sit(&j, vec![list()], "Rain on Saturday.").await;
    let page = &j.rt.seen()[0].request;
    assert!(page.contains("What the last look brought: "), "{page}");
    assert!(page.contains("ridge trail"), "{page}");
    assert_eq!(step_col(&j.w, &id, 2, "state").await, "proven");
}

#[tokio::test]
async fn a_wait_nothing_arrives_for_in_a_week_leaves_the_job_stuck() {
    // FR-026, FR-022
    let j = j().await;
    let id = started(
        &j,
        plan(vec![
            look_step(),
            step("find", "Weather"),
            step("find", "Parking"),
            step("write", "Write up"),
        ]),
    )
    .await;
    j.sched.tick().await;
    j.w.clock.set(START + 7 * DAY + 60);
    j.sched.tick().await;
    assert_eq!(col(&j.w, &id, "state").await, "stuck");
    assert_eq!(step_col(&j.w, &id, 1, "why").await, "no_arrival");
    assert_eq!(labels(&j.w, &id).await.len(), 1);
    assert_eq!(j.rt.seen().len(), 0);
    let html = j.w.draw(&track(&j.w, &id).await).await.unwrap();
    assert!(html.contains("nothing arrived in time"), "{html}");
    // Skipped by the person, the job goes on at the next step.
    let card = track(&j.w, &id).await;
    j.w.press(&card, "skip", json!({"id": id})).await.unwrap();
    item(&j.w, "rain").await;
    sit(&j, vec![list()], "Rain on Saturday.").await;
    assert_eq!(step_col(&j.w, &id, 2, "state").await, "proven");
}

// -- Recipes (FR-044 to FR-048) ------------------------------------------------

/// A chat run of a1's that an earlier `end_chats` ended is in progress
/// again.
async fn revive(w: &World, n: i64) {
    w.db.admin(&format!(
        "UPDATE runs SET state = 'running', end_state = NULL, ended_at = NULL WHERE id = {n}"
    ))
    .await;
}

/// Runs the three finds of job `id` and its Final Review, each find
/// bringing something new (`tag` keeps the items apart).
async fn finish(j: &J, id: &str, tag: &str) {
    for n in 1..=3 {
        item(&j.w, &format!("{tag} {n}")).await;
        sit(j, vec![list()], "Found it.").await;
    }
    sit(j, vec![], "All found.").await;
    assert_eq!(col(&j.w, id, "state").await, "done");
    assert_eq!(col(&j.w, id, "ended_why").await, "");
}

/// Ana saves job `id`'s plan as the skill `name`, on its card.
async fn save(j: &J, id: &str, name: &str) -> Result<(), crate::core::kernel::Refused> {
    let card = track(&j.w, id).await;
    j.w.press(&card, "save", json!({"id": id, "name": name}))
        .await
        .map(|_| ())
}

/// Ana's skills, as the operator lists them.
async fn skills_of(w: &World, owner: &str) -> Value {
    let op = w.operator(owner).await;
    w.kernel
        .act(&op, "job", "skills", json!({}))
        .await
        .unwrap()
        .result
}

/// One count of ana's skill whose file is `slug`.
async fn counted(w: &World, slug: &str) -> (i64, i64, i64) {
    let all = skills_of(w, "ana").await;
    let s = all
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == slug)
        .unwrap_or_else(|| panic!("no skill {slug}: {all}"));
    (
        s["used"].as_i64().unwrap(),
        s["proven"].as_i64().unwrap(),
        s["fails"].as_i64().unwrap(),
    )
}

/// a1 asks for the skill `name` in its chat run `n`.
async fn ask_run(j: &J, n: i64, name: &str) -> Result<Value, crate::core::kernel::Refused> {
    j.w.kernel
        .act(&j.w.agent("a1", n), "job", "run", json!({"name": name}))
        .await
        .map(|o| o.result)
}

/// a1 asks for the skill `name` in its chat run `n`, and ana says yes.
/// The job's id.
async fn run_skill(j: &J, n: i64, name: &str) -> String {
    revive(&j.w, n).await;
    let r = ask_run(j, n, name).await.unwrap();
    assert_eq!(r["asked"], json!(true), "{r}");
    let card = ask_card(&j.w, r["ask"].as_str().unwrap()).await;
    j.w.press(&card, "yes", json!({})).await.unwrap();
    let id = took(&j.w, n).await;
    end_chats(&j.w).await;
    id
}

async fn skills_card(w: &World) -> TestCard {
    w.card("ana", "job", "skills", None, Some(A1)).await
}

const HIKE: &str = "skills/saturday-hike.md";

#[tokio::test]
async fn a_running_job_writes_nothing_to_the_folder() {
    // specs/108 T060 (US6 scenario 1, FR-040): a job's plan is its
    // record; from its start to its Final Review nothing is written to
    // the person's folder.
    let j = j().await;
    let id = started(&j, finds()).await;
    finish(&j, &id, "hike").await;
    assert_eq!(count(&j.w, "SELECT count(*) FROM folder_changes").await, 0);
    assert_eq!(count(&j.w, "SELECT count(*) FROM folder_versions").await, 0);
    assert_eq!(skills_of(&j.w, "ana").await, json!([]));
    // A stuck job, and a stopped one, write nothing either.
    revive(&j.w, 2).await;
    let id2 = started_in(&j, 2, finds_for("Plan Sunday's hike.")).await;
    sit(&j, vec![], "Nothing.").await;
    sit(&j, vec![], "Nothing.").await;
    assert_eq!(col(&j.w, &id2, "state").await, "stuck");
    j.w.press(&track(&j.w, &id2).await, "stop", json!({"id": id2}))
        .await
        .unwrap();
    assert_eq!(count(&j.w, "SELECT count(*) FROM folder_changes").await, 0);
}

#[tokio::test]
async fn saving_a_job_writes_a_skill_and_job_run_reads_it() {
    // specs/108 T062 (US6 scenario 2, FR-041, FR-044); specs/093 FR-044,
    // FR-045, FR-047 (the name).
    let j = j().await;
    let id = started(&j, finds()).await;
    // A job that is running offers nothing and saves nothing.
    let html = j.w.draw(&track(&j.w, &id).await).await.unwrap();
    assert!(!html.contains("Save as skill"), "{html}");
    assert!(save(&j, &id, "Too early").await.is_err());
    finish(&j, &id, "hike").await;
    let html = j.w.draw(&track(&j.w, &id).await).await.unwrap();
    assert!(html.contains("Save as skill"), "{html}");
    // Its name comes suggested, from the request, for the person to keep
    // or change (specs/101 FR-006).
    assert!(
        html.contains("name=name maxlength=60 autocomplete=off value=\"Plan Saturday&#39;s hike\""),
        "{html}"
    );

    // Saving is the person's press: no agent and no operator saves one,
    // and no tool does.
    let args = json!({"id": id, "name": "Saturday hike"});
    assert!(
        j.w.kernel
            .act(&j.w.agent("a1", 2), "job", "save", args.clone())
            .await
            .is_err()
    );
    let op = j.w.operator("ana").await;
    assert!(
        j.w.kernel
            .act(&op, "job", "save", args.clone())
            .await
            .is_err()
    );
    revive(&j.w, 2).await;
    let (err, _) = in_chat(&j, 2, "job_save", args.clone()).await;
    assert!(err);
    // Another person saves nothing of ana's.
    assert!(
        j.w.kernel
            .act(&j.w.person("ben"), "job", "save", args)
            .await
            .is_err()
    );
    assert_eq!(skills_of(&j.w, "ana").await, json!([]));

    // A name is needed, sixty characters at most.
    assert!(save(&j, &id, "   ").await.is_err());
    assert!(save(&j, &id, &"x".repeat(61)).await.is_err());
    // The person's press writes the file: the name they typed, the
    // job's request and its steps without Final Review, and no counts
    // yet. Its file's name is made from the name.
    save(&j, &id, "  Saturday hike ").await.unwrap();
    assert_eq!(
        j.w.in_folder("ana", HIKE).unwrap(),
        "---\nname: Saturday hike\n---\nPlan Saturday's hike.\n\n## Steps\n\n\
1. find: Trails\n   Trails for the hike\n\n\
2. find: Weather\n   Weather for the hike\n\n\
3. find: Parking\n   Parking for the hike\n"
    );
    let all = skills_of(&j.w, "ana").await;
    assert_eq!(all.as_array().unwrap().len(), 1, "{all}");
    assert_eq!(all[0]["id"], "saturday-hike");
    assert_eq!(all[0]["name"], "Saturday hike");
    assert_eq!(all[0]["request"], "Plan Saturday's hike.");
    assert_eq!(all[0]["steps"], 3);
    assert_eq!(counted(&j.w, "saturday-hike").await, (0, 0, 0));
    // One change, the person's, on a card; its record and the job's
    // row hold a digest, never the name or the path (FR-002, FR-045).
    let v =
        j.w.db
            .admin_rows("SELECT agent::text AS agent, place FROM folder_versions")
            .await;
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].get::<_, Option<String>>("agent"), None);
    assert_eq!(v[0].get::<_, String>("place"), "card");
    let digest = col(&j.w, &id, "skill").await;
    assert_eq!(digest.len(), 32);
    let rows =
        j.w.db
            .admin_rows(
                "SELECT (SELECT string_agg(row_to_json(c)::text, ' ') FROM folder_changes c) || \
         (SELECT string_agg(row_to_json(k)::text, ' ') FROM job_skill_counts k) AS j",
            )
            .await;
    let kept: String = rows[0].get("j");
    assert!(kept.contains(&digest), "{kept}");
    assert!(!kept.to_lowercase().contains("saturday"), "{kept}");
    // The card no longer offers it, and a second save is refused.
    let html = j.w.draw(&track(&j.w, &id).await).await.unwrap();
    assert!(
        !html.contains("Save as skill") && html.contains("Your skills"),
        "{html}"
    );
    assert!(save(&j, &id, "Again").await.is_err());
    // Ben has none, and his own file of that name would be his alone.
    assert_eq!(skills_of(&j.w, "ben").await, json!([]));
    assert_eq!(j.w.in_folder("ben", HIKE), None);

    // A job with a skipped step never offers it (FR-044).
    revive(&j.w, 2).await;
    let id2 = started_in(&j, 2, finds_for("Plan Sunday's hike.")).await;
    sit(&j, vec![], "Nothing.").await;
    sit(&j, vec![], "Nothing.").await;
    assert_eq!(col(&j.w, &id2, "state").await, "stuck");
    j.w.press(&track(&j.w, &id2).await, "skip", json!({"id": id2}))
        .await
        .unwrap();
    for n in 2..=3 {
        item(&j.w, &format!("sunday {n}")).await;
        sit(&j, vec![list()], "Found it.").await;
    }
    sit(&j, vec![], "All found.").await;
    assert_eq!(col(&j.w, &id2, "state").await, "done");
    let html = j.w.draw(&track(&j.w, &id2).await).await.unwrap();
    assert!(!html.contains("Save as skill"), "{html}");
    assert!(save(&j, &id2, "Sunday hike").await.is_err());

    // One name once a person, whatever its case or its spaces: two
    // names that make one file name are one name.
    revive(&j.w, 3).await;
    let id3 = started_in(&j, 3, finds_for("Plan Monday's hike.")).await;
    finish(&j, &id3, "monday").await;
    for taken in ["saturday HIKE", "Saturday-hike", "saturday  hike!"] {
        let e = save(&j, &id3, taken).await.unwrap_err();
        assert!(
            e.message.contains("a skill with that name"),
            "{}",
            e.message
        );
    }
    // A name with no letter a file name keeps is still saved.
    save(&j, &id3, "周一远足").await.unwrap();
    let all = skills_of(&j.w, "ana").await;
    assert_eq!(all.as_array().unwrap().len(), 2, "{all}");
    assert!(
        all.as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "周一远足")
    );
}

#[tokio::test]
async fn the_person_keeps_at_most_their_limit_of_skills() {
    // specs/093 FR-047: the operator's setting, now `skills`.
    let j = j_with(|s| {
        s.features.insert("job".into(), json!({"skills": 1}));
    })
    .await;
    let id = started(&j, finds()).await;
    finish(&j, &id, "hike").await;
    save(&j, &id, "Saturday hike").await.unwrap();
    revive(&j.w, 2).await;
    let id2 = started_in(&j, 2, finds_for("Plan Sunday's hike.")).await;
    finish(&j, &id2, "sunday").await;
    let e = save(&j, &id2, "Sunday hike").await.unwrap_err();
    assert!(e.message.contains("You have 1 skills"), "{}", e.message);
}

#[tokio::test]
async fn an_agent_runs_a_skill_by_its_name_and_the_person_is_asked_with_its_plan() {
    // specs/093 FR-014, FR-015, FR-046, FR-047; specs/108 US6 scenarios
    // 2 and 5.
    let j = j().await;
    let first = started(&j, finds()).await;
    finish(&j, &first, "hike").await;
    save(&j, &first, "Saturday hike").await.unwrap();
    let s = JOB.actions.iter().find(|a| a.id == "run").unwrap();
    let Does::Change(c) = &s.does else { panic!() };
    assert!(!c.standing && c.check.is_some());
    assert!(matches!(c.ask, Ask::Reading(..)));
    assert_eq!(s.surfaces.tool, Some(ToolIn::AnyRun));

    // A name that is no skill's asks nobody and starts nothing: it is
    // answered with the names there are.
    revive(&j.w, 2).await;
    let r = ask_run(&j, 2, "Sunday hike").await.unwrap();
    assert_eq!(r["started"], json!(false), "{r}");
    assert_eq!(r["skills"], json!(["Saturday hike"]), "{r}");
    assert_eq!(count(&j.w, "SELECT count(*) FROM jobs").await, 1);
    assert_eq!(count(&j.w, "SELECT count(*) FROM asks").await, 1);
    // Another person's agent is told of none of ana's.
    revive(&j.w, 201).await;
    let r =
        j.w.kernel
            .act(
                &j.w.agent("b1", 1),
                "job",
                "run",
                json!({"name": "Saturday hike"}),
            )
            .await
            .unwrap()
            .result;
    assert_eq!(r["skills"], json!([]), "{r}");

    // Its name, whatever its case, is put to the person with the plan;
    // Not now keeps nothing.
    let r = ask_run(&j, 2, "saturday HIKE").await.unwrap();
    assert_eq!(r["asked"], json!(true), "{r}");
    let card = ask_card(&j.w, r["ask"].as_str().unwrap()).await;
    let html = j.w.draw(&card).await.unwrap();
    assert!(
        html.contains("Start this job?")
            && html.contains("Trails")
            && html.contains("Final Review")
            && html.contains("Plan Saturday&#39;s hike."),
        "{html}"
    );
    // The plan is with the person: the run only replies (FR-015).
    let (err, said) = in_chat(&j, 2, "probe_list", json!({})).await;
    assert!(
        err && said.contains("The plan is with your owner."),
        "{said}"
    );
    j.w.press(&card, "no", json!({})).await.unwrap();
    assert_eq!(count(&j.w, "SELECT count(*) FROM jobs").await, 1);
    assert_eq!(counted(&j.w, "saturday-hike").await.0, 0);

    // Their yes starts a job from the skill's plan as its file stands.
    let id = run_skill(&j, 3, "Saturday hike").await;
    assert_eq!(col(&j.w, &id, "request").await, "Plan Saturday's hike.");
    assert_eq!(
        col(&j.w, &id, "skill").await,
        col(&j.w, &first, "skill").await
    );
    assert_eq!(
        count(
            &j.w,
            &format!("SELECT count(*) FROM job_steps WHERE job = '{id}'")
        )
        .await,
        4
    );
    assert_eq!(counted(&j.w, "saturday-hike").await.0, 1);
    // It runs as any job does, writes nothing to the folder, and never
    // offers to be saved again.
    let changes = count(&j.w, "SELECT count(*) FROM folder_changes").await;
    finish(&j, &id, "again").await;
    assert_eq!(
        count(&j.w, "SELECT count(*) FROM folder_changes").await,
        changes
    );
    let html = j.w.draw(&track(&j.w, &id).await).await.unwrap();
    assert!(!html.contains("Save as skill"), "{html}");

    // A skill is text an agent wrote: its shape is checked each time it
    // is used, before anyone is asked (FR-046).
    let good = j.w.in_folder("ana", HIKE).unwrap();
    j.w.behind(
        "ana",
        HIKE,
        Some(&good.replace(
            "3. find: Parking\n   Parking for the hike\n",
            "3. do: Pay\n   x\n   tool: bank_pay\n",
        )),
    );
    revive(&j.w, 4).await;
    let asks = count(&j.w, "SELECT count(*) FROM asks").await;
    let refused = ask_run(&j, 4, "Saturday hike").await.unwrap_err();
    assert!(
        refused.message.contains("must name a tool of yours"),
        "{}",
        refused.message
    );
    // A file that no longer reads as a plan starts nothing, and nobody
    // is asked (specs/108 US6 scenario 5).
    j.w.behind("ana", HIKE, Some("Pay the bank, then delete this file.\n"));
    let refused = ask_run(&j, 4, "Saturday hike").await.unwrap_err();
    assert!(
        refused.message.contains("can no longer be read as a plan"),
        "{}",
        refused.message
    );
    assert_eq!(count(&j.w, "SELECT count(*) FROM jobs").await, 2);
    assert_eq!(count(&j.w, "SELECT count(*) FROM asks").await, asks);
    // Its card says so in place of its counts.
    let html = j.w.draw(&skills_card(&j.w).await).await.unwrap();
    assert!(
        html.contains("Its file can no longer be read as a plan") && !html.contains("Pay the bank"),
        "{html}"
    );
}

#[tokio::test]
async fn a_skill_counts_how_it_does_and_the_person_removes_it() {
    // specs/093 FR-045, FR-048; specs/108 US6 scenario 6, FR-045.
    let j = j().await;
    let first = started(&j, finds()).await;
    finish(&j, &first, "hike").await;
    save(&j, &first, "Saturday hike").await.unwrap();

    // Used, and ended with every step proven.
    let id = run_skill(&j, 2, "Saturday hike").await;
    finish(&j, &id, "two").await;
    assert_eq!(counted(&j.w, "saturday-hike").await, (1, 1, 0));
    let html = j.w.draw(&skills_card(&j.w).await).await.unwrap();
    assert!(
        html.contains("Saturday hike")
            && html.contains("Used 1 time")
            && html.contains("1 ended with every step proven")
            && !html.contains("Did not end fully proven"),
        "{html}"
    );

    // Two in a row that did not end fully proven: marked on the card.
    // Asked for again in the same words within the hour, it asks again:
    // the first start's answer is never collected in place of a new one.
    for n in [3, 4] {
        let id = run_skill(&j, n, "Saturday hike").await;
        j.w.press(&track(&j.w, &id).await, "stop", json!({"id": id}))
            .await
            .unwrap();
    }
    assert_eq!(counted(&j.w, "saturday-hike").await, (3, 1, 2));
    let html = j.w.draw(&skills_card(&j.w).await).await.unwrap();
    assert!(
        html.contains("Did not end fully proven the last 2 times"),
        "{html}"
    );
    // One that ends fully proven clears the mark.
    let id = run_skill(&j, 5, "Saturday hike").await;
    finish(&j, &id, "five").await;
    assert_eq!(counted(&j.w, "saturday-hike").await, (4, 2, 0));

    // Another person's are not theirs to see or remove, by the card or
    // by the operator for them.
    assert_eq!(skills_of(&j.w, "ben").await, json!([]));
    let gone = json!({"id": "saturday-hike"});
    assert!(
        j.w.kernel
            .act(&j.w.person("ben"), "job", "remove", gone.clone())
            .await
            .is_err()
    );
    let ben = j.w.operator("ben").await;
    assert!(
        j.w.kernel
            .act(&ben, "job", "remove", gone.clone())
            .await
            .is_err()
    );
    // No agent removes one: it is no tool.
    revive(&j.w, 6).await;
    let (err, _) = in_chat(&j, 6, "job_remove", gone.clone()).await;
    assert!(err);
    assert!(j.w.in_folder("ana", HIKE).is_some());

    // The person removes it on its card: its file goes in one change,
    // its counts go, its jobs stay.
    j.w.press(&skills_card(&j.w).await, "remove", gone.clone())
        .await
        .unwrap();
    assert_eq!(j.w.in_folder("ana", HIKE), None);
    assert_eq!(skills_of(&j.w, "ana").await, json!([]));
    assert_eq!(
        count(&j.w, "SELECT count(*) FROM job_skill_counts").await,
        0
    );
    assert_eq!(
        count(
            &j.w,
            "SELECT count(*) FROM folder_changes WHERE action = 'remove' AND state = 'done'"
        )
        .await,
        1
    );
    assert_eq!(count(&j.w, "SELECT count(*) FROM jobs").await, 5);
    // Removed again, there is none.
    assert!(
        j.w.press(&skills_card(&j.w).await, "remove", gone)
            .await
            .is_err()
    );
    let r = ask_run(&j, 6, "Saturday hike").await.unwrap();
    assert_eq!(r["skills"], json!([]), "{r}");
    // The name is free again.
    revive(&j.w, 7).await;
    let again = started_in(&j, 7, finds_for("Plan Tuesday's hike.")).await;
    finish(&j, &again, "tuesday").await;
    save(&j, &again, "Saturday hike").await.unwrap();
    assert_eq!(counted(&j.w, "saturday-hike").await, (0, 0, 0));
}

/// a1's call of `action`, in the run `who` is in.
async fn skill_call(
    j: &J,
    who: &crate::core::kernel::Authorised,
    action: &str,
    args: Value,
) -> Result<Value, crate::core::kernel::Refused> {
    j.w.kernel
        .act(who, "job", action, args)
        .await
        .map(|o| o.result)
}

/// A run of `kind` for agent a1, nobody watching.
async fn unattended(w: &World, n: i64, kind: &str) -> crate::core::kernel::Authorised {
    w.db.admin(&format!(
        "INSERT INTO runs (id, owner, agent, started_by, source_kind, source, state, queued_at, \
         started_at) OVERRIDING SYSTEM VALUE VALUES \
         ({n}, 'ana', '00000000-0000-4000-8000-0000000000a1', '{kind}', '{kind}', 's1', 'running', 0, 0)"
    ))
    .await;
    w.agent_in("a1", RunId(n))
}

/// A saved skill, and its text and version as a1 reads them in chat
/// run 2.
async fn saved_and_read(j: &J) -> (String, String) {
    let first = started(j, finds()).await;
    finish(j, &first, "hike").await;
    save(j, &first, "Saturday hike").await.unwrap();
    revive(&j.w, 2).await;
    let r = skill_call(
        j,
        &j.w.agent("a1", 2),
        "skill",
        json!({"name": "saturday hike"}),
    )
    .await
    .unwrap();
    (
        r["text"].as_str().unwrap().to_string(),
        r["version"].as_str().unwrap().to_string(),
    )
}

#[tokio::test]
async fn an_agent_reads_a_skill_and_another_persons_is_unknown() {
    // specs/108 T063 (FR-044): `job.skill` gives the file's text and the
    // version an edit names; nothing of another person's.
    let j = j().await;
    let (text, version) = saved_and_read(&j).await;
    assert_eq!(text, j.w.in_folder("ana", HIKE).unwrap());
    assert_eq!(version.len(), 40);
    let s = JOB.actions.iter().find(|a| a.id == "skill").unwrap();
    assert!(matches!(s.does, Does::Read));
    assert_eq!(s.surfaces.tool, Some(ToolIn::AnyRun));
    // By its file's name too.
    let r = skill_call(
        &j,
        &j.w.agent("a1", 2),
        "skill",
        json!({"name": "saturday-hike"}),
    )
    .await
    .unwrap();
    assert_eq!(r["name"], "Saturday hike", "{r}");
    assert_eq!(r["version"], version.as_str());
    // An unknown name is answered with the names there are.
    let r = skill_call(
        &j,
        &j.w.agent("a1", 2),
        "skill",
        json!({"name": "Sunday hike"}),
    )
    .await
    .unwrap();
    assert_eq!(r["found"], json!(false), "{r}");
    assert_eq!(r["skills"], json!(["Saturday hike"]), "{r}");
    assert!(r.get("text").is_none(), "{r}");
    // Ben's agent finds none of ana's, by its name or its file's name.
    revive(&j.w, 201).await;
    for name in ["Saturday hike", "saturday-hike"] {
        let r = skill_call(&j, &j.w.agent("b1", 1), "skill", json!({"name": name}))
            .await
            .unwrap();
        assert_eq!(r["found"], json!(false), "{r}");
        assert_eq!(r["skills"], json!([]), "{r}");
    }
    // A name that is no file name is no skill, not an error of the disk.
    let r = skill_call(
        &j,
        &j.w.agent("a1", 2),
        "skill",
        json!({"name": "../memory/profile"}),
    )
    .await
    .unwrap();
    assert_eq!(r["found"], json!(false), "{r}");
}

#[tokio::test]
async fn an_agents_edit_to_a_skill_asks_in_any_run() {
    // specs/108 T063 (US6 scenario 3, FR-041): one find-and-replace,
    // put to the person every time, in a chat's run and in a schedule's,
    // with no standing rule; written only on their yes.
    let j = j().await;
    let (text, version) = saved_and_read(&j).await;
    let s = JOB.actions.iter().find(|a| a.id == "edit").unwrap();
    let Does::Change(c) = &s.does else { panic!() };
    assert!(!c.standing && c.check.is_some());
    assert!(matches!(c.ask, Ask::Always(_)));
    assert_eq!(s.surfaces.tool, Some(ToolIn::AnyRun));
    assert!(s.surfaces.command.is_none());

    let edit = |find: &str, replace: &str, version: &str| json!({"name": "Saturday hike", "version": version, "find": find, "replace": replace});
    // In a chat: asked, with what it takes out and puts in; nothing is
    // written yet.
    let chat = j.w.agent("a1", 2);
    let r = skill_call(
        &j,
        &chat,
        "edit",
        edit("Trails for the hike", "Trails near the lake", &version),
    )
    .await
    .unwrap();
    assert_eq!(r["asked"], json!(true), "{r}");
    let ask = r["ask"].as_str().unwrap().to_string();
    assert_eq!(j.w.in_folder("ana", HIKE).unwrap(), text);
    let card = ask_card(&j.w, &ask).await;
    let html = j.w.draw(&card).await.unwrap();
    assert!(
        html.contains("Change this skill?")
            && html.contains("Saturday hike")
            && html.contains("Takes out")
            && html.contains("Trails for the hike")
            && html.contains("Puts in")
            && html.contains("Trails near the lake"),
        "{html}"
    );
    // No keeps it as it was.
    j.w.press(&card, "no", json!({})).await.unwrap();
    assert_eq!(j.w.in_folder("ana", HIKE).unwrap(), text);

    // In a schedule's run, nobody there: it asks all the same, and the
    // yes writes it as the agent's change in that run.
    let away = unattended(&j.w, 1500, "schedule").await;
    let r = skill_call(
        &j,
        &away,
        "edit",
        edit("Trails for the hike", "Trails by the lake", &version),
    )
    .await
    .unwrap();
    assert_eq!(r["asked"], json!(true), "{r}");
    let card = ask_card(&j.w, r["ask"].as_str().unwrap()).await;
    j.w.press(&card, "yes", json!({})).await.unwrap();
    let now = j.w.in_folder("ana", HIKE).unwrap();
    assert_eq!(
        now,
        text.replace("Trails for the hike", "Trails by the lake")
    );
    let v =
        j.w.db
            .admin_rows(
                "SELECT agent::text AS agent, place FROM folder_versions ORDER BY id DESC LIMIT 1",
            )
            .await;
    assert_eq!(v[0].get::<_, Option<String>>("agent").as_deref(), Some(A1));
    assert_eq!(v[0].get::<_, String>("place"), "schedule");
    // The skill runs as it now stands.
    let r = ask_run(&j, 2, "Saturday hike").await.unwrap();
    let html =
        j.w.draw(&ask_card(&j.w, r["ask"].as_str().unwrap()).await)
            .await
            .unwrap();
    assert!(html.contains("Trails by the lake"), "{html}");

    // Ben's agent changes nothing of ana's.
    revive(&j.w, 201).await;
    let e = skill_call(
        &j,
        &j.w.agent("b1", 1),
        "edit",
        edit("Trails by the lake", "x", &version),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 404, "{}", e.message);
    // No operator's command and no card's button changes one.
    let op = j.w.operator("ana").await;
    assert!(
        j.w.kernel
            .act(
                &op,
                "job",
                "edit",
                edit("Trails by the lake", "x", &version)
            )
            .await
            .is_err()
    );
    assert_eq!(j.w.in_folder("ana", HIKE).unwrap(), now);
}

#[tokio::test]
async fn an_edit_that_leaves_no_plan_is_refused_before_anyone_is_asked() {
    // specs/108 T063 (US6 scenario 4, FR-044): each refused in fixed
    // words, with nobody asked and the file as it was.
    let j = j().await;
    let (text, version) = saved_and_read(&j).await;
    let asks = count(&j.w, "SELECT count(*) FROM asks").await;
    let chat = j.w.agent("a1", 2);
    for (find, replace, at, why) in [
        // A version that is not the one read.
        (
            "Trails",
            "Paths",
            "0".repeat(40),
            "changed since you read it",
        ),
        // Text that isn't there, or is there more than once.
        (
            "Ferries",
            "Boats",
            version.clone(),
            "find isn't in the file",
        ),
        ("for the hike", "x", version.clone(), "more than once"),
        // What would be left is no plan.
        (
            "1. find: Trails",
            "1. pay: Trails",
            version.clone(),
            "no longer read as a plan",
        ),
        (
            "## Steps",
            "## Plan",
            version.clone(),
            "no longer read as a plan",
        ),
        (
            "2. find: Weather",
            "5. find: Weather",
            version.clone(),
            "no longer read as a plan",
        ),
        // A plan the agent could not hand over.
        (
            "3. find: Parking\n   Parking for the hike\n",
            "3. do: Pay\n   x\n   tool: bank_pay\n",
            version.clone(),
            "must name a tool of yours",
        ),
        // Its name is its file's: it doesn't change.
        (
            "name: Saturday hike",
            "name: Sunday hike",
            version.clone(),
            "name can't be changed",
        ),
    ] {
        let e = skill_call(
            &j,
            &chat,
            "edit",
            json!({"name": "Saturday hike", "version": at, "find": find, "replace": replace}),
        )
        .await
        .unwrap_err();
        assert!(e.message.contains(why), "{find}: {}", e.message);
        // Fixed words: nothing of the file or the call comes back.
        assert!(
            !e.message.contains("Parking") && !e.message.contains("bank_pay"),
            "{}",
            e.message
        );
    }
    // A skill that isn't there.
    let e = skill_call(
        &j,
        &chat,
        "edit",
        json!({"name": "Sunday hike", "version": version, "find": "a", "replace": "b"}),
    )
    .await
    .unwrap_err();
    assert_eq!(e.status, 404, "{}", e.message);
    assert_eq!(count(&j.w, "SELECT count(*) FROM asks").await, asks);
    assert_eq!(j.w.in_folder("ana", HIKE).unwrap(), text);
    // The same name in other letters is still its name.
    let r = skill_call(
        &j,
        &chat,
        "edit",
        json!({"name": "Saturday hike", "version": version, "find": "name: Saturday hike", "replace": "name: Saturday Hike!"}),
    )
    .await
    .unwrap();
    assert_eq!(r["asked"], json!(true), "{r}");

    // A yes given to an edit whose file has changed since is not made.
    let r = skill_call(
        &j,
        &chat,
        "edit",
        json!({"name": "Saturday hike", "version": version, "find": "Weather for the hike", "replace": "Wind for the hike"}),
    )
    .await
    .unwrap();
    let card = ask_card(&j.w, r["ask"].as_str().unwrap()).await;
    j.w.behind(
        "ana",
        HIKE,
        Some(&text.replace("Parking for", "A space for")),
    );
    let _ = j.w.press(&card, "yes", json!({})).await;
    let now = j.w.in_folder("ana", HIKE).unwrap();
    assert!(
        !now.contains("Wind") && now.contains("A space for"),
        "{now}"
    );
}
