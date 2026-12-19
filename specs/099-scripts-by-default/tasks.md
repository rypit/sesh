---
description: "Task list for spec 099: scripts on by default"
---

# Tasks: Scripts on by default

**Input**: `specs/099-scripts-by-default/` (spec, plan), ADR 0097

**Tests**: test-first (the constitution). Run one `cargo test` process at a time.

## Phase 1: The default (US1, US2)

- [x] T001 `crates/sesh-core/src/lib.rs`, failing first: `scripts_are_on_and_omitted_unless_turned_off` (an entry without the line has scripts; only `scripts = false` is written; `scripts = true` reads the same) (FR-001).
- [x] T002 `crates/sesh-core/src/lib.rs`: `SCRIPTS_BY_DEFAULT` and `Agent.scripts`'s serde default. T001 passes.
- [x] T003 `crates/sesh-cli/src/agent.rs`, failing first: `scripts_are_on_until_the_operator_turns_them_off` (add says it may send scripts and how to turn them off; `--scripts off` writes `scripts = false`; added without them says no executor); the list lines (FR-002 to FR-004).
- [x] T004 `crates/sesh-cli/src/main.rs`, failing first: `scripts_are_on_unless_the_command_says_no` (`--no-scripts` on add and eval; `--scripts` refused on both) (FR-002, FR-006).
- [x] T005 `agent.rs`, `main.rs`: the default, the message, the flags. T003, T004 pass.
- [x] T006 `crates/sesh-cli/src/setup.rs`, `up/mod.rs` tests: the first agent has scripts; a default agent's executor listener; the browser test's agent turned off (FR-005, FR-007).

## Phase 2: The eval (US3)

- [x] T007 `crates/sesh-cli/src/eval/{mod,store}.rs`, `deploy/eval/*.yaml`, `Makefile`: `sesh eval` with scripts unless `--no-scripts` (FR-006).
- [x] T008 `crates/sesh-cli/tests/stack/eval.rs`: the first run with scripts, the second `--no-scripts`, the interrupted run with scripts (SC-003).

## Phase 3: The stack groups

- [x] T009 `tests/stack/support.rs` (`deny_scripts`), `household.rs`, `strict.rs`, `lifecycle.rs`, `inference.rs`: plan D4 (SC-002).

## Phase 4: The words

- [x] T010 ADR 0097; ADR 0044's status and `docs/decisions/README.md`; the constitution 4.0.2; `README.md`; `AGENTS.md`; `docs/architecture/solutions-architecture.md`; `specs/037-features-and-core/contracts/core.md` (FR-008).
- [x] T011 `make check`; CI: every stack group.
- [ ] T012 The owner: decide the choices under the spec's Clarifications; run `sesh eval` and `sesh eval --no-scripts` with the reference Mac's model and compare (ADR 0044 d6); look at `sesh up`'s time and the executors' memory there.
