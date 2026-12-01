---
description: "Task list for feature 030: an agent's turn fits its model"
---

# Tasks: An agent's turn fits its model

**Input**: `specs/030-turn-budget/` (spec, plan)

**Tests**: required (constitution X); each is written before the code it checks.

- [x] T001 Tests first, then `runtime.rs` and `up/`: the runtime's environment holds `SESH_CONTEXT_TOKENS` when the chat model's limit is known, and no such line when it isn't; `workerd.capnp` binds it to the `agent` worker only.
- [x] T002 Tests first (`runtime/test/budget.test.js`), then `runtime/src/budget.js`: the estimate; the reply's reserve; the plan (fixed parts, memory within a quarter, conversation within half of the rest, the latest message always, a cut starting at a person's message); too long; no limit.
- [x] T003 Tests first, then the tool-result counter and `tools.js`: half of what is left; the cut's last line; the note when nothing is left; a result that fits is unchanged.
- [x] T004 `agent.js` and `chat.js` use the plan; the too-long reply without a model call. `agent_stack`: a turn with a long conversation and a large tool result ends with an answer.
- [x] T005 The architecture document, `AGENTS.md`, the README.
- [ ] T006 `make check`; `make images IMAGES="runtime"`; `make stack-test STACK_TESTS=agent_stack`, then `schedule_stack` and `task_stack`.

## Dependencies

T001 → T002 → T003 → T004 → T005 → T006.
