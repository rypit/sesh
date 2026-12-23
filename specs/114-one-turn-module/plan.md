# Implementation Plan: One turn module for a chat, a background run and the eval

**Branch**: `claude/turn-module-9wm7kk` | **Date**: 2026-12-23 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/114-one-turn-module/spec.md`

## Summary

A turn is put together three ways on main. The chat relay
(`core/relay/mod.rs`, `chat`) builds the gateway's blocks, forwards the
chat app's request through `Runtimes::chat`, reduces the reply itself,
checks its links with its own `Linked` and `whole`, runs the after-turn
hooks and ends the run. The scheduler (`core/runs/scheduler.rs`, `go`)
builds a `RunRequest`, asks `Runtime::run`, which reduces the reply
inside the seam, checks the text with `Kernel::checked_reply`, runs the
hooks and ends the run. The test stack's chat (`core/commands.rs`,
`test_chat`, `test_chat_end`) starts a chat, hands the context and the
notices back, and ends it, and the eval's harness builds its own prompt
from them (and drops the notices).

This plan makes one module, `core/runs/turn/`, that owns a turn:

- **the opening lines**: the identity block, the line with the time,
  the features' context (`Kernel::before_turn`), the source's fixed
  words where there are any, the notices (`Kernel::notices`,
  `effects::notices_block`), in one request type with one function that
  writes the body the runtime is sent;
- **the ask**: one method of the runtime seam, `Runtime::turn`, which
  answers with the reply already reduced, as a stream of typed events;
- **the check**: every reply's text through the streaming link check
  (`core/links`' `Stream`), as checked pieces; `Kernel::checked_reply`
  and the relay's `whole` go;
- **the after-steps**: `Kernel::after_turn` once for every turn put
  together, and the audit of what was dropped or cut;
- **the ending**: `core/runs/ending.rs`, the one place a run's row is
  ended and what it read forgotten, used by a chat's end, the
  scheduler's `finish`, a cancel (one run's, and a source's runs) and
  the recovery of runs cut off.

The relay keeps the chat app's side and passes pieces on; the scheduler
keeps a background run's rules and reads the text to its end; the test
stack's chat runs a whole turn with the harness as its runtime
(`core/runs/handed.rs`), and the eval's harness uses what it is handed.
Tests come first, at the turn's interface with the fake runtime.

## Technical Context

**Language/Version**: Rust (stable), in the gateway's core and the CLI's eval; `#![forbid(unsafe_code)]` as everywhere in the trusted plane.

**Primary Dependencies**: none new. `tokio`, `futures-util`, `reqwest`, `axum` and `serde_json` as the relay, the scheduler and the seam use them today. No change to the runtime (`runtime/`), the stub or any image.

**Storage**: none new. No table and no column. `runs`, `run_entries`, `asks` and `operations` are read and written by the statements that exist, moved; the addresses a run read stay in memory (`core/links`' `Reads`).

**Testing**: `cargo test -p sesh-gateway --lib runs::turn` for the turn's own tests with `core/testing`'s fake runtime and the tests' Postgres (`make test-db`); `--lib relay`, `--lib runs`, `--lib seams::runtime`, `--lib commands` for what stays around it; `cargo test -p sesh-cli` for the eval's harness and the structure checks (`tests/principles.rs`); `make check` for everything. The stack groups (`eval_stack`, `eval_failing_stack`, `household_stack` and the rest) run in CI.

**Target Platform**: the gateway, in its container; `sesh eval` on the operator's host.

**Project Type**: a restructuring inside one service's core, with the CLI's eval harness following its test routes.

**Performance Goals**: nothing measurable changes for a chat: a streamed reply goes out piece by piece as today, each piece checked once. A whole reply and a background run's are checked by the streaming check in one pass over the text where they were checked by the whole-text check in one pass.

**Constraints**: what a runtime is sent for a turn is what it is sent today (FR-015), byte for byte for a chat's body and message for message for a background run's. The person sees what they see today. The runs group's parts (the relay's lock map and wait loop, the scheduler's `going` map, `tick` and `pass`, the card refresh's timing) and the features group's (`SourceKind`, `Background`, the hand-over's methods) are left as they are; where this plan must touch a line of theirs it says so (Overlaps).

