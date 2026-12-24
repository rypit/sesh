# Data model: the runs group

Nothing new is stored. This says what is read, what is kept in memory
and why that is all.

## Stored (unchanged tables)

### `runs`

One row a run, as today (`core/runs/mod.rs`, `Run`). The columns this
feature reads to give a place:

| Column | Used for |
|---|---|
| `agent` | whose places |
| `state` | `running` is "in progress"; `queued` holds no place |
| `started_by` | `chat` is a chat's run; anything else a background run |
| `feature`, `source` | the piece of work: one run of it at a time |

**Rules, all read under the agent's lock** (`pg_advisory_xact_lock(hashtext(agent))`,
held to the end of the claiming transaction):

- a chat's run is inserted only when the agent has no run in progress;
- a background run is inserted `running`, or moved from `queued` to
  `running`, only when the agent has no chat in progress, no chat
  waiting (in memory, below), fewer background runs in progress than
  the limit, and none with the same `feature` and `source`
  (`IS NOT DISTINCT FROM`, so a chat's follow-up, whose feature is
  null, is one at a time for its chat);
- a run leaves "in progress" only through `core/runs/ending.rs`.

**State transitions** are today's: `queued → running → ended` (with
`end_state` finished, waiting, limit, made_way, failed or cancelled),
`queued → ended` (cancelled, or failed when its agent may not run it).

### `run_calls`, `run_entries`, `asks`, `operations`

Unchanged, read and written by the statements that exist. The gate's
row for a call (`run_calls`) is by run, so several runs of an agent
never share a count.

## In memory

### `Places` (the kernel's, `core/runs/slot.rs`)

| Field | What | Lost at a restart |
|---|---|---|
| for each agent: `freed` (`Notify`) | fired when a run of the agent has ended and that is committed | nobody was waiting |
| for each agent: `chats` (`watch<usize>`) | how many chats wait to claim the agent | the chats went with their connections |
| `chat_ended` (`Notify`) | fired when any chat's run has ended and that is committed | nobody was waiting |
| `limit` | `Settings::runs_at_once` | read again from the settings |

It holds no note of which runs are in progress.

### `Live` (`core/sessions.rs`), one addition

| Field | What |
|---|---|
| for each (feature, agent): the run that last used the session | checked against the rows: a run no longer in progress holds nothing |

A restart ends every session and every run, as today.

### `Scheduler`

| Field | What |
|---|---|
| `passing` (a mutex) | one pass at a time, as today |
| `passed` (`watch<u64>`) | how many passes have ended, as today |
| `settled_runs` (`broadcast<i64>`) | the id of each run the scheduler has settled (ended and posted), for the test stack's route |

`going` (a flag an agent) is gone.

## Settings

| Setting | Type | Default | Bounds | Read by |
|---|---|---|---|---|
| `[gateway.schedules] runs_at_once` | whole number | 3 | 1 to 8 | the gateway at start (`Settings::runs_at_once`) |

The eval's gateway file sets it to 1.

## The transaction's wake-ups (`core/data.rs`)

A transaction carries a list of `Notify` to fire when it commits
(`Rows::wake`). A rollback, or a commit that fails, fires none. It
carries no data.
