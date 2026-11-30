# Implementation Plan: Open WebUI hardening

**Branch**: `claude/inspiring-mccarthy-0cn860` | **Date**: 2026-11-30 | **Spec**: [spec.md](spec.md)

## Summary

- **The relay passes only a plain reply** (R1). Open WebUI v0.13.5 acts
  on much more than `event` in an upstream reply: it runs returned tool
  calls with its own tools, switches models on `selected_model_id`, saves
  images and shows annotations as sources. The relay rebuilds every
  chunk, streamed or not, from an allowlist (text, reasoning, role,
  finish reason, usage, error message), then adds the gateway's live
  window. Each dropped kind is audited by type and count, with no content.
- **Open WebUI's tools never reach an agent** (R2). The relay removes
  `tools` and related fields from requests. Tool calls can't come back
  anyway (R1).
- **Open WebUI's ways out are pinned off** (R3). One table, `webui::PINS`:
  the `ENABLE_PLUGINS` master switch (Tools, Functions, tool servers and
  machines with it), empty connection lists, code execution, the code
  interpreter, channels, automations and their webhooks, apps, community
  sharing (on by default: it sends chats to an outside site), and skill
  sharing. `deploy/compose.yaml` follows the table.
- **No model writes a skill** (R4). `sesh up` turns built-in tools off on
  every model entry it makes. People's own skills keep working, as text
  in the prompt.
- **Replies can't load outside content** (R5). A content-security policy
  on Open WebUI limits images, media and frames to Open WebUI itself and
  the gateway's live window, for agents and `agent-main` alike.
- **`sesh doctor` checks it all** (R6): a new `webui-features` check that
  reads Open WebUI's running configuration and fails closed.

## Technical Context

**Language/Version**: Rust 1.100 (`#![forbid(unsafe_code)]`).

**Primary Dependencies**: none new. Open WebUI stays at v0.13.5.

**Storage**: none new. Model entry `meta` lives in Open WebUI's database.

**Testing**: unit tests in `sesh-gateway` (the reducer, the request
stripper, a hermetic relay test with a fake upstream) and `sesh-cli`
(pins against Compose, the overlay's policy, the doctor check against
`FakeHttp`, the model-entry update); `agent_stack` extended (R7).

**Target Platform**: the home server's stack.

**Project Type**: gateway and CLI changes, Compose settings, one ADR.

**Performance Goals**: the relay parses each SSE event once; no added
latency beyond that.

**Constraints**:
- **Allowlist, fail closed:** anything the relay doesn't recognise is
  dropped; anything the doctor can't read fails.
- **Open WebUI is reached only through `crates/sesh-cli/src/webui.rs`**
  (and by the gateway only through the relay).
- **No content in the audit** (ADR 0016): kinds and counts only.

**Scale/Scope**: 1 reducer and 1 request filter in the relay; 1 table
of about 18 pins; 1 model-entry function; 1 overlay change; 1 doctor
check; Compose settings; 1 ADR; architecture doc rows.

## Constitution Check

| Principle | Check |
|---|---|
| I. The control plane is the only trusted zone | **Strengthened.** Only the gateway can now put anything but text into a chat; Open WebUI no longer runs tools for an agent. |
| II. One way out | **Strengthened.** Open WebUI's own routes (tool servers, machines, plugins, code execution) are off and checked. |
| III. Agents never see secrets | Unchanged. The doctor uses the admin login the CLI already holds, and prints no value. |
| IV. Per-user isolation | **Strengthened.** Channels and skill sharing are off. |
| V. Side effects need approval | Unchanged. Prepares the approval card (specs/015): no runtime can draw one. |
| VI. Agent content never becomes instructions | **Strengthened.** No model can write a skill or an automation. |
| VII. Local-first | **Strengthened.** Community sharing is off; replies can't make the browser fetch outside content. |
| VIII. Adopt before build | Configuration of an adopted component, plus a filter in the existing relay. Open WebUI still has one module. |
| IX. Swappable inference | Unchanged. |
| X. Every guarantee is executable | Unit tests for each dropped kind, each pin, each doctor failure; `agent_stack` for the running stack. The browser enforcing the policy is checked by hand once per upgrade (research.md R7). |

**Gate**: passes. No principle changes, so no amendment. ADR 0024
records the relay's allowlist and the pinned settings, amending ADR 0014
(what the relay passes) and ADR 0012 (Open WebUI's role). Post-design
re-check: passes.

## Project Structure

### Documentation

```text
specs/017-webui-hardening/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md
├── contracts/
│   ├── relay.md     # what the relay forwards, both ways
│   └── doctor.md    # the webui-features check
└── checklists/requirements.md
```

### Source code

```text
crates/sesh-gateway/src/
├── relay.rs              # request filter; calls the reducer; audit rows
└── relay/reply.rs        # new: the plain-reply reducer (streamed and not)

crates/sesh-cli/src/
├── webui.rs              # PINS; model entry meta (builtin tools off)
├── webui/switches.txt    # new: reference copy of the v0.13.5 switches
├── up/compose.rs         # overlay always writes open-webui's policy
├── up/mod.rs             # calls the model-entry update
└── doctor/webui.rs       # new: the webui-features check

crates/sesh-cli/tests/stack/agent.rs   # agent_stack extended

deploy/compose.yaml                     # open-webui: the pins
docs/decisions/0024-open-webui-hardening.md
docs/architecture/solutions-architecture.md   # Open WebUI row, security model
```

**Structure Decision**: existing crates and modules. The reducer gets
its own file because it is the relay's security boundary and is tested
on its own. No component is added and nothing new talks to anything, so
the architecture diagram is unchanged.

## Complexity Tracking

None.