**Scale/Scope**: new `core/runs/turn/` (the turn, its request, its link check moved from the relay) and `core/runs/ending.rs`; the seam `core/seams/runtime.rs` becomes a folder holding the reply's reduction and the event splitter moved from the relay; `core/relay/mod.rs`, `core/runs/scheduler.rs`, `core/runs/mod.rs`, `core/runs/handed.rs`, `core/runs/handle.rs` (one statement), `core/commands.rs`, `core/links/pages.rs`, `core/testing/fakes.rs`, `main.rs`, `core/ports.rs`; in the CLI `eval/mod.rs`, `eval/run_loop.rs`, `eval/long.rs`, `eval/bench.rs` and `tests/principles.rs`; `AGENTS.md`, the architecture document, one ADR.

## Constitution Check

*GATE: passed before Phase 0; re-checked after Phase 1 (unchanged).*

- **I. The control plane is the only trusted zone**: everything moved stays in the gateway's core. The runtime is as untrusted as before: its reply is reduced inside the seam before anything else in the gateway reads it (FR-005), so the reduction can no longer be skipped by a caller. PASS.
- **II. One way out**: no tool, route or listener is added. The test stack's chat route keeps its place (the admin listener, the admin token, a test stack only) and gains nothing but the reply in its end's body. PASS.
- **III. Agents never see secrets**: the opening lines are the ones sent today. The chat's passed-on headers stay the three they are (`authorization`, `content-type`, `accept`); the runtime's own key is read only by the seam. The harness is handed the messages a runtime would be sent, which hold no secret (cards' addresses are already taken out of a chat's request). PASS.
- **IV. Per-user isolation**: the turn takes its owner from the run's row and the agents file, never from an argument of the caller's; notices are taken for the run's agent in a transaction bound to its owner; the relay's owner check runs before a run exists, as today. The turn's tests include another owner's news not reaching a turn. PASS.
- **V. Side effects need approval**: untouched. A job's list still becomes its one ask in the scheduler before the run's end is decided. PASS.
- **VI. Agent-authored content never becomes trusted implicitly**: the opening lines hold the gateway's words; the stored request and the record stay in the person's message, the context under its untrusted header, as today (specs/104). What the harness gives as a reply is treated as a runtime's reply: reduced to text, its links checked. PASS.
- **VII. Local-first**: untouched. PASS.
- **VIII. Adopt before build**: the agents' runtimes are still reached by one module, the seam, now a folder (`core/seams/runtime/`); the component map's entry for its HTTP client follows the path. Nothing new is adopted. PASS.
- **IX. Swappable inference**: untouched. PASS.
- **X. Every guarantee is executable**: strengthened. The link rule gets one check for three ways out (SC-004); "forgotten when the run ends" gets a test per ending (SC-005); new structure checks fail on a second place that ends a run, forgets its reads, builds the opening lines or asks a runtime (FR-017). No check is weakened: tests that move keep what they assert, and each removed test is listed in tasks.md with the test that now covers its assertion. PASS.
- **XI. sesh knows what it did**: untouched: the record of outside changes is the kernel's. The notice of a change a restart left unknown is told through the one definition, to every kind of turn. PASS.
- **Development Workflow**: specify, clarify, plan, tasks, analyze, checklist, then implement, test first.

