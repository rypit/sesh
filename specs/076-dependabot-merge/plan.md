# Plan: Dependabot's updates merge once CI passes

- `.github/workflows/dependabot-merge.yml`: on `workflow_run` of `ci`
  (Dependabot branches only), a daily `schedule` and `workflow_dispatch`
  with `dry_run`. One shell step with `gh api` and `jq`: list open
  Dependabot pull requests into main; for each, check its commits,
  `mergeable`, ci's latest push and pull request runs on the head
  commit, its check runs and its combined status; merge with `sha`;
  after any merge, dispatch `ci.yml` on main. The run's summary lists
  each pull request and why it waited.
- `crates/sesh-cli/tests/principles.rs`:
  `dependabot_merges_only_what_ci_tested_and_runs_none_of_its_code`.
- ADR 0074 and its row.
