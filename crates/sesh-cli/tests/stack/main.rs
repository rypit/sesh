//! Stack tests for features 001–014, one module per feature; `support`
//! holds the shared `Stack` harness. Each feature's spec (`specs/NNN-*/`)
//! names the requirements its steps check.
//!
//! They start the real stack with the stub model server, so they need
//! Docker and the dev images, and are ignored by default:
//!
//!     make images
//!     make stack-test STACK_TESTS=memory_stack
//!
//! Each test runs one whole sequence, because starting the stack is slow.
//! Each step's message names the requirement it checks.

// The network layout (specs/008), shared with the CLI.
pub(crate) use sesh_core::layout;

pub(crate) use serde_json::{Value, json};
pub(crate) use std::path::{Path, PathBuf};
pub(crate) use std::process::{Command, Output};
pub(crate) use std::time::Duration;

mod agent;
mod browser;
mod channel;
mod eval;
mod feeds;
mod files;
mod foundation;
mod gateway;
mod hardening;
mod inference;
mod isolation;
mod memory;
mod network;
mod ops;
mod production;
mod rotation;
mod schedule;
mod search;
mod secrets_google;
mod support;
mod task;

pub(crate) use agent::*;
pub(crate) use feeds::*;
pub(crate) use gateway::*;
pub(crate) use isolation::*;
pub(crate) use rotation::*;
pub(crate) use secrets_google::*;
pub(crate) use support::*;

/// The stack tests' sources, for the guard below.
const SOURCES: &[&str] = &[
    include_str!("foundation.rs"),
    include_str!("gateway.rs"),
    include_str!("eval.rs"),
    include_str!("secrets_google.rs"),
    include_str!("feeds.rs"),
    include_str!("isolation.rs"),
    include_str!("network.rs"),
    include_str!("agent.rs"),
    include_str!("browser.rs"),
    include_str!("memory.rs"),
    include_str!("production.rs"),
    include_str!("rotation.rs"),
    include_str!("ops.rs"),
    include_str!("hardening.rs"),
    include_str!("schedule.rs"),
    include_str!("task.rs"),
    include_str!("inference.rs"),
    include_str!("channel.rs"),
    include_str!("search.rs"),
    include_str!("files.rs"),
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

/// CI runs every stack test (`.github/workflows/ci.yml`, the `stack`
/// matrix: an entry is one test, or a few run one after the other); a
/// stack test missing from it would never run.
#[test]
fn every_stack_test_has_a_ci_job() {
    let entries = ci_matrix(include_str!("../../../../.github/workflows/ci.yml"));
    let jobs: Vec<&str> = entries.iter().flat_map(|e| e.split_whitespace()).collect();
    let tests: Vec<&str> = SOURCES
        .iter()
        .flat_map(|s| s.lines())
        .filter_map(|l| l.strip_prefix("pub(crate) fn "))
        .filter_map(|l| l.strip_suffix("() {"))
        .filter(|n| n.ends_with("_stack"))
        .collect();
    assert!(tests.len() >= 11, "{tests:?}");
    assert!(jobs.len() >= 11, "the matrix: {jobs:?}");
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

/// GitHub runs at most 20 jobs of this repository at once; one more waits
/// in a queue, and the run takes that much longer (measured: jobs queued
/// 4 to 8 minutes with 23). The two image jobs run beside the stack jobs,
/// so those may number 18.
#[test]
fn the_stack_jobs_fit_the_runners() {
    let entries = ci_matrix(include_str!("../../../../.github/workflows/ci.yml"));
    assert!(
        entries.len() <= 18,
        "{} stack jobs: pair two short tests in one entry",
        entries.len()
    );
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
