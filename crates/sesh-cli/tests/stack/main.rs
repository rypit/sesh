//! The stack tier (ADR 0043 d23): what only a real stack proves. Each
//! test is one group: one start of a stack configuration and the steps
//! run on it. A configuration with more steps than about five minutes
//! holds is split at a seam into groups that each start it, run in CI
//! side by side (ADR 0043 d35: a pull request waits for the longest). A
//! step names its lines (`Stack::step`, and each assertion's message), so
//! a failure names the guarantee it broke. What a lower tier proves
//! (kernel, conformance, feature, CLI) is not repeated here.
//!
//! | Test | Start | Checks | Its test step in CI (a pull request) |
//! |---|---|---|---|
//! | `household_stack` | stub mode with its relaxations, two people with runtimes (one agent granted scripts), a browser | signing in through a first link, each person reaching only their own agent, chat, card and file through the chat app's API (specs/123), the chat app's page and stylesheet, one chat end to end, the executor and runtime, the router, the file corpus sent in the chat app and read by the converter (specs/106) | 12 min |
//! | `household_work_stack` | the same | a file sent in the chat, a document kept and read by the converter, a background run's post into the owner's main chat, two schedules of one agent in progress at once in its runtime (specs/117), a job from its plan to its Final Review, its plan saved as a skill and begun again by a schedule, a login through the secret store, agent text, an agent's name and home; its share of the rotations | 11 min |
//! | `strict_stack` | `SESH_STUB_STRICT=1`: the household's protections | no relaxation and no test-only route or feature; every network path, Postgres login and Redis; its share of the rotations | 4.5 min |
//! | `strict_ports_stack` | the same | no relaxation; ports and the doctor's failures; one eval run beside it, through the household's router | 4.5 min |
//! | `lifecycle_stack` | stub mode, two people | `sesh up` setting up and changing a model, an owner unlinked, an agent removed, `sesh down` | 4 min |
//! | `secret_store_stack` | stub mode, one person's login | the secret store's and the admin's secrets rotated with a login kept, then the store rebuilt | 3 min |
//! | `restore_stack` | stub mode, one person's things | backup, wipe and restore (a second start) | 6.5 min |
//! | `inference_stack` | `SESH_INFERENCE_STACK=all`: real tiny models | the router's aliases on real models, the model channel, search and memory on a real embedding model, one turn on a real chat model, a change of embedding model | 4.5 min |
//! | `inference_rotations_stack` | the same | its share of the rotations, on real models | 4.5 min |
//! | `eval_stack` | no household: `sesh eval` with `SESH_EVAL_ROUTER=own`, the eval project's own LiteLLM in front of the stub (ADR 0043 d34) | two passing runs alike, one with direct tools and one with scripts, an interrupted run, the eval executor's reach; each long case three times a run | 9 min |
//! | `eval_failing_stack` | the same | a passing run, then a failing one, each task failing for its reason; the saved files | 7.5 min |
//! | `browser_chrome_stack` | no stack: the browser image alone | the gateway's browser seam, and the image's start, on real Chromium | 0.5 min |
//!
//! Each job spends about 3 minutes before its test (the runner, the
//! images job it waits for, the downloads), so the longest group sets a
//! pull request's wall time, about 17 minutes. A start (`sesh up` on a
//! fresh data directory, images present) took 60-105 s in CI; most of
//! each group is its steps. Rotations take 7-45 s each, as `sesh secret
//! rotate` recreates each secret's readers, so by default (and on a pull
//! request) a group rotates only the first secret of each way of
//! applying a value (`Stack::rotate_each`, `short_set`);
//! `SESH_STACK_ROTATIONS=all` rotates all 31, as CI does on pushes to
//! main and on manual runs (`gh workflow run ci.yml --ref <branch>`,
//! beside a pull request's own run).
//!
//! They need Docker and the dev images, and are ignored by default:
//!
//!     make images
//!     make stack-test STACK_TESTS=household_stack
//!
//! For a developer's loop, `SESH_STACK_KEEP=1` leaves the stack running
//! when the test ends and `SESH_STACK_DIR=<dir>` reuses it: each group's
//! setup is idempotent, so the next run skips straight to its steps
//! (which may not all be repeatable).

// The network layout, shared with the CLI.
pub(crate) use sesh_core::layout;

pub(crate) use serde_json::{Value, json};
pub(crate) use std::path::{Path, PathBuf};
pub(crate) use std::process::{Command, Output};
pub(crate) use std::time::Duration;

mod browser;
mod eval;
mod files_corpus;
mod household;
mod inference;
mod lifecycle;
mod strict;
mod support;

pub(crate) use support::*;

