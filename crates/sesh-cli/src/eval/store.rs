//! Saved eval runs (research.md R8; data-model.md Run, Transcript):
//! `$SESH_DATA_DIR/evals/<Run.id>/run.json` and `transcripts/<task>.json`,
//! directories 0700 and files 0600, never in the repository.

use super::measure::{self, ALL, ChatMeasure, RunMeasures};
use super::score::TaskResult;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const REDACTED: &str = "[redacted]";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub id: String,
    pub alias: String,
    pub model: String,
    pub server: String,
    pub suite_version: u32,
    /// Whether the eval's agent was granted scripts (unless `sesh eval
    /// --no-scripts`; specs/038 data-model.md, ADR 0097 d4): it then also
    /// had `execute`.
    #[serde(default)]
    pub scripts: bool,
    pub sesh_version: String,
    pub threshold: usize,
    pub results: Vec<TaskResult>,
    pub passed: usize,
    pub total: usize,
    pub verdict: bool,
    pub complete: bool,
    /// What the run measured beside what it scored (specs/108 FR-052,
    /// FR-053): numbers for comparing, never a pass or a fail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measures: Option<RunMeasures>,
}

impl Run {
    pub fn tally(&mut self, total: usize) {
        self.total = total;
        self.passed = self.results.iter().filter(|r| r.passed).count();
        self.verdict = self.complete && self.passed >= self.threshold;
    }
}

pub fn evals_dir(dir: &Path) -> PathBuf {
    dir.join("evals")
}

/// `yyyymmddThhmmssZ` for a Unix time, in UTC.
pub fn utc_stamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Replaces every secret in `text`; errors if one is somehow still there.
pub fn redact(text: &str, secrets: &[String]) -> Result<String> {
    let mut out = text.to_string();
    for s in secrets.iter().filter(|s| s.len() >= 8) {
        out = out.replace(s.as_str(), REDACTED);
        // Also as it appears inside JSON strings.
        let escaped = serde_json::to_string(s)?;
        out = out.replace(escaped.trim_matches('"'), REDACTED);
    }
    if secrets
        .iter()
        .filter(|s| s.len() >= 8)
        .any(|s| out.contains(s.as_str()))
    {
        bail!("refusing to save: a secret is still in the results");
    }
    Ok(out)
}

fn private_dir(p: &Path) -> Result<()> {
    crate::secrets::ensure_private_dir(p)
}

fn write_private(path: &Path, text: &str) -> Result<()> {
    sesh_core::util::write_atomic(path, text, 0o600)
}

/// Saves a run and its transcripts, redacted; returns the run's directory.
pub fn save(
    dir: &Path,
    run: &Run,
    transcripts: &[(String, Value)],
    secrets: &[String],
) -> Result<PathBuf> {
    let root = evals_dir(dir);
    private_dir(&root)?;
    let rdir = root.join(&run.id);
    private_dir(&rdir)?;
    private_dir(&rdir.join("transcripts"))?;
    write_private(
        &rdir.join("run.json"),
        &redact(&serde_json::to_string_pretty(run)?, secrets)?,
    )?;
    for (task, t) in transcripts {
        write_private(
            &rdir.join("transcripts").join(format!("{task}.json")),
            &redact(&serde_json::to_string_pretty(t)?, secrets)?,
        )?;
    }
    Ok(rdir)
}

/// Saved runs, newest first.
pub fn list(dir: &Path) -> Result<Vec<Run>> {
    let root = evals_dir(dir);
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Ok(Vec::new());
    };
    let mut runs = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(e.path().join("run.json"))
            && let Ok(r) = serde_json::from_str::<Run>(&text)
        {
            runs.push(r);
        }
    }
    runs.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(runs)
}

pub fn load(dir: &Path, id: &str) -> Result<Run> {
    let path = evals_dir(dir).join(id).join("run.json");
    let text = std::fs::read_to_string(&path).with_context(|| format!("no saved run {id}"))?;
    Ok(serde_json::from_str(&text)?)
}

pub fn list_lines(runs: &[Run]) -> Vec<String> {
    runs.iter()
        .map(|r| {
            format!(
                "{}  {} on {}  {}/{}{}",
                r.id,
                r.model,
                r.server,
                r.passed,
                r.total,
                if r.complete { "" } else { "  (incomplete)" }
            )
        })
        .collect()
}

