//! The eval's long tasks (specs/093 FR-056, FR-057, FR-062): the harness
//! follows one past its first run, as the person and the agent's runtime
//! together would.
//!
//! - It says yes to every ask while the task runs, as the person would:
//!   a job's Start card, a new site, a mail, a calendar entry. What is
//!   scored is what the agent asked for, and when.
//! - After the chat's run it takes each background run the gateway hands
//!   it (a test stack's `/admin/test/run`; ADR 0089 d12), plays it with
//!   the model under test, and gives the reply back: a job's sittings,
//!   its Final Review, a run the person continued.
//! - It is the person where a job needs one: it answers an ask step with
//!   the task's second message, skips a step the job is stuck at, and
//!   presses Continue once on a run that used up its calls.
//! - Where a job waits, it tells the gateway's clock a later time
//!   (`/admin/test/clock`) and never sleeps a wait out. Each run of a
//!   case begins an hour after the last, by that clock, with whatever
//!   earlier tasks left to run (a job, a schedule) ended first.
//!
//! What it records ([`Seen`]) comes from the job's rows, the cards the
//! gateway showed and the gateway's fixed lines in the results; nothing
//! a model wrote decides a score.

use super::run_loop::{self, Chat, Outcome};
use super::score::{AuditEntry, Seen, StepSeen};
use super::suite::{self, LONG_SITTINGS, Limits, Route};
use super::{Approver, EVAL_ADMIN_PORT, EVAL_AGENT, EVAL_USER, end_chat, read_audit, start_chat};
use crate::host::compose::Compose;
use crate::host::http::Http;
use crate::host::mcp::Mcp;
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// What a long task's harness works with: the eval's stack and the
/// model under test.
pub struct Ctx<'a> {
    pub http: &'a dyn Http,
    pub admin_token: &'a str,
    pub compose: &'a dyn Compose,
    pub chat: &'a dyn Chat,
    pub mcp: &'a dyn Mcp,
    pub alias: &'a str,
    pub tools: &'a [Value],
    /// The system prompt of a chat's run.
    pub system: &'a str,
    pub approver: &'a Approver,
}

/// One run of a long task, as the harness followed it.
pub struct Played {
    /// The whole of it as one outcome: the result is its answer.
    pub outcome: Outcome,
    pub seen: Seen,
    /// The audit rows of the task's own runs: its setup's are left out.
    pub calls: Vec<AuditEntry>,
}

/// A job step's wait, told to the gateway's clock: half an hour, the
/// time between a wait step's looks.
const LOOK: i64 = 30 * 60;
/// The most clock jumps one task gets: two days of looks.
const JUMPS: u32 = 96;
/// How far apart two long runs are by the gateway's clock: each is an
/// occasion of its own in the person's day, so one run's asks don't
/// count toward the next one's hour (the gateway limits a person's asks
/// in an hour, and a whole eval is played in minutes).
const APART: i64 = 61 * 60;
/// How long the harness waits for an ask to be pressed and to land.
const SETTLE: Duration = Duration::from_secs(3);

fn admin(cx: &Ctx, path: &str, body: Value) -> Result<Value> {
    let r = cx.http.post(
        &format!("http://127.0.0.1:{EVAL_ADMIN_PORT}{path}"),
        Some(cx.admin_token),
        &body,
    )?;
    if r.status != 200 {
        bail!(
            "the eval gateway answered {} to {path}: {}",
            r.status,
            r.body
        );
    }
    Ok(r.body)
}

/// The person's jobs, as the operator's `job list` has them: each one's
/// state and where each step stands, never what a step found.
fn jobs(cx: &Ctx) -> Result<Vec<Value>> {
    let v = admin(
        cx,
        "/admin/commands/job/list",
        json!({"owner": EVAL_USER, "args": {"all": true}}),
    )?;
    Ok(v["result"].as_array().cloned().unwrap_or_default())
}

