# 0080. An https inference server on another machine keeps its name

- **Status**: Proposed
- **Date**: 2026-12-15
- **Feature**: specs/084-https-inference-elsewhere
- **Supersedes / Amends**: amends ADR 0071 (an https inference server
  on another machine is reached, not refused)

## Context

ADR 0071 put LiteLLM on internal networks, reaching the inference
server only through `router-out`, a forwarder to one address. An http
server on another machine is named `router-out` in LiteLLM's config,
but an https server's certificate names the server, so it was refused
until a way to keep its name was chosen (#197, a follow-up of #162).

## Decision

1. LiteLLM's config keeps an https server's address as written.
2. `router-out` carries the server's name as an alias on the router's
   network, as it already carries `host.docker.internal`, so the name
   finds `router-out` from LiteLLM, and TLS runs from LiteLLM to the
   server through the forwarder, byte for byte.
3. `sesh up` looks the name up once and `router-out` forwards to its
   first IPv4 address; a loopback, link-local, multicast, broadcast or
   unspecified address, or none, is refused. An https server by its
   address is refused.

## Alternatives

- **Two forwarders**: `router-out` keeps the name and a second
  forwarder, on a network with DNS, looks it up at each connection. It
  follows an address change without `sesh up`, but adds a service and a
  network, and the second forwarder's lookup is one more way for a
  changed DNS answer to point the router elsewhere.
- **A hosts entry** (`extra_hosts`) on `router-out` instead of an
  address in its command: the same pinning, but `router-out` would
  still look the name up, and Docker's DNS answers its own alias first
  on some engines.
- **Plain http only** (as before): nothing changes, and an operator
  with an https-only server has no way in.

## Consequences

- An https server on another machine works, its certificate checked
  by LiteLLM.
- A change of the server's address needs `sesh up` again; until then
  the router can't reach it (it fails closed, at the old address,
  where a certificate for the name is unlikely).
- The address is the one the machine running `sesh up` sees, which
  may differ from what the containers' DNS would have answered.
