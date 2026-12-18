# 0090. Coverage and the counts of features and evals are measured on main, and written by a job that runs no code

- **Status**: Proposed
- **Date**: 2026-12-18
- **Feature**: specs/094-badges
- **Supersedes / Amends**: amends ADR 0075 d12 (the `badges` branch
  holds more than the VulnHunter badge's file, and that badge's
  workflow keeps the rest)

## Context

The owner asked for three more badges in the README: test coverage, and
how many features and eval tasks sesh has. Coverage wasn't measured
anywhere. The two counts exist in code (`features::REGISTRY`, the eval
suite) and nowhere a reader sees them.

A badge needs a number somewhere shields.io can read. The repository
already has one such place: the branch `badges`, where the VulnHunter
badge's workflow writes a shields.io endpoint file (ADR 0075 d12). That
workflow holds a token that can write the repository, and so runs no
code of the repository's. Measuring coverage means running all of it.

## Decision

1. **One workflow, `badges`, measures the three on every push to main,
   and by hand on main.** No pull request starts it, and it is not one
   of `ci`'s jobs: a badge that can't be measured doesn't turn main's
   `ci` red or hold a merge.
2. **Coverage is cargo-llvm-cov's percent of lines for `cargo test
   --workspace`, rounded down.** It is over every crate of the
   workspace against the tests' Postgres, as `make check` runs them.
   It counts test code written beside the code it tests, since the
   pinned toolchain can't leave it out, and it leaves out what only the
   stack tests reach, since they run the built images, and the
   JavaScript in `runtime/` and `executor/`. The README says so.
3. **The counts are read from the code that defines them.** Features:
   the length of `features` in `sesh-gateway features`, which is
   `features::REGISTRY`. Evals: the lines of `sesh eval tasks`, a new
   command that lists the suite's tasks by id and is what `--only`
   takes. Neither number is written by hand anywhere.
4. **The job that runs code can't write, and the job that writes runs
   no code.** `measure` has `contents: read` and hands on three job
   outputs. `publish` has `contents: write`, runs no Action and no code
   of the repository's, checks nothing out, names no secret, and reads
   the three only from its environment, refusing any that isn't digits
   (coverage 0 to 100, a count of at most four digits). It writes
   `coverage.json`, `features.json` and `evals.json` and pushes only to
   `badges`. So the worst a change to the measured code can do to the
   README is a wrong number.
5. **The `badges` branch stays one commit, and has two writers.** Each
   of `badges` and `vulnhunter-badge` reads the branch, keeps every file
   it holds, replaces its own, and pushes the result as the branch's
   only commit. Both run in the concurrency group `badges-branch`, so
   one writes at a time. If the branch can't be read, the run fails and
   writes nothing; only "no such branch" starts it empty.

The principles tests
`the_badges_are_measured_without_a_way_to_write_and_published_as_numbers`
and `every_badge_the_readme_reads_is_written_and_no_writer_drops_anothers`
fail if any of this is undone;
`the_vulnhunter_badge_runs_no_code_and_writes_only_its_branch` still
holds for that workflow.

## Consequences

- Each push to main costs one more job, of about five minutes in a
  trial on four cores: the workspace is built again with coverage's
  instrumentation, which shares nothing with `check`'s build. It
  restores `check`'s cache for the two counting commands and saves
  none.
- The badges lag main by that run, and show shields.io's "not found"
  until the first run after this merges.
- GitHub keeps one waiting run for a concurrency group. If a third
  writer arrives while one runs and one waits, the waiting one is
  cancelled; its badge is then one event behind until its workflow next
  runs, or is run by hand.
- A fifth badge file needs only its writer: both existing writers keep
  whatever the branch holds.
- The coverage number is higher than the share of non-test code the
  tests run, by a few points (about three source lines in ten are
  in-file tests).

## Alternatives considered

- **A coverage service (Codecov, Coveralls).** Gives coverage change on
  each pull request and a history. It needs the owner's account there,
  an upload token as a repository secret for uploads from main, and
  sends each report to a third party. Nothing here rules it out later:
  the same `cargo llvm-cov` run can write the file it uploads.
- **Static badges in the README, held by a test.** `features-18` and
  `evals-47` written into the README, with a principles test that fails
  when they differ from the code. No workflow and right at every
  commit, but two more numbers to edit by hand in each change that adds
  a feature or a task, and it can't carry coverage.
- **Measure in `ci`'s `check` job.** One build fewer, but `check` runs
  on every push to every branch and gates every merge; instrumented
  tests are slower, and a coverage tool's failure would fail `ci`.
- **One writer for the branch**, with the VulnHunter day moved into
  `badges`. Then that badge would wait on the workspace's tests
  passing, and its workflow would no longer be one that runs nothing.
- **Leave test code out of the share.** `#[coverage(off)]` is unstable
  in Rust 1.97; leaving out only the files that are wholly tests moves
  the number by under half a point. Moving every in-file test module to
  its own file would do it, and is a large change for a badge.
- **Count region or function coverage.** Lines is what readers expect
  of an unlabelled coverage badge.