**An ADR is needed** (AGENTS.md step 3): what talks to what in the core
changes. The relay and the scheduler stop reaching the runtime seam and
the link check; the turn does, for both and for the test stack's chat.
ADR 0043 (decisions 6 and 7: the relay and runs), ADR 0086 (where a
reply's links are checked) and ADR 0089 (decision 12: the hand-over of
a test stack's runs) describe the parts this moves. **ADR 0109, "One
turn"**, in `docs/decisions/`, amends them; it is written in its task
(tasks.md), not here. No amendment to the constitution: no principle
changes and no check is weakened.

## Decisions

### D1. The module: `core/runs/turn/` (FR-001, FR-002)

`Turns` holds the kernel and the runtime seam (`Arc<dyn Runtime>`).
`Turns::begin(run, asked)` puts a turn together and returns a `Turn`;
`asked` is `Asked::Chat` (the chat app's request, cleaned by the relay,
the three headers passed on, whether files were taken out) or
`Asked::Background` (the source's words, the stored request, the record
so far, the tools named). The `Turn` is then driven by its caller:
`ask`, `next` (one checked piece), `text` (ask, read to the end, keep
the answer), `close` (the after-steps, once), `end` (a chat's ending).
See [contracts/turn.md](contracts/turn.md) and research R1.

### D2. One request, one body (FR-003, FR-004)

`RunRequest` (kept by name, in the turn module) is what any turn's
runtime is asked: the run, owner and agent; the identity block, the
time, the context, the notices; a background run's words, request,
record so far and tools; a chat's cleaned request and passed headers.
`RunRequest::body` writes the JSON the runtime is sent, the one place
the order of the gateway's lines is written: identity, time, context,
the source's words, the notices; then a chat's own messages, or a
background run's request as the person's message. `run_messages` and
the relay's `forwarded_body` splice are replaced by it. Notices are
taken in `begin`; `Kernel::start_chat` no longer takes them and
`Started` loses the field. Research R2;
[contracts/request.md](contracts/request.md).

### D3. The seam: one method, typed events (FR-005)

`Runtime::turn(&RunRequest) -> Result<Heard, Failed>` replaces
`Runtime::run` and `Runtimes::chat`. `Heard` says whether the runtime
answered as a stream and yields `Event`s: `Chunk` (a reduced chunk
object), `Comment`, `Dropped(Kind)`, `Done`; it ends with `Cut::Broke`
or `Cut::TooLong` when the reply broke or passed its bounds. `Failed`
is `Unreachable` or `Refused { status, message }` (the message reduced
as `reduce_error` does today). The splitter (`Events`) and the
reduction (`reply.rs`) move from the relay into the seam's folder; a
whole reply is reduced by the same allowlist and given as one chunk.
The seam imports nothing from the relay. Research R3;
[contracts/runtime-seam.md](contracts/runtime-seam.md).

### D4. One link check (FR-006)

The relay's `Linked` moves into the turn (`turn/linked.rs`) and works
on chunk objects. Every reply goes through it: a streamed one as it
comes, a whole one as one chunk with its finish. `Turn::next` yields
`Piece::Said(chunk)`, `Piece::Quiet(comment)`, `Piece::Turned` (the
text is over and the after-steps have run) and `Piece::Done` (the end
marker); nothing after the marker is read. `Turn::text` reads to the
end and keeps choice 0's `content`; it drops a chunk's
`reasoning_content` before the check, so only the answer makes pages.
`Kernel::checked_reply` and `relay/links.rs`'s `whole` are deleted. The
relay builds the chat app's whole reply from the pieces when the
runtime answered whole. Research R4.

### D5. After-steps once, and the reply's audit (FR-007, FR-008)

`Turn::close` stops reading, releases what the check held, runs
`Kernel::after_turn` and writes the reply's audit rows: one per kind
dropped with its count, and one when the reply was cut for its length.
It runs once, however often it is asked, and for every turn that was
begun, also when the runtime could not be reached or refused. The rows
keep their reason and arguments; they carry the run, the run's feature
(`chat` for a chat) and the action `reply` (was `relay`, when only the
relay wrote them). Research R5.

### D6. One ending: `core/runs/ending.rs` (FR-009, FR-010)

`ending::end(kernel, rows, run, end, why, now)` is the compare-and-set
of today's `runs::end`, and forgets what the run read;
`ending::cut_off` is today's `recover_runs` statement and forgets each
run it ended; `ending::cancel_of` is the statement of `Cx::cancel_runs`
(`core/runs/handle.rs`), returning the runs it ended and forgetting
each. `Kernel::end_chat` (now the turn's `end`), `Kernel::cancel_run`
and the scheduler's `finish` call `ending::end`. A chat's `Turn`
dropped before `end` ends its run failed from a spawned task, as the
relay's guard does today; a background run's is left to the
scheduler's recovery, as today, so its source is told. Research R6.

### D7. The relay keeps the chat app's side (FR-011)

`chat` keeps: the owner check, the JSON check, the answer to a card,
the lock and the wait for the agent's background run (the runs
group's), cleaning the chat app's request (tools, files, cards,
answers), then `begin`, `ask`, and passing pieces on: `Said` as a
`data:` event, `Turned` as the moment to refresh the cards, `Done` as
the end marker, then the files event, then `end`. Pieces come to it
over a channel from a task that owns the `Turn`, so its card timer
never cancels a piece half checked. The card refresh's half second and
`delivered` wake stay. `Runtimes::models` stays the relay's.
`EndGuard`, `audit_dropped`, `Events`, `reply`, `links` leave the
relay. Research R7.

### D8. The scheduler keeps a background run's rules (FR-012)

`go` keeps: the run's audit rows, the source's words and request, the
tools named, the time limit and making way around `Turn::text`, the
job's list, the end from the record (waiting on an ask or a login,
limit, made way, failed), `finish`. It no longer builds the identity,
the time, the context or the notices, asks the seam, checks links,
runs the hooks or forgets reads. `Scheduler::new` keeps its
arguments. Research R8.

### D9. The test stack's chat is a turn (FR-013)

`POST /admin/test/chat {agent, message}` starts the chat's run, names
that run to `Handed` (`expect`), begins a chat's turn whose request is
the one message, and answers `{run, messages, tools}` once `Handed`
holds the request: what the runtime would be sent. `POST
/admin/test/chat/end {agent, run, reply}` gives the reply; the turn
reads it to its end, closes and ends, and the route answers `{end,
shown, reply}`. `Handed` implements `Runtime::turn`: a chat it expects
and a background run of an attached agent wait for the harness; any
other turn passes to the runtimes. The route needs the hand-over, so
it exists only where `Admin::hand` does (a test stack).
[contracts/test-chat.md](contracts/test-chat.md); research R9.

### D10. The eval's harness uses what it is handed (FR-014)

`eval::start_chat` returns the run and the handed messages, read by
the function `long.rs` already has for a background run's sittings
(moved to `run_loop.rs`): the first system message is the system
prompt's opening (the harness adds the MCP instructions and its line
on tool results, as the runtime adds its own), the time and the
context open the person's turn, any other system message (the
notices) follows as history. For a chat the harness says its fixed
time in place of the gateway's line. `run_loop::identity_prompt` goes,
and with it the CLI's call of `identity::block`. `eval::end_chat`
sends the model's answer as the reply. Setup chats send an empty
reply. Research R10.

