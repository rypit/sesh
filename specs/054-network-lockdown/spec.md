# Feature Specification: Network lockdown

**Feature Branch**: `claude/network-lockdown`
**Created**: 2026-12-13
**Status**: Draft
**Input**: The person: "we should lock down the docker containers networks so they're only available where they are needed." And: "Just have the agent research how docker works." Threat model findings F11, F13 and F26 (stack exposure).

## Why

Every container is on its own networks (ADR 0011), and most networks are
`internal: true`, with no route out. Docker's documentation says that is
not the whole story:

- A container on an internal network can still reach services listening
  on the host's address on that network's bridge, unless the network's
  gateway mode is `isolated`, which assigns the bridge no address
  (docs.docker.com, "Port publishing and mapping", section "Isolated";
  Docker Engine 28.0.0 release notes, which added the mode for
  `--internal` networks). Checked on Engine 29.10.1: an `internal`
  network's container reached a server on the host's bridge address; an
  `isolated` one did not, and its peers and Compose's service names still
  worked.
- Open WebUI and Infisical each had an edge network, so a published
  port, and with it a route to the internet and to the host. Neither needs
  either: Open WebUI runs in offline mode (specs/008 research.md R3) and
  Infisical reaches nothing outside the stack. A port is not published for
  a container that is only on internal networks (checked), which is why
  they had an edge network at all.
- Engine 26.0.0 stopped containers on internal networks from resolving
  outside names through the host (CVE-2024-29018; checked: SERVFAIL).

## Requirements

- **FR-001**: Every internal network sets
  `com.docker.network.bridge.gateway_mode_ipv4: isolated`: the main stack,
  the stub, the inference stack, the eval stacks and the networks
  `sesh up` generates for each agent's runtime, browser and executor.
- **FR-002**: Open WebUI and Infisical are only on internal networks.
  Each is reached through a forwarder (`webui-port`, `infisical-port`)
  that is on an internal `*-front` network with the service and on the
  service's old edge network, and publishes the same loopback port as
  before (`SESH_WEBUI_PORT`, 3000; `SESH_INFISICAL_PORT`, 8222).
- **FR-003**: The forwarder is the gateway image's `sesh-gateway forward
  <port> <host:port>`: it listens on one port and copies bytes to the one
  place it was given, and nowhere else. It holds no secret, reads no
  request, runs read-only with no capabilities, and caps its connections.
- **FR-004**: The layout table (`crates/sesh-core/src/layout.rs`) lists
  the forwarders and the services with no way out; a test checks that
  those services are on no edge network, and `sesh doctor`'s
  `network-layout` checks the running stack against it.
- **FR-005**: sesh needs Docker Engine 28 or later. `sesh setup` and
  `sesh up` refuse an older engine before anything changes, saying what to
  update; an older engine would make the networks without the mode and
  say nothing.

## Out of scope (next steps from the threat model)

- LiteLLM, the gateway, ntfy, SearXNG and Miniflux still have a way out,
  because they need one (inference, Google and the weather, push, search,
  feeds). Narrowing each to the hosts it needs (an allowlisting proxy) is
  its own change (F13).
- On Docker Desktop for Mac, whether a container with a way out can reach
  a service on the Mac's own loopback through `host.docker.internal` is
  not said by Docker's documentation and couldn't be checked here (F11).
  A stack test that probes it on the person's Mac is its own change, as is
  not publishing the gateway's port 7000.

## Success criteria

- `docker compose config` accepts every combination of the Compose
  files, and each internal network in its output has the mode.
- From inside a service with no way out: no route but its own networks,
  no answer from the host, outside names do not resolve; through its
  forwarder the host reaches it on the same loopback port as before.
