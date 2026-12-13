# Spec: The operator's shell doesn't switch the stack's protections

- **Feature**: 065-operator-env
- **Date**: 2026-12-13
- **Threat model**: finding F22 (the part that needs no decision)
- **Decision**: ADR 0063

## Why

`deploy/compose.yaml` took two values from whatever shell ran `sesh up`:
`SESH_GATEWAY_TEST_FEATURES` (the test-only features and the eval's test
chat route) and, for each agent's browser, `SESH_BROWSER_FLAGS` (any
Chromium flag, such as one that turns its sandbox or proxy off). A
variable left in a profile file, or set by another tool, would quietly
weaken the household's stack.

## What changes

1. The gateway's `SESH_GATEWAY_TEST_FEATURES` is `"0"` in
   `deploy/compose.yaml`. Stub mode's `compose.relax.yaml` still sets
   `"1"`, and the eval project sets its own, so tests are unchanged.
2. The browser service has no `SESH_BROWSER_FLAGS`, and
   `deploy/browser/start.sh` adds no flags from its environment.

## Requirements

- FR-001 No shell variable turns the gateway's test features on.
- FR-002 No shell variable adds a Chromium flag.

## Left for a decision

- Image overrides (`SESH_GATEWAY_IMAGE`, `SESH_BROWSER_IMAGE` and the
  rest), which CI and the eval rely on: clearing the environment and
  passing an allowlist, or a `sesh doctor` warning when one is set.