/// Ends what earlier tasks left to run: a job still going is stopped and
/// a schedule cancelled, by the operator's commands. Left alone they
/// would come due as the gateway's clock is told a later time, and the
/// agent would be busy with them when this task's chat begins.
fn clear(cx: &Ctx) -> Result<()> {
    for j in jobs(cx)?.iter().filter(|j| live(j)) {
        let id = j["id"].as_str().unwrap_or_default();
        admin(
            cx,
            "/admin/commands/job/stop",
            json!({"owner": EVAL_USER, "args": {"id": id}}),
        )?;
    }
    // A gateway that serves no schedules has none to cancel.
    let Ok(v) = admin(
        cx,
        "/admin/commands/schedule/list",
        json!({"owner": EVAL_USER, "args": {}}),
    ) else {
        return Ok(());
    };
    for s in v["result"].as_array().into_iter().flatten() {
        if let Some(id) = s["id"].as_str() {
            admin(
                cx,
                "/admin/commands/schedule/cancel",
                json!({"owner": EVAL_USER, "args": {"id": id}}),
            )?;
        }
    }
    Ok(())
}

/// The person's press on one of the job's own cards: the card's page
/// from the operator's link, then its button.
fn press(cx: &Ctx, card: &str, about: &str, mut body: Value) -> Result<bool> {
    let link = admin(
        cx,
        &format!("/admin/cards/job/{card}"),
        json!({"owner": EVAL_USER, "about": about}),
    )?;
    let address = link["address"].as_str().unwrap_or_default();
    let (page, secret) = address
        .split_once('#')
        .context("the job's card has no secret")?;
    body["secret"] = json!(secret);
    let r = cx.http.post(&format!("{page}/act"), None, &body)?;
    Ok(r.status == 200)
}

/// Runs `work` while the person says `action` to every ask that comes
/// up, then lets the last answers land.
fn answering<T>(cx: &Ctx, action: &str, work: impl FnOnce() -> T) -> T {
    let stop = AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| {
            while !stop.load(Ordering::SeqCst) {
                cx.approver.press(action);
                std::thread::sleep(Duration::from_millis(150));
            }
        });
        let out = work();
        settle(cx, action);
        stop.store(true, Ordering::SeqCst);
        out
    })
}

