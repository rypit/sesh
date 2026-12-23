# Research: One turn module

Read on main at db49ea2 (specs/111 merged). Each finding names where it
was read.

## R0. What a turn is today, three times

| Step | Chat (`core/relay/mod.rs`, `chat`) | Background (`core/runs/scheduler.rs`, `go`) | Test stack (`core/commands.rs`) |
| --- | --- | --- | --- |
| notices taken | `Kernel::start_chat` | `go`, building the request | `Kernel::start_chat`, handed back |
| identity, time | `chat` | `go` | the harness (`eval/run_loop.rs`, `identity_prompt`, `eval_now`) |
| context | `chat` (`before_turn`, the message, `attached`) | `go` (`before_turn`, no message) | `test_chat`, handed back |
| the body | `forwarded_body` | `seams::runtime::run_messages` | the harness (`opened`) |
| the ask | `Runtimes::chat` | `Runtime::run` | the harness calls the model |
| reduction | `relay::reply`, by the relay | `relay::reply`, inside the seam | none |
| dropped audited | yes (`audit_dropped`) | no | no |
| links | `relay/links.rs`: `Linked` (stream), `whole` | `Kernel::checked_reply` | none |
| after-steps | on the reply's end; not when the runtime failed | always | `test_chat_end` |
| reads forgotten | `end_chat` | `go` (two places) | `end_chat` |
| the end | `end_chat` | `finish` → `runs::end` | `end_chat` |

Also ending a run: `Kernel::cancel_run` and `Cx::cancel_runs`
(`core/runs/handle.rs`, its own `UPDATE`), neither forgetting reads;
`Kernel::recover_runs` (a bulk `UPDATE`), not forgetting reads. After a
restart there is nothing to forget (reads are in memory), but
`recover_runs` also ends the runs of an agent whose run broke the
gateway's code (`Scheduler::pass`), and there the reads stay.

