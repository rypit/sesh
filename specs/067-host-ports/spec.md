# Spec: The secret store's port is open only while sesh uses it

- **Feature**: 067-host-ports
- **Date**: 2026-12-13
- **Threat model**: finding F11
- **Decision**: ADR 0065 (amends ADR 0052)

## Why

sesh publishes its ports on the host's loopback only. On Docker Desktop,
`host.docker.internal` forwards to that loopback, so a container with an
edge network can reach every published port. The isolation tests never
probed it. The worst of these was Infisical's port (8222): it fronts the
secret store, and only the CLI uses it, during `sesh up` and a rotation.

## What changes

- `infisical-port` is in the Compose profile `secret-setup`, and
  Infisical no longer depends on it, so no `up` starts it unless it names
  it. The CLI starts it by name before it talks to Infisical and stops it
  after, whether or not the calls worked (`infisical::with_port`): in
  `sesh up` (the setup, then sesh's own admin login) and in
  `sesh secret rotate` (the gateway's secret-store login, and the check
  after the store is recreated).
- `sesh down` names the profile, so a stopped `infisical-port` goes too.
- `sesh doctor` no longer expects `infisical-port` to run; a new check,
  `secret-store-port`, fails while it runs.
- The strict stack test asserts the port refuses after `sesh up`, then
  probes the host's published ports through `host.docker.internal` from
  every container: none from a service with no edge network, and never
  8222. It prints what edge services reach, which their tokens guard.

## Requirements

- FR-001 After `sesh up` or a rotation, nothing listens on Infisical's
  loopback port.
- FR-002 The port is closed again when a call to Infisical fails.
- FR-003 `sesh doctor` fails while the port is open.
- FR-004 No container reaches the secret store's port through the host.

## Kept, and why

- The gateway's port 7000 stays published: it is the MCP endpoint the
  README gives for clients on this Mac, each agent with its own token. A
  container that reaches it through `host.docker.internal` still needs an
  agent's token.
- 3000 (Open WebUI), 4000 (router), 7002 (approvals), 7005 (admin) and
  8090 (ntfy) stay: each has its own login or token. Moving the CLI's
  admin and router calls inside Docker is a larger change, left for later.

## Not checked here

Docker Desktop on a Mac: the stack tests run on Linux, where
`host.docker.internal` doesn't resolve, so the probe can only fail there
if that changes.