/// The stack tests' sources, for the guards below.
const SOURCES: &[&str] = &[
    include_str!("household.rs"),
    include_str!("files_corpus.rs"),
    include_str!("strict.rs"),
    include_str!("lifecycle.rs"),
    include_str!("inference.rs"),
    include_str!("browser.rs"),
    include_str!("eval.rs"),
    include_str!("support.rs"),
];

/// The real-browser test the stack tier runs (`browser_chrome_stack`).
const BROWSER_CHROME: &str = include_str!("../../../features/browser/tests/browser_chrome.rs");

/// The ledger's files, read for its `stack` lines.
const LEDGER: &[&str] = &[
    include_str!("../../../../specs/037-features-and-core/ledger/approval.md"),
    include_str!("../../../../specs/037-features-and-core/ledger/cards-files.md"),
    include_str!("../../../../specs/037-features-and-core/ledger/egress-other.md"),
    include_str!("../../../../specs/037-features-and-core/ledger/isolation.md"),
    include_str!("../../../../specs/037-features-and-core/ledger/operator.md"),
    include_str!("../../../../specs/037-features-and-core/ledger/runs-index-model.md"),
    include_str!("../../../../specs/037-features-and-core/ledger/secrets-audit.md"),
    include_str!("../../../../specs/037-features-and-core/ledger/untrusted-content.md"),
];

/// Where each ledger line names its check (ADR 0043 d22).
const CHECKS: &str = include_str!("../../../../specs/037-features-and-core/ledger/checks.md");

/// Stack lines no stack test checks, each with why (ledger/checks.md
/// says the same). Each is for the owner to confirm.
///
/// specs/123 (ADR 0117): these were the chat sesh replaced checking its
/// own keys, pins and settings; sesh's own chat app has none of them, so
/// nothing is left to check on a stack. The ledger's lines wait for the
/// spec's update through speckit.
const NOT_ON_A_STACK: &[(&str, &str)] = &[
    (
        "L-SEC-035",
        "specs/123: there are no per-person chat keys; the chat app signs a person in by a first link and its cookie",
    ),
    (
        "L-OPS-051",
        "specs/123: `sesh up` issues no chat key; nothing is left to keep or replace",
    ),
    (
        "L-ISO-031",
        "specs/123: there is no chat key whose routes could be limited",
    ),
    (
        "L-EGR-048",
        "specs/123: there is no per-person API key on another service",
    ),
    (
        "L-EGR-041",
        "specs/123: the chat app has no ways out of its own to pin off; its server only serves the page and forwards /api",
    ),
    (
        "L-EGR-042",
        "specs/123: the chat app makes no model entries; it offers a person's own agents only",
    ),
    (
        "L-EGR-043",
        "specs/123: the chat app has no memory feature of its own; memory is the gateway's",
    ),
    (
        "L-OPS-049",
        "specs/123: the doctor's check of the replaced chat's settings is gone; `chat-app` and `app-origins` replace it",
    ),
];

/// The `stack` job's matrix entries in the CI workflow: the list under
/// `matrix:` → `tests:`, read until the indentation ends.
fn ci_matrix(ci: &str) -> Vec<String> {
    let mut out = vec![];
    let mut lines = ci.lines().skip_while(|l| l.trim() != "matrix:");
    let mut indent = None;
    for l in lines.by_ref().skip(1) {
        let t = l.trim_start();
        if t == "tests:" {
            indent = Some(l.len() - t.len());
            continue;
        }
        let Some(i) = indent else { continue };
        let here = l.len() - t.len();
        if t.is_empty() {
            continue;
        }
        if here <= i {
            break;
        }
        if let Some(name) = t.strip_prefix("- ") {
            out.push(name.trim().trim_matches(['"', '\'']).to_string());
        }
    }
    out
}

/// The stack tests' names: `pub(crate) fn <name>_stack() {`.
fn stack_tests() -> Vec<&'static str> {
    SOURCES
        .iter()
        .flat_map(|s| s.lines())
        .filter_map(|l| l.strip_prefix("pub(crate) fn "))
        .filter_map(|l| l.strip_suffix("() {"))
        .filter(|n| n.ends_with("_stack"))
        .collect()
}

/// CI runs every stack test (`.github/workflows/ci.yml`, the `stack`
/// matrix: an entry is one test, or a few run one after the other); a
/// stack test missing from it would never run.
#[test]
fn every_stack_test_has_a_ci_job() {
    let entries = ci_matrix(include_str!("../../../../.github/workflows/ci.yml"));
    let jobs: Vec<&str> = entries.iter().flat_map(|e| e.split_whitespace()).collect();
    let tests = stack_tests();
    assert!(tests.len() >= 2, "{tests:?}");
    for t in &tests {
        assert_eq!(
            jobs.iter().filter(|j| j == &t).count(),
            1,
            "{t} must be in exactly one CI job of the stack matrix"
        );
    }
    for j in &jobs {
        assert!(tests.contains(j), "CI runs {j}, which isn't a stack test");
    }
    // `make stack-test` filters by substring: each name must pick one test.
    for t in &tests {
        let hits = tests.iter().filter(|o| o.contains(t)).count();
        assert_eq!(hits, 1, "{t} is part of another stack test's name");
    }
}

