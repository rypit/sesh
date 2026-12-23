# Data model: the kernel group

No table changes. The types that take the place of words:

## Ask (`core/asks.rs`)

| Type | Values | Stored as |
| --- | --- | --- |
| `State` | `Pending`, `Running`, `Done`, `Denied`, `Expired` | `asks.state`: `pending`, `running`, `done`, `denied`, `expired` |
| `Ending` | `Done`, `Refused`, `Failed`, `Unknown`, `Waiting` | `asks.outcome`: `done`, `refused`, `failed`, `unknown`, `waiting` |
| `Stands` | `Waiting`, `Expired`, `Running`, `Denied`, `Ended(Ending)` | worked out from the row and the time |
| `Shown` | `Waiting`, `Approved`, `Done`, `Declined`, `Expired` | from `Stands` |
| `Said` | `Done`, `Unknown`, `Waiting`, `NotDone`, `Denied`, `Expired` | from `Stands` |

Moves, each a compare-and-set:

```text
            start (the one yes)           finish(Ending)
Pending ───────────────────────▶ Running ───────────────▶ Done ──deliver──▶ (delivered, call erased)
   │ deny(reason)                    │ recover (a restart)    ▲
   ├──────────────▶ Denied           └────────────────────────┘ Ending::Unknown
   │ expire / sweep
   └──────────────▶ Expired
```

`stands(now)`:

| `state` | condition | `Stands` |
| --- | --- | --- |
| `Pending` | `expires_at > now` | `Waiting` |
| `Pending` | otherwise | `Expired` |
| `Running` | | `Running` |
| `Done` | outcome `o` | `Ended(o)` (`Ended(Unknown)` if none) |
| `Denied` | | `Denied` |
| `Expired` | | `Expired` |

`shown()` and `said()`:

| `Stands` | `Shown` | `Said` |
| --- | --- | --- |
| `Waiting` | `Waiting` | none |
| `Running` | `Approved` | none |
| `Ended(Done)` | `Done` | `Done` |
| `Ended(Unknown)` | `Approved` | `Unknown` |
| `Ended(Waiting)` | `Approved` | `Waiting` |
| `Ended(Refused)`, `Ended(Failed)` | `Approved` | `NotDone` |
| `Denied` | `Declined` | `Denied` |
| `Expired` | `Expired` | `Expired` |

## List row (`core/lists.rs`)

`State`: `Listed`, `Made`, `Skipped`, `Failed`, `Refused`, `Unticked`, `Declined`, `Expired` (`list_rows.state`, the same words in lower case). Moves: `Listed` → any other, by `end` (one row) or `close_all`, `expire_with_asks`, `fail_cut_off` (a list's rows).

## Confirmation (`core/confirm.rs`)

| Type | Values | Stored as |
| --- | --- | --- |
| `Status` | `Pending`, `Allowed`, `Denied`, `Expired` | `confirmations.status` |
| `Repeat` | `Done`, `Refused`, `Failed` | `confirmations.outcome` |
| `Stands` | `Waiting`, `Expired`, `Allowed`, `Denied` | from the row and the time |

Moves: `Pending` → `Allowed` or `Denied` by `answer` (a compare-and-set); `Pending` → `Expired` by `sweep`; `ended(Repeat)` once the repeat ran.

## Operation record (`core/operations.rs`)

Unchanged: `started` → `Settled::{Done, Failed, Unknown}`.

## Stored call (`core/kernel/stored.rs`)

`Stored`: owner, agent, run, feature, action, arguments, the call's id, its note, what the person chose or confirmed, and which entry it settles (`Settles::Ask(id)`, `Settles::New`, `Settles::Nothing`). `Ran`: an `Ending`, the result if done, what it waits on, whether its change confirms.

## Context (`core/cx.rs`)

`Open`: feature, owner, actor, run, agent, keep, now. `Lost`: `Open`, `Code`, `Commit`. `Within`: the open transaction's kernel, owner, actor, rows, clock and record of work added.