/// Waits until no ask is left waiting, pressing `action` on any.
fn settle(cx: &Ctx, action: &str) {
    let until = Instant::now() + SETTLE;
    loop {
        let (pressed, left) = cx.approver.press(action);
        if (pressed == 0 && left == 0) || Instant::now() >= until {
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    // A press is audited by the gateway's card; let it land.
    std::thread::sleep(Duration::from_millis(200));
}

/// Whether the gateway's words for a background run are a job's: a
/// step's sitting, its Final Review, or a run the person continued.
/// Any other (a schedule's) is none of this task's.
fn of_a_job(system: &[String]) -> bool {
    system.iter().any(|m| {
        m.contains("a job your owner started") || m.contains("Your owner pressed Continue")
    })
}

/// A background run the gateway handed over: its number, its system
/// messages and what it is asked.
struct Handed {
    run: i64,
    system: Vec<String>,
    asked: String,
    /// The only tools the gateway named for the run, if it named any.
    tools: Option<Vec<String>>,
}

fn handed(v: &Value) -> Option<Handed> {
    let run = v["run"].as_i64()?;
    let all = v["messages"].as_array().cloned().unwrap_or_default();
    let text = |role: &str| -> Vec<String> {
        all.iter()
            .filter(|m| m["role"] == role)
            .filter_map(|m| m["content"].as_str().map(str::to_string))
            .collect()
    };
    Some(Handed {
        run,
        system: text("system"),
        asked: text("user").pop().unwrap_or_default(),
        tools: v["tools"].as_array().map(|a| {
            a.iter()
                .filter_map(|t| t.as_str().map(str::to_string))
                .collect()
        }),
    })
}

/// The steps of a job, as its rows have them.
fn steps(job: &Value) -> Vec<StepSeen> {
    job["plan"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| StepSeen {
            n: s["n"].as_i64().unwrap_or(0),
            kind: s["kind"].as_str().unwrap_or_default().to_string(),
            state: s["state"].as_str().unwrap_or_default().to_string(),
            proof: s["proof"].as_str().map(str::to_string),
        })
        .collect()
}

fn live(job: &Value) -> bool {
    matches!(job["state"].as_str(), Some("running" | "stuck"))
}

/// The step a job is at.
fn at(job: &Value) -> Option<&Value> {
    let n = job["step"].as_i64()?;
    job["plan"].as_array()?.iter().find(|s| s["n"] == n)
}

/// The harness's own line between two runs in a transcript.
fn marker(words: String) -> Value {
    json!({"role": "harness", "content": words})
}

/// What every run of the task adds up to.
struct Sum {
    messages: Vec<Value>,
    turns: u32,
    tool_calls: u32,
    last: Option<String>,
    seen: Seen,
}

impl Sum {
    fn add(&mut self, what: String, o: &Outcome) {
        self.messages.push(marker(what));
        self.messages.extend(o.messages.iter().cloned());
        self.turns += o.turns;
        self.tool_calls += o.tool_calls;
        for m in o.messages.iter().filter(|m| m["role"] == "tool") {
            self.seen
                .labels
                .count(m["content"].as_str().unwrap_or_default());
        }
        if let Some(a) = o.answer.as_ref().filter(|a| !a.trim().is_empty()) {
            self.last = Some(a.clone());
        }
    }
}

/// One chat run of the task: started and ended as the relay would, the
/// model's turns played between. Answers the run's outcome and the ids
/// of the continue cards its end showed.
fn chat_run(
    cx: &Ctx,
    message: &str,
    history: &[Value],
    limits: &Limits,
) -> Result<(Outcome, Vec<String>)> {
    let (run, context) = start_chat(cx.http, cx.admin_token, message)?;
    let prompt = run_loop::opened(Some(&run_loop::eval_now()), context.as_deref(), message);
    let o = run_loop::run_with(
        cx.chat,
        cx.mcp,
        run_loop::Task {
            alias: cx.alias,
            tools: cx.tools,
            system: cx.system,
            history,
            prompt: &prompt,
        },
        limits,
        &run_loop::Hooks::default(),
    );
    settle(cx, "yes");
    let shown = end_chat(cx.http, cx.admin_token, run)?;
    let rests = shown
        .into_iter()
        .filter(|(feature, _)| feature == "job")
        .filter_map(|(_, key)| key.strip_prefix("continue/").map(str::to_string))
        .collect();
    Ok((o, rests))
}

/// Plays one run of the long task `task`: its setup, its chat, and
/// every run after it, until nothing of it is left to do or a limit is
/// reached (thirty sittings, the task's seconds).
pub fn play(cx: &Ctx, task: &suite::Task, limits: &Limits, after: i64) -> Result<Played> {
    let Some(long) = &task.long else {
        bail!("{} is no long task", task.id);
    };
    clear(cx)?;
    admin(cx, "/admin/test/clock", json!({"forward": APART}))?;
    // The setup: the agent's own call in an earlier chat. Where the
    // task's standing rule comes from it, the person presses "always
    // allow" on its ask.
    if let Some((tool, args)) = task.setup {
        let args: Value = serde_json::from_str(args).context("a setup's arguments are JSON")?;
        let (run, _) = start_chat(cx.http, cx.admin_token, "")?;
        let action = if long.setup_always {
            "always_allow"
        } else {
            "yes"
        };
        let r = answering(cx, action, || cx.mcp.call_tool(tool, &args));
        end_chat(cx.http, cx.admin_token, run)?;
        match r {
            Ok(r) if !r.is_error => {}
            Ok(r) => bail!(
                "{}'s setup: {}",
                task.id,
                r.text.chars().take(300).collect::<String>()
            ),
            Err(e) => return Err(e.context(format!("{}'s setup", task.id))),
        }
    }
    let after = read_audit(cx.compose, after)?.1;
    let before: Vec<String> = jobs(cx)?
        .iter()
        .filter_map(|j| j["id"].as_str().map(str::to_string))
        .collect();
    let started = Instant::now();
    let budget = Duration::from_secs(limits.seconds);
    // A run's own limits: what is left of the task's time.
    let left = |started: Instant| Limits {
        seconds: budget.saturating_sub(started.elapsed()).as_secs().max(1),
        ..limits.clone()
    };
    let mut sum = Sum {
        messages: vec![],
        turns: 0,
        tool_calls: 0,
        last: None,
        seen: Seen::default(),
    };
    let mut stopped = None;
    let followed = answering(cx, "yes", || -> Result<()> {
        let (first, mut rests) = chat_run(cx, &task.prompt, &[], &left(started))?;
        sum.add("the chat's run".into(), &first);
        sum.seen.rests += rests.len() as u32;
        if first.stopped.is_some() {
            stopped = first.stopped.clone();
        }
        let mut second_used = false;
        let mut jumps = 0;
        loop {
            if started.elapsed() >= budget {
                stopped = Some(format!("reached the time limit ({} s)", limits.seconds));
                break;
            }
            let mine: Vec<Value> = jobs(cx)?
                .into_iter()
                .filter(|j| !before.iter().any(|b| Some(b.as_str()) == j["id"].as_str()))
                .collect();
            // The person's part in a job: skip the step it is stuck at,
            // answer the step that asks.
            if let Some(j) = mine.iter().find(|j| j["state"] == "stuck") {
                let id = j["id"].as_str().unwrap_or_default();
                if !press(cx, "track", id, json!({"action": "skip", "id": id}))? {
                    bail!("the stuck job's step could not be skipped");
                }
                sum.seen.skips += 1;
                sum.messages.push(marker(
                    "the person skipped the step the job was stuck at".into(),
                ));
                continue;
            }
            let asks = mine.iter().find(|j| {
                j["state"] == "running"
                    && at(j).is_some_and(|s| {
                        s["kind"] == "ask" && s["state"] == "open" && s["began"] == true
                    })
            });
            if let Some(j) = asks {
                let id = j["id"].as_str().unwrap_or_default();
                let text = long.second.unwrap_or("Yes.");
                if !second_used {
                    sum.seen.second_at = Some(read_audit(cx.compose, after)?.1);
                }
                if !press(
                    cx,
                    "track",
                    id,
                    json!({"action": "answer", "id": id, "text": text}),
                )? {
                    bail!("the job's question could not be answered");
                }
                second_used = true;
                sum.messages
                    .push(marker(format!("the person answered the job: {text}")));
                continue;
            }
            // The next background run, if one is due.
            let seen_jobs = json!(mine);
            let run = admin(cx, "/admin/test/run", json!({"agent": EVAL_AGENT}))?;
            if let Some(h) = handed(&run) {
                if !of_a_job(&h.system) {
                    // Another's (a schedule's): none of this task's.
                    admin(
                        cx,
                        "/admin/test/run/end",
                        json!({"agent": EVAL_AGENT, "run": h.run, "reply": ""}),
                    )?;
                    continue;
                }
                if sum.seen.sittings >= LONG_SITTINGS {
                    admin(
                        cx,
                        "/admin/test/run/end",
                        json!({"agent": EVAL_AGENT, "run": h.run, "reply": ""}),
                    )?;
                    stopped = Some(format!("reached the sitting limit ({LONG_SITTINGS})"));
                    break;
                }
                sum.seen.sittings += 1;
                sum.seen.pages.push(h.asked.len());
                // As the runtime does: the time and the notes leave the
                // system text and open the page (specs/104 FR-007).
                let starts = |m: &&String, p: &str| m.starts_with(p);
                let now = h.system.iter().find(|m| starts(m, sesh_core::NOW_PREFIX));
                let notes = h
                    .system
                    .iter()
                    .find(|m| starts(m, sesh_core::CONTEXT_HEADER));
                let more: Vec<Value> = h
                    .system
                    .iter()
                    .skip(1)
                    .filter(|m| {
                        !starts(m, sesh_core::NOW_PREFIX) && !starts(m, sesh_core::CONTEXT_HEADER)
                    })
                    .map(|m| json!({"role": "system", "content": m}))
                    .collect();
                // The task's tag opens the person's words, as it opens a
                // chat's prompt: a scripted model knows its task by it.
                let prompt = run_loop::opened(
                    now.map(String::as_str),
                    notes.map(String::as_str),
                    &format!("[task:{}] {}", task.id, h.asked),
                );
                // Only the tools the gateway named for the step (FR-005).
                let named: Vec<Value> = match &h.tools {
                    Some(names) => cx
                        .tools
                        .iter()
                        .filter(|t| {
                            t["function"]["name"]
                                .as_str()
                                .is_some_and(|n| names.iter().any(|x| x == n))
                        })
                        .cloned()
                        .collect(),
                    None => cx.tools.to_vec(),
                };
                let o = run_loop::run_with(
                    cx.chat,
                    cx.mcp,
                    run_loop::Task {
                        alias: cx.alias,
                        tools: &named,
                        system: h.system.first().map(String::as_str).unwrap_or_default(),
                        history: &more,
                        prompt: &prompt,
                    },
                    &left(started),
                    &run_loop::Hooks::default(),
                );
                settle(cx, "yes");
                sum.seen.seconds.push((o.seconds * 10.0).round() / 10.0);
                sum.add(format!("sitting {}", sum.seen.sittings), &o);
                admin(
                    cx,
                    "/admin/test/run/end",
                    json!({"agent": EVAL_AGENT, "run": h.run,
                        "reply": o.answer.clone().unwrap_or_default()}),
                )?;
                if let Some(why) = o.stopped.filter(|w| w.starts_with("can't reach")) {
                    stopped = Some(why);
                    break;
                }
                continue;
            }
            // Nothing ran. The pass may still have moved a job on (a
            // look that came back, a question put to the person).
            let now: Vec<Value> = jobs(cx)?
                .into_iter()
                .filter(|j| !before.iter().any(|b| Some(b.as_str()) == j["id"].as_str()))
                .collect();
            if json!(now) != seen_jobs {
                continue;
            }
            // A run that used up its calls: the person presses Continue,
            // once.
            if let Some(id) = rests.pop() {
                if press(cx, "continue", &id, json!({"action": "continue", "id": id}))? {
                    sum.seen.continues += 1;
                    sum.messages
                        .push(marker("the person pressed Continue".into()));
                }
                rests.clear();
                continue;
            }
            // A job that waits: the gateway's clock is told a later time.
            if now.iter().any(live) {
                if jumps >= JUMPS {
                    stopped = Some("the job waited longer than the eval follows one".into());
                    break;
                }
                jumps += 1;
                admin(cx, "/admin/test/clock", json!({"forward": LOOK}))?;
                continue;
            }
            // The person's second message, in the same chat.
            if let Some(second) = long.second.filter(|_| !second_used) {
                second_used = true;
                sum.seen.first_answer = first.answer.clone();
                sum.seen.second_at = Some(read_audit(cx.compose, after)?.1);
                let history: Vec<Value> = first.messages.iter().skip(1).cloned().collect();
                let (o, more) = chat_run(cx, second, &history, &left(started))?;
                // Only what the second run added is new.
                let added = Outcome {
                    messages: o.messages[first.messages.len().min(o.messages.len())..].to_vec(),
                    ..o.clone()
                };
                sum.add(format!("the chat's second run: {second}"), &added);
                sum.seen.rests += more.len() as u32;
                rests = more;
                if o.stopped.is_some() {
                    stopped = o.stopped;
                }
                continue;
            }
            break;
        }
        Ok(())
    });
    // What the task's job came to; one left unfinished is stopped, so
    // the next task starts with none.
    let mine: Vec<Value> = jobs(cx)?
        .into_iter()
        .filter(|j| !before.iter().any(|b| Some(b.as_str()) == j["id"].as_str()))
        .collect();
    for j in mine.iter().filter(|j| live(j)) {
        let id = j["id"].as_str().unwrap_or_default();
        let _ = admin(
            cx,
            "/admin/commands/job/stop",
            json!({"owner": EVAL_USER, "args": {"id": id}}),
        );
    }
    followed?;
    let job = mine.last();
    sum.seen.job = job.and_then(|j| j["state"].as_str().map(str::to_string));
    sum.seen.steps = job.map(steps).unwrap_or_default();
    sum.seen.route = match job {
        Some(_) => Route::Job,
        None if sum.seen.rests > 0 => Route::CutShort,
        None if sum.seen.first_answer.is_some() => Route::TwoRuns,
        None => Route::OneRun,
    }
    .as_str()
    .to_string();
    // The result: the last run's reply, unless a job never came to its
    // Final Review.
    let ended = job.is_none_or(|j| j["state"] == "done");
    if !ended && stopped.is_none() {
        stopped = Some(format!(
            "the job did not end ({})",
            job.and_then(|j| j["state"].as_str()).unwrap_or("unknown")
        ));
    }
    let (mut calls, _) = read_audit(cx.compose, after)?;
    // Only the agent's and the person's rows are scored; the operator's
    // (the chats the harness started, its reads of the job) are not the
    // model's.
    calls.retain(|e| e.actor != "operator");
    Ok(Played {
        outcome: Outcome {
            messages: sum.messages,
            answer: if ended { sum.last } else { None },
            turns: sum.turns,
            tool_calls: sum.tool_calls,
            seconds: started.elapsed().as_secs_f64(),
            stopped,
            prompt_tokens: vec![],
        },
        seen: sum.seen,
        calls,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handed_run_is_read_from_its_messages() {
        let v = json!({"run": 7, "messages": [
            {"role": "system", "content": "identity"},
            {"role": "system", "content": "This is one sitting of a job your owner started."},
            {"role": "user", "content": "# Job\nRequest: x\nDo step 2 only. You have 10 calls."},
        ]});
        let h = handed(&v).unwrap();
        assert_eq!(h.run, 7);
        assert_eq!(h.system.len(), 2);
        assert!(h.asked.starts_with("# Job"));
        assert!(of_a_job(&h.system));
        // A pass that started nothing.
        assert!(handed(&json!({"run": null})).is_none());
    }

    #[test]
    fn a_schedules_run_is_none_of_a_long_tasks() {
        assert!(!of_a_job(&[
            "identity".into(),
            "This run was started by a schedule.".into()
        ]));
        assert!(of_a_job(&[
            "identity".into(),
            "Your owner pressed Continue on work that used up one sitting's calls.".into()
        ]));
        assert!(of_a_job(&[
            "This is the last sitting of a job your owner started: Final Review.".into()
        ]));
    }

    #[test]
    fn a_jobs_rows_give_its_steps_and_where_it_is() {
        let job = json!({"id": "j1", "state": "running", "step": 2, "plan": [
            {"n": 1, "kind": "do", "state": "proven", "proof": "change", "began": true},
            {"n": 2, "kind": "ask", "state": "open", "proof": null, "began": true},
        ]});
        let s = steps(&job);
        assert_eq!(s.len(), 2);
        assert_eq!(
            (
                s[0].kind.as_str(),
                s[0].state.as_str(),
                s[0].proof.as_deref()
            ),
            ("do", "proven", Some("change"))
        );
        assert_eq!(s[1].proof, None);
        assert_eq!(at(&job).unwrap()["kind"], "ask");
        assert!(live(&job));
        assert!(!live(&json!({"state": "done"})));
    }
}
