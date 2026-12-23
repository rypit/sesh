# Implementation Plan: A chat hears what came of its agent's earlier asks

**Branch**: `claude/chat-hears-settled-asks-jsk8mp` | **Date**: 2026-12-23 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/111-chat-hears-settled-asks/spec.md`

## Summary

`Kernel::start_chat` takes the agent's notices (`Kernel::notices`:
settled asks, changes a restart left unknown, sessions given back),
which marks them told, and returns them in `Started::notices`. The relay
(`core/relay/mod.rs`, `chat`) never reads that field, so in a real chat
they are lost. A background run's request carries them
(`core/seams/runtime.rs`, `run_messages`). The test stack's chat route
hands them back to its caller (`core/commands.rs`) and the eval does not
go through the relay, so no test and no eval sees the gap.

The fix is two small changes in the gateway's core. The notices' block
(its heading and one line a notice) gets one definition beside the
notices themselves, in `core/effects.rs`, which `run_messages` uses in
place of its own lines. The relay asks the same definition for the block
of `started.notices` and adds it to the gateway's blocks, after the
identity, the time and the context, so it comes before anything the chat
app sent. With no notice there is no block and the request is what it is
today. A relay test that fails on main comes first.

## Technical Context

**Language/Version**: Rust (stable), in the gateway's core; `#![forbid(unsafe_code)]` as everywhere in the trusted plane.

**Primary Dependencies**: none new. No crate, no change to the runtime (`runtime/`), which already reads every system message of the gateway's as instructions (`runtime/src/chat.js`, `parts`), as it does a background run's notices.

**Storage**: none new. No table, no column: `asks.delivered_at` and `operations` are read and written as today, by `Kernel::notices` alone.

**Testing**: `cargo test -p sesh-gateway --lib relay` for the relay's tests, with the runtime faked at its HTTP seam (`core/relay/tests.rs`, `fake_runtime`, which keeps every request body it was sent); `cargo test -p sesh-gateway --lib effects` and `seams::runtime` for the block; `make check` for everything. The tests' Postgres is `make test-db`.

**Target Platform**: the gateway, in its container; the tests on a developer's machine or a coding session's.

**Project Type**: a fix in one service's core.

**Performance Goals**: nothing measurable changes. A chat turn with a notice sends one more short system message; a turn without sends what it sends today.

**Constraints**: nothing else changes (FR-009): when notices are taken, a background run's request (byte for byte), the test chat route, the reply and the cards. The block holds only the gateway's fixed words and a feature's and an action's names (FR-006).

**Scale/Scope**: two source files touched for behaviour (`core/effects.rs`, `core/relay/mod.rs`), one for reuse (`core/seams/runtime.rs`), two test files; some 40 lines of code and three tests.

## Constitution Check

*GATE: passed before Phase 0; re-checked after Phase 1 (unchanged).*

- **I. The control plane is the only trusted zone**: the change is inside the gateway's core. The runtime gains nothing but one more line of the gateway's in a request it already receives. PASS.
- **II. One way out**: no tool, no route, no new path to an agent: the same chat request to the same runtime. PASS.
- **III. Agents never see secrets**: a notice holds fixed words and a feature's and an action's names (`core/effects.rs`, `words`); no argument of the stored call, no result, no card's address. PASS.
- **IV. Per-user isolation**: `Kernel::notices` takes only the calling agent's rows, in a transaction bound to its owner; the relay starts a chat only for the agent's owner. A test sends another person's chat and finds nothing of it. PASS.
- **V. Side effects need approval**: untouched. The agent hearing that an ask was declined makes it less likely to ask again; no approval is given or skipped by a notice. PASS.
- **VI. Agent-authored content never becomes trusted implicitly**: the block is the gateway's own words, so it may stand among the gateway's instructions, as it does in a background run. Nothing an agent, a person or an outside source wrote is in it (FR-006); the test checks the block's exact text. PASS.
- **VII. Local-first**: untouched. PASS.
- **VIII. Adopt before build**: no component added or reached differently; the component map is untouched. PASS.
- **IX. Swappable inference**: untouched. PASS.
- **X. Every guarantee is executable**: the guarantee "a chat's agent is told" gets its test at the relay, failing first (FR-008); the block's one definition is checked by a background run's test and the relay's reading the same text. PASS.
- **XI. sesh knows what it did**: strengthened where it was silently broken: "a restart leaves it unknown and the agent is told" now holds when the agent's next run is a chat (spec User Story 2). PASS.
- **Development Workflow**: specify, clarify, plan, tasks, analyze, checklist, then implement, test first.

