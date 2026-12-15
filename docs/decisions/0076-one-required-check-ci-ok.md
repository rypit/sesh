# 0076. One required check, `ci-ok`, passes only when every job of its run did

- **Status**: Proposed; amended by 0075 (d9: the VulnHunter bot's own
  run on its fix branch is `ci-ok` too)
- **Date**: 2026-12-14
- **Feature**: specs/078-ci-gate
- **Supersedes / Amends**: amends 0074 (main gets a branch rule; what
  the merge workflow merges is labelled `security-autofix`)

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
   fork's pull request runs them in its own run, in `needs`. A
   VulnHunter fix branch (`vulnhunter/*`) gets no push run, since its
   token's push starts none; there the gate also counts the bot's
   manual run on the head commit (ADR 0075 d9), by who started it, which
   a person's re-run keeps. Both runs exist before the gate starts, so
   it stops after five minutes with neither rather than hold a runner
   for its whole limit.
4. **What merges itself is labelled.** The Dependabot merge workflow
   (ADR 0074) adds `security-autofix`, the label VulnHunter's fixes
   carry, to each pull request before merging it, and leaves one it
   can't label open, so everything merged without a person can be found
   by one label.
5. **The rule is the owner's.** He sets it in the repository's settings
   (specs/078 quickstart); nothing here changes a setting.

The principles test `ci_ok_passes_only_when_every_job_did` fails if a
job of `ci` is missing from the gate's `needs`, the gate can be
skipped, its name is the same on every run, it stops reading the
push run, it waits for a push run on a VulnHunter branch, or it waits
out its limit for a run that was never made; and the merge test fails
if the workflow stops labelling.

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
- The `security-autofix` label now marks Dependabot's merges too, so
  its description ("Fix PR from the VulnHunter workflow") reads as
  VulnHunter's alone. Labelling is harmless to the VulnHunter merge
  (ADR 0075), which merges only `vulnhunter/` branches.
