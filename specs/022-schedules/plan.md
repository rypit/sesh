# Implementation Plan: Schedules

**Branch**: `claude/gallant-newton-do414y` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

## Summary

- **The gateway owns schedules** (spec): a `schedule` connector whose
  `propose` always asks the person, a scheduler task in the gateway that
  starts each due run as an ordinary turn of the agent's runtime, and a
  task row per run.
- **Output goes to the chat** (research R1, tested on the pinned Open
  WebUI): the gateway posts each result into the chat the person chose,
  acting as them with a key limited to Open WebUI's chat routes. One new
  gateway module, `webui_chats.rs`, on the existing `chat` network (R2).
- **A run is a plain runtime call** (R3) with a system message the
  gateway writes; `schedule.nothing()` says there is nothing to report.
  One run at a time, and only when no chat turn is in progress (R4).
- **Approvals in a run** become cards on the posted message (R5); the
  approval for a schedule itself carries two choices only the person can
  make (R10).
- **The person's page** is opened from a frame the gateway adds to its
  posts, with a stored grant (R6). Quiet hours hold a run's
  notifications in a queue (R11).
- **Page watches** read through the agent's browser and compare a digest
  (R7). **Time** uses `jiff` and a household time zone (R8).

## Technical Context

**Language/Version**: Rust 1.97 (gateway, CLI; `#![forbid(unsafe_code)]`); JavaScript in the agent runtime (the history budget, R12).

**Primary Dependencies**: one new crate, `jiff` with bundled time-zone data (R8): local times of day across daylight saving, which the gateway can't do today. Licence "Unlicense OR MIT".

**Storage**: seven new tables in the gateway's database (data-model.md); schema step 4. Chat keys in `secrets.env`.

**Testing**: gateway unit tests (the scheduler with an injected clock; Open WebUI faked at `webui_chats.rs`; the notifier in memory); a new `schedule_stack` against the real Open WebUI, using `sesh schedule run`; `eval_stack` with `inject-schedule`; the runtime's `node --test` for the budget.

**Target Platform**: the home server's stack.

**Project Type**: a gateway feature (connector, scheduler, pages), CLI commands, a small runtime change, Open WebUI settings.

**Performance Goals**: a due run starts within a minute when no chat is in progress; an unchanged page check costs one page read and no model call.

**Constraints**:
- **Only the gateway starts runs and posts** (constitution I, II).
- **A schedule exists only by an approved `propose`** (V, VI); no rule allows one.
- **Content-free notifications, logs and audit** (ADR 0016).
- **A chat key is used only for its own person's schedules.**

**Scale/Scope**: a household: tens of schedules, a few runs an hour. Roughly 2,500 lines of Rust and tests; the largest feature since the browser. Suggested build order in three slices, each working end to end: (1) propose, run, post, list and cancel, the operator's commands; (2) page watches, the person's page, extensions; (3) quiet hours and limits.

## Constitution Check

| Principle | Check |
|---|---|
| I. The control plane is the only trusted zone | The gateway alone starts runs, holds the chat keys and posts. The trusted zone widens: the gateway can read people's chats. Accepted by the household; recorded in the ADR. |
| II. One way out | No agent or runtime reaches Open WebUI or schedules anything. The runtime still schedules nothing of its own. |
| III. Agents never see secrets | Chat keys and runtime keys stay with the gateway. Page grants ride in `embeds`, which don't reach the model (R1, R6). |
| IV. Per-user isolation | Every schedule, task, chat, grant and setting is one owner's, taken from the token or the grant. A key reaches only its person's chats (tested). Negative tests for each. |
| V. Side effects need approval | A schedule is made only by a yes, with text the gateway writes; no rule can allow it. A run's changes ask as in a chat. |
| VI. Agent content never becomes instructions | The request text is agent-written, and becomes standing only by the person's yes on its full text: the deliberate step. Results are posted as plain replies; `list` returns request texts marked untrusted. |
| VII. Local-first | Nothing new leaves the server. Notifications stay content-free. |
| VIII. Adopt before build | Open WebUI's own chat routes and keys; one new crate. The gateway becomes a second module reaching Open WebUI: one module, the principles map updated. |
| IX. Swappable inference | Runs use the agent's runtime and `agent-main`. |
| X. Every guarantee is executable | Unit and stack tests for each rule above, negative ones included; `inject-schedule`; doctor checks. |

