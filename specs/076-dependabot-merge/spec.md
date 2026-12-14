# Spec: Dependabot's updates merge once CI passes

- **Feature**: 076-dependabot-merge
- **Date**: 2026-12-14
- **Decision**: ADR 0074; the owner's "add a daily check that looks at
  Dependabot PRs and gets them merged if all tests are passing"

## Why

Dependabot's weekly pull requests waited for a person to merge them even
when every test passed, so pinned versions fell behind.

## User stories

1. **A green update merges itself.** When `ci` has passed on a
   Dependabot pull request, on both its push and its pull request, it is
   merged with a merge commit, and `ci` then runs on main.
2. **Anything else waits.** A failed, cancelled or unfinished check, a
   conflict, a draft, or a commit someone other than Dependabot pushed
   leaves the pull request open; the run's summary says why.
3. **A missed run is caught.** It also runs once a day, and by hand,
   where a dry run only says what it would merge.

## Requirements

1. The workflow checks out no code and is started by no pull request.
2. It merges only the head commit whose checks it read.
3. Its token can merge, read runs and checks, and start a workflow;
   nothing else.
4. Its Actions, if it ever uses any, are pinned by commit (specs/073).

## Left out

- Holding major updates back: the owner asked for every passing update.
  `dependabot.yml` can hold an ecosystem's majors back.
- Updating a pull request's branch from main: the workflow's own push
  would start no `ci` on it.
