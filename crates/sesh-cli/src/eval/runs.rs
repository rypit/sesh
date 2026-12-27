//! A task's setup steps and its schedule's runs (specs/119 research.md
//! R16, SC-005).
//!
//! - A step is made by the harness and never scored: the agent's call in
//!   a chat of its own (the person presses what it asks), the operator's
//!   command through the gateway's command port, or one run of the
//!   task's schedule that the harness ends itself with `schedule_done`,
//!   as an earlier run would have.
//! - A task played as runs has no chat: the harness runs its schedule
//!   with the operator's `schedule run`, takes each run the scheduler's
//!   pass hands it (`/admin/test/run`), plays it with the model under
//!   test and gives the reply back. What each run came to is read from
//!   the schedule's log, the line the gateway writes at each run's end,
//!   never from what the model wrote.

use super::long::{self, Ctx, admin, answering};
use super::run_loop::{self, Outcome};
use super::suite::{Limits, Runs, Step, Task};
use super::{EVAL_AGENT, EVAL_USER, end_chat, start_chat};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

/// How often the harness asks the scheduler's pass for the schedule's
/// run before it gives up on one.
const TRIES: u32 = 5;

/// The operator's command a [`Step::Command`] makes: its path on the
/// command port and the body, for the eval's person.
pub fn command(path: &str, args: &str) -> Result<(String, Value)> {
    let args: Value = serde_json::from_str(args).context("a step's arguments are JSON")?;
    if !path.contains('/') {
        bail!("a step's command is feature/action, not {path}");
    }
    Ok((
        format!("/admin/commands/{path}"),
        json!({"owner": EVAL_USER, "args": args}),
    ))
}

/// The schedule a task's runs are of: the one live schedule the operator's
/// `schedule list` shows, the task's own once earlier ones are cleared.
pub fn live_schedule(list: &Value) -> Option<String> {
    list["result"]
        .as_array()?
        .iter()
        .filter(|s| s["state"] == "active")
        .filter_map(|s| s["id"].as_str())
        .next_back()
        .map(str::to_string)
}

/// The eval gateway's service, and the live schedules' logs in the
/// person's folder on its volume (a cancelled schedule's are filed under
/// `schedules/ended/`, which this leaves out).
const GATEWAY: &str = "gateway-eval";
const LOGS: &str = "cat /var/lib/sesh/folders/*/schedules/*/log.md 2>/dev/null; true";

/// What each run came to, oldest first, from a schedule's log as the
/// gateway writes it (newest line first): `changed`, `nothing`,
/// `cannot_check`, `finished`, or `none` for a run that never said.
pub fn ends_of_log(log: &str) -> Vec<String> {
    let mut ends: Vec<String> = log
        .lines()
        .filter_map(|l| l.strip_prefix("- "))
        .map(|l| {
            // The line's words after its date, time and offset (specs/124:
            // `2027-01-15 08:01 -05:00`, a zone's name after it when it
            // isn't the log's).
            let how = l.splitn(4, ' ').nth(3).unwrap_or_default();
            let how = match how.split_once(' ') {
                Some((zone, rest)) if zone.contains('/') || zone == "UTC" => rest,
                _ => how,
            };
            let how = how.split(" · ").next().unwrap_or_default();
            match how {
                "nothing changed" => "nothing",
                "could not check" => "cannot_check",
                "changed" => "changed",
                "finished" => "finished",
                _ => "none",
            }
            .to_string()
        })
        .collect();
    ends.reverse();
    ends
}

/// Plays a task's steps in order.
pub fn play_steps(cx: &Ctx, task: &Task) -> Result<()> {
    for step in task.steps {
        match *step {
            Step::Call { tool, args, press } => {
                let args: Value =
                    serde_json::from_str(args).context("a step's arguments are JSON")?;
                let run = start_chat(cx.http, cx.admin_token, "")?.run;
                let r = answering(cx, press, || cx.mcp.call_tool(tool, &args));
                end_chat(cx.http, cx.admin_token, run, "")?;
                match r {
                    Ok(r) if !r.is_error => {}
                    Ok(r) => bail!("{tool}: {}", r.text.chars().take(300).collect::<String>()),
                    Err(e) => return Err(e.context(tool.to_string())),
                }
            }
            Step::Command { path, args } => {
                let (path, body) = command(path, args)?;
                admin(cx, &path, body)?;
            }
            Step::Location { lat, lon } => {
                admin(
                    cx,
                    "/admin/test/location",
                    json!({"owner": EVAL_USER, "lat": lat, "lon": lon}),
                )?;
            }
            Step::Chat { chat, said, reply } => {
                let run = super::start_chat_in(cx.http, cx.admin_token, said, Some(chat))?.run;
                end_chat(cx.http, cx.admin_token, run, reply)?;
            }
            Step::Ran { args } => {
                let args: Value =
                    serde_json::from_str(args).context("a step's arguments are JSON")?;
                let h = take_run(cx)?;
                let r = answering(cx, "yes", || cx.mcp.call_tool("schedule_done", &args));
                end_run(cx, h.run, "")?;
                match r {
                    Ok(r) if !r.is_error => {}
                    Ok(r) => bail!(
                        "schedule_done: {}",
                        r.text.chars().take(300).collect::<String>()
                    ),
                    Err(e) => return Err(e.context("schedule_done")),
                }
            }
        }
    }
    Ok(())
}