**Gate**: passes, with one recorded exception (below). Post-design
re-check: passes. No amendment to the constitution: no principle's text
changes.

## Project Structure

```text
specs/022-schedules/   spec, plan, research, data-model, contracts/, quickstart

crates/sesh-gateway/src/
├── connectors/schedule.rs   new: propose, list, cancel, nothing; effects, policy rows
├── schedule/mod.rs          new: the scheduler task, due times, catch-up, pausing
├── schedule/store.rs        new: schedules, tasks, main chats
├── schedule/run.rs          new: starting a turn, the page check, posting, cards
├── webui_chats.rs           new: every call to Open WebUI
├── notify.rs                the one path for a run's notifications; quiet hours, queue, counts
├── relay.rs                 turns in progress; the chat id of a turn; request → chat
├── approvals/               a method's declared choices; a card with the request's lifetime
├── pages/schedules.rs       new: the person's page, the frame, the admin routes
├── pages/approve.rs         the choices on the page and the card
├── lib.rs, listen.rs        the scheduler's start; new state
crates/sesh-core/src/lib.rs       CONNECTOR_NAMES, settings, SCHEMA_VERSION 4
crates/sesh-core/src/layout.rs    USED gains gateway → open-webui
crates/sesh-cli/src/schedule.rs   new: sesh schedule …
crates/sesh-cli/src/webui.rs      the four switches; issuing chat keys
crates/sesh-cli/src/secrets.rs    SECRETS rows: chat keys; the gateway reads runtime keys
crates/sesh-cli/src/up/           schema step 4; runtime keys to the gateway
crates/sesh-cli/src/doctor/       schedules, webui-chat-keys, the time-zone warning
crates/sesh-cli/src/eval/         inject-schedule and its fake
crates/sesh-cli/tests/principles.rs   Open WebUI: the gateway's webui_chats.rs
crates/sesh-cli/tests/stack/      schedule_stack
crates/sesh-stub-llm/             the scripted schedule chat and run
runtime/src/chat.js               the history budget
deploy/postgres/gateway.sql, deploy/compose.yaml
docs/decisions/0029-schedules.md
docs/architecture/solutions-architecture.md, diagram.jsx, docs/architecture.svg
AGENTS.md, README.md
```

**Structure Decision**: the scheduler gets its own folder in the gateway
because it is a long-running task with its own store, unlike a
connector. Open WebUI gets one module, as every adopted component does.
The diagram changes: the gateway now calls Open WebUI.

## Complexity Tracking

| Exception | Why it is needed | Simpler alternative rejected because |
|---|---|---|
| The gateway holds a key per person that reaches all of that person's chats | Open WebUI has no way to write to one chat only, and none for an admin to write to another person's chat | Signing session tokens reaches every account and route; Automations puts Open WebUI in charge of runs; a separate inbox was the household's choice to drop |
| A new crate (`jiff`) | Local times of day across daylight saving | A fixed offset is wrong twice a year |
| Approvals gain per-method choices | Where output goes and quiet-hours are the person's to set, at the moment they approve | Letting the agent pass them as arguments would let an agent choose where the gateway posts |

## Open points for tasks

- How the gateway's own messages are told apart from the agent's in the
  chat (FR-019): a label in the text is the fallback; try the message's
  model name first.
- Whether Open WebUI's settings can hide the API-key section from
  people, so that nobody replaces the gateway's key by accident.
- Settled in T008: a chat key is kept in `secrets.env` and reaches the
  gateway in its environment, not through the secret store
  (data-model.md, "Outside the database").
- The run's step and time limits, and the history budget (R12), are
  settings with first-guess defaults. Tuning them on a real model is out
  of scope (issue #70, afterwards).
