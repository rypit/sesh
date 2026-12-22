# Implementation Plan: Runs that fit a small local model

**Branch**: `claude/project-thread-tpa8mp` | **Date**: 2026-12-21 | **Spec**: [spec.md](spec.md) | **ADR**: 0100

**Input**: Feature specification from `specs/104-small-model-runs/spec.md`

## Summary

Five changes to how a run reaches the model, each in the core except
where named: a chat stops its agent's background run (`End::MadeWay`);
the scheduler's loop starts each due run without waiting on others; a
job's run names the tools its step may use and the runtime keeps only
those; the time leaves the identity block for a line of its own that
opens the latest user turn, and a job's "so far" notes go there too; a
job step's sitting cut short by its limit gets another sitting.

## Technical Context

**Language/Version**: Rust (stable, `#![forbid(unsafe_code)]`), JavaScript in the runtime (workerd, untrusted).
**Primary Dependencies**: tokio, tokio-postgres, axum (gateway); the AI SDK `streamText` (runtime).
**Storage**: Postgres; `runs.state`/end strings gain `made_way` (no other table change).
**Testing**: `cargo test` (kernel, runs, job, relay, seams), the runtime's unit tests (`runtime/test`), principles.rs, CI stack groups.
**Target Platform**: the household Mac (Docker Desktop); CI on Linux.
**Project Type**: the gateway (web service) and the agent runtime.
**Performance Goals**: a chat starts within 2 s of arriving during a background run (test harness).
**Constraints**: nothing the gateway guarantees may rest on the runtime's filtering (it is untrusted); one background run per agent stays.
**Scale/Scope**: one household, a few agents.

## Constitution Check

- **I. Control plane trusted**: the tool list sent to the runtime is a saving only; the kernel and the job's `allows` still refuse a call outside the step. PASS.
- **II. One way out**: no new route; the runtime still reaches only the gateway and the router. PASS.
- **V. Side effects need approval**: unchanged; a made-way run's in-flight call finishes in the kernel with its ask and audit as today. PASS.
- **VI. Content is data**: the "so far" notes move out of the system prompt into the user turn under the untrusted heading: stronger. PASS.
- **VIII. Each component through one module**: no new component. PASS.

## Decisions

### D1. A chat makes its agent's background run make way (FR-001 to FR-003)

- `Kernel` holds a per-agent `tokio::sync::Notify` (`core/runs/mod.rs`, `make_way(agent)` / `way_for(agent)`).
- The relay calls `make_way` before it waits for `start_chat`.
- `Scheduler::go` races `runtime.run` with its time limit and with `way_for(agent)`. On the notify it drops the runtime's request (the runtime's `streamText` has `abortSignal: request.signal`), and ends the run `End::MadeWay`.
- `End::MadeWay` (`"made_way"`): a job's source counts it as a sitting that waited (not a try); any other source handles it as `End::Limit`. Nothing is posted.

### D2. The scheduler's loop doesn't wait on runs (FR-004)

- `Scheduler::pass` starts what is due as `tokio::spawn`ed tasks and returns; the runs' own `lock_agent` and `busy` keep one run per agent. The supervisor's loop (`core/deferred.rs`) calls `pass`.
- `Scheduler::tick` stays as it is (starts and waits) for the tests that step the scheduler; both share `due_now` and `start`.

### D3. A job's run names its tools (FR-005, FR-006)

- `RunSource::tools(cx, id) -> Tools` (default `Tools::All`), with `Tools::{All, None, Reads(Option<String>)}`; the job's source answers from its step.
- `RunRequest.tools: Option<Vec<String>>`, worked out by the core from `Tools` and the agent's offered tools (`agents::offered`, the reads by `Does::Read` or `InJob::Reads`, the notes by `InJob::Note`, never the source's own feature, the named change, `execute` if the agent has scripts).
- `seams/runtime.rs` sends it as the header `x-sesh-tools` (a JSON list); `runtime/src/tools.js` keeps only those names when the header is there.

### D4. The time and the notes leave the system prompt (FR-007, FR-008)

- `sesh_core::identity::block` no longer has the `Now:` line; `identity::now(when, zone)` gives `"Now: … ."` and `sesh_core::NOW_PREFIX = "Now: "`.
- The relay and the scheduler send it as a system message of its own; the runtime (`chat.js parts`, `context.js`) takes the first system message that starts with `NOW_PREFIX` out of the instructions and opens the latest user turn with it, before the context block. principles.rs checks the JS constant is the Rust one.
- `run_messages`: `so_far` goes in the user message, after the request under its own untrusted record header, not as a system message.
- The eval's harness (`sesh-cli/src/eval/run_loop.rs`) and the stub (`sesh-stub-llm`) read the time where it now is.

### D5. A time-limited sitting gets another sitting (FR-009)

- `features/job/source.rs` `ended`: `End::Limit` with `step.sittings + 1 < sittings_a_try` keeps the note and returns; otherwise it fails as `Why::Broke`, as today.

## Project Structure

### Documentation (this feature)

```text
specs/104-small-model-runs/
├── spec.md
├── plan.md
├── checklists/requirements.md
└── tasks.md
```

### Source Code (repository root)

```text
crates/sesh-core/src/identity.rs, lib.rs            # D4
crates/sesh-gateway/src/core/runs/{mod,scheduler,source}.rs   # D1, D2, D3
crates/sesh-gateway/src/core/relay/mod.rs           # D1, D4
crates/sesh-gateway/src/core/seams/runtime.rs       # D3, D4
crates/sesh-gateway/src/core/deferred.rs            # D2
crates/sesh-gateway/src/features/job/source.rs      # D1, D3, D5
runtime/src/{tools,chat,context,agent}.js, runtime/test/  # D3, D4
crates/sesh-cli/src/eval/run_loop.rs, crates/sesh-stub-llm/src/main.rs  # D4
crates/sesh-cli/tests/principles.rs                 # D4
docs/decisions/0100-*.md                            # the ADR
```

**Structure Decision**: no new module; each change sits where the behaviour it changes already lives.

## Complexity Tracking

None: no principle is bent.