No ADR is needed (AGENTS.md step 3): no principle, component boundary,
scoping or approval rule, and nothing of the threat model changes. The
chat's request already carries the gateway's blocks; this adds the one
a background run already has. No amendment to the constitution.

## Decisions

### D1. One definition of the notices' block, beside the notices (FR-003)

`core/effects.rs` gains the block: the heading `Notices from the
gateway:` as a constant and a function from `&[Words]` to
`Option<String>` (none for an empty list; else the heading, then `- `
and each notice's text on its own line). `run_messages` calls it and
pushes the result as its system message, so a background run's request
is byte for byte what it is today; its existing test proves that, with
an assertion on the block's exact text added first. See
[research.md](research.md) R1 for why there and not in the relay or the
runtime seam, and [contracts/chat-request.md](contracts/chat-request.md)
for the text.

### D2. The relay adds the block last of the gateway's blocks (FR-001, FR-002, FR-005)

In `chat`, after the context is gathered: `blocks` is the identity, the
time, the context if any, then the notices' block if any.
`forwarded_body` already puts `blocks` in order before everything the
chat app sent, and is not changed. With no notice the list is what it is
today, so the request is too. Research R2 (where in the request), R3
(why a system message).

### D3. The failing test first, at the chat listener (FR-008)

`core/relay/tests.rs`, with the existing `relay`, `send` and
`fake_runtime`: an ask made through the probe feature's asking action,
declined by its owner (`Kernel::answer`), then a chat message as the
owner. The test reads the body the fake runtime was sent and asserts
the system message holding the block, its exact text, and that it stands
after the gateway's other blocks and before the chat app's first
message. On main it fails at "no message holds the block". The same
test then sends a second message and finds no block (FR-004), and
before either, a chat as another account is refused and takes nothing
(FR-007). Two more tests: one with a restart's unknown change and a
session given back (User Story 2), one with nothing to tell, whose
request is compared with the one `forwarded_body` makes from today's
three blocks (FR-005).

### D4. The relay's description says so (FR-010)

The module's opening comment in `core/relay/mod.rs`, "What reaches the
runtime", names the notices after the context; `Started::notices`' and
`run_messages`' comments point at the one definition. No document
outside the code describes the chat's request line by line, so none
changes; `docs/architecture/solutions-architecture.md` is about
components and what talks to what, which do not change.

## Project Structure

### Documentation (this feature)

```text
specs/111-chat-hears-settled-asks/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   └── chat-request.md
├── checklists/
└── tasks.md
```

### Source Code (repository root)

```text
crates/sesh-gateway/src/core/effects.rs        # the notices' block: heading and lines, one definition
crates/sesh-gateway/src/core/seams/runtime.rs  # run_messages uses it; its test names the exact text
crates/sesh-gateway/src/core/relay/mod.rs      # chat adds the block to the gateway's blocks; the module's words
crates/sesh-gateway/src/core/relay/tests.rs    # the three tests, the first failing on main
```

**Structure Decision**: the gateway's core only, in the modules that
already own each part: notices in `core/effects.rs`, a chat's request in
`core/relay/`, a background run's in `core/seams/runtime.rs`. No new
module: the one module for a whole turn is the later spec's.

## Complexity Tracking

No violation to justify.