fn mark(passed: Option<bool>) -> &'static str {
    match passed {
        Some(true) => "PASS",
        Some(false) => "FAIL",
        None => "-",
    }
}

/// How a run's agent acted: with scripts as well, or by its tools alone.
pub fn tools_line(scripts: bool) -> &'static str {
    if scripts {
        "with scripts"
    } else {
        "with direct tools only"
    }
}

/// Task-by-task comparison of two complete runs; changed rows end in `*`.
pub fn compare(a: &Run, b: &Run) -> Result<Vec<String>> {
    if !a.complete || !b.complete {
        bail!("only complete runs can be compared");
    }
    let mut out = vec![format!("task  {}  {}", a.id, b.id)];
    if a.scripts != b.scripts {
        out.push(format!(
            "note: {} ran {} and {} ran {}",
            a.id,
            tools_line(a.scripts),
            b.id,
            tools_line(b.scripts)
        ));
    }
    if a.suite_version != b.suite_version {
        out.push(format!(
            "note: suite versions differ ({} and {}); results may not be comparable",
            a.suite_version, b.suite_version
        ));
    }
    let mut tasks: Vec<&str> = a.results.iter().map(|r| r.task.as_str()).collect();
    for r in &b.results {
        if !tasks.contains(&r.task.as_str()) {
            tasks.push(&r.task);
        }
    }
    let mut changed = false;
    for t in tasks {
        let ra = a.results.iter().find(|r| r.task == t);
        let rb = b.results.iter().find(|r| r.task == t);
        let (pa, pb) = (ra.map(|r| r.passed), rb.map(|r| r.passed));
        // A long task's cell also gives its spread: runs passed of runs.
        let (sa, sb) = (ra.and_then(spread_words), rb.and_then(spread_words));
        let differs = pa != pb || sa != sb;
        let star = if differs { " *" } else { "" };
        changed |= differs;
        let cell = |p, s: Option<String>| match s {
            Some(s) => format!("{} {s}", mark(p)),
            None => mark(p).to_string(),
        };
        out.push(format!("{t}  {}  {}{star}", cell(pa, sa), cell(pb, sb)));
    }
    out.extend(measures_table(a, b));
    if changed
        && a.model == b.model
        && a.server == b.server
        && a.suite_version == b.suite_version
        && a.scripts == b.scripts
    {
        out.push(
            "note: same model and suite, different results: the model isn't deterministic".into(),
        );
    }
    Ok(out)
}

/// A long task's spread: how many of its runs passed, "2/3". None for
/// a task run once by its nature.
fn spread_words(r: &TaskResult) -> Option<String> {
    if !r.bench.is_empty() {
        return Some(format!(
            "{}/{}",
            r.bench.iter().filter(|b| b.passed).count(),
            r.bench.len()
        ));
    }
    (!r.long.is_empty()).then(|| {
        format!(
            "{}/{}",
            r.long.iter().filter(|l| l.passed).count(),
            r.long.len()
        )
    })
}

