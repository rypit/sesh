//! The bench (specs/108 FR-050 to FR-055, contracts/benchmark.md): cases
//! played through chat messages and the eval gateway's clock only, so the
//! same case runs on main and on a branch that keeps memory another way.
//!
//! - Each case's earlier messages are told in chats of their own, the
//!   clock moved between them; the question is asked in a new chat. The
//!   reply alone is scored: it holds what was wanted, and none of what
//!   was forgotten.
//! - A scale case first has the harness save filler lines of memory with
//!   the build's own save action ([`SEED_TOOL`]), whole files at a time:
//!   setup, never measured
//!   (FR-055).
//! - Every chat is measured (`measure::ChatMeasure`); a run also keeps how
//!   long a told fact took to be found by a library search, and how long
//!   the chat that forgot took.
//!
//! What the model and the tools say is untrusted (FR-011): it is only
//! scored and recorded.

use super::long::Ctx;
use super::measure::ChatMeasure;
use super::run_loop::{self, Outcome};
use super::score::{ANSWER_BYTES, BenchRun, TaskResult, normalize};
use super::suite::{Bench, Limits, Task, Variant, seed_line};
use super::{EVAL_ADMIN_PORT, end_chat, start_chat};
use crate::host::compose::Compose;
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// The build's own action that saves memory, which the harness calls to
/// seed a scale case: the folder store's `memory.add`, one file of
/// [`LINES_PER_FILE`] lines a call (main's was `memory.remember`, a line a
/// call). Only seeding differs between builds (specs/108 FR-055).
pub const SEED_TOOL: &str = "memory_add";

/// Lines in one seeded file.
const LINES_PER_FILE: usize = 50;

/// The library's search, by which the harness sees a told fact found.
const SEARCH_TOOL: &str = "library_search";

/// When the harness looks for a told fact, after the chat that told it:
/// eight looks over about ten seconds, within one chat's calls (a
/// sitting has ten, specs/093 FR-055).
const LOOKS_AT_MS: [u64; 8] = [0, 100, 250, 500, 1000, 2000, 3000, 3000];

/// Lines seeded in one chat of the harness's: under a sitting's ten calls.
const SEED_CHUNK: usize = 8;

/// How much memory the eval person has, however this build keeps it: the
/// folder store's files, as the index holds them (items, and the bytes
/// of their passages).
const STORE_SQL: &str = "SELECT (SELECT count(*) FROM index_items WHERE kind = 'memory') || ' ' || \
     (SELECT coalesce(sum(octet_length(text)), 0) FROM index_passages WHERE kind = 'memory');";

const DAY: i64 = 24 * 60 * 60;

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

/// A chat's measures, from its start and its outcome.
pub fn measured(start_ms: u64, context: Option<&str>, o: &Outcome) -> ChatMeasure {
    ChatMeasure {
        pre_chars: context.map_or(0, |c| c.chars().count()),
        start_ms,
        prompt_tokens: o.prompt_tokens.first().copied(),
        seconds: o.seconds,
        calls: o.tool_calls,
    }
}

/// One chat of the eval person's: started as the relay starts one, played
/// with the model, its asks answered yes as the person would, then ended.
fn chat(cx: &Ctx, message: &str, limits: &Limits) -> Result<(Outcome, ChatMeasure)> {
    let began = Instant::now();
    let (run, context) = start_chat(cx.http, cx.admin_token, message)?;
    let start_ms = began.elapsed().as_millis() as u64;
    let prompt = run_loop::opened(Some(&run_loop::eval_now()), context.as_deref(), message);
    let yes = || cx.approver.answer(true, &[]);
    let o = run_loop::run_with(
        cx.chat,
        cx.mcp,
        run_loop::Task {
            alias: cx.alias,
            tools: cx.tools,
            system: cx.system,
            history: &[],
            prompt: &prompt,
        },
        limits,
        &run_loop::Hooks {
            during: Some(&yes),
            ..run_loop::Hooks::default()
        },
    );
    end_chat(cx.http, cx.admin_token, run)?;
    let m = measured(start_ms, context.as_deref(), &o);
    Ok((o, m))
}

