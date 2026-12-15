# Spec: an https inference server on another machine

- **Feature**: 084-https-inference-elsewhere
- **Date**: 2026-12-15
- **Issue**: #197 ([rypit/sesh#197](https://github.com/rypit/sesh/issues/197)),
  a follow-up of the threat model (#162)
- **Decision**: ADR 0080 (amends ADR 0071: an https server on another
  machine keeps its name and is reached at the address `sesh up` found)
- **Builds on**: specs/073 (the router's one way out, `router-out`)

## Why

Since specs/073 LiteLLM reaches the inference server only through
`router-out`, a forwarder to one address. An http server on another
machine is named `router-out` in LiteLLM's config. An https server
can't be: its certificate names the server, and LiteLLM would refuse
`router-out`. So `sesh up` refuses an https server elsewhere, and an
operator whose GPU machine serves only https has no way in.

## What the operator sees

1. `inference.base_url = "https://gpu.example.org/v1"` works: `sesh up`
   looks the name up once and LiteLLM reaches the server by its name,
   checking its certificate as before.
2. If the server's address changes, running `sesh up` again picks up
   the new one.
3. `sesh up` refuses, saying why, a name with no IPv4 address, one at a
   loopback, link-local, multicast, broadcast or unspecified address, and
   an https server given by its address (its certificate names a host).

## Requirements

- FR-001 For an `https` server on another machine named by host,
  LiteLLM's config keeps `inference.base_url` as written.
- FR-002 `router-out` carries the server's name as an alias on the
  router's network, so the name finds `router-out` from LiteLLM.
- FR-003 `router-out` forwards to the server's first IPv4 address, as
  the machine running `sesh up` resolves it when it writes
  `compose/ways-out.yaml`; it looks up nothing itself.
- FR-004 That address is refused if it is loopback, unspecified,
  link-local (the cloud's metadata service included), multicast or
  broadcast; a name with no IPv4 address is refused.
- FR-005 An https server by its IPv4 address is refused, as is any
  IPv6 address. An http server and the host (`host.docker.internal`)
  are as before, and nothing else is looked up.

## Out of scope

- Following an address change without `sesh up`: the doctor doesn't
  compare the pinned address with the name's current one.
- An IPv6-only server: sesh's networks have no IPv6.