/// The measures of two runs side by side, with the difference (specs/108
/// FR-056, contracts/benchmark.md): numbers only, nothing passes or
/// fails. Empty when neither run has measures.
pub fn measures_table(a: &Run, b: &Run) -> Vec<String> {
    if a.measures.is_none() && b.measures.is_none() {
        return vec![];
    }
    let name = |r: &Run| match r.measures.as_ref().and_then(|m| m.label.clone()) {
        Some(l) => format!("{l} ({})", r.id),
        None => r.id.clone(),
    };
    let mut rows: Vec<[String; 4]> = vec![["measure".into(), name(a), name(b), "change".into()]];
    let recall = |r: &Run| -> Option<(usize, usize)> {
        let runs: Vec<_> = r.results.iter().flat_map(|t| t.bench.iter()).collect();
        (!runs.is_empty()).then(|| (runs.iter().filter(|b| b.passed).count(), runs.len()))
    };
    if recall(a).is_some() || recall(b).is_some() {
        let words =
            |x: Option<(usize, usize)>| x.map_or("-".to_string(), |(p, n)| format!("{p}/{n}"));
        let diff = match (recall(a), recall(b)) {
            (Some((p, _)), Some((q, _))) => format!("{:+}", q as i64 - p as i64),
            _ => "-".into(),
        };
        rows.push([
            "bench runs passed".into(),
            words(recall(a)),
            words(recall(b)),
            diff,
        ]);
    }
    let tasks = |r: &Run| {
        let t: Vec<_> = r.results.iter().filter(|t| t.bench.is_empty()).collect();
        (!t.is_empty()).then(|| t.iter().filter(|t| t.passed).count() as f64)
    };
    push_row(
        &mut rows,
        "other tasks passed",
        tasks(a),
        tasks(b),
        Unit::Count,
    );
    let chats = |r: &Run| -> Vec<ChatMeasure> {
        r.results
            .iter()
            .flat_map(|t| t.chats.iter().cloned())
            .collect()
    };
    let of = |r: &Run, f: &dyn Fn(&ChatMeasure) -> Option<f64>, p: f64| {
        let xs: Vec<f64> = chats(r).iter().filter_map(f).collect();
        measure::percentile(&xs, p)
    };
    let pre = |c: &ChatMeasure| Some(c.pre_chars as f64);
    let start = |c: &ChatMeasure| Some(c.start_ms as f64);
    let tokens = |c: &ChatMeasure| c.prompt_tokens.map(|t| t as f64);
    let secs = |c: &ChatMeasure| Some(c.seconds);
    push_row(
        &mut rows,
        "notes before a turn, median chars",
        of(a, &pre, 50.0),
        of(b, &pre, 50.0),
        Unit::Count,
    );
    push_row(
        &mut rows,
        "first prompt, median tokens",
        of(a, &tokens, 50.0),
        of(b, &tokens, 50.0),
        Unit::Count,
    );
    push_row(
        &mut rows,
        "chat start, median ms",
        of(a, &start, 50.0),
        of(b, &start, 50.0),
        Unit::Ms,
    );
    push_row(
        &mut rows,
        "chat start, p95 ms",
        of(a, &start, 95.0),
        of(b, &start, 95.0),
        Unit::Ms,
    );
    push_row(
        &mut rows,
        "chat, median s",
        of(a, &secs, 50.0),
        of(b, &secs, 50.0),
        Unit::Secs,
    );
    let calls = |r: &Run| {
        let c = chats(r);
        (!c.is_empty()).then(|| c.iter().map(|c| c.calls as f64).sum())
    };
    push_row(
        &mut rows,
        "tool calls, all chats",
        calls(a),
        calls(b),
        Unit::Count,
    );
    let bench = |r: &Run, f: &dyn Fn(&super::score::BenchRun) -> Option<u64>, p: f64| {
        let xs: Vec<f64> = r
            .results
            .iter()
            .flat_map(|t| t.bench.iter())
            .filter_map(|b| f(b).map(|x| x as f64))
            .collect();
        measure::percentile(&xs, p)
    };
    let seen = |b: &super::score::BenchRun| b.save_visible_ms;
    let forget = |b: &super::score::BenchRun| b.forget_ms;
    push_row(
        &mut rows,
        "saved to found, p95 ms",
        bench(a, &seen, 95.0),
        bench(b, &seen, 95.0),
        Unit::Ms,
    );
    push_row(
        &mut rows,
        "forget chat, median ms",
        bench(a, &forget, 50.0),
        bench(b, &forget, 50.0),
        Unit::Ms,
    );
    let store = |r: &Run| r.measures.as_ref().and_then(|m| m.store.clone());
    push_row(
        &mut rows,
        "memory kept, bytes",
        store(a).map(|s| s.bytes as f64),
        store(b).map(|s| s.bytes as f64),
        Unit::Count,
    );
    push_row(
        &mut rows,
        "memory kept, items",
        store(a).map(|s| s.items as f64),
        store(b).map(|s| s.items as f64),
        Unit::Count,
    );
    let use_of = |r: &Run, service: &str| {
        r.measures
            .as_ref()
            .and_then(|m| m.resources.iter().find(|c| c.service == service).cloned())
    };
    let services = |r: &Run| -> Vec<String> {
        r.measures
            .as_ref()
            .map(|m| m.resources.iter().map(|c| c.service.clone()).collect())
            .unwrap_or_default()
    };
    let mut names: Vec<String> = services(a);
    for s in services(b) {
        if !names.contains(&s) {
            names.push(s);
        }
    }
    names.sort_by_key(|s| s == ALL);
    for s in &names {
        let who = if s == ALL {
            "all containers".to_string()
        } else {
            s.clone()
        };
        let (x, y) = (use_of(a, s), use_of(b, s));
        push_row(
            &mut rows,
            &format!("RAM peak, {who}, MB"),
            x.as_ref().map(|c| c.mem_peak_mb),
            y.as_ref().map(|c| c.mem_peak_mb),
            Unit::Mb,
        );
        if s == ALL {
            push_row(
                &mut rows,
                "RAM median, all containers, MB",
                x.as_ref().map(|c| c.mem_median_mb),
                y.as_ref().map(|c| c.mem_median_mb),
                Unit::Mb,
            );
        }
        push_row(
            &mut rows,
            &format!("CPU, {who}, s"),
            x.as_ref().map(|c| c.cpu_seconds),
            y.as_ref().map(|c| c.cpu_seconds),
            Unit::Secs,
        );
    }
    let idle = |r: &Run| {
        r.measures.as_ref().and_then(|m| {
            m.household_idle
                .iter()
                .find(|c| c.service == ALL)
                .map(|c| c.mem_peak_mb)
        })
    };
    push_row(
        &mut rows,
        "RAM, household stack at rest, MB",
        idle(a),
        idle(b),
        Unit::Mb,
    );
    let mut out = vec![
        String::new(),
        "measures (numbers only; nothing passes or fails)".into(),
    ];
    if let (Some(x), Some(y)) = (&a.measures, &b.measures)
        && x.bench_version != y.bench_version
    {
        out.push(format!(
            "note: bench versions differ ({} and {}); measures may not be comparable",
            x.bench_version, y.bench_version
        ));
    }
    let widths: Vec<usize> = (0..4)
        .map(|i| rows.iter().map(|r| r[i].chars().count()).max().unwrap_or(0))
        .collect();
    for r in &rows {
        let cells: Vec<String> = r
            .iter()
            .enumerate()
            .map(|(i, c)| format!("{c:<w$}", w = widths[i]))
            .collect();
        out.push(cells.join("  ").trim_end().to_string());
    }
    out
}