- **Decision**: one module for the left column's steps; see D1 to D10.
- **Finding (specs/111's)**: the harness reads `run` and `context` from
  the test chat's answer and drops `notices`
  (`crates/sesh-cli/src/eval/mod.rs`, `start_chat`).

## R1. The turn's shape: an object its caller drives

- **Decision**: `Turns::begin` returns a `Turn` with `ask`, `next`,
  `text`, `close`, `end`. The three callers differ in how they read a
  reply (piece by piece beside a card timer; to the end under a time
  limit and a make-way signal; to the end for a harness), so the reply
  is pulled, not pushed.
- **Rationale**: the scheduler must be able to stop reading (limit,
  making way) and still have the after-steps run and decide the end
  itself; a callback or a spawned turn would need a second channel to
  say stop. A pulled `Turn` is stopped by not pulling, then closed.
- **Alternatives considered**: a function that runs the whole turn and
  takes a sink for pieces (the relay's card timer and the scheduler's
  limit would both live inside the turn, which the owner's answers put
  outside it); a `Stream` implementation (the after-steps and the end
  are awaits with the database, awkward inside `poll_next`; a method
  that is awaited is plainer).
- **Cancel safety**: `Turn::next` is not cancel safe (a piece may be
  half checked, with a page's grant being written). The scheduler
  cancels `text` on purpose and then only closes. The relay must not
  cancel it for its card timer: a task of the relay's owns the `Turn`
  and sends pieces over a channel (R7).

## R2. One request type, kept by name

- **Decision**: `RunRequest` stays the name of what a runtime is asked,
  with the fields it has and two more for a chat (`chat`: the cleaned
  request and the passed headers; `attached` is not kept, it is only an
  argument of `before_turn`). `RunRequest::body` writes the body.
- **Rationale**: 20-odd tests of `job`, `schedule` and `files`, and the
  scheduler's own, read `request`, `words`, `tools` and `run` off what
  the fake runtime saw. The features group is changing those features
  on another branch; keeping the name and fields keeps this change out
  of their files. A chat's request has no words, request or record; it
  has `chat`.
- **The order** of the gateway's lines is the same for both on main
  already: identity, time, context, (a background run's words),
  notices. A chat has no words. One function now writes it.
- **A chat's body**: the chat app's request as cleaned by the relay
  (no tool fields, no file parts, no cards, no card answers), with the
  gateway's lines spliced first as system messages: what
  `forwarded_body` does. **A background run's**: `{"model": agent,
  "stream": true, "messages": [...]}` as `Runtime::run` builds today.
- **Alternatives considered**: an enum of two request types (cleaner,
  but every test reading `.request` changes, in files another branch
  is rewriting); the relay building its own body and handing bytes to
  the turn (then the order of the gateway's lines is written twice
  again).

## R3. The seam's one method

- **Decision**: `Runtime::turn(&RunRequest) -> BoxFuture<Result<Heard,
  Failed>>`. `Heard { streamed, events }`; `Event::{Chunk(Value),
  Comment(String), Dropped(Kind), Done}`; the stream ends `Err(Cut)`.
- **Rationale**: FR-005: the reply is reduced where it is read, so no
  caller can forget to. Typed events save the turn's link check from
  parsing bytes it was just given (`relay/links.rs` re-parses each
  event today). `Dropped` as an event keeps the audit's counts without
  a second channel.
- **How it is asked**: a chat with the passed headers and the cleaned
  body as bytes; a background run with the runtime's own key
  (`Keys::runtime`) and JSON; both with `x-sesh-run`; `x-sesh-tools`
  when tools are named. As today for each.
- **Whole replies**: a runtime that answers `application/json` (the
  chat app asked for no stream) is read under today's bound (2 MiB),
  reduced by `reduce_json`'s allowlist, and given as one chunk whose
  `delta` is the message, with no `Done`. `Heard::streamed` is false,
  so the relay answers whole.
- **Bounds**: `Events` keeps `EVENT_MAX` (1 MiB an event) and takes
  its total as an argument: `STREAM_MAX` (64 MiB) for a chat, today's
  `REPLY_MAX` (4 MiB) for a reply that is kept. A background run's
  event between 1 and 4 MiB was read whole today and is cut now; its
  text could only have failed the run anyway (`RUN_TEXT_MAX`, 64 KiB).
- **Errors**: no key, or no connection: `Failed::Unreachable`. A status
  that is no success: `Failed::Refused { status, message }`, the
  message from at most 64 KiB reduced by `reduce_error`.
- **Fakes**: `core/testing/fakes.rs`' `FakeRuntime` keeps `then` and
  `reply` (a script from a request to a text) and gains `hears` for a
  script that answers events; `Handed` answers a `Heard` that waits for
  the harness's text. `Reply { text }` and `RuntimeFailed` stay as the
  scripts' types, in the test kit, re-exported for tests where they
  were.
- **Alternatives considered**: returning bytes of reduced events (the
  turn parses them again); two methods, one streamed and one whole
  (today's drift, kept).

## R4. One link check

- **Decision**: every reply goes through `links::Stream` by the turn's
  `Linked`. `links::check` (the whole-text check) stays in
  `core/links` for its other users (the link page, tests) but no reply
  path calls it; `Kernel::checked_reply` is removed.
- **Checked**: `links::check` is a `Stream` holding the whole text,
  released as the end (`core/links/mod.rs`). `push` then `finish`
  gives the same, but for one case: a single piece longer than the
  most a stream holds (`HOLD_MAX`) is forced out by `push`, and an
  address still open at its end is stopped though it was read. A whole
  reply arrives as one piece, so a piece that carries its choice's
  finish is checked as the end, in one step (the text added to what is
  held, then released as the end): what `check` does. The relay's test
  `a_link_opens_only_if_sesh_saw_its_address…` already expects the
  streamed and the whole reply to read alike; the turn's test takes
  one reply three ways and compares the texts (SC-004), with a long
  whole reply ending in a read address among them.
- **The person's addresses** (`links::note_person`) are noted by the
  turn from a chat's cleaned request, before the ask.
- **Pieces**: `Said(Value)` is a chunk object as the chat app takes it;
  the relay writes `data: …`. At the end: what was held, `Turned`,
  then `Done` if the runtime sent its marker. Nothing after the marker
  is read (clarified in the spec).
- **A kept reply** keeps choice 0's `content` (as `delta_text` does
  today) and drops `reasoning_content` before the check, so no page is
  made for text nobody is shown.
- **Alternatives considered**: keeping `checked_reply` for kept
  replies (two checks again); pieces as bytes (the relay's whole reply
  would parse them back).

## R5. After-steps and the reply's audit

- **After-steps**: `Kernel::after_turn` writes the turn's egress row
  (`contacts.take`) and runs the features' hooks (`memory`'s note of
  what changed, `job`'s continue card). On main a chat whose runtime
  failed skips it, so hosts the agent reached wait for its next turn's
  row; a background run never skips it. **Decision**: once per turn
  begun, in `close` (clarified in the spec). For a failed chat the
  hooks find nothing to show (`memory/actions.rs`, `after_turn`: no
  change in the run, no note; `job/actions.rs`: not out of calls, no
  card).
- **The audit rows**: `audit_relay` writes `Who::Core`, `Refused`,
  feature `chat`, action `relay`, a reason and `{kind, count}`. Their
  only readers are two relay tests (by reason). **Decision**: the turn
  writes them for every turn with the same outcome, reason and
  arguments, plus `run`, the run's feature (or `chat`) and action
  `reply`. The relay's own rows (a refused chat, a body that is no
  JSON) keep `relay`.
- **Alternatives considered**: keeping `relay` as the action for a
  chat and another for a background run (one module writing two shapes
  by kind is the drift this change removes).

## R6. One ending

- **Decision**: `core/runs/ending.rs` holds the three statements that
  move a run's row to `ended` (one run, compare-and-set; the runs cut
  off; a source's runs cancelled) and forgets reads for each run
  moved. Nothing else writes `state = 'ended'` on `runs` or calls
  `Reads::forget`; a structure check holds that (D11).
- **Forgetting inside a transaction that may roll back**: the run then
  goes on with nothing counted as read, so its reply's addresses lead
  to their pages: the safe side. Not worth a commit hook.
- **A dropped turn**: a chat's `Turn` holds a guard as the relay's
  `EndGuard` does; dropped before `end`, a spawned task ends the run
  failed through `ending::end`. A background run's `Turn` holds none:
  when the scheduler's task breaks, `Scheduler::pass` ends the agent's
  runs as cut off and tells their sources (`cut_off`), which a guard's
  quiet end would pre-empt.
- **Alternatives considered**: forgetting reads in each caller after
  its own end (today's drift); the turn deciding a background run's
  end (the rules are a background run's: the job's list, a login it
  waits on, its limit).

## R7. The relay

- **Kept**: `verify_user`, `chat_access`, `stored_chat`,
  `strip_attachments`, `strip_answers`, `TOOL_FIELDS`, `answer_reply`,
  `latest_message`, `Frames`, `Cards`, `files_event`, `models`, the
  lock map and the 250 ms wait loop with `make_way` (the runs
  group's), the 500 ms card refresh.
- **Moved out**: `Events`, `boundary`, `EVENT_MAX`, `STREAM_MAX`,
  `reply.rs` (to the seam); `links.rs` (to the turn); `EndGuard`,
  `audit_dropped`, `TOO_LONG`, `DROPPED` (to the turn); the blocks and
  `forwarded_body`'s splice (to `RunRequest::body`; the cleaning half
  stays as `cleaned`).
- **Pieces over a channel**: the relay's reply task selects over the
  card wake, the card timer and the next piece. `Turn::next` awaited
  in that select would be cancelled by the timer mid piece. A small
  task owns the `Turn`, sends each piece on a bounded channel, and
  when the pieces are over or the receiver is gone calls `end` and
  sends the ending; the reply task holds the response open until it
  has that, so the run has ended before the reply does, as today.
- **A whole reply**: when `Turn::streamed` is false the relay reads
  the pieces to the end and writes one `chat.completion` object: the
  head fields of the chunks, each choice's `message` from its joined
  `content` and `reasoning_content`, its `finish_reason`, `usage`,
  `error`. No cards ride on it, as today.
- **Status and type**: a streamed reply answers 200
  `text/event-stream`; today the relay copies the runtime's success
  status and content type, which for a stream are those. A refusal
  answers the runtime's status with its reduced message; no
  connection, 502, as today.

## R8. The scheduler

- **Kept in `go`**: the run-started audit row; refusing when the agent
  or owner is gone (now the turn's `Gone`, same end); `tools`; the
  limit and `way_for` around the read; `close_list`; the pending ask or
  login; `finish`. `look` (a run with no model) asks no runtime and
  has no turn; it ends through `finish` as today.
- **The order** on main: build the request (notices, context, tools),
  arm the make-way signal, ask under the limit, after-steps, decide
  the end, check links, forget reads, finish. With the turn: `begin`
  (notices, context), tools before it as now, arm, `text` under the
  limit, `close`, decide the end, `finish` (which ends through the
  ending). The link check has happened inside `text`.
- **`Reply`**: the scheduler keeps the text only.

## R9. The test stack's chat

- **Decision**: D9. `Handed` gains `expect(run)` for a chat's run and
  `take_run(run)`; `turn` hands over a chat it expects and a background
  run of an attached agent, and passes anything else on.
- **Why by run for a chat**: a test stack also serves real chats
  through the relay in the stack tests (stub mode, the real runtime);
  attaching an agent's chats wholesale would hand those to a harness
  that is not there.
- **The route's task**: after `begin`, a task reads the turn's text,
  takes the run's deliveries (what the turn showed), ends the turn and
  keeps the result for `/admin/test/chat/end`, which gives the reply
  to `Handed` and waits for that task. A chat nobody ends is ended by
  its guard when the gateway stops, or stays the agent's run in
  progress as an unanswered chat does today.
- **`shown`** is read after the after-steps, as today, so a hook's
  card is in it.
- **Alternatives considered**: keeping `start`/`end` as two halves
  that call into the turn separately (then the route, not the turn,
  orders the steps: the hand-built way again).

## R10. The eval's harness

- **Read**: `eval/long.rs`, `handed()`, already splits a handed
  background run into its system messages and the person's message,
  moves the time and the context into the prompt
  (`sesh_core::NOW_PREFIX`, `CONTEXT_HEADER`) and passes the other
  system messages as history. A chat now arrives the same way.
- **The fixed time**: `what-day` expects the day after `EVAL_NOW`
  (`eval/suite.rs`). The eval gateway's clock is the real one, moved
  forward by long tasks. The harness goes on saying `eval_now()` for a
  chat, in place of the handed line with the time (clarified in the
  spec).
- **The system prompt**: the handed identity block, then
  `system_prompt(instructions)` (the MCP instructions and the line on
  tool results), where `identity_prompt` built the block itself.
- **Measures**: `bench.rs`' `pre_chars` counts the context's
  characters; it reads them from the handed context.
- **Setup chats** (`setup_chat`, `seed`, `found_after`, `long.rs`'s
  setup): start, the harness's own tool calls, end with an empty
  reply.
- **Scoring** still reads the model's own answer; the checked reply
  comes back from the end route for whoever wants it.

## R11. The structure checks

- **Read**: `crates/sesh-cli/tests/principles.rs` checks callers by
  text over each file's code before its tests (`stray_uses`,
  `BLOCK_CALLERS`), each with a planted violation.
- **Decision**: D11's list, in that style. Markers are chosen to be
  the call's own text (`identity::block(`, `.after_turn(`,
  `reads.forget(`, `SET state = 'ended'`), not a type's name a comment
  could hold; comments are stripped first where the file's own words
  name them (`without_comments`).

## R12. Documents

- `AGENTS.md`: the hard rule "A reply's links pass `core/links` on
  every way to the chat (the relay, streamed or whole, and a
  background run's post)" and the core's paragraph ("runs and the
  scheduler", "the chat relay").
- `docs/architecture/solutions-architecture.md`: searched in its task
  for the relay's and the scheduler's steps; the diagram shows
  components, which do not change.
- ADR 0109 amends ADR 0043 d6 and d7, ADR 0086 (where the check
  runs), ADR 0089 d12 (the hand-over covers a chat).
