# Implementation Plan: A chat turn that starts the same way each time, so the model's server can reuse what it already read

**Branch**: `claude/project-thread-qhpkur` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/121-steady-turn-start/spec.md`, with the owner's three answers of 2026-12-25 (its Clarifications)

## Summary

On main after spec 120 a long chat makes the model's server read it
again from near its start on most turns: the runtime cuts the history
to the newest messages that fit, so its first message changes every
turn once a chat is long; the gateway's notices are system text and
come and go; and the context block opens the latest message, then
drops out of it, while its found lines change with every message
(research R1).

This plan:

- drops memory's found lines from its before-a-turn text, and says in
  memory's words that the agent recalls what it needs (FR-001, FR-011;
  research R6);
- cuts a long chat in steps: the cut points sit at fixed places in the
  conversation, half a share apart, so the same conversation is cut at
  the same message until it has grown by another half share; the share
  is reckoned without the context, so a change to memory doesn't move
  the points (FR-003 to FR-005; research R2, R3);
- puts the context at the start of the kept history, in the first kept
  message, and the time and the notices at the start of the latest
  message; nothing that changes from turn to turn stays in the system
  text (FR-006 to FR-009; research R4, R5);
- moves the notices' heading into `sesh_core` (`NOTICES_HEADER`), so
  the runtime finds that block by it, as it finds the context and the
  time, and `principles.rs` keeps the two texts one;
- writes ADR 0116, which amends ADR 0109 (decision 2: where the
  notices are read) and specs/071's rule on where the context goes
  (research R5, R8).

Tests come first: the runtime's pure functions (`budget.js`, `chat.js`,
`context.js`) under `node --test`, among them a simulated long chat in
which at least 9 turns of 10 keep the request before the last exchange
(SC-001); memory's before-a-turn text through the kernel; the
principles test for the notices' heading; the stub's reading of a
request whose latest message opens with notices.

## Technical Context

**Language/Version**: Rust (stable, pinned), `#![forbid(unsafe_code)]`, in the gateway's core, the memory feature, `sesh-core` and the stub; JavaScript (Node 26, workerd) in the untrusted runtime (ADR 0002).

**Primary Dependencies**: none new. The runtime's AI SDK as it is.

**Storage**: none. Nothing is kept between turns (the runtime holds no chat, specs/019 FR-020).

**Testing**: `cd runtime && npm test`; `cargo test -p sesh-feature-memory`, `-p sesh-gateway-core` (request and notices), `-p sesh-core`, `-p sesh-stub-llm`, `-p sesh-features` (conformance), `-p sesh-cli --test principles --test specs`; `make check`. Stack groups in CI as they run today.

**Target Platform**: the agent runtime's container (workerd) and the gateway's.

**Project Type**: one service's runtime, its core's request and one feature.

**Performance Goals**: in a chat past its share, at least 9 turns in 10 send the model the same request as the turn before up to the previous exchange (SC-001); a turn with notices and the turn after send the same system text (SC-002).

**Constraints**: the context stays in one of the person's messages under the untrusted heading, never system text (threat model F8, specs/071); the cut depends only on the messages and the share (the runtime is stateless); the latest message is always kept and a cut history starts at one of the person's messages; no new tool, listener or setting.

**Scale/Scope**: a household. Touched: `runtime/src/budget.js` (the stepped cut, the plan's placing), `runtime/src/chat.js` (no-limit path, placing), `runtime/src/context.js` (notices taken out), `runtime/src/agent.js` (context's parts), their tests; `crates/sesh-core/src/lib.rs` (`NOTICES_HEADER`); `crates/sesh-gateway-core/src/effects.rs` (uses it); `crates/features/memory/src/actions.rs`, `lib.rs` (found lines gone, words), tests; `crates/sesh-stub-llm/src/main.rs` (reads the person's words after the notices); `crates/sesh-cli/src/eval/run_loop.rs` (the eval harness places the notices as the runtime does); `crates/sesh-cli/tests/principles.rs` (the runtime's notices heading is the core's); `docs/architecture/solutions-architecture.md`; `docs/decisions/0116-…`.

## Constitution Check

*GATE: passed before Phase 0; re-checked after Phase 1.*

- **I. The control plane is the only trusted zone**: the gateway still
  writes every line it sends; the runtime only places them and cuts
  the history, as it does today. No limit of the gateway's rests on
  the cut. PASS.
- **II. One way out**: no new tool, listener or outside service. PASS.
- **III. Agents never see secrets**: untouched. PASS.
- **IV. Per-user isolation**: untouched; before-a-turn text is read as
  the owner, as today. PASS.
- **V. Side effects need approval**: untouched. A notice moved into a
  message approves nothing: every ask is held and answered at the
  gateway, so a notice imitated in the person's text gives the agent
  no way to act (research R5). PASS.
- **VI. Agent-authored content never becomes trusted implicitly**: the
  context, written by agents and outside sources, stays under the
  untrusted heading in one of the person's messages; it moves earlier
  in the history, never into the system text (FR-008). PASS.
- **VII. Local-first**: this exists to make a local model quicker.
  PASS.
- **VIII. Adopt before build**: the server's own prefix cache is used
  as it is; sesh adds no cache (spec Assumptions). PASS.
- **IX. Swappable inference**: nothing assumes one server; a server
  without a prefix cache reads what it read before. PASS.
- **X. Every guarantee is executable**: each FR has a test (tasks.md),
  SC-001 and SC-002 as simulated chats; the principles test keeps the
  notices' heading one text. No check is weakened. PASS.
- **XI. sesh knows what it did**: untouched. PASS.

ADR 0116 (`docs/decisions/0116-what-changes-each-turn-comes-after-what-stays.md`):
the plan changes where the model reads the gateway's notices (ADR 0109
decision 2) and where the context sits (specs/071), which the threat
model's rule F8 governs; it is written in its task (tasks.md), not
ahead of it.

## Project Structure

### Documentation (this feature)

```text
specs/121-steady-turn-start/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   └── turn.md
├── checklists/
└── tasks.md
```

### Source Code (repository root)

```text
runtime/src/
├── budget.js        # steadyCut; plan() places notes and the latest's opening
├── chat.js          # no-limit path through steadyCut; withNotes places both
├── context.js       # NOTICES_HEADER: the notices taken out of the system text
└── agent.js         # context(): notes, and the latest's opening (time, notices)
runtime/test/
├── budget.test.js   # the stepped cut; SC-001 over a simulated chat
├── chat.test.js     # where the context and the latest's opening go
└── context.test.js  # notices leave the instructions
crates/sesh-core/src/lib.rs                  # NOTICES_HEADER
crates/sesh-gateway-core/src/effects.rs      # notices_block uses it
crates/features/memory/src/actions.rs        # before_turn: no found lines
crates/features/memory/src/lib.rs            # memory's words: recall what you need
crates/sesh-stub-llm/src/main.rs             # tag(): after the time and the notices
crates/sesh-cli/src/eval/run_loop.rs         # Handed: the notices open the person's turn
crates/sesh-cli/tests/principles.rs          # runtime's NOTICES_HEADER is the core's
docs/architecture/solutions-architecture.md  # the runtime's paragraph
docs/decisions/0116-what-changes-each-turn-comes-after-what-stays.md
```

**Structure Decision**: the gateway keeps writing its lines in one
order (ADR 0109 d2); the runtime, which already plans each turn against
the model's window and already moves the time and the context, decides
where each line goes and where the history is cut (research R4).

## Complexity Tracking

None.
