# Implementation Plan: Agents SDK runtime

**Branch**: `claude/inspiring-mccarthy-0cn860` | **Date**: 2026-11-30 | **Spec**: [spec.md](spec.md)

## Summary

- **One workerd process per agent, three workers** (research R1):
  `ingress` checks the agent's API key and serves the chat endpoint;
  `agent` is the Agents SDK `Agent`, which holds no secret; `egress` is
  its only way out, forwarding to exactly the gateway and the model
  router and adding each one's credential itself.
- **Stateless** (R2): SQLite for the SDK's own records on a `tmpfs` in a
  read-only container; Open WebUI sends the whole conversation each turn.
- **The chat endpoint** (R3) streams OpenAI-style chunks or returns one
  reply, calls the router's alias, stops after 10 tool steps, and stops
  when the person stops the reply.
- **Tools** are exactly the gateway's MCP tools (R4). Two guards keep
  the SDK's optional modules out: a source allowlist in `make check`, and
  a bundle check in the image build (R5). Three build shims replace
  platform-only imports (R6).
- **Memory recall** moves into the runtime, with the same gateway call
  and untrusted block as specs/011 (R7). **Elicitation:** URL mode only,
  never trusted (R8).
- **Image:** a `runtime` target sharing the executor's base and workerd
  layers; the runtime's unit tests run in its build (R9).
- **Operator:** `--runtime agents-sdk`, `runtime.rs` in place of the
  previous module, `sesh up` moves older agents, and the doctor checks
  that no credential is ever stored (R10).
- **Every trace of the previous runtime goes**, past specs and ADRs
  included, and a `make check` guard keeps it gone (R11).

## Technical Context

**Language/Version**: Rust 1.97 for the CLI (trusted plane, `#![forbid(unsafe_code)]`); JavaScript (ES modules) inside the untrusted runtime (ADR 0002), on Node 26 for the build and tests and workerd 1.20261125.1 at run time.

**Primary Dependencies**: `agents` 0.33.0, `ai` 7.0.168, `@ai-sdk/openai-compatible` 3.0.89, `zod` 4.6.7, `esbuild` 0.28.2 and `workerd` 1.20261125.1 (dev), all pinned exactly and at least two weeks old. No new Rust dependency.

**Storage**: none that persists (R2).

**Testing**: `node --test` in the image build; Rust unit tests; the stack tests on the new runtime (R13).

**Target Platform**: the home server's Compose stack (Linux containers, arm64 and amd64).

**Project Type**: a new untrusted runtime package (`runtime/`), CLI changes, an image target, and a repository-wide removal.

**Performance Goals**: first streamed token no slower than the previous runtime's in `agent_stack` with the stub; at rest, at most 256 MB per runtime.

**Constraints**:
- **Credentials:** never in the `agent` worker, never on disk (FR-005).
- **No hosted services** (FR-012): no Cloudflare account, no hosted gateway, no telemetry.
- **One module** reaches the runtime's configuration: `crates/sesh-cli/src/runtime.rs`.
- **The previous runtime's name** appears nowhere in the repository afterwards, including the upgrade code (R10, R11).

**Scale/Scope**: about 600 lines of JavaScript in `runtime/` with its tests; one Rust module replaced; about 70 files reworded; one ADR; a constitution amendment.

## Constitution Check

| Principle | Check |
|---|---|
| I. The control plane is the only trusted zone | Unchanged boundary. The runtime is untrusted; the gateway re-checks every call. Elicitation answers are never trusted (R8). |
| II. One way out | **Strengthened.** No built-in tools exist to switch off; the egress worker refuses any host but two, inside the runtime, on top of the pair networks; the build refuses optional modules. |
| III. Agents never see secrets | **Strengthened.** The code that handles model output holds no credential at all (R1); the doctor checks none is stored (R10). |
| IV. Per-user isolation | Unchanged. One runtime per agent; the relay's owner check stands; two chats share no conversation (R2). |
| V. Side effects need approval | Unchanged. Approvals stay in the gateway; elicitation is URL mode only. |
| VI. Agent content never becomes instructions | Unchanged. Recalled facts stay in the untrusted block (R7). |
| VII. Local-first | Holds: no hosted service; the platform-only imports are stubbed (R6). |
| VIII. Adopt before build | The runtime is an adopted SDK with sesh's glue (about 600 lines), replacing a larger adopted product plus a plugin. Recorded in ADR 0026. |
| IX. Swappable inference | Unchanged: the router's alias only. |
| X. Every guarantee is executable | Every runtime check moves to the new runtime; new negative tests for stored credentials, the build guards and the egress allowlist (R13). |

**Gate**: passes. The technology constraints change (constitution 2.2.0,
MINOR) and ADR 0026 supersedes ADR 0012 and amends ADRs 0002 and 0015
(R12). Post-design re-check: passes.

## Project Structure

### Documentation

```text
specs/019-agents-sdk-runtime/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md
├── contracts/
│   ├── runtime.md   # the runtime contract
│   └── cli.md       # --runtime agents-sdk, sesh up, the doctor
└── checklists/requirements.md
```

### Source code

```text
runtime/                          # new: the untrusted agent runtime (JavaScript)
├── package.json, package-lock.json, audit-ignore.toml
├── workerd.capnp                 # three workers, bindings per worker
├── build.mjs                     # esbuild with the shims and the bundle guard
├── src/
│   ├── ingress.js                # API key, routes, /health
│   ├── agent.js                  # the Agent: MCP, model calls, chat, recall
│   ├── egress.js                 # two hosts, credentials added here
│   ├── chat.js                   # message conversion and SSE framing
│   ├── recall.js                 # the untrusted recall block
│   └── shims/                    # cloudflare:email, mimetext, @vercel/oidc
└── test/                         # node --test

deploy/sesh.Dockerfile            # runtime-bundle stage, runtime target
scripts/dev-images.sh             # builds runtime
scripts/npm-check.py              # covers runtime/: licences, advisories, imports
Makefile                          # the name guard in check
deny.toml                         # MIT-0, CC-BY-4.0

crates/sesh-cli/src/
├── runtime.rs                    # replaces the previous module: env file, service, names
├── agent.rs, main.rs             # --runtime agents-sdk
├── up/compose.rs, up/mod.rs      # the service, the env file, the upgrade
├── doctor/agents.rs              # agent-runtimes
└── secrets.rs                    # readers
crates/sesh-core/src/layout.rs    # runtime-<agent>
crates/sesh-cli/tests/stack/      # the stack tests on the new runtime

deploy/<previous plugin>          # removed
docs/decisions/0026-agents-sdk-runtime.md
docs/architecture/solutions-architecture.md, docs/architecture/diagram.jsx, docs/architecture.svg
.specify/memory/constitution.md, AGENTS.md, README.md
specs/*, docs/decisions/*, docs/research/*   # reworded (R11)
```

**Structure Decision**: `runtime/` sits beside `executor/` at the
repository root: both are untrusted JavaScript packages built into
images. Nothing new talks to anything new: the runtime has the same
networks and peers as the previous one. The diagram changes only the
component's name.

## Complexity Tracking

None.
