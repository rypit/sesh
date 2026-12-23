# Contract: the scheduler's one pass (`core/runs/scheduler.rs`)

```text
Scheduler::pass(self: &Arc<Self>) -> Passed
Passed { started: usize, .. }
Passed::settled(self) -> Tick { started, posted }
```

## A pass

1. One pass at a time (`passing`).
2. Posts what waits.
3. Picks what is due: queued follow-ups first, oldest first; then each
   owner's sources in registry order, each source's due work in the
   order it gives it. For each agent it picks no more than the agent
   has places free (`Places::free`), and never two for one piece of
   work.
4. For each picked: `claim`. In one transaction it asks
   `Places::background` and, given a place, inserts the run `running`
   (a source's) or moves it to `running` (a queued one). No place:
   nothing is written and the work waits for a later pass. A due run
   its agent may not do is written and ended failed at once, its source
   told, as today.
5. Counts the pass as ended (`passed`).
6. For each claimed run, spawns its `run` (the look or the turn, to its
   end, then `post_pending`), and a watcher: if the run's task panicked,
   that run alone is ended failed as interrupted and its source told
   (`ending::cut_off` for that run); either way the run's id is sent on
   `settled_runs`.
7. Returns `Passed` without waiting for any run.

`Passed::settled` waits for the watchers of the runs this pass started
and returns how many it started and how many results were posted by the
pass and those runs. The gateway's loop drops `Passed`.

## Start-up

`Scheduler::recover` is unchanged: approved calls a restart cut off end
unknown, runs in progress end failed as interrupted with their sources
told, deferred work is due again.

## The test stack's routes (`core/commands.rs`)

- `POST /admin/test/run {agent}`: attaches the agent to the harness,
  makes one pass, and answers with the agent's oldest waiting run as
  soon as one waits, or `{run: null}` when what the pass started has
  settled and none does. As today.
- `POST /admin/test/run/end {agent, run, reply}`: gives the reply and
  answers once that run's id comes on `settled_runs`. As today for its
  caller.

## Gone

`Scheduler::tick`, `Going`, `going`, `take`, `give_back`, `is_going`,
`settled(agent)`, `settled_after`. `passes` and `after` stay.
