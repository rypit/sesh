---
description: "Task list for feature 029: inference configuration is required at setup"
---

# Tasks: Inference configuration is required at setup

**Input**: `specs/029-inference-setup/` (spec, plan)

**Tests**: required (constitution X); each is written before the code it checks.

- [x] T001 ADR `docs/decisions/0035-inference-setup.md`. `sesh-core`: `ChannelSettings.context`, with a test.
- [x] T002 Tests first, then `config.rs`: `[context]` and its validation; `missing_inference`; `context_limits` (stub, the inference stack, `sesh-vision` following `agent-main`).
- [x] T003 Tests first, then `init.rs` and `main.rs`: the flags; an incomplete result is refused and nothing is written; `--stub` needs none.
- [x] T004 Tests first, then `up/`: an incomplete install is refused before any Compose or database call; the gateway's settings hold the limits. `doctor/`: `inference-setup`.
- [x] T005 Tests first (the fake router), then `model.rs`: `TooLong`; the estimate; the reply's budget; texts and passages cut at a character boundary; no limit known sends as before.
- [x] T006 `channel_stack`: the gateway's settings hold a limit for each channel alias. The architecture document, `AGENTS.md`, the README's setup lines, specs/028's ADR number.
- [x] T007 `make check`; `make images IMAGES="gateway"`; `make stack-test STACK_TESTS=channel_stack`, then `search_stack` and `production_stack`.

## Dependencies

T001 → T002 → T003 → T004 → T005 → T006 → T007.
