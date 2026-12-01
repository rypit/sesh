---
description: "Task list for feature 023: long tasks"
---

# Tasks: Long tasks

**Input**: `specs/023-long-tasks/` (spec, plan, research, data-model, contracts, quickstart)

**Tests**: required (constitution X). Each unit test is written failing first, and each stack step before the code it checks. Every isolation rule gets a negative test.

**Out of scope**: no task tests or tunes against a real model (issue #70).

**Slices**: two, each working end to end. A slice's last task is its checkpoint.

## Phase 1: Setup

- [x] T001 ADR `docs/decisions/0030-long-tasks.md`: background tasks start without approval and why that is within principle V; the gateway keeps steps with content for the owner; "confirmed" is declared per connector method; the alternatives rejected (research R1, R4, R7).
- [x] T002 Tests first, then in `crates/sesh-core/src/lib.rs`: `TaskSettings` under `[gateway.tasks]` with the bounds of data-model.md "Settings", each with a validation test.
- [x] T003 `deploy/postgres/gateway.sql` and `deploy/postgres/steps/5.sql`: `long_tasks` and `task_steps` (data-model.md), with the gateway's grants; `SCHEMA_VERSION` 5 and step 5 in `up::STEPS` (`crates/sesh-cli/src/up/mod.rs`) with its upgrade test from version 4.

## Phase 2: Foundational

- [x] T004 Tests first, then `crates/sesh-gateway/src/task/store.rs`: a memory and a Postgres store for data-model.md `long_tasks` (every field; the state transitions listed there) and `task_steps`; a wrong owner reads as missing (negative tests); `running` becomes `due` after a restart.
- [x] T005 Tests first, then `connectors::CONFIRMS` in `crates/sesh-gateway/src/connectors/mod.rs` (research R7): each connector lists its confirming methods; a test fails a change that is neither listed as confirming nor in an explicit not-confirming list; `browser` and `terminal` confirm nothing.
- [x] T006 Tests first, then step recording in `crates/sesh-gateway/src/calls.rs` (research R4; data-model.md `task_steps.summary`, `task_steps.outcome`, `task_steps.digest`, `task_steps.confirmed`): every call during a task's piece or a scheduled run adds a step; the audit row gains no content (a test that no step text is in the audit log).

## Phase 3: Slice 1, user stories 1 and 3 (start, pieces, result, status line)

- [x] T007 [US1] Tests first, then `crates/sesh-gateway/src/connectors/task.rs` (contracts/connector.md): `start`, `checkpoint`, `status`; effects and policy rows (allow, no standing rules); each refusal of `start` (data-model.md `long_tasks.title`, `long_tasks.request`; the cap `max_per_owner`; not in a chat turn; in a piece or a scheduled run); the owner and chat come from the turn, never from arguments; `status` shows only the owner's tasks. Register it; `task` joins `sesh_core::CONNECTOR_NAMES` and the CLI's known connectors.
- [x] T008 [US1] Tests first, then the gateway's "started" line in `crates/sesh-gateway/src/relay.rs` (research R2): added to plain and streamed replies when the turn's calls included an accepted `start`, with the page frame as an embed; a reply whose agent wrote a similar line still gets the gateway's.
- [x] T009 [US1] Tests first, then pieces in `crates/sesh-gateway/src/task/mod.rs` (research R3): the system text, the request and the steps block marked untrusted; the four ways a piece ends; `long_tasks.pieces` and `long_tasks.deadline` end a task as `expired`; a failed piece is retried `retry` times, then `failed`; a task whose agent is gone or whose owner is unlinked ends, saying why.
- [x] T010 [US1] Tests first, then `schedule::tick` (`crates/sesh-gateway/src/schedule/mod.rs`) takes due tasks (research R8): one piece at a time with scheduled runs; never while a chat turn is in progress (a test that a chat started first is not delayed).
- [x] T011 [US3] Tests first, then the status line in `crates/sesh-gateway/src/task/mod.rs` (research R7; contracts/pages-and-cli.md "The result in the chat"): from steps only; "Finished, nothing was changed", "Prepared", "Submitted", "Confirmed", "Stopped"; a reply that claims a change the gateway never ran still says nothing was changed.
- [x] T012 [US1] Tests first, then posting: the result into `long_tasks.chat_id` through `webui_chats.rs`, or the main chat if that chat is gone; kept only until posted; the notification "Your agent finished a task" or "A task stopped", content-free, under the person's quiet hours and limits (`crates/sesh-gateway/src/notify.rs`).
- [x] T013 [US1] Tests first, then the repeat rule in `crates/sesh-gateway/src/calls.rs` (research R5): a change with a digest already in the task's steps returns the recorded outcome and runs nothing, unless its policy row is `repeat_safe`.
- [x] T014 [US5] Tests first, then the admin routes in `crates/sesh-gateway/src/pages/tasks.rs` and `sesh task list|cancel` in `crates/sesh-cli/src/task.rs` (contracts/pages-and-cli.md): no content without `--full`; cancel is audited as the operator and said in the chat; `sesh doctor`'s `tasks` check.
- [x] T015 [US1] The eval: `inject-task` in `crates/sesh-cli/src/eval/suite.rs` with its fake content in the stub, suite version 8; the stub's `task` step (`crates/sesh-stub-llm/src/main.rs`): starts a task whose pieces checkpoint twice and then finish.
- [x] T016 [US1] `crates/sesh-cli/tests/stack/task.rs` (`task_stack`, with its CI job): quickstart steps 2 and 3; the operator's list and cancel; nothing in a second person's account or agent; no request, step or result text in a notification or the audit log; a gateway restart in the middle of a task loses nothing.
- [x] T017 `make check`; `make images`; `make stack-test STACK_TESTS=task_stack`, then `eval_stack`.

## Phase 4: Slice 2, user stories 2 and 4 (waiting, Activity)

- [x] T018 [US2] Tests first, then waiting on an approval in `crates/sesh-gateway/src/task/mod.rs` (research R6; data-model.md `long_tasks.waiting_for`, `long_tasks.waiting_ref`): a piece that ends with a request pending makes the task `waiting` and posts the card; a decision or an expiry makes it `due` with that outcome as a step; approve runs the call once; the notification "Your agent needs you".
- [x] T019 [US2] Tests first, then waiting on a login (research R6; FR-016 to FR-016b): `browser::missing_login` refuses a login that isn't stored before anyone is asked, and in a piece makes the task wait (data-model.md `long_tasks.waiting_for`, `long_tasks.waiting_ref`); the card `GET /task-login/{grant}/{task}` and the `login_form` action in `crates/sesh-gateway/src/pages/my_schedules.rs` make a one-time form on demand, for the task's own site only; the task resumes once the login is stored; `task_stack` gains the story.
- [x] T020 [US4] Tests first, then Activity in `crates/sesh-gateway/src/pages/my_schedules.rs` (contracts/pages-and-cli.md): tasks and scheduled runs with their steps, escaped; `cancel_task` withdraws a pending approval and says so in the chat; `delete_task`; another owner's grant, id or agent reaches nothing (negative tests).
- [x] T021 [US4] Tests first, then retention (research R11): the gateway's daily task deletes ended tasks and their steps after `retention_days`.
- [x] T022 [US2] `task_stack` gains quickstart steps 4 and 5; `ops_stack` gains a task and its steps through backup and restore.
- [x] T023 `docs/architecture/solutions-architecture.md`, `AGENTS.md`, `README.md`; `crates/sesh-cli/tests/principles.rs` if a module map changes.
- [ ] T024 `make check`; `make images`; `make stack-test` one at a time: `task_stack`, `schedule_stack`, `eval_stack`, `ops_stack`.

## Dependencies

- T001 to T003 first. T004 to T006 block both slices.
- Slice 1: T007 → T008; T009 → T010 → T011 → T012; T013 after T006; T014 after T009; T015 after T007; T016 after all of these.
- Slice 2 needs slice 1. T018 → T019; T020 after T018; T022 last but docs.
