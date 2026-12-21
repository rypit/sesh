# 0074. Dependabot's updates merge themselves once CI has passed on them

- **Status**: Proposed; amended by 0076 (main gets a branch rule; merges are labelled `security-autofix`) and 0099 (Open WebUI's bump fails CI until its switches are read again, so it is never merged by the bot)
- **Date**: 2026-12-14
- **Feature**: specs/076-dependabot-merge
- **Supersedes / Amends**: none; builds on specs/073 US6 (Actions pinned
  by commit, Dependabot for every ecosystem)

## Context

Dependabot opens one grouped pull request a week for each ecosystem
(`.github/dependabot.yml`), and each runs the full CI. They waited for a
person to merge them, so pinned versions, security fixes among them,
fell behind while nothing was wrong with the update. The owner asked
that a Dependabot pull request be merged once all its tests pass.

GitHub's own auto-merge (`gh pr merge --auto`) waits only for the checks
a branch rule requires, and sesh's CI can't be named that way safely: a
pull request from this repository gets two `ci` runs on the same commit,
and each skips the jobs the other runs (`check` and `card-screenshots`
on the push, the images and stack groups on the pull request). A skipped
job still reports, under the same name, and a skipped result passes a
required check, so requiring `check` or `images` could pass on the
skipped twin while the real job failed. main has no branch rule today,
and auto-merge is off in the repository's settings.

## Decision

1. **A workflow on main merges, not a setting.**
   `.github/workflows/dependabot-merge.yml` runs when a `ci` run ends,
   once a day, and by hand (with a dry run). It needs no branch rule and
   no change to the repository's settings.
2. **Merged only when everything passed.** A pull request is merged
   only when Dependabot opened it from a `dependabot/` branch of this
   repository into main; every commit on it is Dependabot's, signed by
   GitHub; GitHub says it merges cleanly; its head commit has a
   finished, successful `ci` run for both the push and the pull request;
   and no check or status on that commit failed, was cancelled or is
   still running. Anything else is left, with the reason in the run's
   summary.
3. **The tested commit, and nothing else.** The merge names the head
   commit it checked (`sha`), so a push after the checks fails the merge
   rather than merging untested code. It merges with a merge commit, as
   the repository does.
4. **It runs no code from a pull request.** It checks nothing out, is
   never started by a pull request (`workflow_run` runs main's copy of
   the file), and reads everything through GitHub's API with a token
   that can merge, read runs and start a workflow, nothing more.
5. **main's CI still runs.** A merge made with the workflow's own token
   starts no workflow, so after merging it starts `ci` on main
   (`workflow_dispatch`), which runs everything as a push to main does.
6. **Every update type.** Majors included: the owner's rule is "if all
   tests are passing". `dependabot.yml` already holds majors back for
   Compose services and crates; holding more back is a line there.

The principles test
`dependabot_merges_only_what_ci_tested_and_runs_none_of_its_code` fails if the workflow checks code out, is started by a pull
request, stops waiting for `ci`, merges without naming the commit, leaves
Dependabot's branches or stops starting main's `ci`.

## Consequences

- A green dependency update is on main within minutes of its last check,
  without a person; a red one waits, as before.
- A merged update has been tested against main as it was when its pull
  request's `ci` ran, not after an earlier update merged the same day.
  The groups touch different files, a conflicting one fails to merge
  and waits for Dependabot to rebase it, and main's own `ci` runs after
  every merge.
- Nobody reads a dependency update before it lands. A malicious release
  that passes CI reaches main, and an install only when the operator
  rebuilds. Pinning by commit and digest (specs/073) still means
  nothing moves except through such a pull request.
- A run cancelled by a newer one leaves a pull request waiting until
  its `ci` is run again or Dependabot updates it.
- GitHub may refuse to let the workflow's token merge a change to
  `.github/workflows/` (the Actions group). The run then warns and
  leaves that pull request for a person.