/// One job a group (ADR 0043 d35). A pull request waits for the longest
/// group, so a long one is split into two starts; but each job pays its
/// runner's setup (about three minutes: the toolchain, the images,
/// Docker's networks) and a start, and the account runs at most 20 jobs
/// at once, with a run's other jobs (and a push's run beside a pull
/// request's) among them: past that, jobs queue and wall time grows
/// again. So a new check joins a group whose start it needs rather than
/// a job of its own, and the groups stay at most 12.
#[test]
fn the_stack_jobs_are_the_groups() {
    let entries = ci_matrix(include_str!("../../../../.github/workflows/ci.yml"));
    assert!(
        entries.len() <= 12,
        "{} stack jobs: a check joins a group whose stack it needs",
        entries.len()
    );
}

/// `chat` checks that the router answers a key, so it asks for a reply
/// of bounded length: on the inference stack `agent-main` is a real tiny
/// model, and left to choose its length it once talked for 7,642 tokens,
/// past the router's and the client's 120 s, and the check read 0.
#[test]
fn a_chat_through_the_router_asks_for_a_bounded_reply() {
    let body = chat_body("agent-main");
    let most = body["max_tokens"].as_u64().unwrap_or(u64::MAX);
    assert!(most <= 16, "chat's reply is unbounded: {body}");
}

#[test]
fn the_ci_matrix_is_read_by_structure() {
    let ci = "jobs:\n  stack:\n    strategy:\n      matrix:\n        tests:\n          - a_stack\n          - \"b_stack\"\n    steps:\n      - x_stack\n";
    assert_eq!(
        ci_matrix(ci),
        vec!["a_stack", "b_stack"],
        "quoted names count; later lists don't"
    );
}

/// The ledger's lines whose new check includes the `stack` tier.
fn stack_lines() -> Vec<String> {
    LEDGER
        .iter()
        .flat_map(|f| f.lines())
        .filter_map(|l| {
            let cols: Vec<&str> = l.split('|').map(str::trim).collect();
            // | ID | Guarantee | Promised by | Checked today by | New check | Note |
            (cols.len() >= 7 && cols[1].starts_with("L-") && cols[5].contains("stack"))
                .then(|| cols[1].to_string())
        })
        .collect()
}

