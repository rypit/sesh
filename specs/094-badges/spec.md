# Spec: coverage, and the counts of features and evals, as badges

- **Feature**: 094-badges
- **Date**: 2026-12-18
- **Decision**: ADR 0090 (the three numbers are measured on main by a
  job that can only read, and written to the `badges` branch by one
  that runs no code)
- **Builds on**: ADR 0075 d12 and specs/077 (the VulnHunter badge: a
  shields.io endpoint file on the `badges` branch), ADR 0043 d10
  (`features::REGISTRY` is the one list of features), specs/003 and
  specs/093 FR-056 (the eval suite)

## Why

The README said nothing of how much of sesh its tests run, and gave no
count of its features or of its eval tasks. The owner asked for all
three as badges.

## What a reader of the README sees

1. `coverage`: the share of the Rust workspace's lines that `cargo test
   --workspace` runs, as a whole percent.
2. `features`: how many features the gateway serves.
3. `evals`: how many tasks `sesh eval` holds.

Each is as of main's newest commit whose `badges` run passed, a few
minutes after the merge. Until the first such run the three show
shields.io's own "not found".

## Requirements

- FR-001 The `badges` workflow runs on a push to main and by hand; both
  its jobs run only on main. No pull request starts it.
- FR-002 Coverage is what cargo-llvm-cov reports for `cargo test
  --workspace` against the tests' Postgres: the percent of lines, over
  every crate, rounded down. A failing test publishes nothing.
- FR-003 The feature count is the length of `features` in what
  `sesh-gateway features` prints (`features::REGISTRY`; test-only
  features are not counted). The eval count is the number of lines
  `sesh eval tasks` prints: every task of the suite by its id, one a
  line, in the suite's order, with no install and no run.
- FR-004 The job that runs the repository's code gets `contents: read`
  and nothing else. The job that writes gets `contents: write` and
  nothing else, runs no Action and no code of the repository's, checks
  nothing out, names no secret, and takes the three numbers only
  through its environment, each refused unless it is digits (coverage
  0 to 100; a count of at most four digits). It pushes only to
  `badges`.
- FR-005 The `badges` branch stays one commit. Each of the two
  workflows that write it (`badges`, `vulnhunter-badge`) keeps the
  files the branch holds, replaces only its own, and takes its turn in
  one concurrency group. If the branch can't be read, nothing is
  written.
- FR-006 Every file on `badges` that the README's badges read is
  written by one of those workflows.

## Out of scope

- A coverage service (Codecov, Coveralls): see ADR 0090's alternatives.
- Coverage of what only the stack tests reach, and of the JavaScript in
  `runtime/` and `executor/`.
- Leaving test code out of the share: the pinned toolchain can't
  (`#[coverage(off)]` is unstable in Rust 1.97).
- A coverage threshold that fails CI, and coverage on pull requests.
- How many evals a model passes: that depends on the model, and is
  what `sesh eval` is for.
