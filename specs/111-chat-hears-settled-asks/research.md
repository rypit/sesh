# Research: A chat hears what came of its agent's earlier asks

Read on main at 5334c8f.

## R0. The finding, checked in the code

- `Kernel::start_chat` (`core/runs/mod.rs`) inserts the chat's run, then
  calls `self.notices(&owner, agent)` and returns them in
  `Started { run, owner, notices }`.
- `Kernel::notices` (`core/effects.rs`) takes three things and marks
  each told: settled asks (`asks::take_settled` sets `delivered_at` and
  erases what is left of the call), operations a restart left unknown
  (`operations::take_unknown`), and sessions given back
  (`Sessions::take`, in memory).
- The relay's `chat` (`core/relay/mod.rs`) uses `started.owner` and
  `started.run` and nothing else of `started`. `grep notices
  core/relay/` finds nothing.
- A background run puts them in its request (`core/runs/scheduler.rs`
  builds `RunRequest { notices: k.notices(..) }`; `run_messages` in
  `core/seams/runtime.rs` writes them as a system message).
- The test stack's chat route (`POST /admin/test/chat`,
  `core/commands.rs`) returns them as JSON to its caller. The eval's
  harness (`crates/sesh-cli/src/eval/mod.rs`, `start_chat`) reads the
  run and the context from that answer and not the notices, so the
  eval's agent is not told either, and the eval never goes through the
  relay, so it cannot see the relay's gap.
- A chat's run in progress is told with its next tool result
  (`core/agents/mcp.rs` adds `k.notices(..)` to a result). That path
  works and is why the gap shows only between turns.

What it costs today, by notice:

| Notice | When a chat drops it |
| --- | --- |
| declined | the next chat turn; nothing else starts for a declined ask (`a_declined_or_expired_ask_starts_nothing_and_its_notice_waits`), so the chat was its only way to the agent |
| expired | the same |
| approved (done, not done, unknown, waiting) | when the person writes in the chat before the follow-up run sesh queues has started, or when the ask was a schedule's or a job's and the next run of the agent is a chat |
| a change a restart left unknown | when the agent's first run after the restart is a chat, which is the usual case |
| a session given back | when the person writes next in the chat, which is the usual case |

## R1. Where the block's one definition lives

- **Decision**: `core/effects.rs`, beside `Kernel::notices` and the
  notices' fixed words.
- **Rationale**: that module already owns what a notice says; the
  heading and the one-line-each form are the rest of the same thing.
  Both callers already use the module (`Words`, `Delivery`). Neither
  the relay nor the runtime seam has to import the other for it, which
  keeps the later turn module's move simple: it will call the same
  function from one place.
- **Alternatives considered**: (a) leave the text in `run_messages` and
  have the relay call a helper there: the relay would lean on the
  background run's request builder, the dependency the review found
  running the wrong way already. (b) a constant in the relay and a copy
  in the seam with a test that they match: two definitions is what
  FR-003 forbids. (c) `sesh_core`, beside `CONTEXT_HEADER` and
  `NOW_PREFIX`: those are shared with the runtime, which looks for
  them; the runtime does not look for the notices' heading, so the
  gateway alone owns it.

## R2. Where in the request

- **Decision**: last of the gateway's blocks (identity, time, context,
  notices), all of which `forwarded_body` puts before the chat app's
  messages.
- **Rationale**: it is the order a background run has (identity, time,
  context, its fixed words, notices), so the two read alike. Last of
  the blocks keeps the identity block first and unchanged, which is
  what lets a model's server keep its work between turns (specs/104
  FR-007); a notice is rare, so on almost every turn nothing after the
  identity changes either.
- **Alternatives considered**: (a) inside the conversation, as a
  message just before the person's latest: the runtime joins every
  system message into the instructions wherever it stands
  (`runtime/src/chat.js`, `parts`), so the model would read it in the
  same place, and the relay would need new code to find the latest
  user turn. (b) in the person's turn, as the context is: that place is
  for what the gateway gathered from untrusted sources; the notices are
  the gateway's own words and belong with its instructions.

## R3. A system message, as in a background run

- **Decision**: `{"role": "system", "content": <block>}`.
- **Rationale**: the same as `run_messages`. The runtime keeps a system
  message that is neither the context nor the time
  (`runtime/src/context.js`, `splitContext`) and gives it to the model
  as instructions. The block is fixed gateway words with only a
  feature's and an action's ids in its slots (`Words::fill` with
  `Slot::Words`), so it is safe there.
- **Alternatives considered**: a new header to the runtime and runtime
  code to place it: a change to the untrusted runtime and to a contract
  between two components, for no gain.

## R4. What is not fixed here

- Notices taken and then lost when the request fails (the runtime
  unreachable, a 5xx): the same for a background run. Fixing it means
  marking a notice told only when the request was accepted, which is a
  change to when notices are taken (FR-009 says no) and belongs where
  a turn is put together once.
- The follow-up run that finds no notice because the chat was told
  first: its fixed words mention the notices; it still has its record.
  Left as it is.
- The eval reaching the agent through the test chat route in place of
  the relay, and its harness not passing that route's notices on: the
  later spec, which runs the eval's turn through the one module.
