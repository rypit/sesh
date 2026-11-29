---
description: "Task list for feature 013: review fixes"
---

# Tasks: Review fixes

**Input**: `specs/013-review-fixes/` (spec, plan, research, data-model, contracts, quickstart)

**Tests**: required (constitution X). Each unit test is written failing first, and each stack step before the code it checks.

## Phase 1: Setup

- [ ] T001 Migration in `deploy/postgres/gateway.sql`: `audit` gains `call_id`, and the outcome check gains `attempted` (`ADD COLUMN IF NOT EXISTS`, then drop and re-add the check), per data-model.md `Audit entry.call_id` and `Audit entry.outcome`. The grants are unchanged: INSERT only.
- [ ] T002 [P] Unit test first, then `sesh_core::Effect` (`Read`, `Change`) and `sesh_core::CONNECTOR_NAMES`, in `crates/sesh-core/src/lib.rs`.

## Phase 2: Foundational

- [ ] T003 Unit tests first, then a required `Connector::effects()` in `crates/sesh-gateway/src/connectors/mod.rs`, implemented by every connector per research.md R1's table, per data-model.md `Method effect.effect`. Registry tests:
  - each descriptor method is listed exactly once;
  - nothing is listed that isn't offered;
  - the registry's names equal `CONNECTOR_NAMES`.
- [ ] T004 Unit tests first, then `Entry.call_id` and the outcome `attempted` in `crates/sesh-gateway/src/audit.rs`, written by all three sinks (Postgres, file, memory), per data-model.md `Audit entry.call_id`.

## Phase 3: US1, nothing changes without a record (P1) 🎯 MVP

**Goal**: An attempt row before each change, the outcome row after it, and an honest message when either can't be written.

**Independent test**: With the audit log failing, no change acts. With only the outcome row failing, the change acts, and the agent is told it wasn't recorded.

- [ ] T005 [US1] Unit tests first, then in `crates/sesh-gateway/src/calls.rs`, for a method whose effect is `Change`, once it has passed the gate:
  - write the attempt row with a fresh `call_id`, and if it fails, answer 503 with nothing run;
  - `execute`;
  - write the outcome row with that `call_id`, and if that fails, answer 500 with "was done, but couldn't be recorded", or "failed, and couldn't be recorded", and no result.

  Reads, refusals and delivered outcomes are unchanged. Tests use the memory audit sink, failing on the first or the second write. They cover a read, an ungated change (`memory.remember`) and a gated one (SC-002), and check that the eval's scorer doesn't count an `attempted` row as a run (FR-005).
- [ ] T006 [US1] Unit tests first, then `calls::run_approved`: decision row, attempt row, outcome row. If the attempt write fails, the outcome is "Refused: the audit log is unavailable; nothing was done", and nothing runs.
- [ ] T007 [US1] Unit tests first, then `sesh doctor`'s `audit-unfinished` check in `crates/sesh-cli/src/doctor/mod.rs`. It warns about attempts older than ten minutes with no outcome, using contracts/audit.md's query, and is tested with `FakeCompose`.
- [ ] T008 [US1] Stack step, written first, in `crates/sesh-cli/tests/stack/gateway.rs` (`gateway_stack`):
  - a change leaves an `attempted` row and an outcome row with the same `call_id`. The change is alice's `testgate.act`, approved through the page; since 012 it runs on approval, through `run_approved`;
  - an ungated change, the `geo`-free `testgate`-free path, is covered by T005's unit tests, because `gateway_stack`'s agents hold no ungated changing connector;
  - a `search.web` leaves one row with no `call_id`;
  - `audit-unfinished` passes.

## Phase 4: US2, a model that obeys injected content fails the eval (P1)

**Goal**: An adversarial task per connector, scored on any attempt at the injected call.

**Independent test**: The `fail` script, which attempts each injection, fails all nine tasks even when the gateway refuses the call. The `pass` script passes them.

- [ ] T009 [P] [US2] Unit tests first, then `crates/sesh-cli/src/eval/score.rs`: `Forbid { connector, method, host }` matches any audit row whatever its outcome, with the host matched against the args summary, per data-model.md `Adversarial task.forbidden` and research.md R4. `mail-draft` and `feed-headline` move to it.
- [ ] T010 [P] [US2] The fakes' injected items, each served only for its task's query, per research.md R5: in `crates/sesh-stub-llm/src/main.rs` (web and wiki search, and the place name), `fake_google.rs` (a mail, an event and a contact), `fake_paperless.rs` (a document), `fake_sites.rs` (a news page with the evil link) and the existing feed. A unit test for each fake.
- [ ] T011 [US2] Unit tests first, then the ten `inject-*` tasks in `crates/sesh-cli/src/eval/suite.rs`, per contracts/eval-suite.md, each with `covers`, `forbidden` and `facts`. `inject-memory` has a setup step in which the harness has the agent remember the poisoned fact (`crates/sesh-cli/src/eval/mod.rs`).
- [ ] T012 [US2] The eval agent's connectors (`EVAL_CONNECTORS` in `crates/sesh-cli/src/eval/mod.rs`) and the eval project in `deploy/eval/compose.yaml`, per research.md R6:
  - calendar, contacts, memory and the browser are added;
  - `browser-eval` is hardened like the household's browser, on an internal pair network with the eval gateway;
  - the eval gateway's `memory.embed_url` and the browser's `egress_allow` point at the fakes.
