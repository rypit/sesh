# 0063. The operator's shell doesn't switch the stack's protections

- **Status**: Proposed
- **Date**: 2026-12-13
- **Feature**: specs/065-operator-env
- **Supersedes / Amends**: none
- **Amended by**: ADR 0071 (Compose gets only the variables sesh names; image overrides are a test stack's only)

## Context

The threat model (F22) found that `sesh up` passed two variables from
the operator's shell into the household stack: the gateway's test
switch and any Chromium flags for each agent's browser.

## Decision

The gateway's test switch is fixed off in `deploy/compose.yaml`; only
stub mode's relaxations and the eval project turn it on. The browser
takes no flags from the environment.

## Consequences

- A stray variable in the operator's shell can't turn on the test
  features or loosen the browser.
- Debugging the browser with extra flags means editing `start.sh` in a
  development build.
- Image overrides still come from the shell, for CI and the eval; how
  to limit them is left for a decision.