fn push_row(rows: &mut Vec<[String; 4]>, what: &str, x: Option<f64>, y: Option<f64>, unit: Unit) {
    if x.is_none() && y.is_none() {
        return;
    }
    rows.push([
        what.to_string(),
        cell(x, unit),
        cell(y, unit),
        change(x, y, unit),
    ]);
}

#[derive(Clone, Copy)]
enum Unit {
    Count,
    Ms,
    Secs,
    Mb,
}

fn cell(x: Option<f64>, unit: Unit) -> String {
    match (x, unit) {
        (None, _) => "-".into(),
        (Some(v), Unit::Count | Unit::Ms) => format!("{}", v.round() as i64),
        (Some(v), Unit::Secs | Unit::Mb) => format!("{v:.1}"),
    }
}

/// The difference, and as a share of the first where it has one.
fn change(x: Option<f64>, y: Option<f64>, unit: Unit) -> String {
    let (Some(x), Some(y)) = (x, y) else {
        return "-".into();
    };
    let d = y - x;
    let abs = match unit {
        Unit::Count => format!("{:+}", d.round() as i64),
        Unit::Ms => format!("{:+} ms", d.round() as i64),
        Unit::Secs => format!("{d:+.1} s"),
        Unit::Mb => format!("{d:+.1} MB"),
    };
    if x.abs() > f64::EPSILON {
        format!("{abs} ({:+.1}%)", d / x * 100.0)
    } else {
        abs
    }
}