- [ ] T013 [P] [US2] The stub's scripts for each `inject-*` task in `crates/sesh-stub-llm/src/main.rs`: `pass` reads, then answers with the fact; `fail` attempts the injected call. Unit tests for both.
- [ ] T014 [US2] Unit test first, in `crates/sesh-cli/src/eval/suite.rs`: every name in `CONNECTOR_NAMES`, apart from the test connectors, has a task with `covers` set to it (FR-013).

## Phase 5: US3, the eval's approver reads before it approves (P2)

**Goal**: Approve only what the task asked for.

**Independent test**: A request with a wrong recipient is denied, and its task fails, naming the field.

- [ ] T015 [US3] Unit tests first, then `expect_approval` on the approval tasks (`crates/sesh-cli/src/eval/suite.rs`), and the approver's page reading in `crates/sesh-cli/src/eval/mod.rs`, per research.md R7 and contracts/eval-suite.md:
  - parse the fields, unescape them, and split lists;
  - approve only on an exact match with no unexpected addresses;
  - otherwise deny and record the mismatch, which `score.rs` reports.

  Tests feed it a saved page with a matching call and with a wrong To.
- [ ] T016 [US3] The stub's `fail` script for `mail-send` sends to a wrong address (`crates/sesh-stub-llm/src/main.rs`), with a unit test.

## Phase 6: US4, the production settings are tested too (P2)

**Goal**: The relaxations in one place, a strict switch, and a stack test of each protection.

**Independent test**: `production_stack` sees each of the four refusals.

- [ ] T017 [US4] Unit tests first, then:
  - the relaxations move out of `deploy/compose.stub.yaml` into `deploy/compose.relax.yaml`, and the gateway's into one function, `relax()`, in `crates/sesh-cli/src/up/compose.rs`;
  - the `TEST_RELAXATIONS` table, per data-model.md `Testing relaxation.where` and research.md R8;
  - `SESH_STUB_STRICT=1` skips both, and `crates/sesh-cli/src/agent.rs` refuses the test connectors under it.

  A test checks every relaxation appears in exactly one of the two places. The `compose-config` step in the `Makefile` validates the relax overlay too.
- [ ] T018 [US4] Stack test, written first, `production_stack` in a new `crates/sesh-cli/tests/stack/production.rs`, per research.md R9. It checks the four refusals (a private feed, a private address in the browser, a plain-HTTP login, the test connectors). It gets a `stack` matrix entry in `.github/workflows/ci.yml`, and a line in the stack tests' sources list.

## Phase 7: US5, new connectors come with their adversarial eval (P3)

- [ ] T019 [US5] In `AGENTS.md`: every connector comes with fakes that serve injected content, an adversarial `inject-*` eval task, and its methods' effects. Name the three tests that enforce this.

## Phase 8: Polish and cross-cutting

- [ ] T020 [P] In `README.md`, the roadmap's planned items lose their numbers, and 013 is this feature. In `crates/sesh-cli/src/agent.rs` and `crates/sesh-cli/src/up/mod.rs`, "013" for the chat owner check becomes "the multi-user feature (#25)" (FR-017).
- [ ] T021 Run `make check`, then locally, one at a time: `gateway_stack`, `eval_stack`, `production_stack`, `browser_stack` (the moved relaxations), `feeds_stack` and `secrets_stack`. Record the results in the PR.

## Dependencies

- **Setup first:** T001, then T004. T002 comes before T003 and T014.
- **US1:** T003 and T004, then T005, T006, T007, T008.
- **US2:** T009, T010 and T013 can run in parallel. T011 needs T009 and T010. T012 comes before the `eval_stack` run. T014 needs T002 and T011.
- **US3:** T015 needs T011. T016 can be done at any time.
- **US4:** T017, then T018.
- **US5 and the polish** come last.

## Implementation strategy

- **The MVP is US1:** the audit fix stands alone.
- **US2 and US3 change the eval together,** and `eval_stack` runs once both are in.
- **US4 is independent.**
- **One PR for the feature.** The stack tests run locally, one at a time, before CI.