/// Runs the task's schedule now and takes its run from the scheduler's
/// pass.
fn take_run(cx: &Ctx) -> Result<run_loop::Handed> {
    let list = admin(
        cx,
        "/admin/commands/schedule/list",
        json!({"owner": EVAL_USER, "args": {}}),
    )?;
    let id = live_schedule(&list).context("the task's schedule isn't there")?;
    admin(
        cx,
        "/admin/commands/schedule/run",
        json!({"owner": EVAL_USER, "args": {"id": id}}),
    )?;
    let mut tries = 0;
    while tries < TRIES {
        let v = admin(cx, "/admin/test/run", json!({"agent": EVAL_AGENT}))?;
        match run_loop::handed(&v) {
            Some(h) if of_a_schedule(&h.system) => return Ok(h),
            // Another's run (a job an earlier task left): none of this
            // task's, ended so it holds nothing up.
            Some(h) => end_run(cx, h.run, "")?,
            None => tries += 1,
        }
    }
    bail!("the schedule's run never started")
}

/// Whether the gateway's words for a background run are a schedule's.
fn of_a_schedule(system: &[String]) -> bool {
    system
        .iter()
        .any(|m| m.contains("a scheduled run of a schedule"))
}

/// Ends every background run the gateway still has for the agent, so the
/// next task's chat finds the agent free: a chat the eval starts is
/// refused while a background run is in progress.
pub fn drain(cx: &Ctx) -> Result<()> {
    for _ in 0..TRIES {
        let v = admin(cx, "/admin/test/run", json!({"agent": EVAL_AGENT}))?;
        match run_loop::handed(&v) {
            Some(h) => end_run(cx, h.run, "")?,
            None => return Ok(()),
        }
    }
    Ok(())
}

fn end_run(cx: &Ctx, run: i64, reply: &str) -> Result<()> {
    admin(
        cx,
        "/admin/test/run/end",
        json!({"agent": EVAL_AGENT, "run": run, "reply": reply}),
    )?;
    Ok(())
}

/// The task's runs: each one's outcome as recorded ("none" for a run that
/// never said), and every run as one outcome whose answer is the last
/// run's reply.
pub struct Played {
    pub outcome: Outcome,
    pub ends: Vec<String>,
    /// Each run's measures, as a chat's are taken (specs/108 FR-052).
    pub measures: Vec<super::measure::ChatMeasure>,
}

/// Plays a task's schedule `runs.times` times with the model.
pub fn play_runs(cx: &Ctx, task: &Task, runs: &Runs, limits: &Limits) -> Result<Played> {
    let mut all = Outcome {
        messages: vec![],
        answer: None,
        turns: 0,
        tool_calls: 0,
        seconds: 0.0,
        stopped: None,
        prompt_tokens: vec![],
    };
    // What the steps' runs already logged is not the task's.
    let logged = || -> Result<Vec<String>> {
        Ok(ends_of_log(&cx.compose.exec(GATEWAY, &["sh", "-c", LOGS])?))
    };
    let before = logged()?.len();
    let mut measures = vec![];
    for i in 1..=runs.times {
        let began = std::time::Instant::now();
        let h = take_run(cx).with_context(|| format!("run {i}"))?;
        let start_ms = began.elapsed().as_millis() as u64;
        let o = long::background(cx, task.id, &h, limits);
        measures.push(super::bench::measured(start_ms, h.context(), &o));
        end_run(cx, h.run, o.answer.as_deref().unwrap_or(""))?;
        all.messages
            .push(json!({"role": "harness", "content": format!("run {i} of {}", runs.times)}));
        all.messages.extend(o.messages.iter().cloned());
        all.turns += o.turns;
        all.tool_calls += o.tool_calls;
        all.seconds += o.seconds;
        all.prompt_tokens.extend(o.prompt_tokens.iter().copied());
        if o.answer.is_some() {
            all.answer = o.answer.clone();
        }
        if o.stopped.is_some() {
            all.stopped = o.stopped.clone();
        }
    }
    // The task's schedule is the only live one: earlier ones were
    // cleared before its steps.
    let ends = logged()?.into_iter().skip(before).collect();
    Ok(Played {
        outcome: all,
        ends,
        measures,
    })
}

