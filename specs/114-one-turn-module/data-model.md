# Data Model: One turn module

No table and no column changes. What follows is the turn's types in
memory and the rows it reads and writes, which exist today.

## Types (in `core/runs/turn/` unless said)

### `Turns`

The turn's module state: the kernel and the runtime seam
(`Arc<dyn Runtime>`). One is made by the scheduler from its arguments,
one by the gateway's wiring for the relay and the test stack's chat.
Holds nothing else; two are as good as one.

### `Asked`

What a turn carries beyond the gateway's opening lines.

| Variant | Fields | From |
| --- | --- | --- |
| `Chat` | `body`: the chat app's request as a JSON object, cleaned (no tool fields, file parts, cards, card answers); `passed`: the headers passed on (`authorization`, `content-type`, `accept`); `attached`: whether files or images were taken out | the relay; the test stack's chat (one message, no headers) |
| `Background` | `words`: the source's or the core's fixed `Words`; `request`: the stored request; `so_far`: the record so far; `tools`: the tools named, if any | the scheduler |

### `RunRequest` (`turn/request.rs`)

What a runtime is asked for one turn. Made only by `Turns::begin`.

| Field | Meaning |
| --- | --- |
| `run`, `owner`, `agent` | whose turn, from the run's row |
| `identity` | `sesh_core::identity::block` for the agent and owner; `Kind::Chat` for a chat, `Kind::Job` or `Kind::ScheduledRun` for a background run, as today |
| `now` | `sesh_core::identity::now` of the kernel's clock and the install's zone |
| `context` | `Kernel::before_turn`'s block, or empty; a chat gives it the person's latest message and `attached` |
| `notices` | `Kernel::notices` for the agent, taken here: told once |
| `words`, `request`, `so_far`, `tools` | a background run's; empty and `None` for a chat |
| `chat` | a chat's cleaned request and passed headers; `None` for a background run |

`RunRequest::body()` is the JSON sent: see
[contracts/request.md](contracts/request.md).

### `Turn`

One turn in progress. States, in order; a state is left only forwards.

| State | Entered by | What may follow |
| --- | --- | --- |
| begun | `Turns::begin` (opening lines made, notices taken, a chat's person's addresses noted) | `ask`, `text`, `close`, `end` |
| asked | `ask` succeeded: the runtime is answering | `next`, `text`, `close`, `end` |
| over | the reply ended (its marker, its end, a break, a cut), or `close` was called first | `next` yields `Turned`, then `Done` if marked, then nothing |
| closed | `close`: held text released, after-steps run, the reply's audit rows written | `end` |
| ended | `end` (a chat), or the scheduler's `finish` through the ending | nothing |

Kept on it: `failed` (the ask failed, the reply broke or was cut),
`streamed` (how the runtime answered), the tally of dropped kinds, the
link check's state, and for a chat a guard that ends the run failed if
the `Turn` is dropped before `end`.

### `Piece`

| Variant | Meaning |
| --- | --- |
| `Said(Value)` | a chunk of the reply, reduced, every address in it judged |
| `Quiet(String)` | a comment line of the runtime's (a keep-alive) |
| `Turned` | the reply's text is over and the after-steps have run: what rides on the reply can be read now |
| `Done` | the runtime's end marker |

### `Failed` (the seam's, `core/seams/runtime/`)

`Unreachable` (no key, no connection), `Refused { status, message }`,
or `Cut` (the reply broke or passed a bound after it began: what
`Turn::text` answers then; `Runtime::turn` itself never does).

### `Heard`, `Event`, `Cut` (the seam's)

A runtime's reply, reduced. `Heard { streamed, .. }` yields
`Event::Chunk(Value)`, `Event::Comment(String)`,
`Event::Dropped(Kind)`, `Event::Done`, and ends, with `Cut::Broke` or
`Cut::TooLong` if it did not end well. `Kind` is today's
`relay::reply::Kind`, moved.

## Rows

| Table | Read or written | By | Change |
| --- | --- | --- | --- |
| `runs` | a chat's row inserted | `Kernel::start_chat` | none (notices no longer taken here) |
| `runs` | `state`, `end_state`, `waiting_on`, `why`, `ended_at` set | `ending::end`, `ending::cut_off`, `ending::cancel_of` | the three statements move into one file; no other change |
| `runs.effects` | read for cards and `shown` | the relay, the test stack's chat | none |
| `asks` | settled ones taken and marked told | `Kernel::notices`, called by `Turns::begin` | where it is called from |
| `asks` | the newest pending one of the run | `Turn::end`, the scheduler | none |
| `operations` | unknown ones taken | `Kernel::notices` | none |
| `audit` | a turn's dropped kinds and a cut reply | `Turn::close` | `run` set; `feature` the run's or `chat`; `action` `reply` (was `relay`); also written for a background run |
| `audit` | the hosts reached this turn | `Kernel::after_turn` | also written when a chat's runtime failed |

## In memory

`links::Reads` (the addresses a run read): noted by tool results and a
chat's person's messages as today; forgotten only by
`core/runs/ending.rs`, for every run it ends.