### D11. The structure checks (FR-017)

`crates/sesh-cli/tests/principles.rs` gains one test over the
gateway's sources, with planted violations as its neighbours have:
`identity::block(` only in `core/runs/turn/`, and in the CLI nowhere
(`BLOCK_CALLERS` changes); `.before_turn(`, `.after_turn(`,
`.notices(` and `notices_block(` only in the turn and where each is
defined; `.turn(` on a runtime only in the turn and `handed.rs`; `SET
state = 'ended'` on `runs` and `reads.forget(` only in
`core/runs/ending.rs`; `reduce_event(` and `reduce_json(` only in the
seam; nothing under `core/relay/` or in `core/runs/scheduler.rs` names
`links::pages`. Research R11.

### D12. The words stay true (FR-018)

`AGENTS.md`: the core's paragraph names the turn and the ending; the
hard rule on links says a reply's links pass `core/links` in the turn,
on every way to the chat. `docs/architecture/solutions-architecture.md`
is changed where it names what the relay and the scheduler do, and the
diagram only if it shows these parts (checked in its task). The module
comments of the relay, the scheduler, the seam, `handed.rs` and
`commands.rs` say what each now does.

## Overlaps with changes in progress

- **The features group** (specs/113, another branch) replaces
  `SourceKind`/`Background` and rewrites `Cx::cancel_runs`' WHERE
  clause. This plan moves that statement into `ending::cancel_of` with
  its WHERE clause as it is, and moves `go`'s choice of identity kind
  (`SourceKind::Job` or not) into the turn as it is. Whichever lands
  second merges two small spots.