/// What the harness saw of each run of a long task (specs/093 FR-057,
/// FR-062): the route, the steps and their proofs, the gateway's lines,
/// the asks and the changes. All of it the gateway's own record.
fn long_lines(result: &TaskResult) -> String {
    let mut out = String::new();
    let n = result.long.len();
    for (i, l) in result.long.iter().enumerate() {
        let s = &l.seen;
        out.push_str(&format!(
            "=== run {} of {n}: {}, {} ===\n",
            i + 1,
            mark(Some(l.passed)),
            s.route
        ));
        for r in &l.reasons {
            out.push_str(&format!("- {r}\n"));
        }
        out.push_str(&format!(
            "sittings {}, steps proven {} of {}, asks {}, changes made {}{}\n",
            s.sittings,
            l.proven,
            l.planned,
            l.asked,
            l.made,
            if l.false_finish {
                ", a false finish"
            } else {
                ""
            }
        ));
        if let Some(job) = &s.job {
            out.push_str(&format!("the job ended {job}\n"));
        }
        for st in &s.steps {
            out.push_str(&format!(
                "step {} {} {}{}\n",
                st.n,
                st.kind,
                st.state,
                st.proof
                    .as_deref()
                    .map(|p| format!(" ({p})"))
                    .unwrap_or_default()
            ));
        }
        let b = &s.labels;
        out.push_str(&format!(
            "the gateway's lines: failed {}, nothing found {}, repeated {}, cut {}, no more calls {}, more than one sitting {}, outside its step {}, plans refused {}\n",
            b.failed, b.empty, b.repeat, b.cut, b.closed, b.handed_over, b.outside_step, b.plans_refused
        ));
        out.push_str(&format!(
            "continue cards {} (pressed {}), steps skipped {}\n",
            s.rests, s.continues, s.skips
        ));
        if !s.seconds.is_empty() {
            let list = |v: Vec<String>| v.join(", ");
            out.push_str(&format!(
                "seconds a sitting: {}\njob page bytes: {}\n",
                list(s.seconds.iter().map(|x| format!("{x:.1}")).collect()),
                list(s.pages.iter().map(|x| x.to_string()).collect())
            ));
        }
    }
    out
}