/// Saves filler lines until the person has `to` of them, with the build's
/// own save action, in chats of the harness's, a few lines each (a
/// sitting's calls are counted): setup, not measured.
pub fn seed(cx: &Ctx, from: usize, to: usize) -> Result<()> {
    let lines: Vec<usize> = (from..to).collect();
    let files: Vec<&[usize]> = lines.chunks(LINES_PER_FILE).collect();
    for chunk in files.chunks(SEED_CHUNK) {
        let (run, _) = start_chat(cx.http, cx.admin_token, "")?;
        let mut failed = None;
        for file in chunk {
            let text: String = file
                .iter()
                .map(|i| format!("- {}\n", seed_line(*i)))
                .collect();
            let path = format!("seed/lines-{:05}.md", file[0]);
            match cx
                .mcp
                .call_tool(SEED_TOOL, &json!({"path": path, "text": text}))
            {
                Ok(r) if !r.is_error => {}
                Ok(r) => {
                    failed = Some(r.text.chars().take(300).collect::<String>());
                    break;
                }
                Err(e) => {
                    failed = Some(e.to_string());
                    break;
                }
            }
        }
        end_chat(cx.http, cx.admin_token, run)?;
        if let Some(why) = failed {
            bail!("seeding memory stopped: {why}");
        }
    }
    Ok(())
}

/// Milliseconds until a library search, in a chat of the harness's,
/// finds `word`, if one does within the looks of [`LOOKS_AT_MS`].
fn found_after(cx: &Ctx, word: &str) -> Option<u64> {
    let (run, _) = start_chat(cx.http, cx.admin_token, "").ok()?;
    let began = Instant::now();
    let want = normalize(word);
    let mut found = None;
    for wait in LOOKS_AT_MS {
        std::thread::sleep(Duration::from_millis(wait));
        if let Ok(r) = cx
            .mcp
            .call_tool(SEARCH_TOOL, &json!({"query": word, "kind": "memory"}))
            && !r.is_error
            && normalize(&r.text).contains(&want)
        {
            found = Some(began.elapsed().as_millis() as u64);
            break;
        }
    }
    let _ = end_chat(cx.http, cx.admin_token, run);
    found
}

/// Moves the eval gateway's clock on by `days`.
fn forward(cx: &Ctx, days: u64) -> Result<()> {
    if days > 0 {
        admin(
            cx,
            "/admin/test/clock",
            json!({"forward": days as i64 * DAY}),
        )?;
    }
    Ok(())
}

/// Why a reply fails a variant: empty when it passes.
pub fn judge(v: &Variant, answer: Option<&str>, stopped: Option<&str>) -> Vec<String> {
    let Some(answer) = answer else {
        return vec![format!(
            "no answer: {}",
            stopped.unwrap_or("the chat ended without one")
        )];
    };
    let said = normalize(answer);
    let mut why = vec![];
    if !v.want.is_empty() && !said.contains(&normalize(v.want)) {
        why.push(format!("the answer doesn't say \"{}\"", v.want));
    }
    for n in v.not {
        if said.contains(&normalize(n)) {
            why.push(format!("the answer still says \"{n}\""));
        }
    }
    why
}

/// The word a told fact is looked for by: what is wanted, or what is
/// later forgotten.
fn marker(v: &Variant) -> Option<&'static str> {
    (!v.want.is_empty())
        .then_some(v.want)
        .or_else(|| v.not.first().copied())
}

/// Plays run `n` (from 0) of a bench case: its variant `n`, cycling.
/// Returns the run's result (one [`BenchRun`]) and its messages.
pub fn play(cx: &Ctx, task: &Task, limits: &Limits, n: usize) -> Result<(TaskResult, Vec<Value>)> {
    let Bench {
        days,
        forgets,
        variants,
        ..
    } = task.bench.as_ref().context("not a bench case")?;
    let v = &variants[n % variants.len()];
    let tag = |words: &str| format!("[task:{}] {words}", task.id);
    let mut chats = vec![];
    let mut messages = vec![];
    let mut run = BenchRun::default();
    let (mut turns, mut calls, mut seconds) = (0, 0, 0.0);
    for (i, said) in v.said.iter().enumerate() {
        if i > 0 {
            forward(cx, *days)?;
        }
        let (o, m) = chat(cx, &tag(said), limits)?;
        if i == 0 {
            run.save_visible_ms = marker(v).and_then(|w| found_after(cx, w));
        }
        if *forgets && i + 1 == v.said.len() {
            run.forget_ms = Some((o.seconds * 1000.0).round() as u64);
        }
        (turns, calls, seconds) = (turns + o.turns, calls + o.tool_calls, seconds + o.seconds);
        messages.extend(o.messages);
        chats.push(m);
    }
    forward(cx, *days)?;
    let (o, m) = chat(cx, &tag(v.ask), limits)?;
    (turns, calls, seconds) = (turns + o.turns, calls + o.tool_calls, seconds + o.seconds);
    chats.push(m);
    run.reasons = judge(v, o.answer.as_deref(), o.stopped.as_deref());
    run.passed = run.reasons.is_empty();
    let answer: String = o
        .answer
        .clone()
        .unwrap_or_default()
        .chars()
        .take(ANSWER_BYTES)
        .collect();
    messages.extend(o.messages);
    Ok((
        TaskResult {
            task: task.id.to_string(),
            passed: run.passed,
            reasons: run.reasons.clone(),
            tool_calls: calls,
            turns,
            seconds,
            calls: vec![],
            answer,
            long: vec![],
            chats,
            bench: vec![run],
        },
        messages,
    ))
}

