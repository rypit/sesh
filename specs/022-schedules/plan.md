# Implementation Plan: Schedules

**Branch**: `claude/gallant-newton-do414y` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

**Status**: started. Research R1 is done; R2 to R12, the design artifacts
(data model, contracts, quickstart) and the rest of this plan are not
written yet.

## Summary

- **The gateway can post into a person's Open WebUI chats** (research
  R1, tested against the pinned v0.13.5): it acts as the person with an
  API key the admin issues for them, limited to the chat routes. It can
  create a chat, add a message, pin, and learn which chat a request came
  from; a person's reply in that chat goes through the relay as usual.
- **That needs a decision before the design goes on:** API keys are
  switched on in Open WebUI, and the gateway holds a key per person that
  can read, change and delete all of that person's chats (R1, "What
  choosing A costs").

## Technical Context

**Language/Version**: Rust (gateway, CLI; `#![forbid(unsafe_code)]`); JavaScript in the agent runtime only if a scheduled request needs marking there (R3).

**Primary Dependencies**: none new known yet.

**Storage**: the gateway's database: schedules, tasks, results not yet posted, notification settings (R9). A schema step.

**Testing**: gateway unit tests with Open WebUI faked at its one module; a new stack test with the real Open WebUI; the eval's `inject-schedule`.

**Target Platform**: the home server's stack.

**Open**: R2 to R12 in [research.md](research.md).

## Constitution Check

Preliminary, on R1 only. To be redone when the design is written.

| Principle | Check |
|---|---|
| I. The control plane is the only trusted zone | The gateway alone holds the chat keys and alone posts. The gateway gains read access to people's chats: a wider trusted zone, for the ADR. |
| II. One way out | Unchanged: no agent or runtime reaches Open WebUI. |
| III. Agents never see secrets | The chat keys are secrets: in the secret store, a `SECRETS` row each, never returned or logged. |
| IV. Per-user isolation | A key reaches only its person's chats (tested). The gateway picks the key from the schedule's owner, never from arguments. |
| V. Side effects need approval | Unchanged. Posting a result is the gateway's act, not an agent's. |
| VI. Agent content never becomes instructions | A posted result is shown as a plain reply; a reply to it sends it to the model as an earlier assistant message, as any chat does. |
| VII. Local-first | Unchanged. |
| VIII. Adopt before build | Uses Open WebUI's own chat routes. The gateway becomes a second module reaching Open WebUI: one new module, and the principles map changes. |
| IX. Swappable inference | Unchanged. |
| X. Every guarantee is executable | Negative tests for each isolation claim above; a doctor check of the keys. |

**Gate**: open until the household accepts the cost in R1.
