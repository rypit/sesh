# Plan: One required check, `ci-ok`

- `.github/workflows/ci.yml`: a last job, `ci-ok`, `needs` every other
  job, `if: always()`, named `ci-ok` on `pull_request` and
  `ci-ok (<event>)` otherwise. One step reads `toJSON(needs)` and fails
  on any result but `success` or `skipped`; on a pull request from this
  repository, a second waits (20 s polls, up to 50 minutes) for ci's
  latest push run on the head commit and needs it to be `success`.
- `crates/sesh-cli/tests/principles.rs`: `ci_ok_passes_only_when_every_job_did`.
- ADR 0076 and its row; quickstart with the rule's settings.