/// Every `stack` line of the ledger names the stack test that checks it:
/// its id is in a stack test's steps (or the real-browser test's), or it
/// is in `NOT_ON_A_STACK` with why. A step that names a line that isn't
/// one fails too, so a renamed line can't leave a stale name behind.
#[test]
fn every_stack_line_of_the_ledger_is_checked_by_a_stack_test() {
    let lines = stack_lines();
    assert!(lines.len() > 80, "the ledger was read: {}", lines.len());
    let named = |id: &str| {
        let word = |s: &str| {
            s.match_indices(id).any(|(i, _)| {
                !s[i + id.len()..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_digit())
            })
        };
        SOURCES.iter().any(|s| word(s)) || word(BROWSER_CHROME)
    };
    let missing: Vec<&String> = lines
        .iter()
        .filter(|id| !named(id) && !NOT_ON_A_STACK.iter().any(|(n, _)| n == id))
        .collect();
    assert!(missing.is_empty(), "no stack test checks {missing:?}");
    for (id, why) in NOT_ON_A_STACK {
        assert!(lines.contains(&id.to_string()), "{id} isn't a stack line");
        assert!(
            !named(id),
            "{id} is checked after all; take it out of NOT_ON_A_STACK"
        );
        assert!(why.len() > 20, "{id}: say why");
    }
    let all: Vec<String> = LEDGER
        .iter()
        .flat_map(|f| f.lines())
        .filter_map(|l| l.split('|').nth(1))
        .map(|c| c.trim().to_string())
        .filter(|c| c.starts_with("L-"))
        .collect();
    for s in SOURCES {
        for (i, _) in s.match_indices("L-") {
            let id: String = s[i..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect();
            if id.len() > 6 && id[2..].contains('-') {
                assert!(
                    all.contains(&id),
                    "a stack test names {id}, which the ledger hasn't"
                );
            }
        }
    }
}

/// ADR 0043 d22: every line of the ledger names its check in
/// `ledger/checks.md` (a row whose first cell holds the id, or a line
/// that names it), so the change is complete only while each guarantee
/// has one. No Docker needed.
#[test]
fn every_line_of_the_ledger_names_its_check() {
    let ids: Vec<String> = LEDGER
        .iter()
        .flat_map(|f| f.lines())
        .filter_map(|l| l.split('|').nth(1))
        .map(|c| c.trim().to_string())
        .filter(|c| c.starts_with("L-") && c.len() == 9)
        .collect();
    assert!(ids.len() > 600, "the ledger was read: {}", ids.len());
    let named = |id: &str| {
        CHECKS.match_indices(id).any(|(i, _)| {
            !CHECKS[i + id.len()..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit())
        })
    };
    let missing: Vec<&String> = ids.iter().filter(|id| !named(id)).collect();
    assert!(
        missing.is_empty(),
        "ledger/checks.md names no check for {missing:?}"
    );
}

/// The names in each `.rotate_each(env, &[…], |name| …)` in the stack
/// tests' sources: every string before the check's `|`.
fn rotated_names() -> Vec<String> {
    let mut out = vec![];
    for src in SOURCES {
        for part in src.split(".rotate_each(").skip(1) {
            let args = part.split('|').next().unwrap_or("");
            out.extend(args.split('"').skip(1).step_by(2).map(str::to_string));
        }
    }
    out
}

/// L-OPS-022: every rotatable secret is rotated by a stack test in the
/// full set (`SESH_STACK_ROTATIONS=all`: pushes to main and manual runs),
/// with a check that its service works afterwards; a pull request's run
/// rotates the first of each way of applying a value (`short_set`). What `sesh secret list`
/// calls rotatable, on an install with an agent runtime and a user
/// (their keys are per name, rotated by any name). No Docker needed:
/// `sesh init` and `user add` write only files.
#[test]
fn every_rotatable_secret_is_rotated_in_the_full_set() {
    let dir = std::env::temp_dir().join(format!("sesh-rotation-guard-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let sesh = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_sesh"))
            .args(args)
            .env("SESH_DATA_DIR", &dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    sesh(&["init", "--stub"]);
    sesh(&["user", "add", "guarduser"]);
    // `sesh agent add` asks the gateway image which features there are,
    // which needs Docker: the runtime agent's key is named here instead,
    // as `agent add` would write it (no value is a secret: a temp dir).
    let env = dir.join("secrets.env");
    let mut text = std::fs::read_to_string(&env).unwrap();
    text.push_str("AGENT_GUARDBOT_API_KEY=placeholder\n");
    std::fs::write(&env, text).unwrap();
    // The keys `sesh up` makes (router keys, a runtime's keys) aren't
    // written until it runs: name them as they would be.
    let mut names: Vec<String> = vec![
        "EVAL_ROUTER_KEY".into(),
        "AGENT_GUARDBOT_ROUTER_KEY".into(),
        "INFISICAL_GATEWAY_CLIENT_SECRET".into(),
    ];
    let listed: Value = serde_json::from_str(&sesh(&["secret", "list", "--json"])).unwrap();
    for r in listed.as_array().unwrap() {
        if r["class"].as_str().unwrap().starts_with("rotate") {
            names.push(r["name"].as_str().unwrap().to_string());
        }
    }
    names.sort();
    names.dedup();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(names.len() >= 18, "the listing found too few: {names:?}");
    let rotated = rotated_names();
    let per_name = |n: &str| {
        n.strip_prefix("AGENT_GUARDBOT_")
            .map(|rest| ("AGENT_", format!("_{rest}")))
            .or_else(|| {
                n.strip_prefix("NTFY_PASSWORD_GUARDUSER")
                    .map(|_| ("NTFY_PASSWORD_", String::new()))
            })
    };
    let missing: Vec<&String> = names
        .iter()
        .filter(|n| {
            !rotated.iter().any(|r| match per_name(n) {
                Some((pre, post)) => {
                    r.starts_with(pre) && r.ends_with(&post) && r.len() > pre.len() + post.len()
                }
                None => r == *n,
            })
        })
        .collect();
    assert!(
        missing.is_empty(),
        "L-OPS-022: no stack test rotates {missing:?}; add it to a `stack.rotate_each(…)` step's full set in the group that checks its service"
    );
}

/// L-OPS-022: the short set keeps the first of each way of applying a
/// value, in the group's order, so every way a group's full set has is
/// rotated on a pull request too.
#[test]
fn the_short_set_rotates_one_secret_per_way_of_applying() {
    let way = |n: &str| {
        match n {
            "A" | "C" => "settings",
            "B" | "E" => "router key",
            _ => "postgres superuser",
        }
        .to_string()
    };
    assert_eq!(
        short_set(&["A", "B", "C", "D", "E"], way),
        vec!["A", "B", "D"]
    );
    assert_eq!(short_set(&[], way), Vec::<&str>::new());
}

#[test]
fn capability_shape_matches_43_base64url_characters() {
    assert!(has_capability_shape(&"a".repeat(43)));
    assert!(!has_capability_shape(&"a".repeat(42)));
    assert!(!has_capability_shape(&"a".repeat(44)));
}
