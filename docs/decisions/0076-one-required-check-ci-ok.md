# 0076. One required check, `ci-ok`, passes only when every job of its run did

- **Status**: Proposed
- **Date**: 2026-12-14
- **Feature**: specs/078-ci-gate
- **Supersedes / Amends**: amends 0074's Context (main gets a branch
  rule); the merge workflow itself is unchanged

## Context

The owner wants a pull request to merge only when every check in scope
for it passed. GitHub enforces that by requiring checks by name, and
sesh's `ci` can't be named job by job: a pull request from this
repository gets two `ci` runs on the same commit (the push's and the
pull request's), every job reports in both under the same name, each
run skips the jobs the other runs, and a skipped result passes a
required check. A docs-only change skips the images and stack jobs, and
only main runs `images-in-docker`.

## Decision

1. **One gate.** `ci-ok`, the last job of `ci`, needs every other job
   and runs with `always()`. It passes when each succeeded or was
   skipped, and fails on a failure, a cancellation or a time-out.
   `always()`, not `!cancelled()`: a gate skipped by a cancelled run
   would pass the rule.
2. **Only a pull request's gate is `ci-ok`.** Push and manual runs name
   theirs `ci-ok (push)` and `ci-ok (workflow_dispatch)`, so no twin
   under the required name can pass for it.
3. **Both runs count.** On a pull request from this repository the gate
   also waits for ci's latest push run on the head commit and needs it
   to have succeeded, since `check` and `card-screenshots` run there. A
   fork's pull request runs them in its own run, in `needs`.
4. **The rule is the owner's.** He sets it in the repository's settings
   (specs/078 quickstart); nothing here changes a setting.

The principles test `ci_ok_passes_only_when_every_job_did` fails if a
job of `ci` is missing from the gate's `needs`, the gate can be
skipped, its name is the same on every run, or it stops reading the
push run.

## Consequences

- A change merges only with everything in scope green; a docs-only
  change still merges, its skipped jobs counting as passed.
- A job re-run on the push run after the gate failed leaves the gate
  red until it is re-run too ("Re-run failed jobs" on the pull
  request's run).
- The gate holds a runner while it waits for the push run, rarely long:
  the pull request's run is the longer one.
- Dependabot's merge workflow still checks every run and check itself
  (ADR 0074); the rule adds nothing it doesn't already need.
