---
description: "Task list for feature 025: an inference stack for tests"
---

# Tasks: An inference stack for tests

**Input**: `specs/025-inference-stack/` (spec, plan, research, contracts, quickstart)

**Tests**: required (constitution X); each is written before the code it checks.

- [x] T001 Try the server and models in Docker and through the pinned router; record the shapes (research R1 to R3). ADR `docs/decisions/0032-inference-stack.md`.
- [x] T002 `deploy/inference.Dockerfile`, `deploy/inference/start.sh`, `models.sha256`, `MODELS.md`: the server pinned by digest, each model by revision and hash; `scripts/dev-images.sh` and `make images` build `sesh-inference:dev`.
- [x] T003 Tests first, then `crates/sesh-cli/src/inference_stack.rs`: parsing `SESH_INFERENCE_STACK` (`all`, a list, unknown names), the four aliases and their ports, modes and router models.
- [x] T004 Tests first, then `render.rs`: the inference stack's entries replace or join the stub's; unchanged without `SESH_INFERENCE_STACK`.
- [x] T005 Tests first, then `deploy/compose.inference.yaml`, `layout.rs` (the test-only `inference` network) and `up/`: the overlay and service only when asked; refused outside stub mode and in strict mode; the memory cap; nothing of it in `compose.yaml` (`make check`'s `no-inference-stack-in-production`).
- [x] T006 `crates/sesh-cli/tests/stack/inference.rs` (`inference_stack`): no inference stack container by default; with `SESH_INFERENCE_STACK=all` the four calls through the router, embeddings and rerank repeated 20 times identically, streamed chat, chat with tools offered, one agent turn through a runtime, no route out, the size and time caps. `production_stack`: no inference stack container.
- [x] T007 CI: build and cache the image; the `inference_stack` job.
- [x] T008 The architecture document, `AGENTS.md`, the component map in `principles.rs`, specs/027's research (the router question answered).
- [x] T009 `make check`; `make images IMAGES=inference`; `make stack-test STACK_TESTS=inference_stack`, then `production_stack`.

## Dependencies

T001 → T002 → T003 → T004 → T005 → T006 → T007 → T008 → T009.
