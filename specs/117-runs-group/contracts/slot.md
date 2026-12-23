# Contract: an agent's places (`core/runs/slot.rs`)

`Places` is the kernel's (`kernel.places`). Nothing else takes the
agent's lock, reads which of an agent's runs are in progress to decide
a start, inserts a chat's or a source's run, or moves a queued run to
running.

## A chat

```text
Places::chat(kernel, agent, chat: Option<&str>, wait: Option<Duration>)
    -> Result<Started, Refused>
```

- Refused `403` for an agent that is gone or whose owner is, in today's
  words, before anything waits.
- While it waits it is counted as a waiting chat of the agent: every
  background run of the agent in progress gives way, and no background
  run of the agent is given a place.
- With a wait (a person's chat, from the relay) it starts (the chat's
  run inserted `running`, `Started` returned) only when the agent has
  no run in progress, a chat's or a background one, read under the
  agent's lock in the same transaction as the insert.
- `wait: None` (the test stack's chat route, and a test's own chat):
  one read; a background run in progress is `409` with `runs::BUSY` at
  once, and the chat was never counted as waiting (nothing gives way).
  Another chat's run is not in its way, as before this feature: the
  test kit's world keeps several chat runs of an agent in progress to
  make calls in, and the route's harness holds one chat at a time.
- `wait: Some(d)`: behind another chat of the agent it waits without a
  limit; once only background runs are in the way it waits at most `d`,
  then `409` with `runs::BUSY`.
- It is woken by the agent's wake-up; it also looks every `LOOK_AGAIN`
  (2 s).
- Dropped (the client went away), it stops counting as waiting.
- The database down: `503`, today's words.

`Kernel::start_chat(agent, chat)` is `chat(…, None)`.
`Kernel::chat(agent, chat, wait)` is `chat(…, Some(wait))`.

## A background run

```text
Places::start(rows, new: &NewRun<'_>) -> Result<Option<RunId>, Error>
Places::start_queued(rows, run: &Run, now) -> Result<bool, Error>
```

Called inside the scheduler's transaction: the first inserts a source's
run `running`, the second moves a queued run to `running`; each only
when the agent has a place for it (`None`, `false`: nothing written).
Both take the agent's lock and give the place only when:

1. no chat of the agent is waiting;
2. the agent has no chat in progress;
3. the agent has fewer background runs in progress than the limit;
4. no run of the same `feature` and `source` is in progress.

The lock is held until that transaction ends, so the row just
written is counted by the next claim. The piece of work is the run's
`feature` and `source`.

```text
Places::gives_way(agent) -> impl Future<Output = ()>
```

Resolves while a chat of the agent waits (at once if one already
does). A background run races its turn against it.

```text
Places::free(kernel, owner, agent) -> usize
```

How many more background runs the agent could be given now (0 while a
chat waits or is in progress): what a pass reads before it asks a
source's due work to be claimed. A hint; the claim decides.

## Waking

```text
Places::ended(rows, agent, chat: bool)
```

Called only by `core/runs/ending.rs`, on the rows of the transaction
that ends a run: at its commit the agent's waiters are woken, and the
chats' waiters when `chat`.

```text
Places::chats_quiet(kernel) -> impl Future<Output = ()>
```

Resolves when no chat's run is in progress, for any owner: woken by the
chats' wake-up, looking every `LOOK_AGAIN`.

```text
Places::freed(agent) -> Arc<Notify>
```

The agent's wake-up, for a call that waits for the agent's session.

## What it never does

- It keeps no list of runs, no flag for "running" and no lock in
  memory.
- It never ends a run and never asks a runtime.
- It reads another owner's rows only in `chats_quiet` (through the
  sweeper's login, as today's read does), and returns nothing from
  them but "quiet or not".
