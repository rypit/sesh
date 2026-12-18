# Tasks: coverage, and the counts of features and evals, as badges

- [x] T001 Tests first (`principles.rs`): the `badges` workflow runs only for main, measures with a token that can only read, and publishes from a job that runs no code, takes three checked numbers and pushes only to `badges` (FR-001, FR-004); every badge file the README reads is written by a workflow, and neither writer drops the other's (FR-005, FR-006)
- [x] T002 Tests first (`eval/suite.rs`, `main.rs`): `sesh eval tasks` parses, and its list is every task's id in order (FR-003)
- [x] T003 `suite::ids` and `sesh eval tasks`
- [x] T004 `.github/workflows/badges.yml` (FR-001 to FR-004); `vulnhunter-badge.yml` keeps the branch's other files and shares the turn (FR-005)
- [x] T005 The README's three badges and what they measure; `AGENTS.md`'s command list
- [x] T006 ADR 0090 and its row; ADR 0075's status line
- [ ] T007 After merge: the first `badges` run on main writes the three files (the owner sees the badges fill in)
