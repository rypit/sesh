# Implementation Plan: Long tasks

**Branch**: `claude/gallant-newton-do414y` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/023-long-tasks/spec.md`

## Summary

An agent starts a background task with one connector call during its
owner's chat turn. The gateway owns the task: it records every step,
starts each bounded piece through the same path as a scheduled run,
makes the task wait when a call needs the person, resumes it with the
outcome, and posts the result into the chat under a status line it
derives from its own record. Activity is a section of the person's
existing page. The runtime doesn't change.

## Technical Context

**Language/Version**: Rust (gateway, CLI, shared types), `#![forbid(unsafe_code)]`

**Primary Dependencies**: none new

**Storage**: the gateway's Postgres database, schema 5: `long_tasks`, `task_steps`

**Testing**: unit tests beside the code (memory store, fake runtime, fake Open WebUI, as specs/022); a new `task_stack`; `eval_stack` for `inject-task`

**Target Platform**: the sesh stack (Docker Compose, Linux)

**Project Type**: service and CLI

**Performance Goals**: a chat reply is never delayed by a task (SC-005)

**Constraints**: one background piece at a time, shared with scheduled runs; a piece at most `piece_secs`; no request, step or result text in a notification, a log or the audit log

**Scale/Scope**: a household: a few tasks a day, tens of steps each. About 1,800 lines of Rust and tests. Two slices: (1) start, pieces, steps, result and status line, the operator's commands, the eval task; (2) waiting and resuming (approval, login), Activity, retention.

## Constitution Check

| Principle | How this holds |
| --- | --- |
| I. Control plane only trusted | the gateway owns tasks, steps and the status line; the runtime is called, keeps nothing and decides nothing but "more to do" |
| II. One way out | `task` is a gateway connector; the runtime gains no route |
| III. No secrets to agents | none added; a login a task waits for is supplied through the existing form |
| IV. Per-user isolation | owner from the calling agent; Activity behind the owner's grant; negative tests for another owner's id, page and agent |
| V. Side effects need approval | a task grants nothing: each change asks or follows the person's rules as in a chat. `task.start` itself never asks (decided 2026-12-01); it changes only the gateway's own record. **This needs an ADR** |
| VI. Agent-authored content | request, steps and `next` are data: escaped on the page, untrusted when handed back; the status line never reads the agent's reply |
| VII. Local-first | nothing leaves the stack |
| VIII. Adopt before build | no new component; Open WebUI still reached only through `webui_chats.rs` |
| IX. Swappable inference | pieces use the agent's alias as chats do |
| X. Every guarantee is executable | each FR has a unit, stack or eval test; `inject-task`; the connector rules of AGENTS.md apply to `task` |

**ADR 0030** (to write with slice 1): background tasks start without
approval; steps with content are kept by the gateway for the owner;
"confirmed" is declared per connector method.

No gate fails. No complexity to justify.

## Project Structure

### Documentation (this feature)

```text
specs/023-long-tasks/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── connector.md
│   └── pages-and-cli.md
└── tasks.md            (from /speckit-tasks)
```

### Source Code (repository root)

```text
crates/sesh-core/src/lib.rs            CONNECTOR_NAMES, SCHEMA_VERSION 5, TaskSettings
deploy/postgres/gateway.sql, steps/5.sql
crates/sesh-gateway/src/
├── connectors/task.rs                 the connector
├── connectors/mod.rs                  Connector::confirms(), registry
├── task/mod.rs                        pieces, resuming, the status line
├── task/store.rs                      long_tasks and task_steps (memory, Postgres)
├── schedule/mod.rs                    tick also takes due tasks
├── calls.rs                           records steps; the repeat digest
├── relay.rs                           the gateway's "started" line
├── notify.rs                          the three notifications
├── pages/my_schedules.rs              Activity
└── pages/tasks.rs                     admin routes
crates/sesh-cli/src/
├── task.rs, main.rs                   sesh task list|cancel
├── doctor/connectors.rs               the tasks check
├── up/mod.rs                          STEPS 5
├── eval/                              inject-task, suite 8
└── tests/stack/task.rs                task_stack
crates/sesh-stub-llm/src/main.rs       steps task, task-gated; inject-task
docs/decisions/0030-long-tasks.md, docs/architecture/solutions-architecture.md, AGENTS.md, README.md
```

**Structure Decision**: the existing workspace. A new `task/` module
beside `schedule/`, sharing its scheduler, run path and posting.

## Complexity Tracking

Nothing to record.
