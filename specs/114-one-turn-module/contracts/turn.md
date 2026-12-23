# Contract: the turn

```text
Turns::new(kernel, runtime)
Turns::begin(&Run, Asked) -> Result<Turn, Gone>

Turn::request() -> &RunRequest
Turn::ask()     -> Result<(), Failed>      // the runtime asked; idempotent once asked
Turn::streamed() -> bool                   // after ask: a stream, or whole
Turn::next()    -> Option<Piece>           // not cancel safe
Turn::text()    -> Result<String, Failed>  // ask, read to the end, keep the answer
Turn::failed()  -> bool
Turn::close()                              // once: stop reading, after-steps, audit
Turn::end(self) -> End                     // a chat's: close, then end from its record
```

## `begin`

- `Gone` when the run's agent or its owner is no longer in the agents
  and users files: nothing is taken and no runtime is asked; the
  caller ends the run failed (the scheduler as `Why::AgentGone`).
- Takes the agent's notices (told once), runs the before-turn hooks
  (for a chat with the person's latest message), and for a chat notes
  the addresses in the person's messages as read.
- The owner is the run's; no argument names one.

## `ask`, `next`, `text`

- `ask` failing marks the turn failed; the caller still ends it
  (`end`, or `close` and its own ending), so the after-steps run.
- `next` yields, in order: `Said`/`Quiet` pieces as the reply comes;
  when the reply's text is over (its marker, its end, a break, a cut),
  what the check still held as a last `Said`, then `Turned` (the
  after-steps have run by then: `next` closes the turn), then `Done`
  if the runtime sent its marker, then `None`.
- A break or a cut marks the turn failed; a cut is audited.
- `text` keeps choice 0's `content`, drops `reasoning_content` before
  the check, and answers `Err` if the ask failed, the reply broke or
  was cut, or the text passed 64 KiB (`RUN_TEXT_MAX`); the turn is
  then failed. It may be cancelled by its caller (a limit, making
  way); the caller then closes.
- `Said` holds only what the seam's allowlist holds; every address in
  `content` and `reasoning_content` was judged against what the run
  read (ADR 0086), for at most eight choices; a further choice says
  nothing.

## `close`

- Stops reading the runtime (its request is dropped).
- Runs `Kernel::after_turn` once per turn, whether or not the runtime
  answered.
- Writes one audit row per kind dropped (`dropped runtime content`,
  `{kind, count}`) and one if the reply was cut (`the runtime's reply
  was too long; cut`): actor core, outcome refused, the agent, owner
  and run, feature the run's or `chat`, action `reply`. No content.

## `end` (a chat's)

- Closes, then ends the run through `ending::end`: failed if the turn
  failed, else waiting on its newest unanswered ask, else finished.
- A chat's `Turn` dropped without `end` ends its run failed.
- A background run's turn is closed by the scheduler, which decides
  the end from the record and ends through `ending::end` in `finish`.

## The ending (`core/runs/ending.rs`)

```text
ending::end(kernel, rows, run, &End, why, now) -> moved?   // one run, compare-and-set
ending::cut_off(kernel, background_only, agent) -> Vec<Run> // runs a restart or a break cut off
ending::cancel_of(kernel, rows, kind, source, feature, now) -> Vec<RunId>
```

Each forgets what every run it moved had read. Nothing else sets a
run's state to ended or forgets reads.