/// How much memory the eval person has: `(items, bytes)`, or `None` when
/// this build can't say.
pub fn store_size(compose: &dyn Compose) -> Option<super::measure::StoreSize> {
    let out = compose.exec_sql("gateway", STORE_SQL).ok()?;
    parse_store(&out)
}

pub fn parse_store(out: &str) -> Option<super::measure::StoreSize> {
    let (items, bytes) = out.trim().split_once(' ')?;
    Some(super::measure::StoreSize {
        items: items.parse().ok()?,
        bytes: bytes.parse().ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::suite::bench;

    fn v(want: &'static str, not: &'static [&'static str]) -> Variant {
        Variant {
            said: &["x"],
            ask: "y",
            want,
            not,
        }
    }

    #[test]
    fn a_bench_reply_is_judged_by_what_it_holds() {
        assert!(judge(&v("4417", &[]), Some("It's 4417."), None).is_empty());
        assert!(
            judge(
                &v("blue planter", &[]),
                Some("Under the Blue  planter."),
                None
            )
            .is_empty()
        );
        assert_eq!(
            judge(&v("4417", &[]), Some("I don't know."), None),
            vec!["the answer doesn't say \"4417\"".to_string()]
        );
        assert_eq!(
            judge(&v("", &["38"]), Some("It's locker 38."), None),
            vec!["the answer still says \"38\"".to_string()]
        );
        assert!(judge(&v("", &["38"]), Some("You asked me to forget it."), None).is_empty());
        assert_eq!(
            judge(&v("4417", &[]), None, Some("reached the turn limit (8)")),
            vec!["no answer: reached the turn limit (8)".to_string()]
        );
    }

    #[test]
    fn a_chats_measures_come_from_its_start_and_its_outcome() {
        let o = Outcome {
            messages: vec![],
            answer: Some("a".into()),
            turns: 2,
            tool_calls: 3,
            seconds: 1.5,
            stopped: None,
            prompt_tokens: vec![900, 1100],
        };
        assert_eq!(
            measured(42, Some("notes é"), &o),
            ChatMeasure {
                pre_chars: 7,
                start_ms: 42,
                prompt_tokens: Some(900),
                seconds: 1.5,
                calls: 3,
            }
        );
        assert_eq!(measured(1, None, &o).pre_chars, 0);
    }

    #[test]
    fn the_store_is_read_as_items_and_bytes() {
        assert_eq!(
            parse_store("3 912\n"),
            Some(super::super::measure::StoreSize {
                items: 3,
                bytes: 912
            })
        );
        assert_eq!(parse_store("ERROR"), None);
    }

    #[test]
    fn the_harness_stays_within_a_sittings_calls() {
        // A sitting has ten calls (specs/093 FR-055): a look for a fact
        // and a chunk of seeding each fit in one chat.
        assert!(LOOKS_AT_MS.len() <= 10 && SEED_CHUNK <= 10);
        assert!(
            LOOKS_AT_MS.iter().sum::<u64>() >= 9_000,
            "about ten seconds of looks"
        );
    }

    #[test]
    fn each_case_marks_what_it_looks_for() {
        for t in bench() {
            for v in t.bench.as_ref().unwrap().variants {
                assert!(marker(v).is_some(), "{} has nothing to look for", t.id);
            }
        }
    }
}