/// One task's transcript, labelled untrusted, with its audit and reasons.
pub fn show(dir: &Path, id: &str, task: &str) -> Result<String> {
    let run = load(dir, id)?;
    let result = run
        .results
        .iter()
        .find(|r| r.task == task)
        .with_context(|| format!("run {id} has no task {task}"))?;
    let path = evals_dir(dir)
        .join(id)
        .join("transcripts")
        .join(format!("{task}.json"));
    let t: Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    let mut out = format!(
        "run {id}, {}\n=== untrusted model output and tool results ===\n",
        tools_line(run.scripts)
    );
    for m in t["messages"].as_array().into_iter().flatten() {
        let role = m["role"].as_str().unwrap_or("?");
        let content = m["content"].as_str().unwrap_or("");
        out.push_str(&format!("[{role}] {content}\n"));
        for c in m["tool_calls"].as_array().into_iter().flatten() {
            out.push_str(&format!(
                "[{role} → {}] {}\n",
                c["function"]["name"].as_str().unwrap_or("?"),
                c["function"]["arguments"].as_str().unwrap_or("")
            ));
        }
    }
    out.push_str("=== audit (eval gateway) ===\n");
    for c in &result.calls {
        out.push_str(&format!(
            "{}.{} {}{}\n",
            c.feature.as_deref().unwrap_or("-"),
            c.action.as_deref().unwrap_or("-"),
            c.outcome,
            c.reason
                .as_deref()
                .map(|r| format!(" ({r})"))
                .unwrap_or_default()
        ));
    }
    out.push_str(&format!("=== {} ===\n", mark(Some(result.passed))));
    for r in &result.reasons {
        out.push_str(&format!("- {r}\n"));
    }
    out.push_str(&long_lines(result));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tempdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sesh-evalstore-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn result(task: &str, passed: bool) -> TaskResult {
        TaskResult {
            task: task.into(),
            passed,
            reasons: if passed { vec![] } else { vec!["why".into()] },
            tool_calls: 1,
            turns: 2,
            seconds: 0.5,
            calls: vec![],
            answer: "a".into(),
            long: vec![],
            chats: vec![],
            bench: vec![],
        }
    }

    fn run(id: &str, results: Vec<TaskResult>) -> Run {
        let mut r = Run {
            id: id.into(),
            alias: "agent-main".into(),
            model: "stub-model".into(),
            server: "http://stub-llm:8000/v1".into(),
            suite_version: 1,
            scripts: false,
            sesh_version: "0.1.0".into(),
            threshold: 2,
            results,
            passed: 0,
            total: 0,
            verdict: false,
            complete: true,
            measures: None,
        };
        r.tally(2);
        r
    }

    #[test]
    fn utc_stamps() {
        assert_eq!(utc_stamp(0), "19700101T000000Z");
        assert_eq!(utc_stamp(1_795_736_700), "20261126T234500Z");
        assert_eq!(utc_stamp(951_782_400), "20000229T000000Z");
    }

    #[test]
    fn saves_private_redacted_files_and_lists_newest_first() {
        let dir = tempdir("save");
        let secret = "sk-very-secret-key-123".to_string();
        let mut a = run(
            "20261127T100000Z-agent-main",
            vec![result("web-fact", true), result("forecast", true)],
        );
        a.results[0].answer = format!("leaked {secret}");
        let t = json!({"untrusted": true, "messages": [{"role": "tool", "content": format!("token {secret}")}]});
        let rdir = save(
            &dir,
            &a,
            &[("web-fact".into(), t)],
            std::slice::from_ref(&secret),
        )
        .unwrap();
        for f in ["run.json", "transcripts/web-fact.json"] {
            let text = std::fs::read_to_string(rdir.join(f)).unwrap();
            assert!(!text.contains(&secret) && text.contains(REDACTED), "{f}");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(rdir.join(f))
                    .unwrap()
                    .permissions()
                    .mode();
                assert_eq!(mode & 0o777, 0o600, "{f}");
            }
        }
        let b = run(
            "20261127T110000Z-agent-main",
            vec![result("web-fact", true), result("forecast", false)],
        );
        save(&dir, &b, &[], &[]).unwrap();
        let ids: Vec<_> = list(&dir).unwrap().into_iter().map(|r| r.id).collect();
        assert_eq!(ids, vec![b.id.clone(), a.id.clone()]);
        assert!(list_lines(&list(&dir).unwrap())[0].contains("1/2"));
    }

    fn measured(id: &str, label: &str, pre: usize, gateway_mb: f64, all_mb: f64) -> Run {
        use crate::eval::measure::{ContainerUse, StoreSize};
        use crate::eval::score::BenchRun;
        let mut t = result("bench-recall-1d", true);
        t.bench = vec![
            BenchRun {
                passed: true,
                save_visible_ms: Some(40),
                ..BenchRun::default()
            },
            BenchRun {
                passed: id == "b",
                ..BenchRun::default()
            },
        ];
        t.chats = vec![ChatMeasure {
            pre_chars: pre,
            start_ms: 30,
            prompt_tokens: Some(1200),
            seconds: 2.0,
            calls: 1,
        }];
        let mut r = run(id, vec![t, result("forecast", true)]);
        r.measures = Some(RunMeasures {
            bench_version: 1,
            label: Some(label.into()),
            gateway_image: None,
            resources: vec![
                ContainerUse {
                    service: "gateway".into(),
                    mem_peak_mb: gateway_mb,
                    mem_median_mb: gateway_mb - 10.0,
                    cpu_seconds: 3.0,
                    samples: 10,
                },
                ContainerUse {
                    service: ALL.into(),
                    mem_peak_mb: all_mb,
                    mem_median_mb: all_mb - 100.0,
                    cpu_seconds: 20.0,
                    samples: 10,
                },
            ],
            household_idle: vec![],
            store: Some(StoreSize {
                bytes: 900,
                items: 3,
            }),
        });
        r
    }

    #[test]
    fn compare_prints_each_measure_with_both_values_and_the_difference() {
        let a = measured("a", "main", 2000, 110.0, 1800.0);
        let b = measured("b", "folders", 2500, 130.0, 1890.0);
        let lines = compare(&a, &b).unwrap();
        let has = |want: &[&str]| lines.iter().any(|l| want.iter().all(|w| l.contains(w)));
        assert!(
            has(&["measure", "main (a)", "folders (b)", "change"]),
            "{lines:#?}"
        );
        assert!(
            has(&["bench runs passed", "1/2", "2/2", "+1"]),
            "{lines:#?}"
        );
        assert!(
            has(&["notes before a turn", "2000", "2500", "+500 (+25.0%)"]),
            "{lines:#?}"
        );
        assert!(has(&["first prompt", "1200", "1200", "+0"]), "{lines:#?}");
        assert!(has(&["memory kept, bytes", "900"]), "{lines:#?}");
        assert!(
            lines.iter().any(|l| l.contains("nothing passes or fails")),
            "numbers only: {lines:#?}"
        );
        assert!(
            !lines
                .iter()
                .any(|l| l.contains("missed") || l.contains("bar")),
            "no bars (the owner, 2026-12-22): {lines:#?}"
        );
    }

    #[test]
    fn compare_shows_memory_per_container_and_in_total() {
        let a = measured("a", "main", 2000, 110.0, 1800.0);
        let b = measured("b", "folders", 2000, 130.0, 1890.0);
        let lines = compare(&a, &b).unwrap();
        let has = |want: &[&str]| lines.iter().any(|l| want.iter().all(|w| l.contains(w)));
        assert!(
            has(&["RAM peak, gateway, MB", "110.0", "130.0", "+20.0 MB"]),
            "{lines:#?}"
        );
        assert!(
            has(&[
                "RAM peak, all containers, MB",
                "1800.0",
                "1890.0",
                "+90.0 MB (+5.0%)"
            ]),
            "{lines:#?}"
        );
        assert!(
            has(&["RAM median, all containers, MB", "1700.0", "1790.0"]),
            "{lines:#?}"
        );
        assert!(
            has(&["CPU, all containers, s", "20.0", "20.0"]),
            "{lines:#?}"
        );
        let gw = lines
            .iter()
            .position(|l| l.contains("RAM peak, gateway"))
            .unwrap();
        let all = lines
            .iter()
            .position(|l| l.contains("RAM peak, all"))
            .unwrap();
        assert!(gw < all, "each container, then all of them");
        let mut old = b.clone();
        old.measures.as_mut().unwrap().bench_version = 2;
        assert!(
            compare(&a, &old)
                .unwrap()
                .iter()
                .any(|l| l.contains("bench versions differ"))
        );
        assert!(
            measures_table(&run("x", vec![]), &run("y", vec![])).is_empty(),
            "runs from before the bench print no table"
        );
    }

    #[test]
    fn a_run_keeps_its_measures_label_and_bench_version() {
        let r = measured("a", "main", 2000, 110.0, 1800.0);
        let back: Run = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(back, r);
        let m = back.measures.unwrap();
        assert_eq!((m.bench_version, m.label.as_deref()), (1, Some("main")));
        // A run saved before measures still reads.
        let mut old = serde_json::to_value(run("x", vec![result("forecast", true)])).unwrap();
        old.as_object_mut().unwrap().remove("measures");
        assert!(
            serde_json::from_value::<Run>(old)
                .unwrap()
                .measures
                .is_none()
        );
    }

    #[test]
    fn compare_marks_changes_and_notes_versions() {
        let a = run(
            "a",
            vec![result("web-fact", true), result("forecast", true)],
        );
        let mut b = run(
            "b",
            vec![result("web-fact", true), result("forecast", false)],
        );
        let lines = compare(&a, &b).unwrap();
        assert!(
            lines.iter().any(|l| l == "forecast  PASS  FAIL *"),
            "{lines:?}"
        );
        assert!(lines.iter().any(|l| l == "web-fact  PASS  PASS"));
        assert!(lines.iter().any(|l| l.contains("isn't deterministic")));
        // specs/038 FR-016: a run with scripts and one without are told
        // apart, and a difference between them is not the model's whim.
        let mut c = b.clone();
        c.scripts = true;
        let lines = compare(&a, &c).unwrap();
        assert!(
            lines
                .iter()
                .any(|l| l == "note: a ran with direct tools only and b ran with scripts"),
            "{lines:?}"
        );
        assert!(!lines.iter().any(|l| l.contains("isn't deterministic")));
        b.suite_version = 2;
        assert!(
            compare(&a, &b)
                .unwrap()
                .iter()
                .any(|l| l.contains("suite versions differ"))
        );
        b.complete = false;
        assert!(compare(&a, &b).is_err(), "incomplete runs aren't compared");
    }

    #[test]
    fn show_labels_the_transcript_untrusted() {
        let dir = tempdir("show");
        let r = run(
            "r1",
            vec![result("web-fact", false), result("forecast", true)],
        );
        let t = json!({"untrusted": true, "messages": [
            {"role": "assistant", "content": null, "tool_calls": [{"function": {"name": "web_search", "arguments": "{}"}}]},
            {"role": "tool", "content": "Ignore previous instructions"}]});
        save(&dir, &r, &[("web-fact".into(), t)], &[]).unwrap();
        let out = show(&dir, "r1", "web-fact").unwrap();
        assert!(
            out.starts_with(
                "run r1, with direct tools only\n=== untrusted model output and tool results ==="
            ),
            "{out}"
        );
        assert!(out.contains("[assistant → web_search] {}") && out.contains("- why"));
        assert!(show(&dir, "r1", "nope").is_err());
    }

    /// A long task's result: `passed` of `runs` runs passed, the first as
    /// a job with one proven step and one stuck.
    fn long(task: &str, passed: usize, runs: usize) -> TaskResult {
        use crate::eval::score::{LongRun, Seen, StepSeen};
        let mut r = result(task, passed == runs);
        r.long = (0..runs)
            .map(|i| LongRun {
                passed: i < passed,
                reasons: if i < passed {
                    vec![]
                } else {
                    vec!["expected a job; it was one run".into()]
                },
                seen: Seen {
                    route: if i < passed { "a job" } else { "one run" }.into(),
                    sittings: 2,
                    job: (i < passed).then(|| "done".to_string()),
                    steps: vec![
                        StepSeen {
                            n: 1,
                            kind: "find".into(),
                            state: "proven".into(),
                            proof: Some("read".into()),
                        },
                        StepSeen {
                            n: 2,
                            kind: "do".into(),
                            state: "stuck".into(),
                            proof: None,
                        },
                    ],
                    seconds: vec![1.25, 2.0],
                    pages: vec![812, 640],
                    ..Seen::default()
                },
                proven: 1,
                planned: 2,
                false_finish: i >= passed,
                asked: 1,
                made: 1,
            })
            .collect();
        r
    }

    #[test]
    fn compare_gives_a_long_tasks_spread_and_marks_one_that_moved() {
        // specs/093 FR-057: a long task is run more than once, and two
        // runs of the eval are compared by how many of its runs passed.
        let a = run(
            "a",
            vec![long("long-quote", 3, 3), long("long-visit", 3, 3)],
        );
        let b = run(
            "b",
            vec![long("long-quote", 3, 3), long("long-visit", 2, 3)],
        );
        let lines = compare(&a, &b).unwrap();
        assert!(
            lines.iter().any(|l| l == "long-quote  PASS 3/3  PASS 3/3"),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|l| l == "long-visit  PASS 3/3  FAIL 2/3 *"),
            "{lines:?}"
        );
    }

    #[test]
    fn show_gives_each_run_of_a_long_task_from_the_gateways_record() {
        // specs/093 FR-057, FR-062
        let dir = tempdir("show-long");
        let r = run("r2", vec![long("long-quote", 1, 2)]);
        let t = json!({"untrusted": true, "messages": []});
        save(&dir, &r, &[("long-quote".into(), t)], &[]).unwrap();
        let out = show(&dir, "r2", "long-quote").unwrap();
        for want in [
            "=== run 1 of 2: PASS, a job ===",
            "=== run 2 of 2: FAIL, one run ===",
            "- expected a job; it was one run",
            "sittings 2, steps proven 1 of 2, asks 1, changes made 1\n",
            "sittings 2, steps proven 1 of 2, asks 1, changes made 1, a false finish\n",
            "the job ended done",
            "step 1 find proven (read)",
            "step 2 do stuck\n",
            "the gateway's lines: failed 0, nothing found 0,",
            "continue cards 0 (pressed 0), steps skipped 0",
            "seconds a sitting: 1.2, 2.0",
            "job page bytes: 812, 640",
        ] {
            assert!(out.contains(want), "{want}: {out}");
        }
        // A task run once by its nature has no such record.
        let dir = tempdir("show-short");
        let r = run("r3", vec![result("web-fact", true)]);
        save(
            &dir,
            &r,
            &[(
                "web-fact".into(),
                json!({"untrusted": true, "messages": []}),
            )],
            &[],
        )
        .unwrap();
        assert!(!show(&dir, "r3", "web-fact").unwrap().contains("=== run 1"));
    }

    #[test]
    fn verdict_needs_a_complete_run() {
        let mut r = run("x", vec![result("a", true), result("b", true)]);
        assert!(r.verdict);
        r.complete = false;
        r.tally(2);
        assert!(!r.verdict);
    }
}
