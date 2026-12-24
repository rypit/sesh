# 0111. An agent's place in a run is decided in one place, and an agent has several background runs at once

- **Status**: Proposed
- **Date**: 2026-12-23
- **Feature**: specs/117-runs-group
- **Supersedes / Amends**: amends ADR 0100 (decision 1: a chat makes
  every background run of its agent make way, by a state the runs read
  and no longer by a signal the relay repeats; decision 2: an agent has
  up to a set number of background runs at once, no longer one) and
  ADR 0089 (decision 1: the gate is one call, where it was built at
  each place a result is made)

## Context

Whether an agent may start a run was decided in three places on main,
each with its own note: the stored runs under the agent's lock, the
chat relay's lock for each agent, and the scheduler's list of agents
with a run going. A fourth map carried "make way" from a chat to its
agent's background run, as a signal that a run starting a moment later
never heard, so the relay sent it again every quarter of a second. A
chat waited for its agent that way; background model work waited for
chats by reading the runs ten times a second; a reply's cards were
looked for twice a second.

The gate every tool result passes (ADR 0089) was written out at each
of the four places a call is made, and they had drifted in small ways.
The scheduler had two passes: the gateway ran the one that waits for
no run, and the tests drove the other, so what happens to a run that
breaks was in the pass no test reached.

And an agent had one background run at a time (ADR 0100 d2), so a
person's jobs took turns.

The architecture review of 2026-12-23 named these (findings 4, 5 and
9). The owner settled each ("Yes"), asked that jobs run at the same
time, and set the number: "Yes but default to 3".

## Decision

1. **One module gives an agent's runs their places**: `core/runs/slot.rs`
   (`Places`). It alone takes the agent's lock, reads which of its runs
   are in progress, and writes a run's row as running. The chat relay,
   the test stack's chat route and the scheduler ask it. The stored
   runs are the only truth; the relay's locks, the scheduler's list and
   the kernel's make-way map are removed.
2. **A chat's turn starts when its agent has no run in progress**, a
   chat's or a background one. So one chat of an agent goes at a time
   with no lock in memory: the first chat's run is what the second
   finds.
3. **Giving way is a state.** The places keep, in memory, how many
   chats wait for each agent, and nothing else. While it is above
   zero, every background run of that agent gives way, one that begins
   after the chat started to wait included, and none is given a place.
   A restart loses it with the chats that were waiting.
4. **A waiter is woken when what it waits for is stored.** The
   transaction that ends a run carries the wake-ups and fires them at
   its commit; every ending passes `core/runs/ending.rs`, which
   registers them. A chat waiting for its agent, and background model
   work waiting for chats, wait on these; a reply's cards wait on the
   delivery's own wake-up, armed before each read. Each keeps a look
   every two seconds as a guard.
5. **An agent has up to `runs_at_once` background runs in progress**,
   set for the install in `[gateway.schedules]`, 1 to 8, 3 unless set.
   At 1 the gateway behaves as before.
6. **One piece of work has one run at a time**: a run's feature and
   that feature's id for what the run is about. A job's sittings stay
   one after another; the places are for different pieces of work.
7. **A call that names no run is refused when its agent has several
   in progress.** With one it is that run's, as before.
8. **An agent's session is used by one of its runs at a time.**
   Another run's call waits as it waits while the person is in control,
   then is told in the gateway's words that nothing was done. No other
   lock is put between an agent's runs: every change still asks, and a
   contact change still carries a fresh read's mark.
9. **One gate call**, `Kernel::gated` in `core/agents/observe.rs`,
   takes a call's place, has it made, notes what was read, labels and
   records what came back, and gives the gateway's lines, for a tool
   called directly, a script, a script's call and a run's own call
   with no model. The gate's rules do not change.
10. **The scheduler has one pass.** It writes a run's row before it
    spawns the run, so a run that breaks the gateway's code is ended
    alone. Tests drive it and wait on what it returns.
11. **The eval's gateway keeps one background run at a time**: its
    harness plays one run's runtime at a time.

## Alternatives

- **Keep the relay's lock for "one chat at a time".** Two deciders
  again, and the test stack's chat route outside both.
- **A stored row for a waiting chat.** It would outlast a crash with
  nobody holding it, and need a sweep of its own.
- **Wake waiters from each place that ends a run.** Five places to
  forget, one of them a feature's own transaction.
- **A limit for each agent or each person.** The owner asked for a
  limit with a default; nothing yet needs a finer one.
- **Let one piece of work use several places.** A job's steps are in
  order; two sittings of one job would do the same step twice.
- **Guess the run of a call that names none.** It would count a call,
  and could make a change, in a run that never made it.
- **No hold on the browser.** Two runs would act on one page, each on
  the other's. **A hold as long as the run's own time limit**: kinder
  to a job, since a sitting cut short is not a try, but each waiting
  call would hold one of the agent's four database connections for
  minutes.
- **Raise the calls an agent may have holding a connection** (four)
  with the limit. One agent could then hold most of the pool; its runs
  share the four.

## Consequences

- A person's jobs and schedules run side by side, three at a time for
  each agent unless the operator says otherwise. On one local model
  they share it and each is slower; a run's time limit is unchanged,
  so more sittings may be cut short and taken up again.
- A chat starts when the last background run of its agent has stopped,
  with no timer between; an idle gateway reads the runs for a wait at
  most once every two seconds.
- More asks may wait for the person at once; the limits on pending
  asks are an owner's and stand.
- Two waits keep the timers they had as their guard (a held call for
  the person's answer, a call for the person to hand a session back):
  no finding named them.
- A client that names no run on its calls works only while its agent
  has one run in progress. sesh's runtime names it on every call.
- The structure is held by `crates/sesh-cli/tests/principles.rs`:
  `an_agents_place_in_a_run_is_decided_in_one_place`,
  `every_tool_result_passes_one_gate_call`, `the_scheduler_has_one_pass`,
  `a_wait_is_woken_and_looks_again_slowly`.
