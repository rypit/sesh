# Spec: One required check, `ci-ok`, that passes only when every job did

- **Feature**: 078-ci-gate
- **Date**: 2026-12-14
- **Decision**: ADR 0076; the owner's "make sure all in scope checks pass
  for a given PR to merge", his choice of one gate check, and "make sure
  that anything auto merged gets a label"

## Why

main's branch rule can only require checks by name, and no job of `ci`
can be required safely: a pull request from this repository gets two
`ci` runs on the same commit, each job reports in both under the same
name, and in one of them it is skipped, which passes a required check
(ADR 0074, Context). A docs-only change skips the images and stack jobs
by design, so requiring them would also hold such a change forever.

## User stories

1. **One name to require.** `ci-ok` is the only check main's rule needs.
   It passes when every job in its run succeeded or was skipped by
   design, and fails when any failed, was cancelled or timed out.
2. **Both runs count.** On a pull request from this repository, `ci-ok`
   also waits for the push run on the same commit, where `check` and
   `card-screenshots` ran, and fails unless it passed.
3. **No twin stands in.** Only a pull request's run names its gate
   `ci-ok`; a push or manual run's is `ci-ok (push)` or
   `ci-ok (workflow_dispatch)`. The one exception is the run the
   VulnHunter workflow starts on its own `vulnhunter/` fix branch, which
   gets no pull request run and runs every job (ADR 0075 d9).
4. **What merges itself is labelled.** The Dependabot merge workflow
   labels each pull request `security-autofix`, the label VulnHunter's
   fixes carry, before merging it, and leaves it open if the label
   can't be added (the owner's "anything auto merged gets a label").

## Requirements

1. `ci-ok` needs every other job of `ci`, and runs with `always()`: a
   skipped or cancelled gate would pass the rule.
2. A new job in `ci` joins its `needs` (`ci_ok_passes_only_when_every_job_did`).
3. Its token can read runs and nothing else.
4. The merge workflow merges nothing it hasn't labelled
   (`dependabot_merges_only_what_ci_tested_and_runs_none_of_its_code`).

## Left out

- Setting the rule: the owner sets it in the repository's settings
  (quickstart below).
- Re-running the gate by itself when the push run is re-run after it
  failed: re-run `ci-ok` too.
