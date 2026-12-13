# 0065. The secret store's port opens only while sesh uses it

- **Status**: Proposed
- **Date**: 2026-12-13
- **Feature**: specs/067-host-ports
- **Supersedes / Amends**: amends 0052 (`infisical-port` no longer starts with Infisical)

## Context

The threat model (F11) found that Docker Desktop's `host.docker.internal`
lets a container reach the ports sesh publishes on the Mac's loopback.
Infisical's port was one of them, open all the time though only the CLI
uses it, and only to set the store up or rotate a login.

## Decision

1. `infisical-port` is in the Compose profile `secret-setup` and nothing
   depends on it. The CLI starts it by name before it talks to Infisical
   and stops it after, even when a call fails.
2. `sesh doctor` fails (`secret-store-port`) while it runs; `sesh up`
   closes it again.
3. The gateway's 7000 and the other published ports stay, each behind its
   own token or login; the strict stack test now probes them through
   `host.docker.internal`.

## Consequences

- Infisical's own web page isn't reachable between commands. To open it,
  start the port by hand (`docker compose -p sesh up -d infisical-port`);
  `sesh doctor` fails until it's stopped again.
- A `sesh` command that crashes between opening and closing can leave it
  open; the doctor says so, and the next `sesh up` closes it.