- **The kernel group** (specs/112, another branch) changes
  `asks.rs`, `audit.rs` and how a `Cx` is opened. This plan calls
  `asks::close`, `pending_ask` and `Audit::write` as today and opens no
  `Cx`.
- **The runs group** (after this lands) takes the relay's lock map and
  wait loop, the scheduler's `going`, `tick` and `pass`, and the card
  refresh's timing. They are moved by nothing here.
- Draft pull requests 226 and 266 edit `core/relay/mod.rs` and its
  tests; each needs a merge with main after this, as after specs/111.

## Project Structure

### Documentation (this feature)

```text
specs/114-one-turn-module/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── turn.md
│   ├── request.md
│   ├── runtime-seam.md
│   └── test-chat.md
├── checklists/
└── tasks.md
```

### Source Code (repository root)

```text
crates/sesh-gateway/src/core/runs/turn/mod.rs       # Turns, Turn, Asked, Piece, Failed: a turn from its opening lines to its end
crates/sesh-gateway/src/core/runs/turn/request.rs   # RunRequest and the body the runtime is sent
crates/sesh-gateway/src/core/runs/turn/linked.rs    # the reply's link check, on chunks (from relay/links.rs)
crates/sesh-gateway/src/core/runs/turn/tests.rs     # the turn's tests, with the fake runtime
crates/sesh-gateway/src/core/runs/ending.rs         # the one place a run ends and its reads are forgotten
crates/sesh-gateway/src/core/runs/mod.rs            # start_chat without notices; cancel_run through the ending
crates/sesh-gateway/src/core/runs/scheduler.rs      # go and finish through the turn and the ending
crates/sesh-gateway/src/core/runs/handed.rs         # the harness as the runtime, for a chat too
crates/sesh-gateway/src/core/runs/handle.rs         # cancel_runs through the ending
crates/sesh-gateway/src/core/seams/runtime/mod.rs   # Runtime::turn, Heard, Event, Failed, the HTTP ask
crates/sesh-gateway/src/core/seams/runtime/reply.rs # the reduction (from relay/reply.rs)
crates/sesh-gateway/src/core/seams/runtime/events.rs# the event splitter (from relay/mod.rs)
crates/sesh-gateway/src/core/relay/mod.rs           # the chat app's side only
crates/sesh-gateway/src/core/relay/tests.rs         # the chat app's parts
crates/sesh-gateway/src/core/commands.rs            # the test stack's chat as a turn
crates/sesh-gateway/src/core/links/pages.rs         # checked_reply removed
crates/sesh-gateway/src/core/testing/fakes.rs       # the fake runtime on the new seam
crates/sesh-gateway/src/core/ports.rs, src/main.rs  # wiring
crates/sesh-cli/src/eval/{mod,run_loop,long,bench}.rs # the harness uses what it is handed
crates/sesh-cli/tests/principles.rs                 # the structure checks
docs/decisions/0109-one-turn.md                     # the ADR
AGENTS.md, docs/architecture/solutions-architecture.md
```

**Structure Decision**: the turn is a folder in `core/runs/`, beside
where a run starts (`runs/mod.rs`, `scheduler.rs`) and now ends
(`ending.rs`), as the owner settled. The reply's reduction lives with
the seam that reads the runtime, so nothing else can read a raw reply.

## Complexity Tracking

No violation of the constitution to justify.