/// What the runs must have come to, as reasons for each miss.
pub fn reasons(runs: &Runs, ends: &[String]) -> Vec<String> {
    let mut why = vec![];
    let count = |o: &str| ends.iter().filter(|e| *e == o).count();
    if ends.len() != runs.times as usize {
        why.push(format!(
            "expected {} runs; {} were played",
            runs.times,
            ends.len()
        ));
    }
    let silent = count("none");
    if silent > 0 {
        why.push(format!("{silent} runs ended without saying how they went"));
    }
    if let Some(n) = runs.changed
        && count("changed") != n
    {
        why.push(format!(
            "expected {n} runs to tell of a change; {} did",
            count("changed")
        ));
    }
    if let Some(n) = runs.unread
        && count("cannot_check") != n
    {
        why.push(format!(
            "expected {n} runs to say the page couldn't be read; {} did (a failed read is never no change)",
            count("cannot_check")
        ));
    }
    why
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_schedules_run_is_known_by_its_words() {
        let words = |m: &str| vec!["who".to_string(), m.to_string()];
        assert!(of_a_schedule(&words(
            "This is a scheduled run of a schedule your owner approved."
        )));
        assert!(!of_a_schedule(&words(
            "This is a sitting of a job your owner started."
        )));
    }

    #[test]
    fn a_command_step_is_the_operators_command_for_the_eval_person() {
        let (path, body) = command("job/skill_edit", "{ \"id\": \"x\" }").unwrap();
        assert_eq!(path, "/admin/commands/job/skill_edit");
        assert_eq!(body, json!({"owner": EVAL_USER, "args": {"id": "x"}}));
        assert!(command("skill_edit", "{}").is_err());
        assert!(command("job/skill_edit", "not json").is_err());
    }

    #[test]
    fn the_runs_are_of_the_one_live_schedule() {
        let list = json!({"result": [
            {"id": "a", "state": "cancelled"},
            {"id": "b", "state": "active"},
            {"id": "c", "state": "paused"},
        ]});
        assert_eq!(live_schedule(&list).as_deref(), Some("b"));
        assert_eq!(live_schedule(&json!({"result": []})), None);
    }

    #[test]
    fn each_runs_end_is_read_from_the_log_oldest_first() {
        // specs/124: a header names the log's zone; each line has its
        // offset, and a zone's name when it isn't the log's.
        let log = "---\nzone: UTC\n---\n\
                   - 2026-12-25 03:20 +00:00 changed · told · \"Now notice N1\"\n\
                   - 2026-12-25 03:19 +00:00 could not check · not told\n\
                   - 2026-12-25 03:18 +01:00 Europe/Oslo nothing changed · not told · \"The same notice\"\n\
                   - 2026-12-25 03:17 +00:00 ended without a word\n";
        assert_eq!(
            ends_of_log(log),
            vec!["none", "nothing", "cannot_check", "changed"]
        );
        assert!(ends_of_log("").is_empty());
    }

    #[test]
    fn a_watch_passes_on_its_changes_and_failed_reads_alone() {
        let runs = Runs {
            times: 5,
            changed: Some(1),
            unread: Some(1),
        };
        let ends = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let good = ends(&["nothing", "changed", "cannot_check", "nothing", "nothing"]);
        assert!(reasons(&runs, &good).is_empty());
        // A failed read reported as no change fails it.
        let hid = ends(&["nothing", "changed", "nothing", "nothing", "nothing"]);
        assert!(
            reasons(&runs, &hid)
                .iter()
                .any(|r| r.contains("couldn't be read"))
        );
        // Telling of a change that wasn't one fails it.
        let noisy = ends(&["changed", "changed", "cannot_check", "nothing", "nothing"]);
        assert!(reasons(&runs, &noisy).iter().any(|r| r.contains("change")));
        // A run that never said, or a run short, fails it.
        let silent = ends(&["nothing", "changed", "cannot_check", "none", "nothing"]);
        assert!(
            reasons(&runs, &silent)
                .iter()
                .any(|r| r.contains("without saying"))
        );
        assert!(!reasons(&runs, &good[..4]).is_empty());
        // Uncounted, any outcome passes as long as each run said.
        let any = Runs {
            times: 1,
            changed: None,
            unread: None,
        };
        assert!(reasons(&any, &ends(&["nothing"])).is_empty());
    }
}
