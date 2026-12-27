# 0052. Isolated internal networks; no way out for Open WebUI and Infisical

- **Status**: Proposed; Open WebUI part superseded by 0117
- **Date**: 2026-12-13
- **Feature**: specs/054-network-lockdown
- **Supersedes / Amends**: ADR 0011 (an internal network also has no address on the host's side; Open WebUI and Infisical lose their edge networks)
- **Amended by**: ADR 0071 (LiteLLM, ntfy, SearXNG and Miniflux have no way out of their own either)

## Context

ADR 0011 put each service on its own networks, most of them internal.
Docker's documentation says an internal network has no route out but
still lets its containers reach services on the host's address on that
network's bridge; only the `isolated` gateway mode (Engine 28.0.0, for
internal networks) takes the address away. And Open WebUI and Infisical
had edge networks, and with them the internet and the host, only so that
their ports could be published: Docker publishes no port for a container
that is only on internal networks. Neither needs to reach anything
outside the stack.

The threat model (findings F11, F13, F26) named these as the stack's
widest exposure.

## Decision

1. **Every internal network is `isolated`** (`com.docker.network.bridge.gateway_mode_ipv4: isolated`),
   in every Compose file and in the networks `sesh up` generates.
2. **Open WebUI and Infisical have no way out.** Each is only on
   internal networks. A forwarder (`webui-port`, `infisical-port`), the
   gateway image running `sesh-gateway forward`, sits on the service's
   internal `*-front` network and on its old edge network and publishes
   the same loopback port. It copies bytes to the one place it was given,
   holds nothing and reads nothing.
3. **Docker Engine 28 or later.** `sesh setup` and `sesh up` refuse an
   older engine, which would make the networks without the mode and say
   nothing.

## Consequences

- A compromised Open WebUI or Infisical can reach only its own
  database, its own Redis and the services on its internal networks: not
  the internet, not the host, not the Mac's loopback ports.
- The forwarder can reach the internet (it is on an edge network) but
  is told one place and cannot be told another.
- Two more containers, of a few megabytes' memory each.
- Docker Desktop and OrbStack older than Engine 28 must be updated.
- Still open: the services that need a way out (LiteLLM, the gateway,
  ntfy, SearXNG, Miniflux) keep a full one until an allowlisting proxy;
  and whether Docker Desktop lets those reach the Mac's loopback through
  `host.docker.internal` is for a stack probe on the Mac.
