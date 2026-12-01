---
description: "Task list for feature 026: the gateway's model channel"
---

# Tasks: The gateway's model channel

**Input**: `specs/026-model-channel/` (spec, plan, research, contracts, quickstart)

**Tests**: required (constitution X); each is written before the code it checks.

- [ ] T001 ADR `docs/decisions/0033-model-channel.md`. `sesh-core`: `ChannelSettings` (`concurrency`, 1 to 8), the channel's aliases and their kinds, with tests.
- [ ] T002 Tests first, then `config.rs` and `render.rs`: `sesh-` aliases validated; `sesh-vision` defaults to `agent-main`'s model; router entries with the right mode and provider; chat aliases unchanged.
- [ ] T003 Tests first, then `layout.rs`, `deploy/compose.yaml`, `secrets.rs` and `up/`: the `gateway-model` network; `GATEWAY_ROUTER_KEY` limited to the `sesh-` aliases and given to the gateway; client keys limited to the chat aliases.
- [ ] T004 Tests first (a fake router), then `crates/sesh-gateway/src/model.rs`: purposes and the registry, `Untrusted`, the three kinds of call, refusals before sending, no tools, the headers and `user`, limits on the reply, failures.
- [ ] T005 Tests first, then the audit row per call, the semaphore and the background wait.
- [ ] T006 The three check purposes; `GET /admin/model/check`; `sesh doctor`'s `model-channel`, with tests.
- [ ] T007 `crates/sesh-cli/tests/stack/channel.rs` (`channel_stack`) and its CI job; `network_stack`'s expectations; the component map.
- [ ] T008 The architecture document and its diagram, `AGENTS.md`.
- [ ] T009 `make check`; `make images`; `make stack-test STACK_TESTS=channel_stack`, then `network_stack` and `inference_stack`.

## Dependencies

T001 → T002 → T003 → T004 → T005 → T006 → T007 → T008 → T009.
