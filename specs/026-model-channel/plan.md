# Implementation Plan: The gateway's model channel

**Branch**: `claude/inspiring-mccarthy-0cn860` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/026-model-channel/spec.md`

## Summary

The gateway gets one module, `model.rs`, that calls the alias router
for sesh's own single-purpose jobs, with a key of its own that reaches
only the `sesh-` aliases, on a network of its own with the router. A
purpose is code: fixed instructions, limits, a kind (text, vectors or
scores) and an alias. A call offers no tools and returns only
untrusted text or numbers. This feature ships three self-checks, which
`sesh doctor` runs, and the inference stack of specs/025 lets CI run
them against real models.

## Technical Context

**Language/Version**: Rust (gateway, CLI, shared types), `#![forbid(unsafe_code)]`

**Primary Dependencies**: none new

**Storage**: none new; one audit row per call

**Testing**: unit tests beside the code with a fake router; a new `channel_stack` on the inference stack; `network_stack`

**Target Platform**: the sesh stack (Docker Compose, Linux)

**Project Type**: service and CLI

**Performance Goals**: a call adds no more than the model's own time; one call at a time by default, background purposes after chat turns

**Constraints**: no tools on any call; no content in a header, the audit log or a log; the gateway's key reaches no chat alias and no other key a `sesh-` alias; one module reaches the router

**Scale/Scope**: about 900 lines of Rust and tests. One slice.

## Constitution Check

| Principle | How this holds |
| --- | --- |
| I. Control plane only trusted | the gateway is the caller; a model's reply is untrusted text or numbers and can't act |
| II. One way out | no agent, runtime or executor gains a route; the gateway's new route is to the router only, on a pair network |
| III. No secrets to agents | the new key is the gateway's alone, listed in `SECRETS`, never printed |
| IV. Per-user isolation | a call is for one person and carries only their content |
| V. Side effects need approval | a call changes nothing and offers no tools |
| VI. Agent-authored content | purposes are code; replies are typed `Untrusted`; nothing reads one as an instruction |
| VII. Local-first | the router and the models are the household's own |
| VIII. Adopt before build | the router already adopted; reached for models only through `model.rs` |
| IX. Swappable inference | only aliases name a model; the operator repoints each |
| X. Every guarantee is executable | each FR has a unit or stack test, the negative ones included |

**ADR 0033**: the gateway reaches the alias router through one module
with its own key; `sesh-` aliases are the gateway's; purposes are code
and can't act.

No gate fails. Nothing to justify under Complexity Tracking.

## Project Structure

```text
crates/sesh-core/src/lib.rs       ChannelSettings; channel aliases and their kinds
crates/sesh-core/src/layout.rs    the gateway-model network
crates/sesh-gateway/src/model.rs  purposes, the registry, the call, Untrusted
crates/sesh-gateway/src/pages/admin.rs   /admin/model/check
crates/sesh-cli/src/config.rs     sesh- aliases validated; sesh-vision's default
crates/sesh-cli/src/render.rs     router entries for the sesh- aliases
crates/sesh-cli/src/up/           the gateway's router key; chat keys exclude sesh- aliases
crates/sesh-cli/src/secrets.rs    GATEWAY_ROUTER_KEY
crates/sesh-cli/src/doctor/       model-channel
crates/sesh-cli/tests/stack/channel.rs   channel_stack
crates/sesh-cli/tests/principles.rs      the component map
deploy/compose.yaml               SESH_CHANNEL_KEY, the network
docs/                             ADR 0033, the architecture document and diagram, AGENTS.md
```

## Complexity Tracking

None.
