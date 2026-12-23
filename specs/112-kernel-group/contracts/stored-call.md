# Contract: `Kernel::stored`

A stored call is a call an agent made that runs later on the person's yes. `Kernel::stored(Stored) -> Ran` is the only way one runs.

In order:

1. The actor is the agent that made the call, in the run that made it.
2. The run is read whatever its state; gone, the call still runs, with no entry.
3. The agent must exist and its owner now must be the stored call's: else refused, "the agent's owner changed".
4. The action must be found as that agent may call it (its feature granted, the action offered as a tool) and be a change: else "no such action" or "feature not granted to this agent".
5. The arguments must fit the action.
6. The change's own check runs, in the run's context when the run is kept.
7. A refusal at 3 to 6: one audit row, outcome `refused`, reason "`{note}`, not run: `{why}`", the stored call's id; the entry the caller named is settled `refused`; `Ran.ending` is `Refused`. Nothing else is written.
8. Otherwise the change runs as any does (`Kernel::run`): attempt row, operation record if it reaches outside, handler, outcome row, all under the stored call's id and with the caller's note; the entry the caller named gets the outcome.
9. Its effects go to the run when the call has an entry.

`Ran.ending`: `Done`; `Waiting` (answered, the person is asked to connect or confirm; `Ran.waits` says which); `Refused`; `Failed`; `Unknown` (it acted and could not be recorded, or it ran, reaches outside, and its commit failed).

What a caller adds: an ask finishes itself with `Ran.ending` and follows up its run; a confirmation stores `Repeat` and tells the agent; a list ends its row and counts it.
